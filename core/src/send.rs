use super::{
    rpc::{self, RpcError},
    Channel,
};
use crate::{CallFailureKind, MobileSessions};
use base64ct::{Base64, Encoding};
use mousse_net_core::mux::PriorityClass;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

const METHOD: &str = "orchestrator.send";
const WIRE: &str = "routed.orchestrator.send";
const BOT_WIRE: &str = "bots.chat.send";
const CHUNK: usize = 24 * 1024;
const IMAGE_BUDGET: usize = 8 * 1024 * 1024;
const STAGE_LIMIT: usize = 25 * 1024 * 1024;
const FILE_REFUSAL: &str = "That isn’t a picture. Attach it with Files.";
/// Files other than pictures in one message to a thread, and their bytes together (desktop's `threadFiles.ts`); as
/// base64 in one staged value they stay under `STAGE_LIMIT`.
const THREAD_FILES: u32 = 10;
const THREAD_FILE_BYTES: u64 = 18 * 1024 * 1024;
/// Files in one message to a bot, and their bytes together (desktop's bot chat: 10 files of up to 25 MB).
const BOT_FILES: u32 = 10;
const BOT_FILE_BYTES: u64 = STAGE_LIMIT as u64;
const FILES_REFUSED: &str = "Your computer doesn’t accept files from phones yet.";
const FILES_TOO_LARGE: &str = "These files are larger together than one message may carry.";

#[derive(uniffi::Record)]
pub struct MobilePhoto {
    pub path: String,
    pub name: String,
}

/// A file other than a picture, picked to go with a message: a copy on this phone and the name it goes by.
#[derive(uniffi::Record)]
pub struct MobileFile {
    pub path: String,
    pub name: String,
}

/// What files other than pictures a chat takes from this phone. A thread's computer lists them in `net.info`
/// (`threadFiles`, with `orchestrator.send` version 11); a bot's chat takes any file its computer can stage.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileFilePolicy {
    pub accepted: bool,
    pub max_files: u32,
    /// The bytes of one message's files together.
    pub max_bytes: u64,
    /// The extensions taken, lower case without the dot; empty when any file is taken.
    pub extensions: Vec<String>,
    /// `max_files` counts the message's pictures too, as a bot's chat does.
    pub pictures: bool,
    /// Why files can't be sent, when they can't.
    pub note: Option<String>,
    /// Why the computer couldn't be asked, when it couldn't.
    pub failure: Option<CallFailureKind>,
}

impl MobileFilePolicy {
    fn refused(note: &str) -> Self {
        Self {
            accepted: false,
            max_files: 0,
            max_bytes: 0,
            extensions: Vec::new(),
            pictures: false,
            note: Some(note.into()),
            failure: None,
        }
    }

    /// The computer couldn't be asked: no files, and why.
    fn unanswered(kind: CallFailureKind) -> Self {
        let note = match kind {
            CallFailureKind::AccessDenied => "This phone may not send files to this computer.",
            CallFailureKind::UpdateNeeded => FILES_REFUSED,
            CallFailureKind::Offline | CallFailureKind::Connecting => {
                "Couldn’t reach the computer to check which files it takes."
            }
            _ => "Couldn’t check which files the computer takes.",
        };
        Self {
            failure: Some(kind),
            ..Self::refused(note)
        }
    }
}

/// What a computer's `net.info` says a chat takes, bounded whatever it claims.
pub(super) fn file_policy(info: &Value, bot: bool) -> MobileFilePolicy {
    if bot {
        return if bot_upload_supported(info) {
            MobileFilePolicy {
                accepted: true,
                max_files: BOT_FILES,
                max_bytes: BOT_FILE_BYTES,
                extensions: Vec::new(),
                pictures: true,
                note: None,
                failure: None,
            }
        } else {
            MobileFilePolicy::refused(FILES_REFUSED)
        };
    }
    let files = &info["threadFiles"];
    let extensions: Vec<String> = files["extensions"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .filter(|it| {
                    !it.is_empty()
                        && it.len() <= 16
                        && it
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
                })
                .take(512)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let max_files = files["maxFiles"]
        .as_u64()
        .unwrap_or(0)
        .min(THREAD_FILES.into()) as u32;
    let max_bytes = files["maxBytes"]
        .as_u64()
        .unwrap_or(0)
        .min(THREAD_FILE_BYTES);
    if files["v"].as_u64() != Some(1)
        || info["routed"]["orchestrator.send"].as_u64().unwrap_or(0) < 11
        || info["routed"]["send.open"].as_u64().unwrap_or(0) < 1
        || extensions.is_empty()
        || max_files == 0
        || max_bytes == 0
    {
        return MobileFilePolicy::refused(FILES_REFUSED);
    }
    MobileFilePolicy {
        accepted: true,
        max_files,
        max_bytes,
        extensions,
        pictures: false,
        note: None,
        failure: None,
    }
}

/// Why a picked file can't join a message that already has `count` files of `bytes` together, or nothing when it can.
/// When the policy counts `pictures`, `count` includes the message's pictures.
#[uniffi::export]
pub fn file_refusal(
    policy: MobileFilePolicy,
    name: String,
    size: u64,
    count: u32,
    bytes: u64,
) -> Option<String> {
    if !policy.accepted {
        return Some(policy.note.unwrap_or_else(|| FILES_REFUSED.into()));
    }
    if count >= policy.max_files {
        let what = if policy.pictures {
            "pictures and files"
        } else {
            "files"
        };
        return Some(format!(
            "One message can carry {} {what}.",
            policy.max_files
        ));
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    if !policy.extensions.is_empty() && !policy.extensions.contains(&extension) {
        return Some(if extension.is_empty() {
            "This computer only takes files with a known type.".into()
        } else {
            format!(
                "This computer doesn’t take .{} files.",
                super::thread::limited(&extension, 16)
            )
        });
    }
    if size == 0 {
        return Some(format!("{} is empty.", super::thread::limited(&name, 80)));
    }
    if size > policy.max_bytes {
        return Some(format!(
            "{} is too large to send.",
            super::thread::limited(&name, 80)
        ));
    }
    if bytes.saturating_add(size) > policy.max_bytes {
        return Some(FILES_TOO_LARGE.into());
    }
    None
}

#[derive(uniffi::Record)]
pub struct MobileSendResult {
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MobileOutgoingStatus {
    Sending,
    Sent,
    Failed,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct MobileOutgoing {
    pub id: String,
    pub text: String,
    pub photos: u32,
    /// Files other than pictures.
    pub files: u32,
    /// This phone's copies of the message's pictures, shown in its bubble until the computer's copy replaces it.
    pub pictures: Vec<String>,
    pub status: MobileOutgoingStatus,
    pub keys: Vec<String>,
    // Older thread records identify the prompt by turn or queue ID. Until the
    // send replies with that ID, new user records can be ahead of the reply.
    pub before_dispatch: Option<Vec<String>>,
}

#[derive(Clone, Default, uniffi::Record)]
pub struct MobileOutbox {
    pub revision: u64,
    pub rows: Vec<MobileOutgoing>,
}

#[uniffi::export]
pub fn visible_outgoing(rows: Vec<MobileOutgoing>, confirmed: Vec<String>) -> Vec<MobileOutgoing> {
    rows.into_iter()
        .filter(|row| !row.keys.iter().any(|key| confirmed.contains(key)))
        .collect()
}

#[uniffi::export]
pub fn held_host_rows(rows: Vec<Vec<String>>, outgoing: Vec<MobileOutgoing>) -> Vec<u32> {
    let Some(before) = outgoing.iter().find_map(|row| row.before_dispatch.as_ref()) else {
        return Vec::new();
    };
    let before: std::collections::HashSet<_> = before.iter().collect();
    rows.iter()
        .enumerate()
        .filter(|(_, keys)| !keys.is_empty() && keys.iter().all(|key| !before.contains(key)))
        .map(|(index, _)| index as u32)
        .collect()
}

fn key(kind: &str, value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 512)
        .map(|id| format!("{kind}:{id}"))
}

pub(super) fn conversation_send_keys(value: &Value) -> Vec<String> {
    if value["role"] != "user" || value["hidden"] == true || !value["launchedThread"].is_null() {
        return Vec::new();
    }
    [
        key("request", &value["clientRequestId"]),
        key("turn", &value["turnId"]),
        key("queue", &value["queueItemId"]),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub(super) fn bot_send_keys(value: &Value) -> Vec<String> {
    if value["author"] == "owner" {
        key("request", &value["clientRequestId"])
            .into_iter()
            .collect()
    } else {
        Vec::new()
    }
}

fn send_keys(ack: &Value, bot: bool) -> Vec<String> {
    if bot {
        return Vec::new();
    }
    [
        key("turn", &ack["runId"]),
        key("queue", &ack["queueItem"]["id"]),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn finish_row(row: &mut MobileOutgoing, result: &Result<Value, Failure>, bot: bool) {
    row.before_dispatch = None;
    match result {
        Ok(ack) => {
            row.status = MobileOutgoingStatus::Sent;
            row.keys.extend(send_keys(ack, bot));
        }
        Err(_) => row.status = MobileOutgoingStatus::Failed,
    }
}

struct Outbox {
    // Only regular thread views use these keys, and they contain no message content.
    transcript_keys: std::sync::Mutex<Vec<String>>,
    busy: tokio::sync::Mutex<()>,
    updates: tokio::sync::watch::Sender<MobileOutbox>,
}

impl Outbox {
    fn show(&self, row: MobileOutgoing) {
        self.updates.send_modify(|state| {
            state.rows.retain(|old| old.id != row.id);
            if state.rows.len() >= 32 {
                state.rows.remove(0);
            }
            state.rows.push(row);
            state.revision += 1;
        });
    }

    fn await_host_keys(&self, id: &str) {
        let before = self.transcript_keys.lock().unwrap().clone();
        self.updates.send_if_modified(|state| {
            let Some(row) = state.rows.iter_mut().find(|row| row.id == id) else {
                return false;
            };
            row.before_dispatch = Some(before);
            state.revision += 1;
            true
        });
    }
}

static TRACE_SENDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[uniffi::export]
pub fn set_send_tracing(enabled: bool) {
    TRACE_SENDS.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

fn trace(start: Instant, stage: &str) {
    if tracing() {
        trace_event(&format!(
            "{stage} +{:.1} ms",
            start.elapsed().as_secs_f64() * 1000.0
        ));
    }
}

pub(super) fn tracing() -> bool {
    TRACE_SENDS.load(std::sync::atomic::Ordering::Relaxed)
        || std::env::var_os("MOUSSE_MOBILE_SEND_TRACE").is_some()
}

pub(super) fn trace_event(stage: &str) {
    #[cfg(not(target_os = "android"))]
    eprintln!("mobile send {stage}");
    #[cfg(target_os = "android")]
    {
        use std::ffi::{c_char, c_int, CString};
        #[link(name = "log")]
        extern "C" {
            fn __android_log_write(
                priority: c_int,
                tag: *const c_char,
                text: *const c_char,
            ) -> c_int;
        }
        if let Ok(stage) = CString::new(stage) {
            // Android copies the nul-terminated strings before returning.
            unsafe { __android_log_write(3, c"MousseSend".as_ptr(), stage.as_ptr()) };
        }
    }
}

type Failure = (CallFailureKind, Option<String>);

fn failure(kind: CallFailureKind, reason: &str) -> Failure {
    (kind, Some(reason.into()))
}

fn rpc_failure(error: RpcError) -> Failure {
    (error.kind(), error.reason().map(str::to_owned))
}

fn disk(_: io::Error) -> Failure {
    failure(
        CallFailureKind::DidNotAnswer,
        "The message couldn't be saved on this phone.",
    )
}

fn too_large() -> Failure {
    failure(
        CallFailureKind::DidNotAnswer,
        "That is too large to send to another computer.",
    )
}

#[derive(Serialize, Deserialize)]
struct ManifestItem {
    size: u64,
    blob: String,
}

#[derive(Serialize, Deserialize)]
struct BotPhoto {
    name: String,
    item: ManifestItem,
}

#[derive(Serialize, Deserialize)]
struct Pending {
    id: String,
    text: String,
    image: Option<ManifestItem>,
    content: Option<ManifestItem>,
    #[serde(default)]
    bot_photos: Vec<BotPhoto>,
    #[serde(default)]
    preview: Option<String>,
    #[serde(default)]
    photo_count: u32,
    /// The skill the message runs as its chat mode, picked from the `/` or `@` list.
    #[serde(default)]
    skill: Option<String>,
    /// A thread message's files other than pictures, as the staged value `files`. A bot message's are in `bot_photos`.
    #[serde(default)]
    files: Option<ManifestItem>,
    #[serde(default)]
    file_count: u32,
    /// The phone's copies of the pictures, shown in the message's bubble (see `keep_shown`).
    #[serde(default)]
    shown: Vec<String>,
    /// A bot message's reply: the id of the message it answers, sent as `replyTo`.
    #[serde(default)]
    reply_to: Option<String>,
}

/// A new message: its words, pictures, other files and the skill it runs as.
struct Draft {
    text: String,
    photos: Vec<MobilePhoto>,
    files: Vec<MobileFile>,
    skill: Option<String>,
    reply_to: Option<String>,
}

impl Pending {
    fn outgoing(&self) -> MobileOutgoing {
        let photos = if self.file_count > 0 {
            self.photo_count
        } else {
            self.photo_count
                .max(self.bot_photos.len() as u32)
                .max(u32::from(self.image.is_some()))
        };
        let mut row = outgoing(
            self.id.clone(),
            self.preview.as_deref().unwrap_or(&self.text),
            photos,
            self.file_count,
            MobileOutgoingStatus::Failed,
        );
        row.pictures = self
            .shown
            .iter()
            .filter(|path| Path::new(path).is_file())
            .cloned()
            .collect();
        row
    }
}

fn outgoing(
    id: String,
    text: &str,
    photos: u32,
    files: u32,
    status: MobileOutgoingStatus,
) -> MobileOutgoing {
    MobileOutgoing {
        keys: vec![format!("request:{id}")],
        id,
        text: super::thread::limited(text, 4096),
        photos,
        files,
        pictures: Vec::new(),
        status,
        before_dispatch: None,
    }
}

/// Where a composer keeps the pictures its unconfirmed messages show: one folder per message, beside its outbox.
fn shown_root(outbox: &Path) -> PathBuf {
    outbox.with_extension("shown")
}

/// Keeps this phone's copy of each picture of message `id` (a hard link where it can, else a copy), so its bubble
/// can show them while the message goes and until the computer's copy replaces it. A picture that can't be kept is
/// left out; the message still goes.
fn keep_shown(outbox: &Path, id: &str, photos: &[MobilePhoto]) -> Vec<String> {
    let folder = shown_root(outbox).join(hex(&Sha256::digest(id)));
    if photos.is_empty() || fs::create_dir_all(&folder).is_err() {
        return Vec::new();
    }
    photos
        .iter()
        .take(16)
        .enumerate()
        .filter_map(|(index, photo)| {
            let target = folder.join(index.to_string());
            let kept = fs::hard_link(&photo.path, &target).is_ok()
                || fs::copy(&photo.path, &target).is_ok();
            kept.then(|| target.to_string_lossy().into_owned())
        })
        .collect()
}

/// Drops the kept pictures of every message but `keep` (by id).
fn prune_shown(outbox: &Path, keep: &[String]) {
    let root = shown_root(outbox);
    let Ok(entries) = fs::read_dir(&root) else {
        return;
    };
    let keep: Vec<String> = keep.iter().map(|id| hex(&Sha256::digest(id))).collect();
    for entry in entries.flatten() {
        if !keep
            .iter()
            .any(|name| entry.file_name().to_str() == Some(name))
        {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[derive(uniffi::Object)]
pub struct MobileComposer {
    sessions: Arc<MobileSessions>,
    computer: String,
    thread: String,
    bot: bool,
    path: PathBuf,
    outbox: Arc<Outbox>,
}

/// The folder holding every unsent message for one computer.
pub(crate) fn outbox_root(sandbox: &Path, computer: &str) -> PathBuf {
    sandbox
        .join("outbox")
        .join(format!("computer-{}", hex(&Sha256::digest(computer))))
}

// Several screen instances can briefly hold the same outbox during navigation.
fn outbox(path: &Path) -> Arc<Outbox> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock, Weak};
    type Locks = HashMap<PathBuf, Weak<Outbox>>;
    static LOCKS: OnceLock<Mutex<Locks>> = OnceLock::new();
    let mut locks = LOCKS.get_or_init(Mutex::default).lock().unwrap();
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(path).and_then(Weak::upgrade) {
        return lock;
    }
    let initial = MobileOutbox {
        rows: read_pending(path)
            .ok()
            .map(|pending| pending.outgoing())
            .into_iter()
            .collect(),
        ..MobileOutbox::default()
    };
    // Pictures kept for messages the computer has since shown (or a run that ended) aren't needed any more.
    prune_shown(
        path,
        &initial
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>(),
    );
    let lock = Arc::new(Outbox {
        transcript_keys: std::sync::Mutex::new(Vec::new()),
        busy: tokio::sync::Mutex::new(()),
        updates: tokio::sync::watch::channel(initial).0,
    });
    locks.insert(path.into(), Arc::downgrade(&lock));
    lock
}

#[uniffi::export]
impl MobileComposer {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>, computer: String, thread: String) -> Arc<Self> {
        Self::for_target(sessions, computer, thread, false)
    }

    #[uniffi::constructor]
    pub fn for_bot(sessions: Arc<MobileSessions>, computer: String, bot: String) -> Arc<Self> {
        Self::for_target(sessions, computer, bot, true)
    }

    pub fn has_pending(&self) -> bool {
        self.path.join("pending.json").is_file()
    }

    pub fn current_outbox(&self) -> MobileOutbox {
        self.outbox.updates.borrow().clone()
    }

    pub async fn next_outbox(&self, after: u64) -> MobileOutbox {
        let mut updates = self.outbox.updates.subscribe();
        let _ = updates.wait_for(|state| state.revision > after).await;
        let state = updates.borrow().clone();
        state
    }

    pub fn confirm_outgoing(&self, confirmed: Vec<String>) {
        if !self.bot {
            *self.outbox.transcript_keys.lock().unwrap() =
                confirmed.iter().take(800).cloned().collect();
        }
        let changed = self.outbox.updates.send_if_modified(|state| {
            let rows = visible_outgoing(state.rows.clone(), confirmed);
            if rows.len() == state.rows.len() {
                return false;
            }
            state.rows = rows;
            state.revision += 1;
            true
        });
        if changed {
            self.prune_shown();
        }
    }

    pub fn discard_pending(&self) -> bool {
        let Ok(_guard) = self.outbox.busy.try_lock() else {
            return false;
        };
        if self.clear().is_err() {
            return false;
        }
        self.outbox.updates.send_modify(|state| {
            state
                .rows
                .retain(|row| row.status != MobileOutgoingStatus::Failed);
            state.revision += 1;
        });
        self.prune_shown();
        true
    }

    pub async fn send(self: Arc<Self>, text: String, photos: Vec<MobilePhoto>) -> MobileSendResult {
        self.attempt(Some(Draft {
            text,
            photos,
            files: Vec::new(),
            skill: None,
            reply_to: None,
        }))
        .await
    }

    /// A message with its pictures, other files and the skill it runs as (picked from the `/` or `@` list). In a bot
    /// chat, [reply_to] is the id of the message it answers (desktop's `replyTo`); a thread's reply carries its quote in
    /// the text instead (`quoted_reply`).
    #[uniffi::method(default(reply_to = None))]
    pub async fn send_message(
        self: Arc<Self>,
        text: String,
        photos: Vec<MobilePhoto>,
        files: Vec<MobileFile>,
        skill: Option<String>,
        reply_to: Option<String>,
    ) -> MobileSendResult {
        self.attempt(Some(Draft {
            text,
            photos,
            files,
            skill,
            reply_to,
        }))
        .await
    }

    /// What files other than pictures this chat takes, read from its computer.
    pub async fn file_policy(&self) -> MobileFilePolicy {
        let bot = self.bot;
        let read = super::thread_actions::on_core_runtime(gated(
            &self.sessions,
            &self.computer,
            |app| async move { Ok(file_policy(app.info().await?, bot)) },
        ))
        .await;
        match read {
            Ok(Ok(policy)) => policy,
            Ok(Err(error)) => MobileFilePolicy::unanswered(error.kind()),
            Err(_) => MobileFilePolicy::unanswered(CallFailureKind::DidNotAnswer),
        }
    }

    pub async fn retry(self: Arc<Self>) -> MobileSendResult {
        self.attempt(None).await
    }
}

impl MobileComposer {
    /// Drops the kept pictures of messages no longer shown here.
    fn prune_shown(&self) {
        let ids: Vec<String> = self
            .outbox
            .updates
            .borrow()
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect();
        prune_shown(&self.path, &ids);
    }

    fn for_target(
        sessions: Arc<MobileSessions>,
        computer: String,
        thread: String,
        bot: bool,
    ) -> Arc<Self> {
        let target = if bot {
            serde_json::to_vec(&(&computer, "bot", &thread))
        } else {
            serde_json::to_vec(&(&computer, &thread))
        };
        let key = hex(&Sha256::digest(target.unwrap()));
        let path = outbox_root(&sessions.identity.sandbox, &computer).join(&key);
        // Earlier builds kept every outbox directly under `outbox/`. Move one into
        // its computer's folder when it is first opened, so Forget can find it.
        let legacy = sessions.identity.sandbox.join("outbox").join(&key);
        if legacy.is_dir() && !path.exists() {
            let _ = fs::create_dir_all(path.parent().expect("outbox has a parent"))
                .and_then(|_| fs::rename(&legacy, &path));
        }
        Arc::new(Self {
            sessions,
            computer,
            thread,
            bot,
            outbox: outbox(&path),
            path,
        })
    }

    async fn exchange(&self, app: &super::AppConnection, header: Value) -> Result<Value, RpcError> {
        if self.bot {
            rpc::exchange_on("mousse.botrpc", &app.transport, header).await
        } else {
            rpc::unwrap_routed(rpc::exchange(&app.transport, header).await?)
        }
    }

    async fn attempt(self: Arc<Self>, draft: Option<Draft>) -> MobileSendResult {
        let result = match crate::pairing::runtime() {
            Ok(runtime) => runtime
                .spawn(async move { self.run(draft).await })
                .await
                .unwrap_or(Err((CallFailureKind::MayHaveHappened, None))),
            Err(_) => Err((CallFailureKind::DidNotAnswer, None)),
        };
        let (failure, reason) = result
            .err()
            .map_or((None, None), |(kind, reason)| (Some(kind), reason));
        MobileSendResult { failure, reason }
    }

    async fn run(&self, draft: Option<Draft>) -> Result<(), Failure> {
        let start = Instant::now();
        let _guard = self
            .outbox
            .busy
            .try_lock()
            .map_err(|_| failure(CallFailureKind::Busy, "Sending…"))?;
        let (mut row, prepared) = if let Some(draft) = draft {
            if self.has_pending() {
                return Err(failure(
                    CallFailureKind::Busy,
                    "Retry the previous message first.",
                ));
            }
            let id = rpc::request_id().map_err(rpc_failure)?;
            let mut row = outgoing(
                id.clone(),
                &draft.text,
                draft.photos.len() as u32,
                draft.files.len() as u32,
                MobileOutgoingStatus::Sending,
            );
            row.pictures = keep_shown(&self.path, &id, &draft.photos);
            self.outbox.show(row.clone());
            trace(start, "pending");
            // Photo staging and the durability barriers must not occupy a runtime worker.
            let path = self.path.clone();
            let bot = self.bot;
            let shown = row.pictures.clone();
            let prepared =
                tokio::task::spawn_blocking(move || prepare(&path, id, draft, bot, shown))
                    .await
                    .map_err(|_| {
                        failure(
                            CallFailureKind::DidNotAnswer,
                            "The message couldn't be saved on this phone.",
                        )
                    })
                    .and_then(|result| result);
            (row, prepared)
        } else {
            let pending = read_pending(&self.path)?;
            let mut row = pending.outgoing();
            row.status = MobileOutgoingStatus::Sending;
            self.outbox.show(row.clone());
            (row, Ok(pending))
        };
        let sent = match prepared {
            Ok(pending) => {
                trace(start, "outbox ready");
                self.deliver(&pending, start).await
            }
            Err(error) => Err(error),
        };
        finish_row(&mut row, &sent, self.bot);
        self.outbox.updates.send_if_modified(|state| {
            let Some(shown) = state.rows.iter_mut().find(|shown| shown.id == row.id) else {
                // The host record already replaced this row.
                return false;
            };
            *shown = row;
            state.revision += 1;
            true
        });
        if sent.is_ok() {
            self.clear()?;
        }
        sent.map(|_| ())
    }

    fn clear(&self) -> Result<(), Failure> {
        let pending = self.path.join("pending.json");
        if pending.exists() {
            fs::remove_file(pending).map_err(disk)?;
            File::open(&self.path)
                .and_then(|dir| dir.sync_all())
                .map_err(disk)?;
        }
        if self.path.exists() {
            fs::remove_dir_all(&self.path).map_err(disk)?;
        }
        Ok(())
    }

    async fn deliver(&self, pending: &Pending, start: Instant) -> Result<Value, Failure> {
        let marker = self.path.join("dispatched");
        if marker.is_file() {
            return self.receipt(&pending.id).await;
        }
        let (wire, mut args) = send_args(&self.thread, self.bot, pending);
        let staged = staged_values(pending);
        if !staged.is_empty() {
            let mut status = self.sessions.status_receiver();
            let open = loop {
                match self.upload(pending, &staged).await {
                    Ok(value) => break value,
                    Err(error)
                        if matches!(
                            error.0,
                            CallFailureKind::Offline | CallFailureKind::Connecting
                        ) =>
                    {
                        tokio::time::timeout(Duration::from_secs(30), status.changed())
                            .await
                            .map_err(|_| {
                                failure(CallFailureKind::Offline, "The connection was lost.")
                            })?
                            .map_err(|_| {
                                failure(CallFailureKind::Offline, "The connection was lost.")
                            })?;
                    }
                    Err(error) => return Err(error),
                }
            };
            if open["state"] == "accepted" {
                return self.receipt(&pending.id).await;
            }
            let stages = open["items"].as_array().ok_or_else(unreadable)?;
            if self.bot {
                args["sent"] = Value::Array(
                    pending
                        .bot_photos
                        .iter()
                        .zip(stages)
                        .map(|(photo, stage)| json!({"name":photo.name,"stage":stage["stage"]}))
                        .collect(),
                );
            } else {
                if pending.content.is_some() {
                    args.as_object_mut().unwrap().remove("content");
                }
                args["stagedValues"] = staged
                    .iter()
                    .zip(stages)
                    .map(|((key, _), item)| (key.clone(), item["stage"].clone()))
                    .collect::<serde_json::Map<_, _>>()
                    .into();
            }
        }
        let id = &pending.id;
        let claim = &marker;
        let result = self
            .sessions
            .call_app(&self.computer, true, |app| async move {
                Ok(async {
                    trace(start, "session ready");
                    let access = async {
                        if self.bot {
                            rpc::bot(
                                &app.transport,
                                "bridge.bot.open",
                                json!({"botId":self.thread}),
                            )
                            .await?;
                        }
                        Ok(())
                    };
                    let mut header = rpc::call_header(id, wire, args, 12_000);
                    let method = if self.bot { BOT_WIRE } else { METHOD };
                    header["idem"] = format!("{method}:{id}").into();
                    if self.bot && super::Frame::encode_json(&header).is_err() {
                        self.clear()?;
                        return Err(too_large());
                    }
                    match dispatch(claim, access, || async {
                        if !self.bot {
                            self.outbox.await_host_keys(id);
                        }
                        trace(start, "dispatch");
                        let reply = self.exchange(&app, header).await;
                        trace(start, "reply");
                        reply
                    })
                    .await
                    .map_err(disk)?
                    {
                        Ok(reply) => Ok(reply),
                        Err(error) if definitive_refusal(&error) => {
                            self.clear()?;
                            Err(rpc_failure(error))
                        }
                        Err(error) => Err(rpc_failure(error)),
                    }
                }
                .await)
            })
            .await
            .map_err(|error| rpc_failure(rpc::call_failure(error.kind)))
            .and_then(|result| result);
        if let Err((kind, _)) = &result {
            if marker.is_file()
                && matches!(
                    kind,
                    CallFailureKind::Offline
                        | CallFailureKind::DidNotAnswer
                        | CallFailureKind::MayHaveHappened
                )
            {
                trace(start, "reply uncertain; recovering receipt");
                return self.receipt(id).await;
            }
        }
        result
    }

    async fn receipt(&self, id: &str) -> Result<Value, Failure> {
        let result = gated(&self.sessions, &self.computer, |app| async move {
            self.exchange(&app, json!({"t":"result.get","id":id,"deadline":5000}))
                .await
        })
        .await;
        match result {
            Ok(reply) => return Ok(reply),
            Err(error) if error.kind() == CallFailureKind::AccessDenied => {
                return Err(rpc_failure(error))
            }
            Err(_) => {}
        }
        if self.bot {
            let page = gated(&self.sessions, &self.computer, |app| async move {
                rpc::bot(
                    &app.transport,
                    "bots.chat.list",
                    json!({"botId":self.thread}),
                )
                .await
            })
            .await;
            return match page {
                Ok(page)
                    if page["messages"].as_array().is_some_and(|rows| {
                        rows.iter()
                            .any(|row| row["author"] == "owner" && row["clientRequestId"] == id)
                    }) =>
                {
                    Ok(Value::Null)
                }
                Err(error) if error.kind() == CallFailureKind::AccessDenied => {
                    Err(rpc_failure(error))
                }
                _ => Err((CallFailureKind::MayHaveHappened, None)),
            };
        }
        let accepted = super::thread::read(
            &self.sessions,
            &self.computer,
            "routed.orchestrator.sendAccepted",
            json!({"threadId":self.thread,"clientRequestId":id}),
        )
        .await;
        if let Ok(reply) = accepted {
            if reply["accepted"] == true {
                return Ok(reply);
            }
        }
        Err((CallFailureKind::MayHaveHappened, None))
    }

    async fn upload(
        &self,
        pending: &Pending,
        items: &[(String, &ManifestItem)],
    ) -> Result<Value, Failure> {
        let wire_items: Vec<_> = items.iter().map(|(_, value)| value).collect();
        let (method, manifest) = if self.bot {
            (
                "bots.send.open",
                json!({"send":send_id(BOT_WIRE, &pending.id),"botId":self.thread,"items":wire_items}),
            )
        } else {
            (
                "routed.send.open",
                json!({"send":send_id(METHOD, &pending.id),"method":METHOD,"items":wire_items}),
            )
        };
        let open = gated(&self.sessions, &self.computer, |app| async move {
            let info = app.info().await?;
            let supported = if self.bot {
                bot_upload_supported(info)
            } else {
                info["routed"]["send.open"].as_u64().unwrap_or(0) >= 1
            };
            if !supported {
                return Err(rpc::call_failure(CallFailureKind::UpdateNeeded));
            }
            let id = rpc::request_id()?;
            let mut header = rpc::call_header(&id, method, manifest, 5000);
            header["idem"] = format!("send.open:{id}").into();
            self.exchange(&app, header).await
        })
        .await
        .map_err(rpc_failure)?;
        let stages = open["items"]
            .as_array()
            .filter(|stages| stages.len() == items.len())
            .ok_or_else(unreadable)?;
        if !matches!(
            open["state"].as_str(),
            Some("receiving" | "complete" | "accepted")
        ) {
            return Err(unreadable());
        }
        for ((key, item), stage) in items.iter().zip(stages) {
            let name = stage["stage"]
                .as_str()
                .filter(|id| id.starts_with("stg_") && id.len() <= 128)
                .ok_or_else(unreadable)?;
            let offset = stage["received"]
                .as_u64()
                .filter(|&n| n <= item.size)
                .ok_or_else(unreadable)?;
            if open["state"] == "accepted" || offset == item.size {
                continue;
            }
            let file = File::open(self.path.join(key)).map_err(disk)?;
            self.sessions
                .call_app_for(&self.computer, false, Duration::from_secs(600), |app| async move {
                    Ok(put(&app.transport, name, file, offset, item.size).await)
                })
                .await
                .map_err(|error| rpc_failure(rpc::call_failure(error.kind)))?
                .map_err(rpc_failure)?;
        }
        Ok(open)
    }
}

async fn gated<T, F, Fut>(
    sessions: &MobileSessions,
    computer: &str,
    invoke: F,
) -> Result<T, RpcError>
where
    F: FnOnce(Arc<super::AppConnection>) -> Fut,
    Fut: std::future::Future<Output = Result<T, RpcError>>,
{
    sessions
        .call_app(computer, false, |app| async move { Ok(invoke(app).await) })
        .await
        .map_err(|error| rpc::call_failure(error.kind))?
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(&mut out, "{byte:02x}").unwrap();
        out
    })
}

fn send_id(method: &str, id: &str) -> String {
    let digest = hex(&Sha256::digest(format!("{method}\n{id}").as_bytes()));
    format!("snd_{}", &digest[..32])
}

async fn put(
    transport: &mousse_net_io::Connection,
    stage: &str,
    mut file: File,
    offset: u64,
    size: u64,
) -> Result<(), RpcError> {
    let mut channel = Channel::open_at(transport, "mousse.put", PriorityClass::Bulk).await?;
    channel
        .send(json!({"t":"stage.put","stage":stage,"offset":offset,"bytes":size-offset}))
        .await?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|_| RpcError::protocol())?;
    let mut buf = vec![0; CHUNK];
    let mut at = offset;
    while at < size {
        let n = (size - at).min(CHUNK as u64) as usize;
        file.read_exact(&mut buf[..n])
            .map_err(|_| RpcError::protocol())?;
        tokio::time::timeout(Duration::from_secs(60), channel.send_part(&buf[..n]))
            .await
            .map_err(|_| rpc::call_failure(CallFailureKind::DidNotAnswer))??;
        at += n as u64;
    }
    channel.send(json!({"t":"commit"})).await?;
    let mut held = offset;
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(60), channel.read())
            .await
            .map_err(|_| rpc::call_failure(CallFailureKind::DidNotAnswer))??;
        match frame.header["t"].as_str() {
            Some("error") => return Err(rpc::refusal(&frame.header["error"])),
            Some("held") => {
                held = frame.header["received"]
                    .as_u64()
                    .filter(|&n| n >= held && n <= size)
                    .ok_or_else(RpcError::protocol)?;
            }
            Some("stored") if frame.header["received"] == size => {
                channel.finish();
                return Ok(());
            }
            _ => return Err(RpcError::protocol()),
        }
    }
}

fn unreadable() -> Failure {
    failure(
        CallFailureKind::DidNotAnswer,
        "The other computer sent an unreadable reply.",
    )
}

fn definitive_refusal(error: &RpcError) -> bool {
    matches!(error, RpcError::Refused { code, .. }
        if !matches!(code.as_str(), "outcome_uncertain" | "computer_outcome_uncertain" | "deadline_exceeded" | "peer_offline" | "internal"))
}

pub(super) fn bot_upload_supported(info: &Value) -> bool {
    info["bots"]["bots.send.open"].as_u64().unwrap_or(0) >= 1
        && info["bots"][BOT_WIRE].as_u64().unwrap_or(0) >= 2
}

async fn dispatch<A, F, R>(marker: &Path, access: A, send: F) -> io::Result<Result<Value, RpcError>>
where
    A: std::future::Future<Output = Result<(), RpcError>>,
    F: FnOnce() -> R,
    R: std::future::Future<Output = Result<Value, RpcError>>,
{
    if let Err(error) = access.await {
        return Ok(Err(error));
    }
    // A restart after claiming may only look up this write.
    claim_dispatch(marker)?;
    Ok(send().await)
}

fn claim_dispatch(marker: &Path) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(marker)?
        .sync_all()?;
    File::open(marker.parent().expect("outbox marker has a parent"))?.sync_all()
}

/// The values a send uploads ahead of its call, each by the name of its file in the outbox.
fn staged_values(pending: &Pending) -> Vec<(String, &ManifestItem)> {
    let mut staged: Vec<_> = [
        ("content", &pending.content),
        ("images", &pending.image),
        ("files", &pending.files),
    ]
    .into_iter()
    .filter_map(|(key, item)| item.as_ref().map(|item| (key.to_owned(), item)))
    .collect();
    staged.extend(
        pending
            .bot_photos
            .iter()
            .enumerate()
            .map(|(index, photo)| (format!("photo-{index}"), &photo.item)),
    );
    staged
}

fn read_pending(path: &Path) -> Result<Pending, Failure> {
    let file = File::open(path.join("pending.json")).map_err(disk)?;
    serde_json::from_reader(file.take(192 * 1024)).map_err(|_| unreadable())
}

/// The method and first arguments of a send. A picked skill goes as the message's chat mode, as
/// desktop's composer sends it; the computer checks that it offers the skill.
fn send_args(target: &str, bot: bool, pending: &Pending) -> (&'static str, Value) {
    if bot {
        let mut args = json!({"botId":target,"text":pending.text,"clientRequestId":pending.id});
        if let Some(reply_to) = &pending.reply_to {
            args["replyTo"] = json!(reply_to);
        }
        return (BOT_WIRE, args);
    }
    let mut args = json!({"threadId":target,"content":pending.text,"clientRequestId":pending.id});
    if let Some(skill) = &pending.skill {
        args["mode"] = json!({"type":"skill","skillId":skill});
    }
    (WIRE, args)
}

fn prepare(
    path: &Path,
    id: String,
    draft: Draft,
    bot: bool,
    shown: Vec<String>,
) -> Result<Pending, Failure> {
    let Draft {
        text,
        photos,
        files,
        skill,
        reply_to,
    } = draft;
    if bot && photos.len() + files.len() > BOT_FILES as usize {
        return Err(failure(
            CallFailureKind::DidNotAnswer,
            "One message can carry 10 pictures and files.",
        ));
    }
    if (bot && text.len() > 32 * 1024)
        || text.len() > STAGE_LIMIT / 6
        || photos.len() > 16
        || files.len() > THREAD_FILES as usize
    {
        return Err(too_large());
    }
    if path.join("dispatched").exists() {
        fs::remove_file(path.join("dispatched")).map_err(disk)?;
    }
    fs::create_dir_all(path).map_err(disk)?;
    let photo_count = photos.len() as u32;
    let file_count = files.len() as u32;
    let preview = (!bot && text.len() > CHUNK).then(|| super::thread::limited(&text, 4096));
    let (bot_photos, photos, files) = if bot {
        let mut sent = save_bot_photos(path, photos)?;
        let first = sent.len();
        sent.extend(save_bot_files(path, files, first)?);
        (sent, Vec::new(), None)
    } else {
        let files = if files.is_empty() {
            None
        } else {
            Some(encode_files(path, files)?)
        };
        (Vec::new(), photos, files)
    };
    let image = if photos.is_empty() {
        None
    } else {
        Some(encode_images(path, photos)?)
    };
    let (text, content) = if !bot && text.len() > CHUNK {
        let bytes = serde_json::to_vec(&text).map_err(|_| unreadable())?;
        (String::new(), Some(save_value(path, "content", &bytes)?))
    } else {
        (text, None)
    };
    let pending = Pending {
        id,
        text,
        image,
        content,
        bot_photos,
        preview,
        photo_count,
        skill: skill.filter(|skill| !bot && !skill.is_empty() && skill.len() <= 256),
        files,
        file_count,
        shown,
        reply_to: reply_to.filter(|id| bot && !id.is_empty() && id.len() <= 200),
    };
    let tmp = path.join("pending.tmp");
    let mut file = File::create(&tmp).map_err(disk)?;
    serde_json::to_writer(&mut file, &pending).map_err(|_| unreadable())?;
    file.sync_all().map_err(disk)?;
    fs::rename(tmp, path.join("pending.json")).map_err(disk)?;
    File::open(path)
        .and_then(|dir| dir.sync_all())
        .map_err(disk)?;
    Ok(pending)
}

/// A file's name as it goes: trimmed, at most `max` characters, never empty.
fn file_name(name: &str, max: usize, fallback: &str) -> String {
    let name: String = name.trim().chars().take(max).collect();
    if name.is_empty() {
        fallback.into()
    } else {
        name
    }
}

fn save_value(path: &Path, key: &str, bytes: &[u8]) -> Result<ManifestItem, Failure> {
    let mut file = File::create(path.join(key)).map_err(disk)?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(disk)?;
    Ok(ManifestItem {
        size: bytes.len() as u64,
        blob: format!("blb_{}", hex(&Sha256::digest(bytes))),
    })
}

fn save_bot_photos(path: &Path, photos: Vec<MobilePhoto>) -> Result<Vec<BotPhoto>, Failure> {
    let mut remaining = IMAGE_BUDGET;
    photos
        .into_iter()
        .enumerate()
        .map(|(index, photo)| {
            let file = File::open(&photo.path).map_err(disk)?;
            let mut bytes = Vec::new();
            file.take(remaining as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(disk)?;
            if bytes.len() > remaining {
                return Err(too_large());
            }
            remaining -= bytes.len();
            if !matches!(sniff_photo(&bytes), Some(_)) {
                return Err(failure(
                    CallFailureKind::DidNotAnswer,
                    "That photo couldn’t be opened.",
                ));
            }
            let name: String = photo.name.trim().chars().take(120).collect();
            let name = if name.is_empty() {
                "Photo".into()
            } else {
                name
            };
            Ok(BotPhoto {
                name,
                item: save_value(path, &format!("photo-{index}"), &bytes)?,
            })
        })
        .collect()
}

/// A bot message's other files, staged as `photo-<n>` after its pictures: any file, `BOT_FILE_BYTES` together.
fn save_bot_files(
    path: &Path,
    files: Vec<MobileFile>,
    first: usize,
) -> Result<Vec<BotPhoto>, Failure> {
    let mut remaining = BOT_FILE_BYTES;
    files
        .into_iter()
        .enumerate()
        .map(|(index, picked)| {
            let file = File::open(&picked.path).map_err(disk)?;
            let mut bytes = Vec::new();
            file.take(remaining + 1)
                .read_to_end(&mut bytes)
                .map_err(disk)?;
            if bytes.len() as u64 > remaining {
                return Err(failure(CallFailureKind::DidNotAnswer, FILES_TOO_LARGE));
            }
            remaining -= bytes.len() as u64;
            Ok(BotPhoto {
                name: file_name(&picked.name, 120, "File"),
                item: save_value(path, &format!("photo-{}", first + index), &bytes)?,
            })
        })
        .collect()
}

/// A thread message's other files as the JSON of the staged value `files`: `[{"name","data"}]` with the bytes in
/// base64, `THREAD_FILE_BYTES` together. The computer checks each file's type against its name.
fn encode_files(path: &Path, files: Vec<MobileFile>) -> Result<ManifestItem, Failure> {
    let mut output = File::create(path.join("files")).map_err(disk)?;
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut write = |bytes: &[u8]| -> Result<(), Failure> {
        output.write_all(bytes).map_err(disk)?;
        hash.update(bytes);
        size += bytes.len() as u64;
        Ok(())
    };
    write(b"[")?;
    let mut total = 0u64;
    for (index, picked) in files.into_iter().enumerate() {
        let input = File::open(&picked.path).map_err(disk)?;
        if index > 0 {
            write(b",")?;
        }
        write(b"{\"name\":")?;
        write(
            &serde_json::to_vec(&file_name(&picked.name, 255, "File")).map_err(|_| unreadable())?,
        )?;
        write(b",\"data\":\"")?;
        // A multiple of 3 bytes a piece, so the pieces' base64 joins into one.
        let mut buf = vec![0; CHUNK / 4 * 3];
        let mut input = io::BufReader::new(input);
        loop {
            let mut filled = 0;
            while filled < buf.len() {
                let n = input.read(&mut buf[filled..]).map_err(disk)?;
                if n == 0 {
                    break;
                }
                filled += n;
            }
            if filled == 0 {
                break;
            }
            total += filled as u64;
            if total > THREAD_FILE_BYTES {
                return Err(failure(CallFailureKind::DidNotAnswer, FILES_TOO_LARGE));
            }
            write(Base64::encode_string(&buf[..filled]).as_bytes())?;
            if filled < buf.len() {
                break;
            }
        }
        write(b"\"}")?;
    }
    write(b"]")?;
    output.sync_all().map_err(disk)?;
    Ok(ManifestItem {
        size,
        blob: format!("blb_{}", hex(&hash.finalize())),
    })
}

fn sniff_photo(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

fn encode_images(path: &Path, photos: Vec<MobilePhoto>) -> Result<ManifestItem, Failure> {
    let mut output = File::create(path.join("images")).map_err(disk)?;
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut write = |bytes: &[u8]| -> Result<(), Failure> {
        output.write_all(bytes).map_err(disk)?;
        hash.update(bytes);
        size += bytes.len() as u64;
        Ok(())
    };
    write(b"[")?;
    let mut total = 0usize;
    for (index, photo) in photos.into_iter().enumerate() {
        let mut input = File::open(photo.path).map_err(disk)?;
        let mut head = [0; 12];
        input
            .read_exact(&mut head)
            .map_err(|_| failure(CallFailureKind::DidNotAnswer, FILE_REFUSAL))?;
        let mime = sniff_photo(&head)
            .ok_or_else(|| failure(CallFailureKind::DidNotAnswer, FILE_REFUSAL))?;
        input.rewind().map_err(disk)?;
        if index > 0 {
            write(b",")?;
        }
        write(b"{\"name\":")?;
        write(
            &serde_json::to_vec(&photo.name.chars().take(250).collect::<String>())
                .map_err(|_| unreadable())?,
        )?;
        write(format!(",\"mimeType\":\"{mime}\",\"data\":\"data:{mime};base64,").as_bytes())?;
        let mut buf = vec![0; CHUNK];
        let mut input = io::BufReader::new(input);
        loop {
            let mut filled = 0;
            while filled < buf.len() {
                let n = input.read(&mut buf[filled..]).map_err(disk)?;
                if n == 0 {
                    break;
                }
                filled += n;
            }
            if filled == 0 {
                break;
            }
            let encoded = Base64::encode_string(&buf[..filled]);
            total += encoded.len();
            if total > IMAGE_BUDGET {
                return Err(failure(
                    CallFailureKind::DidNotAnswer,
                    "These images are larger together than one message may carry.",
                ));
            }
            write(encoded.as_bytes())?;
        }
        write(b"\"}")?;
    }
    write(b"]")?;
    output.sync_all().map_err(disk)?;
    Ok(ManifestItem {
        size,
        blob: format!("blb_{}", hex(&hash.finalize())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_skill_goes_as_the_chat_mode_of_a_thread_send_only() {
        let pending = |skill: Option<&str>| Pending {
            id: "req-1".into(),
            text: "check the login flow".into(),
            image: None,
            content: None,
            bot_photos: Vec::new(),
            preview: None,
            photo_count: 0,
            skill: skill.map(str::to_owned),
            files: None,
            file_count: 0,
            shown: Vec::new(),
            reply_to: None,
        };
        let (wire, args) = send_args("t1", false, &pending(Some("review")));
        assert_eq!(wire, WIRE);
        assert_eq!(args["mode"], json!({"type":"skill","skillId":"review"}));
        assert_eq!(args["content"], "check the login flow");
        let (_, args) = send_args("t1", false, &pending(None));
        assert!(args.get("mode").is_none(), "no skill, no mode");
        let (wire, args) = send_args("b1", true, &pending(Some("review")));
        assert_eq!(wire, BOT_WIRE);
        assert!(args.get("mode").is_none(), "bot chats have no skills");
    }

    #[test]
    fn a_bot_reply_names_the_message_it_answers_and_a_thread_send_never_does() {
        let dir = std::env::temp_dir().join(rpc::request_id().unwrap());
        let draft = |reply_to: Option<&str>| Draft {
            text: "Yes, that one".into(),
            photos: Vec::new(),
            files: Vec::new(),
            skill: None,
            reply_to: reply_to.map(str::to_owned),
        };
        let pending =
            prepare(&dir, "req-1".into(), draft(Some("msg-7")), true, Vec::new()).unwrap();
        // Kept with the pending message, so a retry after a restart answers the same message.
        assert_eq!(
            read_pending(&dir).unwrap().reply_to.as_deref(),
            Some("msg-7")
        );
        let (wire, args) = send_args("b1", true, &pending);
        assert_eq!(wire, BOT_WIRE);
        assert_eq!(args["replyTo"], "msg-7");
        // Must-fail controls: no reply sends no `replyTo`, and a thread has no reply field (its quote is in the text).
        let plain = prepare(&dir, "req-2".into(), draft(None), true, Vec::new()).unwrap();
        assert!(send_args("b1", true, &plain).1.get("replyTo").is_none());
        let thread = prepare(
            &dir,
            "req-3".into(),
            draft(Some("msg-7")),
            false,
            Vec::new(),
        )
        .unwrap();
        assert!(send_args("t1", false, &thread).1.get("replyTo").is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_sent_picture_shows_from_the_phone_until_the_computer_shows_the_message() {
        let root = std::env::temp_dir().join(rpc::request_id().unwrap());
        fs::create_dir_all(&root).unwrap();
        let outbox = root.join("outbox-key");
        let picked = root.join("picked.png");
        fs::write(&picked, b"\x89PNG\r\n\x1a\n----").unwrap();
        let photos = [MobilePhoto {
            path: picked.to_string_lossy().into_owned(),
            name: "Photo".into(),
        }];
        let kept = keep_shown(&outbox, "req-1", &photos);
        assert_eq!(kept.len(), 1);
        // The composer deletes what was picked once the message is staged; the bubble's copy stays.
        fs::remove_file(&picked).unwrap();
        assert_eq!(fs::read(&kept[0]).unwrap(), b"\x89PNG\r\n\x1a\n----");
        // A message still waiting keeps its pictures across a restart.
        let pending = Pending {
            id: "req-1".into(),
            text: String::new(),
            image: None,
            content: None,
            bot_photos: Vec::new(),
            preview: None,
            photo_count: 1,
            skill: None,
            files: None,
            file_count: 0,
            shown: kept.clone(),
            reply_to: None,
        };
        assert_eq!(pending.outgoing().pictures, kept);
        prune_shown(&outbox, &["req-1".into()]);
        assert!(
            Path::new(&kept[0]).is_file(),
            "a shown message keeps its pictures"
        );
        // Once the computer's row replaced it, they go.
        prune_shown(&outbox, &[]);
        assert!(!Path::new(&kept[0]).exists());
        assert!(
            pending.outgoing().pictures.is_empty(),
            "a missing copy is left out, not shown broken"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_lost_reply_after_dispatch_keeps_the_original_request_after_reopen() {
        let dir = std::env::temp_dir().join(rpc::request_id().unwrap());
        let pending = prepare(
            &dir,
            rpc::request_id().unwrap(),
            Draft {
                text: "One message".into(),
                photos: Vec::new(),
                files: Vec::new(),
                skill: Some("review".into()),
                reply_to: None,
            },
            false,
            Vec::new(),
        )
        .unwrap();
        let marker = dir.join("dispatched");
        let mut host_messages = Vec::new();
        claim_dispatch(&marker).unwrap();
        host_messages.push(pending.id.clone());
        // The host saved the message, but the app never received its reply.
        let reopened = read_pending(&dir).unwrap();
        assert_eq!(reopened.id, pending.id);
        assert_eq!(
            reopened.skill.as_deref(),
            Some("review"),
            "a retry keeps the picked skill"
        );
        assert!(
            claim_dispatch(&marker).is_err(),
            "a replay would reach the host twice"
        );
        assert_eq!(host_messages, [reopened.id]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn chunk_encoding_produces_a_manifest_digest_for_the_exact_json_bytes() {
        let dir = std::env::temp_dir().join(rpc::request_id().unwrap());
        fs::create_dir(&dir).unwrap();
        let input = dir.join("sample.png");
        let mut image = b"\x89PNG\r\n\x1a\n".to_vec();
        image.resize(CHUNK + 5, 0xff);
        fs::write(&input, &image).unwrap();
        let item = encode_images(
            &dir,
            vec![MobilePhoto {
                path: input.to_string_lossy().into_owned(),
                name: "sample.png".into(),
            }],
        )
        .unwrap();
        let mut wire = fs::read(dir.join("images")).unwrap();
        assert_eq!(item.size, wire.len() as u64);
        assert_eq!(item.blob, format!("blb_{}", hex(&Sha256::digest(&wire))));
        let decoded: Value = serde_json::from_slice(&wire).unwrap();
        let encoded = decoded[0]["data"]
            .as_str()
            .unwrap()
            .split_once(',')
            .unwrap()
            .1;
        assert_eq!(Base64::decode_vec(encoded).unwrap(), image);
        wire[CHUNK] ^= 1;
        assert_ne!(item.blob, format!("blb_{}", hex(&Sha256::digest(&wire))));
        fs::remove_dir_all(dir).unwrap();
    }

    fn thread_info(send: u64, files: Value) -> Value {
        json!({"routed":{"orchestrator.send":send,"send.open":1},"threadFiles":files})
    }

    #[test]
    fn a_threads_computer_says_which_files_it_takes_and_the_phone_bounds_it() {
        let files = json!({"v":1,"maxFiles":50,"maxBytes":100_000_000u64,"extensions":["pdf","md","../x","EXE",""]});
        let policy = file_policy(&thread_info(11, files.clone()), false);
        assert!(policy.accepted);
        assert_eq!(
            policy.max_files, THREAD_FILES,
            "never more than desktop's own limit"
        );
        assert_eq!(policy.max_bytes, THREAD_FILE_BYTES);
        assert_eq!(
            policy.extensions,
            ["pdf", "md"],
            "odd extensions are dropped"
        );
        assert!(policy.note.is_none());
        let older = file_policy(&thread_info(10, files), false);
        assert!(!older.accepted, "a send before version 11 carries no files");
        assert_eq!(older.note.as_deref(), Some(FILES_REFUSED));
        assert!(!file_policy(&thread_info(11, Value::Null), false).accepted);
        let bot = json!({"bots":{"bots.send.open":1,"bots.chat.send":2}});
        let any = file_policy(&bot, true);
        assert!(
            any.accepted && any.extensions.is_empty(),
            "a bot chat takes any file"
        );
        assert!(any.pictures, "a bot's limit counts its pictures too");
        assert!(!policy.pictures, "a thread's files are counted alone");
        assert!(!file_policy(&json!({}), true).accepted);
    }

    #[test]
    fn a_picked_file_is_refused_by_count_type_and_size() {
        let policy = MobileFilePolicy {
            accepted: true,
            max_files: 2,
            max_bytes: 100,
            extensions: vec!["pdf".into()],
            pictures: false,
            note: None,
            failure: None,
        };
        let check = |name: &str, size, count, bytes| {
            file_refusal(policy.clone(), name.into(), size, count, bytes)
        };
        assert_eq!(check("notes.PDF", 10, 0, 0), None);
        assert_eq!(
            check("notes.pdf", 10, 2, 0).as_deref(),
            Some("One message can carry 2 files.")
        );
        assert_eq!(
            check("setup.exe", 10, 0, 0).as_deref(),
            Some("This computer doesn’t take .exe files.")
        );
        assert_eq!(
            check("big.pdf", 101, 0, 0).as_deref(),
            Some("big.pdf is too large to send.")
        );
        assert_eq!(
            check("two.pdf", 60, 1, 60).as_deref(),
            Some(FILES_TOO_LARGE)
        );
        assert_eq!(
            check("blank.pdf", 0, 0, 0).as_deref(),
            Some("blank.pdf is empty."),
            "the computer refuses empty files, so the phone does first"
        );
        let shared = MobileFilePolicy {
            pictures: true,
            ..policy.clone()
        };
        assert_eq!(
            file_refusal(shared, "c.pdf".into(), 1, 2, 0).as_deref(),
            Some("One message can carry 2 pictures and files.")
        );
        let refused = MobileFilePolicy::refused(FILES_REFUSED);
        assert_eq!(
            file_refusal(refused, "a.pdf".into(), 1, 0, 0).as_deref(),
            Some(FILES_REFUSED)
        );
        let denied = MobileFilePolicy::unanswered(CallFailureKind::AccessDenied);
        let away = MobileFilePolicy::unanswered(CallFailureKind::Offline);
        assert!(!denied.accepted && !away.accepted);
        assert_eq!(denied.failure, Some(CallFailureKind::AccessDenied));
        assert_ne!(
            denied.note, away.note,
            "a refused phone is told so, not that the computer is away"
        );
    }

    #[test]
    fn a_threads_files_go_up_as_one_staged_value_of_names_and_plain_base64() {
        let dir = std::env::temp_dir().join(rpc::request_id().unwrap());
        fs::create_dir(&dir).unwrap();
        let input = dir.join("picked");
        // Longer than one piece, and not a multiple of 3, so the pieces' base64 must join.
        let bytes: Vec<u8> = (0..CHUNK + 7).map(|n| (n % 251) as u8).collect();
        fs::write(&input, &bytes).unwrap();
        let outbox = dir.join("outbox");
        let pending = prepare(
            &outbox,
            rpc::request_id().unwrap(),
            Draft {
                text: "Read this".into(),
                photos: Vec::new(),
                files: vec![MobileFile {
                    path: input.to_string_lossy().into_owned(),
                    name: " report.pdf ".into(),
                }],
                skill: None,
                reply_to: None,
            },
            false,
            Vec::new(),
        )
        .unwrap();
        assert_eq!(pending.file_count, 1);
        let keys: Vec<_> = staged_values(&pending)
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert_eq!(keys, ["files"]);
        let wire = fs::read(outbox.join("files")).unwrap();
        assert_eq!(pending.files.as_ref().unwrap().size, wire.len() as u64);
        let sent: Value = serde_json::from_slice(&wire).unwrap();
        assert_eq!(sent[0]["name"], "report.pdf");
        assert_eq!(
            Base64::decode_vec(sent[0]["data"].as_str().unwrap()).unwrap(),
            bytes
        );
        let (_, args) = send_args("t1", false, &pending);
        assert!(args.get("files").is_none(), "files go staged, never inline");
        let row = pending.outgoing();
        assert_eq!((row.photos, row.files), (0, 1));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_bots_files_go_with_its_pictures_as_sent_files_of_any_type() {
        let dir = std::env::temp_dir().join(rpc::request_id().unwrap());
        fs::create_dir(&dir).unwrap();
        let photo = dir.join("photo");
        fs::write(&photo, b"\x89PNG\r\n\x1a\nrest").unwrap();
        let notes = dir.join("notes");
        fs::write(&notes, b"plain words").unwrap();
        let outbox = dir.join("outbox");
        let pending = prepare(
            &outbox,
            rpc::request_id().unwrap(),
            Draft {
                text: String::new(),
                photos: vec![MobilePhoto {
                    path: photo.to_string_lossy().into_owned(),
                    name: "Photo".into(),
                }],
                files: vec![MobileFile {
                    path: notes.to_string_lossy().into_owned(),
                    name: "notes.txt".into(),
                }],
                skill: None,
                reply_to: None,
            },
            true,
            Vec::new(),
        )
        .unwrap();
        let names: Vec<_> = pending
            .bot_photos
            .iter()
            .map(|it| it.name.as_str())
            .collect();
        assert_eq!(names, ["Photo", "notes.txt"]);
        assert_eq!(fs::read(outbox.join("photo-1")).unwrap(), b"plain words");
        let row = pending.outgoing();
        assert_eq!(
            (row.photos, row.files),
            (1, 1),
            "a file is not counted as a photo"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
