//! Links to Mousse threads in message text, read with desktop's rules (`src/shared/threadLink.ts`,
//! `docs/chat-links-and-references.md`): `mousse://thread/<id>`, or `mousse://thread/<node>:<id>` for a thread of
//! another of the person's computers. Only links count; an id in prose, or a link inside inline code or a code block,
//! stays text.

const PREFIX: &str = "mousse://thread/";
/// A message names a handful of threads at most; more than this is a list, and the chips would bury the reply.
const MAX_LINKS: usize = 8;
const MAX_LABEL: usize = 120;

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

/// The thread a `mousse://thread/…` address names, else nothing.
#[uniffi::export]
pub fn parse_thread_link(href: String) -> Option<MobileThreadLink> {
    let value = href.trim();
    let head = value.get(..PREFIX.len())?;
    if !head.eq_ignore_ascii_case(PREFIX) {
        return None;
    }
    let id = value[PREFIX.len()..].trim_end_matches('/');
    target(id, None)
}

/// The threads a message links to, once each, in the order it names them.
#[uniffi::export]
pub fn thread_links(text: String) -> Vec<MobileThreadLink> {
    let mut found: Vec<MobileThreadLink> = Vec::new();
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
            let id = &line[start + PREFIX.len()..end];
            let Some(mut link) = target(id, None) else {
                continue;
            };
            link.label = label_before(line, start).filter(|label| {
                !label.eq_ignore_ascii_case(&line[start..end])
                    && !label
                        .trim_start_matches('<')
                        .trim_end_matches('>')
                        .eq_ignore_ascii_case(&line[start..end])
            });
            if found.iter().any(|seen| seen.id == link.id) {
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

fn target(id: &str, label: Option<String>) -> Option<MobileThreadLink> {
    if is_thread_id(id) {
        return Some(MobileThreadLink {
            id: id.into(),
            node: None,
            thread: id.into(),
            label,
        });
    }
    let (node, thread) = id.split_once(':')?;
    (is_node_id(node) && is_thread_id(thread)).then(|| MobileThreadLink {
        id: id.into(),
        node: Some(node.into()),
        thread: thread.into(),
        label,
    })
}

fn is_thread_id(id: &str) -> bool {
    (1..=200).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// `nod_` and 26 characters of desktop's id alphabet (`src/shared/net/ids.ts`).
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

/// Byte ranges of thread addresses on one line, outside inline code spans.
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
        let rest = &line[index..];
        if rest.len() >= PREFIX.len()
            && rest.is_char_boundary(PREFIX.len())
            && rest[..PREFIX.len()].eq_ignore_ascii_case(PREFIX)
        {
            let tail = &rest[PREFIX.len()..];
            let length = tail
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
                .count();
            let id = tail[..length].trim_end_matches(':');
            // `mousse://thread/a/b` or `…/t-ü` is some other address, not a cut-short thread link.
            let next = tail[length..].chars().next();
            if !id.is_empty() && !next.is_some_and(|c| c == '/' || c.is_alphanumeric()) {
                out.push((index, index + PREFIX.len() + id.len()));
            }
            index += PREFIX.len() + length.max(1);
            continue;
        }
        index += rest.chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// The text of a `[text](address)` link whose address starts at `start`.
fn label_before(line: &str, start: usize) -> Option<String> {
    let before = line[..start].strip_suffix("](")?;
    let mut depth = 0usize;
    for (at, ch) in before.char_indices().rev() {
        match ch {
            ']' => depth += 1,
            '[' if depth == 0 => {
                let label = before[at + 1..].trim();
                return (!label.is_empty()).then(|| clipped(label));
            }
            '[' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn clipped(text: &str) -> String {
    let mut end = text.len().min(MAX_LABEL);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(text: &str) -> Vec<(String, Option<String>)> {
        thread_links(text.into())
            .into_iter()
            .map(|link| (link.id, link.label))
            .collect()
    }

    /// An address, and the thread and node it names (none: not a thread link).
    type Case<'a> = (&'a str, Option<(&'a str, Option<&'a str>)>);

    #[test]
    fn reads_addresses_like_desktop() {
        let node = "nod_7dhmg3herjv09znkb9d9z7kpzh";
        let cases: &[Case] = &[
            ("mousse://thread/abc-123", Some(("abc-123", None))),
            ("MOUSSE://Thread/abc_1/", Some(("abc_1", None))),
            ("  mousse://thread/x  ", Some(("x", None))),
            ("mousse://thread/", None),
            ("mousse://thread/a b", None),
            ("mousse://thread/a/b", None),
            ("mousse://threads/abc", None),
            ("https://example.com/mousse://thread/abc", None),
            ("mousse://thread/nod_short:abc", None),
            ("mousse://thread/nod_7dhmg3herjv09znkb9d9z7kpzh:", None),
            (
                "mousse://thread/nod_7dhmg3herjv09znkb9d9z7kpzh:t-1",
                Some(("t-1", Some(node))),
            ),
            // `i`, `l`, `o` and `u` are not in desktop's id alphabet.
            ("mousse://thread/nod_7dhmg3herjv09znkb9d9z7kpzi:t-1", None),
        ];
        for (href, want) in cases {
            let got = parse_thread_link((*href).into());
            match want {
                None => assert_eq!(got, None, "{href}"),
                Some((thread, node)) => {
                    let got = got.unwrap_or_else(|| panic!("{href}"));
                    assert_eq!(got.thread, *thread, "{href}");
                    assert_eq!(got.node.as_deref(), *node, "{href}");
                }
            }
        }
    }

    #[test]
    fn finds_links_but_not_code_or_prose() {
        let text =
            "Started [the release check](mousse://thread/t-release) and <mousse://thread/t-ci>.\n\
                    Also mousse://thread/t-release again, and `mousse://thread/t-code` in code.\n\
                    ```\nmousse://thread/t-fenced\n```\n\
                    ~~~~md\nmousse://thread/t-tilde\n~~~~\n\
                    Thread t-prose is just text. [mousse://thread/t-self](mousse://thread/t-self)";
        assert_eq!(
            ids(text),
            vec![
                ("t-release".into(), Some("the release check".into())),
                ("t-ci".into(), None),
                ("t-self".into(), None),
            ]
        );
    }

    #[test]
    fn stops_at_a_handful() {
        let text = (0..20)
            .map(|n| format!("mousse://thread/t-{n}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(thread_links(text).len(), MAX_LINKS);
    }

    #[test]
    fn keeps_multibyte_text_whole() {
        assert_eq!(
            ids("Fertig ✅ — [Überblick](mousse://thread/t-ü)… mousse://thread/a/b mousse://thread/t-2"),
            vec![("t-2".into(), None)]
        );
        assert_eq!(
            ids("✅ [Überblick](mousse://thread/t-3)"),
            vec![("t-3".into(), Some("Überblick".into()))]
        );
    }
}
