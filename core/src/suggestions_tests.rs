use super::*;
use serde_json::json;

fn options() -> Value {
    // The shape desktop's `composer.options` answers (src/mms/bridge/remote/MmsBackend.ts).
    json!({
        "providers": [],
        "commands": [
            {"name": "new", "description": "Start a new thread", "argsHint": "[title]"},
            {"name": "usage", "description": "Open subscription usage"},
            {"name": "stop", "description": "Stop the running turn"},
            {"name": "steer", "description": "Inject guidance mid-turn (after the next tool call)", "argsHint": "<prompt>"},
            {"name": "skills", "description": "Pick a skill to use as the chat mode", "argsHint": "[filter]"},
            {"name": "not a name", "description": "x"}
        ],
        "skills": [
            {"id": "review", "name": "review", "description": "Review a pull request", "scope": "project"},
            {"id": "user:steering-notes", "name": "steering-notes", "description": "Keep notes", "scope": "user"},
            {"id": "review", "name": "review", "description": "duplicate"},
            {"name": "no id"}
        ]
    })
}

fn names(sections: &[MobileSuggestionSection]) -> Vec<(MobileSuggestionGroup, Vec<String>)> {
    sections
        .iter()
        .map(|section| {
            (
                section.group,
                section.items.iter().map(|item| item.name.clone()).collect(),
            )
        })
        .collect()
}

#[test]
fn keeps_only_commands_a_phone_runs_and_every_valid_skill() {
    let items = parse(&options());
    let shown: Vec<_> = items
        .iter()
        .map(|item| (item.kind, item.name.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (MobileSuggestionKind::Command, "new"),
            (MobileSuggestionKind::Command, "stop"),
            (MobileSuggestionKind::Command, "steer"),
            (MobileSuggestionKind::Command, "skills"),
            (MobileSuggestionKind::Skill, "review"),
            (MobileSuggestionKind::Skill, "steering-notes"),
        ]
    );
    assert_eq!(items[2].hint.as_deref(), Some("<prompt>"));
    assert_eq!(items[4].scope.as_deref(), Some("project"));
    assert!(
        parse(&json!({"providers": []})).is_empty(),
        "an older computer offers no list"
    );
}

#[test]
fn bounds_what_a_computer_sends() {
    let skills: Vec<_> = (0..1000)
        .map(|n| json!({"id": format!("s{n}"), "name": "x".repeat(500), "description": "d".repeat(5000)}))
        .collect();
    let items = parse(&json!({"skills": skills}));
    assert_eq!(items.len(), MAX_SKILLS);
    assert!(items
        .iter()
        .all(|item| item.name.len() <= 64 && item.description.len() <= 200));
}

#[test]
fn opens_only_on_a_single_slash_word() {
    assert_eq!(slash_query("/".into()).as_deref(), Some(""));
    assert_eq!(slash_query("/ste".into()).as_deref(), Some("ste"));
    assert_eq!(slash_query("/steer now".into()), None);
    assert_eq!(slash_query("hi /steer".into()), None);
    assert_eq!(slash_query("/usr/bin".into()), None);
    assert_eq!(slash_query(String::new()), None);
}

#[test]
fn groups_recent_picks_first_with_an_empty_query() {
    let items = parse(&options());
    let recent = vec![
        "skill:review".into(),
        "command:stop".into(),
        "command:gone".into(),
    ];
    assert_eq!(
        names(&slash_sections(items, String::new(), recent)),
        [
            (
                MobileSuggestionGroup::Recent,
                vec!["review".into(), "stop".into()]
            ),
            (
                MobileSuggestionGroup::Commands,
                vec!["new".into(), "steer".into(), "skills".into()]
            ),
            (MobileSuggestionGroup::Skills, vec!["steering-notes".into()]),
        ]
    );
}

#[test]
fn ranks_exact_then_prefix_then_contains_then_description() {
    let items = parse(&options());
    assert_eq!(
        names(&slash_sections(items.clone(), "STE".into(), vec![])),
        [
            (MobileSuggestionGroup::Commands, vec!["steer".into()]),
            (MobileSuggestionGroup::Skills, vec!["steering-notes".into()]),
        ]
    );
    // "turn" is only in descriptions.
    assert_eq!(
        names(&slash_sections(items.clone(), "turn".into(), vec![])),
        [(
            MobileSuggestionGroup::Commands,
            vec!["stop".into(), "steer".into()]
        )]
    );
    // A recent pick goes first among equally good matches, but never above a better one.
    assert_eq!(
        names(&slash_sections(
            items.clone(),
            "s".into(),
            vec!["command:skills".into()]
        )),
        [
            (
                MobileSuggestionGroup::Commands,
                vec!["skills".into(), "stop".into(), "steer".into(), "new".into()]
            ),
            (
                MobileSuggestionGroup::Skills,
                vec!["steering-notes".into(), "review".into()]
            ),
        ]
    );
    assert_eq!(
        names(&slash_sections(
            items.clone(),
            "stop".into(),
            vec!["command:steer".into()]
        )),
        [(MobileSuggestionGroup::Commands, vec!["stop".into()])]
    );
    assert!(slash_sections(items, "zzz".into(), vec![]).is_empty());
}

#[test]
fn finds_a_known_command_and_its_argument() {
    let items = parse(&options());
    let steer = slash_command("  /Steer  look at the tests  ".into(), items.clone()).unwrap();
    assert_eq!(
        (steer.item.name.as_str(), steer.argument.as_str()),
        ("steer", "look at the tests")
    );
    assert_eq!(
        slash_command("/stop".into(), items.clone())
            .unwrap()
            .argument,
        ""
    );
    assert_eq!(
        slash_command("/usage".into(), items.clone()),
        None,
        "not offered to a phone"
    );
    assert_eq!(
        slash_command("/review this".into(), items.clone()),
        None,
        "skills are not commands"
    );
    assert_eq!(slash_command("please /stop".into(), items), None);
}

#[test]
fn keeps_a_bounded_list_per_thread_and_falls_back_to_the_computer() {
    let items = parse(&options());
    remember("cache-a", "t1", items.clone());
    assert_eq!(kept("cache-a", "t1").items, items);
    assert_eq!(
        kept("cache-a", "other").items,
        items,
        "same computer, another thread"
    );
    assert!(kept("cache-b", "t1").items.is_empty());
    for n in 0..MAX_THREADS + 4 {
        remember("cache-c", &format!("t{n}"), vec![]);
    }
    assert!(
        kept("cache-a", "t1").items.is_empty(),
        "the oldest list was dropped"
    );
    remember("cache-d", "t", items);
    forget_suggestions("cache-d");
    assert!(kept("cache-d", "t").items.is_empty());
}

#[test]
fn finds_an_at_query_only_where_desktop_opens_it() {
    assert_eq!(mention_query("@".into()).as_deref(), Some(""));
    assert_eq!(
        mention_query("look at @src/ma".into()).as_deref(),
        Some("src/ma")
    );
    assert_eq!(mention_query("(@rev".into()).as_deref(), Some("rev"));
    assert_eq!(mention_query("mail me@home".into()), None);
    assert_eq!(
        mention_query("@src now".into()),
        None,
        "the caret has left the word"
    );
    assert_eq!(mention_query("```\n@x".into()), None, "inside a code fence");
    assert_eq!(mention_query("plain".into()), None);
}

#[test]
fn replaces_the_word_being_typed() {
    assert_eq!(
        replace_trailing_token("/ste".into(), "/steer".into()),
        "/steer "
    );
    assert_eq!(
        replace_trailing_token("look at @src/ma".into(), "@src/main.rs".into()),
        "look at @src/main.rs "
    );
    assert_eq!(
        replace_trailing_token("é @r".into(), "@review".into()),
        "é @review "
    );
}

#[test]
fn offers_at_most_five_skills_for_a_mention() {
    let skills: Vec<_> = (0..8)
        .map(|n| MobileSuggestion {
            kind: MobileSuggestionKind::Skill,
            id: format!("s{n}"),
            name: format!("skill-{n}"),
            description: String::new(),
            hint: None,
            aliases: vec![],
            scope: None,
        })
        .chain(
            parse(&options())
                .into_iter()
                .filter(|item| item.kind == MobileSuggestionKind::Command),
        )
        .collect();
    let found = mention_skills(skills.clone(), String::new());
    assert_eq!(found.len(), 5);
    assert!(found
        .iter()
        .all(|item| item.kind == MobileSuggestionKind::Skill));
    assert_eq!(mention_skills(skills, "skill-7".into())[0].name, "skill-7");
}

#[test]
fn takes_the_first_whole_skill_token_out_of_a_message() {
    let items = parse(&options());
    let token = take_skill_token("@review check the login flow".into(), items.clone()).unwrap();
    assert_eq!(
        (token.skill_id.as_str(), token.text.as_str()),
        ("review", "check the login flow")
    );
    let token =
        take_skill_token("please @steering-notes, then stop".into(), items.clone()).unwrap();
    assert_eq!(
        (token.skill_id.as_str(), token.text.as_str()),
        ("user:steering-notes", "please , then stop")
    );
    assert_eq!(
        take_skill_token("mail @reviewer now".into(), items.clone()),
        None,
        "not a whole word"
    );
    assert_eq!(take_skill_token("a@review".into(), items.clone()), None);
    assert_eq!(take_skill_token("no token".into(), items), None);
}

#[test]
fn keeps_file_results_relative_and_bounded() {
    let rows: Vec<_> = (0..30)
        .map(|n| json!({"path": format!("src/f{n}.rs"), "kind": "file"}))
        .collect();
    let found = file_matches("f".into(), &json!({"results": rows}));
    assert_eq!(found.items.len(), 20);
    let found = file_matches(
        "x".into(),
        &json!({"results": [
            {"path": "\\src\\lib", "kind": "directory"},
            {"path": "../outside", "kind": "file"},
            {"path": "", "kind": "file"}
        ]}),
    );
    assert_eq!(
        found.items,
        [MobileFileMatch {
            path: "src/lib".into(),
            folder: true
        }]
    );
}
