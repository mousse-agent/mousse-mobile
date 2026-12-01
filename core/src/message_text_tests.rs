use super::*;

fn spoken(text: &str) -> String {
    spoken_text(text.to_owned())
}

#[test]
fn reads_words_without_markdown_marks() {
    let text = "## Release notes\n\n**Ready** to ship, with _two_ fixes:\n- one in `send.rs`\n- [the docs](https://example.com/docs)\n> quoted line\n\n2 * 3 is my_var_name.";
    assert_eq!(
        spoken(text),
        "Release notes.\n\nReady to ship, with two fixes:\n\none in send.rs.\n\nthe docs.\n\nquoted line\n\n2 * 3 is my_var_name."
    );
    // Must-fail control: words with no marks are read as they are.
    assert_eq!(
        spoken("Plain words, nothing else."),
        "Plain words, nothing else."
    );
}

#[test]
fn announces_a_code_block_once_and_skips_its_lines() {
    let text = "Run this:\n```bash\ncargo test --locked\n```\nThen look.";
    assert_eq!(
        spoken(text),
        "Run this:\n\nCode block omitted.\n\nThen look."
    );
    // Must-fail control: the code itself never reaches the voice.
    assert!(!spoken(text).contains("cargo"));
}

#[test]
fn reads_addresses_as_link_and_drops_pictures_and_tags() {
    assert_eq!(
        spoken("See https://example.com/a?b=c or <https://x.dev> ![chart](c.png) <b>now</b> &amp; then"),
        "See link or link now & then"
    );
    // Must-fail control: a file name with a dot is not an address.
    assert_eq!(spoken("Open send.rs now"), "Open send.rs now");
}

#[test]
fn reads_a_table_as_its_cells() {
    let text = "| Name | Size |\n|---|---:|\n| **a.txt** | 2 KB |";
    assert_eq!(spoken(text), "Name, Size.\n\na.txt, 2 KB.");
    // Must-fail control: a line with a bar inside it is not a table row.
    assert_eq!(spoken("a | b"), "a | b");
}

#[test]
fn long_text_is_cut_at_a_sentence() {
    let said = spoken(&"Word. ".repeat(10_000));
    assert!(said.len() <= 40 * 1024);
    assert!(said.ends_with('.'));
    // Must-fail control: short text is read whole.
    assert_eq!(spoken("Word. Word."), "Word. Word.");
}

#[test]
fn a_reply_quotes_in_its_own_paragraph_as_desktop_writes_it() {
    assert_eq!(
        quoted_reply("first line\n\nsecond".into(), "  my answer".into()),
        "> first line\n>\n> second\n\nmy answer"
    );
    assert_eq!(quoted_reply("only".into(), "".into()), "> only");
    // Must-fail control: nothing to quote leaves the message as it is.
    assert_eq!(quoted_reply(" \n".into(), "plain".into()), "plain");
}

#[test]
fn a_sent_reply_splits_back_into_its_quote_and_words() {
    let sent = quoted_reply("first line\n\nsecond".into(), "my answer".into());
    assert_eq!(
        sent_quotes(sent),
        vec![
            MobileTextPart {
                quote: true,
                text: "first line\n\nsecond".into()
            },
            MobileTextPart {
                quote: false,
                text: "my answer".into()
            },
        ]
    );
    // Must-fail control: a paragraph with one line that isn't quoted stays words.
    let mixed = "> quoted\nnot quoted\n\nrest".to_owned();
    assert_eq!(
        sent_quotes(mixed.clone()),
        vec![MobileTextPart {
            quote: false,
            text: mixed
        }]
    );
}

#[test]
fn a_quote_in_the_middle_keeps_the_words_around_it() {
    let parts = sent_quotes("before\n\n> q\n\nafter".into());
    let quotes: Vec<_> = parts
        .iter()
        .map(|part| (part.quote, part.text.as_str()))
        .collect();
    assert_eq!(quotes, [(false, "before"), (true, "q"), (false, "after")]);
    // Must-fail control: a `>` inside a line is not a quote.
    assert_eq!(
        sent_quotes("a > b".into()),
        vec![MobileTextPart {
            quote: false,
            text: "a > b".into()
        }]
    );
}

#[test]
fn a_whole_message_quote_is_its_words_cut_to_600() {
    assert_eq!(
        reply_quote_of("# Plan\n\n- **Ship** it\n```\nlet x = 1;\n```".into()),
        "Plan\n\nShip it\nlet x = 1;"
    );
    let long = reply_quote_of("word ".repeat(400));
    assert!(long.chars().count() <= 600, "{}", long.chars().count());
    assert!(long.ends_with('…'));
    // Must-fail control: a short message is quoted whole, with no mark.
    assert_eq!(reply_quote_of("Short.".into()), "Short.");
}

#[test]
fn the_quoted_message_is_the_newest_that_holds_the_quote() {
    let rows = vec![
        "The **build** failed on CI".to_owned(),
        "Something else".to_owned(),
        "The build failed on CI again".to_owned(),
    ];
    assert_eq!(
        quoted_message("the build failed".into(), rows.clone()),
        Some(2)
    );
    assert_eq!(
        quoted_message("Something else".into(), rows.clone()),
        Some(1)
    );
    // Must-fail controls: words found nowhere, or too short to tell, name no message.
    assert_eq!(quoted_message("never said".into(), rows.clone()), None);
    assert_eq!(quoted_message("a".into(), rows), None);
}

#[test]
fn copy_joins_messages_in_order() {
    assert_eq!(
        copied_text(vec!["one ".into(), "".into(), "two".into()]),
        "one\n\ntwo"
    );
    // Must-fail control: one message is copied as it is, with nothing added.
    assert_eq!(copied_text(vec!["only".into()]), "only");
}

#[test]
fn a_quote_line_is_the_first_line_with_words_cut_to_160() {
    assert_eq!(
        quote_line(
            "
  
  Hello there  
second"
                .into()
        ),
        "Hello there"
    );
    let long = quote_line("x".repeat(400));
    assert_eq!(long.chars().count(), 160);
    assert!(long.ends_with('…'));
    // Must-fail control: a short line is kept whole, with no mark.
    assert_eq!(quote_line("short".into()), "short");
}
