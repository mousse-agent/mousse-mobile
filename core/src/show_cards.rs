//! The cards on a bot's message (`show_card`), as desktop sends them to another device (`remoteBotMessage` in
//! `RemoteBots.ts`, shapes in `shared/bots/personal/cards.ts`): facts, a checklist, progress and a gallery the bot makes,
//! and the automation, background command, offer and sandbox cards Mousse makes for it. The phone draws each from its
//! data with its own components, never HTML from the bot. A card that doesn't parse is left out; a kind this phone
//! doesn't know is counted so the message can say to open it on the computer.
//!
//! Cards have no id or revision of their own: a message's cards change only when the whole message comes again, and
//! the chat keeps the newest copy of each message, so a changed card replaces the old one.

use super::{
    bot_media::is_bot_file_ref,
    thread_media::{is_picture_name, MobileMedia, MobileMediaKind},
};
use serde_json::Value;

/// Desktop's limits (`cards.ts`), kept here so a computer that sends more can't grow the phone's view.
const TITLE: usize = 80;
const FACT_ROWS: usize = 12;
const FACT_LABEL: usize = 40;
const FACT_VALUE: usize = 300;
const CHECKLIST_ITEMS: usize = 20;
const CHECKLIST_TEXT: usize = 200;
const PROGRESS_LABEL: usize = 80;
const PROGRESS_NOTE: usize = 200;
const PROGRESS_TOTAL: u64 = 1_000_000;
const GALLERY_FILES: usize = 8;
const GALLERY_CAPTION: usize = 120;
/// Mousse's own cards: what any one line shows at most.
const LINE: usize = 300;
/// The cards one message shows at most.
const MAX_CARDS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum MobileChecklistState {
    Done,
    Doing,
    Todo,
    Skipped,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileFactRow {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileChecklistItem {
    pub text: String,
    pub state: MobileChecklistState,
}

/// What a Mousse-made card is about, for its icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum MobileNoticeKind {
    Automation,
    Watcher,
    Offer,
    Sandbox,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum MobileShowCard {
    Facts {
        title: Option<String>,
        rows: Vec<MobileFactRow>,
    },
    Checklist {
        title: Option<String>,
        items: Vec<MobileChecklistItem>,
    },
    Progress {
        label: String,
        done: u64,
        total: u64,
        note: Option<String>,
    },
    /// Pictures from the bot's files folder, each named by its caption (or its file's name).
    Gallery {
        title: Option<String>,
        pictures: Vec<MobileMedia>,
    },
    /// A card Mousse made: what it is and its lines. Its buttons (Pause, Stop, Send, Turn off) are on the computer.
    Notice {
        kind: MobileNoticeKind,
        title: String,
        lines: Vec<String>,
        footnote: Option<String>,
    },
}

/// One line of `value`, at most `max` characters: desktop collapses white space in card text the same way.
fn line(value: &Value, max: usize) -> Option<String> {
    let text = value.as_str()?;
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = collapsed.chars().take(max).collect();
    (!cut.is_empty()).then_some(cut)
}

fn title(card: &Value) -> Option<String> {
    line(&card["title"], TITLE)
}

fn facts(card: &Value) -> Option<MobileShowCard> {
    let rows: Vec<_> = card["rows"]
        .as_array()?
        .iter()
        .take(FACT_ROWS)
        .filter_map(|row| {
            let value = match &row["value"] {
                Value::Number(number) => Some(number.to_string()),
                other => line(other, FACT_VALUE),
            }?;
            Some(MobileFactRow {
                label: line(&row["label"], FACT_LABEL)?,
                value,
            })
        })
        .collect();
    (!rows.is_empty()).then(|| MobileShowCard::Facts {
        title: title(card),
        rows,
    })
}

fn checklist(card: &Value) -> Option<MobileShowCard> {
    let items: Vec<_> = card["items"]
        .as_array()?
        .iter()
        .take(CHECKLIST_ITEMS)
        .filter_map(|item| {
            let state = match item["state"].as_str()? {
                "done" => MobileChecklistState::Done,
                "doing" => MobileChecklistState::Doing,
                "todo" => MobileChecklistState::Todo,
                "skipped" => MobileChecklistState::Skipped,
                _ => return None,
            };
            Some(MobileChecklistItem {
                text: line(&item["text"], CHECKLIST_TEXT)?,
                state,
            })
        })
        .collect();
    (!items.is_empty()).then(|| MobileShowCard::Checklist {
        title: title(card),
        items,
    })
}

fn progress(card: &Value) -> Option<MobileShowCard> {
    let total = card["total"]
        .as_u64()
        .filter(|total| (1..=PROGRESS_TOTAL).contains(total))?;
    let done = card["done"].as_u64().filter(|done| *done <= total)?;
    Some(MobileShowCard::Progress {
        label: line(&card["label"], PROGRESS_LABEL)?,
        done,
        total,
        note: line(&card["note"], PROGRESS_NOTE),
    })
}

/// A gallery as another device gets it: each picture by its place in the bot's files folder and its file's name.
fn gallery(card: &Value) -> Option<MobileShowCard> {
    let pictures: Vec<_> = card["files"]
        .as_array()?
        .iter()
        .take(GALLERY_FILES)
        .filter_map(|file| {
            let name = file["name"].as_str()?;
            let place = file["path"]
                .as_str()
                .filter(|place| is_bot_file_ref(place))?;
            if !is_picture_name(name) {
                return None;
            }
            let label = line(&file["caption"], GALLERY_CAPTION)
                .unwrap_or_else(|| name.chars().take(256).collect());
            let mut item = MobileMedia::new(MobileMediaKind::Picture, &label);
            item.path = Some(place.into());
            Some(item)
        })
        .collect();
    (!pictures.is_empty()).then(|| MobileShowCard::Gallery {
        title: title(card),
        pictures,
    })
}

fn notice(
    kind: MobileNoticeKind,
    title: Option<String>,
    lines: &[Option<String>],
    footnote: &str,
) -> Option<MobileShowCard> {
    Some(MobileShowCard::Notice {
        kind,
        title: title?,
        lines: lines.iter().flatten().cloned().collect(),
        footnote: Some(footnote.into()),
    })
}

fn offer_state(card: &Value) -> Option<String> {
    let to = line(&card["sentTo"], 80);
    Some(match card["state"].as_str()? {
        "delivered" => match to {
            Some(bot) => format!("Sent to {bot}"),
            None => "Sent".into(),
        },
        "busy" => "That computer was busy".into(),
        "expired" => "Expired".into(),
        "queued" => "Waiting to be sent".into(),
        _ => return None,
    })
}

/// One card as the phone draws it; None when it is malformed or of a kind the phone doesn't know.
pub(super) fn card(card: &Value) -> Option<MobileShowCard> {
    match card["type"].as_str()? {
        "facts" => facts(card),
        "checklist" => checklist(card),
        "progress" => progress(card),
        "gallery" => gallery(card),
        "automation" => notice(
            MobileNoticeKind::Automation,
            line(&card["name"], LINE),
            &[line(&card["label"], LINE)],
            "Pause or open it on your computer",
        ),
        "watcher" => notice(
            MobileNoticeKind::Watcher,
            line(&card["title"], LINE),
            &[line(&card["command"], LINE)],
            "Stop it on your computer",
        ),
        "offer" => notice(
            MobileNoticeKind::Offer,
            Some(match line(&card["to"], 80) {
                Some(to) => format!("Offer for {to}"),
                None => "Offer".into(),
            }),
            &[line(&card["message"], LINE), offer_state(card)],
            "Send it from your computer",
        ),
        "sandbox" => notice(
            MobileNoticeKind::Sandbox,
            Some(match line(&card["computer"], 80) {
                Some(computer) => format!("Command sandbox can’t start on {computer}"),
                None => "Command sandbox can’t start".into(),
            }),
            &[line(&card["text"], LINE)],
            "Fix it or turn it off on your computer",
        ),
        _ => None,
    }
}

/// A message's cards in order, and whether any was left out (an unknown kind, or one that doesn't parse).
pub(super) fn cards(message: &Value) -> (Vec<MobileShowCard>, bool) {
    let Some(all) = message["cards"].as_array() else {
        return (Vec::new(), false);
    };
    let shown: Vec<_> = all.iter().take(MAX_CARDS).filter_map(card).collect();
    let missed = shown.len() < all.len();
    (shown, missed)
}

/// The places of a message's gallery pictures, which show on their card and not again among its files.
pub(super) fn gallery_places(cards: &[MobileShowCard]) -> Vec<String> {
    cards
        .iter()
        .flat_map(|card| match card {
            MobileShowCard::Gallery { pictures, .. } => pictures
                .iter()
                .filter_map(|item| item.path.clone())
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// A bot message's cards, from the message as the chat stream sends it: for the demo and tests.
#[uniffi::export]
pub fn mobile_show_cards(message_json: String) -> Vec<MobileShowCard> {
    serde_json::from_str::<Value>(&message_json)
        .map(|message| cards(&message).0)
        .unwrap_or_default()
}
