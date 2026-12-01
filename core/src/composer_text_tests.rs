use super::*;

fn bot(id: &str, name: &str) -> MobileTaggableBot {
    MobileTaggableBot {
        id: id.into(),
        name: name.into(),
    }
}

#[test]
fn welcome_line_hashes_the_seed_as_desktop_does() {
    // Values from desktop's own hashSeed in Node (UTF-16 units, so the emoji counts as two).
    assert_eq!(hash_seed("__blank__"), 1_788_290_557);
    assert_eq!(hash_seed("t-empty"), 1_290_492_159);
    assert_eq!(
        hash_seed("b5c2e0d4-1f2a-4c1e-9b8a-77aa11223344"),
        1_904_699_017
    );
    assert_eq!(hash_seed("é🙂x"), 704_295_417);
}

#[test]
fn welcome_line_follows_the_hour_buckets() {
    // "t-empty" hashes to line 0, "thread-1" to line 1.
    let at = |hour| welcome_line(hour, "t-empty".into());
    assert_eq!(at(4), "Up late brainstorming?");
    assert_eq!(at(5), "Morning. What are we building?");
    assert_eq!(at(11), "Morning. What are we building?");
    assert_eq!(at(12), "What should we build?");
    assert_eq!(at(17), "What should we build?");
    assert_eq!(at(18), "Evening session?");
    assert_eq!(at(22), "Evening session?");
    assert_eq!(at(23), "Up late brainstorming?");
    assert_eq!(at(0), "Up late brainstorming?");
    assert_eq!(
        welcome_line(9, "thread-1".into()),
        "Fresh start. What's first?"
    );
    assert_eq!(
        welcome_line(20, "thread-1".into()),
        "What are we making tonight?"
    );
}

#[test]
fn skill_slash_opens_only_mid_message_after_whitespace() {
    let q = |before: &str, after: &str| skill_slash_query(before.into(), after.into());
    assert_eq!(q("fix this /rev", ""), Some("rev".into()));
    assert_eq!(q("first line\n/", ""), Some(String::new()));
    assert_eq!(q("first line\n/re", " more"), Some("re".into()));
    // The start of the message is the command list's.
    assert_eq!(q("/rev", ""), None);
    // Paths and words with a slash stay text.
    assert_eq!(q("open src/re", ""), None);
    assert_eq!(q("and/or", ""), None);
    assert_eq!(q("cd /usr", "/bin"), None);
    assert_eq!(q("look /a b", ""), None);
    assert_eq!(q("```\ncode /x", ""), None);
}

#[test]
fn a_pick_replaces_the_word_before_the_caret_and_keeps_the_rest() {
    let edit = |before: &str, after: &str, with: &str| {
        let e = replace_token_at_caret(before.into(), after.into(), with.into());
        (e.before, e.after)
    };
    assert_eq!(
        edit("ask @pl", "", "@Plusie"),
        ("ask @Plusie ".into(), String::new())
    );
    // Text already spaced after the caret keeps its own space, as on desktop.
    assert_eq!(
        edit("ask @pl", " now", "@Plusie"),
        ("ask @Plusie".into(), " now".into())
    );
    assert_eq!(
        edit("ask @pl", ", please", "@Plusie"),
        ("ask @Plusie".into(), ", please".into())
    );
    assert_eq!(edit("@", "", "@review"), ("@review ".into(), String::new()));
    assert_eq!(
        edit("line\n/re", "", "@review"),
        ("line\n@review ".into(), String::new())
    );
}

#[test]
fn taggable_bots_rank_starts_before_contains() {
    let bots = vec![
        bot("1", "Scout"),
        bot("2", "Plusie"),
        bot("3", "Ops Plus"),
        bot("4", "Atlas"),
    ];
    let names = |query: &str| -> Vec<String> {
        taggable_bots(bots.clone(), query.into())
            .into_iter()
            .map(|b| b.name)
            .collect()
    };
    assert_eq!(names("plu"), vec!["Plusie", "Ops Plus"]);
    assert_eq!(names("PLUS"), vec!["Plusie", "Ops Plus"]);
    assert_eq!(names(""), vec!["Scout", "Plusie", "Ops Plus", "Atlas"]);
    assert!(names("zz").is_empty());
    let many: Vec<_> = (0..12)
        .map(|i| bot(&i.to_string(), &format!("Bot {i}")))
        .collect();
    assert_eq!(taggable_bots(many, String::new()).len(), 8);
}

#[test]
fn bot_tags_match_desktops_format() {
    assert_eq!(
        bot_tag("b-scout".into(), "Scout".into()),
        "[@Scout](mousse://bot/b-scout)"
    );
    assert_eq!(
        bot_tag(
            "nod_7dhmg3herjv09znkb9d9z7kpzh:b1".into(),
            " Ops [beta]\nbot ".into()
        ),
        "[@Ops beta bot](mousse://bot/nod_7dhmg3herjv09znkb9d9z7kpzh:b1)"
    );
    assert_eq!(bot_tag("x".into(), "[]".into()), "[@bot](mousse://bot/x)");
    assert_eq!(
        bot_tag("x".into(), "a".repeat(80)),
        format!("[@{}](mousse://bot/x)", "a".repeat(60))
    );
}

#[test]
fn picked_bot_mentions_expand_when_the_message_goes() {
    let picked = vec![
        bot("b-ada", "Ada"),
        bot("b-ada2", "Ada Two"),
        bot("b-scout", "Scout"),
    ];
    let expand = |text: &str| expand_bot_mentions(text.into(), picked.clone());
    assert_eq!(
        expand("@Scout check this"),
        "[@Scout](mousse://bot/b-scout) check this"
    );
    assert_eq!(
        expand("ask @Ada Two, then @Ada."),
        "ask [@Ada Two](mousse://bot/b-ada2), then [@Ada](mousse://bot/b-ada)."
    );
    // Edited names, names inside words and addresses stay text.
    assert_eq!(expand("@Scoutx and me@Scout"), "@Scoutx and me@Scout");
    assert_eq!(expand("(@Scout)"), "([@Scout](mousse://bot/b-scout))");
    // A bot that was not picked is not tagged.
    assert_eq!(
        expand_bot_mentions("@Scout hi".into(), Vec::new()),
        "@Scout hi"
    );
    assert_eq!(expand("plain 🙂 @ text"), "plain 🙂 @ text");
}

#[test]
fn bot_tags_show_as_the_name_they_were_typed_as() {
    let tagged = expand_bot_mentions(
        "ask @Scout, then @Ada".into(),
        vec![
            bot("b-scout", "Scout"),
            bot("nod_7dhmg3herjv09znkb9d9z7kpzh:b1", "Ada"),
        ],
    );
    assert_eq!(plain_bot_tags(tagged), "ask @Scout, then @Ada");
    assert_eq!(
        plain_bot_tags("[@Scout](mousse://bot/b-scout/) ok".into()),
        "@Scout ok"
    );
    // Other links, broken tags and bare brackets stay as written.
    assert_eq!(
        plain_bot_tags("[@Scout](https://x.y) [@a](mousse://bot/) [@".into()),
        "[@Scout](https://x.y) [@a](mousse://bot/) [@"
    );
    assert_eq!(plain_bot_tags("no tags 🙂".into()), "no tags 🙂");
}
