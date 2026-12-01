//! What a thread row is when the person did not type it: a notice Mousse wrote for the thread's agent (a background
//! command ended, a subagent finished, a wake-up is due…), or a message another agent or one of the owner's bots sent.
//! Such rows arrive with the user's role. As desktop does, they are read from the fields the computer stores on the
//! message (`subagentNotice`, `settleNotice`, `backgroundNotice`, `origin`); a row without them (a computer that
//! predates them, or a kind that has none) is read from its text, and its tags are never shown.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Rows a notice shows; the rest are counted (desktop's `SUBAGENT_NOTICE_ROWS`).
const NOTICE_ROWS: usize = 5;
const LINE_BYTES: usize = 256;
const WORDS_BYTES: usize = 8192;

const AGENT_PREFIX: &str = "[Message from an agent in thread";
const AGENT_END: &str = "[End of message from an agent]";
const BOT_PREFIX: &str = "[Message from your bot";
const BOT_END: &str = "[End of message from your bot]";

/// How a notice line reads at a glance, as desktop's dot: done and stopped stay quiet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum, Serialize, Deserialize)]
pub enum MobileNoticeTone {
    Done,
    Failed,
    Stopped,
    Asking,
    Waiting,
}

/// A piece of what a notice line opens on: words, or output shown in a monospace block.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, Serialize, Deserialize)]
pub struct MobileNoticePart {
    pub text: String,
    pub mono: bool,
}

/// One quiet line of a notice, in desktop's words: who or what (`name`) and what happened (`detail`).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, Serialize, Deserialize)]
pub struct MobileNoticeLine {
    /// `terminal`, `agent`, `note`, `wake`, `thread`, `question` or `info`; each phone draws its own icon for it.
    pub icon: String,
    pub name: String,
    pub detail: String,
    pub tone: MobileNoticeTone,
    /// What a tap opens; empty when there is nothing more to read.
    pub words: Vec<MobileNoticePart>,
}

/// A notice from Mousse: not the person's message, nor an agent's.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, Serialize, Deserialize)]
pub struct MobileNotice {
    /// `subagent`, `settle` or `background` when read from the message's fields, else the notice's `kind` attribute
    /// (`monitor_event`, `agent_note`…), or `notice` for a notice whose kind is unknown or unreadable.
    pub kind: String,
    pub lines: Vec<MobileNoticeLine>,
    /// Lines left out after the first five.
    pub more: u32,
}

/// Who sent a message another agent or one of the owner's bots wrote into the thread.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, Serialize, Deserialize)]
pub struct MobileSender {
    pub bot: bool,
    /// The bot's name, or `Agent`.
    pub name: String,
    /// The sending thread's title, for an agent.
    pub thread: Option<String>,
}

/// What a row the computer stored with the user's role is.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Reading {
    pub notice: Option<MobileNotice>,
    pub sender: Option<MobileSender>,
    /// The words to show instead of the stored text (an agent's words without Mousse's header, a notice without tags).
    pub text: Option<String>,
    /// Nothing to show: desktop draws no row for it (an answer to a question, recorded as its own row).
    pub hidden: bool,
}

/// Reads a message the computer stored with the user's role. A row typed by the person reads as nothing special.
pub(crate) fn read(value: &Value, content: &str) -> Reading {
    if let Some(reading) = structured(value) {
        return reading;
    }
    let origin = &value["origin"];
    if origin["kind"] == "agent" && (origin["threadId"].is_string() || origin["from"].is_object()) {
        let bot = &origin["bot"];
        let sender = match bot["name"].as_str() {
            Some(name) => MobileSender {
                bot: true,
                name: one_line(name, "Bot"),
                thread: None,
            },
            None => MobileSender {
                bot: false,
                name: "Agent".into(),
                thread: origin["from"]["title"]
                    .as_str()
                    .or(origin["title"].as_str())
                    .map(|title| one_line(title, ""))
                    .filter(|title| !title.is_empty()),
            },
        };
        let words = body_words(content, &origin["body"])
            .or_else(|| bracketed(content).map(|(_, words)| words));
        return Reading {
            sender: Some(sender),
            text: words,
            ..Reading::default()
        };
    }
    let trimmed = content.trim_start();
    if trimmed.starts_with("<mousse_notice") {
        return from_text(trimmed);
    }
    if let Some((sender, words)) = bracketed(trimmed) {
        return Reading {
            sender: Some(sender),
            text: Some(words),
            ..Reading::default()
        };
    }
    if let Some(rest) = trimmed
        .strip_prefix("[Mousse notice")
        .or_else(|| trimmed.strip_prefix("[Mousse] "))
    {
        // The older bracket form: `[Mousse notice, not from the user or any agent: …]`, or a `[Mousse] …` line.
        let rest = rest
            .strip_prefix(", not from the user or any agent:")
            .unwrap_or(rest);
        let words = rest.trim().trim_end_matches(']').trim().to_owned();
        let line = line(
            "info",
            "Mousse",
            &summary_of(&words),
            MobileNoticeTone::Done,
            plain(&words),
        );
        return notice("notice", vec![line], Some(words));
    }
    Reading::default()
}

fn notice(kind: &str, lines: Vec<MobileNoticeLine>, text: Option<String>) -> Reading {
    let more = lines.len().saturating_sub(NOTICE_ROWS) as u32;
    Reading {
        notice: Some(MobileNotice {
            kind: kind.into(),
            lines: lines.into_iter().take(NOTICE_ROWS).collect(),
            more,
        }),
        text,
        ..Reading::default()
    }
}

fn line(
    icon: &str,
    name: &str,
    detail: &str,
    tone: MobileNoticeTone,
    words: Vec<MobileNoticePart>,
) -> MobileNoticeLine {
    let mut budget = WORDS_BYTES;
    let words = words
        .into_iter()
        .filter(|part| !part.text.trim().is_empty())
        .map_while(|part| {
            if budget == 0 {
                return None;
            }
            let text = super::thread::limited(&part.text, budget);
            budget -= text.len();
            Some(MobileNoticePart {
                text,
                mono: part.mono,
            })
        })
        .collect();
    MobileNoticeLine {
        icon: icon.into(),
        name: super::thread::limited(name, LINE_BYTES),
        detail: super::thread::limited(detail, LINE_BYTES),
        tone,
        words,
    }
}

fn plain(text: &str) -> Vec<MobileNoticePart> {
    vec![MobileNoticePart {
        text: text.trim().to_owned(),
        mono: false,
    }]
}

fn mono(text: &str) -> Vec<MobileNoticePart> {
    vec![MobileNoticePart {
        text: text.trim_end().to_owned(),
        mono: true,
    }]
}

/// A name or title on one line, as desktop shows it (`replace(/\s+/g, ' ').trim()`), or `fallback`.
fn one_line(text: &str, fallback: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.is_empty() {
        fallback.into()
    } else {
        super::thread::limited(&joined, LINE_BYTES)
    }
}

fn titled(word: &str, title: Option<&str>) -> String {
    match title
        .map(|title| one_line(title, ""))
        .filter(|title| !title.is_empty())
    {
        Some(title) => format!("{word} “{title}”"),
        None => word.into(),
    }
}

// --- From the message's fields, as desktop reads them --------------------------------------------------------------

fn structured(value: &Value) -> Option<Reading> {
    if let Some(items) = value["subagentNotice"].as_array() {
        let items: Vec<&Value> = items
            .iter()
            .filter(|item| {
                item["delegationId"].is_string()
                    && item["childThreadId"].is_string()
                    && item["runStatus"].is_string()
            })
            .collect();
        if !items.is_empty() {
            let lines: Vec<_> = items
                .iter()
                .filter(|item| item["event"] != "answer")
                .map(|item| subagent_line(item))
                .collect();
            if lines.is_empty() {
                return Some(Reading {
                    hidden: true,
                    ..Reading::default()
                });
            }
            let kind = if items.iter().all(|item| item["event"] == "monitor") {
                "monitor"
            } else {
                "subagent"
            };
            return Some(notice(kind, lines, None));
        }
    }
    if let Some(items) = value["settleNotice"].as_array() {
        let lines: Vec<_> = items
            .iter()
            .filter(|item| {
                item["watchId"].is_string()
                    && item["threadId"].is_string()
                    && matches!(
                        item["event"].as_str(),
                        Some("needs_input" | "ended" | "expired")
                    )
            })
            .map(|item| {
                let (verb, tone) = settle_outcome(
                    item["event"].as_str().unwrap_or_default(),
                    item["status"].as_str(),
                );
                let detail = if item["cut"] == true {
                    format!("{verb} · partial reply")
                } else {
                    verb
                };
                line(
                    "thread",
                    &one_line(
                        item["title"].as_str().unwrap_or_default(),
                        "Untitled thread",
                    ),
                    &detail,
                    tone,
                    vec![],
                )
            })
            .collect();
        if !lines.is_empty() {
            return Some(notice("settle", lines, None));
        }
    }
    if let Some(items) = value["backgroundNotice"].as_array() {
        let lines: Vec<_> = items
            .iter()
            .filter(|item| item["taskId"].is_string())
            .map(|item| {
                let name = one_line(
                    item["description"].as_str().unwrap_or_default(),
                    "Background task",
                );
                line(
                    "terminal",
                    &name,
                    "finished",
                    MobileNoticeTone::Done,
                    vec![],
                )
            })
            .collect();
        if !lines.is_empty() {
            return Some(notice("background", lines, None));
        }
    }
    None
}

fn subagent_line(item: &Value) -> MobileNoticeLine {
    let title = item["title"].as_str();
    match item["event"].as_str() {
        Some("monitor") => {
            let monitor = &item["monitor"];
            let word = match monitor["kind"].as_str() {
                Some("background") => "Command",
                Some("keep_working") => "Waiting",
                _ => "Monitor",
            };
            let lines: Vec<&str> = monitor["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let dropped = monitor["dropped"].as_u64().unwrap_or(0);
            let count = lines.len() as u64 + dropped;
            let counted = match count {
                0 => String::new(),
                1 => "1 new line".into(),
                n => format!("{n} new lines"),
            };
            let (detail, tone) = match monitor_end(&monitor["end"]) {
                Some((words, tone)) if counted.is_empty() => (words, tone),
                Some((words, tone)) => (format!("{counted} · {words}"), tone),
                None if counted.is_empty() => ("reported".into(), MobileNoticeTone::Done),
                None => (counted, MobileNoticeTone::Done),
            };
            let mut output: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
            if dropped > 0 {
                output.push(format!("\u{2026} {dropped} more not shown"));
            }
            if let Some(tail) = monitor["tail"].as_str() {
                output.push(tail.trim_end().to_owned());
            }
            line(
                "terminal",
                &titled(word, title),
                &detail,
                tone,
                mono(&output.join("\n")),
            )
        }
        Some("wake") => {
            let what = one_line(title.unwrap_or_default(), "");
            let what = what
                .strip_prefix("Following up")
                .map(|rest| rest.trim_start_matches(" · "))
                .unwrap_or(&what);
            let detail = if what.is_empty() { "due" } else { what };
            line(
                "wake",
                "Wake-up",
                detail,
                MobileNoticeTone::Done,
                plain(item["wake"]["brief"].as_str().unwrap_or_default()),
            )
        }
        Some("note") => {
            let who = match item["note"]["from"].as_str() {
                Some("parent") => "Parent",
                Some("ancestor") => "Agent above",
                Some("subagent") => "Subagent",
                Some("sibling") => "Sibling subagent",
                Some("bot") => "Bot",
                Some("relay") => "Mousse",
                _ => "Agent",
            };
            let words = plain(item["note"]["text"].as_str().unwrap_or_default());
            line(
                "note",
                &titled(who, title),
                "sent a note",
                MobileNoticeTone::Done,
                words,
            )
        }
        event => {
            let (verb, tone) = match (event, item["runStatus"].as_str().unwrap_or_default()) {
                (Some("question"), _) => ("asked a question".into(), MobileNoticeTone::Asking),
                (Some("stopped"), _) => ("was stopped".into(), MobileNoticeTone::Stopped),
                (_, "completed") => ("finished".into(), MobileNoticeTone::Done),
                (_, "failed" | "uncertain") => ("failed".into(), MobileNoticeTone::Failed),
                (_, "cancelled") => ("was stopped".into(), MobileNoticeTone::Stopped),
                (_, "interrupted") => ("was interrupted".into(), MobileNoticeTone::Stopped),
                (_, status) => (format!("ended ({status})"), MobileNoticeTone::Stopped),
            };
            let detail = if item["fullyShown"] == false {
                format!("{verb} · partial result")
            } else {
                verb
            };
            let icon = if event == Some("question") {
                "question"
            } else {
                "agent"
            };
            line(
                icon,
                &one_line(title.unwrap_or_default(), "Subagent"),
                &detail,
                tone,
                vec![],
            )
        }
    }
}

/// How a monitor, background command or hold ended, in desktop's words (`monitorEndWords`).
fn monitor_end(end: &Value) -> Option<(String, MobileNoticeTone)> {
    use MobileNoticeTone::*;
    Some(match end["reason"].as_str()? {
        "exit" => match (end["signal"].as_str(), end["code"].as_i64()) {
            (Some(signal), _) => (format!("ended by {signal}"), Stopped),
            (None, Some(0)) => ("finished".into(), Done),
            (None, Some(code)) => (format!("exited with code {code}"), Failed),
            (None, None) => ("exited with code unknown".into(), Failed),
        },
        "closed" => {
            let code = end["code"].as_i64().unwrap_or_default();
            let detail = end["detail"]
                .as_str()
                .map(|detail| format!(", {detail}"))
                .unwrap_or_default();
            (
                format!("connection closed ({code}{detail})"),
                if code == 1000 { Done } else { Stopped },
            )
        }
        "failed" => ("could not run".into(), Failed),
        "timeout" => (
            format!(
                "timed out after {} min",
                end["minutes"].as_u64().unwrap_or_default()
            ),
            Stopped,
        ),
        "chatty" => ("stopped: too much output".into(), Failed),
        "stopped" => ("stopped by you".into(), Stopped),
        "thread_stopped" => ("stopped with the thread".into(), Stopped),
        "restart" => ("ended when Mousse restarted".into(), Stopped),
        _ => return None,
    })
}

/// What happened to work a message sent with `notify` started, in desktop's words (`settleNoticeOutcome`).
fn settle_outcome(event: &str, status: Option<&str>) -> (String, MobileNoticeTone) {
    use MobileNoticeTone::*;
    match (event, status) {
        ("needs_input", _) => ("is waiting for a person".into(), Waiting),
        ("expired", _) => ("is still working; no longer watched".into(), Waiting),
        (_, Some("completed")) => ("finished".into(), Done),
        (_, Some("failed" | "uncertain")) => ("failed".into(), Failed),
        (_, Some("interrupted")) => ("was stopped".into(), Stopped),
        (_, Some("cancelled")) => ("was cancelled".into(), Stopped),
        (_, Some("removed")) => ("never ran your message".into(), Stopped),
        (_, Some("deleted")) => ("was deleted".into(), Stopped),
        (_, Some("unreachable")) => ("can no longer be followed from here".into(), Stopped),
        (_, status) => (format!("ended ({})", status.unwrap_or("unknown")), Stopped),
    }
}

// --- An agent's or a bot's message ---------------------------------------------------------------------------------

/// The sender's words, cut out of the stored text by the lengths its origin keeps: UTF-16 units, as desktop counts.
fn body_words(content: &str, body: &Value) -> Option<String> {
    let head = body["head"].as_u64()? as usize;
    let tail = body["tail"].as_u64()? as usize;
    let units: Vec<u16> = content.encode_utf16().collect();
    let end = units.len().checked_sub(tail)?;
    (head <= end).then(|| String::from_utf16_lossy(&units[head..end]))
}

/// A message stored with Mousse's header and closing line, as an agent's (`[Message from an agent in thread …]`) or a
/// bot's (`[Message from your bot "Name". …]`): who sent it and their words.
fn bracketed(content: &str) -> Option<(MobileSender, String)> {
    let (bot, rest) = if let Some(rest) = content.strip_prefix(BOT_PREFIX) {
        (true, rest)
    } else {
        (false, content.strip_prefix(AGENT_PREFIX)?)
    };
    let at = rest.find("]\n\n")?;
    let header = &rest[..at];
    let words = &rest[at + 3..];
    let end = if bot { BOT_END } else { AGENT_END };
    let words = words
        .trim_end()
        .strip_suffix(end)
        .unwrap_or(words)
        .trim_end();
    let quoted = header
        .trim_start()
        .strip_prefix('"')
        .and_then(|text| text.split_once('"'))
        .map(|(title, _)| title);
    let sender = if bot {
        MobileSender {
            bot: true,
            name: one_line(quoted.unwrap_or_default(), "Bot"),
            thread: None,
        }
    } else {
        MobileSender {
            bot: false,
            name: "Agent".into(),
            thread: quoted
                .map(|title| one_line(title, ""))
                .filter(|t| !t.is_empty()),
        }
    };
    Some((sender, words.to_owned()))
}

// --- From the text: `<mousse_notice kind="…" ref="…">…</mousse_notice>` ---------------------------------------------

/// One `<mousse_notice>` block: its kind and its parts (text, and `<quoted>` output in monospace).
struct Block {
    kind: Option<String>,
    parts: Vec<MobileNoticePart>,
}

fn from_text(text: &str) -> Reading {
    let mut blocks = Vec::new();
    let mut rest = text;
    let mut outside = String::new();
    while let Some(at) = rest.find("<mousse_notice") {
        outside.push_str(&rest[..at]);
        let after = &rest[at + "<mousse_notice".len()..];
        // A tag never closed is not a notice the phone can read: what is left is shown as words without tags.
        let line_end = after.find('\n').unwrap_or(after.len());
        let Some(close) = after[..line_end].find('>') else {
            outside.push_str(&after[line_end..]);
            rest = "";
            break;
        };
        let kind = attribute(&after[..close], "kind");
        let body = &after[close + 1..];
        let (inner, next) = match body.find("</mousse_notice>") {
            Some(end) => (&body[..end], &body[end + "</mousse_notice>".len()..]),
            None => (body, ""),
        };
        blocks.push(Block {
            kind,
            parts: parts(inner),
        });
        rest = next;
    }
    outside.push_str(rest);
    let extra = parts(&outside);
    if blocks.is_empty() {
        let words = join(&extra);
        let line = line(
            "info",
            "Mousse",
            &summary_of(&words),
            MobileNoticeTone::Done,
            extra,
        );
        return notice("notice", vec![line], Some(words));
    }
    let shown: String = blocks
        .iter()
        .map(|block| join(&block.parts))
        .chain([join(&extra)])
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    let kinds: Vec<String> = blocks
        .iter()
        .map(|block| block.kind.clone().unwrap_or_else(|| "notice".into()))
        .collect();
    let mut lines: Vec<MobileNoticeLine> = blocks.into_iter().filter_map(text_line).collect();
    if lines.is_empty() && extra.is_empty() {
        return Reading {
            hidden: true,
            ..Reading::default()
        };
    }
    if !extra.is_empty() {
        let words = join(&extra);
        lines.push(line(
            "info",
            "Mousse",
            &summary_of(&words),
            MobileNoticeTone::Done,
            extra,
        ));
    }
    let kind = if kinds.windows(2).all(|pair| pair[0] == pair[1]) {
        kinds[0].as_str()
    } else {
        "notice"
    };
    notice(kind, lines, Some(shown))
}

/// An attribute's value in an opening tag, as Mousse writes it (`name="value"`, no quotes inside).
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().last();
        let after = &rest[at + name.len()..];
        if before.is_none_or(char::is_whitespace) {
            if let Some(value) = after.strip_prefix("=\"") {
                return value
                    .split_once('"')
                    .map(|(value, _)| value.trim().to_owned())
                    .filter(|v| !v.is_empty());
            }
        }
        rest = after;
    }
    None
}

/// A notice body in pieces: its paragraphs as words, `<quoted from="…">` blocks as monospace output, and the words of a
/// `<mousse_message>` as words. Any other Mousse tag is dropped, never shown.
fn parts(body: &str) -> Vec<MobileNoticePart> {
    let mut parts = Vec::new();
    let mut rest = body;
    loop {
        let quoted = rest.find("<quoted");
        let message = rest.find("<mousse_message");
        let (at, tag, end, as_mono) = match (quoted, message) {
            (Some(q), Some(m)) if m < q => (m, "<mousse_message", "</mousse_message>", false),
            (Some(q), _) => (q, "<quoted", "</quoted>", true),
            (None, Some(m)) => (m, "<mousse_message", "</mousse_message>", false),
            (None, None) => break,
        };
        push_words(&mut parts, &rest[..at]);
        let after = &rest[at + tag.len()..];
        let Some(open) = after.find('>') else {
            rest = after;
            continue;
        };
        let inner = &after[open + 1..];
        let (inner, next) = match inner.find(end) {
            Some(close) => (&inner[..close], &inner[close + end.len()..]),
            None => (inner, ""),
        };
        let inner = inner.strip_prefix('\n').unwrap_or(inner);
        if as_mono {
            if !inner.trim().is_empty() {
                parts.push(MobileNoticePart {
                    text: inner.trim_end().to_owned(),
                    mono: true,
                });
            }
        } else {
            parts.extend(self::parts(inner));
        }
        rest = next;
    }
    push_words(&mut parts, rest);
    parts
}

fn push_words(parts: &mut Vec<MobileNoticePart>, text: &str) {
    let text = strip_tags(text);
    for paragraph in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        parts.push(MobileNoticePart {
            text: paragraph.to_owned(),
            mono: false,
        });
    }
}

/// Text with any leftover Mousse tag (`<mousse_…>`, `</mousse_…>`, `<quoted…>`, `</quoted>`) taken out.
fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let name = after.strip_prefix('/').unwrap_or(after);
        if name.starts_with("mousse_") || name.starts_with("quoted") {
            match after.find('>') {
                Some(close) => rest = &after[close + 1..],
                None => rest = "",
            }
        } else {
            out.push('<');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn join(parts: &[MobileNoticePart]) -> String {
    parts
        .iter()
        .map(|part| part.text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The first paragraph on one line, for a notice whose kind the phone does not know.
fn summary_of(words: &str) -> String {
    one_line(words.split("\n\n").next().unwrap_or_default(), "")
}

/// The first `"…"` in a notice's opening words: the title of what it is about.
fn quoted_title(text: &str) -> Option<&str> {
    let (_, rest) = text.split_once('"')?;
    rest.split_once('"')
        .map(|(title, _)| title)
        .filter(|title| !title.trim().is_empty())
}

/// A notice read from its text, in the words desktop uses for the same kind; `None` for one desktop draws nothing for.
fn text_line(block: Block) -> Option<MobileNoticeLine> {
    use MobileNoticeTone::*;
    let kind = block.kind.as_deref().unwrap_or_default();
    let head = block
        .parts
        .first()
        .filter(|part| !part.mono)
        .map(|part| part.text.clone())
        .unwrap_or_default();
    let title = quoted_title(&head);
    let rest: Vec<MobileNoticePart> = block
        .parts
        .iter()
        .skip(usize::from(!head.is_empty()))
        .cloned()
        .collect();
    let all = block.parts.clone();
    let has = |words: &str| head.contains(words);
    Some(match kind {
        "monitor_event" => {
            let word = if has("background command") {
                "Command"
            } else if has("keep_working hold") {
                "Waiting"
            } else {
                "Monitor"
            };
            let ended = rest
                .iter()
                .find_map(|part| part.text.strip_prefix("It ended: ").map(str::to_owned));
            let (detail, tone) = match ended {
                Some(ended) => {
                    let ended = ended.trim_end_matches('.').trim();
                    let code = ended
                        .rsplit_once("exited with code ")
                        .and_then(|(_, code)| code.trim().parse::<i64>().ok());
                    match code {
                        Some(0) => ("finished".to_owned(), Done),
                        Some(code) => (format!("exited with code {code}"), Failed),
                        None => (
                            ended
                                .strip_prefix("its command ")
                                .unwrap_or(ended)
                                .to_owned(),
                            Stopped,
                        ),
                    }
                }
                None => ("reported".into(), Done),
            };
            let output: Vec<MobileNoticePart> =
                rest.iter().filter(|part| part.mono).cloned().collect();
            let words = if output.is_empty() { rest } else { output };
            line("terminal", &titled(word, title), &detail, tone, words)
        }
        "subagent_result" | "subagent_stopped" | "subagent_question" | "subagent_lacks"
        | "bot_subagent" => {
            let (detail, tone) = match kind {
                "subagent_stopped" => ("was stopped", Stopped),
                "subagent_question" => ("asked a question", Asking),
                "subagent_lacks" => ("was refused a tool", Failed),
                _ if has("ended without a result") => ("ended without a result", Stopped),
                _ if has("was stopped") => ("was stopped", Stopped),
                _ if has("failed") || has("ended its task") => ("failed", Failed),
                _ => ("finished", Done),
            };
            let icon = if kind == "subagent_question" {
                "question"
            } else {
                "agent"
            };
            line(
                icon,
                &one_line(title.unwrap_or_default(), "Subagent"),
                detail,
                tone,
                rest,
            )
        }
        // Desktop shows the person's answers as their own row, and nothing for the notice that carries them.
        "question_answered" | "question_dismissed" => return None,
        "agent_note" => {
            let who = [
                ("Your parent", "Parent"),
                ("An agent above", "Agent above"),
                ("Your subagent", "Subagent"),
                ("A sibling subagent", "Sibling subagent"),
                ("The user's bot", "Bot"),
            ]
            .iter()
            .find(|(start, _)| head.starts_with(start))
            .map(|(_, who)| *who);
            match who {
                Some(who) => {
                    let quoted: Vec<MobileNoticePart> = rest
                        .iter()
                        .filter(|part| part.mono)
                        .map(|part| MobileNoticePart {
                            mono: false,
                            ..part.clone()
                        })
                        .collect();
                    let words = if quoted.is_empty() { rest } else { quoted };
                    line("note", &titled(who, title), "sent a note", Done, words)
                }
                // A relayed note is its own words.
                None => line("note", "Mousse", "sent a note", Done, all),
            }
        }
        "thread_wake" | "bot_wake" => {
            let detail = if has("was cancelled") {
                "cancelled"
            } else {
                "due"
            };
            line("wake", "Wake-up", detail, Done, all)
        }
        "work_wait" => line("wake", "Work wait", "due", Done, all),
        "thread_watch" => {
            let (detail, tone) = if has("is waiting for a person") {
                ("is waiting for a person", Waiting)
            } else if has("stopped watching") {
                ("is still working; no longer watched", Waiting)
            } else if has("failed") {
                ("failed", Failed)
            } else if has("finished") {
                ("finished", Done)
            } else {
                ("ended", Stopped)
            };
            line(
                "thread",
                &one_line(title.unwrap_or_default(), "Untitled thread"),
                detail,
                tone,
                rest,
            )
        }
        "job_update" => {
            let what = head
                .strip_prefix("A thread you handed work to ")
                .unwrap_or(&head);
            let what = summary_of(what.trim_end_matches([':', '.']));
            let tone = if has("asks") { Asking } else { Done };
            line("thread", "Thread you handed work to", &what, tone, rest)
        }
        "thread_message" => line("thread", "Thread you started", "sent a message", Done, rest),
        "bot_message" => line(
            "note",
            &one_line(title.unwrap_or_default(), "Bot"),
            "sent a message",
            Done,
            rest,
        ),
        "work_note" => line("note", "Mousse", "sent a note", Done, rest),
        "bot_action" => line("info", "Held action", "answered", Done, all),
        // A kind this phone does not know yet: Mousse's own words, without tags.
        _ => line("info", "Mousse", &summary_of(&join(&all)), Done, all),
    })
}

/// The effort a thread runs at, as desktop's composer shows it: the saved one when the model offers it, else the
/// model's default, else its first. `None` when the model is unknown and nothing is saved, or it has no efforts.
#[uniffi::export]
pub fn composer_effort(
    saved: Option<String>,
    efforts: Vec<String>,
    default_effort: Option<String>,
) -> Option<String> {
    let level = match saved {
        Some(saved) if efforts.is_empty() || efforts.contains(&saved) => saved,
        _ => default_effort
            .filter(|level| efforts.contains(level))
            .or_else(|| efforts.first().cloned())?,
    };
    Some(match level.as_str() {
        "xhigh" => "Extra high".into(),
        "ultracode" => "Ultracode".into(),
        _ => {
            let mut chars = level.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        }
    })
}

#[cfg(test)]
#[path = "notice_tests.rs"]
mod tests;
