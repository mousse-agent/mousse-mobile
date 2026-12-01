use super::thread_actions::MobileModelSelection;
use super::{
    lists::has_stream,
    records::{Assembler, Binding, Cursor},
    rpc::{self, RpcError},
    Channel, MobileRequest, MobileThreadActions,
};
use crate::{cache, pairing::runtime, perf::Timer, CallFailureKind, MobileSessions, PairingError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{mpsc, watch},
    time,
};

const ROWS: usize = 200;
const TEXT_BYTES: usize = 4096;
const DELAY: Duration = Duration::from_millis(120);
/// How long a closed thread's stream stays open on the computer, so opening it
/// again only reads what changed. The computer keeps its own copy as long.
const LEASE_KEEP: Duration = Duration::from_secs(240);
/// How often a thread that keeps changing is written to the cache.
const SAVE_EVERY: Duration = Duration::from_secs(5);
/// A saved thread above this keeps only its newest rows, for showing only.
const SAVED_BYTES: usize = 1_500_000;
const SAVED_ROWS_TRIMMED: usize = 60;

/// Threads open on this phone, so a stream is closed only when nobody reopened it.
#[derive(Default)]
struct Opened {
    generation: u64,
    showing: usize,
}

static OPENED: Mutex<BTreeMap<(String, String), Opened>> = Mutex::new(BTreeMap::new());

fn opened(computer: &str, thread: &str) {
    let mut open = OPENED.lock().unwrap();
    let entry = open
        .entry((computer.to_owned(), thread.to_owned()))
        .or_default();
    entry.generation += 1;
    entry.showing += 1;
}

pub(super) fn is_showing(computer: &str, thread: &str) -> bool {
    OPENED
        .lock()
        .unwrap()
        .get(&(computer.to_owned(), thread.to_owned()))
        .is_some_and(|entry| entry.showing > 0)
}

/// The `updatedAt` of the thread as the cache has it, when it is cached.
pub(super) fn cached_updated_at(computer: &str, thread: &str) -> Option<String> {
    cache::read::<Saved>(computer, "thread", thread)?.updated_at
}

/// One reader stopped showing the thread. When nobody shows it any more, the
/// generation a delayed close must still find to go ahead.
fn closed(computer: &str, thread: &str) -> Option<u64> {
    let mut open = OPENED.lock().unwrap();
    let key = (computer.to_owned(), thread.to_owned());
    let entry = open.get_mut(&key)?;
    entry.showing = entry.showing.saturating_sub(1);
    (entry.showing == 0).then_some(entry.generation)
}

fn release(computer: &str, thread: &str, generation: u64) -> bool {
    let mut open = OPENED.lock().unwrap();
    let key = (computer.to_owned(), thread.to_owned());
    match open.get(&key) {
        Some(entry) if entry.generation == generation && entry.showing == 0 => {
            open.remove(&key);
            true
        }
        _ => false,
    }
}

/// What the cache keeps for one thread: the projection at a stream position, so a
/// later open shows it at once and then reads only the records after it.
#[derive(Default, Deserialize, Serialize)]
struct Saved {
    rows: Vec<MobileMessage>,
    before: Option<String>,
    working: bool,
    run_id: Option<String>,
    requests: Vec<MobileRequest>,
    settings_revision: Option<u64>,
    model: Option<MobileModelSelection>,
    access: Option<String>,
    updated_at: Option<String>,
    /// Absent when the rows were trimmed to fit: then they are only for showing.
    resume: Option<(Binding, Cursor)>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileMessage {
    pub id: String,
    pub role: String,
    pub step: Option<String>,
    pub text: String,
    pub attachments: bool,
    pub shortened: bool,
    pub media: Vec<super::thread_media::MobileMedia>,
    pub hidden: bool,
    pub send_keys: Vec<String>,
    /// How the turn ended, on the line Mousse writes when it stopped, was
    /// interrupted or failed. `step` then holds the desktop's title for it.
    pub outcome: Option<MobileTurnEnd>,
    /// A notice from Mousse that came with the user's role (`notice.rs`): drawn as a quiet row, never as the person's.
    #[serde(default)]
    #[uniffi(default)]
    pub notice: Option<super::MobileNotice>,
    /// Another agent or one of the owner's bots wrote it into the thread; `text` holds its words only.
    #[serde(default)]
    #[uniffi(default)]
    pub sender: Option<super::MobileSender>,
    /// The person sent it into a turn that was already running (desktop's "Steer").
    #[serde(default)]
    #[uniffi(default)]
    pub steered: bool,
    /// The applets a reply published (`presentationParts`), shown under its words.
    #[serde(default)]
    #[uniffi(default)]
    pub applets: Vec<super::MobileAppletRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum MobileTurnEnd {
    Stopped,
    Interrupted,
    Failed,
}

/// The line Mousse writes when a turn ends early, in the desktop's words:
/// its title and what it says.
fn outcome(value: &Value) -> Option<(MobileTurnEnd, String, String)> {
    if value["role"] != "system" {
        return None;
    }
    let content = value["content"].as_str().unwrap_or_default();
    let error = &value["error"];
    if error.is_object() {
        let code = error["code"].as_str().unwrap_or_default();
        let retries = &error["details"]["retries"];
        let retries = retries["attempt"]
            .as_u64()
            .filter(|attempt| *attempt >= 1)
            .map(|attempt| {
                let max = retries["max"].as_u64().filter(|max| *max >= attempt);
                let count = max.map_or(attempt.to_string(), |max| format!("{attempt}/{max}"));
                let one = max == Some(1) || (max.is_none() && attempt == 1);
                format!("after {count} {}", if one { "retry" } else { "retries" })
            });
        let title = match (code, retries) {
            ("provider_usage_limit", _) => "Usage limit reached".into(),
            ("provider_app_limit", _) => "App limit reached".into(),
            (code, Some(retries)) if code.starts_with("provider_") => {
                format!("Provider error {retries}")
            }
            (code, None) if code.starts_with("provider_") => "Provider error".into(),
            (_, Some(retries)) => format!("Request failed {retries}"),
            (_, None) => "Request failed".into(),
        };
        let mut text = error["message"]
            .as_str()
            .filter(|message| !message.is_empty())
            .unwrap_or(content)
            .trim()
            .to_owned();
        if let Some(reference) = error["details"]["supportId"]
            .as_str()
            .filter(|id| !id.is_empty() && !text.contains(id))
        {
            text.push_str(&format!(" Reference: {reference}"));
        }
        return Some((MobileTurnEnd::Failed, title, text));
    }
    // Lines written before `turnEnd` existed are read by their exact text.
    let cause = value["turnEnd"]["cause"].as_str().or(match content {
        "Turn stopped." => Some("user"),
        "Turn interrupted by a Mousse restart." => Some("daemon_restart"),
        _ => None,
    })?;
    let (end, title, text) = match cause {
        "user" => (
            MobileTurnEnd::Stopped,
            "Stopped",
            "You stopped this turn before it finished.",
        ),
        "agent" => (
            MobileTurnEnd::Stopped,
            "Stopped",
            "An agent in another thread stopped this turn.",
        ),
        "daemon_restart" => (
            MobileTurnEnd::Interrupted,
            "Interrupted",
            "Mousse restarted during this turn.",
        ),
        "crash" => (
            MobileTurnEnd::Interrupted,
            "Interrupted",
            "Mousse quit during this turn.",
        ),
        _ => return None,
    };
    Some((end, title.into(), text.into()))
}

#[derive(Clone, Default, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileConversation {
    pub revision: u64,
    pub loaded: bool,
    pub messages: Vec<MobileMessage>,
    pub working: bool,
    pub run_id: Option<String>,
    pub requests: Vec<MobileRequest>,
    pub settings_revision: Option<u64>,
    pub model: Option<MobileModelSelection>,
    pub access: Option<String>,
    pub has_earlier: bool,
    pub viewing_history: bool,
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
}

enum Navigate {
    Earlier,
    Latest,
}

#[derive(uniffi::Object)]
pub struct MobileThread {
    updates: watch::Receiver<MobileConversation>,
    controls: Arc<MobileThreadActions>,
    navigation: mpsc::Sender<Navigate>,
    stop: watch::Sender<bool>,
}

impl MobileThread {
    /// Open a reader. It shows what the cache kept at once, then reads live. The
    /// returned watch turns true once it has caught up with the computer.
    pub(super) fn start(
        sessions: Arc<MobileSessions>,
        computer: String,
        thread: String,
        action: &str,
    ) -> Result<(Arc<Self>, watch::Receiver<bool>), PairingError> {
        let timer = Timer::start(action, &crate::perf::short(&thread));
        opened(&computer, &thread);
        let (send, updates) = watch::channel(MobileConversation::default());
        let mut state = Projection::default();
        let mut resume = None;
        if let Some(saved) = cache::read::<Saved>(&computer, "thread", &thread) {
            resume = state.restore(saved);
            state.publish(&send);
            timer.mark("cache");
            timer.note(if resume.is_some() {
                "cache hit"
            } else {
                "cache shown"
            });
        }
        let (live_send, live) = watch::channel(false);
        let (navigation, actions) = mpsc::channel(1);
        let (stop, cancelled) = watch::channel(false);
        let controls = Arc::new(MobileThreadActions::new(
            sessions.clone(),
            computer.clone(),
            thread.clone(),
            updates.clone(),
        ));
        runtime()?.spawn(run(
            sessions,
            Reader {
                computer,
                thread,
                timer: Some(timer),
                live: live_send,
            },
            state,
            resume,
            send,
            actions,
            cancelled,
        ));
        Ok((
            Arc::new(Self {
                updates,
                controls,
                navigation,
                stop,
            }),
            live,
        ))
    }
}

#[uniffi::export]
impl MobileThread {
    #[uniffi::constructor]
    pub fn new(
        sessions: Arc<MobileSessions>,
        computer: String,
        thread: String,
    ) -> Result<Arc<Self>, PairingError> {
        Ok(Self::start(sessions, computer, thread, "open thread")?.0)
    }

    pub fn controls(&self) -> Arc<MobileThreadActions> {
        self.controls.clone()
    }

    pub fn current(&self) -> MobileConversation {
        self.updates.borrow().clone()
    }

    pub async fn next(&self, after: u64) -> MobileConversation {
        let mut updates = self.updates.clone();
        let _ = updates.wait_for(|state| state.revision > after).await;
        let current = updates.borrow().clone();
        current
    }

    pub fn earlier(&self) {
        let _ = self.navigation.try_send(Navigate::Earlier);
    }
    pub fn latest(&self) {
        let _ = self.navigation.try_send(Navigate::Latest);
    }
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }
}

impl Drop for MobileThread {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(super) fn limited(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.into();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].into()
}

fn message(value: &Value) -> Result<MobileMessage, RpcError> {
    let id = value["id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 512)
        .ok_or_else(RpcError::protocol)?;
    let kind = value["kind"].as_str().unwrap_or("message");
    let step = match kind {
        "message" | "plan_card" => None,
        "thinking" => Some("Thinking"),
        "tool_call" | "mcp_tool_call" | "build_tool_call" => {
            Some(value["toolCall"]["title"].as_str().unwrap_or("Tool call"))
        }
        "mcp_tool_result" | "build_tool_result" => Some("Tool result"),
        "skill_loaded" => Some("Loaded skill"),
        "progress" => Some("Progress"),
        "warning" => Some("Warning"),
        _ => Some("Step"),
    }
    .map(|text| limited(text, 256));
    let ended = outcome(value);
    let step = match &ended {
        Some((_, title, _)) => Some(limited(title, 256)),
        None => step,
    };
    let text = match &ended {
        Some((_, _, text)) => text.as_str(),
        None => value["thinking"]["content"]
            .as_str()
            .or_else(|| value["content"].as_str())
            .unwrap_or_default(),
    };
    let full = text;
    let reading = if value["role"] == "user" && step.is_none() {
        super::notice::read(value, text)
    } else {
        super::notice::Reading::default()
    };
    let text = reading.text.as_deref().unwrap_or(text);
    // A reply's applets show under it; their source (a `mousse-applet` fence) never shows as its words.
    let applets = super::applets::thread_applets(value);
    let unfenced;
    let text = if ended.is_some() || value["role"] == "user" {
        text
    } else if let Some(words) = super::applets::thread_words(value) {
        unfenced = words;
        unfenced.as_str()
    } else if text.contains("mousse-applet") {
        unfenced = super::applets::cut_applet_fences(text);
        unfenced.as_str()
    } else {
        text
    };
    // The files a person attached show as chips under the message, so their line goes from its words.
    let shown_text;
    let text = if value["role"] == "user" && text.contains("[Attached files: ") {
        shown_text = text
            .lines()
            .filter(|line| {
                let line = line.trim();
                !(line.starts_with("[Attached files: ") && line.ends_with(']'))
            })
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        shown_text.trim_end()
    } else {
        text
    };
    let mut display = limited(text, TEXT_BYTES);
    if display.len() < text.len() {
        display.push_str("\n[Message shortened on this phone]");
    }
    let attachments = ["images", "attachments"].iter().any(|name| {
        value[*name]
            .as_array()
            .is_some_and(|items| !items.is_empty())
    });
    Ok(MobileMessage {
        id: id.into(),
        role: limited(value["role"].as_str().unwrap_or("system"), 32),
        step,
        text: display,
        attachments,
        shortened: text.len() > TEXT_BYTES,
        media: super::thread_media::media(value, full),
        send_keys: super::send::conversation_send_keys(value),
        hidden: value["hidden"] == true || !value["launchedThread"].is_null() || reading.hidden,
        outcome: ended.map(|(end, _, _)| end),
        notice: reading.notice,
        sender: reading.sender,
        steered: value["steered"] == true,
        applets,
    })
}

/// One row as the computer stores it, read as the thread shows it. The debug build's demo transcripts use it, so they
/// show notices and agents' messages through the same reading as a real thread.
#[uniffi::export]
pub fn read_thread_row(json: String) -> Option<MobileMessage> {
    serde_json::from_str::<Value>(&json)
        .ok()
        .and_then(|value| message(&value).ok())
}

#[derive(Clone, Default)]
struct Page {
    rows: Vec<MobileMessage>,
    before: Option<String>,
}

fn earlier(value: &Value) -> Result<Option<String>, RpcError> {
    if value["earlier"].is_null() {
        return Ok(None);
    }
    value["earlier"]["before"]
        .as_str()
        .filter(|before| !before.is_empty() && before.len() <= 1024)
        .map(|before| Some(before.to_owned()))
        .ok_or_else(RpcError::protocol)
}

impl Page {
    fn read(value: &Value) -> Result<Self, RpcError> {
        let messages = value["messages"]
            .as_array()
            .ok_or_else(RpcError::protocol)?;
        let mut start = messages.len().saturating_sub(ROWS);
        let before = if start == 0 {
            earlier(value)?
        } else {
            // Desktop resolves a bare ID to its last occurrence. A byte-capped host
            // snapshot may omit earlier occurrences, so we cannot number them here.
            // Start at a row whose ID does not occur again in the retained suffix.
            while messages[start + 1..]
                .iter()
                .any(|row| row["id"] == messages[start]["id"])
            {
                start += 1;
            }
            let id = messages[start]["id"]
                .as_str()
                .filter(|id| !id.is_empty() && id.len() <= 512)
                .ok_or_else(RpcError::protocol)?;
            Some(id.to_owned())
        };
        Ok(Self {
            rows: messages[start..]
                .iter()
                .map(message)
                .collect::<Result<_, _>>()?,
            before,
        })
    }
}

#[derive(Default)]
struct Projection {
    live: Page,
    history: Option<Page>,
    volatile: Vec<MobileMessage>,
    loaded: bool,
    working: bool,
    run_id: Option<String>,
    requests: Vec<MobileRequest>,
    settings_revision: Option<u64>,
    model: Option<MobileModelSelection>,
    access: Option<String>,
    failure: Option<CallFailureKind>,
    reason: Option<String>,
    updated_at: Option<String>,
    /// Shown from the cache and not yet confirmed live: running state and
    /// requests are held back, since they may have changed.
    cached: bool,
}

impl Projection {
    fn restore(&mut self, saved: Saved) -> Option<(Binding, Cursor)> {
        *self = Self {
            live: Page {
                rows: saved.rows,
                before: saved.before,
            },
            loaded: true,
            working: saved.working,
            run_id: saved.run_id,
            requests: saved.requests,
            settings_revision: saved.settings_revision,
            model: saved.model,
            access: saved.access,
            updated_at: saved.updated_at,
            cached: true,
            ..Self::default()
        };
        saved.resume
    }

    fn save(&self, resume: Option<&(Binding, Cursor)>) -> Option<Vec<u8>> {
        if !self.loaded {
            return None;
        }
        let mut saved = Saved {
            rows: self.live.rows.clone(),
            before: self.live.before.clone(),
            working: self.working,
            run_id: self.run_id.clone(),
            requests: self.requests.clone(),
            settings_revision: self.settings_revision,
            model: self.model.clone(),
            access: self.access.clone(),
            updated_at: self.updated_at.clone(),
            resume: resume.cloned(),
        };
        let bytes = serde_json::to_vec(&saved).ok()?;
        if bytes.len() <= SAVED_BYTES {
            return Some(bytes);
        }
        // Too large to keep whole: keep the newest rows to show, without a position.
        let start = saved.rows.len().saturating_sub(SAVED_ROWS_TRIMMED);
        saved.rows.drain(..start);
        saved.before = Some(String::new());
        saved.resume = None;
        serde_json::to_vec(&saved)
            .ok()
            .filter(|bytes| bytes.len() <= SAVED_BYTES)
    }

    fn install(&mut self, value: &Value, thread: &str) -> Result<(), RpcError> {
        if value["thread"]["id"] != thread {
            return Err(rpc::refusal(&json!({"code":"forbidden"})));
        }
        self.live = Page::read(value)?;
        self.volatile.clear();
        self.cached = false;
        self.loaded = true;
        self.working = value["activeTurn"]["running"] == true;
        self.run_id = value["turnState"]["turnId"].as_str().map(str::to_owned);
        self.requests = MobileRequest::list(&value["pendingQuestions"], thread);
        self.metadata(&value["thread"]);
        self.failure = None;
        self.reason = None;
        Ok(())
    }

    fn metadata(&mut self, row: &Value) {
        if let Some(updated) = row["updatedAt"].as_str().filter(|value| value.len() <= 40) {
            self.updated_at = Some(updated.to_owned());
        }
        self.settings_revision = Some(row["settingsRevision"].as_u64().unwrap_or(0));
        self.model = MobileModelSelection::parse(&row["modelOverride"]);
        self.access = row["permissionMode"].as_str().map(str::to_owned);
    }

    fn event(&mut self, value: &Value, thread: &str, volatile: bool) -> Result<(), RpcError> {
        if value["threadId"] != thread {
            return Err(rpc::refusal(&json!({"code":"forbidden"})));
        }
        if !self.loaded {
            return Err(RpcError::protocol());
        }
        let data = &value["data"];
        match value["type"].as_str() {
            Some("thread.message" | "thread.message-updated") => {
                let row = message(&data["message"])?;
                if super::send::tracing() && !row.send_keys.is_empty() {
                    super::send::trace_event("thread user record on stream");
                }
                self.volatile.retain(|previous| previous.id != row.id);
                if volatile {
                    if self.volatile.len() == 64 {
                        self.volatile.remove(0);
                    }
                    self.volatile.push(row);
                } else {
                    self.merge(row);
                }
            }
            Some("thread.message-appended") => {
                // The desktop's GUI append uses a different sequence space. This lane
                // delivers complete volatile rows. An unexpected append has no base here.
                return Err(rpc::refusal(&json!({"code":"snapshot_required"})));
            }
            Some("thread.messages") if !volatile => {
                if data["replace"] == true && data["partial"] != true {
                    self.live = Page::read(data)?;
                    self.volatile.clear();
                    self.history = None;
                } else {
                    let rows = data["messages"].as_array().ok_or_else(RpcError::protocol)?;
                    let start = if data["partial"] != true && self.live.before.is_some() {
                        self.live
                            .rows
                            .first()
                            .and_then(|oldest| rows.iter().position(|row| row["id"] == oldest.id))
                            .unwrap_or(rows.len().saturating_sub(ROWS))
                    } else {
                        0
                    };
                    for row in &rows[start..] {
                        let row = message(row)?;
                        self.volatile.retain(|previous| previous.id != row.id);
                        self.merge(row);
                    }
                }
            }
            Some("questions.updated") => {
                self.requests = MobileRequest::list(&data["pending"], thread)
            }
            Some("thread.metadata") if data["thread"]["id"] == thread => {
                self.metadata(&data["thread"])
            }
            Some("turn.state") => {
                self.run_id = data["turnId"].as_str().map(str::to_owned);
                self.working = matches!(
                    data["phase"].as_str(),
                    Some(
                        "queued"
                            | "thinking"
                            | "tool_running"
                            | "streaming"
                            | "finalizing"
                            | "awaiting_input"
                            | "steering"
                            | "running"
                    )
                );
            }
            Some("turn.started") => self.working = true,
            Some("turn.completed" | "turn.interrupted" | "turn.aborted") => {
                self.working = false;
                self.run_id = None;
            }
            _ => {}
        }
        Ok(())
    }

    fn merge(&mut self, row: MobileMessage) {
        if let Some(at) = self.live.rows.iter().rposition(|old| old.id == row.id) {
            self.live.rows[at] = row;
        } else {
            self.live.rows.push(row);
            if self.live.rows.len() > ROWS {
                // Retaining a raw ID here could jump to the wrong repeat. Keep the host's
                // original cursor and refresh it before paging the now-shifted live window.
                self.live.rows.remove(0);
                self.live.before = Some(String::new());
            }
        }
    }

    fn publish(&self, send: &watch::Sender<MobileConversation>) {
        let page = self.history.as_ref().unwrap_or(&self.live);
        let mut rows: Vec<_> = page.rows.iter().collect();
        if self.history.is_none() {
            for live in &self.volatile {
                if let Some(at) = rows.iter().rposition(|row| row.id == live.id) {
                    rows[at] = live;
                } else {
                    rows.push(live);
                }
            }
        }
        let start = rows.len().saturating_sub(ROWS);
        send.send_if_modified(|old| {
            let next = MobileConversation {
                revision: old.revision,
                loaded: self.loaded,
                working: self.working && !self.cached,
                run_id: self.run_id.clone().filter(|_| !self.cached),
                requests: if self.cached {
                    Vec::new()
                } else {
                    self.requests.clone()
                },
                settings_revision: self.settings_revision,
                model: self.model.clone(),
                access: self.access.clone(),
                messages: rows[start..]
                    .iter()
                    .copied()
                    .filter(|row| {
                        !row.hidden
                            && (!row.text.is_empty() || row.step.is_some() || row.attachments)
                    })
                    .cloned()
                    .collect(),
                has_earlier: page.before.is_some(),
                viewing_history: self.history.is_some(),
                failure: self.failure,
                reason: self.reason.clone(),
            };
            if *old == next {
                return false;
            }
            *old = MobileConversation {
                revision: next.revision + 1,
                ..next
            };
            true
        });
    }

    fn fail(&mut self, kind: CallFailureKind, reason: Option<&str>) {
        if matches!(
            kind,
            CallFailureKind::AccessDenied | CallFailureKind::UpdateNeeded
        ) {
            *self = Self::default();
        }
        self.working = false;
        self.run_id = None;
        self.requests.clear();
        self.volatile.clear();
        self.failure = Some(kind);
        self.reason = reason.map(str::to_owned);
    }
}

pub(super) async fn read(
    sessions: &MobileSessions,
    computer: &str,
    method: &'static str,
    args: Value,
) -> Result<Value, RpcError> {
    sessions
        .call_app(computer, false, |app| async move {
            Ok(rpc::routed(&app.transport, method, args).await)
        })
        .await
        .map_err(|error| rpc::call_failure(error.kind))?
}

async fn navigate(
    action: Navigate,
    state: &mut Projection,
    sessions: &MobileSessions,
    computer: &str,
    thread: &str,
) -> Result<(), RpcError> {
    if matches!(action, Navigate::Latest) {
        state.history = None;
        return Ok(());
    }
    let before = state
        .history
        .as_ref()
        .unwrap_or(&state.live)
        .before
        .as_ref();
    let Some(before) = before else {
        return Ok(());
    };
    let before = if before.is_empty() {
        let snapshot = read(
            sessions,
            computer,
            "routed.thread.snapshot",
            json!({"threadId":thread}),
        )
        .await?;
        let page = Page::read(&snapshot)?;
        let Some(before) = page.before else {
            return Ok(());
        };
        before
    } else {
        before.clone()
    };
    let page = read(
        sessions,
        computer,
        "routed.thread.messages",
        json!({"threadId":thread,"before":before,"limit":ROWS}),
    )
    .await?;
    let page = Page::read(&page)?;
    if page.before.as_deref() == Some(&before) {
        return Err(RpcError::protocol());
    }
    state.history = Some(page);
    Ok(())
}
enum Source {
    Poll(Value),
    Stream(Binding, Cursor, Channel),
}

/// Who a reader is, and what it reports while opening.
struct Reader {
    computer: String,
    thread: String,
    timer: Option<Timer>,
    live: watch::Sender<bool>,
}

impl Reader {
    fn mark(&self, name: &str) {
        if let Some(timer) = &self.timer {
            timer.mark(name);
        }
    }

    fn save(&self, state: &Projection, resume: Option<&(Binding, Cursor)>) {
        if let Some(bytes) = state.save(resume) {
            let (computer, thread) = (self.computer.clone(), self.thread.clone());
            tokio::task::spawn_blocking(move || {
                cache::write_bytes(&computer, "thread", &thread, &bytes)
            });
        }
    }
}

async fn run(
    sessions: Arc<MobileSessions>,
    mut reader: Reader,
    mut state: Projection,
    mut resume: Option<(Binding, Cursor)>,
    send: watch::Sender<MobileConversation>,
    mut actions: mpsc::Receiver<Navigate>,
    mut stop: watch::Receiver<bool>,
) {
    let computer = reader.computer.clone();
    let thread = reader.thread.clone();
    let target = json!({"kind":"thread","threadId":thread});
    let mut statuses = sessions.status_receiver();
    loop {
        let reconnecting = statuses.borrow_and_update().computers.iter().any(|row| {
            row.identity == computer
                && matches!(
                    row.kind,
                    crate::ComputerStatusKind::Connecting | crate::ComputerStatusKind::Online
                )
        });
        if reconnecting
            && state.loaded
            && matches!(
                state.failure,
                Some(CallFailureKind::Offline | CallFailureKind::DidNotAnswer)
            )
            && state.reason.is_none()
        {
            // Back on screen with the computer reconnecting: say so quietly over what
            // is shown, not that it is offline.
            state.failure = Some(CallFailureKind::Connecting);
            state.publish(&send);
        }
        let args = target.clone();
        let opened = tokio::select! {
            _ = stop.changed() => break,
            result = sessions.call_app(&computer, false, |app| async move {
                Ok(async {
                    if !has_stream(app.info().await?) {
                        if super::send::tracing() {
                            super::send::trace_event("thread using snapshot polling");
                        }
                        return rpc::routed(&app.transport, "routed.thread.snapshot", json!({"threadId":args["threadId"]})).await.map(Source::Poll);
                    }
                    let opened = rpc::routed(&app.transport, "routed.stream.open", args.clone()).await?;
                    let binding = Binding::for_subject(&opened, "thread", args["threadId"].as_str().ok_or_else(RpcError::protocol)?)?;
                    let head = Cursor::parse(&opened["head"])?;
                    let channel = Channel::open(&app.transport, "mousse.sub").await?;
                    Ok(Source::Stream(binding, head, channel))
                }.await)
            }) => result.map_err(|error| rpc::call_failure(error.kind)).and_then(|result| result),
        };
        let streamed = matches!(&opened, Ok(Source::Stream(..)));
        let result = match opened {
            Ok(Source::Poll(snapshot)) => {
                let result = state.install(&snapshot, &thread);
                if result.is_ok() {
                    reader.mark("first content");
                    reader.mark("live");
                    reader.timer = None;
                    reader.live.send_replace(true);
                }
                result
            }
            Ok(Source::Stream(binding, head, channel)) => {
                // Read on from where the cache stopped when it is the same stream and
                // the computer still has that position; otherwise from the start.
                let from = resume
                    .as_ref()
                    .filter(|(saved, at)| {
                        *saved == binding && at.epoch == head.epoch && at.seq <= head.seq
                    })
                    .map(|(_, at)| *at);
                if from.is_none() {
                    resume = None;
                } else {
                    // The computer does not replay questions or a running reply after a
                    // position; they are read again once caught up.
                    state.cached = true;
                }
                let result = follow(
                    channel,
                    binding,
                    head,
                    from,
                    &mut resume,
                    &mut state,
                    &send,
                    &mut actions,
                    &mut stop,
                    &sessions,
                    &mut reader,
                )
                .await;
                if result.as_ref().is_err_and(|error| {
                    !matches!(
                        error.kind(),
                        CallFailureKind::Offline | CallFailureKind::Connecting
                    )
                }) {
                    // Something went wrong reading on: start over next time.
                    resume = None;
                }
                reader.save(&state, resume.as_ref());
                state.requests.clear();
                state.run_id = None;
                state.publish(&send);
                if *stop.borrow() {
                    // Keep the computer's stream for a while: opening the thread again
                    // soon then reads only what changed. It is closed later, unless the
                    // thread was opened again by then.
                    if let Some(generation) = closed(&computer, &thread) {
                        let sessions = sessions.clone();
                        let (computer, thread) = (computer.clone(), thread.clone());
                        let target = target.clone();
                        tokio::spawn(async move {
                            time::sleep(LEASE_KEEP).await;
                            if release(&computer, &thread, generation) {
                                let _ = time::timeout(
                                    Duration::from_secs(2),
                                    read(&sessions, &computer, "routed.stream.close", target),
                                )
                                .await;
                            }
                        });
                    }
                    return;
                }
                // The subscription ends before releasing its allocation. A disconnected host
                // expires its lease itself.
                let _ = time::timeout(
                    Duration::from_secs(2),
                    read(&sessions, &computer, "routed.stream.close", target.clone()),
                )
                .await;
                result
            }
            Err(error) => Err(error),
        };
        if *stop.borrow() {
            break;
        }
        if let Err(error) = &result {
            if matches!(
                error.kind(),
                CallFailureKind::AccessDenied | CallFailureKind::UpdateNeeded
            ) {
                resume = None;
            }
            // A computer that refuses this phone keeps nothing on it.
            if error.kind() == CallFailureKind::AccessDenied {
                let _ = cache::clear(&computer);
            }
        }
        let recover = result.as_ref().err().is_some_and(RpcError::needs_snapshot);
        let delay = if result.is_ok() {
            Duration::from_secs(2)
        } else if recover && streamed {
            Duration::from_millis(250)
        } else {
            Duration::from_secs(2)
        };
        if let Err(error) = result {
            state.fail(error.kind(), error.reason());
        }
        if !statuses
            .borrow()
            .computers
            .iter()
            .any(|owner| owner.identity == computer)
        {
            state = Projection::default();
            resume = None;
            state.fail(
                CallFailureKind::Offline,
                Some("This computer is no longer paired."),
            );
        }
        state.publish(&send);
        let until = time::sleep(delay);
        tokio::pin!(until);
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                _ = &mut until => break,
                _ = statuses.changed() => break,
                Some(action) = actions.recv() => {
                    if let Err(error) = navigate(action, &mut state, &sessions, &computer, &thread).await {
                        if error.needs_snapshot() { state.history = None; break; }
                        state.fail(error.kind(), error.reason());
                    }
                    state.publish(&send);
                }
            }
        }
        if *stop.borrow() {
            break;
        }
    }
    if let Some(generation) = closed(&computer, &thread) {
        release(&computer, &thread, generation);
    }
}

#[allow(clippy::too_many_arguments)]
async fn follow(
    mut channel: Channel,
    binding: Binding,
    head: Cursor,
    from: Option<Cursor>,
    checkpoint: &mut Option<(Binding, Cursor)>,
    state: &mut Projection,
    send: &watch::Sender<MobileConversation>,
    actions: &mut mpsc::Receiver<Navigate>,
    stop: &mut watch::Receiver<bool>,
    sessions: &MobileSessions,
    reader: &mut Reader,
) -> Result<(), RpcError> {
    let computer = reader.computer.clone();
    let thread = reader.thread.as_str().to_owned();
    let (computer, thread) = (computer.as_str(), thread.as_str());
    if head.epoch == 0 {
        return Err(RpcError::protocol());
    }
    // From the cache's position the projection is already what the computer had
    // there, so only the records after it are read.
    let mut cursor = from.unwrap_or(Cursor {
        epoch: head.epoch,
        seq: 0,
    });
    channel.send(binding.subscribe(cursor)).await?;
    let mut assembler = Assembler::default();
    let mut target = None;
    let mut pending = None;
    let mut recovering = false;
    let mut caught = false;
    let mut installed = from.is_some();
    let mut dirty = false;
    let mut saved_at = time::Instant::now();
    let mut tick = time::interval(DELAY);
    tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
    let deadline = time::sleep(Duration::from_secs(20));
    tokio::pin!(deadline);
    loop {
        let frame = tokio::select! {
            _ = stop.changed() => {
                let _ = time::timeout(Duration::from_millis(250), channel.send(json!({"t":"unsubscribe"}))).await;
                channel.finish();
                return Ok(());
            }
            _ = &mut deadline, if !caught => return Err(rpc::call_failure(CallFailureKind::DidNotAnswer)),
            _ = tick.tick(), if dirty && caught => {
                state.publish(send);
                dirty = false;
                if saved_at.elapsed() >= SAVE_EVERY {
                    saved_at = time::Instant::now();
                    reader.save(state, checkpoint.as_ref());
                }
                continue;
            }
            Some(action) = actions.recv(), if caught => {
                if let Err(error) = navigate(action, state, sessions, computer, thread).await {
                    if error.needs_snapshot() { state.history = None; return Err(error); }
                    state.fail(error.kind(), error.reason());
                }
                state.publish(send);
                continue;
            }
            frame = channel.read() => frame?,
        };
        let tag = frame.header["t"].as_str().ok_or_else(RpcError::protocol)?;
        if tag != "snapshot" && tag != "records" && !frame.parts.is_empty() {
            return Err(RpcError::protocol());
        }
        match tag {
            "subscribed" if !recovering => {
                Cursor::parse(&frame.header["head"])?;
            }
            "caughtUp" if !recovering && installed => {
                caught = true;
                if from.is_some() && state.cached {
                    // Read on from a saved position: the stored records are current now,
                    // but questions and the turn are not stored. Read them once.
                    let now = read(
                        sessions,
                        computer,
                        "routed.thread.snapshot",
                        json!({"threadId":thread,"transcript":false}),
                    )
                    .await
                    .map_err(|error| {
                        // A dropped connection keeps the position; anything else reads
                        // the thread again from the start.
                        if matches!(
                            error.kind(),
                            CallFailureKind::Offline | CallFailureKind::Connecting
                        ) {
                            error
                        } else {
                            rpc::refusal(&json!({"code":"snapshot_required"}))
                        }
                    })?;
                    if now["thread"]["id"] != thread {
                        return Err(rpc::refusal(&json!({"code":"snapshot_required"})));
                    }
                    state.working = now["activeTurn"]["running"] == true;
                    state.run_id = now["turnState"]["turnId"].as_str().map(str::to_owned);
                    state.requests = MobileRequest::list(&now["pendingQuestions"], thread);
                    state.metadata(&now["thread"]);
                }
                state.cached = false;
                state.publish(send);
                reader.mark("first content");
                reader.mark("live");
                reader.timer = None;
                reader.live.send_replace(true);
                saved_at = time::Instant::now();
                reader.save(state, checkpoint.as_ref());
            }
            "snapshotRequired" if !recovering => {
                *checkpoint = None;
                state.requests.clear();
                state.run_id = None;
                state.publish(send);
                Cursor::parse(&frame.header["head"])?;
                recovering = true;
                caught = false;
                installed = false;
                cursor = Cursor::default();
                assembler = Assembler::default();
                deadline
                    .as_mut()
                    .reset(time::Instant::now() + Duration::from_secs(20));
                channel.send(json!({"t":"snapshot.get"})).await?;
            }
            "snapshot" | "records" if recovering == (tag == "snapshot") => {
                let done = if recovering {
                    let next = Cursor::parse(&frame.header["target"])?;
                    if *target.get_or_insert(next) != next {
                        return Err(RpcError::protocol());
                    }
                    frame.header["done"]
                        .as_bool()
                        .ok_or_else(RpcError::protocol)?
                } else {
                    false
                };
                for (position, envelope) in binding.records(frame)? {
                    if recovering && cursor == Cursor::default() {
                        cursor = Cursor {
                            epoch: position.epoch,
                            seq: position.seq.saturating_sub(1),
                        };
                    }
                    if position.epoch != cursor.epoch || position.seq != cursor.seq + 1 {
                        return Err(rpc::refusal(&json!({"code":"snapshot_required"})));
                    }
                    cursor = position;
                    if envelope["type"] == "thread.event" {
                        let projection = if recovering {
                            pending.as_mut().ok_or_else(RpcError::protocol)?
                        } else {
                            &mut *state
                        };
                        if !recovering && !installed {
                            return Err(RpcError::protocol());
                        }
                        projection.event(&envelope["body"], thread, false)?;
                        dirty |= !recovering;
                    } else if let Some(snapshot) = assembler.apply(envelope)? {
                        if recovering {
                            let mut projection = Projection::default();
                            projection.install(&snapshot, thread)?;
                            pending = Some(projection);
                        } else {
                            state.install(&snapshot, thread)?;
                            installed = true;
                            dirty = true;
                            if !caught {
                                // Show the newest messages now; later records follow.
                                state.publish(send);
                                reader.mark("first content");
                            }
                        }
                    }
                }
                if done {
                    if target.take() != Some(cursor) {
                        return Err(RpcError::protocol());
                    }
                    let mut next = pending.take().ok_or_else(RpcError::protocol)?;
                    next.history = state.history.take();
                    *state = next;
                    installed = true;
                    dirty = true;
                    recovering = false;
                    channel.send(binding.subscribe(cursor)).await?;
                }
                if !recovering && installed && assembler.idle() {
                    *checkpoint = Some((binding.clone(), cursor));
                }
            }
            "delta" if caught => {
                let event = &frame.header["data"];
                state.event(event, thread, true)?;
                if event["type"] == "questions.updated" {
                    state.publish(send);
                    dirty = false;
                } else {
                    dirty = true;
                }
            }
            "error" | "end" => return Err(rpc::refusal(&frame.header["error"])),
            _ => return Err(RpcError::protocol()),
        }
    }
}

#[cfg(test)]
#[path = "thread_tests.rs"]
mod tests;
