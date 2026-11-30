use super::{
    records::{Assembler, Binding, Cursor},
    rpc::{self, RpcError},
    thread::limited,
    Channel,
};
use crate::{
    cache, pairing::runtime, perf::Timer, CallFailureKind, ComputerStatusKind, MobileSessions,
    PairingError,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::watch, time};

const MAX_ROWS: usize = 10_000;
const MAX_DISPLAY_BYTES: usize = 8 * 1024 * 1024;
/// The newest threads read ahead into the cache once the list is live.
const PREFETCH_THREADS: usize = 3;
/// Let the screen that asked for the list finish its own reads first.
const PREFETCH_AFTER: Duration = Duration::from_millis(800);
/// A thread is read ahead at most this often.
const PREFETCH_AGAIN: Duration = Duration::from_secs(180);

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileThreadRow {
    pub id: String,
    pub title: String,
    pub project: Option<String>,
    pub activity: Option<String>,
    /// The desktop's `updatedAt`, as sent, for the row's age.
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct MobileThreadList {
    pub revision: u64,
    pub loaded: bool,
    pub model_revision: Option<String>,
    pub threads: Vec<MobileThreadRow>,
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
}

/// One thread as this computer listed it, with what the home needs beyond a row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ListedThread {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub project: Option<String>,
    pub activity: Option<&'static str>,
    /// When the current status began, in Unix milliseconds ("Working 5m").
    pub since: Option<i64>,
    pub updated_at: Option<String>,
    /// `updatedAt` in Unix milliseconds, 0 when unknown.
    pub updated: i64,
    pub pinned: bool,
    pub archived: bool,
    pub unread: bool,
    /// The model chosen for this thread (`modelOverride`), when one was: its provider instance and name.
    pub provider: Option<String>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ListedProject {
    pub id: String,
    pub name: String,
}

/// One computer's lists, projected once per snapshot. Pinned threads first, then newest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listed {
    pub threads: Vec<ListedThread>,
    pub projects: Vec<ListedProject>,
}

/// What one computer's list watch publishes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ListState {
    pub revision: u64,
    pub loaded: bool,
    pub model_revision: Option<String>,
    pub listed: Arc<Listed>,
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
}

impl ListState {
    fn thread_list(&self) -> MobileThreadList {
        MobileThreadList {
            revision: self.revision,
            loaded: self.loaded,
            model_revision: self.model_revision.clone(),
            threads: self
                .listed
                .threads
                .iter()
                .filter(|row| !row.archived)
                .map(ListedThread::row)
                .collect(),
            failure: self.failure,
            reason: self.reason.clone(),
        }
    }
}

impl ListedThread {
    pub(crate) fn row(&self) -> MobileThreadRow {
        MobileThreadRow {
            id: self.id.clone(),
            title: self.title.clone(),
            project: self.project.clone(),
            activity: self.activity.map(str::to_owned),
            updated_at: self.updated_at.clone(),
        }
    }
}

/// One foreground screen owns this watch. Its last authenticated projection stays in memory
/// across reconnects, and is released when the screen closes.
#[derive(uniffi::Object)]
pub struct MobileLists {
    updates: watch::Receiver<ListState>,
    task: tokio::task::JoinHandle<()>,
}

#[uniffi::export]
impl MobileLists {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>, computer: String) -> Result<Arc<Self>, PairingError> {
        let timer = Timer::start("threads list", &crate::perf::short(&computer));
        let (send, updates) = watch::channel(ListState::default());
        // Show the list as the home last saved it, at once; the stream then reads it live.
        let root = super::home_cache::root(&sessions.identity.sandbox);
        if let Some((listed, _, _)) = super::home_cache::load(&root, &computer) {
            publish(&send, true, Arc::new(listed), None, None, None);
            timer.mark("cache");
            timer.note("cache hit");
        }
        let task = runtime()?.spawn(watch_lists_with(
            sessions,
            computer,
            send,
            Some(Watcher { timer, root }),
        ));
        Ok(Arc::new(Self { updates, task }))
    }

    pub fn current(&self) -> MobileThreadList {
        self.updates.borrow().thread_list()
    }

    pub async fn next(&self, after: u64) -> MobileThreadList {
        let mut updates = self.updates.clone();
        let _ = updates.wait_for(|state| state.revision > after).await;
        let current = updates.borrow().thread_list();
        current
    }

    pub fn stop(&self) {
        self.task.abort();
    }
}

impl Drop for MobileLists {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn publish(
    send: &watch::Sender<ListState>,
    loaded: bool,
    listed: Arc<Listed>,
    failure: Option<CallFailureKind>,
    reason: Option<&str>,
    model_revision: Option<String>,
) {
    send.send_if_modified(|state| {
        let next = ListState {
            revision: state.revision,
            loaded,
            model_revision,
            listed,
            failure,
            reason: reason.map(str::to_owned),
        };
        if *state == next {
            return false;
        }
        *state = ListState {
            revision: next.revision + 1,
            ..next
        };
        true
    });
}

/// Unix milliseconds from desktop's ISO 8601 times (`2026-11-30T09:15:00.000Z`, with an offset,
/// or a bare date) or from a number of milliseconds.
pub(crate) fn unix_ms(value: &Value) -> Option<i64> {
    if let Some(ms) = value.as_f64() {
        return (ms.is_finite() && ms.abs() < 1e15).then_some(ms as i64);
    }
    let text = value.as_str()?.trim();
    let digits = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let (year, month, day) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    if text.get(4..5)? != "-" || text.get(7..8)? != "-" || !(1..=12).contains(&month) {
        return None;
    }
    let (mut ms, rest) = if text.len() == 10 {
        (0, "")
    } else {
        if !matches!(text.get(10..11)?, "T" | "t" | " ") || text.get(13..14)? != ":" {
            return None;
        }
        let (hour, minute) = (digits(11..13)?, digits(14..16)?);
        let mut at = 16;
        let mut seconds = 0;
        if text.get(16..17) == Some(":") {
            seconds = digits(17..19)?;
            at = 19;
        }
        let mut fraction = 0;
        if text.get(at..at + 1) == Some(".") {
            let end = text[at + 1..]
                .find(|c: char| !c.is_ascii_digit())
                .map_or(text.len(), |i| at + 1 + i);
            let part = &text[at + 1..end];
            fraction = format!("{part:0<3}").get(..3)?.parse().ok()?;
            at = end;
        }
        (
            ((hour * 60 + minute) * 60 + seconds) * 1000 + fraction,
            &text[at..],
        )
    };
    match rest {
        "" | "Z" | "z" => {}
        offset => {
            let sign = match offset.get(..1)? {
                "+" => -1,
                "-" => 1,
                _ => return None,
            };
            let hours: i64 = offset.get(1..3)?.parse().ok()?;
            let minutes: i64 = match offset.get(3..).map(|m| m.trim_start_matches(':')) {
                None | Some("") => 0,
                Some(m) => m.parse().ok()?,
            };
            ms += sign * (hours * 60 + minutes) * 60_000;
        }
    }
    // Days from the civil date (Howard Hinnant's days_from_civil).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400_000 + ms)
}

#[cfg(test)]
fn rows(
    projects: &Value,
    threads: &Value,
    statuses: &Value,
    chats: &Value,
) -> Result<Vec<MobileThreadRow>, RpcError> {
    Ok(listed(projects, threads, statuses, chats)?
        .threads
        .iter()
        .filter(|row| !row.archived)
        .map(ListedThread::row)
        .collect())
}

pub(super) fn listed(
    projects: &Value,
    threads: &Value,
    statuses: &Value,
    chats: &Value,
) -> Result<Listed, RpcError> {
    let projects = projects
        .as_array()
        .filter(|rows| rows.len() <= MAX_ROWS)
        .ok_or_else(RpcError::protocol)?;
    let threads = threads
        .as_array()
        .filter(|rows| rows.len() <= MAX_ROWS)
        .ok_or_else(RpcError::protocol)?;
    let mut project_rows = Vec::new();
    let mut names = HashMap::new();
    for row in projects {
        let (Some(id), Some(name)) = (row["id"].as_str(), row["name"].as_str()) else {
            continue;
        };
        if id.is_empty() || names.insert(id, name).is_some() {
            continue;
        }
        project_rows.push(ListedProject {
            id: limited(id, 256),
            name: limited(name.trim(), 256),
        });
    }
    let chats: HashSet<_> = chats
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["threadId"].as_str())
        .collect();
    let mut seen = HashSet::new();
    let mut display = Vec::new();
    let mut bytes = 0usize;
    for row in threads {
        let Some(id) = row["id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        let title = row["name"].as_str().unwrap_or_default().trim();
        let draft = title.is_empty()
            || title.eq_ignore_ascii_case("new thread")
            || title.eq_ignore_ascii_case("new chat");
        if row["hidden"] == true
            || row["botOwned"] == true
            || row["localOnly"] == true
            || !row["lineage"].is_null()
            || !row["settledAt"].is_null()
            || (draft && row["startedAt"].is_null())
            || chats.contains(id)
            || !seen.insert(id)
        {
            continue;
        }
        let title = if title.is_empty() {
            "New thread"
        } else {
            title
        };
        let project_id = row["projectId"]
            .as_str()
            .filter(|id| names.contains_key(id));
        let project = project_id.and_then(|id| names.get(id).copied());
        let status = &statuses[id];
        let activity = match status["state"].as_str() {
            Some("processing") => Some("Working"),
            Some("awaiting_input") => Some("Input"),
            Some("waiting") => Some("Waiting"),
            Some("paused") => Some("Paused"),
            Some("completed") => Some("Done"),
            Some("failed") => Some("Failed"),
            _ => None,
        };
        let updated_at = row["updatedAt"].as_str().filter(|value| value.len() <= 40);
        bytes += id.len()
            + title.len()
            + project.map_or(0, str::len)
            + activity.map_or(0, str::len)
            + updated_at.map_or(0, str::len);
        if bytes > MAX_DISPLAY_BYTES {
            return Err(RpcError::protocol());
        }
        let updated = unix_ms(&row["updatedAt"]).unwrap_or(0);
        display.push(ListedThread {
            id: id.into(),
            title: title.into(),
            project_id: project_id.map(str::to_owned),
            project: project.map(str::to_owned),
            activity,
            since: activity.and_then(|_| unix_ms(&status["since"])),
            updated_at: updated_at.map(str::to_owned),
            updated,
            pinned: !row["pinnedAt"].is_null(),
            archived: !row["archivedAt"].is_null(),
            // Desktop's unread: finished while nobody looked; `threads.markSeen` clears it.
            unread: activity == Some("Done"),
            provider: row["modelOverride"]["instanceId"]
                .as_str()
                .or_else(|| row["modelOverride"]["llmProvider"].as_str())
                .filter(|id| !id.is_empty())
                .map(|id| limited(id, 64)),
            model: row["modelOverride"]["name"]
                .as_str()
                .or_else(|| row["modelOverride"]["model"].as_str())
                .filter(|name| !name.is_empty())
                .map(|name| limited(name, 128)),
        });
    }
    display.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.updated.cmp(&a.updated))
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(Listed {
        threads: display,
        projects: project_rows,
    })
}

pub(super) fn has_stream(info: &Value) -> bool {
    info["routed"].get("stream.open").is_some()
}

enum Read {
    Poll(Listed),
    Stream(Binding, Cursor, Channel),
}

#[derive(Default)]
struct Resume {
    binding: Option<Binding>,
    cursor: Cursor,
}

/// The thread list screen's own part: its timer, and where it saves the list.
struct Watcher {
    timer: Timer,
    root: std::path::PathBuf,
}

pub(super) async fn watch_lists(
    sessions: Arc<MobileSessions>,
    computer: String,
    send: watch::Sender<ListState>,
) {
    watch_lists_with(sessions, computer, send, None).await
}

async fn watch_lists_with(
    sessions: Arc<MobileSessions>,
    computer: String,
    send: watch::Sender<ListState>,
    watcher: Option<Watcher>,
) {
    let (mut timer, root) = match watcher {
        Some(watcher) => (Some(watcher.timer), Some(watcher.root)),
        None => (None, None),
    };
    let mut prefetched = false;
    let mut resume = Resume::default();
    let mut statuses = sessions.status_receiver();
    loop {
        let before = statuses
            .borrow_and_update()
            .computers
            .iter()
            .find(|row| row.identity == computer)
            .map(|row| row.kind);
        let active: Result<Result<Read, RpcError>, _> = sessions
            .call_app(&computer, false, |app| async move {
                let result = async {
                    let stream = has_stream(app.info().await?);
                    let connection = &app.transport;
                    if stream {
                        let opened =
                            rpc::routed(connection, "routed.stream.open", json!({"kind":"lists"}))
                                .await?;
                        let binding = Binding::parse(&opened)?;
                        let head = Cursor::parse(&opened["head"])?;
                        let channel = Channel::open(connection, "mousse.sub").await?;
                        Ok(Read::Stream(binding, head, channel))
                    } else {
                        let (projects, threads) = tokio::try_join!(
                            rpc::routed(connection, "routed.projects.list", json!({})),
                            rpc::routed(connection, "routed.threads.list", json!({})),
                        )?;
                        Ok(Read::Poll(listed(
                            &projects["projects"],
                            &threads["threads"],
                            &Value::Null,
                            &Value::Null,
                        )?))
                    }
                }
                .await;
                Ok(result)
            })
            .await;
        let delay = match active {
            Ok(Ok(Read::Poll(rows))) => {
                resume = Resume::default();
                publish(&send, true, Arc::new(rows), None, None, None);
                if let Some(timer) = timer.take() {
                    timer.mark("first content");
                    timer.mark("live");
                }
                Duration::from_secs(10)
            }
            Ok(Ok(Read::Stream(binding, head, channel))) => {
                if resume.binding.as_ref() != Some(&binding) {
                    resume = Resume {
                        binding: Some(binding.clone()),
                        cursor: Cursor::default(),
                    };
                }
                let mut live = Live {
                    computer: &computer,
                    root: root.as_deref(),
                    timer: &mut timer,
                    caught: Box::new(|listed: &Listed| {
                        if !prefetched {
                            prefetched = true;
                            let newest = listed
                                .threads
                                .iter()
                                .filter(|row| !row.archived)
                                .take(PREFETCH_THREADS)
                                .map(|row| (row.id.clone(), row.updated_at.clone()))
                                .collect();
                            tokio::spawn(prefetch(sessions.clone(), computer.clone(), newest));
                        }
                    }),
                };
                if let Err(error) = follow(
                    channel,
                    &binding,
                    head,
                    &mut resume.cursor,
                    &send,
                    &mut live,
                )
                .await
                {
                    if !matches!(
                        error.kind(),
                        CallFailureKind::Offline | CallFailureKind::Connecting
                    ) {
                        resume.cursor = Cursor::default();
                    }
                    if error.kind() == CallFailureKind::AccessDenied {
                        let _ = cache::clear(&computer);
                    }
                    show_failure(&send, error.kind(), error.reason());
                }
                Duration::from_secs(1)
            }
            Ok(Err(error)) => {
                show_failure(&send, error.kind(), error.reason());
                Duration::from_secs(3)
            }
            Err(error) => {
                let error = rpc::call_failure(error.kind);
                if error.kind() == CallFailureKind::AccessDenied {
                    let _ = cache::clear(&computer);
                }
                show_failure(&send, error.kind(), error.reason());
                Duration::from_secs(3)
            }
        };
        // A reconnect can start immediately. Ignore status changes on other computers.
        let _ = time::timeout(
            delay,
            statuses.wait_for(|state| {
                state
                    .computers
                    .iter()
                    .find(|row| row.identity == computer)
                    .map(|row| row.kind)
                    != before
            }),
        )
        .await;
        if !statuses
            .borrow()
            .computers
            .iter()
            .any(|row| row.identity == computer && row.kind == ComputerStatusKind::Online)
        {
            // Keep the checkpoint during an ordinary reconnect, but clear everything on removal.
            if !statuses
                .borrow()
                .computers
                .iter()
                .any(|row| row.identity == computer)
            {
                resume = Resume::default();
                publish(
                    &send,
                    false,
                    Arc::default(),
                    Some(CallFailureKind::Offline),
                    None,
                    None,
                );
            }
        }
    }
}

fn show_failure(send: &watch::Sender<ListState>, kind: CallFailureKind, reason: Option<&str>) {
    let mut old = send.borrow().clone();
    if matches!(
        kind,
        CallFailureKind::AccessDenied | CallFailureKind::UpdateNeeded
    ) {
        old.listed = Arc::default();
        old.loaded = false;
    }
    // While the list is shown, a dropped connection keeps it on screen; the computer's
    // status says it is reconnecting, and the list refreshes once back. A computer that
    // is online but does not answer still says so.
    let keep = old.loaded
        && matches!(kind, CallFailureKind::Connecting | CallFailureKind::Offline)
        && reason.is_none();
    publish(
        send,
        old.loaded,
        old.listed,
        (!keep).then_some(kind),
        reason,
        old.model_revision,
    );
}

/// Called once the list has caught up with the computer.
type Caught<'a> = Box<dyn FnMut(&Listed) + Send + 'a>;

/// What a live list reports while it follows the stream.
struct Live<'a> {
    computer: &'a str,
    /// Where the thread list screen saves the list; the home saves its own.
    root: Option<&'a std::path::Path>,
    timer: &'a mut Option<Timer>,
    caught: Caught<'a>,
}

impl Live<'_> {
    fn first_content(&self) {
        if let Some(timer) = self.timer.as_ref() {
            timer.mark("first content");
        }
    }

    /// Save the list where the home keeps it, with the bots it saved.
    fn save(&self, send: &watch::Sender<ListState>) {
        let Some(root) = self.root else {
            return;
        };
        // The home saves this file itself every few seconds while it runs: leave it to
        // the home then, and save at most every 15 s here.
        let fresh = std::fs::metadata(super::home_cache::file(root, self.computer))
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < Duration::from_secs(15)));
        if fresh {
            return;
        }
        let state = send.borrow().clone();
        if state.loaded && state.failure.is_none() {
            let bots = super::home_cache::load(root, self.computer)
                .map(|(_, bots, _)| bots)
                .unwrap_or_default();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |at| at.as_millis() as i64);
            let _ = super::home_cache::save(root, self.computer, &state.listed, &bots, now);
        }
    }
}

/// Whether this thread was not read ahead in the last few minutes. Marks it as read now.
fn due_for_read_ahead(computer: &str, thread: &str) -> bool {
    use std::{sync::Mutex, time::Instant};
    static LAST: Mutex<Option<HashMap<(String, String), Instant>>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    let last = last.get_or_insert_with(HashMap::new);
    last.retain(|_, at| at.elapsed() < PREFETCH_AGAIN);
    last.insert((computer.to_owned(), thread.to_owned()), Instant::now())
        .is_none()
}

/// Read the newest threads ahead into the cache, so opening one shows it at once and
/// its stream reads on from where this left it. Threads already cached at the same
/// `updatedAt`, read ahead recently or open now are skipped. Then the bots and their chats.
async fn prefetch(
    sessions: Arc<MobileSessions>,
    computer: String,
    newest: Vec<(String, Option<String>)>,
) {
    time::sleep(PREFETCH_AFTER).await;
    for (thread, updated_at) in newest {
        if !due_for_read_ahead(&computer, &thread)
            || super::thread::is_showing(&computer, &thread)
            || (updated_at.is_some()
                && super::thread::cached_updated_at(&computer, &thread) == updated_at)
        {
            continue;
        }
        let Ok((reader, mut live)) = super::MobileThread::start(
            sessions.clone(),
            computer.clone(),
            thread,
            "prefetch thread",
        ) else {
            return;
        };
        let _ = time::timeout(Duration::from_secs(20), live.wait_for(|live| *live)).await;
        drop(reader);
    }
    super::bots::prefetch(sessions, computer).await;
}

async fn follow(
    mut channel: Channel,
    binding: &Binding,
    head: Cursor,
    checkpoint: &mut Cursor,
    send: &watch::Sender<ListState>,
    live: &mut Live<'_>,
) -> Result<(), RpcError> {
    let mut cursor = if checkpoint.epoch == 0 {
        Cursor {
            epoch: head.epoch,
            seq: 0,
        }
    } else {
        *checkpoint
    };
    channel.send(binding.subscribe(cursor)).await?;
    let mut assembler = Assembler::default();
    let mut snapshot_target = None;
    let mut snapshot_rows = None;
    let mut recovering = false;
    let mut caught = false;
    loop {
        let message = if caught {
            channel.read().await?
        } else {
            time::timeout(Duration::from_secs(15), channel.read())
                .await
                .map_err(|_| rpc::refusal(&json!({"code":"deadline_exceeded"})))??
        };
        let header = &message.header;
        let tag = header["t"].as_str().ok_or_else(RpcError::protocol)?;
        if tag != "snapshot" && tag != "records" && !message.parts.is_empty() {
            return Err(RpcError::protocol());
        }
        match tag {
            "subscribed" if !recovering => {
                Cursor::parse(&header["head"])?;
            }
            "caughtUp" if !recovering => {
                caught = true;
                let old = send.borrow().clone();
                if old.loaded {
                    publish(send, true, old.listed, None, None, old.model_revision);
                    live.first_content();
                    live.save(send);
                    if let Some(timer) = live.timer.take() {
                        timer.mark("live");
                    }
                    let listed = send.borrow().listed.clone();
                    (live.caught)(&listed);
                }
            }
            "snapshotRequired" if !recovering => {
                Cursor::parse(&header["head"])?;
                recovering = true;
                caught = false;
                cursor = Cursor::default();
                assembler = Assembler::default();
                channel.send(json!({"t":"snapshot.get"})).await?;
            }
            "snapshot" | "records" if recovering == (tag == "snapshot") => {
                let done = if recovering {
                    let target = Cursor::parse(&header["target"])?;
                    if *snapshot_target.get_or_insert(target) != target {
                        return Err(RpcError::protocol());
                    }
                    header["done"].as_bool().ok_or_else(RpcError::protocol)?
                } else {
                    false
                };
                let records = binding.records(message)?;
                if records.is_empty() && !done {
                    return Err(RpcError::protocol());
                }
                for (position, envelope) in records {
                    if recovering && cursor == Cursor::default() {
                        cursor = Cursor {
                            epoch: position.epoch,
                            seq: position.seq.saturating_sub(1),
                        };
                    }
                    if position.epoch != cursor.epoch || position.seq != cursor.seq + 1 {
                        return Err(RpcError::protocol());
                    }
                    cursor = position;
                    if let Some(snapshot) = assembler.apply(envelope)? {
                        if snapshot["kind"] != "mousse.lists" || snapshot["version"] != 1 {
                            return Err(RpcError::protocol());
                        }
                        let projected = Arc::new(listed(
                            &snapshot["projects"],
                            &snapshot["threads"],
                            &snapshot["status"],
                            &snapshot["chats"],
                        )?);
                        let models = snapshot["models"].as_str().map(str::to_owned);
                        if recovering {
                            snapshot_rows = Some((projected, models));
                        } else {
                            *checkpoint = cursor;
                            publish(send, true, projected, None, None, models);
                            if caught {
                                live.save(send);
                            } else {
                                live.first_content();
                            }
                        }
                    }
                }
                if done {
                    let target = snapshot_target.take().unwrap();
                    let (projected, models) =
                        snapshot_rows.take().ok_or_else(RpcError::protocol)?;
                    if target != cursor {
                        return Err(RpcError::protocol());
                    }
                    *checkpoint = target;
                    publish(send, true, projected, None, None, models);
                    channel.send(binding.subscribe(target)).await?;
                    recovering = false;
                }
            }
            // The desktop sends lists as full snapshots, including for changes during a turn.
            // Volatile deltas are for thread views and have no authority over this list.
            "delta" if caught => {}
            "error" | "end" => return Err(rpc::refusal(&header["error"])),
            _ => return Err(RpcError::protocol()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shown_list_stays_through_a_dropped_connection_but_not_a_refusal() {
        let listed = Arc::new(Listed {
            threads: vec![ListedThread {
                id: "t".into(),
                title: "Thread".into(),
                ..ListedThread::default()
            }],
            projects: Vec::new(),
        });
        let (send, list) = watch::channel(ListState::default());
        show_failure(&send, CallFailureKind::Offline, None);
        assert_eq!(list.borrow().failure, Some(CallFailureKind::Offline));
        publish(&send, true, listed.clone(), None, None, None);
        for kind in [CallFailureKind::Connecting, CallFailureKind::Offline] {
            show_failure(&send, kind, None);
            assert_eq!(list.borrow().failure, None);
            assert_eq!(list.borrow().listed, listed);
        }
        show_failure(&send, CallFailureKind::AccessDenied, Some("removed"));
        assert_eq!(list.borrow().failure, Some(CallFailureKind::AccessDenied));
        assert!(!list.borrow().loaded && list.borrow().listed.threads.is_empty());
    }
    #[test]
    fn discovery_uses_routed_versions() {
        assert!(has_stream(&json!({"routed":{"stream.open":1}})));
        assert!(!has_stream(&json!({"routed":{"threads.list":1}})));
    }

    #[test]
    fn desktop_times_read_as_unix_milliseconds() {
        let cases = [
            (json!("2026-11-30T12:00:00Z"), Some(1_796_040_000_000)),
            (json!("2026-11-30T12:00:00.5Z"), Some(1_796_040_000_500)),
            (json!("2026-11-30T13:30:00+01:30"), Some(1_796_040_000_000)),
            (json!("2024-02-29T23:59:59.123Z"), Some(1_709_251_199_123)),
            (json!("1970-01-02"), Some(86_400_000)),
            (json!(1_796_040_000_000u64), Some(1_796_040_000_000)),
            (json!("soon"), None),
            (json!("2026-13-01"), None),
            (Value::Null, None),
        ];
        for (value, expected) in cases {
            assert_eq!(unix_ms(&value), expected, "{value}");
        }
    }

    #[test]
    fn a_computer_list_hides_archived_threads_but_the_home_keeps_them() {
        let threads = json!([
            {"id":"open","name":"Open","updatedAt":"2026-11-30T10:00:00Z"},
            {"id":"gone","name":"Gone","updatedAt":"2026-11-30T11:00:00Z","archivedAt":"2026-11-30T12:00:00Z"}
        ]);
        let state = ListState {
            loaded: true,
            listed: Arc::new(listed(&json!([]), &threads, &Value::Null, &Value::Null).unwrap()),
            ..ListState::default()
        };
        let shown: Vec<_> = state
            .thread_list()
            .threads
            .into_iter()
            .map(|row| row.id)
            .collect();
        assert_eq!(shown, vec!["open"]);
        assert_eq!(state.listed.threads.len(), 2);
    }

    #[test]
    fn home_rows_keep_pins_archives_unread_and_the_chosen_model() {
        let threads = json!([
            {"id":"a","name":"A","updatedAt":"2026-11-30T10:00:00Z","pinnedAt":"x",
                "modelOverride":{"instanceId":"claude","llmProvider":"claude","model":"opus","name":"Opus 5.5"}},
            {"id":"b","name":"B","updatedAt":"2026-11-30T12:00:00Z",
                "modelOverride":{"llmProvider":"codex","model":"gpt-6"}},
            {"id":"c","name":"C","updatedAt":"2026-11-30T11:00:00Z","archivedAt":"y"}
        ]);
        let status = json!({"b":{"state":"completed"},"a":{"state":"processing","since":"2026-11-30T09:59:00Z"}});
        let listed = listed(&json!([]), &threads, &status, &Value::Null).unwrap();
        let rows: Vec<_> = listed
            .threads
            .iter()
            .map(|row| {
                (
                    row.id.as_str(),
                    row.pinned,
                    row.archived,
                    row.unread,
                    row.provider.as_deref(),
                    row.model.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("a", true, false, false, Some("claude"), Some("Opus 5.5")),
                ("b", false, false, true, Some("codex"), Some("gpt-6")),
                ("c", false, true, false, None, None),
            ]
        );
        assert_eq!(
            listed.threads[0].since,
            unix_ms(&json!("2026-11-30T09:59:00Z"))
        );
        assert_eq!(
            unix_ms(&json!("2026-11-30T09:59:00+01:00")),
            unix_ms(&json!("2026-11-30T08:59:00Z"))
        );
        assert_eq!(unix_ms(&json!("1970-01-02")), Some(86_400_000));
        assert_eq!(unix_ms(&json!("soon")), None);
    }

    #[test]
    fn list_projection_replaces_by_id_and_hides_drafts() {
        let projects = json!([{"id":"p","name":"Project"}]);
        let threads = json!([
            {"id":"t","name":"Renamed","projectId":"p","updatedAt":"2026-11-30"},
            {"id":"t","name":"Duplicate"},
            {"id":"draft","name":"New thread"},
            {"id":"archived","name":"Old","archivedAt":"2026-11-29"}
        ]);
        let status = json!({"t":{"state":"processing"}});
        let rows = rows(&projects, &threads, &status, &Value::Null).unwrap();
        assert_eq!(
            rows,
            vec![MobileThreadRow {
                id: "t".into(),
                title: "Renamed".into(),
                project: Some("Project".into()),
                activity: Some("Working".into()),
                updated_at: Some("2026-11-30".into())
            }]
        );
    }
}
