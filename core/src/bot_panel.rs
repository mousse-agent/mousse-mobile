//! A bot's panel on the phone (docs/phone-bot-panel.md): what it does now, from the bot row its chat stream already
//! carries (`BotSummary.work`, `threads`, `tasks`, `watchers`, `chainHold`, `talk`); and, read when the panel opens,
//! its setup (`bots.get`, `bots.model.get`), a thread's children (`routed.subagents.list`), and the two changes a
//! phone may make here: Pause or Resume (Full) and Stop one piece of work (Use).

use super::{
    rpc::{self, RpcError},
    thread::limited,
    thread_actions::on_core_runtime,
    MobileActionFailure,
};
use crate::{CallFailureKind, MobileSessions};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

const MAX_ROWS: usize = 60;
const MAX_CHILDREN: usize = 100;
const TITLE: usize = 256;
const LINE: usize = 512;

/// How a row stands, as desktop tints its work list (`launchedLook`, `botChatShape.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MobileWorkTone {
    Working,
    Waiting,
    Idle,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotSubagent {
    pub title: String,
    pub model: Option<String>,
}

/// One piece of work beside the chat (`BotWorkItem`).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotWork {
    pub id: String,
    pub title: String,
    pub label: String,
    pub tone: MobileWorkTone,
    /// Why it is held, in a line (a held action's first line).
    pub detail: Option<String>,
    pub started_at: Option<String>,
    pub scheduled: bool,
    /// The model asked for this work alone, when it is not the bot's usual one.
    pub model: Option<String>,
    pub subagents: Vec<MobileBotSubagent>,
}

/// A thread the bot started (`BotLaunchedThread`).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotThread {
    pub id: String,
    pub title: String,
    pub project: Option<String>,
    pub label: String,
    pub tone: MobileWorkTone,
    /// Still going (working, or waiting on the owner): listed before the recent ones.
    pub going: bool,
    pub started_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotTask {
    pub id: String,
    pub text: String,
    pub done: bool,
    pub active: bool,
    pub note: Option<String>,
}

/// A background command it runs now (`watch_start`).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotWatcher {
    pub id: String,
    pub title: String,
    pub started_at: Option<String>,
    pub until: Option<String>,
    pub last_line: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileUsageBar {
    pub label: String,
    /// Percent left, 0 to 100.
    pub left: u8,
    pub resets_at: Option<String>,
}

/// The usage of the provider the bot talks on (`BotTalkUsage`): shares left, never amounts.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotUsage {
    /// `shown`, `reading`, `no_info`, `read_failed` or `no_model`.
    pub state: String,
    pub provider: Option<String>,
    pub bars: Vec<MobileUsageBar>,
    /// Percent left of a key's spend budget.
    pub budget_left: Option<u8>,
    pub read_at: Option<String>,
}

/// What the bot's row says it does now. Live: it changes with the chat stream.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotLive {
    /// Desktop's line under its name ("Working…", "Managing 2 threads", "Paused").
    pub line: Option<String>,
    /// Its live step uses the browser now.
    pub browsing: bool,
    /// An ask or question waits on the owner.
    pub needs_you: bool,
    pub error: Option<String>,
    /// Messages to other bots held for the owner ("Bots paused · 2 waiting").
    pub held: Option<String>,
    pub work: Vec<MobileBotWork>,
    pub threads: Vec<MobileBotThread>,
    pub tasks: Vec<MobileBotTask>,
    pub watchers: Vec<MobileBotWatcher>,
    /// Absent from a computer too old to tell.
    pub usage: Option<MobileBotUsage>,
    pub created_at: Option<String>,
}

/// The bot row of its chat stream, as the panel shows it.
pub(super) fn live(bot: &Value) -> MobileBotLive {
    let rows = |key: &str| bot[key].as_array().into_iter().flatten().take(MAX_ROWS);
    MobileBotLive {
        line: text(&bot["stateText"], LINE),
        browsing: bot["activity"]["text"]
            .as_str()
            .is_some_and(|chip| chip.contains("browser")),
        needs_you: bot["needsOwner"] == true,
        error: text(&bot["error"]["message"], LINE).or_else(|| text(&bot["error"]["text"], LINE)),
        held: held(&bot["chainHold"]),
        work: rows("work").filter_map(work).collect(),
        threads: rows("threads").filter_map(launched).collect(),
        tasks: rows("tasks").filter_map(task).collect(),
        watchers: rows("watchers").filter_map(watcher).collect(),
        usage: usage(&bot["talk"]["usage"]),
        created_at: text(&bot["createdAt"], 64),
    }
}

/// The live chip of a `bots.activity` record: whether it uses the browser.
pub(super) fn browsing(chip: &Value) -> bool {
    chip["text"]
        .as_str()
        .is_some_and(|text| text.contains("browser"))
}

fn text(value: &Value, max: usize) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| limited(text, max))
}

fn id(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|id| (1..=256).contains(&id.len()))
        .map(str::to_owned)
}

fn held(hold: &Value) -> Option<String> {
    let held = hold["held"].as_u64().filter(|held| *held > 0)?;
    Some(format!("Bots paused · {held} waiting"))
}

fn work(row: &Value) -> Option<MobileBotWork> {
    let (label, tone) = match row["status"].as_str()? {
        "running" => ("Working", MobileWorkTone::Working),
        "queued" => ("Queued", MobileWorkTone::Working),
        "waiting_for_internet" => ("Waiting for internet", MobileWorkTone::Waiting),
        "paused" if row["waitsFor"] == "answer" => ("Waiting on you", MobileWorkTone::Waiting),
        "paused" if row["wait"].is_object() => ("Waiting", MobileWorkTone::Idle),
        "paused" => ("Held", MobileWorkTone::Waiting),
        _ => ("Working", MobileWorkTone::Working),
    };
    Some(MobileBotWork {
        id: id(&row["id"])?,
        title: text(&row["title"], TITLE).unwrap_or_else(|| "Work".into()),
        label: label.into(),
        tone,
        detail: text(&row["detail"], LINE),
        started_at: text(&row["startedAt"], 64),
        scheduled: row["scheduled"] == true,
        model: text(&row["model"]["name"], TITLE),
        subagents: row["subagents"]
            .as_array()
            .into_iter()
            .flatten()
            .take(20)
            .filter_map(|agent| {
                Some(MobileBotSubagent {
                    title: text(&agent["title"], TITLE)?,
                    model: text(&agent["model"], TITLE),
                })
            })
            .collect(),
    })
}

/// Desktop's words and tint for a thread the bot started (`launchedLook`).
fn launched_look(status: &str) -> (&'static str, MobileWorkTone, bool) {
    use MobileWorkTone::*;
    match status {
        "needs_input" | "on_hold" => ("Waiting on you", Waiting, true),
        "queued" => ("Queued", Working, true),
        "paused" => ("Held", Working, true),
        "subagents" => ("Waiting on subagents", Working, true),
        "idle" => ("Idle", Idle, false),
        "done" => ("Done", Done, false),
        "failed" => ("Failed", Failed, false),
        "stopped" => ("Stopped", Failed, false),
        _ => ("Working", Working, true),
    }
}

fn launched(row: &Value) -> Option<MobileBotThread> {
    let (label, tone, going) = launched_look(row["status"].as_str()?);
    Some(MobileBotThread {
        id: id(&row["threadId"])?,
        title: text(&row["title"], TITLE).unwrap_or_else(|| "Thread".into()),
        project: text(&row["project"], TITLE),
        label: label.into(),
        tone,
        going,
        started_at: text(&row["startedAt"], 64),
        updated_at: text(&row["updatedAt"], 64),
    })
}

fn task(row: &Value) -> Option<MobileBotTask> {
    let status = row["status"].as_str().unwrap_or_default();
    Some(MobileBotTask {
        id: id(&row["id"])?,
        text: text(&row["text"], LINE)?,
        done: matches!(status, "completed" | "done"),
        active: status == "in_progress",
        note: text(&row["note"], LINE),
    })
}

fn watcher(row: &Value) -> Option<MobileBotWatcher> {
    Some(MobileBotWatcher {
        id: id(&row["id"])?,
        title: text(&row["title"], TITLE)
            .or_else(|| text(&row["command"], TITLE))
            .unwrap_or_else(|| "Background command".into()),
        started_at: text(&row["startedAt"], 64),
        until: text(&row["until"], 64),
        last_line: text(&row["lastLine"], LINE),
    })
}

fn percent(value: &Value) -> Option<u8> {
    value
        .as_f64()
        .filter(|share| share.is_finite())
        .map(|share| share.round().clamp(0.0, 100.0) as u8)
}

fn usage(value: &Value) -> Option<MobileBotUsage> {
    let state = value["state"].as_str().filter(|state| {
        matches!(
            *state,
            "shown" | "reading" | "no_info" | "read_failed" | "no_model"
        )
    })?;
    Some(MobileBotUsage {
        state: state.into(),
        provider: text(&value["provider"], 128),
        bars: value["limits"]
            .as_array()
            .into_iter()
            .flatten()
            .take(8)
            .filter_map(|limit| {
                Some(MobileUsageBar {
                    label: text(&limit["label"], 48)?,
                    left: percent(&limit["left"])?,
                    resets_at: text(&limit["resetsAt"], 64),
                })
            })
            .collect(),
        budget_left: percent(&value["budgetLeft"]),
        read_at: text(&value["readAt"], 64),
    })
}

// ------------------------------------------------------------------ read when the panel opens

/// One thing the bot may use (About → Can use).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotPermission {
    pub id: String,
    pub title: String,
    pub note: Option<String>,
    /// On or off; absent from an older computer, which can't switch them.
    pub enabled: Option<bool>,
    /// "Gone from Mousse", "Switched off", "Changed".
    pub mark: Option<String>,
    /// Shown inset under another row (one MCP server under MCP).
    pub inset: bool,
    pub asks_first: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotSchedule {
    pub id: String,
    pub name: Option<String>,
    /// "every weekday · 09:00".
    pub label: String,
    pub does: Option<String>,
    pub next_at: Option<String>,
    pub last_at: Option<String>,
    pub last_outcome: Option<String>,
    pub paused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotReminder {
    pub id: String,
    pub text: String,
    pub due_at: Option<String>,
    /// A wake: it carries on by itself at its time, or once this happens.
    pub wake: Option<String>,
    pub work: bool,
}

/// One of the bot's model rows (Talk, Light, Medium, Hard).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotModelRow {
    pub level: String,
    /// The model by its name in the picker, or none when the row runs on another one's pick.
    pub model: Option<String>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotDetails {
    pub loaded: bool,
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
    /// This device is at Full for bots there: it sees the models and may pause.
    pub full: bool,
    pub permissions: Vec<MobileBotPermission>,
    pub full_trust: Option<bool>,
    pub schedules: Vec<MobileBotSchedule>,
    pub reminders: Vec<MobileBotReminder>,
    /// Tokens its latest chat request carried, of the model's window.
    pub context_used: Option<u64>,
    pub context_window: Option<u64>,
    /// A week of chat turns: how many, and tokens in and out per turn.
    pub week_turns: Option<u64>,
    pub week_input_per_turn: Option<u64>,
    pub week_output_per_turn: Option<u64>,
    /// Empty below Full, or from a computer that can't say.
    pub models: Vec<MobileBotModelRow>,
    pub images_today: Option<u32>,
    pub images_per_day: Option<u32>,
}

pub(super) fn details(detail: &Value, models: Option<&Value>, full: bool) -> MobileBotDetails {
    let rows = |key: &str| detail[key].as_array().into_iter().flatten().take(MAX_ROWS);
    let count = |value: &Value| {
        value
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map(|n| n.round() as u64)
    };
    MobileBotDetails {
        loaded: true,
        full,
        permissions: rows("permissions")
            .filter_map(|row| {
                Some(MobileBotPermission {
                    id: id(&row["id"])?,
                    title: text(&row["title"], TITLE)?,
                    note: text(&row["note"], LINE),
                    enabled: row["enabled"].as_bool(),
                    mark: text(&row["mark"], 64)
                        .or_else(|| (row["gone"] == true).then(|| "Gone from Mousse".into())),
                    inset: row["under"].is_string(),
                    asks_first: row["asksFirst"] == true,
                })
            })
            .collect(),
        full_trust: detail["fullTrust"].as_bool(),
        schedules: rows("runs")
            .filter_map(|row| {
                Some(MobileBotSchedule {
                    id: id(&row["id"])?,
                    name: text(&row["name"], TITLE),
                    label: text(&row["label"], TITLE)?,
                    does: text(&row["does"], LINE),
                    next_at: text(&row["nextAt"], 64),
                    last_at: text(&row["lastAt"], 64),
                    last_outcome: text(&row["lastOutcome"], 16),
                    paused: row["paused"] == true,
                })
            })
            .collect(),
        reminders: rows("reminders")
            .filter_map(|row| {
                Some(MobileBotReminder {
                    id: id(&row["id"])?,
                    text: text(&row["text"], LINE).unwrap_or_default(),
                    due_at: text(&row["dueAt"], 64),
                    wake: text(&row["wake"], LINE),
                    work: row["work"] == true,
                })
            })
            .collect(),
        context_used: count(&detail["context"]["used"]),
        context_window: count(&detail["context"]["window"]).filter(|window| *window > 0),
        week_turns: count(&detail["usage"]["turns"]),
        week_input_per_turn: count(&detail["usage"]["inputPerTurn"]),
        week_output_per_turn: count(&detail["usage"]["outputPerTurn"]),
        models: models.map(model_rows).unwrap_or_default(),
        images_today: models
            .and_then(|m| count(&m["images"]["today"]))
            .map(|n| n.min(u32::MAX as u64) as u32),
        images_per_day: models
            .and_then(|m| count(&m["images"]["perDay"]))
            .map(|n| n.min(u32::MAX as u64) as u32),
        ..MobileBotDetails::default()
    }
}

/// The rows as Runs on shows them, each model by the picker's own name for it.
fn model_rows(answer: &Value) -> Vec<MobileBotModelRow> {
    let providers = answer["providers"].as_array();
    let named = |pick: &Value| -> Option<(String, Option<String>)> {
        let model = pick["model"].as_str()?;
        let provider = providers.into_iter().flatten().find(|provider| {
            pick["instanceId"]
                .as_str()
                .is_none_or(|id| provider["instanceId"] == id)
                && provider["models"]
                    .as_array()
                    .is_some_and(|models| models.iter().any(|row| row["id"] == model))
        });
        let label = provider
            .and_then(|provider| {
                provider["models"]
                    .as_array()?
                    .iter()
                    .find(|row| row["id"] == model)?["label"]
                    .as_str()
            })
            .unwrap_or(model);
        let mut detail = provider.and_then(|provider| text(&provider["label"], TITLE));
        if let Some(effort) = text(&pick["effort"], 32) {
            detail = Some(match detail {
                Some(on) => format!("{on} · {effort}"),
                None => effort,
            });
        }
        Some((limited(label, TITLE), detail))
    };
    [
        ("talk", "Talk"),
        ("light", "Light work"),
        ("medium", "Medium work"),
        ("hard", "Hard work"),
    ]
    .into_iter()
    .filter(|(key, _)| answer["slots"].get(*key).is_some())
    .map(|(key, level)| {
        let pick = named(&answer["slots"][key]);
        MobileBotModelRow {
            level: level.into(),
            detail: match &pick {
                Some((_, detail)) => detail.clone(),
                None => Some("Same as another row".into()),
            },
            model: pick.map(|(model, _)| model),
        }
    })
    .collect()
}

/// A child of a thread (`subagents.list`).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileChildThread {
    pub id: String,
    pub title: String,
    pub label: String,
    pub tone: MobileWorkTone,
    pub model: Option<String>,
    /// The computer it runs on, when it is another one.
    pub computer: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, uniffi::Record)]
pub struct MobileChildThreads {
    pub threads: Vec<MobileChildThread>,
    pub failure: Option<MobileActionFailure>,
}

/// Desktop's words for a subagent's state (`SubagentState`, `shared/subagents.ts`).
fn child_look(state: &str) -> (&'static str, MobileWorkTone) {
    use MobileWorkTone::*;
    match state {
        "needs_input" => ("Waiting on you", Waiting),
        "queued" => ("Queued", Working),
        "starting" => ("Starting", Working),
        "working" => ("Working", Working),
        "paused" => ("Held", Working),
        "waiting" => ("Waiting on subagents", Working),
        "done" => ("Done", Done),
        "failed" => ("Failed", Failed),
        "stopped" | "interrupted" => ("Stopped", Failed),
        _ => ("Idle", Idle),
    }
}

pub(super) fn children(answer: &Value) -> Vec<MobileChildThread> {
    answer["subagents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["removed"] != true)
        .take(MAX_CHILDREN)
        .filter_map(|row| {
            let (label, tone) = child_look(row["state"].as_str().unwrap_or("idle"));
            Some(MobileChildThread {
                id: id(&row["childThreadId"])?,
                title: text(&row["title"], TITLE).unwrap_or_else(|| "Subagent".into()),
                label: label.into(),
                tone,
                model: text(&row["model"], TITLE),
                computer: text(&row["computer"]["name"], TITLE),
                updated_at: text(&row["updatedAt"], 64),
            })
        })
        .collect()
}

#[derive(uniffi::Object)]
pub struct MobileBotPanel {
    sessions: Arc<MobileSessions>,
    computer: String,
    bot: String,
    /// One change in flight at a time; a second tap while it goes is not sent.
    busy: AtomicBool,
}

#[uniffi::export]
impl MobileBotPanel {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>, computer: String, bot: String) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            computer,
            bot,
            busy: AtomicBool::new(false),
        })
    }

    /// The bot's setup and a week's usage, read now. Models only at Full.
    pub async fn details(&self) -> MobileBotDetails {
        let bot = self.bot.clone();
        let result = on_core_runtime(self.sessions.call_app(
            &self.computer,
            false,
            |app| async move {
                Ok(async {
                    let detail = rpc::bot(&app.transport, "bots.get", json!({"botId":bot})).await?;
                    let full = rpc::access_mine(&app.transport)
                        .await
                        .ok()
                        .is_some_and(|mine| mine["bots"] == "full");
                    // Below Full the computer refuses the models; the panel says Full is needed instead.
                    let models = if full {
                        rpc::bot(&app.transport, "bots.model.get", json!({"botId":bot}))
                            .await
                            .ok()
                    } else {
                        None
                    };
                    Ok::<_, RpcError>(details(&detail, models.as_ref(), full))
                }
                .await)
            },
        ))
        .await;
        match result {
            Ok(Ok(Ok(details))) => details,
            Ok(Ok(Err(error))) | Err(error) => failed(error),
            Ok(Err(failure)) => failed(rpc::call_failure(failure.kind)),
        }
    }

    /// A thread's children, one level down; each can be read the same way.
    pub async fn children(&self, thread: String) -> MobileChildThreads {
        if id(&json!(thread)).is_none() {
            return MobileChildThreads::default();
        }
        let result = on_core_runtime(self.sessions.call_app(
            &self.computer,
            false,
            |app| async move {
                Ok(rpc::routed(
                    &app.transport,
                    "routed.subagents.list",
                    json!({"threadId":thread}),
                )
                .await)
            },
        ))
        .await;
        match result {
            Ok(Ok(Ok(answer))) => MobileChildThreads {
                threads: children(&answer),
                failure: None,
            },
            Ok(Ok(Err(error))) | Err(error) => MobileChildThreads {
                threads: Vec::new(),
                failure: Some(error.into()),
            },
            Ok(Err(failure)) => MobileChildThreads {
                threads: Vec::new(),
                failure: Some(rpc::call_failure(failure.kind).into()),
            },
        }
    }

    /// Pause the bot (its schedules, wakes and watchers stop; chat still works) or resume it. Needs Full.
    pub async fn set_paused(&self, paused: bool) -> Option<MobileActionFailure> {
        let method = if paused {
            "bots.personal.pause"
        } else {
            "bots.personal.resume"
        };
        self.change(method, json!({"botId":self.bot})).await
    }

    /// Stop one piece of work. Work that already ended stops nothing.
    pub async fn stop_work(&self, work: String) -> Option<MobileActionFailure> {
        id(&json!(work))?;
        self.change("bots.work.stop", json!({"botId":self.bot,"workId":work}))
            .await
    }
}

impl MobileBotPanel {
    /// Sent once: never again on a lost reply, which reads as "may have happened".
    async fn change(&self, method: &'static str, params: Value) -> Option<MobileActionFailure> {
        if self.busy.swap(true, Ordering::AcqRel) {
            return Some(MobileActionFailure {
                kind: CallFailureKind::Busy,
                reason: "Still sending the last change.".into(),
            });
        }
        let result = on_core_runtime(self.sessions.call_app(
            &self.computer,
            true,
            |app| async move {
                match rpc::bot(&app.transport, method, params).await {
                    Err(RpcError::App(super::AppError::Net(error))) => Err(error),
                    Err(RpcError::App(super::AppError::Protocol)) => {
                        Ok(Err(rpc::call_failure(CallFailureKind::MayHaveHappened)))
                    }
                    result => Ok(result),
                }
            },
        ))
        .await;
        self.busy.store(false, Ordering::Release);
        match result {
            Ok(Ok(Ok(_))) => None,
            Ok(Ok(Err(error))) | Err(error) => Some(change_failure(error)),
            Ok(Err(failure)) => Some(rpc::call_failure(failure.kind).into()),
        }
    }
}

fn failed(error: RpcError) -> MobileBotDetails {
    MobileBotDetails {
        failure: Some(error.kind()),
        reason: error.reason().map(str::to_owned),
        ..MobileBotDetails::default()
    }
}

fn change_failure(error: RpcError) -> MobileActionFailure {
    if error.reason_code() == Some("bots_full_needed") {
        return MobileActionFailure {
            kind: CallFailureKind::AccessDenied,
            reason: "This phone needs Full access to bots on that computer (Settings, Devices)."
                .into(),
        };
    }
    error.into()
}

#[cfg(test)]
#[path = "bot_panel_tests.rs"]
mod tests;
