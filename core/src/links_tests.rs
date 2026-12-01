use super::*;

const NODE: &str = "nod_7dhmg3herjv09znkb9d9z7kpzh";

fn hrefs(text: &str) -> Vec<(String, Option<String>)> {
    message_links(text.into())
        .into_iter()
        .map(|link| (link.href, link.label))
        .collect()
}

fn ids(text: &str) -> Vec<(String, Option<String>)> {
    thread_links(text.into())
        .into_iter()
        .map(|link| (link.id, link.label))
        .collect()
}

/// An address, and the thread and node it names (none: not a thread link).
type Case<'a> = (&'a str, Option<(&'a str, Option<&'a str>)>);

#[test]
fn reads_thread_addresses_like_desktop() {
    let long = format!("mousse://thread/{}", "a".repeat(201));
    let cases: &[Case] = &[
        ("mousse://thread/abc-123", Some(("abc-123", None))),
        ("MOUSSE://Thread/abc_1/", Some(("abc_1", None))),
        ("  mousse://thread/x  ", Some(("x", None))),
        (
            "mousse://thread/5633967a-efb0-4d12-bd93-1321aa5f97d9",
            Some(("5633967a-efb0-4d12-bd93-1321aa5f97d9", None)),
        ),
        ("mousse://thread/", None),
        ("mousse://thread", None),
        ("mousse://thread/a b", None),
        ("mousse://thread/a/b", None),
        ("mousse://thread/a//", None),
        ("mousse://thread/a?x=1", None),
        ("mousse://thread/a#x", None),
        ("mousse://thread/t-ü", None),
        ("mousse://thread/a\u{0}", None),
        (&long, None),
        ("mousse://threads/abc", None),
        ("https://example.com/mousse://thread/abc", None),
        ("mousse:thread/abc", None),
        ("mousse://thread/nod_short:abc", None),
        ("mousse://thread/nod_7dhmg3herjv09znkb9d9z7kpzh:", None),
        ("mousse://thread/nod_7dhmg3herjv09znkb9d9z7kpzh:a:b", None),
        // The node part is lowercase, and `i`, `l`, `o` and `u` are not in desktop's id alphabet.
        ("mousse://thread/NOD_7DHMG3HERJV09ZNKB9D9Z7KPZH:t-1", None),
        ("mousse://thread/nod_7dhmg3herjv09znkb9d9z7kpzi:t-1", None),
        (
            "mousse://thread/nod_7dhmg3herjv09znkb9d9z7kpzh:t-1",
            Some(("t-1", Some(NODE))),
        ),
        (
            "mousse://thread/nod_7dhmg3herjv09znkb9d9z7kpzh:t-1/",
            Some(("t-1", Some(NODE))),
        ),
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
fn reads_every_kind() {
    let kind = |href: &str| parse_mousse_link(href.into()).map(|link| link.kind);
    assert_eq!(kind("mousse://thread/t-1"), Some(MobileLinkKind::Thread));
    assert_eq!(
        kind("mousse://bot/bot-5f6a410ce4c1"),
        Some(MobileLinkKind::Bot)
    );
    assert_eq!(kind("mousse://pair#AbC-_9"), Some(MobileLinkKind::Pair));
    assert_eq!(
        kind("mousse://pair?n=Desktop%20PC#AbC-_9"),
        Some(MobileLinkKind::Pair)
    );
    assert_eq!(kind("mousse://pair/#AbC"), Some(MobileLinkKind::Pair));
    assert_eq!(
        kind("mousse://net/join?v=1&plus=https%3A%2F%2Fx&offer=o&key=k"),
        Some(MobileLinkKind::Other)
    );
    assert_eq!(kind("mousse://settings"), Some(MobileLinkKind::Other));
    // A pairing link needs its ticket, in the ticket alphabet.
    assert_eq!(kind("mousse://pair"), None);
    assert_eq!(kind("mousse://pair?n=x"), None);
    assert_eq!(kind("mousse://pair#"), None);
    assert_eq!(kind("mousse://pair#ab+c"), None);
    assert_eq!(kind(&format!("mousse://pair#{}", "a".repeat(5000))), None);
    // Not addresses at all.
    assert_eq!(kind("mousse://"), None);
    assert_eq!(kind("mousse:///thread/x"), None);
    assert_eq!(kind("mousse://Ünïcode/x"), None);
    assert_eq!(kind("mousse://a_b/x"), None);
    assert_eq!(kind("mousse://thread/x y"), None);
    assert_eq!(kind("mousse-file://open?path=x"), None);
    assert_eq!(kind("javascript:alert(1)"), None);
    assert_eq!(kind(""), None);
}

#[test]
fn reads_bot_links_like_desktop() {
    let bot = |href: &str| parse_mousse_link(href.into()).and_then(|link| link.bot);
    let plain = bot("mousse://bot/bot-5f6a410ce4c1/").unwrap();
    assert_eq!(
        (plain.bot.as_str(), plain.node, plain.message),
        ("bot-5f6a410ce4c1", None, None)
    );
    let qualified = bot(&format!("MOUSSE://BOT/{NODE}:bot_01")).unwrap();
    assert_eq!(
        (qualified.bot.as_str(), qualified.node.as_deref()),
        ("bot_01", Some(NODE))
    );
    let message = bot("mousse://bot/bot-1/message/m-9").unwrap();
    assert_eq!(message.message.as_deref(), Some("m-9"));
    assert_eq!(
        parse_mousse_link("mousse://bot/bot-1/message/m-9/".into())
            .unwrap()
            .href,
        "mousse://bot/bot-1/message/m-9"
    );
    for bad in [
        "mousse://bot/",
        "mousse://bot/a/b",
        "mousse://bot/a/message/",
        "mousse://bot/a/message/b/c",
        "mousse://bot/a/messages/b",
        "mousse://bot/nod_short:a",
        "mousse://bot/a?x",
    ] {
        assert_eq!(bot(bad), None, "{bad}");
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
fn finds_every_kind_in_a_message() {
    let text = format!(
        "[@Alpha](mousse://bot/bot-a1) ran [building 0.1.3 now](mousse://thread/5633967a-efb0-4d12-bd93-1321aa5f97d9), \
         its helper mousse://thread/{NODE}:t-helper and mousse://thread/t-bare. \
         Pair with [this link](mousse://pair?n=PC#AbC). Not this: mousse://pair#AbC, nor mousse://net/join?v=1."
    );
    assert_eq!(
        hrefs(&text),
        vec![
            ("mousse://bot/bot-a1".into(), Some("Alpha".into())),
            (
                "mousse://thread/5633967a-efb0-4d12-bd93-1321aa5f97d9".into(),
                Some("building 0.1.3 now".into())
            ),
            (format!("mousse://thread/{NODE}:t-helper"), None),
            ("mousse://thread/t-bare".into(), None),
            ("mousse://pair?n=PC#AbC".into(), Some("this link".into())),
        ]
    );
}

#[test]
fn ends_a_bare_link_where_the_sentence_goes_on() {
    let length = |text: &str| bare_link_length(text.into()) as usize;
    assert_eq!(length("mousse://thread/t-1."), "mousse://thread/t-1".len());
    assert_eq!(
        length("mousse://thread/t-1), then"),
        "mousse://thread/t-1".len()
    );
    assert_eq!(
        length("mousse://thread/t-1/ next"),
        "mousse://thread/t-1/".len()
    );
    assert_eq!(
        length("mousse://bot/bot-1/message/m-1!"),
        "mousse://bot/bot-1/message/m-1".len()
    );
    assert_eq!(length("MOUSSE://thread/t-1"), "MOUSSE://thread/t-1".len());
    assert_eq!(length("mousse://thread/t-ü"), 0);
    assert_eq!(length("mousse://thread/a/b"), 0);
    assert_eq!(length("mousse://pair#AbC"), 0);
    assert_eq!(length("mousse://net/join?v=1"), 0);
    assert_eq!(length("see mousse://thread/t-1"), 0);
    assert_eq!(length("mous"), 0);
    assert_eq!(length(""), 0);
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
        ids(
            "Fertig ✅ — [Überblick](mousse://thread/t-ü)… mousse://thread/a/b mousse://thread/t-2"
        ),
        vec![("t-2".into(), None)]
    );
    assert_eq!(
        ids("✅ [Überblick](mousse://thread/t-3)"),
        vec![("t-3".into(), Some("Überblick".into()))]
    );
    // An address cut by a multibyte character, and a label longer than a chip shows.
    let label = "é".repeat(100);
    assert_eq!(
        ids(&format!("[{label}](mousse://thread/t-4)")),
        vec![("t-4".into(), Some("é".repeat(60)))]
    );
}

#[test]
fn a_closing_bracket_ends_a_link_written_against_more_text() {
    assert_eq!(
        hrefs("[x](mousse://thread/a)s and [a](mousse://thread/b)/[c](mousse://thread/c)"),
        vec![
            ("mousse://thread/a".into(), Some("x".into())),
            ("mousse://thread/b".into(), Some("a".into())),
            ("mousse://thread/c".into(), Some("c".into())),
        ]
    );
}

#[test]
fn a_link_is_markdown_only_with_its_opening_bracket() {
    // `](` alone is not a Markdown link, so a pairing address after it is prose, as it is bare.
    assert!(hrefs("see ](mousse://pair#T1)").is_empty());
    assert!(hrefs("mousse://pair#T1").is_empty());
    assert_eq!(
        hrefs("[Pair](mousse://pair#T1)"),
        vec![("mousse://pair#T1".into(), Some("Pair".into()))]
    );
}

#[test]
fn an_address_inside_a_word_is_not_one() {
    assert!(hrefs("xmousse://thread/a").is_empty());
    assert!(hrefs("_mousse://thread/a").is_empty());
    assert_eq!(hrefs("(mousse://thread/a)").len(), 1);
}

#[test]
fn an_address_in_a_links_own_words_is_its_label() {
    assert_eq!(
        hrefs("[see mousse://thread/x first](mousse://thread/y)"),
        vec![(
            "mousse://thread/y".into(),
            Some("see mousse://thread/x first".into())
        )]
    );
}
