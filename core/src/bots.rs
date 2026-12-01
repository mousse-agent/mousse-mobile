use super::{
    bot_cards::{Answers, MobileBotCard, MobileBotCardKind, FULL_NEEDED},
    bot_reactions::{can_react, deliver, reaction_of, Reactions, NOT_REACTABLE},
    lists::has_stream,
    records::{Assembler, Binding, Cursor},
    rpc::{self, RpcError},
    thread::limited,
    Channel,
};
use crate::{cache, pairing::runtime, perf::Timer, CallFailureKind, MobileSessions, PairingError};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{sync::watch, time};

/// Bot chats read ahead after the bots, once the thread list is live.
const PREFETCH_CHATS: usize = 2;
/// Bots and their chats are read ahead at most this often per computer.
const PREFETCH_EVERY: Duration = Duration::from_secs(600);
/// A changed view is written to the cache after it settles this long.
const SAVE_AFTER: Duration = Duration::from_secs(1);

static PREFETCHED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
/// Faces checked with the computer since the app started.
static FACES_CHECKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

const MAX_BOTS: usize = 256;
const MAX_MESSAGES: usize = 200;
const TEXT_BYTES: usize = 24 * 1024;

#[derive(Clone, Debug, PartialEq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileBotRow {
    pub id: String,
    pub name: String,
    pub colour: u32,
    pub appearance: String,
    pub face_layers: Vec<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    /// Desktop's state word for the bot (`working`, `needs_you`, `stuck`, `paused`, `idle`); `status` is its line.
    pub state: Option<String>,
    /// How its last run ended (`ok`, `failed`, `stopped`): the phone plays desktop's happy moment after a good one.
    pub last_outcome: Option<String>,
    /// Its `face.png` is the desktop's own drawing of its look (`facePicture.key` is set), which the phone draws live
    /// from the look instead; any other picture is shown as it is.
    pub face_drawn: bool,
    /// Its messages this phone's owner has not read yet.
    #[uniffi(default)]
    pub unread: u32,
    /// The chat's newest message, one line, and when it was written (Unix milliseconds).
    #[uniffi(default)]
    pub last_text: Option<String>,
    #[uniffi(default)]
    pub last_at: Option<i64>,
    /// The newest message is the owner's own.
    #[uniffi(default)]
    pub last_from_owner: bool,
    /// An ask or question waits for the owner.
    #[uniffi(default)]
    pub needs_owner: bool,
    /// The usage of the provider the bot talks on, as its computer reads it (its chat stream only).
    #[uniffi(default)]
    pub usage: Option<super::MobileTalkUsage>,
}

#[derive(Clone, Debug, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileBotMessage {
    pub id: String,
    pub owner: bool,
    pub text: String,
    pub placeholder: Option<String>,
    /// Pictures and files the message shows: the owner's attachments, files a tool saved, and pictures in its words.
    pub media: Vec<super::thread_media::MobileMedia>,
    pub send_keys: Vec<String>,
    /// An ask, question or held action this phone can answer.
    pub card: Option<MobileBotCard>,
    /// The earlier message this one replies to, as the bot's computer quotes it (desktop's `replyTo`).
    #[serde(default)]
    #[uniffi(default)]
    pub reply_to: Option<MobileBotQuote>,
    /// The owner's reaction on a bot's message (desktop's `reaction`), one emoji; never on the owner's own.
    #[serde(default)]
    #[uniffi(default)]
    pub reaction: Option<String>,
    /// The reaction shown is the owner's latest wish, not yet set on the computer.
    #[serde(default)]
    #[uniffi(default)]
    pub reaction_pending: bool,
    /// The cards the bot showed with it (`show_card`), and Mousse's own, drawn on the phone.
    #[serde(default)]
    #[uniffi(default)]
    pub cards: Vec<super::MobileShowCard>,
    /// The applets it published, read from the computer when shown.
    #[serde(default)]
    #[uniffi(default)]
    pub applets: Vec<super::MobileAppletRef>,
}

/// The message a bot chat message replies to: its id, whose it is and its first line (desktop's `BotChatQuote`).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileBotQuote {
    pub id: String,
    /// The owner wrote it; else the bot did.
    pub owner: bool,
    /// Its first line, at most 160 characters; empty for a message of files alone.
    pub text: String,
    /// It was removed: the quote shows that, and has nothing to go to.
    pub gone: bool,
}

impl MobileBotQuote {
    pub(super) fn parse(value: &Value) -> Option<Self> {
        let id = value["id"]
            .as_str()
            .filter(|id| !id.is_empty() && id.len() <= 200)?;
        Some(Self {
            id: id.to_owned(),
            owner: value["author"] == "owner",
            text: limited(value["text"].as_str().unwrap_or_default(), 1024),
            gone: value["gone"] == true,
        })
    }
}

#[derive(Clone, Default, Debug, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileBotView {
    pub revision: u64,
    pub loaded: bool,
    pub can_send: bool,
    pub can_attach: bool,
    pub bots: Vec<MobileBotRow>,
    pub messages: Vec<MobileBotMessage>,
    pub reply: Option<String>,
    pub activity: Option<String>,
    /// One bot's chat: what the bot does now, for its panel (`bot_panel.rs`). Absent in the bots list.
    /// Not kept in the cache: it is what the bot does at this moment.
    #[serde(skip)]
    pub live: Option<super::MobileBotLive>,
    #[serde(skip)]
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
    /// The bot's messages take the owner's reaction here: the chat sends and its computer lists `bots.chat.react`.
    /// Kept through a dropped connection, when reactions wait on the phone.
    #[serde(default)]
    #[uniffi(default)]
    pub can_react: bool,
    /// A reaction sent while no one waited for it (after the chat came back) that the computer refused.
    #[serde(skip)]
    #[uniffi(default)]
    pub reaction_failure: Option<super::MobileActionFailure>,
}

#[derive(uniffi::Object)]
pub struct MobileBots {
    sessions: Arc<MobileSessions>,
    computer: String,
    bot: Option<String>,
    answers: Answers,
    /// The chat's reactions that wait or are on their way. Absent in the bots list.
    reactions: Option<Arc<Reactions>>,
    updates: watch::Receiver<MobileBotView>,
    stop: watch::Sender<bool>,
}

#[uniffi::export]
impl MobileBots {
    #[uniffi::constructor]
    pub fn new(
        sessions: Arc<MobileSessions>,
        computer: String,
        bot: Option<String>,
    ) -> Result<Arc<Self>, PairingError> {
        let action = if bot.is_some() {
            "open bot chat"
        } else {
            "bots list"
        };
        Self::start(sessions, computer, bot, action)
    }

    pub fn current(&self) -> MobileBotView {
        self.updates.borrow().clone()
    }

    pub async fn next(&self, after: u64) -> MobileBotView {
        let mut updates = self.updates.clone();
        let _ = updates.wait_for(|state| state.revision > after).await;
        let state = updates.borrow().clone();
        state
    }

    pub async fn face(self: Arc<Self>, bot: String) -> Option<Vec<u8>> {
        let key = {
            let view = self.updates.borrow();
            let row = view.bots.iter().find(|row| row.id == bot)?;
            face_key(row)
        };
        // A face kept from before shows at once. It is checked with the computer once
        // per app start, in the background, and the next showing uses what it says.
        if let Some(bytes) = cache::read_bytes(&self.computer, "face", &key)
            .filter(|bytes| bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
        {
            let first = FACES_CHECKED
                .lock()
                .unwrap()
                .get_or_insert_with(HashSet::new)
                .insert(format!("{}\0{key}", self.computer));
            if first {
                runtime().ok()?.spawn(async move {
                    if let Some(fresh) = self.fetch_face(&bot).await {
                        cache::write_bytes(&self.computer, "face", &key, &fresh);
                    }
                });
            }
            return Some(bytes);
        }
        runtime()
            .ok()?
            .spawn(async move {
                let bytes = self.fetch_face(&bot).await?;
                cache::write_bytes(&self.computer, "face", &key, &bytes);
                Some(bytes)
            })
            .await
            .ok()
            .flatten()
    }

    pub fn stop(&self) {
        self.stop.send_replace(true);
    }

    /// Answer an ask, question or held action shown in this chat, once.
    pub async fn answer(&self, card: String, choice: String) -> Option<super::MobileActionFailure> {
        let bot = self.bot.as_deref()?;
        let shown = self
            .updates
            .borrow()
            .messages
            .iter()
            .find_map(|message| message.card.clone().filter(|shown| shown.id == card));
        let Some(shown) = shown else {
            return Some(super::MobileActionFailure {
                kind: CallFailureKind::DidNotAnswer,
                reason: "This was already answered.".into(),
            });
        };
        self.answers
            .answer(&self.sessions, &self.computer, bot, &shown, &choice)
            .await
            .err()
    }

    /// Sets the owner's reaction on a bot's message, or takes it off with none. It shows at once, dimmed until the
    /// computer has it; while the computer can't be reached it waits on this phone and goes when the chat is back.
    /// Returns why it can't be set, or the computer's refusal when it was sent now.
    pub async fn react(
        &self,
        message: String,
        emoji: Option<String>,
    ) -> Option<super::MobileActionFailure> {
        let refused = |kind, reason: &str| {
            Some(super::MobileActionFailure {
                kind,
                reason: reason.into(),
            })
        };
        let (Some(bot), Some(reactions)) = (self.bot.clone(), self.reactions.clone()) else {
            return refused(CallFailureKind::DidNotAnswer, NOT_REACTABLE);
        };
        {
            let view = self.updates.borrow();
            if !view.can_react {
                return refused(
                    CallFailureKind::UpdateNeeded,
                    "This computer doesn’t take reactions from phones yet.",
                );
            }
            match view.messages.iter().find(|row| row.id == message) {
                Some(row) if !row.owner => {}
                _ => return refused(CallFailureKind::DidNotAnswer, NOT_REACTABLE),
            }
        }
        let request = match reactions.wish(&message, emoji.as_deref()) {
            Ok(request) => request,
            Err(failure) => return Some(failure),
        };
        reactions.wait_for(&request);
        if let Ok(rt) = runtime() {
            let _ = rt
                .spawn(deliver(
                    reactions.clone(),
                    self.sessions.clone(),
                    self.computer.clone(),
                    bot,
                ))
                .await;
        }
        reactions.take_outcome(&request)
    }
}

impl MobileBots {
    fn start(
        sessions: Arc<MobileSessions>,
        computer: String,
        bot: Option<String>,
        action: &str,
    ) -> Result<Arc<Self>, PairingError> {
        let timer = Timer::start(
            action,
            &crate::perf::short(bot.as_deref().unwrap_or(&computer)),
        );
        let (kind, id) = cache_key(bot.as_deref());
        let (send, raw) = watch::channel(MobileBotView::default());
        let (shown, updates) = watch::channel(MobileBotView::default());
        let reactions = bot
            .as_deref()
            .map(|bot| Reactions::shared(&sessions.identity.sandbox, &computer, bot));
        if let Some(mut view) = cache::read::<MobileBotView>(&computer, kind, id) {
            // Shown until the computer answers: nothing here can be sent or answered.
            view.loaded = true;
            view.can_send = false;
            view.can_attach = false;
            view.reply = None;
            view.activity = None;
            view.failure = None;
            view.reason = None;
            view.reaction_failure = None;
            for card in view.messages.iter_mut().filter_map(|row| row.card.as_mut()) {
                card.choices.clear();
            }
            publish(&send, view);
            timer.mark("cache");
            timer.note("cache hit");
        }
        // What the cache showed, with the reactions waiting on this phone, shows at once.
        let mut first = raw.borrow().clone();
        if let Some(reactions) = &reactions {
            reactions.show(&mut first);
        }
        publish(&shown, first);
        let (stop, cancelled) = watch::channel(false);
        let rt = runtime()?;
        rt.spawn(keep(raw.clone(), computer.clone(), bot.clone(), timer));
        rt.spawn(show(
            raw,
            shown,
            Delivery {
                reactions: reactions.clone(),
                sessions: sessions.clone(),
                computer: computer.clone(),
                bot: bot.clone(),
            },
            cancelled.clone(),
        ));
        rt.spawn(run(
            sessions.clone(),
            computer.clone(),
            bot.clone(),
            send,
            cancelled,
            reactions.clone(),
        ));
        Ok(Arc::new(Self {
            sessions,
            computer,
            bot,
            answers: Answers::default(),
            reactions,
            updates,
            stop,
        }))
    }

    async fn fetch_face(&self, bot: &str) -> Option<Vec<u8>> {
        let bot = bot.to_owned();
        self.sessions
            .call_app_for(
                &self.computer,
                false,
                Duration::from_secs(15),
                |app| async move { Ok(read_face(&app, &bot).await) },
            )
            .await
            .ok()
            .flatten()
    }
}

fn cache_key(bot: Option<&str>) -> (&'static str, &str) {
    match bot {
        Some(bot) => ("bot", bot),
        None => ("bots", ""),
    }
}

/// A face is kept per look: a new look is a new file.
fn face_key(row: &MobileBotRow) -> String {
    format!(
        "{}\0{}\0{}\0{}\0{}",
        row.id,
        row.appearance,
        row.face_layers.join("\u{1}"),
        row.colour,
        row.face_drawn
    )
}

struct Delivery {
    reactions: Option<Arc<Reactions>>,
    sessions: Arc<MobileSessions>,
    computer: String,
    bot: Option<String>,
}

/// Show the chat as its computer has it with the owner's reactions on it, and send the waiting ones each time the
/// chat is back.
async fn show(
    mut raw: watch::Receiver<MobileBotView>,
    shown: watch::Sender<MobileBotView>,
    delivery: Delivery,
    mut stop: watch::Receiver<bool>,
) {
    let mut changes = delivery
        .reactions
        .as_ref()
        .map(|reactions| reactions.changed.subscribe());
    let mut live = false;
    loop {
        let mut view = raw.borrow_and_update().clone();
        if let Some(changes) = changes.as_mut() {
            changes.borrow_and_update();
        }
        if let (Some(reactions), Some(bot)) = (&delivery.reactions, &delivery.bot) {
            reactions.settle(&view);
            let now = view.loaded && view.failure.is_none() && view.can_send && view.can_react;
            if now && !live && reactions.has_waiting() {
                tokio::spawn(deliver(
                    reactions.clone(),
                    delivery.sessions.clone(),
                    delivery.computer.clone(),
                    bot.clone(),
                ));
            }
            live = now;
            reactions.show(&mut view);
        }
        publish(&shown, view);
        let reactions = async {
            match changes.as_mut() {
                Some(changes) => changes.changed().await.is_ok(),
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = stop.changed() => return,
            changed = raw.changed() => if changed.is_err() { return },
            _ = reactions => {},
        }
    }
}

/// Write each settled live view to the cache, and time the first one.
async fn keep(
    mut updates: watch::Receiver<MobileBotView>,
    computer: String,
    bot: Option<String>,
    timer: Timer,
) {
    let mut timer = Some(timer);
    let (kind, id) = cache_key(bot.as_deref());
    // What the cache showed is not news.
    updates.borrow_and_update();
    while updates.changed().await.is_ok() {
        let shown = updates.borrow().clone();
        if shown.loaded && shown.failure.is_none() {
            if let Some(timer) = timer.take() {
                timer.mark("first content");
                timer.mark("live");
            }
        } else if shown.failure.is_some() {
            // A computer that refuses this phone keeps nothing on it.
            if shown.failure == Some(CallFailureKind::AccessDenied) {
                let _ = cache::clear(&computer);
            }
            continue;
        }
        time::sleep(SAVE_AFTER).await;
        let view = updates.borrow_and_update().clone();
        if view.loaded && view.failure.is_none() {
            cache::write(&computer, kind, id, &view);
        }
    }
}

/// Read the bots and the first few bot chats ahead into the cache, at most every
/// few minutes per computer.
pub(super) async fn prefetch(sessions: Arc<MobileSessions>, computer: String) {
    {
        let mut last = PREFETCHED.lock().unwrap();
        let last = last.get_or_insert_with(HashMap::new);
        if last
            .get(&computer)
            .is_some_and(|at| at.elapsed() < PREFETCH_EVERY)
        {
            return;
        }
        last.insert(computer.clone(), Instant::now());
    }
    let settled = |bots: Arc<MobileBots>| async move {
        let mut updates = bots.updates.clone();
        let seeded = updates.borrow().revision;
        let _ = time::timeout(
            Duration::from_secs(20),
            updates
                .wait_for(|view| view.failure.is_some() || (view.loaded && view.revision > seeded)),
        )
        .await;
        let view = updates.borrow().clone();
        // Let the cache writer see the settled view before the reader stops.
        time::sleep(SAVE_AFTER + Duration::from_millis(200)).await;
        (bots, view)
    };
    let Ok(list) = MobileBots::start(sessions.clone(), computer.clone(), None, "prefetch bots")
    else {
        return;
    };
    let (list, view) = settled(list).await;
    if view.failure.is_some() {
        return;
    }
    for row in view.bots.iter() {
        let _ = list.clone().face(row.id.clone()).await;
    }
    drop(list);
    for row in view.bots.iter().take(PREFETCH_CHATS) {
        let Ok(chat) = MobileBots::start(
            sessions.clone(),
            computer.clone(),
            Some(row.id.clone()),
            "prefetch bot chat",
        ) else {
            return;
        };
        let _ = settled(chat).await;
    }
}

pub(super) async fn read_face(app: &super::AppConnection, bot: &str) -> Option<Vec<u8>> {
    use base64ct::{Base64, Encoding};
    let mut bytes = Vec::new();
    let mut expected = None;
    loop {
        let page = rpc::bot(
            &app.transport,
            "bots.chat.file",
            json!({"botId":bot,"path":"face.png","offset":bytes.len()}),
        )
        .await
        .ok()?;
        let size = page["size"]
            .as_u64()
            .filter(|size| (1..=2 * 1024 * 1024).contains(size))? as usize;
        if *expected.get_or_insert(size) != size
            || page["offset"].as_u64() != Some(bytes.len() as u64)
            || page["mime"] != "image/png"
        {
            return None;
        }
        let part = Base64::decode_vec(page["dataB64"].as_str()?).ok()?;
        if part.len() != (size - bytes.len()).min(40 * 1024) {
            return None;
        }
        bytes.extend(part);
        if bytes.len() == size {
            return bytes.starts_with(b"\x89PNG\r\n\x1a\n").then_some(bytes);
        }
    }
}

impl Drop for MobileBots {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Whether this chat may send and attach, whether this device is at Full there, and whether it may react.
type Access = (bool, bool, Option<bool>, bool);

fn publish(send: &watch::Sender<MobileBotView>, mut view: MobileBotView) {
    view.revision = send.borrow().revision + 1;
    send.send_replace(view);
}

fn text(value: &Value, max: usize) -> Result<String, RpcError> {
    value
        .as_str()
        .map(|s| limited(s, max))
        .ok_or_else(RpcError::protocol)
}

pub(super) fn row(value: &Value) -> Result<MobileBotRow, RpcError> {
    let colour = match value["look"]["colour"].as_str() {
        Some("orange") => 0xff7414,
        Some("yellow") => 0xffc414,
        Some("green") => 0x22d36f,
        Some("teal") => 0x00b8a3,
        Some("blue") => 0x2b74ff,
        Some("purple") => 0x9150ff,
        Some("pink") => 0xff3d9e,
        _ => 0xff5245,
    };
    Ok(MobileBotRow {
        id: text(&value["id"], 128)?,
        name: text(&value["name"], 256)?,
        colour,
        appearance: limited(&value["look"].to_string(), 512),
        face_layers: face_layers(value),
        description: optional_text(&value["description"], 512),
        status: optional_text(&value["stateText"], 192),
        state: optional_text(&value["state"], 32),
        last_outcome: optional_text(&value["lastOutcome"], 16),
        face_drawn: value["facePicture"]["key"].is_string(),
        unread: value["unread"]
            .as_u64()
            .map_or(0, |count| count.min(9_999) as u32),
        last_text: value["last"]["text"]
            .as_str()
            .or_else(|| value["lastReply"].as_str())
            .map(one_line)
            .filter(|line| !line.is_empty()),
        last_at: super::lists::unix_ms(&value["last"]["at"]),
        last_from_owner: value["last"]["author"] == "owner",
        needs_owner: value["needsOwner"] == true,
        usage: super::usage::talk_usage(&value["talk"]["usage"]),
    })
}

/// The first line of a message, short enough for a list row.
fn one_line(text: &str) -> String {
    let line = text
        .split(['\n', '\r'])
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    limited(line, 280)
}

fn face_layers(bot: &Value) -> Vec<String> {
    fn selected<'a>(value: &'a Value, allowed: &[&str], fallback: &'a str) -> &'a str {
        value
            .as_str()
            .filter(|choice| allowed.contains(choice))
            .unwrap_or(fallback)
    }

    let look = &bot["look"];
    let kind = selected(&look["kind"], &["mousse"], "mouse");
    let state = selected(
        &bot["state"],
        &["working", "needs_you", "stuck", "paused"],
        "idle",
    );
    let colour = selected(
        &look["colour"],
        &[
            "orange", "yellow", "green", "teal", "blue", "purple", "pink",
        ],
        "coral",
    );
    let eyes = selected(
        &look["eyes"],
        &["round", "dot", "tall", "square", "heart", "star", "code"],
        "pill",
    );
    let accessory = selected(
        &look["accessory"],
        &[
            "headphones",
            "glasses",
            "beret",
            "goggles",
            "beanie",
            "cap",
            "crown",
            "bow_tie",
            "scarf",
            "chef_hat",
            "hood",
        ],
        "none",
    );
    let white = match look["eyeColour"].as_str() {
        Some("white") => true,
        Some("black") => false,
        _ => kind == "mousse" && !matches!(colour, "yellow" | "green"),
    };
    let ink = if white { "-white" } else { "" };
    let prefix = format!("{kind}-{state}");
    let mut layers = vec![format!("{prefix}-body-{colour}.webp")];
    let eyes = format!("{prefix}-eyes-{eyes}{ink}.webp");
    if kind == "mouse" {
        layers.push(eyes.clone());
    }
    if accessory != "none" {
        layers.push(format!("{prefix}-acc-{accessory}.webp"));
    }
    if kind == "mousse" {
        layers.push(eyes);
    }
    layers
}

fn optional_text(value: &Value, max: usize) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .map(|text| limited(text, max))
}

fn has_rows(value: &Value) -> bool {
    value.as_array().is_some_and(|rows| !rows.is_empty())
}

#[derive(Default)]
struct Projection {
    view: MobileBotView,
    messages: BTreeMap<u64, MobileBotMessage>,
    latest_bot_at: Option<String>,
    activation: Option<String>,
    live: Option<LiveReply>,
    finished: VecDeque<String>,
}

struct LiveReply {
    id: String,
    activation: Option<String>,
    text: String,
}

fn live_text(raw: &str) -> String {
    let mut words = String::new();
    for line in raw.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let fence = trimmed.trim_start_matches('`');
        let tilde = trimmed.trim_start_matches('~');
        if [
            (fence, trimmed.len() - fence.len()),
            (tilde, trimmed.len() - tilde.len()),
        ]
        .into_iter()
        .any(|(rest, width)| width >= 3 && rest.trim_start().starts_with("mousse-applet"))
        {
            break;
        }
        words.push_str(line);
    }
    let trimmed = words.trim();
    if trimmed.is_empty() || "[SILENT]".starts_with(&trimmed.to_ascii_uppercase()) {
        return String::new();
    }
    limited(words.trim_start(), TEXT_BYTES)
}

impl Projection {
    fn snapshot(&mut self, value: &Value, bot: Option<&str>) -> Result<(), RpcError> {
        let kind = if bot.is_some() {
            "mousse.bot"
        } else {
            "mousse.bots"
        };
        if value["kind"] != kind || value["version"] != 1 {
            return Err(RpcError::protocol());
        }
        let mut next = Self::default();
        next.view.loaded = true;
        if let Some(bot) = bot {
            if value["bot"]["id"] != bot {
                return Err(rpc::refusal(
                    &json!({"code":"forbidden","reason":"bot_unavailable"}),
                ));
            }
            next.view.bots.push(row(&value["bot"])?);
            next.view.activity = optional_text(&value["bot"]["activity"]["text"], 192);
            next.view.live = Some(super::bot_panel::live(&value["bot"]));
            next.activation = value["bot"]["chat"]["activationId"]
                .as_str()
                .map(str::to_owned);
            for message in value["page"]["messages"]
                .as_array()
                .ok_or_else(RpcError::protocol)?
            {
                next.message(message)?;
            }
        } else if value["grant"] == "off" {
            return Err(rpc::refusal(
                &json!({"code":"forbidden","reason":"bots_off"}),
            ));
        } else {
            next.view.bots = value["bots"]
                .as_array()
                .ok_or_else(RpcError::protocol)?
                .iter()
                .take(MAX_BOTS)
                .map(row)
                .collect::<Result<_, _>>()?;
            if value["emptyReason"] == "no_bots_shared" && next.view.bots.is_empty() {
                next.view.reason = Some("No bots shared with this phone.".into());
            }
        }
        *self = next;
        Ok(())
    }

    fn message(&mut self, value: &Value) -> Result<(), RpcError> {
        let seq = value["seq"].as_u64().ok_or_else(RpcError::protocol)?;
        let mut unavailable = Vec::new();
        let (cards, missed) = super::show_cards::cards(value);
        let applets = super::applets::bot_applets(value);
        // Applets and cards draw on the phone; one it can't draw, and an ask it can't answer, says where to open it.
        if has_rows(&value["applets"]) && applets.is_empty() {
            unavailable.push("Applet");
        }
        if missed
            || ["action", "ask", "question"]
                .iter()
                .any(|key| value.get(key).is_some_and(|v| !v.is_null()))
        {
            unavailable.push("Card");
        }
        let bot = self
            .view
            .bots
            .first()
            .map_or("This bot", |row| row.name.as_str());
        let bot_id = self
            .view
            .bots
            .first()
            .map(|row| row.id.clone())
            .unwrap_or_default();
        let card = MobileBotCard::parse(value, bot);
        if card.is_some() && !missed {
            unavailable.retain(|kind| *kind != "Card");
        }
        let placeholder = (!unavailable.is_empty())
            .then(|| format!("{} · Open on your computer", unavailable.join(", ")));
        let raw = value["text"].as_str().ok_or_else(RpcError::protocol)?;
        // The host appends a Markdown fallback after this UTF-16 offset. The native
        // transcript already renders its own placeholder for the referenced applet.
        let words = if placeholder.is_some()
            || card.is_some()
            || has_rows(&value["cards"])
            || has_rows(&value["applets"])
        {
            value["plainFrom"]
                .as_u64()
                .and_then(|offset| {
                    let mut units = 0;
                    raw.char_indices().find_map(|(index, ch)| {
                        let matches = units == offset;
                        units += ch.len_utf16() as u64;
                        matches.then_some(&raw[..index])
                    })
                })
                .unwrap_or(raw)
        } else {
            raw
        };
        if value["author"] == "bot" && value["kind"] != "error" {
            if let Some(at) = value["at"].as_str().filter(|at| {
                self.latest_bot_at
                    .as_deref()
                    .is_none_or(|prior| *at > prior)
            }) {
                self.latest_bot_at = Some(limited(at, 64));
            }
            if self.live.as_ref().is_some_and(|live| {
                live.activation
                    .as_deref()
                    .is_none_or(|id| value["activationId"].as_str() == Some(id))
            }) {
                self.finish_reply();
            }
        }
        self.messages.insert(
            seq,
            MobileBotMessage {
                id: text(&value["id"], 128)?,
                owner: value["author"] == "owner",
                text: limited(words, TEXT_BYTES),
                media: super::bot_media::bot_media(
                    value,
                    words,
                    &bot_id,
                    &super::show_cards::gallery_places(&cards),
                ),
                placeholder,
                send_keys: super::send::bot_send_keys(value),
                card,
                reply_to: MobileBotQuote::parse(&value["replyTo"]),
                reaction: reaction_of(value),
                reaction_pending: false,
                cards,
                applets,
            },
        );
        while self.messages.len() > MAX_MESSAGES {
            self.messages.pop_first();
        }
        Ok(())
    }

    fn event(
        &mut self,
        body: &Value,
        subject: &str,
        bot: Option<&str>,
        volatile: bool,
    ) -> Result<bool, RpcError> {
        let Some(bot) = bot else { return Ok(false) };
        let data = &body["data"];
        if body["threadId"] != subject || data["botId"] != bot || !self.view.loaded {
            return Err(RpcError::protocol());
        }
        match (body["type"].as_str(), volatile) {
            (Some("bots.message"), false) => {
                if super::send::tracing() && data["message"]["author"] == "owner" {
                    super::send::trace_event("bot user record on stream");
                }
                self.message(&data["message"])?;
            }
            (Some("bots.changed"), false) => {
                if data["bot"]["id"] != bot {
                    return Err(RpcError::protocol());
                }
                self.view.bots = vec![row(&data["bot"])?];
                self.view.activity = optional_text(&data["bot"]["activity"]["text"], 192);
                self.view.live = Some(super::bot_panel::live(&data["bot"]));
                self.activation = data["bot"]["chat"]["activationId"]
                    .as_str()
                    .map(|id| limited(id, 128));
            }
            (Some("bots.activity"), true) => {
                self.view.activity = optional_text(&data["chip"]["text"], 192)
                    .or_else(|| optional_text(&data["status"], 192));
                if let Some(live) = self.view.live.as_mut() {
                    live.browsing = super::bot_panel::browsing(&data["chip"]);
                }
            }
            (Some("bots.reply"), true) => return Ok(self.reply(data)),
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn reply(&mut self, data: &Value) -> bool {
        let plain = data["role"] == "assistant"
            && data["kind"].as_str().is_none_or(|kind| kind == "message");
        if !plain {
            if data["added"] == true {
                return self.live.take().is_some();
            }
            return false;
        }
        let Some(id) = data["messageId"].as_str().filter(|id| id.len() <= 128) else {
            return false;
        };
        let current = self.live.as_ref().is_some_and(|reply| reply.id == id);
        // A late delta for the home thread can arrive after the corresponding
        // bot-chat row, including when the first delta comes after that row.
        if self.finished.iter().any(|finished| finished == id)
            || (!current
                && data["timestamp"]
                    .as_str()
                    .zip(self.latest_bot_at.as_deref())
                    .is_some_and(|(started, posted)| started < posted))
        {
            return false;
        }
        let Some(raw) = data["text"].as_str() else {
            return false;
        };
        let text = live_text(raw);
        if text.is_empty() {
            return current && self.live.take().is_some();
        }
        let activation = self
            .live
            .as_ref()
            .filter(|reply| reply.id == id)
            .and_then(|reply| reply.activation.clone())
            .or_else(|| self.activation.clone());
        self.live = Some(LiveReply {
            id: id.into(),
            activation,
            text,
        });
        true
    }

    fn finish_reply(&mut self) {
        if let Some(reply) = self.live.take() {
            self.finished.push_back(reply.id);
            if self.finished.len() > 8 {
                self.finished.pop_front();
            }
        }
    }

    fn publish(
        &self,
        send: &watch::Sender<MobileBotView>,
        (can_send, can_attach, full, can_react): Access,
    ) {
        let mut view = self.view.clone();
        view.can_send = can_send;
        view.can_attach = can_attach;
        view.can_react = can_react;
        view.messages = self.messages.values().cloned().collect();
        // An ask needs this device at Full. Say so in the computer's words, not with a dead card.
        if full == Some(false) {
            for card in view.messages.iter_mut().filter_map(|row| row.card.as_mut()) {
                if card.kind == MobileBotCardKind::Ask && card.open() {
                    card.blocked = Some(FULL_NEEDED.into());
                    card.choices.clear();
                }
            }
        }
        view.reply = self.live.as_ref().map(|reply| reply.text.clone());
        publish(send, view);
    }
}

pub(super) async fn run(
    sessions: Arc<MobileSessions>,
    computer: String,
    bot: Option<String>,
    send: watch::Sender<MobileBotView>,
    mut stop: watch::Receiver<bool>,
    reactions: Option<Arc<Reactions>>,
) {
    let mut statuses = sessions.status_receiver();
    let (kind, subject, method, params) = match &bot {
        Some(id) => (
            "bot",
            format!("mousse:bot:{id}"),
            "bridge.bot.open",
            json!({"botId":id}),
        ),
        None => ("bots", "mousse:bots".into(), "bridge.bots.open", json!({})),
    };
    let chat = bot.is_some();
    loop {
        statuses.borrow_and_update();
        let result = tokio::select! {
            _ = stop.changed() => return,
            result = sessions.call_app(&computer, false, |app| {
                let subject = subject.clone();
                let params = params.clone();
                async move {
                    Ok(async {
                        let info = app.info().await?;
                        if !has_stream(info) {
                            return Err(rpc::call_failure(CallFailureKind::UpdateNeeded));
                        }
                        // This device's bot level there. Unknown on an older computer or when
                        // the computer can't say now; every answer is still checked there.
                        // Asked at the same time as the chat opens, not after it.
                        let full = async {
                            if chat && info["access"].as_u64().unwrap_or(0) >= 1 {
                                rpc::access_mine(&app.transport)
                                    .await
                                    .ok()
                                    .and_then(|mine| mine["bots"].as_str().map(|level| level == "full"))
                            } else {
                                None
                            }
                        };
                        let (opened, full) = tokio::join!(rpc::bot(&app.transport, method, params), full);
                        let opened = opened?;
                        let binding = Binding::for_subject(&opened, kind, &subject)?;
                        let head = Cursor::parse(&opened["head"])?;
                        let channel = Channel::open(&app.transport, "mousse.botsub").await?;
                        let can_send = info["bots"]["bots.chat.send"].as_u64().unwrap_or(0) >= 1;
                        let access = (can_send, super::send::bot_upload_supported(info), full, can_react(info, can_send));
                        Ok((binding, head, channel, access))
                    }.await)
                }
            }) => result.map_err(|error| rpc::call_failure(error.kind)).and_then(|result| result),
        };
        let error = match result {
            Ok((binding, head, channel, access)) => tokio::select! {
                _ = stop.changed() => return,
                result = follow(channel, binding, head, &subject, bot.as_deref(), &send, access, reactions.as_deref()) => result.unwrap_err(),
            },
            Err(error) => error,
        };
        let error = match error {
            RpcError::Refused {
                code, reason: None, ..
            } if code == "stream_unknown" && bot.is_some() => {
                rpc::refusal(&json!({"code":"stream_unknown","reason":"bot_unavailable"}))
            }
            other => other,
        };
        let shown = send.borrow().clone();
        let transient = matches!(
            error.kind(),
            CallFailureKind::Connecting | CallFailureKind::Offline
        ) && error.reason().is_none();
        if shown.loaded && transient {
            // Keep what is shown through a dropped connection; the computer's
            // status says it is reconnecting. Nothing can be sent until it is back.
            publish(
                &send,
                MobileBotView {
                    can_send: false,
                    can_attach: false,
                    reply: None,
                    activity: None,
                    ..shown
                },
            );
        } else {
            publish(
                &send,
                MobileBotView {
                    failure: Some(error.kind()),
                    reason: error.reason().map(str::to_owned),
                    ..MobileBotView::default()
                },
            );
        }
        tokio::select! {
            _ = stop.changed() => return,
            _ = statuses.changed() => {},
            _ = time::sleep(Duration::from_secs(2)) => {},
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn follow(
    mut channel: Channel,
    binding: Binding,
    head: Cursor,
    subject: &str,
    bot: Option<&str>,
    send: &watch::Sender<MobileBotView>,
    (can_send, can_attach, full, can_react): Access,
    reactions: Option<&Reactions>,
) -> Result<std::convert::Infallible, RpcError> {
    if head.epoch == 0 {
        return Err(RpcError::protocol());
    }
    let access = (
        bot.is_some() && can_send,
        bot.is_some() && can_attach,
        full,
        bot.is_some() && can_react,
    );
    // The stream brought rows from the computer: the view published next settles the reactions sent for them.
    let seen = |message: Option<&str>| {
        if let Some(reactions) = reactions {
            let at = send.borrow().revision;
            match message {
                Some(message) => reactions.seen(message, at),
                None => reactions.connected(at, access.3),
            }
        }
    };
    let mut state = Projection::default();
    let mut cursor = Cursor {
        epoch: head.epoch,
        seq: 0,
    };
    channel.send(binding.subscribe(cursor)).await?;
    let mut assembler = Assembler::default();
    let mut target = None;
    let mut pending = None;
    let mut recovering = false;
    let mut caught = false;
    let mut installed = false;
    let mut dirty = false;
    let mut tick = time::interval(Duration::from_millis(120));
    tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
    let deadline = time::sleep(Duration::from_secs(20));
    tokio::pin!(deadline);
    loop {
        let frame = tokio::select! {
            _ = &mut deadline, if !caught => return Err(rpc::call_failure(CallFailureKind::DidNotAnswer)),
            _ = tick.tick(), if dirty && caught => { state.publish(send, access); dirty = false; continue; }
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
                state.publish(send, access);
                dirty = false;
            }
            "snapshotRequired" if !recovering => {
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
                            &mut state
                        };
                        if !recovering && !installed {
                            return Err(RpcError::protocol());
                        }
                        dirty |= projection.event(&envelope["body"], subject, bot, false)?
                            && !recovering;
                        let body = &envelope["body"];
                        if !recovering && body["type"] == "bots.message" {
                            seen(body["data"]["message"]["id"].as_str());
                        }
                    } else if let Some(snapshot) = assembler.apply(envelope)? {
                        if recovering {
                            let mut projection = Projection::default();
                            projection.snapshot(&snapshot, bot)?;
                            pending = Some(projection);
                        } else {
                            state.snapshot(&snapshot, bot)?;
                            installed = true;
                            dirty = true;
                            seen(None);
                        }
                    }
                }
                if done {
                    if target.take() != Some(cursor) {
                        return Err(RpcError::protocol());
                    }
                    state = pending.take().ok_or_else(RpcError::protocol)?;
                    seen(None);
                    installed = true;
                    dirty = true;
                    recovering = false;
                    channel.send(binding.subscribe(cursor)).await?;
                }
            }
            "delta" if caught => {
                dirty |= state.event(&frame.header["data"], subject, bot, true)?;
            }
            "error" | "end" => return Err(rpc::refusal(&frame.header["error"])),
            _ => return Err(RpcError::protocol()),
        }
    }
}

#[cfg(test)]
#[path = "bots_tests.rs"]
mod tests;
