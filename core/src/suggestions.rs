//! The `/` list of a phone composer: the commands and skills the owning computer's
//! `composer.options` offers for a thread, a bounded in-memory copy so the list opens at once,
//! and the filtering both phones share.
use serde_json::Value;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock},
};

/// What a row of the `/` list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MobileSuggestionKind {
    /// One of the computer's composer commands, run by the phone through its own calls.
    Command,
    /// A skill of that computer, which the next message runs as its chat mode.
    Skill,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileSuggestion {
    pub kind: MobileSuggestionKind,
    /// The command name or the skill id the computer knows it by.
    pub id: String,
    /// What follows the `/`.
    pub name: String,
    pub description: String,
    /// What to type after the name, such as `<prompt>`.
    pub hint: Option<String>,
    pub aliases: Vec<String>,
    /// For a skill: `project`, `user` or another place the computer names.
    pub scope: Option<String>,
}

/// The list a computer offers for one thread.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct MobileSuggestions {
    pub items: Vec<MobileSuggestion>,
    /// Read for this thread now, rather than kept from earlier or from another thread.
    pub fresh: bool,
    /// Why the computer's list could not be read; the kept list, if any, stays usable.
    pub failure: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MobileSuggestionGroup {
    Recent,
    Commands,
    Skills,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileSuggestionSection {
    pub group: MobileSuggestionGroup,
    pub items: Vec<MobileSuggestion>,
}

/// A known command at the start of a message and the text after it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileSlashCommand {
    pub item: MobileSuggestion,
    pub argument: String,
}

const MAX_COMMANDS: usize = 64;
const MAX_SKILLS: usize = 256;
const MAX_THREADS: usize = 24;
const MAX_RECENT: usize = 4;

/// Commands a phone can run itself. The computer may offer others; they are left out until
/// the phone has a way to run them, so choosing one never sends `/name` to the agent by mistake.
pub const PHONE_COMMANDS: [&str; 4] = ["new", "stop", "steer", "skills"];

fn text(value: &Value, max: usize) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| super::thread::limited(text, max))
}

fn command_name(value: &Value) -> Option<String> {
    let name = text(value, 64)?;
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    valid.then(|| name.to_ascii_lowercase())
}

/// The commands and skills of a `composer.options` answer, bounded and in the computer's order.
pub(crate) fn parse(value: &Value) -> Vec<MobileSuggestion> {
    let commands = value["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let name = command_name(&row["name"])?;
            PHONE_COMMANDS
                .contains(&name.as_str())
                .then(|| MobileSuggestion {
                    kind: MobileSuggestionKind::Command,
                    id: name.clone(),
                    description: text(&row["description"], 200).unwrap_or_default(),
                    // The phone's new-thread sheet takes no title yet, so `/new` runs once picked.
                    hint: text(&row["argsHint"], 64).filter(|_| name != "new"),
                    name,
                    aliases: row["aliases"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(command_name)
                        .take(8)
                        .collect(),
                    scope: None,
                })
        })
        .take(MAX_COMMANDS);
    let skills = value["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = text(&row["id"], 256)?;
            let name = text(&row["name"], 64).unwrap_or_else(|| super::thread::limited(&id, 64));
            Some(MobileSuggestion {
                kind: MobileSuggestionKind::Skill,
                id,
                name,
                description: text(&row["description"], 200).unwrap_or_default(),
                hint: None,
                aliases: Vec::new(),
                scope: text(&row["scope"], 32),
            })
        })
        .take(MAX_SKILLS);
    let mut items: Vec<MobileSuggestion> = Vec::new();
    for item in commands.chain(skills) {
        if !items
            .iter()
            .any(|seen| seen.kind == item.kind && seen.id == item.id)
        {
            items.push(item);
        }
    }
    items
}

type Key = (String, String);
type Kept = VecDeque<(Key, Arc<Vec<MobileSuggestion>>)>;

fn cache() -> &'static Mutex<Kept> {
    static CACHE: OnceLock<Mutex<Kept>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

/// Keeps a thread's list, newest first, dropping the oldest past the bound.
pub(crate) fn remember(computer: &str, thread: &str, items: Vec<MobileSuggestion>) {
    let key = (computer.to_owned(), thread.to_owned());
    let mut cache = cache().lock().unwrap_or_else(|poison| poison.into_inner());
    cache.retain(|(kept, _)| *kept != key);
    cache.push_front((key, Arc::new(items)));
    cache.truncate(MAX_THREADS);
}

/// The thread's kept list, else the newest one of the same computer (its commands are the same
/// and most skills are), so the list opens before the computer answers.
pub(crate) fn kept(computer: &str, thread: &str) -> MobileSuggestions {
    let cache = cache().lock().unwrap_or_else(|poison| poison.into_inner());
    let own = cache
        .iter()
        .find(|((owner, kept), _)| owner == computer && kept == thread);
    let found = own.or_else(|| cache.iter().find(|((owner, _), _)| owner == computer));
    MobileSuggestions {
        items: found
            .map(|(_, items)| items.as_ref().clone())
            .unwrap_or_default(),
        fresh: false,
        failure: None,
    }
}

/// Forgets every list of a computer.
pub(crate) fn forget_suggestions(computer: &str) {
    let mut cache = cache().lock().unwrap_or_else(|poison| poison.into_inner());
    cache.retain(|((owner, _), _)| owner != computer);
}

fn names(item: &MobileSuggestion) -> impl Iterator<Item = String> + '_ {
    let id = (item.kind == MobileSuggestionKind::Skill && item.id != item.name)
        .then(|| item.id.to_lowercase());
    std::iter::once(item.name.to_lowercase())
        .chain(item.aliases.iter().map(|alias| alias.to_lowercase()))
        .chain(id)
}

/// 0 exact, 1 prefix, 2 contains, 3 in the description only.
fn rank(item: &MobileSuggestion, query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(2);
    }
    let mut best = None;
    for name in names(item) {
        let found = if name == query {
            0
        } else if name.starts_with(query) {
            1
        } else if name.contains(query) {
            2
        } else {
            continue;
        };
        best = Some(best.map_or(found, |best: u8| best.min(found)));
    }
    best.or_else(|| item.description.to_lowercase().contains(query).then_some(3))
}

fn recent_key(item: &MobileSuggestion) -> String {
    match item.kind {
        MobileSuggestionKind::Command => format!("command:{}", item.id),
        MobileSuggestionKind::Skill => format!("skill:{}", item.id),
    }
}

/// The key a phone stores when a row is picked, for `recent` in [`slash_sections`].
#[uniffi::export]
pub fn suggestion_recent_key(item: MobileSuggestion) -> String {
    recent_key(&item)
}

/// The `/query` a composer value is, or None when the list should be closed: the value must start
/// with `/` and hold no whitespace yet, as on desktop.
#[uniffi::export]
pub fn slash_query(text: String) -> Option<String> {
    let query = text.strip_prefix('/')?;
    (!query.chars().any(char::is_whitespace) && !query.contains('/')).then(|| query.to_owned())
}

/// The rows to show for a `/query`. With no query: recent picks first, then commands, then
/// skills, each in the computer's order. With one: matching commands then matching skills,
/// exact names first, then prefixes, then names and descriptions that contain it, recent picks
/// first within each.
#[uniffi::export]
pub fn slash_sections(
    items: Vec<MobileSuggestion>,
    query: String,
    recent: Vec<String>,
) -> Vec<MobileSuggestionSection> {
    let query = query.trim().to_lowercase();
    let recency = |item: &MobileSuggestion| {
        let key = recent_key(item);
        recent.iter().position(|kept| *kept == key)
    };
    let mut ranked: Vec<_> = items
        .into_iter()
        .enumerate()
        .filter_map(|(order, item)| {
            let rank = rank(&item, &query)?;
            Some((rank, recency(&item), order, item))
        })
        .collect();
    let mut sections = Vec::new();
    if query.is_empty() {
        let mut recents: Vec<_> = ranked
            .iter()
            .filter_map(|(_, recent, _, item)| recent.map(|at| (at, item.clone())))
            .collect();
        recents.sort_by_key(|(at, _)| *at);
        recents.truncate(MAX_RECENT);
        let shown: Vec<_> = recents.iter().map(|(_, item)| recent_key(item)).collect();
        ranked.retain(|(_, _, _, item)| !shown.contains(&recent_key(item)));
        if !recents.is_empty() {
            sections.push(MobileSuggestionSection {
                group: MobileSuggestionGroup::Recent,
                items: recents.into_iter().map(|(_, item)| item).collect(),
            });
        }
    }
    ranked.sort_by_key(|(rank, recent, order, _)| (*rank, recent.unwrap_or(usize::MAX), *order));
    for (group, kind) in [
        (
            MobileSuggestionGroup::Commands,
            MobileSuggestionKind::Command,
        ),
        (MobileSuggestionGroup::Skills, MobileSuggestionKind::Skill),
    ] {
        let items: Vec<_> = ranked
            .iter()
            .filter(|(_, _, _, item)| item.kind == kind)
            .map(|(_, _, _, item)| item.clone())
            .collect();
        if !items.is_empty() {
            sections.push(MobileSuggestionSection { group, items });
        }
    }
    sections
}

/// The known command a message starts with, in any case or by an alias, and the trimmed text after
/// it. None for ordinary text and for `/names` the computer did not offer, which send as written.
#[uniffi::export]
pub fn slash_command(text: String, items: Vec<MobileSuggestion>) -> Option<MobileSlashCommand> {
    let trimmed = text.trim();
    let rest = trimmed.strip_prefix('/')?;
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let name = rest[..end].to_lowercase();
    let item = items.into_iter().find(|item| {
        item.kind == MobileSuggestionKind::Command
            && (item.name == name || item.aliases.contains(&name))
    })?;
    Some(MobileSlashCommand {
        item,
        argument: rest[end..].trim().to_owned(),
    })
}

/// The commands and skills of a `composer.options` answer given as JSON text, as [`parse`] reads
/// them from the computer. The demo mode uses it so its list goes through the same rules.
#[uniffi::export]
pub fn suggestions_from_options(json: String) -> Vec<MobileSuggestion> {
    serde_json::from_str(&json)
        .map(|value| parse(&value))
        .unwrap_or_default()
}

// `@` mentions: skills and the thread's files, as on desktop.

/// A file or folder of the thread's workspace that matches an `@` query.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileFileMatch {
    /// Relative to the thread's folder, with `/` separators.
    pub path: String,
    pub folder: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct MobileFileMatches {
    pub query: String,
    pub items: Vec<MobileFileMatch>,
    pub failure: Option<String>,
}

/// The rows of a `files.search` answer: relative paths only, at most 20.
pub(crate) fn file_matches(query: String, value: &Value) -> MobileFileMatches {
    let items = value["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let path = text(&row["path"], 1024)?.replace('\\', "/");
            let path = path.trim_start_matches('/').to_owned();
            let inside = !path.is_empty() && !path.split('/').any(|part| part == "..");
            inside.then(|| MobileFileMatch {
                path,
                folder: row["kind"] == "directory",
            })
        })
        .take(20)
        .collect();
    MobileFileMatches {
        query,
        items,
        failure: None,
    }
}

/// Characters an `@` query may hold; brackets, quotes and another `@` end it.
fn mention_char(c: char) -> bool {
    !c.is_whitespace() && !"()[]{}<>\"'`;:,@".contains(c)
}

fn opens_token(c: char) -> bool {
    c.is_whitespace() || "([{'\"".contains(c)
}

/// The `@query` the text ends with, or None. The `@` must start the text or follow whitespace or an
/// opening bracket or quote, so `me@mail.com` stays text; nothing opens inside an unclosed ``` fence.
#[uniffi::export]
pub fn mention_query(text: String) -> Option<String> {
    let start = text
        .char_indices()
        .rev()
        .take_while(|(_, c)| mention_char(*c))
        .last()
        .map_or(text.len(), |(at, _)| at);
    let at = text[..start].strip_suffix('@')?.len();
    if text[..at]
        .chars()
        .next_back()
        .is_some_and(|c| !opens_token(c))
    {
        return None;
    }
    if text.matches("```").count() % 2 == 1 {
        return None;
    }
    Some(text[start..].to_owned())
}

/// The text with its last word (the `/query` or `@query` being typed) replaced by `replacement`
/// and one space.
#[uniffi::export]
pub fn replace_trailing_token(text: String, replacement: String) -> String {
    let start = text
        .char_indices()
        .rev()
        .take_while(|(_, c)| !c.is_whitespace())
        .last()
        .map_or(text.len(), |(at, _)| at);
    format!("{}{} ", &text[..start], replacement.trim_end())
}

/// The skill rows for an `@query`: at most five, ranked as in [`slash_sections`]. The files the
/// computer finds follow them on screen, in its order.
#[uniffi::export]
pub fn mention_skills(skills: Vec<MobileSuggestion>, query: String) -> Vec<MobileSuggestion> {
    let skills = skills
        .into_iter()
        .filter(|item| item.kind == MobileSuggestionKind::Skill)
        .collect();
    let mut found: Vec<_> = slash_sections(skills, query, Vec::new())
        .into_iter()
        .flat_map(|section| section.items)
        .collect();
    found.truncate(5);
    found
}

/// A skill written as `@name` in a message.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileSkillToken {
    pub skill_id: String,
    /// The message without the token, which desktop leaves out too.
    pub text: String,
}

/// The first `@skill` token of a message, longest names first, standing on its own as a word, as
/// desktop's composer finds it before sending (`findInlineSkillToken` in composerCommands.ts).
#[uniffi::export]
pub fn take_skill_token(text: String, skills: Vec<MobileSuggestion>) -> Option<MobileSkillToken> {
    let mut keys: Vec<(String, String)> = skills
        .iter()
        .filter(|item| item.kind == MobileSuggestionKind::Skill)
        .flat_map(|item| {
            let id = (item.id != item.name).then(|| (item.id.clone(), item.id.clone()));
            std::iter::once((item.name.clone(), item.id.clone())).chain(id)
        })
        .filter(|(key, _)| !key.is_empty())
        .collect();
    keys.sort_by_key(|(key, _)| std::cmp::Reverse(key.len()));
    for (key, skill_id) in keys {
        let token = format!("@{key}");
        let mut from = 0;
        while let Some(found) = text[from..].find(&token) {
            let index = from + found;
            let end = index + token.len();
            let before = &text[..index];
            let before_ok = before.chars().next_back().is_none_or(opens_token);
            let after_ok = text[end..]
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || ",.;:!?)]}".contains(c));
            if before_ok && after_ok {
                let rest = &text[end..];
                let rest = if before.is_empty() || before.ends_with(char::is_whitespace) {
                    rest.strip_prefix(' ').unwrap_or(rest)
                } else {
                    rest
                };
                return Some(MobileSkillToken {
                    skill_id,
                    text: format!("{before}{rest}").trim().to_owned(),
                });
            }
            from = index + token.len();
        }
    }
    None
}

#[cfg(test)]
#[path = "suggestions_tests.rs"]
mod tests;
