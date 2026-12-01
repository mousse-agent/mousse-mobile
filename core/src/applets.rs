//! Applets on the phone: the small HTML/CSS/JS apps a reply publishes (`publish_applet`, or a `mousse-applet` fence),
//! read from their computer over the paired connection the way desktop serves them to another device, and kept in
//! the phone's media cache (bounded by count and size) so a chat opened again, or while its computer is away, still
//! shows them.
//!
//! - A bot's applet: `bots.applets.get` (`{botId, messageId, appletId, revisionId, offset}`), 40 KiB pages of its source's
//!   JSON, checked against the reference's `sourceHash`; its state with `bots.applets.state.get`, saved with
//!   `bots.applets.state.save` (desktop's `RemoteBots.ts`, `remoteApplets.ts`).
//! - A thread's applet: `routed.applets.get` (`{threadId, appletId, revisionId}`) answers the whole bundle; its state
//!   with `routed.applets.state.get`, saved with `routed.applets.state.save` (desktop's `shared/bridge/routed.ts`).
//!
//! A revision never changes, so a kept copy of it is used without asking the computer again. The state is read each
//! time the applet opens; the kept copy of it is used only when the computer can't be reached.

use super::{
    applet_document::{document, nonce, MobileAppletAppearance, SAVE_LIMIT},
    rpc::{self, RpcError},
};
use crate::{media_cache, pairing::runtime, CallFailureKind, MobileSessions};
use base64ct::{Base64, Encoding};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{sync::Arc, time::Duration};

/// The largest applet source the phone reads (its JSON): desktop's `APPLET_SOURCE_LIMIT`.
const SOURCE_LIMIT: usize = 512 * 1024;
/// The largest saved state the phone reads (its `{state}` JSON): desktop's `REMOTE_APPLET_STATE_BYTES`.
const STATE_LIMIT: usize = 64 * 1024 + 16;
/// One page of a bot's applet (desktop's `REMOTE_APPLET_PAGE_BYTES`).
const PAGE: usize = 40 * 1024;
/// The applets one message shows at most (desktop's limit).
const PER_MESSAGE: usize = 3;
const WAIT: Duration = Duration::from_secs(20);

/// An applet a message shows: which revision of which applet, and what it is called.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileAppletRef {
    pub applet_id: String,
    pub revision_id: String,
    pub source_hash: String,
    pub title: String,
    pub description: String,
}

/// An applet ready to show (`html`), or why it can't be (`reason`). `from_copy`: its computer can't be reached now,
/// so it shows from the copy on this phone and what is done in it isn't saved there.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MobileAppletPage {
    pub html: Option<String>,
    pub reason: Option<String>,
    pub from_copy: bool,
}

/// An applet id or revision id, as desktop's applet store names them.
fn is_applet_id(value: &str) -> bool {
    (1..=80).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A well-formed reference (desktop's `isAppletReference`).
pub(super) fn reference(value: &Value) -> Option<MobileAppletRef> {
    let text = |key: &str, max: usize| {
        value[key]
            .as_str()
            .filter(|text| text.chars().count() <= max)
    };
    let applet_id = value["appletId"].as_str().filter(|id| is_applet_id(id))?;
    let revision_id = value["revisionId"].as_str().filter(|id| is_applet_id(id))?;
    Some(MobileAppletRef {
        applet_id: applet_id.into(),
        revision_id: revision_id.into(),
        source_hash: text("sourceHash", 128)?.into(),
        title: text("title", 200)?.into(),
        description: text("description", 2000)?.into(),
    })
}

/// The applets a bot's message shows (`applets: [{reference}]`).
pub(super) fn bot_applets(message: &Value) -> Vec<MobileAppletRef> {
    message["applets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|applet| reference(&applet["reference"]))
        .take(PER_MESSAGE)
        .collect()
}

/// A bot message's applets, from the message as the chat stream sends it: for the demo and tests.
#[uniffi::export]
pub fn mobile_bot_applets(message_json: String) -> Vec<MobileAppletRef> {
    serde_json::from_str::<Value>(&message_json)
        .map(|message| bot_applets(&message))
        .unwrap_or_default()
}

/// The applets a thread's reply shows (`presentationParts`, `{type:'applet', reference}`).
pub(super) fn thread_applets(message: &Value) -> Vec<MobileAppletRef> {
    message["presentationParts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["type"] == "applet")
        .filter_map(|part| reference(&part["reference"]))
        .take(PER_MESSAGE)
        .collect()
}

/// A reply's words without its applets: the text parts of `presentationParts` when it has them, one after another.
pub(super) fn thread_words(message: &Value) -> Option<String> {
    let parts = message["presentationParts"].as_array()?;
    if !parts.iter().any(|part| part["type"] == "applet") {
        return None;
    }
    let words: Vec<&str> = parts
        .iter()
        .filter(|part| part["type"] == "text")
        .filter_map(|part| part["text"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect();
    Some(words.join("\n\n"))
}

/// `text` with every `mousse-applet` fence cut out (desktop's `redactAppletFences`, without the published names): what
/// a reply shows when its computer didn't say which applets it published. A fence left open runs to the end.
pub(super) fn cut_applet_fences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<(char, usize)> = None;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let mark = trimmed.chars().next().filter(|ch| *ch == '`' || *ch == '~');
        let width = mark.map_or(0, |ch| trimmed.chars().take_while(|c| *c == ch).count());
        match fence {
            Some((ch, open)) => {
                if mark == Some(ch) && width >= open && trimmed[width..].trim().is_empty() {
                    fence = None;
                }
            }
            None => {
                if let Some(ch) = mark.filter(|_| width >= 3) {
                    let info = trimmed[width * ch.len_utf8()..].trim();
                    if info.starts_with("mousse-applet") {
                        fence = Some((ch, width));
                        continue;
                    }
                }
                out.push_str(line);
            }
        }
    }
    out.trim_end().to_owned()
}

enum Place {
    Bot(String),
    Thread(String),
}

/// Reads one chat's applets (a bot's, or a thread's) from its computer.
#[derive(uniffi::Object)]
pub struct MobileApplets {
    sessions: Arc<MobileSessions>,
    computer: String,
    place: Place,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Why an applet can't be read, in the phone's words.
fn reason(error: RpcError) -> &'static str {
    if let RpcError::Refused { code, .. } = &error {
        match code.as_str() {
            "applet_unavailable" | "stream_unknown" | "not_found" | "thread_not_found" => {
                return "This applet is no longer in the chat"
            }
            "too_large" => return "Too large to open on a phone",
            "unknown_method" | "method_not_found" => return "Open it on your computer",
            _ => {}
        }
    }
    match error.kind() {
        CallFailureKind::Connecting => "Connecting",
        CallFailureKind::Offline => "Computer offline",
        CallFailureKind::Busy => "Computer busy",
        CallFailureKind::AccessDenied => "Access denied",
        CallFailureKind::UpdateNeeded => "Open it on your computer",
        CallFailureKind::DidNotAnswer | CallFailureKind::MayHaveHappened => "Can’t be read",
    }
}

/// A reason the computer may answer later: a kept copy shows instead.
fn away(reason: &str) -> bool {
    matches!(
        reason,
        "Connecting" | "Computer offline" | "Computer busy" | "Can’t be read"
    )
}

/// Joins 40 KiB pages of a bot's applet JSON: `read(offset)` answers one page as `(size, offset, bytes)`.
pub(super) fn join_pages(
    mut read: impl FnMut(usize) -> Result<(u64, u64, Vec<u8>), &'static str>,
    limit: usize,
) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    let mut known = None;
    loop {
        let (size, offset, part) = read(bytes.len())?;
        if size as usize > limit {
            return Err("Too large to open on a phone");
        }
        if offset != bytes.len() as u64
            || known.is_some_and(|was| was != size)
            || part.len() > PAGE
            || (part.is_empty() && (bytes.len() as u64) < size)
            || bytes.len() as u64 + part.len() as u64 > size
        {
            return Err("Can’t be read");
        }
        known = Some(size);
        bytes.extend(part);
        if bytes.len() as u64 == size {
            return Ok(bytes);
        }
    }
}

fn page_of(value: &Value) -> Result<(u64, u64, Vec<u8>), &'static str> {
    let size = value["size"].as_u64().ok_or("Can’t be read")?;
    let offset = value["offset"].as_u64().ok_or("Can’t be read")?;
    let data = value["dataB64"].as_str().ok_or("Can’t be read")?;
    if data.len() > PAGE.div_ceil(3) * 4 {
        return Err("Can’t be read");
    }
    let part = Base64::decode_vec(data).map_err(|_| "Can’t be read")?;
    Ok((size, offset, part))
}

/// An applet's source as JSON bytes, checked: an object with its HTML, CSS and JS.
fn source_of(bytes: &[u8]) -> Option<Value> {
    let source: Value = serde_json::from_slice(bytes).ok()?;
    (source["html"].is_string() && source["css"].is_string() && source["js"].is_string())
        .then_some(source)
}

#[uniffi::export]
impl MobileApplets {
    #[uniffi::constructor]
    pub fn for_bot(sessions: Arc<MobileSessions>, computer: String, bot: String) -> Arc<Self> {
        let own = bot
            .split_once(':')
            .map_or(bot.as_str(), |(_, id)| id)
            .to_owned();
        Arc::new(Self {
            sessions,
            computer,
            place: Place::Bot(own),
        })
    }

    #[uniffi::constructor]
    pub fn for_thread(
        sessions: Arc<MobileSessions>,
        computer: String,
        thread: String,
    ) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            computer,
            place: Place::Thread(thread),
        })
    }

    /// The page for `applet` on `message`, with its saved state, in the phone's look.
    pub async fn open(
        self: Arc<Self>,
        message: String,
        applet: MobileAppletRef,
        appearance: MobileAppletAppearance,
    ) -> MobileAppletPage {
        let failed = |reason: &str| MobileAppletPage {
            html: None,
            reason: Some(reason.into()),
            from_copy: false,
        };
        let Ok(runtime) = runtime() else {
            return failed("Can’t be read");
        };
        runtime
            .spawn(async move {
                let (source, state) = tokio::join!(
                    self.source(&message, &applet),
                    self.state(&message, &applet)
                );
                let (state, away) = state;
                let source = match source {
                    Ok(source) => source,
                    Err(reason) => return failed(reason),
                };
                let Some(html) = document(&source, &state, &appearance, &nonce()) else {
                    return failed("Can’t be read");
                };
                MobileAppletPage {
                    html: Some(html),
                    reason: None,
                    from_copy: away,
                }
            })
            .await
            .unwrap_or_else(|_| failed("Can’t be read"))
    }

    /// Saves the state the applet asked to keep (`saveState`), once; None when it was saved, else why not.
    pub async fn save_state(
        self: Arc<Self>,
        message: String,
        applet: MobileAppletRef,
        state_json: String,
    ) -> Option<String> {
        if state_json.len() > SAVE_LIMIT {
            return Some("Too large to save from a phone".into());
        }
        let Ok(state) = serde_json::from_str::<Value>(&state_json) else {
            return Some("Can’t be saved".into());
        };
        let runtime = runtime().ok()?;
        runtime
            .spawn(async move {
                let result = match &self.place {
                    Place::Bot(bot) => {
                        let params = json!({"botId":bot,"messageId":message,"appletId":applet.applet_id,
                            "revisionId":applet.revision_id,"state":state});
                        self.call(true, move |app| async move {
                            Ok(rpc::bot(&app.transport, "bots.applets.state.save", params).await)
                        })
                        .await
                    }
                    Place::Thread(thread) => {
                        let params = json!({"threadId":thread,"appletId":applet.applet_id,
                            "revisionId":applet.revision_id,"state":state});
                        let id = match rpc::request_id() {
                            Ok(id) => id,
                            Err(_) => return Some("Can’t be saved".into()),
                        };
                        self.call(true, move |app| async move {
                            Ok(rpc::routed_call(&app.transport, "routed.applets.state.save", params, Some(&id)).await)
                        })
                        .await
                    }
                };
                match result {
                    Ok(_) => {
                        if let Some(cache) = media_cache::shared() {
                            let kept = serde_json::to_vec(&json!({ "state": state })).unwrap_or_default();
                            cache.put(&self.key(&applet, "state"), "state", &kept);
                        }
                        None
                    }
                    Err(RpcError::Refused { reason: Some(why), .. }) if why == "applet_stale" => {
                        Some("This applet has a newer version".into())
                    }
                    Err(error) => Some(reason(error).into()),
                }
            })
            .await
            .unwrap_or(Some("Can’t be saved".into()))
    }
}

impl MobileApplets {
    fn key(&self, applet: &MobileAppletRef, what: &str) -> String {
        let (kind, id) = match &self.place {
            Place::Bot(bot) => ("bot", bot.as_str()),
            Place::Thread(thread) => ("thread", thread.as_str()),
        };
        media_cache::key(&[
            "applet",
            what,
            &self.computer,
            kind,
            id,
            &applet.applet_id,
            &applet.revision_id,
        ])
    }

    async fn call<F, Fut>(&self, write: bool, invoke: F) -> Result<Value, RpcError>
    where
        F: FnOnce(Arc<super::AppConnection>) -> Fut,
        Fut: std::future::Future<Output = Result<Result<Value, RpcError>, mousse_net_io::NetError>>,
    {
        self.sessions
            .call_app_for(&self.computer, write, WAIT, invoke)
            .await
            .map_err(|error| rpc::call_failure(error.kind))?
    }

    /// The applet's source: the copy on this phone when there is one (a revision never changes), else read.
    async fn source(&self, message: &str, applet: &MobileAppletRef) -> Result<Value, &'static str> {
        let cache = media_cache::shared();
        let key = self.key(applet, "source");
        let kept = cache
            .and_then(|cache| cache.get(&key))
            .filter(|(stamp, _)| *stamp == applet.source_hash)
            .and_then(|(_, bytes)| source_of(&bytes));
        // A revision never changes: its copy is the applet.
        if let Some(source) = kept {
            return Ok(source);
        }
        let bytes = match self.read_source(message, applet).await {
            Ok(bytes) => bytes,
            Err(reason) => return Err(reason),
        };
        let source = source_of(&bytes).ok_or("Can’t be read")?;
        if let Some(cache) = cache {
            cache.put(&key, &applet.source_hash, &bytes);
        }
        Ok(source)
    }

    async fn read_source(
        &self,
        message: &str,
        applet: &MobileAppletRef,
    ) -> Result<Vec<u8>, &'static str> {
        match &self.place {
            Place::Bot(bot) => {
                let mut pages = Vec::new();
                let mut offset = 0usize;
                // Pages are read one at a time; `join_pages` checks they fit together.
                loop {
                    let params = json!({"botId":bot,"messageId":message,"appletId":applet.applet_id,
                        "revisionId":applet.revision_id,"offset":offset});
                    let page = self
                        .call(false, move |app| async move {
                            Ok(rpc::bot(&app.transport, "bots.applets.get", params).await)
                        })
                        .await
                        .map_err(reason)?;
                    if page["appletId"] != applet.applet_id.as_str()
                        || page["revisionId"] != applet.revision_id.as_str()
                        || page["sourceHash"] != applet.source_hash.as_str()
                    {
                        return Err("Can’t be read");
                    }
                    let read = page_of(&page)?;
                    let (size, _, ref part) = read;
                    let next = offset + part.len();
                    let done = next as u64 >= size || part.is_empty();
                    pages.push(read);
                    offset = next;
                    if done || pages.len() > SOURCE_LIMIT / PAGE + 1 {
                        break;
                    }
                }
                let mut pages = pages.into_iter();
                let bytes = join_pages(|_| pages.next().ok_or("Can’t be read"), SOURCE_LIMIT)?;
                // Desktop names a source by the SHA-256 of its JSON, as these bytes are.
                if hex(&Sha256::digest(&bytes)) != applet.source_hash.to_ascii_lowercase() {
                    return Err("Can’t be read");
                }
                Ok(bytes)
            }
            Place::Thread(thread) => {
                let params = json!({"threadId":thread,"appletId":applet.applet_id,"revisionId":applet.revision_id});
                let bundle = self
                    .call(false, move |app| async move {
                        Ok(rpc::routed(&app.transport, "routed.applets.get", params).await)
                    })
                    .await
                    .map_err(reason)?;
                if bundle["appletId"] != applet.applet_id.as_str()
                    || bundle["revisionId"] != applet.revision_id.as_str()
                {
                    return Err("Can’t be read");
                }
                let bytes = serde_json::to_vec(&bundle["source"]).map_err(|_| "Can’t be read")?;
                if bytes.len() > SOURCE_LIMIT {
                    return Err("Too large to open on a phone");
                }
                Ok(bytes)
            }
        }
    }

    /// The applet's saved state: read from its computer, else the copy kept here, else none; and whether its computer
    /// couldn't be reached.
    async fn state(&self, message: &str, applet: &MobileAppletRef) -> (Value, bool) {
        let key = self.key(applet, "state");
        let read = match &self.place {
            Place::Bot(bot) => {
                let mut pages = Vec::new();
                let mut offset = 0usize;
                let mut hash: Option<Value> = None;
                let result = loop {
                    let params = json!({"botId":bot,"messageId":message,"appletId":applet.applet_id,
                        "revisionId":applet.revision_id,"offset":offset});
                    let page = match self
                        .call(false, move |app| async move {
                            Ok(rpc::bot(&app.transport, "bots.applets.state.get", params).await)
                        })
                        .await
                    {
                        Ok(page) => page,
                        Err(error) => break Err(reason(error)),
                    };
                    // Pages read while it was saved again don't belong together.
                    if hash.as_ref().is_some_and(|was| *was != page["hash"]) {
                        break Err("Can’t be read");
                    }
                    hash = Some(page["hash"].clone());
                    let read = match page_of(&page) {
                        Ok(read) => read,
                        Err(why) => break Err(why),
                    };
                    let size = read.0;
                    offset += read.2.len();
                    let empty = read.2.is_empty();
                    pages.push(read);
                    if offset as u64 >= size || empty || pages.len() > STATE_LIMIT / PAGE + 1 {
                        let mut pages = pages.into_iter();
                        break join_pages(|_| pages.next().ok_or("Can’t be read"), STATE_LIMIT);
                    }
                };
                result.and_then(|bytes| {
                    serde_json::from_slice::<Value>(&bytes).map_err(|_| "Can’t be read")
                })
            }
            Place::Thread(thread) => {
                let params = json!({"threadId":thread,"appletId":applet.applet_id,"revisionId":applet.revision_id});
                self.call(false, move |app| async move {
                    Ok(rpc::routed(&app.transport, "routed.applets.state.get", params).await)
                })
                .await
                .map_err(reason)
            }
        };
        match read {
            Ok(value) => {
                if let Some(cache) = media_cache::shared() {
                    if let Ok(bytes) = serde_json::to_vec(&json!({"state": value["state"]})) {
                        if bytes.len() <= STATE_LIMIT {
                            cache.put(&key, "state", &bytes);
                        }
                    }
                }
                (value["state"].clone(), false)
            }
            Err(why) if away(why) => {
                let kept = media_cache::shared()
                    .and_then(|cache| cache.get(&key))
                    .and_then(|(_, bytes)| serde_json::from_slice::<Value>(&bytes).ok())
                    .map(|kept| kept["state"].clone())
                    .unwrap_or(Value::Null);
                (kept, true)
            }
            Err(_) => (Value::Null, false),
        }
    }
}

#[cfg(test)]
#[path = "applets_tests.rs"]
mod tests;
