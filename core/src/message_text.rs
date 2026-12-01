//! A message's words for the phone's message actions, read with desktop's rules:
//!
//! - Read aloud speaks a message without its Markdown (`src/renderer/readAloud/speechText.ts`): code blocks are said as
//!   "Code block omitted.", links as their label, addresses as "link", pictures not at all, and a table row as its
//!   cells. The phone's own voice reads it; the phone sends nothing for it.
//! - A reply in a thread is the quoted words as a Markdown quote in a paragraph of its own, then the message
//!   (`expandQuoteTokens` in `src/renderer/lib/composerQuotes.ts`); a sent message shows each such paragraph as a quote
//!   (`splitSentQuotes`). Threads have no reply field: the quote is in the text, so every computer shows it.

const CODE_BLOCK: &str = "Code block omitted.";
/// Speech stops after this much text, as desktop's phone speech does (`PHONE_SPEECH_MAX_TEXT_BYTES`).
const SPOKEN_BYTES: usize = 40 * 1024;
/// A whole message quoted in a thread reply keeps this much, as desktop cuts a quote for the bot (`replyLine`).
const QUOTE_CHARS: usize = 600;

/// What Read aloud says for [text]: its words in reading order, a paragraph per line, without Markdown or code.
#[uniffi::export]
pub fn spoken_text(text: String) -> String {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    fn flush(current: &mut Vec<String>, paragraphs: &mut Vec<String>) {
        let joined = current.join(" ");
        let text = joined.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            paragraphs.push(text);
        }
        current.clear();
    }
    let mut fence: Option<(char, usize)> = None;
    for raw in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let mark = fence_mark(raw);
        if let Some((open, width)) = fence {
            if let Some((closing, count)) = mark {
                if closing == open && count >= width && raw.trim().chars().all(|c| c == closing) {
                    fence = None;
                }
            }
            continue;
        }
        if let Some(found) = mark {
            flush(&mut current, &mut paragraphs);
            fence = Some(found);
            paragraphs.push(CODE_BLOCK.into());
            continue;
        }
        if raw.trim().is_empty() || is_rule(raw) || is_table_divider(raw) {
            flush(&mut current, &mut paragraphs);
            continue;
        }
        let mut line = strip_quote_marks(raw);
        let mut standalone = false;
        if let Some(heading) = heading_text(line) {
            line = heading;
            standalone = true;
        } else if let Some(item) = list_item(line) {
            line = item;
            standalone = true;
        }
        let trimmed = line.trim();
        let words = if !standalone
            && trimmed.len() >= 2
            && trimmed.starts_with('|')
            && trimmed.ends_with('|')
        {
            standalone = true;
            trimmed[1..trimmed.len() - 1]
                .split('|')
                .map(|cell| inline_words(cell.trim()).trim().to_owned())
                .filter(|cell| !cell.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            inline_words(line).trim().to_owned()
        };
        if words.is_empty() {
            continue;
        }
        if standalone {
            flush(&mut current, &mut paragraphs);
            paragraphs.push(end_with_punctuation(words));
        } else {
            current.push(words);
        }
    }
    flush(&mut current, &mut paragraphs);
    cut(&paragraphs.join("\n\n"), SPOKEN_BYTES)
}

/// The words a thread reply quotes when the whole message is replied to: its words without Markdown marks (code kept
/// as it reads), cut to 600 characters.
#[uniffi::export]
pub fn reply_quote_of(text: String) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for raw in text.lines() {
        if let Some(found) = fence_mark(raw) {
            fence = match fence {
                Some((open, width)) if found.0 == open && found.1 >= width => None,
                None => Some(found),
                keep => keep,
            };
            continue;
        }
        if fence.is_some() {
            lines.push(raw.trim_end().to_owned());
            continue;
        }
        if is_rule(raw) || is_table_divider(raw) {
            continue;
        }
        let line = strip_quote_marks(raw);
        let line = heading_text(line)
            .or_else(|| list_item(line))
            .unwrap_or(line);
        lines.push(inline_words(line).trim_end().to_owned());
    }
    let mut quote = lines.join("\n").trim().to_owned();
    // Runs of blank lines become one.
    while quote.contains("\n\n\n") {
        quote = quote.replace("\n\n\n", "\n\n");
    }
    if quote.chars().count() > QUOTE_CHARS {
        let head: String = quote.chars().take(QUOTE_CHARS - 1).collect();
        let at = head
            .rfind(char::is_whitespace)
            .filter(|at| *at > head.len() / 2)
            .unwrap_or(head.len());
        quote = format!("{}…", head[..at].trim_end());
    }
    quote
}

/// A quote's one line, as desktop shows a reply's quote (`quoteOf`): the first line with words, at most 160 characters.
#[uniffi::export]
pub fn quote_line(text: String) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if line.chars().count() > 160 {
        let head: String = line.chars().take(159).collect();
        format!("{}…", head.trim_end())
    } else {
        line.to_owned()
    }
}

/// A thread message that replies to [quote]: the quote as a Markdown quote in its own paragraph, then [message]. Each
/// line of the quote starts with `> `, and a blank one is `>` alone.
#[uniffi::export]
pub fn quoted_reply(quote: String, message: String) -> String {
    let normalized = quote.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized
        .trim_end()
        .split('\n')
        .skip_while(|line| line.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return message;
    }
    let block = lines
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                ">".to_owned()
            } else {
                format!("> {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let rest = message.trim_start();
    if rest.is_empty() {
        block
    } else {
        format!("{block}\n\n{rest}")
    }
}

/// A part of a sent message: its words, or a quote it replied to.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileTextPart {
    pub quote: bool,
    pub text: String,
}

/// A sent message in parts: each paragraph whose every line starts with `>` is a quote it replied to, and the blank
/// lines around it go. A message with no such paragraph is one part of words.
#[uniffi::export]
pub fn sent_quotes(text: String) -> Vec<MobileTextPart> {
    let words = |text: &str| MobileTextPart {
        quote: false,
        text: text.to_owned(),
    };
    let mut spans: Vec<(usize, usize, String)> = Vec::new();
    if text.contains('>') {
        let mut start = 0;
        while start < text.len() {
            let end = text[start..]
                .find("\n\n")
                .map_or(text.len(), |at| start + at);
            let lines: Vec<&str> = text[start..end].split('\n').collect();
            if lines.iter().all(|line| line.starts_with('>')) {
                let quoted = lines
                    .iter()
                    .map(|line| line[1..].strip_prefix(' ').unwrap_or(&line[1..]))
                    .collect::<Vec<_>>()
                    .join("\n");
                let quoted = quoted.trim();
                if !quoted.is_empty() {
                    spans.push((start, end, quoted.to_owned()));
                }
            }
            start = end + 2;
            while text.as_bytes().get(start) == Some(&b'\n') {
                start += 1;
            }
        }
    }
    if spans.is_empty() {
        return vec![words(&text)];
    }
    let mut parts = Vec::new();
    let mut from = 0;
    for (index, end, quoted) in spans {
        let mut before = text[from..index]
            .strip_suffix("\n\n")
            .unwrap_or(&text[from..index]);
        if from > 0 {
            before = before.strip_prefix("\n\n").unwrap_or(before);
        }
        if !before.is_empty() {
            parts.push(words(before));
        }
        parts.push(MobileTextPart {
            quote: true,
            text: quoted,
        });
        from = end;
    }
    let rest = text[from..].strip_prefix("\n\n").unwrap_or(&text[from..]);
    if !rest.is_empty() {
        parts.push(words(rest));
    }
    parts
}

/// Which of [candidates] (messages' texts, oldest first) a reply's [quote] came from: the newest one whose words hold
/// the quote's first line. A quote too short to tell, or found nowhere, names none.
#[uniffi::export]
pub fn quoted_message(quote: String, candidates: Vec<String>) -> Option<u32> {
    let first = quote.lines().map(str::trim).find(|line| !line.is_empty())?;
    let needle = flat(first.trim_end_matches('…'));
    if needle.chars().count() < 3 {
        return None;
    }
    candidates
        .iter()
        .rposition(|text| {
            flat(&reply_quote_of(text.clone())).contains(&needle) || flat(text).contains(&needle)
        })
        .map(|at| at as u32)
}

/// What Copy puts on the clipboard for the selected messages, in the transcript's order: each message's text, a blank
/// line between them.
#[uniffi::export]
pub fn copied_text(texts: Vec<String>) -> String {
    texts
        .iter()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn flat(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A fence opening or closing a code block (up to three spaces in): its mark and how many of it.
pub(crate) fn fence_mark(line: &str) -> Option<(char, usize)> {
    let indent = line.chars().take_while(|c| *c == ' ').count();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let mark = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let width = rest.chars().take_while(|c| *c == mark).count();
    (width >= 3).then_some((mark, width))
}

/// `---`, `***` or `___` (three or more, spaces allowed between).
fn is_rule(line: &str) -> bool {
    let marks: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3
        && matches!(marks[0], '-' | '*' | '_')
        && marks.iter().all(|c| *c == marks[0])
        && line.chars().take_while(|c| *c == ' ').count() <= 3
}

/// A table's divider row, such as `|---|:--:|`.
fn is_table_divider(line: &str) -> bool {
    line.contains('|')
        && line.contains("--")
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn strip_quote_marks(line: &str) -> &str {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 || !line[indent..].starts_with('>') {
        return line;
    }
    let mut rest = &line[indent..];
    while let Some(after) = rest.strip_prefix('>') {
        rest = after.strip_prefix(' ').unwrap_or(after);
    }
    rest
}

fn heading_text(line: &str) -> Option<&str> {
    let start = line.trim_start_matches(' ');
    if line.len() - start.len() > 3 {
        return None;
    }
    let level = start.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &start[level..];
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some(rest.trim().trim_end_matches('#').trim_end())
}

fn list_item(line: &str) -> Option<&str> {
    let start = line.trim_start();
    let rest = if let Some(rest) = start.strip_prefix(['-', '*', '+']) {
        rest
    } else {
        let digits = start.chars().take_while(char::is_ascii_digit).count();
        if !(1..=9).contains(&digits) {
            return None;
        }
        start[digits..].strip_prefix(['.', ')'])?
    };
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    for check in ["[ ]", "[x]", "[X]"] {
        if let Some(after) = rest.strip_prefix(check) {
            if after.starts_with(char::is_whitespace) {
                return Some(after.trim_start());
            }
        }
    }
    Some(rest)
}

fn end_with_punctuation(line: String) -> String {
    let core = line.trim_end_matches(['"', '\'', ')', ']']);
    if core.ends_with(['.', '!', '?', ':', ';', ',', '—']) {
        line
    } else {
        format!("{line}.")
    }
}

/// Inline Markdown read as words: emphasis and code marks dropped, links read as their label, pictures dropped, HTML
/// tags dropped, entities decoded, addresses read as "link".
fn inline_words(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if chars
                .get(i + 1)
                .is_some_and(|next| "\\`*_{}[]()#+-.!|>~".contains(*next)) =>
            {
                out.push(chars[i + 1]);
                i += 2;
            }
            '`' => {
                let run = chars[i..].iter().take_while(|c| **c == '`').count();
                let close = (i + run..chars.len()).find(|&at| {
                    chars[at] == '`'
                        && chars[at - 1] != '`'
                        && chars[at..].iter().take_while(|c| **c == '`').count() == run
                });
                match close {
                    Some(end) if end > i + run => {
                        out.extend(&chars[i + run..end]);
                        i = end + run;
                    }
                    _ => {
                        out.extend(&chars[i..i + run]);
                        i += run;
                    }
                }
            }
            '!' if chars.get(i + 1) == Some(&'[') => match link_at(&chars, i + 1) {
                Some((_, end)) => i = end,
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            '[' => match link_at(&chars, i) {
                Some((label, end)) => {
                    out.push_str(&inline_words(&label));
                    i = end;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            '*' | '~' | '_' => {
                // A run of marks is emphasis when it touches a word on one side only; `2 * 3` and snake_case keep
                // theirs.
                let run = chars[i..].iter().take_while(|next| **next == c).count();
                let before = i.checked_sub(1).map(|at| chars[at]);
                let after = chars.get(i + run).copied();
                let word = |ch: Option<char>| ch.is_some_and(|ch| !ch.is_whitespace());
                let inner = c == '_'
                    && before.is_some_and(char::is_alphanumeric)
                    && after.is_some_and(char::is_alphanumeric);
                let emphasis = !inner && word(before) != word(after);
                if !emphasis || (c == '~' && run < 2) {
                    out.extend(&chars[i..i + run]);
                }
                i += run;
            }
            'h' if starts_address(&chars[i..]) && (i == 0 || !chars[i - 1].is_alphanumeric()) => {
                out.push_str("link");
                while i < chars.len() && !chars[i].is_whitespace() && chars[i] != ')' {
                    i += 1;
                }
            }
            '<' => match chars[i..].iter().position(|c| *c == '>') {
                // An autolink reads as "link"; a tag says nothing (a block tag is a space).
                Some(end) if starts_address(&chars[i + 1..]) => {
                    out.push_str("link");
                    i += end + 1;
                }
                Some(end)
                    if chars
                        .get(i + 1)
                        .is_some_and(|next| next.is_ascii_alphabetic() || *next == '/') =>
                {
                    let tag: String = chars[i + 1..i + end].iter().collect();
                    let name: String = tag
                        .trim_start_matches('/')
                        .chars()
                        .take_while(char::is_ascii_alphanumeric)
                        .collect::<String>()
                        .to_ascii_lowercase();
                    let block = [
                        "br",
                        "p",
                        "div",
                        "li",
                        "ul",
                        "ol",
                        "tr",
                        "td",
                        "th",
                        "h1",
                        "h2",
                        "h3",
                        "h4",
                        "h5",
                        "h6",
                        "blockquote",
                        "pre",
                        "table",
                    ];
                    if block.contains(&name.as_str()) {
                        out.push(' ');
                    }
                    i += end + 1;
                }
                _ => {
                    out.push(c);
                    i += 1;
                }
            },
            '&' => match entity_at(&chars, i) {
                Some((decoded, end)) => {
                    out.push_str(&decoded);
                    i = end;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

fn entity_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    let end = chars[start..].iter().take(12).position(|c| *c == ';')? + start;
    let name: String = chars[start + 1..end].iter().collect();
    let decoded = if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        char::from_u32(code)
            .filter(|_| code > 0)
            .map(String::from)
            .unwrap_or_default()
    } else {
        match name.to_ascii_lowercase().as_str() {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            "nbsp" => " ",
            _ => return None,
        }
        .to_owned()
    };
    Some((decoded, end + 1))
}

fn starts_address(chars: &[char]) -> bool {
    let head: String = chars.iter().take(8).collect();
    head.starts_with("https://") || head.starts_with("http://")
}

/// `[label](target)` starting at [start]: the label and where the link ends.
fn link_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    let close = chars[start + 1..].iter().position(|c| *c == ']')? + start + 1;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = chars[close + 2..].iter().position(|c| *c == ')')? + close + 2;
    Some((chars[start + 1..close].iter().collect(), end + 1))
}

/// [text] cut to at most [max] bytes, at the last sentence end or space before it.
pub(crate) fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let head = &text[..end];
    let at = head
        .rfind(['.', '!', '?', '\n'])
        .map(|at| at + 1)
        .or_else(|| head.rfind(' '))
        .unwrap_or(end);
    head[..at].trim_end().to_owned()
}

#[cfg(test)]
#[path = "message_text_tests.rs"]
mod tests;
