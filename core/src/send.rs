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
    time::Duration,
};

const METHOD: &str = "orchestrator.send";
const WIRE: &str = "routed.orchestrator.send";
const BOT_WIRE: &str = "bots.chat.send";
const CHUNK: usize = 24 * 1024;
const IMAGE_BUDGET: usize = 8 * 1024 * 1024;
const STAGE_LIMIT: usize = 25 * 1024 * 1024;
const FILE_REFUSAL: &str = "Files can't be attached to threads on another computer yet.";

#[derive(uniffi::Record)]
pub struct MobilePhoto {
    pub path: String,
    pub name: String,
}

#[derive(uniffi::Record)]
pub struct MobileSendResult {
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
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
}

#[derive(uniffi::Object)]
pub struct MobileComposer {
    sessions: Arc<MobileSessions>,
    computer: String,
    thread: String,
    bot: bool,
    path: PathBuf,
    busy: Arc<tokio::sync::Mutex<()>>,
}

// Several screen instances can briefly hold the same outbox during navigation.
fn outbox_lock(path: &Path) -> Arc<tokio::sync::Mutex<()>> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock, Weak};
    type Locks = HashMap<PathBuf, Weak<tokio::sync::Mutex<()>>>;
    static LOCKS: OnceLock<Mutex<Locks>> = OnceLock::new();
    let mut locks = LOCKS.get_or_init(Mutex::default).lock().unwrap();
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(path).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(tokio::sync::Mutex::new(()));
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

    pub fn discard_pending(&self) -> bool {
        let Ok(_guard) = self.busy.try_lock() else {
            return false;
        };
        self.clear().is_ok()
    }

    pub async fn send(self: Arc<Self>, text: String, photos: Vec<MobilePhoto>) -> MobileSendResult {
        self.attempt(Some((text, photos))).await
    }

    pub async fn retry(self: Arc<Self>) -> MobileSendResult {
        self.attempt(None).await
    }
}

impl MobileComposer {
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
        let key = Sha256::digest(target.unwrap());
        let path = sessions.identity.sandbox.join("outbox").join(hex(&key));
        Arc::new(Self {
            sessions,
            computer,
            thread,
            bot,
            busy: outbox_lock(&path),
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

    async fn attempt(
        self: Arc<Self>,
        draft: Option<(String, Vec<MobilePhoto>)>,
    ) -> MobileSendResult {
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

    async fn run(&self, draft: Option<(String, Vec<MobilePhoto>)>) -> Result<(), Failure> {
        let _guard = self
            .busy
            .try_lock()
            .map_err(|_| failure(CallFailureKind::Busy, "Sending…"))?;
        let pending = if let Some((text, photos)) = draft {
            if self.has_pending() {
                return Err(failure(
                    CallFailureKind::Busy,
                    "Retry the previous message first.",
                ));
            }
            prepare(&self.path, text, photos, self.bot)?
        } else {
            read_pending(&self.path)?
        };
        let sent = self.deliver(&pending).await;
        if sent.is_ok() {
            self.clear()?;
        }
        sent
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

    async fn deliver(&self, pending: &Pending) -> Result<(), Failure> {
        let marker = self.path.join("dispatched");
        if marker.is_file() {
            return self.receipt(&pending.id).await;
        }
        let (wire, mut args) = if self.bot {
            (
                BOT_WIRE,
                json!({"botId":self.thread,"text":pending.text,"clientRequestId":pending.id}),
            )
        } else {
            (
                WIRE,
                json!({"threadId":self.thread,"content":pending.text,"clientRequestId":pending.id}),
            )
        };
        let mut staged: Vec<_> = [("content", &pending.content), ("images", &pending.image)]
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
                    match dispatch(claim, access, || self.exchange(&app, header))
                        .await
                        .map_err(disk)?
                    {
                        Ok(_) => Ok(()),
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
            .map_err(|error| (error.kind, None))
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
                return self.receipt(id).await;
            }
        }
        result
    }

    async fn receipt(&self, id: &str) -> Result<(), Failure> {
        let result = gated(&self.sessions, &self.computer, |app| async move {
            self.exchange(&app, json!({"t":"result.get","id":id,"deadline":5000}))
                .await
        })
        .await;
        if result.is_ok() {
            return Ok(());
        }
        if let Err(error) = result {
            if error.kind() == CallFailureKind::AccessDenied {
                return Err(rpc_failure(error));
            }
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
                    Ok(())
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
        if accepted.is_ok_and(|reply| reply["accepted"] == true) {
            return Ok(());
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
                .map_err(|error| (error.kind, None))?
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

fn read_pending(path: &Path) -> Result<Pending, Failure> {
    let file = File::open(path.join("pending.json")).map_err(disk)?;
    serde_json::from_reader(file.take(192 * 1024)).map_err(|_| unreadable())
}

fn prepare(
    path: &Path,
    text: String,
    photos: Vec<MobilePhoto>,
    bot: bool,
) -> Result<Pending, Failure> {
    if (bot && (text.len() > 32 * 1024 || photos.len() > 10))
        || text.len() > STAGE_LIMIT / 6
        || photos.len() > 16
    {
        return Err(too_large());
    }
    if path.join("dispatched").exists() {
        fs::remove_file(path.join("dispatched")).map_err(disk)?;
    }
    fs::create_dir_all(path).map_err(disk)?;
    let (bot_photos, photos) = if bot {
        (save_bot_photos(path, photos)?, Vec::new())
    } else {
        (Vec::new(), photos)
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
        id: rpc::request_id().map_err(rpc_failure)?,
        text,
        image,
        content,
        bot_photos,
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
    fn a_lost_reply_after_dispatch_keeps_the_original_request_after_reopen() {
        let dir = std::env::temp_dir().join(rpc::request_id().unwrap());
        let pending = prepare(&dir, "One message".into(), Vec::new(), false).unwrap();
        let marker = dir.join("dispatched");
        let mut host_messages = Vec::new();
        claim_dispatch(&marker).unwrap();
        host_messages.push(pending.id.clone());
        // The host saved the message, but the app never received its reply.
        let reopened = read_pending(&dir).unwrap();
        assert_eq!(reopened.id, pending.id);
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
}
