//! The owner's reaction on a bot's chat message (desktop's `bots.chat.react`): one emoji per message, or none. A
//! reaction shows at once and waits on this phone while its computer can't be reached. Each wish has its own request
//! ID, is saved before it is sent and is marked sent on disk before it leaves, so it goes out at most once, also
//! across a restart. A wish whose reply was lost is never sent again: the chat's stream says how it ended.

use super::{
    rpc::{self, RpcError},
    thread_actions::MobileActionFailure,
    MobileBotView,
};
use crate::{CallFailureKind, MobileSessions};
use mousse_net_io::store::write_atomic;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock, Weak,
    },
    time::Duration,
};
use tokio::sync::watch;

const WIRE: &str = "bots.chat.react";
/// At most this many reactions wait per bot chat, in at most this many bytes on disk.
const MAX_WISHES: usize = 32;
const FILE_BYTES: usize = 8 * 1024;
const ID_BYTES: usize = 200;
const EMOJI_BYTES: usize = 64;

/// Desktop's six quick reactions (`QUICK_REACTIONS`).
const QUICK: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];
/// Desktop's emoji for a bot chat (`BOT_EMOJI`): the everyday ones of a messaging app.
const BOT_EMOJI: [&str; 40] = [
    "😀", "😂", "🙂", "😉", "😍", "🥰", "😎", "🤔", "😅", "😬", "🙃", "😴", "😮", "😢", "😡", "🤯",
    "👍", "👎", "👌", "🙏", "👏", "🙌", "💪", "👋", "❤️", "🔥", "✅", "❌", "⭐", "🎉", "💡", "⚠️",
    "☕", "🍕", "🌧️", "☀️", "📌", "📎", "🗓️", "⏰",
];

pub(super) const NOT_REACTABLE: &str = "Only the bot's messages take a reaction.";
const NOT_SAVED: &str = "The reaction couldn't be saved on this phone.";
const TOO_MANY: &str =
    "Too many reactions are waiting to be sent. Try again when this computer is back.";

/// The six reactions a bot message offers first, as desktop shows them.
#[uniffi::export]
pub fn bot_quick_reactions() -> Vec<String> {
    QUICK.iter().map(|emoji| (*emoji).to_owned()).collect()
}

/// Every emoji a bot message offers after "More reactions", as desktop's grid.
#[uniffi::export]
pub fn bot_reaction_emoji() -> Vec<String> {
    BOT_EMOJI.iter().map(|emoji| (*emoji).to_owned()).collect()
}

/// What picking [picked] sets on a message reacted with [current]: it, or none when it is the reaction already there.
#[uniffi::export]
pub fn reaction_toggled(current: Option<String>, picked: String) -> Option<String> {
    (current.as_deref() != Some(picked.as_str())).then_some(picked)
}

/// One emoji as the computer takes it: a few code points of pictographs and their joiners, no words or spaces. The
/// computer checks it fully.
fn is_reaction(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= EMOJI_BYTES
        && text.chars().count() <= 16
        && !text.is_ascii()
        && text.chars().all(|ch| {
            !ch.is_whitespace()
                && !ch.is_control()
                && (!ch.is_ascii() || matches!(ch, '#' | '*' | '0'..='9'))
        })
}

/// The owner's reaction on a chat row. Only the bot's messages take one.
pub(super) fn reaction_of(message: &Value) -> Option<String> {
    if message["author"] != "bot" {
        return None;
    }
    message["reaction"]
        .as_str()
        .filter(|emoji| is_reaction(emoji))
        .map(str::to_owned)
}

/// The computer takes reactions from this phone: it may chat with the bot and it lists `bots.chat.react`.
pub(super) fn can_react(info: &Value, can_send: bool) -> bool {
    can_send && info["bots"][WIRE].as_u64().unwrap_or(0) >= 1
}

pub(super) fn valid(emoji: Option<&str>) -> bool {
    emoji.is_none_or(is_reaction)
}

/// A reaction the owner picked for a message: saved, and sent once.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Wish {
    message: String,
    emoji: Option<String>,
    request: String,
    /// It may have left the phone: it is never sent again.
    #[serde(default)]
    dispatched: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    version: u32,
    wishes: Vec<Wish>,
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    /// Not sent yet.
    Waiting,
    /// On its way now.
    Sending,
    /// Sent, and its reply was lost: the chat's stream says how it ended.
    Lost,
    /// The computer set this; shown until the chat's stream shows it too.
    Confirmed(Option<String>),
}

#[derive(Clone, Debug)]
struct Entry {
    wish: Wish,
    phase: Phase,
    /// The chat's view revision when its stream last brought this message's row after the wish was sent.
    seen: Option<u64>,
}

/// How a send ended.
enum Outcome {
    Applied(Option<String>),
    Refused(MobileActionFailure),
    Lost,
}

/// The reactions of one bot chat on one computer that wait or are on their way, kept in one small file.
pub(super) struct Reactions {
    path: PathBuf,
    entries: Mutex<Vec<Entry>>,
    /// A refusal no caller waits for, shown in the chat until the next reaction.
    notice: Mutex<Option<MobileActionFailure>>,
    /// Requests whose caller waits for the answer, and the refusals for them.
    awaited: Mutex<HashSet<String>>,
    outcomes: Mutex<HashMap<String, MobileActionFailure>>,
    pub(super) changed: watch::Sender<u64>,
    busy: tokio::sync::Mutex<()>,
    /// Its computer was forgotten: it holds nothing and never writes again, so a send still on its way can't bring the
    /// file back.
    forgotten: AtomicBool,
}

type Open = HashMap<PathBuf, Weak<Reactions>>;
/// Every chat's reactions some screen has open.
static OPEN: OnceLock<Mutex<Open>> = OnceLock::new();

/// Drops the reactions of a computer being forgotten, before its folder goes: none is sent or saved after this.
pub(crate) fn forget_reactions(sandbox: &Path, computer: &str) {
    let root = super::send::outbox_root(sandbox, computer);
    let mut open = OPEN.get_or_init(Mutex::default).lock().unwrap();
    open.retain(|path, held| {
        if !path.starts_with(&root) {
            return held.strong_count() > 0;
        }
        if let Some(reactions) = held.upgrade() {
            reactions.forget();
        }
        false
    });
}

impl Reactions {
    /// The chat's reactions, shared by every screen that has it open.
    pub(super) fn shared(sandbox: &Path, computer: &str, bot: &str) -> Arc<Self> {
        let digest = Sha256::digest(bot.as_bytes());
        let name: String = digest[..16]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let path =
            super::send::outbox_root(sandbox, computer).join(format!("reactions-{name}.json"));
        let mut open = OPEN.get_or_init(Mutex::default).lock().unwrap();
        open.retain(|_, held| held.strong_count() > 0);
        if let Some(held) = open.get(&path).and_then(Weak::upgrade) {
            return held;
        }
        let reactions = Arc::new(Self::open(path.clone()));
        open.insert(path, Arc::downgrade(&reactions));
        reactions
    }

    fn open(path: PathBuf) -> Self {
        let entries = load(&path)
            .into_iter()
            .map(|wish| Entry {
                phase: if wish.dispatched {
                    Phase::Lost
                } else {
                    Phase::Waiting
                },
                wish,
                seen: None,
            })
            .collect();
        Self {
            path,
            entries: Mutex::new(entries),
            notice: Mutex::new(None),
            awaited: Mutex::new(HashSet::new()),
            outcomes: Mutex::new(HashMap::new()),
            changed: watch::channel(0).0,
            busy: tokio::sync::Mutex::new(()),
            forgotten: AtomicBool::new(false),
        }
    }

    fn forget(&self) {
        let mut entries = self.entries.lock().unwrap();
        self.forgotten.store(true, Ordering::SeqCst);
        entries.clear();
        drop(entries);
        *self.notice.lock().unwrap() = None;
        self.bump();
    }

    /// Writes the wishes to keep, unless the computer was forgotten. Call it holding `entries`, which `forget` takes too.
    fn store(&self, entries: &[Entry]) -> io::Result<()> {
        if self.forgotten.load(Ordering::SeqCst) {
            return Err(io::Error::other("forgotten"));
        }
        save(&self.path, entries)
    }

    fn bump(&self) {
        self.changed.send_modify(|count| *count += 1);
    }

    /// Saves the owner's wish for a message: it replaces one for the same message not sent yet. Returns its request ID.
    pub(super) fn wish(
        &self,
        message: &str,
        emoji: Option<&str>,
    ) -> Result<String, MobileActionFailure> {
        if message.is_empty() || message.len() > ID_BYTES || !valid(emoji) {
            return Err(failure(CallFailureKind::DidNotAnswer, NOT_REACTABLE));
        }
        let request = rpc::request_id().map_err(MobileActionFailure::from)?;
        let wish = Wish {
            message: message.to_owned(),
            emoji: emoji.map(str::to_owned),
            request: request.clone(),
            dispatched: false,
        };
        let mut entries = self.entries.lock().unwrap();
        let mut next = entries.clone();
        match next
            .iter_mut()
            .find(|entry| entry.phase == Phase::Waiting && entry.wish.message == message)
        {
            Some(waiting) => waiting.wish = wish,
            None => {
                if next.iter().filter(|entry| kept(entry)).count() >= MAX_WISHES {
                    return Err(failure(CallFailureKind::Busy, TOO_MANY));
                }
                next.push(Entry {
                    wish,
                    phase: Phase::Waiting,
                    seen: None,
                });
            }
        }
        self.store(&next)
            .map_err(|_| failure(CallFailureKind::DidNotAnswer, NOT_SAVED))?;
        *entries = next;
        drop(entries);
        *self.notice.lock().unwrap() = None;
        self.bump();
        Ok(request)
    }

    /// The next wish to send: the oldest not sent yet, for a message with none on its way.
    fn next_to_send(&self) -> Option<Wish> {
        let entries = self.entries.lock().unwrap();
        entries
            .iter()
            .find(|entry| {
                entry.phase == Phase::Waiting
                    && !entries.iter().any(|other| {
                        other.phase == Phase::Sending && other.wish.message == entry.wish.message
                    })
            })
            .map(|entry| entry.wish.clone())
    }

    /// Marks a wish sent, on disk first: after this it is never sent again.
    fn claim(&self, request: &str) -> io::Result<()> {
        let mut entries = self.entries.lock().unwrap();
        let mut next = entries.clone();
        let entry = next
            .iter_mut()
            .find(|entry| entry.wish.request == request && entry.phase == Phase::Waiting)
            .ok_or_else(|| io::Error::other("no such wish"))?;
        entry.wish.dispatched = true;
        entry.phase = Phase::Sending;
        self.store(&next)?;
        *entries = next;
        Ok(())
    }

    fn finish(&self, request: &str, outcome: Outcome) {
        let mut entries = self.entries.lock().unwrap();
        let Some(at) = entries
            .iter()
            .position(|entry| entry.wish.request == request)
        else {
            return;
        };
        match outcome {
            Outcome::Applied(reaction) => entries[at].phase = Phase::Confirmed(reaction),
            Outcome::Lost => entries[at].phase = Phase::Lost,
            Outcome::Refused(refusal) => {
                entries.remove(at);
                if self.awaited.lock().unwrap().contains(request) {
                    let mut outcomes = self.outcomes.lock().unwrap();
                    if outcomes.len() >= MAX_WISHES {
                        outcomes.clear();
                    }
                    outcomes.insert(request.to_owned(), refusal);
                } else {
                    *self.notice.lock().unwrap() = Some(refusal);
                }
            }
        }
        // A failed write leaves it marked sent on disk: after a restart the stream settles it.
        let _ = self.store(&entries);
        drop(entries);
        self.bump();
    }

    /// The chat's stream brought this message's row; its view's revision is `at` before the row shows. It settles a
    /// wish the computer answered or whose answer was lost; a row that came while one was on its way may be older.
    pub(super) fn seen(&self, message: &str, at: u64) {
        for entry in self.entries.lock().unwrap().iter_mut() {
            if entry.wish.message == message && settled_by_stream(entry) {
                entry.seen = Some(at);
            }
        }
    }

    /// The chat connected and its stream brought a whole new snapshot: it settles every wish the computer answered or
    /// whose answer was lost. A computer that doesn't take reactions from this phone never gets the waiting ones, so
    /// they go and the chat shows the computer's own.
    pub(super) fn connected(&self, at: u64, can_react: bool) {
        let mut entries = self.entries.lock().unwrap();
        for entry in entries.iter_mut() {
            if settled_by_stream(entry) {
                entry.seen = Some(at);
            }
        }
        if can_react || !entries.iter().any(|entry| entry.phase == Phase::Waiting) {
            return;
        }
        entries.retain(|entry| entry.phase != Phase::Waiting);
        let _ = self.store(&entries);
        drop(entries);
        self.bump();
    }

    /// Drops what the chat now shows from its computer. Returns whether anything went.
    pub(super) fn settle(&self, raw: &MobileBotView) -> bool {
        let mut entries = self.entries.lock().unwrap();
        let before = entries.len();
        settle(&mut entries, raw);
        if entries.len() == before {
            return false;
        }
        let _ = self.store(&entries);
        drop(entries);
        self.bump();
        true
    }

    /// The chat as the owner expects it: each wish shown on its message, and a refusal nobody waited for.
    pub(super) fn show(&self, view: &mut MobileBotView) {
        overlay(&self.entries.lock().unwrap(), view);
        view.reaction_failure = self.notice.lock().unwrap().clone();
    }

    pub(super) fn has_waiting(&self) -> bool {
        self.entries
            .lock()
            .unwrap()
            .iter()
            .any(|entry| entry.phase == Phase::Waiting)
    }

    pub(super) fn wait_for(&self, request: &str) {
        self.awaited.lock().unwrap().insert(request.to_owned());
    }

    /// The refusal of a request its caller waited for, if it was refused.
    pub(super) fn take_outcome(&self, request: &str) -> Option<MobileActionFailure> {
        self.awaited.lock().unwrap().remove(request);
        self.outcomes.lock().unwrap().remove(request)
    }
}

fn settled_by_stream(entry: &Entry) -> bool {
    matches!(entry.phase, Phase::Lost | Phase::Confirmed(_))
}

/// Wishes still kept on disk: all but those the computer confirmed.
fn kept(entry: &Entry) -> bool {
    !matches!(entry.phase, Phase::Confirmed(_))
}

fn load(path: &Path) -> Vec<Wish> {
    let mut bytes = Vec::new();
    let read = fs::File::open(path)
        .and_then(|file| file.take(FILE_BYTES as u64 + 1).read_to_end(&mut bytes));
    if read.is_err() || bytes.len() > FILE_BYTES {
        return Vec::new();
    }
    let Ok(saved) = serde_json::from_slice::<Saved>(&bytes) else {
        return Vec::new();
    };
    if saved.version != 1 {
        return Vec::new();
    }
    let mut wishes: Vec<Wish> = saved
        .wishes
        .into_iter()
        .filter(|wish| {
            !wish.message.is_empty()
                && wish.message.len() <= ID_BYTES
                && wish.request.len() <= ID_BYTES
                && valid(wish.emoji.as_deref())
        })
        .collect();
    wishes.truncate(MAX_WISHES);
    wishes
}

fn save(path: &Path, entries: &[Entry]) -> io::Result<()> {
    let wishes: Vec<Wish> = entries
        .iter()
        .filter(|entry| kept(entry))
        .map(|entry| entry.wish.clone())
        .collect();
    if wishes.is_empty() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let bytes = serde_json::to_vec(&Saved { version: 1, wishes }).map_err(io::Error::other)?;
    if bytes.len() > FILE_BYTES {
        return Err(io::Error::other("too many reactions"));
    }
    write_atomic(path, &bytes).map_err(|error| io::Error::other(error.to_string()))
}

/// Drops the sent wishes the chat now shows from its computer: a confirmed one once its row shows it or the stream
/// brought the row again, and one whose reply was lost once the stream brought its row (or a new snapshot).
fn settle(entries: &mut Vec<Entry>, raw: &MobileBotView) {
    entries.retain(|entry| {
        let row = raw
            .messages
            .iter()
            .find(|message| message.id == entry.wish.message);
        let shown_again = entry.seen.is_some_and(|at| raw.revision > at);
        match &entry.phase {
            Phase::Waiting | Phase::Sending => true,
            Phase::Confirmed(reaction) => {
                !shown_again && row.is_some_and(|row| row.reaction != *reaction)
            }
            Phase::Lost => !shown_again && row.is_none_or(|row| row.reaction != entry.wish.emoji),
        }
    });
}

/// Shows the newest wish for each bot message on it: dimmed until the computer has set it.
fn overlay(entries: &[Entry], view: &mut MobileBotView) {
    for message in view.messages.iter_mut().filter(|message| !message.owner) {
        let Some(entry) = entries
            .iter()
            .rev()
            .find(|entry| entry.wish.message == message.id)
        else {
            continue;
        };
        match &entry.phase {
            Phase::Confirmed(reaction) => {
                message.reaction = reaction.clone();
                message.reaction_pending = false;
            }
            _ => {
                message.reaction = entry.wish.emoji.clone();
                message.reaction_pending = true;
            }
        }
    }
}

fn failure(kind: CallFailureKind, reason: &str) -> MobileActionFailure {
    MobileActionFailure {
        kind,
        reason: reason.into(),
    }
}

fn definitive_refusal(error: &RpcError) -> bool {
    matches!(error, RpcError::Refused { code, .. }
        if !matches!(code.as_str(), "outcome_uncertain" | "computer_outcome_uncertain" | "deadline_exceeded" | "peer_offline" | "internal"))
}

/// Sends the chat's waiting reactions in order while its computer answers. Each goes out at most once.
pub(super) async fn deliver(
    reactions: Arc<Reactions>,
    sessions: Arc<MobileSessions>,
    computer: String,
    bot: String,
) {
    let _busy = reactions.busy.lock().await;
    while let Some(wish) = reactions.next_to_send() {
        if !send(&reactions, &sessions, &computer, &bot, &wish).await {
            // Not sent: the computer can't be reached now. It goes when the chat is back.
            return;
        }
    }
}

/// Sends one wish. False when it never left this phone.
async fn send(
    reactions: &Reactions,
    sessions: &MobileSessions,
    computer: &str,
    bot: &str,
    wish: &Wish,
) -> bool {
    let claimed = AtomicBool::new(false);
    let result = sessions
        .call_app_for(computer, true, Duration::from_secs(20), |app| {
            let claimed = &claimed;
            async move {
                Ok(dispatch(
                    reactions,
                    wish,
                    claimed,
                    || rpc::open_lane("mousse.botrpc", &app.transport),
                    |channel| {
                        let params =
                            json!({"botId":bot,"messageId":wish.message,"emoji":wish.emoji});
                        let mut header = rpc::call_header(&wish.request, WIRE, params, 12_000);
                        header["idem"] = format!("{WIRE}:{}", wish.request).into();
                        rpc::exchange_in(channel, header)
                    },
                )
                .await)
            }
        })
        .await;
    match result {
        Ok(sent) => sent,
        // The call ran out of time: on its way only if it was marked sent.
        Err(_) if claimed.load(Ordering::SeqCst) => {
            reactions.finish(&wish.request, Outcome::Lost);
            true
        }
        Err(_) => false,
    }
}

/// Opens the call's stream, then marks the wish sent on disk, then sends it, and settles it by the answer. A stream that
/// doesn't open leaves it unsent for the next connection. False when it never left this phone.
async fn dispatch<C, Open, Opened, Send, Sent>(
    reactions: &Reactions,
    wish: &Wish,
    claimed: &AtomicBool,
    open: Open,
    send: Send,
) -> bool
where
    Open: FnOnce() -> Opened,
    Opened: std::future::Future<Output = Result<C, RpcError>>,
    Send: FnOnce(C) -> Sent,
    Sent: std::future::Future<Output = Result<Value, RpcError>>,
{
    let Ok(channel) = open().await else {
        return false;
    };
    if reactions.claim(&wish.request).is_err() {
        reactions.finish(
            &wish.request,
            Outcome::Refused(failure(CallFailureKind::DidNotAnswer, NOT_SAVED)),
        );
        return false;
    }
    claimed.store(true, Ordering::SeqCst);
    let outcome = match send(channel).await {
        Ok(reply) => {
            let row = &reply["message"];
            if row["id"].as_str() == Some(wish.message.as_str()) {
                Outcome::Applied(reaction_of(row))
            } else {
                Outcome::Lost
            }
        }
        Err(error) if definitive_refusal(&error) => {
            Outcome::Refused(MobileActionFailure::from(error))
        }
        Err(_) => Outcome::Lost,
    };
    reactions.finish(&wish.request, outcome);
    true
}

#[cfg(test)]
#[path = "bot_reactions_tests.rs"]
mod tests;
