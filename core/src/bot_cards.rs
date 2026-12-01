//! A bot's asks, questions and held actions, as the desktop puts them on its chat
//! messages, and the phone's answer to one: at most once, and only while the card
//! the computer holds is still exactly the one on the screen.

use super::{
    rpc::{self, RpcError},
    thread::limited,
    thread_actions::{on_core_runtime, MobileActionFailure},
};
use crate::{CallFailureKind, MobileSessions};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

const TEXT: usize = 4096;
/// An actionable card is never shortened. One larger than this is answered on the computer.
const CONTENT_BYTES: usize = 16 * 1024;
/// The desktop's refusal of a Full row to a device at Use.
pub(super) const FULL_NEEDED: &str =
    "This computer lets this device use its bots, not set them up.";
const ANSWERED: &str = "This was already answered.";
const CHANGED: &str = "This changed since you saw it. Check it again before sending.";
const TOO_LARGE: &str =
    "This action is too large to review on this device. Use the computer to review and send it.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum MobileBotCardKind {
    Ask,
    Question,
    Action,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileBotChoice {
    pub id: String,
    pub label: String,
    pub detail: Option<String>,
    /// Why this choice can't be taken now. The choice is shown but not offered.
    pub unavailable: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileBotCard {
    pub kind: MobileBotCardKind,
    /// The ask, question or action ID on the computer.
    pub id: String,
    /// The chat message carrying it.
    pub seq: u64,
    /// What is being approved (an ask or a held action). Empty for a question,
    /// whose message text is the question.
    pub title: String,
    pub lines: Vec<String>,
    /// Everything a held action sends, in full.
    pub content: Option<String>,
    /// Empty once the card is settled or when this phone can't answer it.
    pub choices: Vec<MobileBotChoice>,
    /// The desktop's line for a settled card.
    pub settled: Option<String>,
    /// Why this phone can't answer, in the computer's words.
    pub blocked: Option<String>,
    /// The question also takes an answer in the bot's chat.
    pub other: bool,
    /// The held action's digest, sent back so only the action shown is approved.
    pub digest: Option<String>,
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(|text| limited(text, TEXT))
}

fn id(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 128)
        .map(str::to_owned)
}

fn choice(id: &str, label: &str) -> MobileBotChoice {
    MobileBotChoice {
        id: id.into(),
        label: label.into(),
        detail: None,
        unavailable: None,
    }
}

impl MobileBotCard {
    /// The card a bot chat message carries, if any. `None` also for a malformed one,
    /// which the chat then names as a card to open on the computer.
    pub(super) fn parse(message: &Value, bot: &str) -> Option<Self> {
        let seq = message["seq"].as_u64()?;
        if let Some(ask) = message.get("ask").filter(|v| v.is_object()) {
            return Self::ask(ask, seq, bot);
        }
        if let Some(question) = message.get("question").filter(|v| v.is_object()) {
            return Self::question(question, seq);
        }
        let action = message.get("action").filter(|v| v.is_object())?;
        Self::action(action, seq)
    }

    fn new(kind: MobileBotCardKind, id: String, seq: u64) -> Self {
        Self {
            kind,
            id,
            seq,
            title: String::new(),
            lines: Vec::new(),
            content: None,
            choices: Vec::new(),
            settled: None,
            blocked: None,
            other: false,
            digest: None,
        }
    }

    fn ask(ask: &Value, seq: u64, bot: &str) -> Option<Self> {
        let mut card = Self::new(MobileBotCardKind::Ask, id(&ask["askId"])?, seq);
        card.title = text(&ask["title"])?;
        let note = text(&ask["note"]);
        card.lines
            .extend(note.clone().or_else(|| text(&ask["tip"])));
        let details = &ask["details"];
        let items: Vec<_> = details["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !items.is_empty() {
            let summary = details["summary"].as_str().unwrap_or_default();
            card.lines
                .push(limited(&format!("{summary}: {}", items.join(", ")), TEXT));
        }
        card.lines.extend(text(&details["more"]));
        let title = &card.title;
        card.settled = match ask["status"].as_str()? {
            "open" => None,
            "allowed" => Some(match title.strip_prefix("let ") {
                Some(rest) if rest.starts_with('‘') => {
                    format!("You let {bot}’s automation {rest}")
                }
                _ => format!("You let {bot} {title}"),
            }),
            "not_now" => Some(format!("You said not now to {bot}: {title}")),
            "withdrawn" => Some(match &note {
                Some(note)
                    if title.starts_with("let ‘") && note.contains("Nothing was allowed.") =>
                {
                    note.clone()
                }
                _ => format!("{bot} no longer needs to {title}"),
            }),
            _ => return None,
        };
        if card.settled.is_none() {
            let loading =
                (ask["loading"] == true).then(|| "Its tools are still loading".to_owned());
            let allow = |id, label| MobileBotChoice {
                unavailable: loading.clone(),
                ..choice(id, label)
            };
            card.choices = if ask["once"] == true {
                vec![
                    allow("allow_once", "Allow once"),
                    allow("allow", "Allow Full commands"),
                    choice("not_now", "Not now"),
                ]
            } else {
                vec![allow("allow", "Allow"), choice("not_now", "Not now")]
            };
        }
        Some(card)
    }

    fn question(question: &Value, seq: u64) -> Option<Self> {
        let mut card = Self::new(
            MobileBotCardKind::Question,
            id(&question["questionId"])?,
            seq,
        );
        let status = question["status"].as_str()?;
        let waiting = matches!(status, "open" | "moved_on");
        // As on the desktop, only the latest row of a nudged question carries it.
        if (question["nudge"].is_string() && !waiting) || (question["nudged"] == true && waiting) {
            return None;
        }
        let answer = text(&question["answer"]);
        let defaulted = status == "defaulted";
        let went = match (&answer, defaulted) {
            (Some(answer), true) => format!("went with {answer}"),
            (None, true) => "went ahead".into(),
            _ => String::new(),
        };
        card.settled = match status {
            "answered" if question["by"] == "chat" => Some(match &answer {
                Some(answer) => format!("Answered in chat: {answer}"),
                None => "Answered in chat".into(),
            }),
            "answered" => Some(match &answer {
                Some(answer) => format!("Answered: {answer}"),
                None => "Answered".into(),
            }),
            "withdrawn" => Some("No longer needed".into()),
            "defaulted" => match text(&question["late"]) {
                Some(late) => {
                    let mut went = went.clone();
                    went[..1].make_ascii_uppercase();
                    Some(format!("{went} · you said {late}"))
                }
                None => Some(format!("No answer · {went}")),
            },
            "open" | "moved_on" => None,
            _ => return None,
        };
        // A defaulted question still takes a late answer.
        let answerable = waiting || (defaulted && question["late"].is_null());
        if answerable {
            card.choices = question["choices"]
                .as_array()?
                .iter()
                .take(32)
                .map(|row| {
                    let label = row["label"].as_str().filter(|label| label.len() <= 160)?;
                    Some(MobileBotChoice {
                        detail: text(&row["detail"]),
                        ..choice(label, label)
                    })
                })
                .collect::<Option<_>>()?;
            card.other = question["other"] == true;
        }
        Some(card)
    }

    fn action(action: &Value, seq: u64) -> Option<Self> {
        let mut card = Self::new(MobileBotCardKind::Action, id(&action["actionId"])?, seq);
        let title = text(&action["title"])?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let server = text(&action["serverName"]).unwrap_or_default();
        let forgotten = action["forgotten"] == true;
        card.title = if forgotten || server.is_empty() {
            title
        } else {
            format!("{title} · {server}")
        };
        card.digest = action["digest"]
            .as_str()
            .filter(|digest| !digest.is_empty() && digest.len() <= 256)
            .map(str::to_owned);
        let status = action["status"].as_str()?;
        let content = (!forgotten && action["tooLarge"] != true)
            .then(|| show(&action["args"]))
            .filter(|content| content.len() <= CONTENT_BYTES);
        card.settled = match status {
            "open" => None,
            "approved" => Some(format!("Waiting for {server}…")),
            "running" => Some("Sending…".into()),
            "done" => Some("Sent".into()),
            "failed" => Some(if action["result"]["notSentInTime"] == true {
                text(&action["result"]["text"]).unwrap_or_default()
            } else if action["result"]["toolReportedError"] == true {
                "The tool reported an error".into()
            } else {
                "Not sent".into()
            }),
            "uncertain" => Some("Couldn't tell if it went through".into()),
            "expired" => Some("Expired · not sent".into()),
            _ => Some("Not sent".into()),
        }
        .or_else(|| forgotten.then(|| "Forgotten".into()));
        if card.settled.is_some() {
            return Some(card);
        }
        match content {
            Some(content) => {
                card.content = Some(content);
                if action["hasHiddenValues"] == true {
                    let paths: Vec<_> = action["hiddenPaths"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|path| {
                            let parts: Vec<_> =
                                path.as_array()?.iter().filter_map(Value::as_str).collect();
                            Some(parts.join(" → "))
                        })
                        .collect();
                    card.lines.push(if paths.is_empty() {
                        "Hidden values will be sent".into()
                    } else {
                        limited(
                            &format!("Hidden values will be sent: {}", paths.join("; ")),
                            TEXT,
                        )
                    });
                }
                card.choices = vec![choice("send", "Send"), choice("not_now", "Not now")];
            }
            // Never approve what the phone can't show in full.
            None => {
                card.lines.push(TOO_LARGE.into());
                card.choices = vec![choice("not_now", "Not now")];
            }
        }
        Some(card)
    }

    /// Still takes an answer. A defaulted question has its settled line and still
    /// takes a late one.
    pub fn open(&self) -> bool {
        self.settled.is_none() || !self.choices.is_empty()
    }

    fn answer(&self, bot: &str, choice: &str, request: &str) -> (&'static str, Value) {
        match self.kind {
            MobileBotCardKind::Ask => (
                "bots.asks.answer",
                json!({"botId":bot,"askId":self.id,"answer":choice}),
            ),
            MobileBotCardKind::Question => (
                "bots.questions.answer",
                json!({"botId":bot,"questionId":self.id,"choice":choice,"clientRequestId":request}),
            ),
            MobileBotCardKind::Action => (
                "bots.actions.answer",
                json!({"botId":bot,"actionId":self.id,"digest":self.digest,"answer":choice}),
            ),
        }
    }
}

/// A held action's arguments as the desktop's review lists them: each field on its
/// own line, nested ones indented, and a hidden value named as hidden.
fn show(args: &Value) -> String {
    render(args, 0, false).trim_matches('\n').to_owned()
}

fn render(value: &Value, depth: usize, literal: bool) -> String {
    // A field's value follows its name on the same line unless it needs lines of its own.
    fn field(out: &mut String, value: &Value, depth: usize) {
        let rendered = render(value, depth, false);
        if !rendered.starts_with('\n') {
            out.push(' ');
        }
        out.push_str(&rendered);
    }
    let pad = "  ".repeat(depth);
    let mut out = String::new();
    match value {
        // A literal wrapper escapes this object only.
        Value::Object(object) if !literal && object.get("$mousse") == Some(&json!("literal")) => {
            return render(&object["value"], depth, true);
        }
        Value::Object(object)
            if !literal
                && object.get("$mousse") == Some(&json!("hidden"))
                && object.get("text") == Some(&json!("hidden · will be sent")) =>
        {
            out.push_str("hidden · will be sent\n")
        }
        Value::Object(object) if object.is_empty() => out.push_str("{}\n"),
        Value::Object(object) => {
            out.push('\n');
            for (key, child) in object {
                out.push_str(&format!("{pad}{key}:"));
                field(&mut out, child, depth + 1);
            }
        }
        Value::Array(items) if items.is_empty() => out.push_str("[]\n"),
        Value::Array(items) => {
            out.push('\n');
            for (index, child) in items.iter().enumerate() {
                out.push_str(&format!("{pad}{}.", index + 1));
                field(&mut out, child, depth + 1);
            }
        }
        Value::String(text) if text.contains('\n') => {
            out.push('\n');
            for line in text.lines() {
                out.push_str(&format!("{pad}{line}\n"));
            }
        }
        Value::String(text) => out.push_str(&format!("{text}\n")),
        other => out.push_str(&format!("{other}\n")),
    }
    out
}

fn failure(kind: CallFailureKind, reason: &str) -> MobileActionFailure {
    MobileActionFailure {
        kind,
        reason: reason.into(),
    }
}

/// The desktop's words for a refused answer.
fn refused(error: RpcError) -> MobileActionFailure {
    let reason = match &error {
        RpcError::Refused { code, reason, .. } if code == "conflict" => match reason.as_deref() {
            Some("bot_action_settled") => Some(ANSWERED),
            Some("bot_action_changed") => Some(CHANGED),
            Some("bot_action_expired") => Some("This expired, so nothing was sent."),
            Some("bot_action_withdrawn") => Some("No longer needed, so nothing was sent."),
            Some("bot_action_gone") => Some("This can't be sent any more."),
            Some("bot_action_work_ended") => Some("This work ended. Nothing was sent."),
            Some("bot_action_owner_paused") => Some("This bot was paused, so nothing was sent."),
            Some("bot_action_too_large") => Some("Open it on the computer to send."),
            Some("bot_action_binding_changed" | "bot_action_schedule_changed") => {
                Some("This changed since you saw it. Nothing was sent.")
            }
            Some("bot_action_permission_changed") => {
                Some("This tool or its permission changed, so nothing was sent.")
            }
            Some(other) if other.starts_with("bot_action_") => Some(
                "This could not be sent from here. Open it on the computer to see what happened.",
            ),
            _ => None,
        },
        _ => None,
    };
    match reason {
        Some(reason) => failure(CallFailureKind::DidNotAnswer, reason),
        None => error.into(),
    }
}

enum Stale {
    Answered,
    Changed,
    Rpc(RpcError),
}

impl From<RpcError> for Stale {
    fn from(error: RpcError) -> Self {
        Self::Rpc(error)
    }
}

/// The card on the computer is the card shown: same words, choices and digest.
/// Access is this phone's own and the bot's name is not on the card there.
fn same(current: &MobileBotCard, shown: &MobileBotCard) -> bool {
    let choices = |card: &MobileBotCard| {
        card.choices
            .iter()
            .map(|choice| (choice.id.clone(), choice.label.clone()))
            .collect::<Vec<_>>()
    };
    current.title == shown.title
        && current.lines == shown.lines
        && current.content == shown.content
        && current.digest == shown.digest
        && choices(current) == choices(shown)
}

/// Answers sent from this phone, by card and the version of it shown. A card is
/// answered at most once; only an answer that never left the phone may be tried again.
#[derive(Default)]
pub(super) struct Answers {
    sent: Mutex<HashSet<String>>,
}

impl Answers {
    pub(super) async fn answer(
        &self,
        sessions: &MobileSessions,
        computer: &str,
        bot: &str,
        shown: &MobileBotCard,
        choice: &str,
    ) -> Result<(), MobileActionFailure> {
        if !shown.open() {
            return Err(failure(CallFailureKind::DidNotAnswer, ANSWERED));
        }
        if let Some(blocked) = &shown.blocked {
            return Err(failure(CallFailureKind::AccessDenied, blocked));
        }
        let picked = shown
            .choices
            .iter()
            .find(|option| option.id == choice)
            .ok_or_else(|| failure(CallFailureKind::DidNotAnswer, "Choose an answer."))?;
        if let Some(reason) = &picked.unavailable {
            return Err(failure(CallFailureKind::DidNotAnswer, reason));
        }
        let key = format!(
            "{:?}:{}:{}",
            shown.kind,
            shown.id,
            shown.digest.as_deref().unwrap_or("")
        );
        let request = rpc::request_id()?;
        if !self.sent.lock().unwrap().insert(key.clone()) {
            return Err(failure(
                CallFailureKind::MayHaveHappened,
                "Your answer was already sent.",
            ));
        }
        let dispatched = AtomicBool::new(false);
        let result = on_core_runtime(sessions.call_app(computer, true, |app| {
            let dispatched = &dispatched;
            let request = &request;
            async move {
                Ok(async {
                    // The stream can trail an answer from another device. Read the card
                    // again on the same pinned computer; it settles any later race itself.
                    let page = rpc::bot(
                        &app.transport,
                        "bots.chat.list",
                        json!({"botId":bot,"beforeSeq":shown.seq + 1,"limit":1}),
                    )
                    .await?;
                    let current = page["messages"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|message| message["seq"] == shown.seq)
                        .and_then(|message| MobileBotCard::parse(message, ""))
                        .filter(|card| card.kind == shown.kind && card.id == shown.id);
                    match current {
                        Some(card) if !card.open() => return Err(Stale::Answered),
                        Some(card) if !same(&card, shown) => return Err(Stale::Changed),
                        Some(_) => {}
                        None => return Err(Stale::Answered),
                    }
                    let (method, params) = shown.answer(bot, choice, request);
                    let mut header = rpc::call_header(request, method, params, 12_000);
                    header["idem"] = format!("{method}:{request}").into();
                    dispatched.store(true, Ordering::SeqCst);
                    rpc::exchange_on("mousse.botrpc", &app.transport, header)
                        .await
                        .map_err(Stale::Rpc)
                }
                .await)
            }
        }))
        .await
        .map_err(MobileActionFailure::from)?;
        let outcome = match result {
            Ok(Ok(_)) => return Ok(()),
            Ok(Err(Stale::Answered)) => Err(failure(CallFailureKind::DidNotAnswer, ANSWERED)),
            Ok(Err(Stale::Changed)) => Err(failure(CallFailureKind::DidNotAnswer, CHANGED)),
            Ok(Err(Stale::Rpc(RpcError::App(
                super::AppError::Net(_) | super::AppError::Protocol,
            )))) if dispatched.load(Ordering::SeqCst) => Err(failure(
                CallFailureKind::MayHaveHappened,
                "The action may have happened.",
            )),
            Ok(Err(Stale::Rpc(error))) => Err(refused(error)),
            Err(gate) => Err(MobileActionFailure::from(rpc::call_failure(gate.kind))),
        };
        // A refusal is the computer's answer and stays final. Only an answer that
        // never left this phone may be tried again.
        if !dispatched.load(Ordering::SeqCst) {
            self.sent.lock().unwrap().remove(&key);
        }
        outcome
    }
}

#[cfg(test)]
#[path = "bot_cards_tests.rs"]
mod tests;
