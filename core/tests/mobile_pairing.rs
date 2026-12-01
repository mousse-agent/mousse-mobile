//! Real engine host and TLS over TCP, with a hand-authored desktop hello
//! peer. The public core methods here are the same ones UniFFI exports.
#![cfg(debug_assertions)]

use base64ct::{Base64, Encoding};
use mousse_mobile_core::{
    CallFailureKind, ComputerStatusKind, IdentityError, InvitationArrival, MobileBotCardKind,
    MobileBotView, MobileBots, MobileComposer, MobileHome, MobileHomeView, MobileIdentity,
    MobilePairing, MobileSessions, MobileThread, PairingAttempt, PairingError, PairingStep,
    PlatformIdentitySigner,
};
use mousse_net_core::{
    grants::{OwnerRef, Role},
    identity::SoftwareKey,
    pairing::{ApprovalEnd, CpaceExchangeFactory, InvitationKind},
};
use mousse_net_io::{
    pipe::{accept_tcp, route_from_addr, route_uri},
    rng::{os_rng, random_bytes},
    store::{hex, short_id},
    DirectEvent, Host, HostConfig, HostEvent, Limits, ListenerKind, SystemClock,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{net::TcpListener, sync::mpsc, task::JoinHandle, time::timeout};

const WAIT: Duration = Duration::from_secs(10);

struct Key(SoftwareKey);

impl PlatformIdentitySigner for Key {
    fn public_key_sec1(&self) -> Result<Vec<u8>, IdentityError> {
        Ok(self.0.public_key().as_bytes().to_vec())
    }

    fn sign_der(&self, record: Vec<u8>) -> Result<Vec<u8>, IdentityError> {
        Ok(self.0.sign_raw(&record).to_der())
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

    fn engine(&self) -> Arc<MobilePairing> {
        MobilePairing::new(self.identity()).unwrap()
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

type Calls = Arc<dyn Fn(Value) -> Option<Value> + Send + Sync>;
/// One frame queue per bot chat subscription, taken in the order they open.
type Frames = Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<mpsc::UnboundedReceiver<Vec<u8>>>>>;

#[derive(Clone)]
enum RpcFixture {
    Send(Arc<LostReply>),
    Actions(Calls),
    /// Calls, and the frames a bot chat subscription receives, in order.
    Bot(Calls, Frames),
}

impl RpcFixture {
    /// Forward the queued frames to one bot chat subscription until the phone ends it.
    async fn subscribe(&self, stream: mousse_net_io::MuxStream) {
        let Self::Bot(_, frames) = self else {
            return;
        };
        let (mut reader, writer) = stream.split();
        assert_eq!(read_rpc(&mut reader).await["t"], "subscribe");
        let Some(mut frames) = frames.lock().await.recv().await else {
            return;
        };
        loop {
            tokio::select! {
                frame = frames.recv() => match frame {
                    Some(frame) => if writer.write(&frame).await.is_err() { return },
                    None => return,
                },
                read = reader.read() => if !matches!(read, Ok(Some(_))) { return },
            }
        }
    }

    async fn handle(&self, stream: mousse_net_io::MuxStream) {
        if let Self::Send(fixture) = self {
            fixture.handle(stream).await;
            return;
        }
        let (Self::Actions(fixture) | Self::Bot(fixture, _)) = self else {
            unreachable!()
        };
        let (mut reader, writer) = stream.split();
        if let Some(reply) = fixture(read_rpc(&mut reader).await) {
            write_rpc(&writer, reply).await;
        }
        writer.finish();
    }
}

async fn read_rpc(reader: &mut mousse_net_io::StreamReader) -> Value {
    let mut frame = Vec::new();
    loop {
        frame.extend(reader.read().await.unwrap().unwrap());
        if frame.len() >= 4 {
            let size = u32::from_be_bytes(frame[..4].try_into().unwrap()) as usize;
            if frame.len() == size + 4 {
                return serde_json::from_slice(&frame[4..]).unwrap();
            }
        }
    }
}

async fn write_rpc(writer: &mousse_net_io::StreamWriter, reply: Value) {
    let reply = serde_json::to_vec(&reply).unwrap();
    let mut encoded = (reply.len() as u32).to_be_bytes().to_vec();
    encoded.extend(reply);
    writer.write(&encoded).await.unwrap();
}

struct Desktop {
    host: Host,
    address: SocketAddr,
    events: mpsc::UnboundedReceiver<HostEvent>,
    hellos: mpsc::UnboundedReceiver<Value>,
    accepting: JoinHandle<()>,
}

impl Desktop {
    async fn new() -> Self {
        Self::with_hello(
            br#"{"t":"hello","proto":1,"name":"Desktop","features":["one-way"],"role":"owner"}"#,
        )
        .await
    }

    async fn with_hello(answer: &'static [u8]) -> Self {
        Self::with_rpc(answer, None).await
    }

    async fn with_rpc(answer: &'static [u8], rpc: Option<RpcFixture>) -> Self {
        let signer = Arc::new(SoftwareKey::generate(&mut os_rng()));
        let (host, events) = Host::new(
            signer,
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
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (hello_tx, hellos) = mpsc::unbounded_channel();
        let accepting = tokio::spawn({
            let host = host.clone();
            async move {
                while let Ok((pipe, from)) = accept_tcp(&listener).await {
                    let slot = host.admit(ListenerKind::Tcp, Some(from.ip())).unwrap();
                    let host = host.clone();
                    let hello_tx = hello_tx.clone();
                    let rpc = rpc.clone();
                    tokio::spawn(async move {
                        let Ok(conn) = host.accept_admitted(pipe, slot).await else {
                            return;
                        };
                        let Some(stream) = conn.accept_stream().await else {
                            return;
                        };
                        assert_eq!(stream.label(), "mousse.hello");
                        let (mut reader, writer) = stream.split();
                        let mut data = Vec::new();
                        loop {
                            let bytes = reader.read().await.unwrap().unwrap();
                            data.extend_from_slice(&bytes);
                            if data.len() >= 4 {
                                let n = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
                                if data.len() == n + 4 {
                                    break;
                                }
                            }
                        }
                        let request = serde_json::from_slice(&data[4..]).unwrap();
                        hello_tx.send(request).unwrap();

                        // Write the desktop's reply in separate writes. Connection
                        // readers do not get to assume the mux chunks are messages.
                        writer
                            .write(&(answer.len() as u32).to_be_bytes()[..2])
                            .await
                            .unwrap();
                        writer
                            .write(&(answer.len() as u32).to_be_bytes()[2..])
                            .await
                            .unwrap();
                        writer.write(answer).await.unwrap();
                        if let Some(rpc) = rpc {
                            while let Some(stream) = conn.accept_stream().await {
                                if stream.label() == "mousse.botsub" {
                                    let rpc = rpc.clone();
                                    tokio::spawn(async move { rpc.subscribe(stream).await });
                                } else if matches!(stream.label(), "mousse.rpc" | "mousse.botrpc") {
                                    rpc.handle(stream).await;
                                }
                            }
                        } else {
                            conn.closed().await;
                        }
                    });
                }
            }
        });
        Self {
            host,
            address,
            events,
            hellos,
            accepting,
        }
    }

    fn ticket(&self, kind: InvitationKind, routes: Vec<String>) -> String {
        let created = self.host.invite(kind, routes).unwrap();
        format!("mousse://pair?n=Desktop#{}", created.fragment)
    }

    async fn event<T>(&mut self, pick: impl Fn(HostEvent) -> Option<T>) -> T {
        timeout(WAIT, async {
            loop {
                if let Some(value) = pick(self.events.recv().await.unwrap()) {
                    return value;
                }
            }
        })
        .await
        .expect("host event")
    }

    async fn check_hello(&mut self) {
        let hello = timeout(WAIT, self.hellos.recv()).await.unwrap().unwrap();
        assert_eq!(
            hello,
            json!({
                "t": "hello", "proto": 1, "name": "Phone",
                "features": ["one-way"], "deviceKind": "phone",
            })
        );
    }
}

// A TLS test peer that saves the write, then loses its answer until the
// test releases receipt reads. It deliberately counts duplicate writes.
#[derive(Default)]
struct LostReply {
    hold_reply: AtomicBool,
    release_reply: tokio::sync::Notify,
    messages: Mutex<Vec<Value>>,
    receipts_visible: AtomicBool,
    tamper_page: AtomicBool,
    bots_off: AtomicBool,
}

impl LostReply {
    async fn handle(&self, stream: mousse_net_io::MuxStream) {
        let bot = stream.label() == "mousse.botrpc";
        let (mut reader, writer) = stream.split();
        let request = read_rpc(&mut reader).await;
        if request["method"] == "bots.chat.send" || request["method"] == "routed.orchestrator.send"
        {
            assert_eq!(request["method"] == "bots.chat.send", bot);
            assert_eq!(request["id"], request["params"]["clientRequestId"]);
            assert!(request["idem"]
                .as_str()
                .unwrap()
                .ends_with(request["id"].as_str().unwrap()));
            self.messages.lock().unwrap().push(request);
            if self.hold_reply.load(Ordering::Relaxed) {
                self.release_reply.notified().await;
            }
            writer.reset(mousse_net_core::ErrorCode::Cancelled);
            return;
        }
        let saved = self
            .messages
            .lock()
            .unwrap()
            .iter()
            .any(|message| message["id"] == request["id"]);
        let reply = if request["t"] == "result.get" {
            if self.receipts_visible.load(Ordering::Relaxed) && saved {
                if bot {
                    json!({"t":"result","result":{"message":{"id":"kept"}}})
                } else {
                    json!({"t":"result","result":{"ok":true,"result":{"admitted":true,"runId":"saved-turn"}}})
                }
            } else {
                json!({"t":"error","error":{"code":"outcome_uncertain"}})
            }
        } else if request["method"] == "bridge.bot.open" {
            assert!(bot);
            if self.bots_off.load(Ordering::Relaxed) {
                json!({"t":"error","error":{"code":"forbidden","reason":"bots_off"}})
            } else {
                json!({"t":"result","result":{"kind":"bot"}})
            }
        } else if request["method"] == "bots.chat.list" {
            assert!(bot);
            json!({"t":"result","result":{"messages":[]}})
        } else if request["method"] == "routed.orchestrator.sendAccepted" {
            json!({"t":"result","result":{"ok":true,"result":{"accepted":false}}})
        } else if request["method"] == "routed.thread.messageImage" {
            let bytes = test_image_reply(b"test picture bytes");
            json!({"t":"result","result":{"ok":true,"paged":{"id":"page","pages":1,"bytes":bytes.len(),"sha256":hex(&Sha256::digest(bytes))}}})
        } else if request["method"] == "routed.page" {
            // Still valid JSON and base64, with the original length. Only
            // the owner's advertised digest distinguishes this response.
            let bytes = if self.tamper_page.load(Ordering::Relaxed) {
                test_image_reply(b"fake picture bytes")
            } else {
                test_image_reply(b"test picture bytes")
            };
            json!({"t":"result","result":{"ok":true,"result":{"data":Base64::encode_string(&bytes)}}})
        } else {
            panic!("unexpected request");
        };
        write_rpc(&writer, reply).await;
        writer.finish();
    }
}

fn test_image_reply(bytes: &[u8]) -> Vec<u8> {
    serde_json::to_vec(&json!({"ok":true,"result":{"data":Base64::encode_string(bytes)}})).unwrap()
}

#[tokio::test]
async fn lost_send_reply_is_recovered_after_cold_open_without_a_second_host_write() {
    check_lost_send_reply(false).await;
}

#[tokio::test]
async fn bot_send_requires_use_and_recovers_a_lost_reply_without_another_write() {
    check_lost_send_reply(true).await;
}

async fn check_lost_send_reply(bot: bool) {
    let phone = Phone::new();
    let identity = phone.identity();
    let sessions = MobileSessions::new(identity.clone(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    let engine = MobilePairing::new(identity).unwrap();
    let rpc = Arc::new(LostReply::default());
    let mut desktop = Desktop::with_rpc(
        br#"{"t":"hello","proto":1,"name":"Desktop","features":["one-way"]}"#,
        Some(RpcFixture::Send(rpc.clone())),
    )
    .await;
    let ticket = desktop.ticket(InvitationKind::InPerson, vec!["mdns:pair-instance".into()]);
    let attempt = engine
        .start_invitation(ticket, InvitationArrival::InAppScan, "Phone".into())
        .unwrap();
    attempt.update_discovery("pair-instance".into(), vec![desktop.address.to_string()]);
    let request = desktop
        .event(|event| match event {
            HostEvent::ApprovalRequested(request) => Some(request),
            _ => None,
        })
        .await;
    desktop.host.approve(&request).unwrap();
    observe(&attempt, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: None,
                ..
            }
        )
    })
    .await;
    let pin = hex(desktop.host.identity().as_bytes());
    wait_online(&sessions, &pin).await;
    let composer = if bot {
        let composer = MobileComposer::for_bot(sessions.clone(), pin.clone(), "bot-shared".into());
        rpc.bots_off.store(true, Ordering::Relaxed);
        let denied = timeout(WAIT, composer.clone().send("Denied message".into(), vec![]))
            .await
            .unwrap();
        assert_eq!(denied.failure, Some(CallFailureKind::AccessDenied));
        assert_eq!(
            denied.reason.as_deref(),
            Some("This computer doesn't let this device reach its bots.")
        );
        assert!(rpc.messages.lock().unwrap().is_empty());
        assert!(!composer.has_pending());
        rpc.bots_off.store(false, Ordering::Relaxed);
        composer
    } else {
        MobileComposer::new(sessions.clone(), pin.clone(), "thread".into())
    };
    use mousse_mobile_core::{held_host_rows, visible_outgoing, MobileOutgoingStatus};
    rpc.hold_reply.store(true, Ordering::Relaxed);
    composer.confirm_outgoing(vec!["turn:previous".into()]);
    let before = composer.current_outbox().revision;
    let started = std::time::Instant::now();
    let send = tokio::spawn(composer.clone().send("One message".into(), vec![]));
    let pending = timeout(WAIT, composer.next_outbox(before)).await.unwrap();
    let outgoing_after = started.elapsed();
    let row = pending.rows.last().unwrap();
    assert_eq!(row.text, "One message");
    assert_eq!(row.status, MobileOutgoingStatus::Sending);
    assert!(
        !send.is_finished(),
        "the row appears before the host answers"
    );
    let key = format!("request:{}", row.id);
    assert_eq!(
        visible_outgoing(vec![row.clone()], vec!["request:another-send".into()]).len(),
        1
    );
    assert!(visible_outgoing(vec![row.clone()], vec![key.clone()]).is_empty());

    let timeline = vec![
        vec!["turn:previous".into()],
        vec!["turn:saved-turn".into()],
        vec![],
    ];
    if !bot {
        // The authenticated transcript may arrive before the RPC reply carrying
        // its turn ID. Keep the earlier prompt and the assistant row visible.
        let dispatched = if pending.rows.last().unwrap().before_dispatch.is_some() {
            pending.clone()
        } else {
            timeout(WAIT, composer.next_outbox(pending.revision))
                .await
                .unwrap()
        };
        assert_eq!(held_host_rows(timeline.clone(), dispatched.rows), vec![1]);
    }
    rpc.release_reply.notify_one();
    let reply = timeout(WAIT, send).await.unwrap().unwrap();
    eprintln!(
        "{} direct fixture pending {:?}, lost reply and receipt checks {:?}",
        if bot { "bot" } else { "thread" },
        outgoing_after,
        started.elapsed()
    );
    assert_eq!(reply.failure, Some(CallFailureKind::MayHaveHappened));
    assert_eq!(
        composer.current_outbox().rows.last().unwrap().status,
        MobileOutgoingStatus::Failed
    );
    assert!(composer.has_pending());
    drop(composer);
    sessions.set_foreground(false).unwrap();
    drop(sessions);

    let reopened = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    reopened.set_foreground(true).unwrap();
    wait_online(&reopened, &pin).await;
    rpc.receipts_visible.store(true, Ordering::Relaxed);
    let composer = if bot {
        MobileComposer::for_bot(reopened.clone(), pin.clone(), "bot-shared".into())
    } else {
        MobileComposer::new(reopened.clone(), pin.clone(), "thread".into())
    };
    assert!(composer.has_pending());
    let reply = timeout(WAIT, composer.clone().retry()).await.unwrap();
    {
        let messages = rpc.messages.lock().unwrap();
        assert_eq!(
            messages.len(),
            1,
            "retry must never dispatch another host write"
        );
        assert_eq!(
            messages[0]["params"][if bot { "text" } else { "content" }],
            "One message"
        );
    }
    assert_eq!(reply.failure, None);
    assert!(!composer.has_pending());
    let recovered = composer.current_outbox();
    assert_eq!(recovered.rows[0].status, MobileOutgoingStatus::Sent);
    assert_eq!(recovered.rows[0].id, row.id);
    let confirmed = if bot { key } else { "turn:saved-turn".into() };
    assert!(held_host_rows(timeline, recovered.rows.clone()).is_empty());
    assert!(visible_outgoing(recovered.rows, vec![confirmed]).is_empty());

    if bot {
        return;
    }
    let media = mousse_mobile_core::MobileThreadMedia::new(reopened, pin, "thread".into());
    let item = mousse_mobile_core::MobileMedia {
        kind: mousse_mobile_core::MobileMediaKind::Picture,
        name: "picture".into(),
        index: Some(0),
        source: None,
        path: None,
        url: None,
        mime: None,
        size: None,
        note: None,
    };
    let genuine = media.clone().image("message".into(), item.clone()).await;
    assert_eq!(genuine.bytes, b"test picture bytes");
    rpc.tamper_page.store(true, Ordering::Relaxed);
    let tampered = media.image("message".into(), item).await;
    assert!(tampered.bytes.is_empty() && tampered.reason.is_some());
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.accepting.abort();
        self.host.close_all(mousse_net_core::ErrorCode::NoError);
    }
}

async fn observe(attempt: &PairingAttempt, expect: impl Fn(&PairingStep) -> bool) -> PairingStep {
    timeout(WAIT, async {
        let mut status = attempt.status();
        loop {
            if expect(&status.step) {
                return status.step;
            }
            assert!(
                !matches!(
                    status.step,
                    PairingStep::Failed { .. }
                        | PairingStep::Paired { .. }
                        | PairingStep::Cancelled
                ),
                "{:?}",
                status.step
            );
            status = attempt.next_status(status.revision).await;
        }
    })
    .await
    .expect("pairing status")
}

fn pin_is_saved(phone: &Phone, desktop: &Desktop) {
    let peers = phone.identity().peers().load().unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].pin().unwrap(), desktop.host.identity());
}

#[tokio::test]
async fn qr_requires_app_scan_and_matching_discovery_then_waits_for_allow() {
    let phone = Phone::new();
    let identity = phone.identity();
    let sessions = MobileSessions::new(identity.clone(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    let engine = MobilePairing::new(identity).unwrap();
    let mut desktop = Desktop::new().await;
    let qr = desktop.ticket(InvitationKind::InPerson, vec!["mdns:pair-instance".into()]);
    assert!(matches!(
        engine
            .clone()
            .start_invitation(qr.clone(), InvitationArrival::LinkOrPaste, "Phone".into()),
        Err(PairingError::ScanInApp)
    ));
    let details = engine
        .inspect_invitation(qr.clone(), InvitationArrival::InAppScan)
        .unwrap();
    assert_eq!(details.discovery_instances, ["pair-instance"]);
    assert!(!details.needs_code);

    // An unrelated browse result must not cause any pairing or pin.
    let unrelated = engine
        .clone()
        .start_invitation(qr.clone(), InvitationArrival::InAppScan, "Phone".into())
        .unwrap();
    unrelated.update_discovery("other-instance".into(), vec![desktop.address.to_string()]);
    observe(&unrelated, |step| {
        matches!(
            step,
            PairingStep::Failed {
                error: PairingError::NoRoute,
                ..
            }
        )
    })
    .await;
    assert!(phone.identity().peers().load().unwrap().is_empty());

    let attempt = engine
        .start_invitation(qr, InvitationArrival::InAppScan, "Phone".into())
        .unwrap();
    attempt.update_discovery("pair-instance".into(), vec![desktop.address.to_string()]);
    let request = desktop
        .event(|event| match event {
            HostEvent::ApprovalRequested(request) => Some(request),
            _ => None,
        })
        .await;
    assert_eq!(
        observe(&attempt, |step| matches!(
            step,
            PairingStep::WaitingForAllow { .. }
        ))
        .await,
        PairingStep::WaitingForAllow {
            short_id: short_id(&phone.key.public_key())
        }
    );
    assert!(phone.identity().peers().load().unwrap().is_empty());
    desktop.host.approve(&request).unwrap();
    desktop.check_hello().await;
    observe(&attempt, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: None,
                ..
            }
        )
    })
    .await;
    pin_is_saved(&phone, &desktop);

    // A saved pin is picked up without reopening the app. The host sees
    // a fresh app hello when the actual network-change entry point runs.
    let pin = hex(desktop.host.identity().as_bytes());
    wait_online(&sessions, &pin).await;
    desktop.check_hello().await;
    assert!(timeout(Duration::from_millis(100), desktop.hellos.recv())
        .await
        .is_err());
    sessions.network_changed();
    timeout(Duration::from_secs(5), desktop.check_hello())
        .await
        .unwrap();
    wait_online(&sessions, &pin).await;

    use mousse_net_core::ErrorCode;
    use mousse_net_io::NetError;
    assert_eq!(
        sessions
            .call::<(), _, _>(&pin, true, |_| async {
                Err(NetError::StreamReset(ErrorCode::RefusedStream))
            })
            .await
            .unwrap_err()
            .kind,
        CallFailureKind::Busy
    );
    assert_eq!(
        sessions
            .call::<(), _, _>(&pin, true, |_| async {
                Err(NetError::Timeout("write reply"))
            })
            .await
            .unwrap_err()
            .kind,
        CallFailureKind::MayHaveHappened
    );

    // A short trip to the background keeps the connection: coming back needs no
    // new handshake, and calls go through on the same connection.
    sessions.set_foreground(false).unwrap();
    assert_eq!(
        sessions.statuses().computers[0].kind,
        ComputerStatusKind::Online
    );
    sessions.set_foreground(true).unwrap();
    assert!(
        timeout(Duration::from_millis(500), desktop.hellos.recv())
            .await
            .is_err(),
        "a warm return opened a new connection"
    );
    assert_eq!(
        sessions.connections()[0].path,
        Some(mousse_mobile_core::MobileConnectionPath::Direct)
    );
    // Once the grace is over the connection closes and calls are refused.
    mousse_mobile_core::set_background_grace_for_tests(Duration::ZERO);
    for _ in 0..50 {
        sessions.set_foreground(false).unwrap();
        wait_for_kind(&sessions, &pin, ComputerStatusKind::Offline).await;
        assert_eq!(
            sessions
                .call::<(), _, _>(&pin, false, |_| async { panic!("offline call ran") })
                .await
                .unwrap_err()
                .kind,
            CallFailureKind::Offline
        );
        sessions.set_foreground(true).unwrap();
        wait_online(&sessions, &pin).await;
        desktop.check_hello().await;
    }
    desktop.host.deny(phone.key.public_key()).unwrap();
    wait_for_kind(&sessions, &pin, ComputerStatusKind::AccessDenied).await;
    assert_eq!(
        sessions
            .call::<(), _, _>(&pin, false, |_| async { panic!("denied call ran") })
            .await
            .unwrap_err()
            .kind,
        CallFailureKind::AccessDenied
    );
}

#[tokio::test]
async fn wrong_link_code_debits_once_and_cancelling_keeps_attempts_across_reopen() {
    let mut desktop = Desktop::new().await;
    let phone = Phone::new();
    let route = route_uri(&route_from_addr(desktop.address));
    let link = desktop.ticket(InvitationKind::SendLink, vec![route]);
    let start = |link: &str| {
        phone
            .engine()
            .start_invitation(link.into(), InvitationArrival::LinkOrPaste, "Phone".into())
            .unwrap()
    };
    let wait_code = |count, retry| {
        move |step: &PairingStep| {
            *step
                == PairingStep::NeedsCode {
                    attempts_left: count,
                    retry,
                }
        }
    };

    let attempt = start(&link);
    observe(&attempt, wait_code(3, false)).await;
    let shown_code = |event| match event {
        HostEvent::ShowCode { code, .. } => Some(code),
        _ => None,
    };
    let first = desktop.event(shown_code).await;
    assert_eq!(
        attempt.submit_code("abc".into()),
        Err(PairingError::InvalidCode)
    );
    let wrong = if first.as_str() == "000000" {
        "111111"
    } else {
        "000000"
    };
    attempt.submit_code(wrong.into()).unwrap();
    observe(&attempt, wait_code(2, true)).await;
    let next = desktop.event(shown_code).await;
    attempt.cancel();
    observe(&attempt, |step| *step == PairingStep::Cancelled).await;
    assert_eq!(
        attempt.submit_code(next.as_str().into()),
        Err(PairingError::WrongState)
    );
    assert!(phone.identity().peers().load().unwrap().is_empty());

    let reopened = start(&link);
    observe(&reopened, wait_code(2, false)).await;
    reopened.submit_code(next.as_str().into()).unwrap();
    desktop.check_hello().await;
    observe(&reopened, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: None,
                ..
            }
        )
    })
    .await;
    pin_is_saved(&phone, &desktop);
}

#[tokio::test]
async fn direct_requires_minor_four_and_never_pins_before_allow() {
    let mut desktop = Desktop::new().await;
    let phone = Phone::new();
    let engine = phone.engine();
    let run = |code: &str| {
        engine
            .clone()
            .start_direct(desktop.address.to_string(), code.into(), "Phone".into())
    };
    if !engine.direct_available() {
        assert!(matches!(
            run("K7QM-2XPA-9RTE"),
            Err(PairingError::NeedsUpdate)
        ));
        return;
    }

    let invite = desktop
        .host
        .invite_direct(desktop.address, Role::owner())
        .unwrap();
    let attempt = run(invite.code.as_str()).unwrap();
    let approval = |event| match event {
        HostEvent::Direct(DirectEvent::Approval(approval)) => Some(approval),
        _ => None,
    };
    let request = desktop.event(approval).await;
    observe(&attempt, |step| {
        matches!(step, PairingStep::WaitingForAllow { .. })
    })
    .await;
    assert!(phone.identity().peers().load().unwrap().is_empty());
    attempt.cancel();
    observe(&attempt, |step| *step == PairingStep::Cancelled).await;
    desktop
        .event(|event| match event {
            HostEvent::Direct(DirectEvent::ApprovalEnded {
                request: id,
                reason: ApprovalEnd::Cancelled,
            }) if id == request.request => Some(()),
            _ => None,
        })
        .await;
    assert!(desktop.host.allow_direct(&request.request, None).is_err());

    let invite = desktop
        .host
        .invite_direct(desktop.address, Role::owner())
        .unwrap();
    let attempt = engine
        .start_direct(
            desktop.address.to_string(),
            invite.code.as_str().into(),
            "Phone".into(),
        )
        .unwrap();
    let request = desktop.event(approval).await;
    observe(&attempt, |step| {
        matches!(step, PairingStep::WaitingForAllow { .. })
    })
    .await;
    desktop.host.allow_direct(&request.request, None).unwrap();
    desktop.check_hello().await;
    observe(&attempt, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: None,
                ..
            }
        )
    })
    .await;
    pin_is_saved(&phone, &desktop);
}

#[tokio::test]
async fn advertised_tcp_routes_skip_a_wrong_pin_and_pair_with_the_right_host() {
    let mut desktop = Desktop::new().await;
    let wrong_host = Desktop::new().await;
    let phone = Phone::new();
    let engine = phone.engine();
    let routes = [wrong_host.address, desktop.address]
        .into_iter()
        .map(|address| route_uri(&route_from_addr(address)))
        .collect::<Vec<_>>();
    let qr = desktop.ticket(InvitationKind::InPerson, routes.clone());
    let details = engine
        .inspect_invitation(qr.clone(), InvitationArrival::InAppScan)
        .unwrap();
    assert_eq!(details.tcp_candidates, routes);
    assert_eq!(
        details.has_tailnet_route,
        std::env::var("MOUSSE_NET_TEST_CLASS_MAP").as_deref() == Ok("*=tailnet")
    );
    let attempt = engine
        .start_invitation(qr, InvitationArrival::InAppScan, "Phone".into())
        .unwrap();
    let request = desktop
        .event(|event| match event {
            HostEvent::ApprovalRequested(request) => Some(request),
            _ => None,
        })
        .await;
    assert!(wrong_host.host.grants().is_empty());
    assert!(phone.identity().peers().load().unwrap().is_empty());
    desktop.host.approve(&request).unwrap();
    desktop.check_hello().await;
    observe(&attempt, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: None,
                ..
            }
        )
    })
    .await;
    pin_is_saved(&phone, &desktop);
}

#[tokio::test]
async fn app_version_mismatch_keeps_the_pin_and_reports_update_needed() {
    let mut desktop = Desktop::with_hello(br#"{"t":"hello","proto":2}"#).await;
    let phone = Phone::new();
    let route = route_uri(&route_from_addr(desktop.address));
    let qr = desktop.ticket(InvitationKind::InPerson, vec![route]);
    let attempt = phone
        .engine()
        .start_invitation(qr, InvitationArrival::InAppScan, "Phone".into())
        .unwrap();
    let request = desktop
        .event(|event| match event {
            HostEvent::ApprovalRequested(request) => Some(request),
            _ => None,
        })
        .await;
    desktop.host.approve(&request).unwrap();
    desktop.check_hello().await;
    observe(&attempt, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: Some(PairingError::NeedsUpdate),
                ..
            }
        )
    })
    .await;
    pin_is_saved(&phone, &desktop);
    let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    let pin = hex(desktop.host.identity().as_bytes());
    wait_for_kind(&sessions, &pin, ComputerStatusKind::UpdateNeeded).await;
    assert_eq!(
        sessions
            .call::<(), _, _>(&pin, false, |_| async { panic!("incompatible call ran") })
            .await
            .unwrap_err()
            .kind,
        CallFailureKind::UpdateNeeded
    );
}

async fn wait_online(sessions: &MobileSessions, pin: &str) {
    wait_for_kind(sessions, pin, ComputerStatusKind::Online).await;
}

async fn wait_for_kind(sessions: &MobileSessions, pin: &str, kind: ComputerStatusKind) {
    timeout(Duration::from_secs(5), async {
        let mut status = sessions.statuses();
        loop {
            if status
                .computers
                .iter()
                .any(|computer| computer.identity == pin && computer.kind == kind)
            {
                let entries = status
                    .computers
                    .iter()
                    .filter(|computer| computer.identity == pin)
                    .count();
                assert_eq!(entries, 1);
                return;
            }
            status = sessions.next_statuses(status.revision).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("paired computer did not reach {kind:?}"));
}

// Match a native executor: the future must work on a thread with no Tokio context.
async fn on_foreign_executor<T: Send + 'static>(
    future: impl std::future::Future<Output = T> + Send + 'static,
) -> T {
    use std::task::{Context, Poll, Wake, Waker};
    struct WakeThread(std::thread::Thread);
    impl Wake for WakeThread {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let (send, receive) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let waker = Waker::from(Arc::new(WakeThread(std::thread::current())));
        let mut context = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => {
                    let _ = send.send(value);
                    break;
                }
                Poll::Pending => std::thread::park(),
            }
        }
    });
    timeout(WAIT, receive).await.unwrap().unwrap()
}

#[tokio::test]
async fn thread_answers_send_once_and_refusals_keep_the_desktop_reason() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
    let pending_approval = Arc::new(AtomicBool::new(true));
    let show_approval = Arc::new(AtomicBool::new(true));
    let answer_writes = Arc::new(AtomicUsize::new(0));
    let mut desktop = Desktop::with_rpc(
        br#"{"t":"hello","proto":1,"name":"Desktop","features":["one-way"],"role":"owner"}"#,
        Some(RpcFixture::Actions(Arc::new({
            let pending = pending_approval.clone();
            let shown = show_approval.clone();
            let writes = answer_writes.clone();
            move |call| {
                let result = match call["method"].as_str().unwrap() {
                    "net.info" => json!({"routed":{}}),
                    "routed.thread.snapshot" | "routed.orchestrator.pendingQuestions" => {
                        let mut requests = vec![json!({
                            "requestId":"question","questions":[{"id":"color","prompt":"Which color?",
                                "options":[{"id":"blue","label":"Blue"}]}]
                        })];
                        let approval = if call["method"] == "routed.thread.snapshot" {
                            shown.load(SeqCst)
                        } else {
                            pending.load(SeqCst)
                        };
                        if approval {
                            requests.push(json!({"requestId":"approval","approval":{"answerPath":"live"},
                                "questions":[{"id":"permission","prompt":"Run the command?",
                                    "options":[{"id":"allow","label":"Approve","decision":"allow"}]}]}));
                        }
                        if call["method"] == "routed.orchestrator.pendingQuestions" {
                            return Some(json!({"t":"result","result":{"ok":true,"result":{"pending":requests}}}));
                        }
                        json!({"ok":true,"result":{"thread":{"id":"test-thread"},
                            "pendingQuestions":requests,"messages":[],"activeTurn":{"running":true},
                            "turnState":{"turnId":"run-1","phase":"thinking"}}})
                    }
                    "routed.orchestrator.answerQuestions" => {
                        writes.fetch_add(1, SeqCst);
                        assert!(call["idem"].is_string());
                        assert_eq!(call["params"], json!({"threadId":"test-thread",
                            "requestId":"question","answers":{"color":"blue"}}));
                        return None; // The host receives the write but its reply is lost.
                    }
                    "routed.orchestrator.abort" => {
                        assert_eq!(call["params"]["runId"], "run-1");
                        assert_eq!(call["params"]["clientRequestId"], call["idem"]);
                        json!({"ok":false,"error":{"code":"forbidden","message":"This device has read access only."}})
                    }
                    method => panic!("unexpected RPC {method}"),
                };
                Some(json!({"t":"result","result":result}))
            }
        }))),
    ).await;
    let phone = Phone::new();
    let identity = phone.identity();
    let sessions = MobileSessions::new(identity.clone(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    let engine = MobilePairing::new(identity).unwrap();
    let qr = desktop.ticket(InvitationKind::InPerson, vec!["mdns:actions".into()]);
    let attempt = engine
        .start_invitation(qr, InvitationArrival::InAppScan, "Phone".into())
        .unwrap();
    attempt.update_discovery("actions".into(), vec![desktop.address.to_string()]);
    let request = desktop
        .event(|event| match event {
            HostEvent::ApprovalRequested(request) => Some(request),
            _ => None,
        })
        .await;
    desktop.host.approve(&request).unwrap();
    observe(&attempt, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: None,
                ..
            }
        )
    })
    .await;
    let pin = hex(desktop.host.identity().as_bytes());
    wait_online(&sessions, &pin).await;
    let thread = MobileThread::new(sessions.clone(), pin.clone(), "test-thread".into()).unwrap();
    let view = timeout(WAIT, thread.next(0)).await.unwrap();
    assert_eq!(view.requests.len(), 2);
    let controls = thread.controls();
    let answer = || {
        [("color".into(), vec!["blue".into()])]
            .into_iter()
            .collect()
    };
    let foreign = controls.clone();
    let selections = answer();
    let lost =
        on_foreign_executor(async move { foreign.answer("question".into(), selections).await })
            .await;
    assert_eq!(lost.unwrap().kind, CallFailureKind::MayHaveHappened);
    sessions.network_changed();
    desktop.check_hello().await;
    desktop.check_hello().await;
    desktop.check_hello().await;
    wait_online(&sessions, &pin).await;
    assert_eq!(
        controls
            .answer("question".into(), answer())
            .await
            .unwrap()
            .reason,
        "Your answer was already sent."
    );
    assert_eq!(answer_writes.load(SeqCst), 1);

    pending_approval.store(false, SeqCst);
    // The desktop has settled the request while the phone still shows the card.
    assert!(thread.current().requests.iter().any(|r| r.id == "approval"));
    let approval = || {
        [("permission".into(), vec!["allow".into()])]
            .into_iter()
            .collect()
    };
    let expired = controls
        .answer("approval".into(), approval())
        .await
        .unwrap();
    assert_eq!(
        expired.reason,
        "These questions were already answered or expired."
    );
    assert_eq!(answer_writes.load(SeqCst), 1);

    show_approval.store(false, SeqCst);
    let mut view = thread.current();
    while view.requests.len() != 1 {
        view = timeout(WAIT, thread.next(view.revision)).await.unwrap();
    }
    let failure = controls
        .answer(
            "approval".into(),
            [("permission".into(), vec!["allow".into()])]
                .into_iter()
                .collect(),
        )
        .await
        .unwrap();
    assert_eq!(
        failure.reason,
        "These questions were already answered or expired."
    );
    assert_eq!(answer_writes.load(SeqCst), 1);
    let refusal = controls.stop_turn("run-1".into()).await.unwrap();
    assert_eq!(refusal.kind, CallFailureKind::AccessDenied);
    assert_eq!(refusal.reason, "This device has read access only.");
}

const BOT_STREAM: &str = "str_aaaaaaaaaaaaaaaaaaaaaaaaaa";
const BOT_NODE: &str = "nod_bbbbbbbbbbbbbbbbbbbbbbbbbb";
const BOT_SUBJECT: &str = "mousse:bot:bot-1";

fn bot_frame(mut header: Value, parts: &[Vec<u8>]) -> Vec<u8> {
    if !parts.is_empty() {
        header["parts"] = json!(parts.iter().map(Vec::len).collect::<Vec<_>>());
    }
    let bytes = serde_json::to_vec(&header).unwrap();
    let mut frame = (bytes.len() as u32).to_be_bytes().to_vec();
    frame.extend(bytes);
    for part in parts {
        frame.extend(part);
    }
    frame
}

/// Signed stream records from `seq` on, as the computer's bot stream sends them.
fn bot_records(seq: u64, records: Vec<(&str, Value)>) -> Vec<u8> {
    let mut rows = Vec::new();
    let mut parts = Vec::new();
    for (offset, (kind, mut body)) in records.into_iter().enumerate() {
        body["threadId"] = json!(BOT_SUBJECT);
        rows.push(json!({"epoch":1,"seq":seq + offset as u64}));
        parts.push(
            serde_json::to_vec(&json!({"v":1,"minor":0,"stream":BOT_STREAM,
                "author":{"node":BOT_NODE},"type":kind,"body":body}))
            .unwrap(),
        );
        parts.push(vec![0; 64]);
    }
    bot_frame(json!({"t":"records","records":rows}), &parts)
}

/// A whole chat as one snapshot, then caught up: what a new subscription receives.
fn bot_chat(messages: &[Value]) -> Vec<Vec<u8>> {
    use base64ct::{Base64UrlUnpadded, Encoding as _};
    let snapshot = serde_json::to_vec(&json!({"kind":"mousse.bot","version":1,
        "bot":{"id":"bot-1","name":"Scout","look":{}},"page":{"messages":messages}}))
    .unwrap();
    let hash = Base64UrlUnpadded::encode_string(&Sha256::digest(&snapshot));
    vec![
        bot_frame(json!({"t":"subscribed","head":{"epoch":1,"seq":3}}), &[]),
        bot_records(
            1,
            vec![
                (
                    "thread.snapshot.begin",
                    json!({"snapshot":"s1","totalBytes":snapshot.len(),"chunks":1,"sha256":hash}),
                ),
                (
                    "thread.snapshot.chunk",
                    json!({"snapshot":"s1","index":0,"data":Base64UrlUnpadded::encode_string(&snapshot)}),
                ),
                (
                    "thread.snapshot.end",
                    json!({"snapshot":"s1","sha256":hash}),
                ),
            ],
        ),
        bot_frame(json!({"t":"caughtUp"}), &[]),
    ]
}

fn bot_message(seq: u64, text: &str, field: &str, card: Value) -> Value {
    let mut message = json!({"seq":seq,"id":format!("m{seq}"),"at":"2026-11-30T10:00:00.000Z",
        "author":"bot","kind":"text","text":text});
    message[field] = card;
    message
}

async fn bot_view(bots: &MobileBots, ready: impl Fn(&MobileBotView) -> bool) -> MobileBotView {
    timeout(WAIT, async {
        let mut view = bots.current();
        while !ready(&view) {
            view = bots.next(view.revision).await;
        }
        view
    })
    .await
    .expect("bot chat state")
}

#[tokio::test]
async fn bot_cards_answer_once_only_with_access_and_resolve_from_the_computer() {
    use std::sync::atomic::AtomicUsize;
    let ask = bot_message(
        1,
        "Scout wants to read files.",
        "ask",
        json!({"askId":"esc_1","title":"read files in ~/Invoices","note":"Only this folder.","status":"open"}),
    );
    // The desktop appends a plain-text fallback of the choices after `plainFrom`.
    let mut question = bot_message(
        2,
        "Which colour?\n\nBlue · Green",
        "question",
        json!({"questionId":"q_1","choices":[{"label":"Blue"},{"label":"Green","detail":"The darker one"}],
            "other":true,"status":"open"}),
    );
    question["plainFrom"] = json!(13);
    let action = |status: &str| {
        bot_message(
            3,
            "I'd like to send this.",
            "action",
            json!({"actionId":"act_1","digest":"d1","title":"Send   email","serverName":"Mail",
                "args":{"to":"a@example.com","body":{"$mousse":"hidden","text":"hidden · will be sent"}},
                "hasHiddenValues":true,"hiddenPaths":[["body"]],"status":status}),
        )
    };
    let level = Arc::new(Mutex::new("use"));
    let settled_on_desktop = Arc::new(AtomicBool::new(false));
    let writes = Arc::new(Mutex::new(Vec::<Value>::new()));
    let lists = Arc::new(AtomicUsize::new(0));
    let (subscriptions, queued) = mpsc::unbounded_channel();
    let subscribe = |frames: Vec<Vec<u8>>| {
        let (send, receive) = mpsc::unbounded_channel();
        for frame in frames {
            send.send(frame).unwrap();
        }
        subscriptions.send(receive).unwrap();
        send
    };
    let calls: Calls = Arc::new({
        let (level, settled, writes, lists) = (
            level.clone(),
            settled_on_desktop.clone(),
            writes.clone(),
            lists.clone(),
        );
        let (ask, question) = (ask.clone(), question.clone());
        move |call| {
            let params = &call["params"];
            let result = match call["method"].as_str().unwrap() {
                "net.info" => {
                    json!({"routed":{"stream.open":1},"bots":{"bots.chat.send":1},"access":1})
                }
                "bridge.access.mine" => json!({"v":1,"bots":*level.lock().unwrap()}),
                "bridge.bot.open" => {
                    json!({"kind":"bot","subject":BOT_SUBJECT,"head":{"epoch":1,"seq":3},
                    "descriptor":{"kind":"node.thread","id":BOT_STREAM,"authority":BOT_NODE}})
                }
                "bots.chat.list" => {
                    lists.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(params["limit"], 1);
                    let message = match params["beforeSeq"].as_u64().unwrap() {
                        2 => ask.clone(),
                        3 => question.clone(),
                        _ if settled.load(Ordering::SeqCst) => action("declined"),
                        _ => action("open"),
                    };
                    json!({"messages":[message]})
                }
                method @ ("bots.asks.answer" | "bots.questions.answer" | "bots.actions.answer") => {
                    assert_eq!(
                        call["idem"],
                        format!("{method}:{}", call["id"].as_str().unwrap())
                    );
                    writes.lock().unwrap().push(call.clone());
                    json!({"message":{}})
                }
                method => panic!("unexpected RPC {method}"),
            };
            Some(json!({"t":"result","result":result}))
        }
    });
    let mut desktop = Desktop::with_rpc(
        br#"{"t":"hello","proto":1,"name":"Desktop","features":["one-way"],"role":"owner"}"#,
        Some(RpcFixture::Bot(
            calls,
            Arc::new(tokio::sync::Mutex::new(queued)),
        )),
    )
    .await;
    let phone = Phone::new();
    let identity = phone.identity();
    let sessions = MobileSessions::new(identity.clone(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    let attempt = MobilePairing::new(identity)
        .unwrap()
        .start_invitation(
            desktop.ticket(InvitationKind::InPerson, vec!["mdns:bots".into()]),
            InvitationArrival::InAppScan,
            "Phone".into(),
        )
        .unwrap();
    attempt.update_discovery("bots".into(), vec![desktop.address.to_string()]);
    let request = desktop
        .event(|event| match event {
            HostEvent::ApprovalRequested(request) => Some(request),
            _ => None,
        })
        .await;
    desktop.host.approve(&request).unwrap();
    observe(&attempt, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: None,
                ..
            }
        )
    })
    .await;
    let pin = hex(desktop.host.identity().as_bytes());
    wait_online(&sessions, &pin).await;

    // A device at Use: the ask names the computer's reason and is never sent.
    let frames = subscribe(bot_chat(&[ask.clone(), question.clone(), action("open")]));
    let chat = MobileBots::new(sessions.clone(), pin.clone(), Some("bot-1".into())).unwrap();
    let view = bot_view(&chat, |view| view.messages.len() == 3).await;
    let cards: Vec<_> = view
        .messages
        .iter()
        .map(|row| row.card.clone().unwrap())
        .collect();
    assert!(view.messages.iter().all(|row| row.placeholder.is_none()));
    assert_eq!(
        view.messages[1].text, "Which colour?",
        "the card replaces the text fallback"
    );
    assert_eq!(
        cards.iter().map(|card| card.kind).collect::<Vec<_>>(),
        [
            MobileBotCardKind::Ask,
            MobileBotCardKind::Question,
            MobileBotCardKind::Action
        ]
    );
    assert_eq!(cards[0].title, "read files in ~/Invoices");
    assert_eq!(
        cards[0].blocked.as_deref(),
        Some("This computer lets this device use its bots, not set them up.")
    );
    assert!(cards[0].choices.is_empty());
    let refused = chat.answer("esc_1".into(), "allow".into()).await.unwrap();
    assert_eq!(refused.kind, CallFailureKind::AccessDenied);
    assert_eq!(
        refused.reason,
        "This computer lets this device use its bots, not set them up."
    );
    // Exactly what the held action sends, with its hidden value named.
    assert_eq!(cards[2].title, "Send email · Mail");
    assert_eq!(
        cards[2].content.as_deref(),
        Some("body: hidden · will be sent\nto: a@example.com")
    );
    assert_eq!(cards[2].lines, ["Hidden values will be sent: body"]);

    // A question answered twice is sent once.
    let sent = chat.answer("q_1".into(), "Blue".into()).await;
    assert!(sent.is_none(), "{sent:?}");
    let again = chat.answer("q_1".into(), "Green".into()).await.unwrap();
    assert_eq!(again.reason, "Your answer was already sent.");

    // Answered on the computer first: the phone checks, sends nothing, then the
    // stream resolves the card.
    settled_on_desktop.store(true, Ordering::SeqCst);
    let stale = chat.answer("act_1".into(), "send".into()).await.unwrap();
    assert_eq!(stale.reason, "This was already answered.");
    frames
        .send(bot_records(
            4,
            vec![(
                "thread.event",
                json!({"type":"bots.message",
            "data":{"botId":"bot-1","message":action("declined")}}),
            )],
        ))
        .unwrap();
    let view = bot_view(&chat, |view| {
        view.messages[2]
            .card
            .as_ref()
            .is_some_and(|card| card.settled.is_some())
    })
    .await;
    let resolved = view.messages[2].card.clone().unwrap();
    assert_eq!(resolved.settled.as_deref(), Some("Not sent"));
    assert!(resolved.choices.is_empty());
    {
        let writes = writes.lock().unwrap();
        assert_eq!(writes.len(), 1, "only the question's first answer is sent");
        assert_eq!(writes[0]["method"], "bots.questions.answer");
        assert_eq!(
            writes[0]["params"],
            json!({"botId":"bot-1","questionId":"q_1",
            "choice":"Blue","clientRequestId":writes[0]["id"]})
        );
    }
    chat.stop();
    drop(chat);

    // At Full the same ask is answered, once.
    *level.lock().unwrap() = "full";
    let _frames = subscribe(bot_chat(&[
        ask.clone(),
        question.clone(),
        action("declined"),
    ]));
    let chat = MobileBots::new(sessions.clone(), pin.clone(), Some("bot-1".into())).unwrap();
    let view = bot_view(&chat, |view| view.messages.len() == 3).await;
    let ask_card = view.messages[0].card.clone().unwrap();
    assert_eq!(ask_card.blocked, None);
    assert_eq!(
        ask_card
            .choices
            .iter()
            .map(|choice| choice.label.as_str())
            .collect::<Vec<_>>(),
        ["Allow", "Not now"]
    );
    let sent = chat.answer("esc_1".into(), "allow".into()).await;
    assert!(sent.is_none(), "{sent:?}");
    let writes = writes.lock().unwrap();
    assert_eq!(writes.len(), 2);
    assert_eq!(
        writes[1]["params"],
        json!({"botId":"bot-1","askId":"esc_1","answer":"allow"})
    );
    assert!(
        lists.load(Ordering::SeqCst) >= 3,
        "each answer reads the card again first"
    );
}

async fn pair_in_person(desktop: &mut Desktop, sessions: &MobileSessions, phone: &Phone) -> String {
    let attempt = MobilePairing::new(phone.identity())
        .unwrap()
        .start_invitation(
            desktop.ticket(InvitationKind::InPerson, vec!["mdns:again".into()]),
            InvitationArrival::InAppScan,
            "Phone".into(),
        )
        .unwrap();
    attempt.update_discovery("again".into(), vec![desktop.address.to_string()]);
    let request = desktop
        .event(|event| match event {
            HostEvent::ApprovalRequested(request) => Some(request),
            _ => None,
        })
        .await;
    desktop.host.approve(&request).unwrap();
    observe(&attempt, |step| {
        matches!(
            step,
            PairingStep::Paired {
                session_error: None,
                ..
            }
        )
    })
    .await;
    let pin = hex(desktop.host.identity().as_bytes());
    sessions.peers_changed().unwrap();
    wait_online(sessions, &pin).await;
    pin
}

#[tokio::test]
async fn a_removed_phone_says_so_and_pairs_again_after_forget() {
    let mut desktop = Desktop::with_rpc(
        br#"{"t":"hello","proto":1,"name":"Desktop","features":["one-way"],"role":"owner"}"#,
        Some(RpcFixture::Actions(Arc::new(|call| {
            let result = match call["method"].as_str().unwrap() {
                "net.info" => json!({"routed":{}}),
                "routed.thread.snapshot" => json!({"ok":true,"result":{"thread":{"id":"thread"},
                    "messages":[],"pendingQuestions":[],"activeTurn":{"running":false},"turnState":{}}}),
                "routed.projects.list" => json!({"ok":true,"result":{"projects":[]}}),
                "routed.threads.list" => json!({"ok":true,"result":{"threads":[]}}),
                method => panic!("unexpected RPC {method}"),
            };
            Some(json!({"t":"result","result":result}))
        }))),
    )
    .await;
    let phone = Phone::new();
    let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    let pin = pair_in_person(&mut desktop, &sessions, &phone).await;
    let thread = MobileThread::new(sessions.clone(), pin.clone(), "thread".into()).unwrap();
    let mut view = timeout(WAIT, thread.next(0)).await.unwrap();
    while !view.loaded {
        view = timeout(WAIT, thread.next(view.revision)).await.unwrap();
    }

    // The owner removes the phone on the computer.
    let phone_key = phone.key.public_key();
    let grant = desktop
        .host
        .grants()
        .into_iter()
        .find(|grant| grant.identity == phone_key)
        .unwrap();
    assert!(desktop.host.remove_grant(grant.id).unwrap());
    wait_for_kind(&sessions, &pin, ComputerStatusKind::AccessDenied).await;
    let removed = "This computer removed this phone. Forget it here, then pair again to use it.";
    while view.reason.as_deref() != Some(removed) {
        view = timeout(WAIT, thread.next(view.revision)).await.unwrap();
    }
    assert_eq!(view.failure, Some(CallFailureKind::AccessDenied));
    drop(thread);
    // The computer's thread list says so too.
    let lists = mousse_mobile_core::MobileLists::new(sessions.clone(), pin.clone()).unwrap();
    let mut list = lists.current();
    while list.reason.as_deref() != Some(removed) {
        list = timeout(WAIT, lists.next(list.revision)).await.unwrap();
    }
    lists.stop();

    sessions.forget(pin.clone()).unwrap();
    assert!(sessions.statuses().computers.is_empty());
    // Pairing again starts clean and connects.
    let again = pair_in_person(&mut desktop, &sessions, &phone).await;
    assert_eq!(again, pin);
}

/// A computer serving one projects and threads list (the polled lists), and recording writes.
async fn listing_desktop(
    projects: Value,
    threads: Value,
    calls: Arc<Mutex<Vec<Value>>>,
) -> Desktop {
    Desktop::with_rpc(
        br#"{"t":"hello","proto":1,"name":"Desktop","features":["one-way"],"role":"owner"}"#,
        Some(RpcFixture::Actions(Arc::new(move |call| {
            let method = call["method"].as_str().unwrap().to_owned();
            if method != "net.info" {
                calls.lock().unwrap().push(call.clone());
            }
            let result = match method.as_str() {
                "net.info" => {
                    json!({"routed":{"threads.pin":1,"threads.archive":3,"threads.markSeen":1}})
                }
                "routed.projects.list" => json!({"ok":true,"result":{"projects":projects}}),
                "routed.threads.list" => json!({"ok":true,"result":{"threads":threads}}),
                "routed.threads.create" => {
                    json!({"ok":true,"result":{"thread":{"id":"started","name":"New Thread"}}})
                }
                "routed.threads.pin" => json!({"ok":true,"result":{"pinned":true}}),
                // No bot stream on this computer: the home shows no bots for it.
                "bridge.bots.open" => {
                    return Some(json!({"t":"error","error":{"code":"not_supported"}}))
                }
                method => panic!("unexpected RPC {method}"),
            };
            Some(json!({"t":"result","result":result}))
        }))),
    )
    .await
}

async fn home_until(home: &MobileHome, ready: impl Fn(&MobileHomeView) -> bool) -> MobileHomeView {
    let mut view = home.current();
    timeout(WAIT, async {
        while !ready(&view) {
            view = home.next(view.revision).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("home never got there: {view:#?}"));
    view
}

#[tokio::test]
async fn one_home_merges_two_computers_and_keeps_the_offline_ones_threads() {
    let (studio_calls, laptop_calls) = (Arc::default(), Arc::default());
    let mut studio = listing_desktop(
        json!([{"id":"p1","name":"mousse-mobile"}]),
        json!([{"id":"t1","name":"Fix sync","projectId":"p1",
            "updatedAt":"2026-11-30T10:00:00Z","startedAt":"2026-11-30T09:00:00Z"}]),
        Arc::clone(&studio_calls),
    )
    .await;
    let mut laptop = listing_desktop(
        json!([{"id":"q9","name":"Mousse-Mobile"},{"id":"q2","name":"website"}]),
        json!([
            {"id":"t1","name":"Release notes","projectId":"q9",
                "updatedAt":"2026-11-30T12:00:00Z","startedAt":"2026-11-30T11:00:00Z"},
            {"id":"old","name":"Old copy","projectId":"q2","updatedAt":"2026-11-01T12:00:00Z",
                "startedAt":"2026-11-01T11:00:00Z","archivedAt":"2026-11-02T00:00:00Z"}
        ]),
        Arc::clone(&laptop_calls),
    )
    .await;
    let phone = Phone::new();
    let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    let studio_pin = pair_in_person(&mut studio, &sessions, &phone).await;
    let laptop_pin = pair_in_person(&mut laptop, &sessions, &phone).await;
    assert_eq!(sessions.statuses().computers.len(), 2);

    let home = MobileHome::new(sessions.clone()).unwrap();
    let view = home_until(&home, |view| view.threads.len() == 2 && !view.loading).await;
    // One list, newest first; the same thread id on two computers stays two rows.
    let rows: Vec<_> = view
        .threads
        .iter()
        .map(|row| (row.key.clone(), row.available))
        .collect();
    assert_eq!(
        rows,
        vec![
            (format!("{laptop_pin}:t1"), true),
            (format!("{studio_pin}:t1"), true)
        ]
    );
    assert_eq!(view.archived.len(), 1);
    // A project on both computers is one entry with two places.
    let project = view
        .projects
        .iter()
        .find(|p| p.key == "mousse-mobile")
        .unwrap();
    assert_eq!(project.threads, 2);
    let mut places: Vec<_> = project.places.iter().map(|p| p.computer.clone()).collect();
    places.sort();
    let mut both = vec![studio_pin.clone(), laptop_pin.clone()];
    both.sort();
    assert_eq!(places, both);
    // Its newest thread is on the laptop, so a new thread goes there first.
    assert_eq!(project.places[0].computer, laptop_pin);
    assert!(project.places[0].preferred);

    // Starting one on the studio remembers the choice for that project.
    let started = home
        .start_thread(studio_pin.clone(), Some("p1".into()))
        .await;
    assert_eq!(started.thread.unwrap().id, "started");
    let create = studio_calls
        .lock()
        .unwrap()
        .iter()
        .find(|call| call["method"] == "routed.threads.create")
        .cloned()
        .unwrap();
    assert_eq!(create["params"]["projectId"], "p1");
    let view = home_until(&home, |view| {
        view.projects
            .iter()
            .any(|p| p.key == "mousse-mobile" && p.places[0].computer == studio_pin)
    })
    .await;
    let project = view
        .projects
        .iter()
        .find(|p| p.key == "mousse-mobile")
        .unwrap();
    assert!(project.places[0].preferred);
    // A pin goes to the computer that owns the thread, once.
    assert!(home
        .set_pinned(laptop_pin.clone(), "t1".into(), true)
        .await
        .is_none());
    let pins: Vec<_> = laptop_calls
        .lock()
        .unwrap()
        .iter()
        .filter(|call| call["method"] == "routed.threads.pin")
        .map(|call| call["params"].clone())
        .collect();
    assert_eq!(pins, vec![json!({"threadId":"t1","pinned":true})]);
    assert!(studio_calls
        .lock()
        .unwrap()
        .iter()
        .all(|call| call["method"] != "routed.threads.pin"));

    // The studio goes offline: its thread stays, unavailable; the laptop's is untouched.
    studio.accepting.abort();
    studio.host.close_all(mousse_net_core::ErrorCode::Cancelled);
    let view = home_until(&home, |view| {
        view.computers
            .iter()
            .any(|c| c.id == studio_pin && c.kind == ComputerStatusKind::Offline)
    })
    .await;
    let availability: Vec<_> = view
        .threads
        .iter()
        .map(|row| (row.computer.clone(), row.available))
        .collect();
    assert_eq!(
        availability,
        vec![(laptop_pin.clone(), true), (studio_pin.clone(), false)]
    );
    let project = view
        .projects
        .iter()
        .find(|p| p.key == "mousse-mobile")
        .unwrap();
    assert_eq!(
        project.places[0].computer, laptop_pin,
        "an offline computer is never preferred"
    );
    home.stop();
    drop(home);

    // A new home opens at once from the saved copies, before anything connects.
    let reopened = MobileHome::new(sessions.clone()).unwrap();
    let first = reopened.current();
    let mut keys: Vec<_> = first.threads.iter().map(|row| row.key.clone()).collect();
    keys.sort();
    let mut expected = vec![format!("{studio_pin}:t1"), format!("{laptop_pin}:t1")];
    expected.sort();
    assert_eq!(keys, expected);
    let studio_row = first
        .threads
        .iter()
        .find(|row| row.computer == studio_pin)
        .unwrap();
    assert!(!studio_row.available);
    assert!(first
        .computers
        .iter()
        .any(|c| c.id == studio_pin && c.saved_at.is_some()));
    reopened.stop();
    drop(reopened);

    // Forgetting the studio deletes its saved copy too.
    sessions.forget(studio_pin.clone()).unwrap();
    let after = MobileHome::new(sessions.clone()).unwrap();
    assert!(after
        .current()
        .threads
        .iter()
        .all(|row| row.computer != studio_pin));
    let saved = std::fs::read_dir(phone.home.join("home"))
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".json")
                && entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("computer-")
        })
        .count();
    assert_eq!(saved, 1, "only the laptop's copy is left");
    after.stop();
}
