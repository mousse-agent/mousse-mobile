//! The phone's one home over every paired computer: each computer's lists and bots are watched on
//! their own connection and merged as they arrive, so one slow or offline computer never holds up
//! the rest. The last copy of each is saved, so the home opens at once and offline.

use super::{
    bots, home_cache,
    home_view::{merge, MobileHomeView, Recents, Source},
    lists::{watch_lists, ListState},
    rpc::{self, RpcError},
    thread_actions::{offers_method, on_core_runtime},
    usage::now_ms,
    AppError, MobileActionFailure, MobileBotView, MobileTalkUsage, MobileThreadStart,
    MobileThreadStartResult, MobileUsageLimit,
};
use crate::{pairing::runtime, CallFailureKind, ComputerStatusKind, MobileSessions, PairingError};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{mpsc, watch, Notify},
    task::JoinHandle,
    time::{self, Instant},
};

/// A computer's saved copy is written at most this often while its lists change.
const SAVE_EVERY: Duration = Duration::from_secs(10);
/// Changes arriving together are merged once.
const SETTLE: Duration = Duration::from_millis(40);
/// Bots read per computer for the Usage tab.
const USAGE_BOTS: usize = 6;

struct Shared {
    recents: Mutex<Recents>,
    poke: Notify,
    usage: Mutex<Option<MobileUsageView>>,
}

#[derive(uniffi::Object)]
pub struct MobileHome {
    sessions: Arc<MobileSessions>,
    root: PathBuf,
    updates: watch::Receiver<MobileHomeView>,
    shared: Arc<Shared>,
    task: JoinHandle<()>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MobileUsageReading {
    pub computer: String,
    pub computer_name: String,
    /// The bot whose chat told it.
    pub bot: String,
    pub usage: MobileTalkUsage,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MobileUsageProvider {
    pub provider: String,
    /// Desktop's name for it ("Claude", "Codex").
    pub name: String,
    /// The limit with the least left across computers: the one to watch.
    pub tightest: Option<MobileUsageLimit>,
    /// One per computer, newest reading first.
    pub readings: Vec<MobileUsageReading>,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct MobileUsageView {
    /// Tightest first.
    pub providers: Vec<MobileUsageProvider>,
    /// Connected computers that told nothing (no bots shared, or an older computer).
    pub silent: Vec<String>,
    /// When the phone asked, Unix milliseconds.
    pub read_at: i64,
}

#[uniffi::export]
impl MobileHome {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>) -> Result<Arc<Self>, PairingError> {
        let root = home_cache::root(&sessions.identity.sandbox);
        let recents = home_cache::load_recents(&root);
        let mut sources = BTreeMap::new();
        for computer in sessions.statuses().computers {
            let mut source = Source {
                id: computer.identity.clone(),
                name: computer.name.clone(),
                kind: Some(computer.kind),
                ..Source::default()
            };
            saved(&root, &mut source);
            sources.insert(computer.identity, source);
        }
        let first = MobileHomeView {
            revision: 1,
            ..merge(&sources.values().cloned().collect::<Vec<_>>(), &recents)
        };
        let (send, updates) = watch::channel(first);
        let shared = Arc::new(Shared {
            recents: Mutex::new(recents),
            poke: Notify::new(),
            usage: Mutex::new(None),
        });
        let task = runtime()?.spawn(run(
            sessions.clone(),
            root.clone(),
            sources,
            send,
            shared.clone(),
        ));
        Ok(Arc::new(Self {
            sessions,
            root,
            updates,
            shared,
            task,
        }))
    }

    pub fn current(&self) -> MobileHomeView {
        self.updates.borrow().clone()
    }

    pub async fn next(&self, after: u64) -> MobileHomeView {
        let mut updates = self.updates.clone();
        let _ = updates.wait_for(|view| view.revision > after).await;
        let view = updates.borrow().clone();
        view
    }

    /// Pull to refresh: computers that are not connected are tried again now.
    pub fn refresh(&self) {
        self.sessions.retry_offline();
        self.shared.poke.notify_one();
    }

    pub fn stop(&self) {
        self.task.abort();
    }

    /// Starts a thread on `computer`, in its project `project_id` or in none, and remembers the
    /// choice for the next one.
    pub async fn start_thread(
        &self,
        computer: String,
        project_id: Option<String>,
    ) -> MobileThreadStartResult {
        let key = project_id.as_ref().and_then(|id| {
            self.updates.borrow().projects.iter().find_map(|project| {
                project
                    .places
                    .iter()
                    .any(|place| {
                        place.computer == computer && place.project_id.as_ref() == Some(id)
                    })
                    .then(|| project.key.clone())
            })
        });
        let result = MobileThreadStart::new(self.sessions.clone(), computer.clone())
            .create(project_id)
            .await;
        if result.thread.is_some() {
            let recents = {
                let mut recents = self.shared.recents.lock().unwrap();
                recents.used(&computer, key.as_deref());
                recents.clone()
            };
            let _ = home_cache::save_recents(&self.root, &recents);
            self.shared.poke.notify_one();
        }
        result
    }

    pub async fn set_pinned(
        &self,
        computer: String,
        thread: String,
        pinned: bool,
    ) -> Option<MobileActionFailure> {
        let args = json!({"threadId":thread,"pinned":pinned});
        self.write(&computer, "routed.threads.pin", 1, args).await
    }

    /// Archives or brings back a thread. A working thread is refused (`thread_busy`) unless `force`.
    pub async fn set_archived(
        &self,
        computer: String,
        thread: String,
        archived: bool,
        force: bool,
    ) -> Option<MobileActionFailure> {
        let mut args = json!({"threadId":thread,"archived":archived});
        if force {
            args["force"] = json!(true);
        }
        // Desktop added `force` in version 3 of the method.
        let version = if force { 3 } else { 1 };
        self.write(&computer, "routed.threads.archive", version, args)
            .await
    }

    /// The person saw this thread: desktop clears its unread "Done".
    pub async fn mark_seen(&self, computer: String, thread: String) -> Option<MobileActionFailure> {
        routed(
            &self.sessions,
            &computer,
            "routed.threads.markSeen",
            1,
            json!({"threadId":thread}),
            None,
        )
        .await
        .err()
        .map(Into::into)
    }

    /// A bot's own `face.png` (a custom picture), when the home lists that bot.
    pub async fn face(&self, computer: String, bot: String) -> Option<Vec<u8>> {
        let known = self
            .updates
            .borrow()
            .bots
            .iter()
            .any(|row| row.computer == computer && row.bot.id == bot);
        if !known {
            return None;
        }
        let sessions = self.sessions.clone();
        runtime()
            .ok()?
            .spawn(async move {
                sessions
                    .call_app_for(
                        &computer,
                        false,
                        Duration::from_secs(15),
                        |app| async move { Ok(bots::read_face(&app, &bot).await) },
                    )
                    .await
                    .ok()
                    .flatten()
            })
            .await
            .ok()
            .flatten()
    }

    /// The last usage read, at once.
    pub fn saved_usage(&self) -> Option<MobileUsageView> {
        self.shared.usage.lock().unwrap().clone()
    }

    /// Reads provider usage from the bots each connected computer shares with this phone: the
    /// only usage a computer tells a phone today (docs/phone-home.md).
    pub async fn usage(&self) -> MobileUsageView {
        let view = self.current();
        let sessions = self.sessions.clone();
        let read = async move {
            let mut reads = tokio::task::JoinSet::new();
            let mut asked = HashSet::new();
            for computer in &view.computers {
                if computer.kind != ComputerStatusKind::Online {
                    continue;
                }
                asked.insert(computer.id.clone());
                for bot in view
                    .bots
                    .iter()
                    .filter(|bot| bot.computer == computer.id)
                    .take(USAGE_BOTS)
                {
                    let (sessions, id, name, bot_id, bot_name) = (
                        sessions.clone(),
                        computer.id.clone(),
                        computer.name.clone(),
                        bot.bot.id.clone(),
                        bot.bot.name.clone(),
                    );
                    reads.spawn(async move {
                        let usage = read_bot_usage(sessions, id.clone(), bot_id).await;
                        usage.map(|usage| MobileUsageReading {
                            computer: id,
                            computer_name: name,
                            bot: bot_name,
                            usage,
                        })
                    });
                }
            }
            let mut readings = Vec::new();
            while let Some(result) = reads.join_next().await {
                if let Ok(Some(reading)) = result {
                    readings.push(reading);
                }
            }
            let names: HashMap<_, _> = view
                .computers
                .iter()
                .map(|computer| (computer.id.clone(), computer.name.clone()))
                .collect();
            usage_view(readings, asked, &names, now_ms())
        };
        let fresh = match runtime() {
            Ok(runtime) => runtime.spawn(read).await.unwrap_or_default(),
            Err(_) => MobileUsageView::default(),
        };
        // Keep what offline computers told before.
        let merged = {
            let mut saved = self.shared.usage.lock().unwrap();
            let merged = keep_offline(saved.as_ref(), fresh, &self.current());
            *saved = Some(merged.clone());
            merged
        };
        merged
    }
}

impl Drop for MobileHome {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl MobileHome {
    async fn write(
        &self,
        computer: &str,
        method: &'static str,
        version: u64,
        args: Value,
    ) -> Option<MobileActionFailure> {
        let id = match rpc::request_id() {
            Ok(id) => id,
            Err(error) => return Some(error.into()),
        };
        let result = routed(&self.sessions, computer, method, version, args, Some(id)).await;
        self.shared.poke.notify_one();
        result.err().map(Into::into)
    }
}

/// One routed call on the computer's own connection. A write carries its request id and goes
/// out at most once; a lost answer reads "may have happened".
async fn routed(
    sessions: &MobileSessions,
    computer: &str,
    method: &'static str,
    version: u64,
    args: Value,
    id: Option<String>,
) -> Result<Value, RpcError> {
    let write = id.is_some();
    on_core_runtime(sessions.call_app(computer, write, |app| async move {
        let info = match app.info().await {
            Ok(info) => info,
            Err(RpcError::App(AppError::Net(error))) => return Err(error),
            Err(error) => return Ok(Err(error)),
        };
        if !offers_method(info, method, version) {
            return Ok(Err(rpc::call_failure(CallFailureKind::UpdateNeeded)));
        }
        match rpc::routed_call(&app.transport, method, args, id.as_deref()).await {
            Err(RpcError::App(AppError::Net(error))) => Err(error),
            Err(RpcError::App(AppError::Protocol)) if write => {
                Ok(Err(rpc::call_failure(CallFailureKind::MayHaveHappened)))
            }
            result => Ok(result),
        }
    }))
    .await?
    .map_err(|failure| rpc::call_failure(failure.kind))?
}

/// Reads one bot's chat stream until its first view, for the provider usage its row carries.
async fn read_bot_usage(
    sessions: Arc<MobileSessions>,
    computer: String,
    bot: String,
) -> Option<MobileTalkUsage> {
    let (send, mut updates) = watch::channel(MobileBotView::default());
    let (stop, stopped) = watch::channel(false);
    let task = tokio::spawn(bots::run(
        sessions,
        computer,
        Some(bot),
        send,
        stopped,
        None,
    ));
    let view = time::timeout(
        Duration::from_secs(12),
        updates.wait_for(|view| view.loaded || view.failure.is_some()),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .map(|view| view.clone());
    let _ = stop.send(true);
    task.abort();
    view?.bots.into_iter().next()?.usage
}

fn provider_name(id: &str) -> String {
    match id {
        "claude" | "claude-subscription" => "Claude".into(),
        "codex" => "Codex".into(),
        "anthropic" => "Anthropic".into(),
        "openai" => "OpenAI".into(),
        "openai-codex" => "ChatGPT".into(),
        "antigravity" => "Antigravity".into(),
        "gemini" | "google" => "Gemini".into(),
        other => {
            let mut chars = other.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        }
    }
}

pub(crate) fn usage_view(
    readings: Vec<MobileUsageReading>,
    asked: HashSet<String>,
    names: &HashMap<String, String>,
    now: i64,
) -> MobileUsageView {
    let mut told = HashSet::new();
    let mut by_provider: BTreeMap<String, Vec<MobileUsageReading>> = BTreeMap::new();
    for reading in readings {
        if reading.usage.state == "no_model" {
            continue;
        }
        let Some(provider) = reading.usage.provider.clone() else {
            continue;
        };
        told.insert(reading.computer.clone());
        let readings = by_provider.entry(provider).or_default();
        // One reading per computer: bots on the same provider there read the same numbers.
        match readings
            .iter_mut()
            .find(|known| known.computer == reading.computer)
        {
            Some(known)
                if known.usage.read_at < reading.usage.read_at
                    || (known.usage.limits.is_empty() && !reading.usage.limits.is_empty()) =>
            {
                *known = reading
            }
            Some(_) => {}
            None => readings.push(reading),
        }
    }
    let mut providers: Vec<MobileUsageProvider> = by_provider
        .into_iter()
        .map(|(provider, mut readings)| {
            readings.sort_by_key(|reading| std::cmp::Reverse(reading.usage.read_at));
            let tightest = readings
                .iter()
                .flat_map(|reading| reading.usage.limits.iter())
                .min_by(|a, b| a.left.total_cmp(&b.left))
                .cloned();
            MobileUsageProvider {
                name: provider_name(&provider),
                provider,
                tightest,
                readings,
            }
        })
        .collect();
    providers.sort_by(|a, b| {
        let left = |p: &MobileUsageProvider| p.tightest.as_ref().map_or(f64::MAX, |l| l.left);
        left(a)
            .total_cmp(&left(b))
            .then_with(|| a.name.cmp(&b.name))
    });
    let mut silent: Vec<String> = asked
        .into_iter()
        .filter(|computer| !told.contains(computer))
        .filter_map(|computer| names.get(&computer).cloned())
        .collect();
    silent.sort();
    MobileUsageView {
        providers,
        silent,
        read_at: now,
    }
}

/// Readings from computers that are not connected now stay until they can be read again.
fn keep_offline(
    before: Option<&MobileUsageView>,
    mut fresh: MobileUsageView,
    home: &MobileHomeView,
) -> MobileUsageView {
    let Some(before) = before else {
        return fresh;
    };
    let online: HashSet<_> = home
        .computers
        .iter()
        .filter(|computer| computer.kind == ComputerStatusKind::Online)
        .map(|computer| computer.id.as_str())
        .collect();
    let mut kept = Vec::new();
    for provider in &before.providers {
        for reading in &provider.readings {
            if !online.contains(reading.computer.as_str())
                && home.computers.iter().any(|c| c.id == reading.computer)
            {
                kept.push(reading.clone());
            }
        }
    }
    if kept.is_empty() {
        return fresh;
    }
    let mut all: Vec<MobileUsageReading> = fresh
        .providers
        .drain(..)
        .flat_map(|provider| provider.readings)
        .collect();
    all.extend(kept);
    let names = home
        .computers
        .iter()
        .map(|computer| (computer.id.clone(), computer.name.clone()))
        .collect();
    let silent: HashSet<String> = home
        .computers
        .iter()
        .filter(|computer| fresh.silent.contains(&computer.name))
        .map(|computer| computer.id.clone())
        .collect();
    usage_view(all, silent, &names, fresh.read_at)
}

/// Fills a source from its saved copy.
fn saved(root: &std::path::Path, source: &mut Source) {
    if let Some((listed, bots, at)) = home_cache::load(root, &source.id) {
        source.listed = Arc::new(listed);
        source.bots = bots;
        source.saved_at = Some(at);
    }
}

struct Watched {
    lists: watch::Receiver<ListState>,
    bots: watch::Receiver<MobileBotView>,
    tasks: [JoinHandle<()>; 3],
    stop_bots: watch::Sender<bool>,
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = self.stop_bots.send(true);
        for task in &self.tasks {
            task.abort();
        }
    }
}

fn watch_computer(
    sessions: &Arc<MobileSessions>,
    computer: &str,
    dirty: &mpsc::UnboundedSender<String>,
) -> Watched {
    let (lists_send, lists) = watch::channel(ListState::default());
    let (bots_send, bots) = watch::channel(MobileBotView::default());
    let (stop_bots, stopped) = watch::channel(false);
    let lists_task = tokio::spawn(watch_lists(
        sessions.clone(),
        computer.to_owned(),
        lists_send,
    ));
    let bots_task = tokio::spawn(bots::run(
        sessions.clone(),
        computer.to_owned(),
        None,
        bots_send,
        stopped,
        None,
    ));
    let (mut lists_changes, mut bots_changes) = (lists.clone(), bots.clone());
    let (dirty, id) = (dirty.clone(), computer.to_owned());
    let forward = tokio::spawn(async move {
        loop {
            let changed = tokio::select! {
                changed = lists_changes.changed() => changed,
                changed = bots_changes.changed() => changed,
            };
            if changed.is_err() || dirty.send(id.clone()).is_err() {
                return;
            }
        }
    });
    Watched {
        lists,
        bots,
        tasks: [lists_task, bots_task, forward],
        stop_bots,
    }
}

/// Takes what a computer's watches say now. Returns whether there is something new to save.
fn take(source: &mut Source, watched: &Watched) -> bool {
    let mut fresh = false;
    let lists = watched.lists.borrow().clone();
    if lists.revision > 0 {
        if lists.loaded && lists.failure.is_none() {
            if !source.live || !Arc::ptr_eq(&source.listed, &lists.listed) {
                source.listed = lists.listed;
                source.live = true;
                source.saved_at = None;
                fresh = true;
            }
            source.failure = None;
            source.reason = None;
        } else if let Some(failure) = lists.failure {
            source.failure = Some(failure);
            source.reason = lists.reason;
        }
    }
    let bots = watched.bots.borrow().clone();
    if bots.revision > 0 {
        match bots.failure {
            None if bots.loaded => {
                fresh |= !source.bots_live || source.bots_changed(&bots.bots);
                source.bots = bots.bots;
                source.bots_live = true;
                source.bots_reason = bots.reason;
            }
            None => {}
            Some(
                CallFailureKind::Connecting
                | CallFailureKind::Offline
                | CallFailureKind::UpdateNeeded,
            ) => {}
            Some(CallFailureKind::AccessDenied) => {
                fresh |= !source.bots.is_empty();
                source.bots.clear();
                source.bots_live = true;
                source.bots_reason = bots.reason;
            }
            Some(_) => source.bots_live = true,
        }
    }
    fresh
}

impl Source {
    fn bots_changed(&self, bots: &[super::MobileBotRow]) -> bool {
        self.bots != bots
    }
}

async fn run(
    sessions: Arc<MobileSessions>,
    root: PathBuf,
    mut sources: BTreeMap<String, Source>,
    send: watch::Sender<MobileHomeView>,
    shared: Arc<Shared>,
) {
    let mut statuses = sessions.status_receiver();
    let (dirty, mut changes) = mpsc::unbounded_channel::<String>();
    let mut watched: HashMap<String, Watched> = HashMap::new();
    let mut unsaved: HashSet<String> = HashSet::new();
    let mut last_save: HashMap<String, Instant> = HashMap::new();
    loop {
        let paired = statuses.borrow_and_update().computers.clone();
        sources.retain(|id, _| {
            let kept = paired.iter().any(|computer| &computer.identity == id);
            if !kept {
                // Forgotten: what the home remembers of it goes too (the file is cleaned by Forget).
                shared.recents.lock().unwrap().forget(id);
            }
            kept
        });
        watched.retain(|id, _| sources.contains_key(id));
        unsaved.retain(|id| sources.contains_key(id));
        for computer in &paired {
            let source = sources.entry(computer.identity.clone()).or_insert_with(|| {
                let mut source = Source {
                    id: computer.identity.clone(),
                    ..Source::default()
                };
                saved(&root, &mut source);
                source
            });
            source.name = computer.name.clone();
            source.kind = Some(computer.kind);
            watched
                .entry(computer.identity.clone())
                .or_insert_with(|| watch_computer(&sessions, &computer.identity, &dirty));
        }
        while changes.try_recv().is_ok() {}
        for (id, watch) in &watched {
            if let Some(source) = sources.get_mut(id) {
                if take(source, watch) {
                    unsaved.insert(id.clone());
                }
            }
        }
        let recents = shared.recents.lock().unwrap().clone();
        let view = merge(&sources.values().cloned().collect::<Vec<_>>(), &recents);
        send.send_if_modified(|current| {
            let revision = current.revision;
            let unchanged = MobileHomeView {
                revision,
                ..view.clone()
            } == *current;
            if !unchanged {
                *current = MobileHomeView {
                    revision: revision + 1,
                    ..view
                };
            }
            !unchanged
        });

        let now = Instant::now();
        let mut next_save: Option<Instant> = None;
        for id in unsaved.clone() {
            let due = last_save.get(&id).map_or(now, |at| *at + SAVE_EVERY);
            if due > now {
                next_save = Some(next_save.map_or(due, |next| next.min(due)));
                continue;
            }
            if let Some(source) = sources.get(&id) {
                let (root, listed, bots) =
                    (root.clone(), source.listed.clone(), source.bots.clone());
                let computer = id.clone();
                tokio::task::spawn_blocking(move || {
                    let _ = home_cache::save(&root, &computer, &listed, &bots, now_ms());
                });
            }
            unsaved.remove(&id);
            last_save.insert(id, now);
        }

        tokio::select! {
            changed = statuses.changed() => if changed.is_err() { return },
            change = changes.recv() => {
                if change.is_none() { return }
                time::sleep(SETTLE).await;
            }
            _ = shared.poke.notified() => {}
            _ = time::sleep_until(next_save.unwrap_or(now)), if next_save.is_some() => {}
        }
    }
}

fn status_word(word: &str) -> ComputerStatusKind {
    match word {
        "online" => ComputerStatusKind::Online,
        "connecting" => ComputerStatusKind::Connecting,
        "access_denied" => ComputerStatusKind::AccessDenied,
        "update_needed" => ComputerStatusKind::UpdateNeeded,
        _ => ComputerStatusKind::Offline,
    }
}

/// Demo mode and tests: the home merged from fixture computers given in desktop's own record
/// shapes (`lists` as a `mousse.lists` snapshot, `bots` as bot feed rows), through the same
/// projection and merge as live lists. `live: false` with `savedAt` shows a saved copy.
#[uniffi::export]
pub fn mobile_home_preview(fixture: String) -> MobileHomeView {
    let Ok(fixture) = serde_json::from_str::<Value>(&fixture) else {
        return MobileHomeView::default();
    };
    let sources: Vec<Source> = fixture["computers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|computer| {
            let lists = &computer["lists"];
            let listed = super::lists::listed(
                &lists["projects"],
                &lists["threads"],
                &lists["status"],
                &lists["chats"],
            )
            .ok()?;
            let live = computer["live"].as_bool().unwrap_or(true);
            Some(Source {
                id: computer["id"].as_str()?.to_owned(),
                name: computer["name"].as_str()?.to_owned(),
                kind: Some(status_word(computer["status"].as_str().unwrap_or("online"))),
                listed: Arc::new(listed),
                live,
                saved_at: super::lists::unix_ms(&computer["savedAt"]),
                failure: None,
                reason: None,
                bots: computer["bots"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|bot| bots::row(bot).ok())
                    .collect(),
                bots_live: live,
                bots_reason: computer["botsReason"].as_str().map(str::to_owned),
            })
        })
        .collect();
    let recents = serde_json::from_value(fixture["recents"].clone()).unwrap_or_default();
    MobileHomeView {
        revision: 1,
        ..merge(&sources, &recents)
    }
}

/// Demo mode and tests: the Usage view from fixture readings, each `usage` in desktop's
/// `talk.usage` shape.
#[uniffi::export]
pub fn mobile_usage_preview(fixture: String) -> MobileUsageView {
    let Ok(fixture) = serde_json::from_str::<Value>(&fixture) else {
        return MobileUsageView::default();
    };
    let names: HashMap<String, String> = fixture["computers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| Some((c["id"].as_str()?.to_owned(), c["name"].as_str()?.to_owned())))
        .collect();
    let readings = fixture["readings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|reading| {
            let computer = reading["computer"].as_str()?.to_owned();
            Some(MobileUsageReading {
                computer_name: names.get(&computer).cloned().unwrap_or_default(),
                computer,
                bot: reading["bot"].as_str().unwrap_or_default().to_owned(),
                usage: super::usage::talk_usage(&reading["usage"])?,
            })
        })
        .collect();
    usage_view(readings, names.keys().cloned().collect(), &names, now_ms())
}
