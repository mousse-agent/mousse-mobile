//! `mousse://` addresses, read with desktop's rules so a link means the same on the phone as in Mousse
//! (`src/shared/threadLink.ts`, `src/shared/botLink.ts`, `src/shared/ownerRelay.ts`, `src/mms/netEngine/ticket.ts`,
//! `docs/chat-links-and-references.md`):
//!
//! - `mousse://thread/<id>`: a thread on the computer whose text holds the link;
//! - `mousse://thread/<node>:<id>`: a thread on another of the person's computers, named by its node id;
//! - `mousse://bot/<id>` (also `<node>:<id>`): a bot, as in a mention `[@Name](mousse://bot/<id>)`;
//! - `mousse://bot/<id>/message/<message>`: one message in a bot's chat;
//! - `mousse://pair…#<ticket>`: a pairing invitation;
//! - anything else under `mousse://` (`mousse://net/join?…` today): a link only a computer opens.
//!
//! Only links count. An id in prose, or a link inside inline code or a code block, stays text. Reading an address
//! never does anything but name a place to go: nothing here acts on what it reads.

/// Longest address read at all: desktop's limit for a pairing link (`pairLinkMaxChars`), far above any other kind.
const MAX_ADDRESS: usize = 4096;
const SCHEME: &str = "mousse://";
/// A message names a handful of places at most; more than this is a list, and the chips would bury the reply.
const MAX_LINKS: usize = 8;
const MAX_LABEL: usize = 120;
const MAX_ID: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileThreadLink {
    /// The id as written: the thread's id on the computer that sent the message, or `<node>:<id>`.
    pub id: String,
    /// The other computer's node id (`nod_…`) when the link names a thread there.
    pub node: Option<String>,
    /// The thread's id on its own computer.
    pub thread: String,
    /// The link's own text, when it has some besides the address.
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileBotLink {
    /// The id as written: the bot's id, or `<node>:<id>` for a bot of another computer.
    pub id: String,
    /// That computer's node id (`nod_…`), when the link names one.
    pub node: Option<String>,
    /// The bot's id on its own computer.
    pub bot: String,
    /// The message a `…/message/<id>` link points at.
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MobileLinkKind {
    Thread,
    Bot,
    /// A pairing invitation: it opens pairing, which asks before anything is joined.
    Pair,
    /// A `mousse://` link only Mousse on a computer opens.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileLink {
    /// The address, checked: what Copy and Share give.
    pub href: String,
    pub kind: MobileLinkKind,
    pub thread: Option<MobileThreadLink>,
    pub bot: Option<MobileBotLink>,
    /// The link's own text, when it has some besides the address (`Alpha` for `[@Alpha](mousse://bot/…)`).
    pub label: Option<String>,
}

/// The place a `mousse://` address names, else nothing: any other text, a malformed or oversized address, or one with
/// spaces, controls or non-ASCII characters in it.
#[uniffi::export]
pub fn parse_mousse_link(href: String) -> Option<MobileLink> {
    parse(href.trim())
}

/// The thread a `mousse://thread/…` address names, else nothing.
#[uniffi::export]
pub fn parse_thread_link(href: String) -> Option<MobileThreadLink> {
    parse(href.trim())?.thread
}

/// The places a message links to, once each, in the order it names them: Markdown links (`[text](mousse://…)`),
/// `<mousse://…>`, and bare thread and bot addresses. Links in inline code or code blocks don't count.
#[uniffi::export]
pub fn message_links(text: String) -> Vec<MobileLink> {
    let mut found: Vec<MobileLink> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(mark) = fence_mark(trimmed) {
            match fence {
                Some((open, width)) if mark.0 == open && mark.1 >= width => fence = None,
                None => fence = Some(mark),
                _ => {}
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        for (start, end) in links_in_line(line) {
            let address = &line[start..end];
            let in_markdown = link_words(line, start).is_some();
            let Some(mut link) = parse(address) else {
                continue;
            };
            // Desktop links bare thread addresses only; a bare bot address reads as its chip too. A pairing link or
            // another kind counts only as a Markdown link, where someone chose to make it one.
            let bare_ok = matches!(link.kind, MobileLinkKind::Thread | MobileLinkKind::Bot);
            if !in_markdown && !bare_ok {
                continue;
            }
            link.label = label_before(line, start).filter(|label| {
                let plain = label.trim_start_matches('<').trim_end_matches('>');
                !plain.eq_ignore_ascii_case(address)
            });
            if let Some(thread) = link.thread.as_mut() {
                thread.label = link.label.clone();
            }
            if found.iter().any(|seen| seen.href == link.href) {
                continue;
            }
            found.push(link);
            if found.len() == MAX_LINKS {
                return found;
            }
        }
    }
    found
}

/// The threads a message links to, once each, in the order it names them.
#[uniffi::export]
pub fn thread_links(text: String) -> Vec<MobileThreadLink> {
    message_links(text)
        .into_iter()
        .filter_map(|link| link.thread)
        .collect()
}

/// How many characters at the start of `text` are a bare thread or bot address that a message shows as a link, 0 when
/// none is. Addresses are ASCII, so the count is the same in bytes, UTF-16 units and characters; the Markdown readers
/// on both platforms use it to find bare links with the core's rules.
#[uniffi::export]
pub fn bare_link_length(text: String) -> u32 {
    let end = address_end(&text, 0);
    if end == 0 {
        return 0;
    }
    match parse(&text[..end]) {
        Some(link) if matches!(link.kind, MobileLinkKind::Thread | MobileLinkKind::Bot) => {
            end as u32
        }
        _ => 0,
    }
}

fn parse(value: &str) -> Option<MobileLink> {
    if value.len() > MAX_ADDRESS || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let head = value.get(..SCHEME.len())?;
    if !head.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let rest = &value[SCHEME.len()..];
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..host_end].to_ascii_lowercase();
    let tail = &rest[host_end..];
    let link = |kind, thread, bot, href: String| {
        Some(MobileLink {
            href,
            kind,
            thread,
            bot,
            label: None,
        })
    };
    match host.as_str() {
        "thread" => {
            let id = tail.strip_prefix('/')?;
            let id = id.strip_suffix('/').unwrap_or(id);
            let thread = thread_target(id)?;
            link(
                MobileLinkKind::Thread,
                Some(thread),
                None,
                format!("mousse://thread/{id}"),
            )
        }
        "bot" => {
            let path = tail.strip_prefix('/')?;
            let path = path.strip_suffix('/').unwrap_or(path);
            let (id, message) = match path.split_once('/') {
                None => (path, None),
                Some((id, rest)) => {
                    let message = rest.strip_prefix("message/")?;
                    (id, Some(message))
                }
            };
            let (node, bot) = qualified(id)?;
            if message.is_some_and(|message| !is_id(message)) {
                return None;
            }
            let href = match message {
                Some(message) => format!("mousse://bot/{id}/message/{message}"),
                None => format!("mousse://bot/{id}"),
            };
            let bot = MobileBotLink {
                id: id.into(),
                node: node.map(str::to_owned),
                bot: bot.into(),
                message: message.map(str::to_owned),
            };
            link(MobileLinkKind::Bot, None, Some(bot), href)
        }
        // Desktop's own test for a pairing link (`src/main/pairLink.ts`): `pair` then `/`, `?` or `#`, and a ticket
        // after the last `#`. Pairing reads the ticket itself and asks before anything is joined.
        "pair" => {
            let ticket = tail.rsplit_once('#')?.1;
            let valid = !tail.is_empty()
                && !ticket.is_empty()
                && ticket
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
            valid
                .then(|| format!("mousse://pair{tail}"))
                .and_then(|href| link(MobileLinkKind::Pair, None, None, href))
        }
        _ if (1..=32).contains(&host.len())
            && host
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') =>
        {
            link(
                MobileLinkKind::Other,
                None,
                None,
                format!("mousse://{host}{tail}"),
            )
        }
        _ => None,
    }
}

fn thread_target(id: &str) -> Option<MobileThreadLink> {
    let (node, thread) = qualified(id)?;
    Some(MobileThreadLink {
        id: id.into(),
        node: node.map(str::to_owned),
        thread: thread.into(),
        label: None,
    })
}

/// `<id>` or `<node>:<id>`, as desktop's `parseQualifiedId` reads them.
fn qualified(id: &str) -> Option<(Option<&str>, &str)> {
    if is_id(id) {
        return Some((None, id));
    }
    let (node, rest) = id.split_once(':')?;
    (is_node_id(node) && is_id(rest)).then_some((Some(node), rest))
}

/// A thread or bot id as desktop writes them: what a link may name.
pub(crate) fn is_link_id(id: &str) -> bool {
    is_id(id)
}

fn is_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// `nod_` and 26 characters of desktop's id alphabet (`src/shared/net/ids.ts`): lowercase, no `i`, `l`, `o` or `u`.
fn is_node_id(node: &str) -> bool {
    node.len() == 30
        && node.starts_with("nod_")
        && node[4..].bytes().all(|b| {
            b.is_ascii_digit()
                || (b.is_ascii_lowercase() && !matches!(b, b'i' | b'l' | b'o' | b'u'))
        })
}

fn fence_mark(line: &str) -> Option<(char, usize)> {
    let first = line.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let width = line.chars().take_while(|c| *c == first).count();
    (width >= 3).then_some((first, width))
}

/// Where an address that starts at `start` ends: the run of characters an address may hold, without the punctuation
/// that ends a sentence, and without a closing bracket it didn't open. `start` when no address starts there.
fn address_end(text: &str, start: usize) -> usize {
    let rest = &text[start..];
    let head = rest.get(..SCHEME.len());
    if !head.is_some_and(|head| head.eq_ignore_ascii_case(SCHEME)) {
        return 0;
    }
    let mut end = rest
        .bytes()
        .take(MAX_ADDRESS + 1)
        .take_while(|b| {
            b.is_ascii_graphic()
                && !matches!(
                    b,
                    b'<' | b'>' | b'[' | b']' | b'`' | b'"' | b'\'' | b'(' | b')'
                )
        })
        .count();
    while end > SCHEME.len() {
        let last = rest.as_bytes()[end - 1];
        if matches!(
            last,
            b'.' | b',' | b';' | b':' | b'!' | b'?' | b')' | b'*' | b'~'
        ) {
            end -= 1;
        } else {
            break;
        }
    }
    // `mousse://thread/t-ü` is some other text, not a cut-short link.
    if rest[end..]
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric())
    {
        return 0;
    }
    if end > MAX_ADDRESS {
        return 0;
    }
    end
}

/// Byte ranges of `mousse://` addresses on one line, outside inline code spans, each starting a word.
fn links_in_line(line: &str) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'`' {
            let run = bytes[index..].iter().take_while(|b| **b == b'`').count();
            let closing = "`".repeat(run);
            match line[index + run..].find(&closing) {
                Some(close) => index += run + close + run,
                None => index += run,
            }
            continue;
        }
        let starts_word = line.is_char_boundary(index)
            && line[..index]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        if starts_word {
            let length = address_end(line, index);
            if length > 0 {
                // Inside a link's own words (`[see mousse://thread/x](…)`) the address is its label, not a second link.
                if !in_link_words(line, index, index + length) {
                    out.push((index, index + length));
                }
                index += length;
                continue;
            }
        }
        index += line[index..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// The words of the `[words](address)` link whose address starts at `start`, possibly empty; none when it isn't one.
fn link_words(line: &str, start: usize) -> Option<&str> {
    let before = line[..start].strip_suffix("](")?;
    let open = opening_bracket(before)?;
    Some(&before[open + 1..])
}

/// Where the `[` that the end of `text` is inside of opens, if it is inside one.
fn opening_bracket(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, ch) in text.char_indices().rev() {
        match ch {
            ']' => depth += 1,
            '[' if depth == 0 => return Some(at),
            '[' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Whether `line[start..end]` is inside the words of a `[words](…)` link.
fn in_link_words(line: &str, start: usize, end: usize) -> bool {
    if opening_bracket(&line[..start]).is_none() {
        return false;
    }
    let mut depth = 0usize;
    for (at, ch) in line[end..].char_indices() {
        match ch {
            '[' => depth += 1,
            ']' if depth == 0 => return line[end + at + 1..].starts_with('('),
            ']' => depth -= 1,
            _ => {}
        }
    }
    false
}

/// The text of a `[text](address)` link whose address starts at `start`.
fn label_before(line: &str, start: usize) -> Option<String> {
    let label = link_words(line, start)?.trim();
    let label = label
        .strip_prefix('@')
        .filter(|_| label.len() > 1)
        .unwrap_or(label);
    (!label.is_empty()).then(|| clipped(label))
}

fn clipped(text: &str) -> String {
    let mut end = text.len().min(MAX_LABEL);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].into()
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
