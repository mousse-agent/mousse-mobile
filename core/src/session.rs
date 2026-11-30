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

#[derive(Clone)]
struct Link {
    kind: ComputerStatusKind,
    connection: Option<Arc<AppConnection>>,
}

impl Link {
    fn down(kind: ComputerStatusKind) -> Self {
        Self {
            kind,
            connection: None,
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
                    workers: BTreeMap::new(),
                }),
                statuses,
            }),
        });
        identity.remember_sessions(&sessions);
        Ok(sessions)
    }

    pub fn set_foreground(&self, foreground: bool) -> Result<(), PairingError> {
        let mut state = self.book.state.lock().unwrap();
        if state.foreground == foreground {
            return Ok(());
        }
        state.foreground = foreground;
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
        gone(self.identity.relay().forget(&pin))?;
        gone(crate::app_session::home_cache::forget(
            &crate::app_session::home_cache::root(&self.identity.sandbox),
            &computer,
        ))?;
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
        let peers = self.identity.peers().load()?;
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
                    self.caller.clone(),
                    self.identity.relay().clone(),
                    self.name.clone(),
                    record.clone(),
                    signal,
                    link.clone(),
                    self.book.clone(),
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
        self.book.publish(state);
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
    loop {
        if signal.has_changed().is_err() {
            return;
        }
        signal.borrow_and_update();
        update(&book, &link, Link::down(Connecting));
        let opened = tokio::select! {
            biased;
            wake = signal.changed() => {
                if wake.is_err() { return; }
                retry = Duration::from_secs(1);
                continue;
            }
            result = open(&caller, &relay, &record, pin, &name) => result,
        };
        let kind = match opened {
            Ok((transport, hello)) => {
                retry = Duration::from_secs(1);
                let app = Arc::new(AppConnection::new(transport, hello));
                let connection = &app.transport;
                update(
                    &book,
                    &link,
                    Link {
                        kind: Online,
                        connection: Some(app.clone()),
                    },
                );
                let reason = tokio::select! {
                    biased;
                    wake = signal.changed() => {
                        connection.close(ErrorCode::Cancelled);
                        update(&book, &link, Link::down(Connecting));
                        if wake.is_err() { return; }
                        continue;
                    }
                    reason = connection.closed() => reason,
                    _ = relay.receive_manifests(connection) => connection.closed().await,
                    _ = async {
                        relay.exchange_key(connection).await;
                        std::future::pending::<()>().await;
                    } => unreachable!(),
                };
                CallFailureKind::from_net(&connection.closed_error(reason)).status()
            }
            Err(error) => error.status(),
        };
        update(&book, &link, Link::down(kind));
        tokio::select! {
            wake = signal.changed() => {
                if wake.is_err() { return; }
                retry = Duration::from_secs(1);
            }
            _ = time::sleep(retry), if kind == Offline => {
                retry = (retry * 2).min(RETRY_MAX);
            }
        }
    }
}

async fn open(
    caller: &Caller,
    relay: &RelayState,
    record: &PeerRecord,
    pin: PublicKey,
    name: &str,
) -> Result<(Connection, Hello), CallFailureKind> {
    let connection = match caller.search(candidates(record), pin).await {
        Ok((connection, _)) => connection,
        Err(error) => {
            let kind = CallFailureKind::from_net(&error);
            if kind != CallFailureKind::Offline {
                return Err(kind);
            }
            relay
                .reconnect(caller, pin, &record.routes)
                .await
                .map_err(|error| CallFailureKind::from_net(&error))?
        }
    };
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
    Ok((connection, app_hello))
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
