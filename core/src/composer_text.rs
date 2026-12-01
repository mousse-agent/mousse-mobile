//! Text rules both phones' composers share with desktop's: an empty thread's welcome line,
//! the `/` that asks for skills mid-message, the edit a pick makes, and tagging another bot in a
//! bot chat. Pure functions; nothing here reads the network.

/// Desktop's welcome lines for an empty thread, by local time of day
/// (`src/renderer/utils/emptyThreadHeadline.ts`).
const MORNING: [&str; 3] = [
    "Morning. What are we building?",
    "Fresh start. What's first?",
    "What are we starting on today?",
];
const AFTERNOON: [&str; 3] = [
    "What should we build?",
    "What's next?",
    "What are we working on?",
];
const EVENING: [&str; 3] = [
    "Evening session?",
    "What are we making tonight?",
    "What's on for tonight?",
];
const LATE_NIGHT: [&str; 3] = [
    "Up late brainstorming?",
    "Night owl mode. What's the idea?",
    "Late one. What are we building?",
];

/// Desktop's FNV-1a over the seed's UTF-16 units, so a thread gets the same line on desktop and
/// on the phone.
fn hash_seed(seed: &str) -> u32 {
    seed.encode_utf16().fold(0x811c_9dc5_u32, |hash, unit| {
        (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193)
    })
}

/// The empty thread's welcome line: picked by the local `hour` (morning 5–11, afternoon 12–17,
/// evening 18–22, late night 23–4) and, within that, by `seed` (the thread's id), so one thread
/// keeps its line. Desktop never uses the person's name, and neither does this.
#[uniffi::export]
pub fn welcome_line(hour: u8, seed: String) -> String {
    let lines = match hour {
        5..=11 => &MORNING,
        12..=17 => &AFTERNOON,
        18..=22 => &EVENING,
        _ => &LATE_NIGHT,
    };
    lines[hash_seed(&seed) as usize % lines.len()].to_owned()
}

/// What may follow a `/` in a mid-message skill query: no `/`, so a path never reads as one.
fn slash_query_char(c: char) -> bool {
    !c.is_whitespace() && !"/()[]{}<>\"'`;,@".contains(c)
}

/// The `/query` that ends `before` (the text before the caret) when it asks for a skill in the
/// middle of a message: the `/` follows whitespace, a newline included, so `src/re` and `and/or`
/// stay text, and a `/` just after the caret (`after` starts with one) means a path is being
/// edited. A `/` that starts the message is the command list's ([`slash_query`]), not this.
/// Nothing opens inside an unclosed ``` fence. Desktop's `findSlashQueryAtCaret`.
///
/// [`slash_query`]: crate::slash_query
#[uniffi::export]
pub fn skill_slash_query(before: String, after: String) -> Option<String> {
    if after.starts_with('/') {
        return None;
    }
    let start = before
        .char_indices()
        .rev()
        .take_while(|(_, c)| slash_query_char(*c))
        .last()
        .map_or(before.len(), |(at, _)| at);
    let slash = before[..start].strip_suffix('/')?.len();
    if slash == 0 || !before[..slash].ends_with(char::is_whitespace) {
        return None;
    }
    if before.matches("```").count() % 2 == 1 {
        return None;
    }
    Some(before[start..].to_owned())
}

/// The text around the caret after a pick, for the phone to join and put the caret between.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileTokenEdit {
    pub before: String,
    pub after: String,
}

/// Puts `replacement` in place of the word being typed at the end of `before` (the `/query` or
/// `@query` before the caret), keeping `after`. A space follows unless the text after already
/// starts with whitespace or closing punctuation, as desktop's bot and skill picks do.
#[uniffi::export]
pub fn replace_token_at_caret(
    before: String,
    after: String,
    replacement: String,
) -> MobileTokenEdit {
    let start = before
        .char_indices()
        .rev()
        .take_while(|(_, c)| !c.is_whitespace())
        .last()
        .map_or(before.len(), |(at, _)| at);
    let replacement = replacement.trim_end();
    let gap = after
        .chars()
        .next()
        .is_none_or(|c| !(c.is_whitespace() || ".,;:!?)]}".contains(c)));
    let mut head = format!("{}{replacement}", &before[..start]);
    if gap {
        head.push(' ');
    }
    MobileTokenEdit {
        before: head,
        after,
    }
}

/// A bot the `@` list of a bot chat can tag.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileTaggableBot {
    pub id: String,
    pub name: String,
}

/// The bots to offer for `@query`: names that start with it first, then names that hold it,
/// case-insensitively, at most eight; the first eight for an empty query. Desktop's
/// `matchTaggableBots`.
#[uniffi::export]
pub fn taggable_bots(bots: Vec<MobileTaggableBot>, query: String) -> Vec<MobileTaggableBot> {
    let wanted = query.trim().to_lowercase();
    let (mut starts, holds): (Vec<_>, Vec<_>) = bots
        .into_iter()
        .filter(|bot| bot.name.to_lowercase().contains(&wanted))
        .partition(|bot| bot.name.to_lowercase().starts_with(&wanted));
    starts.extend(holds);
    starts.truncate(8);
    starts
}

/// A bot's name as a tag shows it: brackets, backslashes and line breaks become spaces, runs of
/// spaces one, at most 60 characters, `bot` when nothing is left. Desktop's `botTagName`.
fn tag_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if "[]\\\r\n".contains(c) { ' ' } else { c })
        .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = joined.chars().take(60).collect();
    let cut = cut.trim().to_owned();
    if cut.is_empty() {
        "bot".to_owned()
    } else {
        cut
    }
}

/// Desktop's tag for another bot in a message: `[@Name](mousse://bot/<id>)`
/// (`src/shared/botLink.ts`).
#[uniffi::export]
pub fn bot_tag(bot_id: String, name: String) -> String {
    format!("[@{}](mousse://bot/{bot_id})", tag_name(&name))
}

/// The word the composer shows for a tagged bot until the message goes: `@Name`.
#[uniffi::export]
pub fn bot_mention(name: String) -> String {
    format!("@{}", tag_name(&name))
}

/// The message as it goes: every `@Name` of a bot picked from the `@` list that still stands on
/// its own as a word becomes desktop's tag ([`bot_tag`]). A name edited since it was picked stays
/// plain text, as a deleted chip does on desktop. Longer names go first, so `@Ada Two` is not read
/// as `@Ada`.
#[uniffi::export]
pub fn expand_bot_mentions(text: String, picked: Vec<MobileTaggableBot>) -> String {
    let mut picked: Vec<(String, String)> = picked
        .into_iter()
        .map(|bot| (bot_mention(bot.name.clone()), bot_tag(bot.id, bot.name)))
        .collect();
    picked.sort_by_key(|(mention, _)| std::cmp::Reverse(mention.len()));
    picked.dedup_by(|a, b| a.0 == b.0);
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    'scan: while let Some(at) = rest.find('@') {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        let before_ok = out
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || "([{'\"".contains(c));
        if before_ok {
            for (mention, tag) in &picked {
                if let Some(after) = tail.strip_prefix(mention.as_str()) {
                    let after_ok = after
                        .chars()
                        .next()
                        .is_none_or(|c| c.is_whitespace() || ".,;:!?)]}'\"".contains(c));
                    if after_ok {
                        out.push_str(tag);
                        rest = after;
                        continue 'scan;
                    }
                }
            }
        }
        out.push('@');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

/// The text with each bot tag (`[@Name](mousse://bot/<id>)`) shown as the `@Name` it was typed as,
/// for the owner's own bubbles, which the phone draws as plain text. Anything else is left alone.
#[uniffi::export]
pub fn plain_bot_tags(text: String) -> String {
    const LINK: &str = "](mousse://bot/";
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(open) = rest.find("[@") {
        let (head, tail) = rest.split_at(open);
        out.push_str(head);
        let tag = tail[2..].find(LINK).and_then(|close| {
            let name = &tail[2..2 + close];
            let after = &tail[2 + close + LINK.len()..];
            let id_len = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || "_-:".contains(c)))
                .unwrap_or(after.len());
            let end = after[id_len..]
                .strip_prefix(")")
                .or_else(|| after[id_len..].strip_prefix("/)"))?;
            let name_ok =
                !name.is_empty() && name.chars().count() <= 60 && !name.contains([']', '\n']);
            (name_ok && id_len > 0).then(|| (name, tail.len() - end.len()))
        });
        match tag {
            Some((name, used)) => {
                out.push('@');
                out.push_str(name);
                rest = &tail[used..];
            }
            None => {
                out.push_str("[@");
                rest = &tail[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[path = "composer_text_tests.rs"]
mod tests;
