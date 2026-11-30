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
struct Pending {
    id: String,
    text: String,
    image: Option<ManifestItem>,
    content: Option<ManifestItem>,
}

#[derive(uniffi::Object)]
pub struct MobileComposer {
    sessions: Arc<MobileSessions>,
    computer: String,
    thread: String,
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
        let key = Sha256::digest(serde_json::to_vec(&(&computer, &thread)).unwrap());
        let path = sessions.identity.sandbox.join("outbox").join(hex(&key));
        Arc::new(Self {
            sessions,
            computer,
            thread,
            busy: outbox_lock(&path),
            path,
        })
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
            prepare(&self.path, text, photos)?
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
        let mut args =
            json!({"threadId":self.thread,"content":pending.text,"clientRequestId":pending.id});
        let items = [("content", &pending.content), ("images", &pending.image)];
        let staged: Vec<_> = items
            .into_iter()
            .filter_map(|(key, item)| item.as_ref().map(|item| (key, item)))
            .collect();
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
            if staged.iter().any(|(key, _)| *key == "content") {
                args.as_object_mut().unwrap().remove("content");
            }
            args["stagedValues"] = staged
                .iter()
                .zip(stages)
                .map(|((key, _), item)| ((*key).into(), item["stage"].clone()))
                .collect::<serde_json::Map<_, _>>()
                .into();
        }
        let id = &pending.id;
        let claim = &marker;
        let result = self
            .sessions
            .call_app(&self.computer, true, |app| async move {
                Ok(async {
                    // Persist before attempting the write. A crash between these two
                    // operations leaves an uncertain send that may only be looked up.
                    claim_dispatch(claim).map_err(disk)?;
                    let mut header = rpc::call_header(id, WIRE, args, 12_000);
                    header["idem"] = format!("{METHOD}:{id}").into();
                    match rpc::exchange(&app.transport, header)
                        .await
                        .and_then(rpc::unwrap_routed)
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
            let value = rpc::exchange(
                &app.transport,
                json!({"t":"result.get","id":id,"deadline":5000}),
            )
            .await?;
            rpc::unwrap_routed(value)
        })
        .await;
        if result.is_ok() {
            return Ok(());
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
        items: &[(&str, &ManifestItem)],
    ) -> Result<Value, Failure> {
        let manifest = json!({"send":send_id(&pending.id),"method":METHOD,"items":items.iter().map(|(_, value)| value).collect::<Vec<_>>()});
        let open = gated(&self.sessions, &self.computer, |app| async move {
            if app.info().await?["routed"]["send.open"]
                .as_u64()
                .unwrap_or(0)
                < 1
            {
                return Err(rpc::call_failure(CallFailureKind::UpdateNeeded));
            }
            // Opening the same manifest reads the owner's current offsets.
            // The call is a mutation, so each lookup needs its own ledger key.
            let id = rpc::request_id()?;
            let mut header = rpc::call_header(&id, "routed.send.open", manifest, 5000);
            header["idem"] = format!("send.open:{id}").into();
            rpc::unwrap_routed(rpc::exchange(&app.transport, header).await?)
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

fn send_id(id: &str) -> String {
    let digest = hex(&Sha256::digest(format!("{METHOD}\n{id}").as_bytes()));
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

fn prepare(path: &Path, text: String, photos: Vec<MobilePhoto>) -> Result<Pending, Failure> {
    if text.len() > STAGE_LIMIT / 6 || photos.len() > 16 {
        return Err(too_large());
    }
    if path.join("dispatched").exists() {
        fs::remove_file(path.join("dispatched")).map_err(disk)?;
    }
    fs::create_dir_all(path).map_err(disk)?;
    let image = if photos.is_empty() {
        None
    } else {
        Some(encode_images(path, photos)?)
    };
    let (text, content) = if text.len() > CHUNK {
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
        let mime = if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if head.starts_with(b"\xff\xd8\xff") {
            "image/jpeg"
        } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
            "image/gif"
        } else if head.starts_with(b"RIFF") && &head[8..] == b"WEBP" {
            "image/webp"
        } else {
            return Err(failure(CallFailureKind::DidNotAnswer, FILE_REFUSAL));
        };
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
        let pending = prepare(&dir, "One message".into(), Vec::new()).unwrap();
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
