//! A computer reached through a real `mousse-relay` moves to its direct address once
//! the phone finds it, keeps a write in flight, falls back to the relay when the
//! direct path ends, and does not come straight back to one that keeps dropping. An
//! address that answers as another computer is never used.
//!
//! The direct listener is on loopback, which debug builds class as the same network.
#![cfg(debug_assertions)]

use mousse_mobile_core::{
    ComputerStatusKind, IdentityError, InvitationArrival, LocalNetworkBrowse, LocalNetworkBrowser,
    LocalNetworkOutcome, MobileConnectionInfo, MobileConnectionPath, MobileDirectKind,
    MobileDirectProblem, MobileIdentity, MobilePairing, MobilePathChange, MobileSessions,
    PairingStep, PlatformIdentitySigner,
};
use mousse_net_core::{
    grants::OwnerRef,
    identity::SoftwareKey,
    mux::PriorityClass,
    pairing::{CpaceExchangeFactory, InvitationKind},
    relay::{RelayClientKey, RelayLimits},
    relay_endpoint::{decode_keys_request, encode_keys_answer, RelayEndpoint, RelayRoute},
    ErrorCode,
};
use mousse_net_io::{
    pipe::accept_tcp,
    relay::{AllowSet, Proof, RelayAddr, TargetEvent, TargetLink},
    rng::{os_rng, random_bytes},
    store::hex,
    Connection, Host, HostConfig, HostEvent, Limits, ListenerKind, MuxStream, SystemClock,
};
use serde_json::{json, Value};
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{sleep, timeout},
};

const WAIT: Duration = Duration::from_secs(20);

struct Key(SoftwareKey);

impl PlatformIdentitySigner for Key {
    fn public_key_sec1(&self) -> Result<Vec<u8>, IdentityError> {
        Ok(self.0.public_key().as_bytes().to_vec())
    }

    fn sign_der(&self, record: Vec<u8>) -> Result<Vec<u8>, IdentityError> {
        Ok(self.0.sign_raw(&record).to_der())
    }
}

/// Which way a connection reached the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Via {
    Direct,
    Relay,
}

/// A write the desktop carried out, and the way it came.
type Writes = Arc<Mutex<Vec<(String, Via)>>>;

/// A real engine host with a direct listener that can be shut and opened again on
/// the same port, and a registration on a real relay.
struct Desktop {
    host: Host,
    events: mpsc::UnboundedReceiver<HostEvent>,
    allow: watch::Sender<AllowSet>,
    writes: Writes,
    address: SocketAddr,
    door: Option<JoinHandle<()>>,
    direct: Arc<Mutex<Vec<Arc<Connection>>>>,
    relayed: Arc<Mutex<Vec<Arc<Connection>>>>,
}

impl Desktop {
    async fn start() -> Self {
        let (host, events) = Host::new(
            Arc::new(SoftwareKey::generate(&mut os_rng())),
            HostConfig {
                name: "Desktop".into(),
                state_dir: None,
                owner: OwnerRef::from_bytes([1; 16]),
                limits: Limits::DEFAULT,
                clock: Arc::new(SystemClock::new()),
                ticket_identity: None,
                streams: None,
            },
            CpaceExchangeFactory,
        )
        .unwrap();
        let (allow, _) = watch::channel(AllowSet {
            callers: Vec::new(),
            invitations: Vec::new(),
        });
        let address = TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap()
            .local_addr()
            .unwrap();
        let mut desktop = Self {
            host,
            events,
            allow,
            writes: Writes::default(),
            address,
            door: None,
            direct: Default::default(),
            relayed: Default::default(),
        };
        desktop.open().await;
        desktop
    }

    fn pin(&self) -> String {
        hex(self.host.identity().as_bytes())
    }

    /// Listen on the direct address.
    async fn open(&mut self) {
        let listener = TcpListener::bind(self.address).await.unwrap();
        let (host, allow, writes, live) = (
            self.host.clone(),
            self.allow.clone(),
            self.writes.clone(),
            self.direct.clone(),
        );
        self.door = Some(tokio::spawn(async move {
            while let Ok((pipe, from)) = accept_tcp(&listener).await {
                let Ok(slot) = host.admit(ListenerKind::Tcp, Some(from.ip())) else {
                    continue;
                };
                let (host, allow, writes, live) =
                    (host.clone(), allow.clone(), writes.clone(), live.clone());
                tokio::spawn(async move {
                    if let Ok(connection) = host.accept_admitted(pipe, slot).await {
                        let connection = Arc::new(connection);
                        live.lock().unwrap().push(connection.clone());
                        serve(connection, Via::Direct, allow, writes).await;
                    }
                });
            }
        }));
    }

    /// Stop listening and end every direct connection, as a desktop that left the
    /// network.
    fn shut(&mut self) {
        if let Some(door) = self.door.take() {
            door.abort();
        }
        self.drop_direct();
    }

    /// End every direct connection but keep listening: a LAN path that keeps dropping.
    fn drop_direct(&self) {
        for connection in self.direct.lock().unwrap().drain(..) {
            connection.close(ErrorCode::Cancelled);
        }
    }

    /// Register on the relay and serve the connections it brings.
    async fn register(&self, relay: &Relay) -> String {
        let registration = Arc::new(RelayClientKey::new(SoftwareKey::generate(&mut os_rng())));
        relay
            .state
            .update(
                mousse_net_core::time::UnixTime(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_secs(),
                ),
                |lists| {
                    lists
                        .authorized
                        .push(mousse_net_core::relay::machine::AuthorizedKey::listed(
                            registration.fingerprint(),
                        ))
                },
            )
            .unwrap();
        sleep(Duration::from_millis(300)).await;
        let link = TargetLink::register(
            &RelayAddr {
                addr: relay.running.local_addr,
                name: None,
            },
            relay.running.relay_id,
            registration,
            Proof::Register,
            Duration::from_secs(10),
        )
        .await
        .unwrap();
        let handle = link.handle();
        let (commands_tx, commands) = mpsc::unbounded_channel();
        std::mem::forget(commands_tx);
        let (events_tx, mut events) = mpsc::unbounded_channel();
        tokio::spawn(link.run(
            self.allow.subscribe(),
            commands,
            events_tx,
            Duration::from_secs(10),
            Duration::from_secs(60),
            64,
        ));
        let (host, allow, writes, live) = (
            self.host.clone(),
            self.allow.clone(),
            self.writes.clone(),
            self.relayed.clone(),
        );
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                if let TargetEvent::Incoming { pipe, .. } = event {
                    let (host, allow, writes, live) =
                        (host.clone(), allow.clone(), writes.clone(), live.clone());
                    tokio::spawn(async move {
                        if let Ok(connection) = host.accept(pipe).await {
                            let connection = Arc::new(connection);
                            live.lock().unwrap().push(connection.clone());
                            serve(connection, Via::Relay, allow, writes).await;
                        }
                    });
                }
            }
        });
        RelayRoute {
            endpoint: RelayEndpoint::parse(&relay.running.local_addr.to_string()).unwrap(),
            relay: relay.running.relay_id,
            handle,
        }
        .to_hint()
    }
}

async fn read_frame(reader: &mut mousse_net_io::StreamReader) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        if data.len() >= 4 {
            let size = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
            if data.len() >= size + 4 {
                return Some(data[4..size + 4].to_vec());
            }
        }
        data.extend(reader.read().await.ok()??);
    }
}

fn frame(bytes: &[u8]) -> Vec<u8> {
    let mut framed = (bytes.len() as u32).to_be_bytes().to_vec();
    framed.extend_from_slice(bytes);
    framed
}

async fn serve(
    connection: Arc<Connection>,
    via: Via,
    allow: watch::Sender<AllowSet>,
    writes: Writes,
) {
    while let Some(stream) = connection.accept_stream().await {
        let (allow, writes) = (allow.clone(), writes.clone());
        tokio::spawn(async move {
            match stream.label() {
                "mousse.hello" => hello(stream).await,
                "mousse-keys" => keys(stream, allow).await,
                "mousse.rpc" => write(stream, via, writes).await,
                _ => {}
            }
        });
    }
}

async fn hello(stream: MuxStream) {
    let (mut reader, writer) = stream.split();
    if read_frame(&mut reader).await.is_some() {
        let answer =
            json!({"t":"hello","proto":1,"name":"Desktop","features":["one-way"],"role":"owner"});
        let _ = writer.write(&frame(answer.to_string().as_bytes())).await;
        writer.finish();
    }
}

/// The phone enrolls its relay caller key; the desktop lets it call through the relay.
async fn keys(stream: MuxStream, allow: watch::Sender<AllowSet>) {
    let (mut reader, writer) = stream.split();
    let Some(request) = read_frame(&mut reader).await else {
        return;
    };
    let Ok(key) = decode_keys_request(&request) else {
        return;
    };
    allow.send_modify(|set| {
        let print = key.fingerprint();
        if !set.callers.contains(&print) {
            set.callers.push(print);
        }
    });
    let _ = writer.write(&frame(&encode_keys_answer(&[7; 32]))).await;
    writer.finish();
}

/// `{"id", "wait_ms"}`: carry out the write after `wait_ms`, then answer.
async fn write(stream: MuxStream, via: Via, writes: Writes) {
    let (mut reader, writer) = stream.split();
    let Some(request) = read_frame(&mut reader).await else {
        return;
    };
    let request: Value = serde_json::from_slice(&request).unwrap();
    sleep(Duration::from_millis(
        request["wait_ms"].as_u64().unwrap_or(0),
    ))
    .await;
    let id = request["id"].as_str().unwrap().to_owned();
    writes.lock().unwrap().push((id.clone(), via));
    let _ = writer
        .write(&frame(json!({"done": id}).to_string().as_bytes()))
        .await;
    writer.finish();
}

struct Relay {
    running: mousse_relay::server::Running,
    state: mousse_relay::state::StateDir,
    path: PathBuf,
}

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

async fn relay() -> Relay {
    use mousse_relay::{server, state::StateDir};
    let path =
        std::env::temp_dir().join(format!("mousse-direct-relay-{}", hex(&random_bytes::<8>())));
    let state = StateDir::init(&path, "127.0.0.1:443", &mut mousse_relay::os_rng()).unwrap();
    let running = server::start(server::ServerConfig {
        state: state.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        limits: RelayLimits::DEFAULT
            .with_overrides(&[("RELAY_STATE_POLL_MS", 100)])
            .unwrap(),
        hosted: None,
    })
    .await
    .unwrap();
    Relay {
        running,
        state,
        path,
    }
}

/// The app's local-network browse, answering with whatever the test sets.
#[derive(Default)]
struct Browser(Mutex<Vec<String>>);

struct Browse(Arc<Browser>);

impl LocalNetworkBrowser for Browse {
    /// As the apps do: report what resolves at once, finish when the wait is over.
    fn browse(&self, wait_ms: u32, results: Arc<LocalNetworkBrowse>) {
        results.found(self.0 .0.lock().unwrap().clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(wait_ms.into()));
            results.finish(LocalNetworkOutcome::Done);
        });
    }
}

struct Phone {
    home: PathBuf,
    key: SoftwareKey,
}

impl Phone {
    fn new() -> Self {
        let home = std::env::temp_dir().join(hex(&random_bytes::<16>()));
        std::fs::create_dir(&home).unwrap();
        Self {
            home,
            key: SoftwareKey::generate(&mut os_rng()),
        }
    }

    fn identity(&self) -> Arc<MobileIdentity> {
        MobileIdentity::new(
            Box::new(Key(self.key.clone())),
            self.home.to_str().unwrap().into(),
        )
        .unwrap()
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// Pair in person over the direct address, enroll the relay key on a first
/// connection, then keep only the relay route: what a phone paired with a "Your own
/// relay" invitation has.
async fn paired_through_relay_only(desktop: &mut Desktop, phone: &Phone, relay: &str) {
    let ticket = desktop
        .host
        .invite(
            InvitationKind::InPerson,
            vec!["mdns:desk".to_owned(), relay.to_owned()],
        )
        .unwrap();
    let attempt = MobilePairing::new(phone.identity())
        .unwrap()
        .start_invitation(
            format!("mousse://pair?n=Desktop#{}", ticket.fragment),
            InvitationArrival::InAppScan,
            "Phone".into(),
        )
        .unwrap();
    attempt.update_discovery("desk".into(), vec![desktop.address.to_string()]);
    let request = timeout(WAIT, async {
        loop {
            if let HostEvent::ApprovalRequested(request) = desktop.events.recv().await.unwrap() {
                return request;
            }
        }
    })
    .await
    .unwrap();
    desktop.host.approve(&request).unwrap();
    timeout(WAIT, async {
        let mut status = attempt.status();
        while !matches!(status.step, PairingStep::Paired { .. }) {
            assert!(
                !matches!(status.step, PairingStep::Failed { .. }),
                "{:?}",
                status.step
            );
            status = attempt.next_status(status.revision).await;
        }
    })
    .await
    .unwrap();
    // A first connection enrolls the phone's relay key.
    let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    timeout(WAIT, async {
        while desktop.allow.borrow().callers.is_empty() {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("relay key enrolled");
    sessions.set_foreground(false).unwrap();
    drop(sessions);
    phone
        .identity()
        .peers()
        .update(|peers| {
            for peer in peers.iter_mut() {
                peer.last_route = None;
                peer.addresses.clear();
                peer.routes
                    .retain(|route| RelayRoute::parse_hint(route).is_some());
            }
        })
        .unwrap();
}

fn link(sessions: &MobileSessions, pin: &str) -> Option<MobileConnectionInfo> {
    sessions
        .connections()
        .into_iter()
        .find(|link| link.identity == pin)
}

/// Wait until the computer's link is `ready`; how long that took.
async fn until(
    sessions: &MobileSessions,
    pin: &str,
    what: &str,
    ready: impl Fn(&MobileConnectionInfo) -> bool,
) -> Duration {
    let started = Instant::now();
    timeout(WAIT, async {
        loop {
            if link(sessions, pin).is_some_and(|link| ready(&link)) {
                return;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}: {:?}", link(sessions, pin)));
    started.elapsed()
}

fn on(path: MobileConnectionPath) -> impl Fn(&MobileConnectionInfo) -> bool {
    move |link| link.kind == ComputerStatusKind::Online && link.path == Some(path)
}

/// Send one write that the desktop carries out after `wait_ms`.
async fn send(
    sessions: &MobileSessions,
    pin: &str,
    id: &str,
    wait_ms: u64,
) -> Result<Value, String> {
    let request = json!({"id": id, "wait_ms": wait_ms}).to_string();
    sessions
        .call(pin, true, |connection| async move {
            let stream = connection
                .open_stream(PriorityClass::Interactive, "mousse.rpc")
                .await?;
            let (mut reader, writer) = stream.split();
            writer.write(&frame(request.as_bytes())).await?;
            writer.finish();
            let answer = read_frame(&mut reader)
                .await
                .ok_or(mousse_net_io::NetError::Timeout("answer"))?;
            Ok(serde_json::from_slice::<Value>(&answer).unwrap())
        })
        .await
        .map_err(|failure| format!("{:?}", failure.kind))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_relayed_computer_moves_to_its_lan_address_keeps_a_write_and_falls_back() {
    let relay = relay().await;
    let mut desktop = Desktop::start().await;
    let hint = desktop.register(&relay).await;
    let phone = Phone::new();
    paired_through_relay_only(&mut desktop, &phone, &hint).await;
    let pin = desktop.pin();

    // At home, but the desktop is not listening on the network yet.
    desktop.shut();
    let browser = Arc::new(Browser::default());
    *browser.0.lock().unwrap() = vec![desktop.address.to_string()];
    let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    sessions.set_local_network_browser(Box::new(Browse(browser.clone())));
    sessions.set_foreground(true).unwrap();
    until(
        &sessions,
        &pin,
        "on the relay",
        on(MobileConnectionPath::Relay),
    )
    .await;
    // The address was found and dialled, and did not answer: it is never said to
    // be missing, even while the browse is still listening.
    until(&sessions, &pin, "no answer", |link| {
        assert_ne!(link.direct_problem, Some(MobileDirectProblem::NoAddress));
        link.direct_problem == Some(MobileDirectProblem::NoAnswer)
    })
    .await;

    // A write is under way through the relay when the desktop starts listening.
    let slow = tokio::spawn({
        let (sessions, pin) = (sessions.clone(), pin.clone());
        async move { send(&sessions, &pin, "during the move", 1500).await }
    });
    sleep(Duration::from_millis(100)).await;
    desktop.open().await;
    sessions.look_for_direct();
    let moved = until(&sessions, &pin, "direct", on(MobileConnectionPath::Direct)).await;
    eprintln!("relay to direct after asking: {moved:?}");
    assert!(moved < Duration::from_secs(3), "{moved:?}");
    let now = link(&sessions, &pin).unwrap();
    assert_eq!(now.direct_kind, Some(MobileDirectKind::SameNetwork));
    assert_eq!(now.change, Some(MobilePathChange::FoundDirect));
    assert_eq!(now.direct_problem, None);
    assert!(now.changed_at_ms.is_some());

    // The write in flight finished where it started, once; the next one goes direct.
    assert_eq!(slow.await.unwrap(), Ok(json!({"done": "during the move"})));
    assert_eq!(
        send(&sessions, &pin, "after the move", 0).await,
        Ok(json!({"done": "after the move"}))
    );
    assert_eq!(
        *desktop.writes.lock().unwrap(),
        [
            ("during the move".to_owned(), Via::Relay),
            ("after the move".to_owned(), Via::Direct)
        ]
    );
    // Then the relayed path is replaced.
    timeout(WAIT, async {
        loop {
            let open = desktop
                .relayed
                .lock()
                .unwrap()
                .iter()
                .filter(|connection| !connection.is_closing())
                .count();
            if open == 0 {
                return;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the relayed path closes after the move");

    // The desktop leaves the network: back through the relay at once.
    desktop.shut();
    let back = until(
        &sessions,
        &pin,
        "relay again",
        on(MobileConnectionPath::Relay),
    )
    .await;
    eprintln!("direct to relay after the direct path ended: {back:?}");
    assert!(back < Duration::from_secs(2), "{back:?}");
    let now = link(&sessions, &pin).unwrap();
    assert_eq!(now.change, Some(MobilePathChange::DirectLost));
    // That direct path lasted seconds: it is not taken again straight away.
    assert_eq!(now.direct_problem, Some(MobileDirectProblem::Unstable));
    assert_eq!(
        send(&sessions, &pin, "on the relay", 0).await,
        Ok(json!({"done": "on the relay"}))
    );
    desktop.open().await;
    // Coming back to the foreground does not cut the hold short.
    sessions.set_foreground(false).unwrap();
    sessions.set_foreground(true).unwrap();
    sleep(Duration::from_secs(3)).await;
    assert!(on(MobileConnectionPath::Relay)(
        &link(&sessions, &pin).unwrap()
    ));
    assert_eq!(
        desktop.writes.lock().unwrap().last(),
        Some(&("on the relay".to_owned(), Via::Relay))
    );
    // The person asking does.
    sessions.look_for_direct();
    until(
        &sessions,
        &pin,
        "direct when asked",
        on(MobileConnectionPath::Direct),
    )
    .await;
    sessions.set_foreground(false).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lan_path_that_keeps_dropping_is_not_dialled_again_until_its_hold_ends() {
    let relay = relay().await;
    let mut desktop = Desktop::start().await;
    let hint = desktop.register(&relay).await;
    let phone = Phone::new();
    paired_through_relay_only(&mut desktop, &phone, &hint).await;
    let pin = desktop.pin();
    let browser = Arc::new(Browser::default());
    *browser.0.lock().unwrap() = vec![desktop.address.to_string()];
    let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    sessions.set_local_network_browser(Box::new(Browse(browser.clone())));
    sessions.set_foreground(true).unwrap();
    until(&sessions, &pin, "direct", on(MobileConnectionPath::Direct)).await;
    // The desktop still answers on the LAN, but its connections keep dying.
    for round in 0..3 {
        desktop.drop_direct();
        until(&sessions, &pin, "relay after the drop", |link| {
            on(MobileConnectionPath::Relay)(link)
                && link.direct_problem == Some(MobileDirectProblem::Unstable)
        })
        .await;
        sleep(Duration::from_millis(500)).await;
        let now = link(&sessions, &pin).unwrap();
        assert!(
            on(MobileConnectionPath::Relay)(&now),
            "round {round}: {now:?}"
        );
        assert!(
            desktop.direct.lock().unwrap().is_empty(),
            "round {round}: dialled again"
        );
        // Only the person asking takes it again.
        sessions.look_for_direct();
        until(
            &sessions,
            &pin,
            "direct when asked",
            on(MobileConnectionPath::Direct),
        )
        .await;
    }
    sessions.set_foreground(false).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_address_that_answers_as_another_computer_is_never_used() {
    let relay = relay().await;
    let mut desktop = Desktop::start().await;
    let hint = desktop.register(&relay).await;
    let phone = Phone::new();
    paired_through_relay_only(&mut desktop, &phone, &hint).await;
    let pin = desktop.pin();
    desktop.shut();
    // Another Mousse computer on the same network answers where the browse points.
    let stranger = Desktop::start().await;
    let browser = Arc::new(Browser::default());
    *browser.0.lock().unwrap() = vec![stranger.address.to_string()];
    let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    sessions.set_local_network_browser(Box::new(Browse(browser.clone())));
    sessions.set_foreground(true).unwrap();
    until(
        &sessions,
        &pin,
        "on the relay",
        on(MobileConnectionPath::Relay),
    )
    .await;
    sessions.look_for_direct();
    // The browse found an address and is still listening for the rest of its wait;
    // failing to reach it must report "no answer", never "not found".
    until(&sessions, &pin, "no answer", |link| {
        assert_ne!(link.direct_problem, Some(MobileDirectProblem::NoAddress));
        link.direct_problem == Some(MobileDirectProblem::NoAnswer)
    })
    .await;
    sleep(Duration::from_secs(2)).await;
    let now = link(&sessions, &pin).unwrap();
    assert!(on(MobileConnectionPath::Relay)(&now), "{now:?}");
    assert!(
        stranger.direct.lock().unwrap().is_empty(),
        "no session with the stranger"
    );

    // Control: the same search with the right computer's address moves.
    desktop.open().await;
    *browser.0.lock().unwrap() = vec![stranger.address.to_string(), desktop.address.to_string()];
    sessions.look_for_direct();
    until(&sessions, &pin, "direct", on(MobileConnectionPath::Direct)).await;
    sessions.set_foreground(false).unwrap();
}
