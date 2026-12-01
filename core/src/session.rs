use crate::{
    app_session::{AppConnection, Hello},
    pairing::{hello, runtime},
    routes::RelayState,
    CallFailure, CallFailureKind, ComputerStatus, ComputerStatusKind, MobileIdentity, PairingError,
};
use mousse_net_core::{identity::PublicKey, ErrorCode};
use mousse_net_io::{
    caller::{Caller, Search},
    pipe::{AddrPolicy, LocalRoute, Route},
    store::PeerRecord,
    Connection, Limits, NetError, SystemClock,
};
use std::{
    collections::BTreeMap,
    future::Future,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::watch, time};

const CONNECT_WAIT: Duration = Duration::from_secs(5);
const RETRY_MAX: Duration = Duration::from_secs(30);
/// How long a direct search runs alone before the relay is tried beside it. A
/// direct route on the same network answers well within this.
const DIRECT_HEAD_START: Duration = Duration::from_millis(300);
/// How long connections stay open after the app leaves the screen, so coming
/// back within it needs no new handshake. The OS may still suspend the app.
static BACKGROUND_GRACE_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(180_000);

/// Tests only: how long connections outlive the app's trip to the background.
#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn set_background_grace_for_tests(grace: Duration) {
    BACKGROUND_GRACE_MS.store(
        grace.as_millis() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
}
/// A connection kept through the background must answer a ping this fast on
/// return, or it is replaced.
const RESUME_PING: Duration = Duration::from_millis(800);
/// A computer that cannot be reached is shown as connecting, and tried again
/// quickly, for this long after the app or the network came back or a connection
/// dropped; only then does it show as offline and back off.
const OFFLINE_AFTER: Duration = Duration::from_secs(5);
const QUIET_RETRY: Duration = Duration::from_millis(500);

/// One way this phone reaches a computer, as Settings shows it. Only the host: never a relay key or handle.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileReach {
    /// `network` (a direct address, such as the same Wi-Fi), `tunnel` (a `wss` route, such as Cloudflare
    /// Tunnel) or `relay` (a relay, such as Mousse Plus or your own).
    pub kind: String,
    pub host: String,
    /// The route that connected last.
    pub last: bool,
}

fn reach_of(hint: &str) -> Option<(String, String)> {
    let (scheme, rest) = hint.split_once("://")?;
    let host = rest.split('/').next().filter(|host| !host.is_empty())?;
    let kind = match scheme {
        "tcp" => "network",
        "wss" => "tunnel",
        "relay" => "relay",
        _ => return None,
    };
    Some((kind.into(), host.chars().take(253).collect()))
}

#[derive(Clone, Default, uniffi::Record)]
pub struct SessionStatuses {
    pub revision: u64,
    pub computers: Vec<ComputerStatus>,
}

/// How this phone reached a computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MobileConnectionPath {
    /// A direct route: the same network, a tailnet or a public address.
    Direct,
    /// Through a relay.
    Relay,
}

/// The live connection to one computer, for the connection details and speed log.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileConnectionInfo {
    pub identity: String,
    pub kind: ComputerStatusKind,
    pub path: Option<MobileConnectionPath>,
    /// How long the last connect took, from the first try to the app hello.
    pub connect_ms: Option<u32>,
    /// Whether the last connect tried direct routes and none answered first.
    pub direct_failed: bool,
}

#[derive(Clone)]
struct Link {
    kind: ComputerStatusKind,
    connection: Option<Arc<AppConnection>>,
    path: Option<MobileConnectionPath>,
    connect_ms: Option<u32>,
    direct_failed: bool,
}

impl Link {
    fn down(kind: ComputerStatusKind) -> Self {
        Self {
            kind,
            connection: None,
            path: None,
            connect_ms: None,
            direct_failed: false,
        }
    }
}

struct Worker {
    record: PeerRecord,
    refresh: watch::Sender<()>,
    link: watch::Sender<Link>,
}

struct State {
    foreground: bool,
    /// Counts trips to the background; a pending stop runs only for its own.
    background: u64,
    workers: BTreeMap<String, Worker>,
}

impl Worker {
    fn stop(&self) {
        if let Some(connection) = &self.link.borrow().connection {
            connection.transport.close(ErrorCode::Cancelled);
        }
        self.link
            .send_replace(Link::down(ComputerStatusKind::Offline));
    }
}

impl State {
    fn stop_all(&mut self) {
        for (_, worker) in std::mem::take(&mut self.workers) {
            worker.stop();
        }
    }
}

struct Book {
    state: Mutex<State>,
    statuses: watch::Sender<SessionStatuses>,
}

impl Book {
    fn publish(&self, state: &State) {
        let computers = state
            .workers
            .values()
            .map(|worker| ComputerStatus {
                identity: worker.record.identity.clone(),
                name: worker.record.name.clone(),
                kind: worker.link.borrow().kind,
            })
            .collect::<Vec<_>>();
        self.statuses.send_if_modified(|status| {
            if status.computers == computers {
                return false;
            }
            status.revision += 1;
            status.computers = computers;
            true
        });
    }
}

/// Foreground-only, caller-only sessions to saved computers.
#[derive(uniffi::Object)]
pub struct MobileSessions {
    pub(crate) identity: Arc<MobileIdentity>,
    caller: Arc<Caller>,
    name: String,
    book: Arc<Book>,
}

#[uniffi::export]
impl MobileSessions {
    #[uniffi::constructor]
    pub fn new(
        identity: Arc<MobileIdentity>,
        device_name: String,
    ) -> Result<Arc<Self>, PairingError> {
        let mut caller = Caller::new(
            identity.signer(),
            Arc::new(SystemClock::new()),
            Limits::DEFAULT,
        );
        caller.use_addr_policy(AddrPolicy::for_build()?);
        let (statuses, _) = watch::channel(SessionStatuses::default());
        let sessions = Arc::new(Self {
            identity: identity.clone(),
            caller: Arc::new(caller),
            name: device_name,
            book: Arc::new(Book {
                state: Mutex::new(State {
                    foreground: false,
                    background: 0,
                    workers: BTreeMap::new(),
                }),
                statuses,
            }),
        });
        identity.remember_sessions(&sessions);
        crate::cache::open(&identity.sandbox);
        Ok(sessions)
    }

    pub fn set_foreground(&self, foreground: bool) -> Result<(), PairingError> {
        let mut state = self.book.state.lock().unwrap();
        if state.foreground == foreground {
            return Ok(());
        }
        state.foreground = foreground;
        state.background += 1;
        if !foreground {
            // Keep connections for a while so a quick return is instant. Stop them
            // after the grace, unless the app came back in the meantime.
            let trip = state.background;
            let book = Arc::downgrade(&self.book);
            let identity = self.identity.clone();
            let caller = self.caller.clone();
            let name = self.name.clone();
            runtime()?.spawn(async move {
                let grace = BACKGROUND_GRACE_MS.load(std::sync::atomic::Ordering::Relaxed);
                time::sleep(Duration::from_millis(grace)).await;
                let Some(book) = book.upgrade() else { return };
                let mut state = book.state.lock().unwrap();
                if !state.foreground && state.background == trip {
                    let _ = reconcile(&identity, &caller, &name, &book, &mut state);
                }
            });
            return Ok(());
        }
        self.resume(&state)?;
        if let Err(error) = self.reconcile(&mut state) {
            state.foreground = false;
            state.stop_all();
            self.book.publish(&state);
            return Err(error);
        }
        Ok(())
    }

    pub fn peers_changed(&self) -> Result<(), PairingError> {
        self.reconcile(&mut self.book.state.lock().unwrap())
    }

    /// Tries the computers that are not connected again now; connected ones are left alone.
    pub fn retry_offline(&self) {
        let state = self.book.state.lock().unwrap();
        if state.foreground {
            for worker in state.workers.values() {
                if worker.link.borrow().kind != ComputerStatusKind::Online {
                    worker.refresh.send_replace(());
                }
            }
        }
    }

    pub fn network_changed(&self) {
        let state = self.book.state.lock().unwrap();
        if state.foreground {
            for worker in state.workers.values() {
                worker.refresh.send_replace(());
            }
        }
    }

    /// Delete what this phone keeps for one computer: its pin and route record,
    /// relay credentials and manifest, and unsent messages. The phone's own key
    /// stays because every pairing shares it. Pairing again starts clean.
    pub fn forget(&self, computer: String) -> Result<(), PairingError> {
        let pin = mousse_net_io::store::identity_from_hex(&computer)
            .ok()
            .filter(|pin| mousse_net_io::store::hex(pin.as_bytes()) == computer)
            .ok_or(PairingError::WrongState)?;
        {
            let mut state = self.book.state.lock().unwrap();
            self.identity
                .peers()
                .update(|peers| peers.retain(|peer| peer.identity != computer))?;
            // Stops the session to that computer before its files go.
            self.reconcile(&mut state)?;
        }
        let gone = |result: std::io::Result<()>| match result {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(PairingError::Storage)
            }
            _ => Ok(()),
        };
        crate::app_session::forget_suggestions(&computer);
        gone(self.identity.relay().forget(&pin))?;
        gone(crate::app_session::home_cache::forget(
            &crate::app_session::home_cache::root(&self.identity.sandbox),
            &computer,
        ))?;
        gone(crate::cache::forget(&computer))?;
        // A reaction still on its way must not write the outbox folder back.
        crate::app_session::forget_reactions(&self.identity.sandbox, &computer);
        gone(std::fs::remove_dir_all(crate::app_session::outbox_root(
            &self.identity.sandbox,
            &computer,
        )))
    }

    /// How this phone reaches `computer`: each saved route once, the one that worked last first.
    pub fn reach(&self, computer: String) -> Vec<MobileReach> {
        let Ok(peers) = self.identity.peers().load() else {
            return Vec::new();
        };
        let Some(peer) = peers.iter().find(|peer| peer.identity == computer) else {
            return Vec::new();
        };
        let last = peer.last_route.as_deref().and_then(reach_of);
        let mut found: Vec<MobileReach> = Vec::new();
        for hint in peer
            .last_route
            .iter()
            .chain(&peer.addresses)
            .chain(&peer.routes)
        {
            let Some((kind, host)) = reach_of(hint) else {
                continue;
            };
            if found
                .iter()
                .any(|seen| seen.kind == kind && seen.host == host)
            {
                continue;
            }
            let is_last = last.as_ref() == Some(&(kind.clone(), host.clone()));
            found.push(MobileReach {
                kind,
                host,
                last: is_last,
            });
        }
        found.truncate(8);
        found
    }

    pub fn statuses(&self) -> SessionStatuses {
        self.book.statuses.borrow().clone()
    }

    /// Which path each computer is reached by now, and how long connecting took.
    pub fn connections(&self) -> Vec<MobileConnectionInfo> {
        let state = self.book.state.lock().unwrap();
        state
            .workers
            .iter()
            .map(|(identity, worker)| {
                let link = worker.link.borrow();
                MobileConnectionInfo {
                    identity: identity.clone(),
                    kind: link.kind,
                    path: link.path,
                    connect_ms: link.connect_ms,
                    direct_failed: link.direct_failed,
                }
            })
            .collect()
    }

    pub async fn next_statuses(&self, after_revision: u64) -> SessionStatuses {
        let mut receiver = self.book.statuses.subscribe();
        receiver
            .wait_for(|status| status.revision > after_revision)
            .await
            .map(|status| status.clone())
            .unwrap_or_default()
    }
}

impl Drop for MobileSessions {
    fn drop(&mut self) {
        self.book.state.lock().unwrap().stop_all();
    }
}

impl MobileSessions {
    fn reconcile(&self, state: &mut State) -> Result<(), PairingError> {
        reconcile(&self.identity, &self.caller, &self.name, &self.book, state)
    }

    /// Measure the return from the background: a kept connection is checked with
    /// a ping and replaced if it does not answer.
    fn resume(&self, state: &State) -> Result<(), PairingError> {
        let timer = crate::perf::Timer::start("resume", "");
        let warm: Vec<_> = state
            .workers
            .values()
            .filter(|worker| !worker.refresh.is_closed())
            .filter_map(|worker| {
                let connection = worker.link.borrow().connection.clone()?;
                Some((connection, worker.refresh.clone(), worker.link.subscribe()))
            })
            .collect();
        let first = state
            .workers
            .values()
            .next()
            .map(|worker| worker.link.subscribe());
        // A connection lost in the background is opened again now, not on a timer.
        for worker in state.workers.values() {
            if !worker.refresh.is_closed() && worker.link.borrow().connection.is_none() {
                worker.refresh.send_replace(());
            }
        }
        runtime()?.spawn(async move {
            let online = |link: &Link| link.kind == ComputerStatusKind::Online;
            if warm.is_empty() {
                timer.note("reconnect");
                if let Some(mut link) = first {
                    let _ = time::timeout(Duration::from_secs(30), link.wait_for(online)).await;
                    timer.mark("online");
                }
                return;
            }
            timer.note("kept from background");
            // Every computer is checked at once, so one asleep does not hold up the rest.
            let timer = Arc::new(timer);
            for (connection, refresh, mut link) in warm {
                let timer = timer.clone();
                tokio::spawn(async move {
                    if connection.transport.ping(RESUME_PING).await {
                        timer.mark("warm");
                        return;
                    }
                    timer.mark("stale");
                    refresh.send_replace(());
                    let fresh = |link: &Link| {
                        online(link)
                            && !link
                                .connection
                                .as_ref()
                                .is_some_and(|now| Arc::ptr_eq(now, &connection))
                    };
                    let _ = time::timeout(Duration::from_secs(30), link.wait_for(fresh)).await;
                    timer.mark("online");
                });
            }
        });
        Ok(())
    }

    pub(crate) fn status_receiver(&self) -> watch::Receiver<SessionStatuses> {
        self.book.statuses.subscribe()
    }

    /// The single gate for app calls. One invocation issues the supplied operation at
    /// most once. A write whose result is lost is never replayed on the next path.
    pub async fn call<T, F, Fut>(
        &self,
        identity: &str,
        write: bool,
        invoke: F,
    ) -> Result<T, CallFailure>
    where
        F: FnOnce(Arc<Connection>) -> Fut,
        Fut: Future<Output = Result<T, NetError>>,
    {
        self.call_app(identity, write, |connection| {
            invoke(connection.transport.clone())
        })
        .await
    }

    pub(crate) async fn call_app<T, F, Fut>(
        &self,
        identity: &str,
        write: bool,
        invoke: F,
    ) -> Result<T, CallFailure>
    where
        F: FnOnce(Arc<AppConnection>) -> Fut,
        Fut: Future<Output = Result<T, NetError>>,
    {
        self.call_app_for(identity, write, Duration::from_secs(15), invoke)
            .await
    }

    pub(crate) async fn call_app_for<T, F, Fut>(
        &self,
        identity: &str,
        write: bool,
        deadline: Duration,
        invoke: F,
    ) -> Result<T, CallFailure>
    where
        F: FnOnce(Arc<AppConnection>) -> Fut,
        Fut: Future<Output = Result<T, NetError>>,
    {
        let (name, mut link) = {
            let state = self.book.state.lock().unwrap();
            let worker = state.workers.get(identity).ok_or_else(|| CallFailure {
                computer: identity.to_owned(),
                kind: CallFailureKind::Offline,
            })?;
            (worker.record.name.clone(), worker.link.subscribe())
        };
        let failed = |kind| CallFailure {
            computer: name.clone(),
            kind,
        };
        let connection = time::timeout(CONNECT_WAIT, async {
            loop {
                let snapshot = link.borrow_and_update().clone();
                match snapshot.kind {
                    ComputerStatusKind::Online => {
                        return snapshot.connection.ok_or(CallFailureKind::Offline)
                    }
                    ComputerStatusKind::Offline => return Err(CallFailureKind::Offline),
                    ComputerStatusKind::AccessDenied => return Err(CallFailureKind::AccessDenied),
                    ComputerStatusKind::UpdateNeeded => return Err(CallFailureKind::UpdateNeeded),
                    ComputerStatusKind::Connecting => {}
                }
                link.changed().await.map_err(|_| CallFailureKind::Offline)?;
            }
        })
        .await
        .map_err(|_| failed(CallFailureKind::Connecting))?
        .map_err(failed)?;
        let result = time::timeout(deadline, invoke(connection)).await;
        let kind = match result {
            Ok(Ok(value)) => return Ok(value),
            Ok(Err(error)) => CallFailureKind::from_net(&error),
            Err(_) => CallFailureKind::DidNotAnswer,
        };
        Err(failed(
            if write
                && matches!(
                    kind,
                    CallFailureKind::Offline | CallFailureKind::DidNotAnswer
                )
            {
                CallFailureKind::MayHaveHappened
            } else {
                kind
            },
        ))
    }
}

fn reconcile(
    identity: &Arc<MobileIdentity>,
    caller: &Arc<Caller>,
    name: &str,
    book: &Arc<Book>,
    state: &mut State,
) -> Result<(), PairingError> {
    let peers = identity.peers().load()?;
    // A computer paired again after Forget may be cached again.
    crate::cache::paired(peers.iter().map(|peer| peer.identity.as_str()));
    let rt = runtime()?;
    state.workers.retain(|id, worker| {
        let keep = peers
            .iter()
            .any(|peer| peer.identity == *id && same_record(peer, &worker.record))
            && state.foreground == !worker.refresh.is_closed();
        if !keep {
            worker.stop();
        }
        keep
    });
    for record in peers {
        if state.workers.contains_key(&record.identity) {
            continue;
        }
        let (refresh, signal) = watch::channel(());
        let initial = if state.foreground {
            ComputerStatusKind::Connecting
        } else {
            ComputerStatusKind::Offline
        };
        let (link, _) = watch::channel(Link::down(initial));
        if state.foreground {
            rt.spawn(run_peer(
                caller.clone(),
                identity.relay().clone(),
                name.to_owned(),
                record.clone(),
                signal,
                link.clone(),
                book.clone(),
            ));
        }
        state.workers.insert(
            record.identity.clone(),
            Worker {
                record,
                refresh,
                link,
            },
        );
    }
    book.publish(state);
    Ok(())
}

fn same_record(a: &PeerRecord, b: &PeerRecord) -> bool {
    a.name == b.name
        && a.routes == b.routes
        && a.addresses == b.addresses
        && a.last_route == b.last_route
}

fn candidates(record: &PeerRecord) -> Search {
    let mut routes = Vec::new();
    for hint in record
        .last_route
        .iter()
        .chain(&record.addresses)
        .chain(&record.routes)
    {
        if let Ok(route) = Route::parse(hint) {
            if let Some(route) = LocalRoute::from_route(route) {
                if !routes.contains(&route) {
                    routes.push(route);
                }
            }
        }
    }
    Search::of(routes)
}

fn update(book: &Book, sender: &watch::Sender<Link>, link: Link) {
    let state = book.state.lock().unwrap();
    if state
        .workers
        .values()
        .any(|worker| worker.link.same_channel(sender))
    {
        sender.send_replace(link);
        book.publish(&state);
    }
}

async fn run_peer(
    caller: Arc<Caller>,
    relay: Arc<RelayState>,
    name: String,
    record: PeerRecord,
    mut signal: watch::Receiver<()>,
    link: watch::Sender<Link>,
    book: Arc<Book>,
) {
    use ComputerStatusKind::*;
    let Ok(pin) = record.pin() else {
        update(&book, &link, Link::down(Offline));
        return;
    };
    let mut retry = Duration::from_secs(1);
    // The path that worked last, until the network changes.
    let mut last_path = None;
    let mut trying_since = time::Instant::now();
    loop {
        if signal.has_changed().is_err() {
            return;
        }
        signal.borrow_and_update();
        update(&book, &link, Link::down(Connecting));
        let timer = crate::perf::Timer::start("connect", &crate::perf::short(&record.identity));
        let started = time::Instant::now();
        let opened = tokio::select! {
            biased;
            wake = signal.changed() => {
                if wake.is_err() { return; }
                retry = Duration::from_secs(1);
                last_path = None;
                trying_since = time::Instant::now();
                continue;
            }
            result = open(&caller, &relay, &record, pin, &name, last_path, &timer) => result,
        };
        let kind = match opened {
            Ok((transport, hello, path, direct_failed)) => {
                retry = Duration::from_secs(1);
                last_path = Some(path);
                let connect_ms = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                timer.mark("online");
                drop(timer);
                let app = Arc::new(AppConnection::new(transport, hello));
                let connection = &app.transport;
                update(
                    &book,
                    &link,
                    Link {
                        kind: Online,
                        connection: Some(app.clone()),
                        path: Some(path),
                        connect_ms: Some(connect_ms),
                        direct_failed,
                    },
                );
                let reason = tokio::select! {
                    biased;
                    wake = signal.changed() => {
                        connection.close(ErrorCode::Cancelled);
                        update(&book, &link, Link::down(Connecting));
                        if wake.is_err() { return; }
                        last_path = None;
                        trying_since = time::Instant::now();
                        continue;
                    }
                    reason = connection.closed() => reason,
                    _ = relay.receive_manifests(connection) => connection.closed().await,
                    _ = async {
                        relay.exchange_key(connection).await;
                        std::future::pending::<()>().await;
                    } => unreachable!(),
                };
                trying_since = time::Instant::now();
                CallFailureKind::from_net(&connection.closed_error(reason)).status()
            }
            Err(error) => error.status(),
        };
        // In the background, a dropped connection waits for the app to come back
        // (Android cuts the network of apps it has put aside) instead of retrying.
        let foreground = book.state.lock().unwrap().foreground;
        // Just back, or just dropped: keep trying quietly before saying offline.
        let quiet = foreground && kind == Offline && trying_since.elapsed() < OFFLINE_AFTER;
        update(
            &book,
            &link,
            Link::down(if quiet { Connecting } else { kind }),
        );
        tokio::select! {
            wake = signal.changed() => {
                if wake.is_err() { return; }
                retry = Duration::from_secs(1);
                last_path = None;
                trying_since = time::Instant::now();
            }
            _ = time::sleep(if quiet { QUIET_RETRY } else { retry }), if kind == Offline && foreground => {
                if !quiet {
                    retry = (retry * 2).min(RETRY_MAX);
                }
            }
        }
    }
}

/// Search the computer's direct routes and, after a short head start, its relay
/// at the same time; the first to connect is used. A direct route on the same
/// network wins its head start; on mobile data, where saved LAN addresses never
/// answer, the relay no longer waits for every direct try to time out. When the
/// relay worked last and the network has not changed, it starts at once.
async fn race(
    caller: &Caller,
    relay: &RelayState,
    record: &PeerRecord,
    pin: PublicKey,
    last: Option<MobileConnectionPath>,
    timer: &crate::perf::Timer,
) -> Result<(Connection, MobileConnectionPath, bool), CallFailureKind> {
    let head_start = if last == Some(MobileConnectionPath::Relay) {
        Duration::ZERO
    } else {
        DIRECT_HEAD_START
    };
    first_path(
        async {
            caller
                .search(candidates(record), pin)
                .await
                .map(|(connection, _)| connection)
        },
        relay.reconnect(caller, pin, &record.routes),
        head_start,
        timer,
    )
    .await
}

/// The first of a direct try and a relay try (started `head_start` later) to
/// connect. Only a computer that answered and refused ends it early; a direct route
/// that timed out leaves the relay to finish.
async fn first_path<C>(
    direct: impl Future<Output = Result<C, NetError>>,
    relayed: impl Future<Output = Result<C, NetError>>,
    head_start: Duration,
    timer: &crate::perf::Timer,
) -> Result<(C, MobileConnectionPath, bool), CallFailureKind> {
    // The relay starts after the head start, or as soon as the direct search fails.
    let direct_done = tokio::sync::Notify::new();
    let relayed = async {
        tokio::select! {
            _ = time::sleep(head_start) => {}
            _ = direct_done.notified() => {}
        }
        relayed.await
    };
    tokio::pin!(direct, relayed);
    let mut direct_failed: Option<CallFailureKind> = None;
    let mut relay_failed: Option<CallFailureKind> = None;
    loop {
        tokio::select! {
            result = &mut direct, if direct_failed.is_none() => match result {
                Ok(connection) => {
                    timer.note("direct");
                    return Ok((connection, MobileConnectionPath::Direct, false));
                }
                Err(error) => {
                    let kind = CallFailureKind::from_net(&error);
                    timer.mark("direct failed");
                    // A computer that answered and refused decides; do not go around it.
                    // A route that did not answer in time (a saved LAN address on mobile
                    // data) is only unreachable: the relay may still work.
                    if matches!(
                        kind,
                        CallFailureKind::AccessDenied
                            | CallFailureKind::UpdateNeeded
                            | CallFailureKind::Busy
                    ) {
                        return Err(kind);
                    }
                    direct_failed = Some(kind);
                    direct_done.notify_one();
                    if let Some(kind) = relay_failed {
                        return Err(kind);
                    }
                }
            },
            result = &mut relayed, if relay_failed.is_none() => match result {
                Ok(connection) => {
                    timer.note("relay");
                    return Ok((connection, MobileConnectionPath::Relay, direct_failed.is_some()));
                }
                Err(error) => {
                    let kind = CallFailureKind::from_net(&error);
                    timer.mark("relay failed");
                    // Both failed: the relay's reason, as before.
                    if direct_failed.is_some() {
                        return Err(kind);
                    }
                    relay_failed = Some(kind);
                }
            },
        }
    }
}

async fn open(
    caller: &Caller,
    relay: &RelayState,
    record: &PeerRecord,
    pin: PublicKey,
    name: &str,
    last: Option<MobileConnectionPath>,
    timer: &crate::perf::Timer,
) -> Result<(Connection, Hello, MobileConnectionPath, bool), CallFailureKind> {
    let (connection, path, direct_failed) = race(caller, relay, record, pin, last, timer).await?;
    timer.mark("secure");
    let app_hello = hello::exchange(&connection, name)
        .await
        .map_err(|error| match error {
            PairingError::NeedsUpdate => CallFailureKind::UpdateNeeded,
            PairingError::NotAuthorized => CallFailureKind::AccessDenied,
            PairingError::Busy => CallFailureKind::Busy,
            _ => CallFailureKind::Offline,
        })?;
    if caller.is_reopening(&connection) {
        caller
            .reopened(&connection)
            .map_err(|error| CallFailureKind::from_net(&error))?;
    }
    Ok((connection, app_hello, path, direct_failed))
}

#[cfg(test)]
mod race_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    async fn after<T>(at: u64, value: Result<T, NetError>) -> Result<T, NetError> {
        time::sleep(Duration::from_millis(at)).await;
        value
    }

    async fn pick(
        direct: impl Future<Output = Result<&'static str, NetError>>,
        relay: impl Future<Output = Result<&'static str, NetError>>,
        head_start: u64,
    ) -> Result<(&'static str, MobileConnectionPath, bool), CallFailureKind> {
        let timer = crate::perf::Timer::start("connect test", "");
        first_path(direct, relay, Duration::from_millis(head_start), &timer).await
    }

    #[tokio::test(start_paused = true)]
    async fn a_direct_route_that_times_out_leaves_the_relay_to_connect() {
        let picked = pick(
            after(2000, Err(NetError::Timeout("TCP connect"))),
            after(900, Ok("relay")),
            300,
        )
        .await;
        assert_eq!(picked, Ok(("relay", MobileConnectionPath::Relay, false)));
        // The relay is slower than the direct timeout (a slow link): still the relay.
        let picked = pick(
            after(500, Err(NetError::Timeout("TCP connect"))),
            after(2500, Ok("relay")),
            300,
        )
        .await;
        assert_eq!(picked, Ok(("relay", MobileConnectionPath::Relay, true)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_direct_route_wins_its_head_start_and_the_relay_is_never_dialled() {
        let dialled = AtomicBool::new(false);
        let relay = async {
            dialled.store(true, Ordering::SeqCst);
            Ok("relay")
        };
        let picked = pick(after(40, Ok("direct")), relay, 300).await;
        assert_eq!(picked, Ok(("direct", MobileConnectionPath::Direct, false)));
        assert!(!dialled.load(Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn a_direct_search_that_fails_fast_starts_the_relay_at_once() {
        let started = time::Instant::now();
        let picked = pick(
            after(20, Err(NetError::Timeout("TCP connect"))),
            after(100, Ok("relay")),
            300,
        )
        .await;
        assert_eq!(picked, Ok(("relay", MobileConnectionPath::Relay, true)));
        assert_eq!(started.elapsed(), Duration::from_millis(120));
    }

    #[tokio::test(start_paused = true)]
    async fn a_refusal_from_the_computer_is_not_routed_around() {
        // The computer answered and said it is busy.
        let picked = pick(
            after(100, Err(NetError::StreamLimit)),
            after(400, Ok("relay")),
            300,
        )
        .await;
        assert_eq!(picked, Err(CallFailureKind::Busy));
    }
}

#[cfg(test)]
mod reach_tests {
    #[test]
    fn routes_read_as_network_tunnel_or_relay_and_show_only_the_host() {
        let cases = [
            (
                "tcp://192.168.1.20:47100",
                Some(("network", "192.168.1.20:47100")),
            ),
            (
                "wss://studio.example.net/mousse",
                Some(("tunnel", "studio.example.net")),
            ),
            (
                "relay://relay.example.net:443/a2V5/aGFuZGxl",
                Some(("relay", "relay.example.net:443")),
            ),
            ("mdns:studio", None),
            ("relay:///nothing", None),
        ];
        for (hint, expected) in cases {
            let got = super::reach_of(hint);
            assert_eq!(
                got.as_ref()
                    .map(|(kind, host)| (kind.as_str(), host.as_str())),
                expected,
                "{hint}"
            );
        }
    }
}
