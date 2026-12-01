//! How long the phone takes for what a person waits on, over a shaped link: a real
//! engine host acting as the desktop, a TCP shaper that adds round-trip delay, a
//! bandwidth limit and segment loss, and for the relay path a real `mousse-relay`
//! in between. Its release profile keeps debug assertions, which the core needs to
//! let a relay on loopback through. It prints one table per link:
//!
//!     cargo run --release --manifest-path tools/perf-link/Cargo.toml
//!
//! `serve` instead runs only the desktop, behind the shaper, for the app on an Android
//! emulator: `PERF_LINKS=direct70 cargo run --release --manifest-path tools/perf-link/Cargo.toml -- serve`.
//!
//! `PERF_LINKS` picks links (`lan`, `relay70`, `relay150`, `direct70`), comma separated.
//! Thread sizes follow the newest 200 messages of real threads on a desktop: about
//! 155 KB for a typical thread and 760 KB for a large one (the 99th percentile).

use base64ct::{Base64, Base64UrlUnpadded, Encoding};
use mousse_mobile_core::{
    ComputerStatusKind, IdentityError, InvitationArrival, MobileBots, MobileIdentity, MobileLists,
    MobilePairing, MobileSessions, MobileThread, PairingStep, PlatformIdentitySigner,
};
use mousse_net_core::{
    grants::OwnerRef,
    identity::SoftwareKey,
    pairing::{CpaceExchangeFactory, InvitationKind},
    relay::{RelayClientKey, RelayLimits},
    relay_endpoint::{decode_keys_request, encode_keys_answer, RelayEndpoint, RelayRoute},
};
use mousse_net_io::{
    pipe::accept_tcp,
    relay::{AllowSet, Proof, RelayAddr, TargetEvent, TargetLink},
    rng::{os_rng, random_bytes},
    store::hex,
    Host, HostConfig, HostEvent, Limits, ListenerKind, MuxStream, SystemClock,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering::SeqCst},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{mpsc, watch},
    time::{sleep, sleep_until, timeout},
};

const WAIT: Duration = Duration::from_secs(60);
const EPOCH: u64 = 7;
const NODE: &str = "nod_00000000000000000000000001";

// ---------------------------------------------------------------- link shaper

#[derive(Clone, Copy, Debug)]
struct Profile {
    name: &'static str,
    rtt: Duration,
    /// Bits per second each way; 0 for no limit.
    bits: u64,
    /// Chance that a 1460-byte segment is lost and has to be sent again.
    loss: f64,
    relay: bool,
}

#[derive(Default)]
struct Wire {
    up: AtomicU64,
    down: AtomicU64,
    connections: AtomicU64,
    /// Connections opened before this count are silently dropped: no data, no close,
    /// as when the OS suspends the app or a NAT forgets the flow.
    cut: AtomicU64,
}

/// A TCP proxy that delivers each chunk after half the round trip, at most at
/// `bits`, and holds the rest of the direction back for a retransmission when a
/// segment is lost (head-of-line blocking, as TCP does).
async fn shaper(upstream: SocketAddr, profile: Profile, wire: Arc<Wire>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        while let Ok((client, _)) = listener.accept().await {
            let number = wire.connections.fetch_add(1, SeqCst);
            let Ok(server) = TcpStream::connect(upstream).await else {
                continue;
            };
            let _ = client.set_nodelay(true);
            let _ = server.set_nodelay(true);
            let (client_read, client_write) = client.into_split();
            let (server_read, server_write) = server.into_split();
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            tokio::spawn(pump(
                client_read,
                server_write,
                profile,
                wire.clone(),
                true,
                seed,
                number,
            ));
            tokio::spawn(pump(
                server_read,
                client_write,
                profile,
                wire.clone(),
                false,
                seed ^ 1,
                number,
            ));
        }
    });
    address
}

async fn pump(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    profile: Profile,
    wire: Arc<Wire>,
    up: bool,
    mut seed: u64,
    number: u64,
) {
    let (send, mut due) = mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    tokio::spawn(async move {
        while let Some((at, bytes)) = due.recv().await {
            sleep_until(at).await;
            if to.write_all(&bytes).await.is_err() {
                return;
            }
        }
        let _ = to.shutdown().await;
    });
    let mut free = tokio::time::Instant::now();
    let mut buffer = vec![0; 16 * 1024];
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    loop {
        let read = match from.read(&mut buffer).await {
            Ok(0) | Err(_) => return,
            Ok(read) => read,
        };
        if number < wire.cut.load(SeqCst) {
            continue;
        }
        if up { &wire.up } else { &wire.down }.fetch_add(read as u64, SeqCst);
        let now = tokio::time::Instant::now();
        free = free.max(now);
        if profile.bits > 0 {
            free += Duration::from_secs_f64(read as f64 * 8.0 / profile.bits as f64);
        }
        for _ in 0..read.div_ceil(1460) {
            if random() < profile.loss {
                // Mostly fast retransmit (about one round trip), sometimes a timeout.
                free += if random() < 0.8 {
                    profile.rtt + Duration::from_millis(10)
                } else {
                    profile.rtt + Duration::from_millis(250)
                };
            }
        }
        if send
            .send((free + profile.rtt / 2, buffer[..read].to_vec()))
            .is_err()
        {
            return;
        }
    }
}

// ---------------------------------------------------------------- fake desktop

struct Stream {
    id: String,
    kind: &'static str,
    subject: String,
    records: Vec<Vec<u8>>,
}

impl Stream {
    fn new(index: usize, kind: &'static str, subject: &str) -> Self {
        Self {
            id: format!("str_{index:0>26}"),
            kind,
            subject: subject.into(),
            records: Vec::new(),
        }
    }

    fn head(&self) -> Value {
        json!({"epoch":EPOCH,"seq":self.records.len()})
    }

    fn push(&mut self, kind: &str, mut body: Value) {
        body["threadId"] = json!(self.subject);
        self.records.push(
            serde_json::to_vec(&json!({"v":1,"minor":0,"stream":self.id,
                "author":{"node":NODE},"type":kind,"body":body}))
            .unwrap(),
        );
    }

    /// A snapshot as the desktop sends it: begin, 32 KiB chunks, end.
    fn snapshot(&mut self, value: &Value) {
        let bytes = serde_json::to_vec(value).unwrap();
        let hash = Base64UrlUnpadded::encode_string(&Sha256::digest(&bytes));
        let id = format!("s{}", self.records.len());
        let chunks = bytes.chunks(32 * 1024).collect::<Vec<_>>();
        self.push(
            "thread.snapshot.begin",
            json!({"snapshot":id,"totalBytes":bytes.len(),"chunks":chunks.len(),"sha256":hash}),
        );
        for (index, chunk) in chunks.iter().enumerate() {
            self.push(
                "thread.snapshot.chunk",
                json!({"snapshot":id,"index":index,"data":Base64UrlUnpadded::encode_string(chunk)}),
            );
        }
        self.push("thread.snapshot.end", json!({"snapshot":id,"sha256":hash}));
    }

    fn opened(&self) -> Value {
        json!({"kind":self.kind,"subject":self.subject,"head":self.head(),
            "descriptor":{"kind":"node.thread","id":self.id,"authority":NODE}})
    }
}

fn message(index: usize, bytes: usize, role: &str) -> Value {
    let text = "lorem ipsum dolor sit amet, ".repeat(bytes / 28 + 1);
    json!({"id":format!("m{index}"),"role":role,"kind":"message","content":&text[..bytes]})
}

/// Message sizes in the shape of real threads: most a kilobyte, a few tool outputs
/// of tens of kilobytes.
fn transcript(count: usize, scale: f64) -> Vec<Value> {
    (0..count)
        .map(|index| {
            let base = match index % 20 {
                0 => 19_000,
                1 | 2 => 5_400,
                3..=8 => 1_800,
                _ => 700,
            };
            let role = if index % 2 == 0 { "assistant" } else { "user" };
            message(index, (base as f64 * scale) as usize, role)
        })
        .collect()
}

struct World {
    /// Questions waiting per thread; the desktop sends these as passing updates only.
    questions: HashMap<String, Vec<Value>>,
    rows: Vec<Value>,
    lists: Stream,
    threads: HashMap<String, Stream>,
    bots: Stream,
    chats: HashMap<String, Stream>,
    face: Vec<u8>,
}

impl World {
    fn new() -> Self {
        let mut index = 0;
        let mut next = || {
            index += 1;
            index
        };
        let mut threads = HashMap::new();
        let mut rows = Vec::new();
        let shapes = [
            ("big", 200, 2.6),
            ("typical", 200, 0.52),
            ("small", 20, 0.5),
        ];
        for (index, (name, count, scale)) in shapes.into_iter().enumerate() {
            let mut stream = Stream::new(next(), "thread", name);
            stream.snapshot(&json!({
                "thread":{"id":name,"updatedAt":format!("2026-12-01T10:59:{:02}.000Z", 59 - index),"settingsRevision":1},
                "messages":transcript(count, scale),
                "earlier":{"before":"m0","count":900},
                "activeTurn":{"running":false},"pendingQuestions":[]
            }));
            threads.insert(name.to_owned(), stream);
        }
        for index in 0..300 {
            let id = match index {
                0 => "big".to_owned(),
                1 => "typical".to_owned(),
                2 => "small".to_owned(),
                _ => format!("t{index}"),
            };
            rows.push(json!({"id":id,"name":format!("A thread about item {index}"),
                "updatedAt":format!("2026-12-01T10:{:02}:{:02}.000Z", 59 - index / 60, 59 - index % 60),
                "projectId":"p1","permissionMode":"default","startedAt":"2026-11-01"}));
        }
        let mut lists = Stream::new(next(), "lists", "mousse:lists");
        lists.snapshot(&json!({"kind":"mousse.lists","version":1,
            "projects":[{"id":"p1","name":"Mousse"}],"threads":rows.clone(),"status":{},"chats":[]}));
        let bot_rows = (0..3)
            .map(|index| {
                json!({"id":format!("bot-{index}"),"name":format!("Bot {index}"),
                "look":{"colour":"blue"},"state":"idle"})
            })
            .collect::<Vec<_>>();
        let mut bots = Stream::new(next(), "bots", "mousse:bots");
        bots.snapshot(&json!({"kind":"mousse.bots","version":1,"bots":bot_rows}));
        let mut chats = HashMap::new();
        for (index, row) in bot_rows.iter().enumerate() {
            let id = row["id"].as_str().unwrap();
            let mut chat = Stream::new(next(), "bot", &format!("mousse:bot:{id}"));
            let messages = (0..100)
                .map(|seq| {
                    json!({"seq":seq + 1,"id":format!("b{seq}"),"at":"2026-12-01T10:00:00.000Z",
                    "author":if seq % 2 == 0 { "bot" } else { "owner" },"kind":"text",
                    "text":"a reply of a few lines ".repeat(20 + index)})
                })
                .collect::<Vec<_>>();
            chat.snapshot(&json!({"kind":"mousse.bot","version":1,"bot":row,
                "page":{"messages":messages}}));
            chats.insert(id.to_owned(), chat);
        }
        let mut face = b"\x89PNG\r\n\x1a\n".to_vec();
        face.extend(vec![7u8; 20_000]);
        Self {
            questions: HashMap::new(),
            rows,
            lists,
            threads,
            bots,
            chats,
            face,
        }
    }

    /// A thread is started on the desktop: the list is sent again, whole.
    fn add_thread(&mut self) -> usize {
        let index = self.rows.len();
        self.rows.push(
            json!({"id":format!("t{index}"),"name":format!("A thread about item {index}"),
            "updatedAt":"2026-12-01T09:00:00.000Z","projectId":"p1","startedAt":"2026-11-01"}),
        );
        let snapshot = json!({"kind":"mousse.lists","version":1,
            "projects":[{"id":"p1","name":"Mousse"}],"threads":self.rows,"status":{},"chats":[]});
        self.lists.snapshot(&snapshot);
        self.rows.len()
    }

    /// The desktop adds a reply to a thread, as a stream event.
    fn reply(&mut self, thread: &str, text: &str) {
        let stream = self.threads.get_mut(thread).unwrap();
        let id = format!("new{}", stream.records.len());
        stream.push(
            "thread.event",
            json!({"type":"thread.message","data":{"message":
                {"id":id,"role":"assistant","kind":"message","content":text}}}),
        );
    }
}

struct Desktop {
    host: Host,
    address: SocketAddr,
    events: mpsc::UnboundedReceiver<HostEvent>,
    world: Arc<Mutex<World>>,
    calls: Arc<AtomicU64>,
    allow: watch::Sender<AllowSet>,
}

fn frame(mut header: Value, parts: &[Vec<u8>]) -> Vec<u8> {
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

async fn read_frame(
    reader: &mut mousse_net_io::StreamReader,
    pending: &mut Vec<u8>,
) -> Option<Value> {
    loop {
        if pending.len() >= 4 {
            let size = u32::from_be_bytes(pending[..4].try_into().unwrap()) as usize;
            if pending.len() >= size + 4 {
                let value = serde_json::from_slice(&pending[4..size + 4]).ok();
                pending.drain(..size + 4);
                return value;
            }
        }
        pending.extend(reader.read().await.ok()??);
    }
}

impl Desktop {
    async fn start() -> Self {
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
        let world = Arc::new(Mutex::new(World::new()));
        let calls = Arc::new(AtomicU64::new(0));
        let (allow, _) = watch::channel(AllowSet {
            callers: Vec::new(),
            invitations: Vec::new(),
        });
        let desktop = Self {
            host: host.clone(),
            address,
            events,
            world: world.clone(),
            calls: calls.clone(),
            allow: allow.clone(),
        };
        tokio::spawn(async move {
            while let Ok((pipe, from)) = accept_tcp(&listener).await {
                let Ok(slot) = host.admit(ListenerKind::Tcp, Some(from.ip())) else {
                    continue;
                };
                let (host, world, calls, allow) =
                    (host.clone(), world.clone(), calls.clone(), allow.clone());
                tokio::spawn(async move {
                    if let Ok(connection) = host.accept_admitted(pipe, slot).await {
                        serve(connection, world, calls, allow).await;
                    }
                });
            }
        });
        desktop
    }

    fn pin(&self) -> String {
        hex(self.host.identity().as_bytes())
    }
}

async fn serve(
    connection: mousse_net_io::Connection,
    world: Arc<Mutex<World>>,
    calls: Arc<AtomicU64>,
    allow: watch::Sender<AllowSet>,
) {
    while let Some(stream) = connection.accept_stream().await {
        let (world, calls, allow) = (world.clone(), calls.clone(), allow.clone());
        tokio::spawn(async move {
            match stream.label() {
                "mousse.hello" => hello(stream).await,
                "mousse-keys" => keys(stream, allow).await,
                "mousse.sub" | "mousse.botsub" => {
                    calls.fetch_add(1, SeqCst);
                    subscribe(stream, world).await
                }
                "mousse.rpc" | "mousse.botrpc" => {
                    calls.fetch_add(1, SeqCst);
                    rpc(stream, world).await
                }
                _ => {}
            }
        });
    }
}

async fn hello(stream: MuxStream) {
    let (mut reader, writer) = stream.split();
    let mut pending = Vec::new();
    if read_frame(&mut reader, &mut pending).await.is_some() {
        let _ = writer
            .write(&frame(
                json!({"t":"hello","proto":1,"name":"Desktop","features":["one-way"],"role":"owner"}),
                &[],
            ))
            .await;
        writer.finish();
    }
}

/// The phone enrolls its relay caller key; the desktop lets it call through the relay.
async fn keys(stream: MuxStream, allow: watch::Sender<AllowSet>) {
    let (mut reader, writer) = stream.split();
    let mut data = Vec::new();
    while let Ok(Some(chunk)) = reader.read().await {
        data.extend(chunk);
        if data.len() >= 4
            && data.len() == u32::from_be_bytes(data[..4].try_into().unwrap()) as usize + 4
        {
            break;
        }
    }
    let Ok(key) = decode_keys_request(&data[4..]) else {
        return;
    };
    allow.send_modify(|set| {
        let print = key.fingerprint();
        if !set.callers.contains(&print) {
            set.callers.push(print);
        }
    });
    let answer = encode_keys_answer(&[7; 32]);
    let mut frame = (answer.len() as u32).to_be_bytes().to_vec();
    frame.extend(answer);
    let _ = writer.write(&frame).await;
    writer.finish();
}

async fn rpc(stream: MuxStream, world: Arc<Mutex<World>>) {
    let (mut reader, writer) = stream.split();
    let mut pending = Vec::new();
    let Some(call) = read_frame(&mut reader, &mut pending).await else {
        return;
    };
    let params = &call["params"];
    let routed = |result: Value| json!({"ok":true,"result":result});
    let result = {
        let world = world.lock().unwrap();
        match call["method"].as_str().unwrap_or_default() {
            "net.info" => {
                json!({"routed":{"stream.open":1},"bots":{"bots.chat.send":1},"access":1})
            }
            "routed.stream.open" => match params["kind"].as_str() {
                Some("lists") => routed(world.lists.opened()),
                Some("thread") => match world
                    .threads
                    .get(params["threadId"].as_str().unwrap_or_default())
                {
                    Some(stream) => routed(stream.opened()),
                    None => json!({"ok":false,"error":{"code":"stream_unknown"}}),
                },
                _ => json!({"ok":false,"error":{"code":"not_supported"}}),
            },
            "routed.stream.close" => routed(json!({})),
            // What a reader reading on from a saved position asks once: no transcript.
            "routed.thread.snapshot" if params["transcript"] == false => {
                let id = params["threadId"].as_str().unwrap_or_default();
                routed(json!({"thread":{"id":id,"settingsRevision":1},
                    "pendingQuestions":world.questions.get(id).cloned().unwrap_or_default(),
                    "activeTurn":{"running":false}}))
            }
            "bridge.bots.open" => world.bots.opened(),
            "bridge.bot.open" => world.chats[params["botId"].as_str().unwrap()].opened(),
            "bridge.access.mine" => json!({"v":1,"bots":"full"}),
            "bots.chat.file" => {
                let offset = params["offset"].as_u64().unwrap() as usize;
                let end = (offset + 40 * 1024).min(world.face.len());
                json!({"size":world.face.len(),"offset":offset,"mime":"image/png",
                    "dataB64":Base64::encode_string(&world.face[offset..end])})
            }
            _ => json!({"ok":false,"error":{"code":"not_supported"}}),
        }
    };
    let _ = writer
        .write(&frame(json!({"t":"result","result":result}), &[]))
        .await;
    writer.finish();
}

async fn subscribe(stream: MuxStream, world: Arc<Mutex<World>>) {
    let (mut reader, writer) = stream.split();
    let mut pending = Vec::new();
    let Some(request) = read_frame(&mut reader, &mut pending).await else {
        return;
    };
    let after = request["after"]["seq"].as_u64().unwrap_or(0) as usize;
    let (head, records) = {
        let world = world.lock().unwrap();
        let id = request["stream"].as_str().unwrap_or_default();
        let stream = std::iter::once(&world.lists)
            .chain(world.threads.values())
            .chain(std::iter::once(&world.bots))
            .chain(world.chats.values())
            .find(|stream| stream.id == id);
        let Some(stream) = stream else {
            return;
        };
        (
            stream.head(),
            stream.records[after.min(stream.records.len())..].to_vec(),
        )
    };
    if writer
        .write(&frame(json!({"t":"subscribed","head":head}), &[]))
        .await
        .is_err()
    {
        return;
    }
    let mut seq = after as u64;
    let mut batch_rows = Vec::new();
    let mut batch_parts: Vec<Vec<u8>> = Vec::new();
    let mut size = 0;
    for record in records {
        if size + record.len() + 200 > 60_000 && !batch_rows.is_empty() {
            let rows = std::mem::take(&mut batch_rows);
            let parts = std::mem::take(&mut batch_parts);
            if writer
                .write(&frame(json!({"t":"records","records":rows}), &parts))
                .await
                .is_err()
            {
                return;
            }
            size = 0;
        }
        seq += 1;
        size += record.len() + 64;
        batch_rows.push(json!({"epoch":EPOCH,"seq":seq}));
        batch_parts.push(record);
        batch_parts.push(vec![0; 64]);
    }
    if !batch_rows.is_empty() {
        let _ = writer
            .write(&frame(
                json!({"t":"records","records":batch_rows}),
                &batch_parts,
            ))
            .await;
    }
    let _ = writer.write(&frame(json!({"t":"caughtUp"}), &[])).await;
    // Hold the subscription until the phone leaves, sending what the desktop adds.
    let id = request["stream"].as_str().unwrap_or_default().to_owned();
    let mut sent = seq as usize;
    let mut asked = Value::Null;
    loop {
        tokio::select! {
            read = reader.read() => if !matches!(read, Ok(Some(_))) { return },
            _ = sleep(Duration::from_millis(20)) => {
                let fresh = {
                    let world = world.lock().unwrap();
                    std::iter::once(&world.lists).chain(world.threads.values()).find(|stream| stream.id == id)
                        .map(|stream| stream.records[sent.min(stream.records.len())..].to_vec())
                        .unwrap_or_default()
                };
                // Questions go to live subscribers as passing updates, never stored.
                let questions = {
                    let world = world.lock().unwrap();
                    world.threads.iter().find(|(_, stream)| stream.id == id)
                        .map(|(thread, _)| (thread.clone(), json!(world.questions.get(thread).cloned().unwrap_or_default())))
                };
                if let Some((thread, pending)) = questions {
                    if pending != asked {
                        asked = pending.clone();
                        let delta = json!({"t":"delta","data":{"threadId":thread,"type":"questions.updated","data":{"pending":pending}}});
                        if writer.write(&frame(delta, &[])).await.is_err() {
                            return;
                        }
                    }
                }
                for record in fresh {
                    sent += 1;
                    let rows = vec![json!({"epoch":EPOCH,"seq":sent})];
                    if writer.write(&frame(json!({"t":"records","records":rows}), &[record, vec![0; 64]])).await.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- relay

struct Relay {
    _running: mousse_relay::server::Running,
    path: PathBuf,
    route: String,
    /// The same route, to rewrite its endpoint for an emulator.
    parts: RelayRoute,
}

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A real `mousse-relay` on loopback, the desktop registered on it, and the hint
/// the phone keeps for it. The phone reaches the relay through `phone_link`; the
/// desktop reaches it through `host_link`.
async fn relay(
    desktop: &Desktop,
    phone_link: Profile,
    host_link: Profile,
    wire: Arc<Wire>,
) -> Relay {
    use mousse_relay::{server, state::StateDir};
    let path =
        std::env::temp_dir().join(format!("mousse-perf-relay-{}", hex(&random_bytes::<8>())));
    let dir = StateDir::init(&path, "127.0.0.1:443", &mut mousse_relay::os_rng()).unwrap();
    let running = server::start(server::ServerConfig {
        state: dir.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        limits: RelayLimits::DEFAULT
            .with_overrides(&[("RELAY_STATE_POLL_MS", 100)])
            .unwrap(),
        hosted: None,
    })
    .await
    .unwrap();
    let relay_id = running.relay_id;
    let registration = Arc::new(RelayClientKey::new(SoftwareKey::generate(&mut os_rng())));
    dir.update(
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
    let host_side = shaper(running.local_addr, host_link, Arc::new(Wire::default())).await;
    let link = TargetLink::register(
        &RelayAddr {
            addr: host_side,
            name: None,
        },
        relay_id,
        registration,
        Proof::Register,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    let handle = link.handle();
    let (_commands, commands) = mpsc::unbounded_channel();
    let (events_send, mut events) = mpsc::unbounded_channel();
    tokio::spawn(link.run(
        desktop.allow.subscribe(),
        commands,
        events_send,
        Duration::from_secs(10),
        Duration::from_secs(60),
        64,
    ));
    std::mem::forget(_commands);
    let (host, world, calls, allow) = (
        desktop.host.clone(),
        desktop.world.clone(),
        desktop.calls.clone(),
        desktop.allow.clone(),
    );
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            if let TargetEvent::Incoming { pipe, .. } = event {
                let (host, world, calls, allow) =
                    (host.clone(), world.clone(), calls.clone(), allow.clone());
                tokio::spawn(async move {
                    if let Ok(connection) = host.accept(pipe).await {
                        serve(connection, world, calls, allow).await;
                    }
                });
            }
        }
    });
    let phone_side = shaper(running.local_addr, phone_link, wire).await;
    let parts = RelayRoute {
        endpoint: RelayEndpoint::parse(&phone_side.to_string()).unwrap(),
        relay: relay_id,
        handle,
    };
    Relay {
        _running: running,
        path,
        route: parts.to_hint(),
        parts,
    }
}

// ---------------------------------------------------------------- phone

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
        let home = std::env::temp_dir().join(format!("mousse-perf-{}", hex(&random_bytes::<8>())));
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

async fn pair(desktop: &mut Desktop, phone: &Phone, routes: Vec<String>) {
    let ticket = desktop
        .host
        .invite(InvitationKind::InPerson, routes)
        .unwrap();
    let attempt = MobilePairing::new(phone.identity())
        .unwrap()
        .start_invitation(
            format!("mousse://pair?n=Desktop#{}", ticket.fragment),
            InvitationArrival::InAppScan,
            "Phone".into(),
        )
        .unwrap();
    attempt.update_discovery("perf".into(), vec![desktop.address.to_string()]);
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
}

/// Milliseconds since `start`.
fn ms(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

struct Row {
    action: String,
    first: u64,
    live: u64,
    calls: u64,
    bytes: u64,
}

struct Meter {
    wire: Arc<Wire>,
    calls: Arc<AtomicU64>,
    rows: Vec<Row>,
}

impl Meter {
    fn mark(&self) -> (u64, u64) {
        (
            self.calls.load(SeqCst),
            self.wire.up.load(SeqCst) + self.wire.down.load(SeqCst),
        )
    }

    fn add(&mut self, action: &str, first: u64, live: u64, before: (u64, u64)) {
        let now = self.mark();
        self.rows.push(Row {
            action: action.into(),
            first,
            live,
            calls: now.0 - before.0,
            bytes: now.1 - before.1,
        });
    }
}

async fn wait_online(sessions: &MobileSessions, pin: &str) {
    timeout(WAIT, async {
        let mut status = sessions.statuses();
        while !status
            .computers
            .iter()
            .any(|row| row.identity == pin && row.kind == ComputerStatusKind::Online)
        {
            status = sessions.next_statuses(status.revision).await;
        }
    })
    .await
    .expect("online");
}

/// Open the list; returns (first rows shown, list matching the desktop's).
async fn open_list(
    sessions: &Arc<MobileSessions>,
    pin: &str,
    rows: usize,
) -> (u64, u64, Arc<MobileLists>) {
    let start = Instant::now();
    let lists = MobileLists::new(sessions.clone(), pin.into()).unwrap();
    let mut first = None;
    let mut view = lists.current();
    timeout(WAIT, async {
        loop {
            if view.loaded && !view.threads.is_empty() {
                first.get_or_insert(ms(start));
            }
            if view.loaded && view.failure.is_none() && view.threads.len() == rows {
                return;
            }
            view = lists.next(view.revision).await;
        }
    })
    .await
    .expect("list");
    (first.unwrap(), ms(start), lists)
}

/// Open a thread; returns (first messages shown, `newest` shown).
async fn open_thread(
    sessions: &Arc<MobileSessions>,
    pin: &str,
    thread: &str,
    newest: &str,
) -> (u64, u64, Arc<MobileThread>) {
    let start = Instant::now();
    let reader = MobileThread::new(sessions.clone(), pin.into(), thread.into()).unwrap();
    let mut first = None;
    let mut view = reader.current();
    timeout(WAIT, async {
        loop {
            if view.loaded && !view.messages.is_empty() {
                first.get_or_insert(ms(start));
            }
            if view
                .messages
                .last()
                .is_some_and(|row| row.text.starts_with(newest))
            {
                return;
            }
            view = reader.next(view.revision).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("thread {thread}"));
    (first.unwrap(), ms(start), reader)
}

async fn open_bot(
    sessions: &Arc<MobileSessions>,
    pin: &str,
    bot: &str,
) -> (u64, u64, Arc<MobileBots>) {
    let start = Instant::now();
    let chat = MobileBots::new(sessions.clone(), pin.into(), Some(bot.into())).unwrap();
    let mut first = None;
    let mut view = chat.current();
    timeout(WAIT, async {
        loop {
            if view.loaded && !view.messages.is_empty() {
                first.get_or_insert(ms(start));
            }
            if view.loaded && view.can_send {
                return;
            }
            view = chat.next(view.revision).await;
        }
    })
    .await
    .expect("bot chat");
    (first.unwrap(), ms(start), chat)
}

fn newest_text(world: &Mutex<World>, thread: &str) -> String {
    let world = world.lock().unwrap();
    let stream = &world.threads[thread];
    let last = stream.records.last().unwrap();
    let value: Value = serde_json::from_slice(last).unwrap();
    if value["type"] == "thread.event" {
        value["body"]["data"]["message"]["content"]
            .as_str()
            .unwrap()
            .to_owned()
    } else {
        "lorem".into()
    }
}

async fn run(profile: Profile) -> Vec<Row> {
    let wire = Arc::new(Wire::default());
    let mut desktop = Desktop::start().await;
    let direct = shaper(desktop.address, profile, wire.clone()).await;
    let relay = if profile.relay {
        let host_link = Profile {
            name: "desktop uplink",
            rtt: Duration::from_millis(20),
            bits: 50_000_000,
            loss: 0.0,
            relay: false,
        };
        Some(relay(&desktop, profile, host_link, wire.clone()).await)
    } else {
        None
    };
    let phone = Phone::new();
    let mut routes = vec!["mdns:perf".to_owned()];
    routes.extend(relay.as_ref().map(|relay| relay.route.clone()));
    pair(&mut desktop, &phone, routes).await;
    let pin = desktop.pin();
    // First connection on the same network: it enrolls the phone's relay key.
    {
        let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
        sessions.set_foreground(true).unwrap();
        wait_online(&sessions, &pin).await;
        sleep(Duration::from_millis(500)).await;
        sessions.set_foreground(false).unwrap();
    }
    // Where the phone is now: on the shaped link with no direct route (the saved
    // LAN address is a dead one, as on mobile data), or a direct route through it.
    // PERF_DEAD=fast: the dead address fails at once (as a refused or unroutable
    // address does on a phone) instead of timing out like a dropped LAN address.
    let dead = if std::env::var("PERF_DEAD").as_deref() == Ok("fast") {
        "tcp://dead.invalid:47123".to_owned()
    } else {
        "tcp://10.255.255.1:47123".to_owned()
    };
    phone
        .identity()
        .peers()
        .update(|peers| {
            for peer in peers.iter_mut() {
                peer.last_route = None;
                peer.addresses = if profile.relay {
                    vec![dead.clone()]
                } else {
                    vec![format!("tcp://{direct}")]
                };
                peer.routes
                    .retain(|route| RelayRoute::parse_hint(route).is_some());
            }
        })
        .unwrap();
    let mut meter = Meter {
        wire: wire.clone(),
        calls: desktop.calls.clone(),
        rows: Vec::new(),
    };
    let mut threads = 300;
    // PERF_PASSES=0 skips the two open passes (only the background returns run).
    let passes: usize = std::env::var("PERF_PASSES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2);
    for run in ["empty cache", "warm cache"].into_iter().take(passes) {
        // Cold start: a new process opening sessions, home and the thread list.
        if run == "warm cache" {
            threads = desktop.world.lock().unwrap().add_thread();
        }
        let before = meter.mark();
        let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
        sessions.set_foreground(true).unwrap();
        let (first_rows, live_rows, lists) = open_list(&sessions, &pin, threads).await;
        meter.add(
            &format!("[{run}] cold start to home with threads"),
            first_rows,
            live_rows,
            before,
        );
        // Anything read ahead in the background now (prefetch) is counted on its own.
        let before = meter.mark();
        sleep(Duration::from_secs(8)).await;
        meter.add(
            &format!("[{run}] background read-ahead (8 s)"),
            0,
            0,
            before,
        );

        threads = desktop.world.lock().unwrap().add_thread();
        let before = meter.mark();
        let (first, live, _again) = open_list(&sessions, &pin, threads).await;
        meter.add(&format!("[{run}] threads list again"), first, live, before);
        drop(lists);
        drop(_again);

        for thread in ["big", "typical", "small"] {
            desktop
                .world
                .lock()
                .unwrap()
                .reply(thread, &format!("Fresh reply in {thread} ({run})"));
            let newest = newest_text(&desktop.world, thread);
            let before = meter.mark();
            let (first, live, reader) = open_thread(&sessions, &pin, thread, &newest).await;
            meter.add(
                &format!("[{run}] open thread {thread}"),
                first,
                live,
                before,
            );
            drop(reader);
            sleep(Duration::from_millis(300)).await;
        }
        let before = meter.mark();
        let (first, live, chat) = open_bot(&sessions, &pin, "bot-0").await;
        meter.add(&format!("[{run}] open bot chat"), first, live, before);
        drop(chat);

        // Back to a thread opened a moment ago, after the desktop added a reply.
        desktop
            .world
            .lock()
            .unwrap()
            .reply("big", &format!("Back again ({run})"));
        let before = meter.mark();
        let (first, live, reader) =
            open_thread(&sessions, &pin, "big", &format!("Back again ({run})")).await;
        meter.add(
            &format!("[{run}] switch back to big thread"),
            first,
            live,
            before,
        );

        // 20 seconds in another app, then back with the thread open.
        sessions.set_foreground(false).unwrap();
        sleep(Duration::from_secs(20)).await;
        let away = format!("While away ({run})");
        desktop.world.lock().unwrap().reply("big", &away);
        let before = meter.mark();
        let start = Instant::now();
        sessions.set_foreground(true).unwrap();
        let mut view = reader.current();
        timeout(WAIT, async {
            while !view
                .messages
                .last()
                .is_some_and(|row| row.text.starts_with(&away))
            {
                view = reader.next(view.revision).await;
            }
        })
        .await
        .expect("resume");
        let caught = ms(start);
        meter.add(
            &format!("[{run}] back from background, thread caught up"),
            caught,
            caught,
            before,
        );
        drop(reader);
        sessions.set_foreground(false).unwrap();
        drop(sessions);
        sleep(Duration::from_secs(1)).await;
    }
    // Coming back to the app after some time away, with a thread open.
    let away = std::env::var("PERF_AWAY").unwrap_or_else(|_| "5,30,120,200,30cut".into());
    let sessions = MobileSessions::new(phone.identity(), "Phone".into()).unwrap();
    sessions.set_foreground(true).unwrap();
    let (_, _, _lists) = open_list(&sessions, &pin, threads).await;
    let newest = newest_text(&desktop.world, "small");
    let (_, _, reader) = open_thread(&sessions, &pin, "small", &newest).await;
    for (round, case) in away.split(',').filter(|case| !case.is_empty()).enumerate() {
        let cut = case.ends_with("cut");
        let seconds: u64 = case.trim_end_matches("cut").parse().unwrap();
        sessions.set_foreground(false).unwrap();
        if cut {
            wire.cut.store(wire.connections.load(SeqCst), SeqCst);
        }
        sleep(Duration::from_secs(seconds)).await;
        let text = format!("Reply while away {round}");
        {
            let mut world = desktop.world.lock().unwrap();
            world.reply("small", &text);
            world.questions.insert(
                "small".into(),
                vec![json!({"requestId":format!("q{round}"),
                "threadId":"small","questions":[{"id":"pick","prompt":"Which?",
                "options":[{"id":"a","label":"A"}]}]})],
            );
        }
        let before = meter.mark();
        let start = Instant::now();
        sessions.set_foreground(true).unwrap();
        let shown = Arc::new(Mutex::new(Vec::<String>::new()));
        let watcher = tokio::spawn({
            let sessions = sessions.clone();
            let shown = shown.clone();
            let pin = pin.clone();
            async move {
                let mut status = sessions.statuses();
                loop {
                    if let Some(row) = status.computers.iter().find(|row| row.identity == pin) {
                        let word = format!("{:?}", row.kind);
                        let mut shown = shown.lock().unwrap();
                        if shown.last() != Some(&word) {
                            shown.push(word);
                        }
                    }
                    status = sessions.next_statuses(status.revision).await;
                }
            }
        });
        let mut view = reader.current();
        timeout(WAIT, async {
            while !view
                .messages
                .last()
                .is_some_and(|row| row.text.starts_with(&text))
            {
                if let Some(failure) = view.failure {
                    let word = format!("thread says {failure:?}");
                    let mut shown = shown.lock().unwrap();
                    if shown.last() != Some(&word) {
                        shown.push(word);
                    }
                }
                view = reader.next(view.revision).await;
            }
        })
        .await
        .expect("return");
        let caught = ms(start);
        // A question raised while away shows once the thread is back.
        let question = format!("q{round}");
        let asked = timeout(Duration::from_secs(10), async {
            while !view.requests.iter().any(|request| request.id == question) {
                view = reader.next(view.revision).await;
            }
        })
        .await
        .is_ok();
        assert!(asked, "the question raised while away is not shown");
        watcher.abort();
        let shown = shown.lock().unwrap().join(" > ");
        meter.add(
            &format!(
                "back after {seconds} s away{} (shown: {shown})",
                if cut { ", connection dropped" } else { "" }
            ),
            caught,
            caught,
            before,
        );
    }
    drop(reader);
    eprintln!(
        "{} connections opened on the shaped link",
        wire.connections.load(SeqCst)
    );
    meter.rows
}

/// `perf-link serve <link>`: the fake desktop for the app on an Android emulator,
/// behind the shaper, until stopped. It prints a pairing link and code and allows
/// every pairing request.
async fn serve_for_app(profile: Profile) {
    let mut desktop = Desktop::start().await;
    let wire = Arc::new(Wire::default());
    let shaped = shaper(desktop.address, profile, wire.clone()).await;
    // The emulator reaches this computer's loopback as 10.0.2.2.
    let route = format!("tcp://10.0.2.2:{}", shaped.port());
    let created = desktop
        .host
        .invite(InvitationKind::SendLink, vec![route])
        .unwrap();
    let (code, _) = desktop
        .host
        .invitation_code(&created.ticket.invitation)
        .unwrap();
    println!("link: mousse://pair?n=Desktop#{}", created.fragment);
    println!("code: {}", code.as_str());
    let world = desktop.world.clone();
    tokio::spawn(async move {
        // Something new on the desktop every 20 s, so open screens have news.
        for round in 0.. {
            sleep(Duration::from_secs(20)).await;
            world
                .lock()
                .unwrap()
                .reply("small", &format!("Desktop reply {round}"));
        }
    });
    while let Some(event) = desktop.events.recv().await {
        if let HostEvent::ApprovalRequested(request) = event {
            desktop.host.approve(&request).unwrap();
            println!("approved a pairing");
        }
    }
}

/// A direct listener for the emulator that can be shut, as a desktop that leaves the
/// network: it stops listening and drops every connection through it.
struct Door {
    port: u16,
    tasks: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
}

impl Door {
    async fn open(upstream: SocketAddr) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let tasks: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>> = Default::default();
        let kept = tasks.clone();
        let accept = tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let pipe = tokio::spawn(async move {
                    if let Ok(mut server) = TcpStream::connect(upstream).await {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
                    }
                });
                kept.lock().unwrap().push(pipe);
            }
        });
        tasks.lock().unwrap().push(accept);
        Self { port, tasks }
    }

    fn shut(&self) {
        for task in self.tasks.lock().unwrap().drain(..) {
            task.abort();
        }
    }
}

/// `perf-link serve-upgrade`: the desktop for the app on an Android emulator, on a
/// real relay (on the emulator's loopback through `adb reverse`) and a direct
/// listener. Pair with the link and code it prints: that
/// goes direct and enrolls the phone's relay key. Then the direct listener shuts and
/// the phone is left with the relay, as one paired with "Your own relay". Type `on`
/// to listen on a new port the phone does not know (it prints the `test-lan` extra
/// to hand the app as if its browse found it) and `off` to shut it again.
async fn serve_upgrade() {
    let mut desktop = Desktop::start().await;
    let lan = Profile {
        name: "lan",
        rtt: Duration::from_millis(2),
        bits: 0,
        loss: 0.0,
        relay: false,
    };
    let relay = relay(&desktop, lan, lan, Arc::new(Wire::default())).await;
    // The emulator reaches this computer's loopback as 10.0.2.2, a LAN address, where
    // the phone never dials a relay. The relay stays on the emulator's own loopback
    // through `adb reverse`; the direct listener is on 10.0.2.2.
    let port = relay
        .parts
        .endpoint
        .to_string()
        .rsplit(':')
        .next()
        .unwrap()
        .to_owned();
    println!("first: adb reverse tcp:{port} tcp:{port}");
    let hint = relay.route.clone();
    let first = Door::open(desktop.address).await;
    let created = desktop
        .host
        .invite(
            InvitationKind::SendLink,
            vec![format!("tcp://10.0.2.2:{}", first.port), hint],
        )
        .unwrap();
    let (code, _) = desktop
        .host
        .invitation_code(&created.ticket.invitation)
        .unwrap();
    println!("link: mousse://pair?n=Desktop#{}", created.fragment);
    println!("code: {}", code.as_str());
    let allow = desktop.allow.subscribe();
    tokio::spawn(async move {
        while let Some(event) = desktop.events.recv().await {
            if let HostEvent::ApprovalRequested(request) = event {
                desktop.host.approve(&request).unwrap();
                println!("approved a pairing");
            }
        }
    });
    let mut allow = allow;
    let _ = allow.wait_for(|set| !set.callers.is_empty()).await;
    sleep(Duration::from_secs(2)).await;
    first.shut();
    println!(
        "relay key enrolled; direct listener 10.0.2.2:{} shut",
        first.port
    );
    let mut lines = tokio::io::BufReader::new(tokio::io::stdin());
    let mut door: Option<Door> = None;
    loop {
        let mut line = String::new();
        if tokio::io::AsyncBufReadExt::read_line(&mut lines, &mut line)
            .await
            .unwrap_or(0)
            == 0
        {
            sleep(Duration::from_secs(3600)).await;
            continue;
        }
        match line.trim() {
            "on" => {
                if let Some(old) = door.take() {
                    old.shut();
                }
                let opened = Door::open(desktop.address).await;
                println!(
                    "direct on: adb shell am start -n work.mousse.mobile/.MainActivity --es test-lan 10.0.2.2:{}",
                    opened.port
                );
                door = Some(opened);
            }
            "off" => {
                if let Some(old) = door.take() {
                    old.shut();
                    println!("direct off: 10.0.2.2:{} shut", old.port);
                }
            }
            _ => println!("on | off"),
        }
    }
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    let all = [
        Profile {
            name: "lan",
            rtt: Duration::from_millis(2),
            bits: 0,
            loss: 0.0,
            relay: false,
        },
        Profile {
            name: "direct70",
            rtt: Duration::from_millis(70),
            bits: 10_000_000,
            loss: 0.01,
            relay: false,
        },
        Profile {
            name: "relay70",
            rtt: Duration::from_millis(70),
            bits: 10_000_000,
            loss: 0.01,
            relay: true,
        },
        Profile {
            name: "relay150",
            rtt: Duration::from_millis(150),
            bits: 5_000_000,
            loss: 0.01,
            relay: true,
        },
    ];
    let pick = std::env::var("PERF_LINKS").unwrap_or_else(|_| "lan,relay70,relay150".into());
    if std::env::args().nth(1).as_deref() == Some("serve-upgrade") {
        serve_upgrade().await;
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("serve") {
        let profile = all
            .iter()
            .find(|profile| profile.name == pick)
            .expect("PERF_LINKS names one link");
        serve_for_app(Profile {
            relay: false,
            ..*profile
        })
        .await;
        return;
    }
    for profile in all
        .iter()
        .filter(|profile| pick.split(',').any(|name| name == profile.name))
    {
        let rows = run(*profile).await;
        println!(
            "\n## {} (RTT {} ms, {} Mbit/s, {}% loss{})",
            profile.name,
            profile.rtt.as_millis(),
            if profile.bits == 0 {
                "unlimited".to_owned()
            } else {
                (profile.bits / 1_000_000).to_string()
            },
            profile.loss * 100.0,
            if profile.relay {
                ", through mousse-relay, dead LAN address"
            } else {
                ""
            }
        );
        println!("| action | first content ms | up to date ms | app calls | bytes on link |");
        println!("|---|---:|---:|---:|---:|");
        for row in rows {
            println!(
                "| {} | {} | {} | {} | {} |",
                row.action, row.first, row.live, row.calls, row.bytes
            );
        }
    }
}
