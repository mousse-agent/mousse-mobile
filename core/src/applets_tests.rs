use super::super::{
    applet_document::{
        mobile_applet_appearance_script, mobile_applet_document, mobile_applet_event,
        MobileAppletAppearance, MobileAppletColors, MobileAppletEvent,
    },
    show_cards::{card, cards, gallery_places, mobile_show_cards},
    MobileChecklistState, MobileFactRow, MobileNoticeKind, MobileShowCard,
};
use super::*;

fn appearance(dark: bool) -> MobileAppletAppearance {
    MobileAppletAppearance {
        dark,
        reduced_motion: false,
        font_size: 15.0,
        colors: MobileAppletColors {
            canvas: 0xFF000000,
            raised: 0xFF111113,
            elevated: 0xFF1A1A1A,
            sunken: 0xFF0D0D0D,
            text: 0xFFE6E6E6,
            text_secondary: 0xFFA3A3A3,
            text_muted: 0xFF969696,
            line: 0x13FFFFFF,
            line_strong: 0x21FFFFFF,
            accent: 0xFFA785C7,
            accent_pale: 0xFFB79BD1,
            accent_deep: 0xFF896DA3,
            on_accent: 0xFF15121B,
            success: 0xFF4FD08A,
            warning: 0xFFF2B84B,
            danger: 0xFFF26D7D,
            running: 0xFF6EA8FF,
        },
    }
}

fn reference_json(title: &str) -> Value {
    json!({"appletId":"applet_0123","revisionId":"rev_0456","sourceHash":"ab12","title":title,"description":"d"})
}

#[test]
fn references_are_read_from_bot_messages_and_thread_replies_and_bad_ones_are_dropped() {
    let bot = json!({"applets":[
        {"reference":reference_json("Progress")},
        {"reference":{"appletId":"../etc","revisionId":"rev_1","sourceHash":"a","title":"Bad","description":""}},
        {"reference":{"appletId":"a","revisionId":"r","title":"No hash","description":""}}
    ]});
    let shown = bot_applets(&bot);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "Progress");
    assert_eq!(shown[0].revision_id, "rev_0456");
    let reply = json!({"role":"assistant","content":"x","presentationParts":[
        {"type":"text","text":"Here is the chart. "},
        {"type":"applet","reference":reference_json("Chart")},
        {"type":"text","text":" Tap to expand."}
    ]});
    assert_eq!(thread_applets(&reply)[0].title, "Chart");
    assert_eq!(
        thread_words(&reply).as_deref(),
        Some("Here is the chart.\n\nTap to expand.")
    );
    // Control: a reply with only text parts keeps its own words.
    assert_eq!(
        thread_words(&json!({"presentationParts":[{"type":"text","text":"a"}]})),
        None
    );
    // At most three per message, as on desktop.
    let many = json!({"applets":(0..5).map(|_| json!({"reference":reference_json("x")})).collect::<Vec<_>>()});
    assert_eq!(bot_applets(&many).len(), 3);
}

#[test]
fn applet_fences_are_cut_from_a_replys_words() {
    let text =
        "Before\n```mousse-applet\n{\"html\":\"<b>secret</b>\"}\n```\nAfter\n```js\nlet a = 1\n```";
    assert_eq!(
        cut_applet_fences(text),
        "Before\nAfter\n```js\nlet a = 1\n```"
    );
    assert_eq!(
        cut_applet_fences("A\n~~~~ mousse-applet\n{}\n~~~~\nB"),
        "A\nB"
    );
    // An unfinished fence runs to the end and never shows its source.
    assert_eq!(
        cut_applet_fences("A\n```mousse-applet\n{\"js\":\"steal()\""),
        "A"
    );
    // Control: a shorter closing fence doesn't end it.
    assert_eq!(
        cut_applet_fences("A\n````mousse-applet\n```\nB\n````\nC"),
        "A\nC"
    );
}

#[test]
fn pages_join_only_when_they_fit_together() {
    let source = br#"{"html":"<p>hi</p>","css":"","js":""}"#.to_vec();
    let size = source.len() as u64;
    let halves = [source[..10].to_vec(), source[10..].to_vec()];
    let mut at = 0;
    let joined = join_pages(
        |offset| {
            let part = halves[at].clone();
            at += 1;
            Ok((size, offset as u64, part))
        },
        1024,
    )
    .unwrap();
    assert_eq!(joined, source);
    // Must-fail controls: a page at the wrong place, a size that changes, a source over the limit, an empty page.
    assert!(join_pages(|_| Ok((size, 3, source.clone())), 1024).is_err());
    let mut first = true;
    assert!(join_pages(
        |offset| {
            let size = if first { size } else { size + 1 };
            first = false;
            Ok((size, offset as u64, halves[usize::from(offset > 0)].clone()))
        },
        1024
    )
    .is_err());
    assert_eq!(
        join_pages(|_| Ok((size, 0, source.clone())), 8),
        Err("Too large to open on a phone")
    );
    assert!(join_pages(|_| Ok((size, 0, Vec::new())), 1024).is_err());
}

#[test]
fn the_page_is_locked_down_and_carries_the_applet_its_data_and_the_phones_look() {
    let source = json!({"html":"<div id=bar></div>","css":"#bar{height:8px}</STYLE><script>bad()</script>",
        "js":"document.title='</script><script>bad()'","data":{"label":"</script>"}});
    let page = mobile_applet_document(
        source.to_string(),
        Some(r#"{"done":3}"#.into()),
        appearance(true),
    )
    .unwrap();
    // Nothing loads from anywhere; only scripts with this page's nonce run.
    let policy = "default-src 'none'; script-src 'nonce-";
    assert!(page.contains(policy));
    for rule in [
        "connect-src 'none'",
        "img-src data:",
        "frame-src 'none'",
        "form-action 'none'",
        "base-uri 'none'",
    ] {
        assert!(page.contains(rule), "{rule}");
    }
    let nonce = page
        .split("'nonce-")
        .nth(1)
        .unwrap()
        .split('\'')
        .next()
        .unwrap();
    assert_eq!(nonce.len(), 48);
    assert_eq!(
        page.matches(&format!("<script nonce=\"{nonce}\">")).count(),
        2
    );
    // The applet's source can't close its own style or script element, and data can't close the bootstrap.
    assert!(!page.contains("</STYLE><script>bad()"));
    assert!(!page.contains("'</script><script>bad()'"));
    assert!(page.contains("\"label\":\"\\u003c/script>\""));
    assert!(page.contains(r#"state:{"done":3}"#));
    // The phone's dark theme as desktop's variables, and the bridge to the app.
    assert!(page.contains(r##""--accent":"#a785c7""##));
    assert!(page.contains(r#""--accent-rgb":"167,133,199""#));
    assert!(page.contains(r#""--ui-line":"rgba(255,255,255,0.075)""#));
    assert!(page.contains(r#""colorScheme":"dark""#));
    assert!(page.contains("messageHandlers.mousseApplet") && page.contains("MousseAppletHost"));
    // Icons come from the phone's own set under desktop's names.
    assert!(page.contains(r#""alert-triangle":[["path""#));
    // Host styles never size the page to its frame, so a page's height is its content's (desktop's "blue line" bug).
    let host = page
        .split("mousse-applet-host-style\">")
        .nth(1)
        .unwrap()
        .split("</style>")
        .next()
        .unwrap();
    assert!(!host.contains("height:100%") && !host.contains("vh"));
    // Control: something that isn't an applet's source makes no page.
    assert!(mobile_applet_document(r#"{"html":"x"}"#.into(), None, appearance(true)).is_none());
    assert!(mobile_applet_appearance_script(appearance(false)).contains(r#""colorScheme":"light""#));
}

#[test]
fn page_reports_are_checked() {
    let event = |raw: &str| mobile_applet_event(raw.into());
    assert_eq!(
        event(r#"{"type":"ready","payload":null}"#),
        Some(MobileAppletEvent::Ready)
    );
    assert_eq!(
        event(r#"{"type":"resize","payload":57.4}"#),
        Some(MobileAppletEvent::Resize { height: 57 })
    );
    // A page that reports no height (content out of flow) still gets a visible row; a huge one is capped.
    assert_eq!(
        event(r#"{"type":"resize","payload":0}"#),
        Some(MobileAppletEvent::Resize { height: 32 })
    );
    assert_eq!(
        event(r#"{"type":"resize","payload":99999}"#),
        Some(MobileAppletEvent::Resize { height: 4096 })
    );
    assert_eq!(event(r#"{"type":"resize","payload":"tall"}"#), None);
    assert_eq!(
        event(r#"{"type":"state","payload":{"tab":2}}"#),
        Some(MobileAppletEvent::State {
            json: r#"{"tab":2}"#.into()
        })
    );
    let big = format!(
        r#"{{"type":"state","payload":"{}"}}"#,
        "x".repeat(41 * 1024)
    );
    assert_eq!(event(&big), None);
    assert_eq!(
        event(r#"{"type":"conversation-input","payload":"  "}"#),
        None
    );
    assert_eq!(event(r#"{"type":"navigate","payload":"https://x"}"#), None);
    assert_eq!(event(&"x".repeat(70_000)), None);
}

#[test]
fn every_card_kind_parses_within_desktops_limits() {
    let facts = card(&json!({"type":"facts","title":"  Phone\n app ","rows":[{"label":"Version","value":"0.1.3"},{"label":"Builds","value":4},{"label":"x"}]})).unwrap();
    assert_eq!(
        facts,
        MobileShowCard::Facts {
            title: Some("Phone app".into()),
            rows: vec![
                MobileFactRow {
                    label: "Version".into(),
                    value: "0.1.3".into()
                },
                MobileFactRow {
                    label: "Builds".into(),
                    value: "4".into()
                },
            ],
        }
    );
    let MobileShowCard::Checklist { items, .. } = card(&json!({"type":"checklist","items":[
        {"text":"Rust","state":"done"},{"text":"Android","state":"doing"},{"text":"iOS","state":"todo"},
        {"text":"Web","state":"skipped"},{"text":"Odd","state":"maybe"}]})).unwrap() else { panic!() };
    assert_eq!(
        items.iter().map(|item| item.state).collect::<Vec<_>>(),
        [
            MobileChecklistState::Done,
            MobileChecklistState::Doing,
            MobileChecklistState::Todo,
            MobileChecklistState::Skipped
        ]
    );
    assert!(matches!(
        card(&json!({"type":"progress","label":"Build","done":3,"total":5,"note":"iOS next"})),
        Some(MobileShowCard::Progress {
            done: 3,
            total: 5,
            ..
        })
    ));
    // Must-fail controls: more done than total, no total, a total over desktop's limit.
    assert_eq!(
        card(&json!({"type":"progress","label":"x","done":6,"total":5})),
        None
    );
    assert_eq!(
        card(&json!({"type":"progress","label":"x","done":0,"total":0})),
        None
    );
    assert_eq!(
        card(&json!({"type":"progress","label":"x","done":0,"total":2_000_000})),
        None
    );
    let MobileShowCard::Gallery { title, pictures } =
        card(&json!({"type":"gallery","title":"Shots","files":[
        {"name":"a.png","path":"gallery/a.png","caption":"Before"},
        {"name":"b.png","path":"/etc/b.png"},
        {"name":"c.svg","path":"gallery/c.svg"},
        {"name":"d.webp","path":"gallery/d.webp"}]}))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(title.as_deref(), Some("Shots"));
    assert_eq!(
        pictures
            .iter()
            .map(|p| (p.name.as_str(), p.path.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("Before", Some("gallery/a.png")),
            ("d.webp", Some("gallery/d.webp"))
        ]
    );
    for (value, kind) in [
        (
            json!({"type":"automation","jobId":"j","name":"Morning digest","label":"every weekday · 09:00"}),
            MobileNoticeKind::Automation,
        ),
        (
            json!({"type":"watcher","watcherId":"w","title":"Build watch","command":"npm run build"}),
            MobileNoticeKind::Watcher,
        ),
        (
            json!({"type":"offer","offerId":"o","message":"Run the tests","computer":"studio","state":"delivered","sentTo":"Pip"}),
            MobileNoticeKind::Offer,
        ),
        (
            json!({"type":"sandbox","computer":"studio","reason":"missing","text":"bwrap is missing","repair":"install"}),
            MobileNoticeKind::Sandbox,
        ),
    ] {
        let Some(MobileShowCard::Notice {
            kind: found, lines, ..
        }) = card(&value)
        else {
            panic!("{value}")
        };
        assert_eq!(found, kind);
        assert!(!lines.is_empty());
    }
    let long = "w".repeat(500);
    let Some(MobileShowCard::Checklist { items, .. }) = card(&json!({"type":"checklist","items":
        (0..30).map(|_| json!({"text":long,"state":"todo"})).collect::<Vec<_>>()}))
    else {
        panic!()
    };
    assert_eq!(items.len(), 20);
    assert_eq!(items[0].text.chars().count(), 200);
}

#[test]
fn a_message_says_when_a_card_was_left_out_and_its_gallery_pictures_are_known() {
    let (shown, missed) = cards(&json!({"cards":[
        {"type":"facts","rows":[{"label":"a","value":"b"}]},
        {"type":"poll"},
        {"type":"gallery","files":[{"name":"a.png","path":"g/a.png"}]}
    ]}));
    assert_eq!(shown.len(), 2);
    assert!(missed);
    assert_eq!(gallery_places(&shown), ["g/a.png"]);
    let (_, missed) =
        cards(&json!({"cards":[{"type":"facts","rows":[{"label":"a","value":"b"}]}]}));
    assert!(!missed);
}

/// The demo's bot chat with every card kind and its applets, read by the same parsers the phone uses, so the screen
/// walk shows what a real chat would.
#[test]
fn the_demo_cards_and_applets_parse_as_a_real_chat_would() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/demo/demo.json");
    let demo: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let messages = demo["botChats"]["b-ledger"]["messages"].as_array().unwrap();
    let all: Vec<MobileShowCard> = messages
        .iter()
        .flat_map(|message| mobile_show_cards(message.to_string()))
        .collect();
    let kinds: Vec<&str> = all
        .iter()
        .map(|card| match card {
            MobileShowCard::Facts { .. } => "facts",
            MobileShowCard::Checklist { .. } => "checklist",
            MobileShowCard::Progress { .. } => "progress",
            MobileShowCard::Gallery { .. } => "gallery",
            MobileShowCard::Notice { kind, .. } => match kind {
                MobileNoticeKind::Automation => "automation",
                MobileNoticeKind::Watcher => "watcher",
                MobileNoticeKind::Offer => "offer",
                MobileNoticeKind::Sandbox => "sandbox",
            },
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "progress",
            "checklist",
            "facts",
            "gallery",
            "automation",
            "watcher",
            "offer",
            "sandbox"
        ]
    );
    let applets: Vec<MobileAppletRef> = messages
        .iter()
        .flat_map(|message| mobile_bot_applets(message.to_string()))
        .collect();
    let ids: Vec<&str> = applets
        .iter()
        .map(|applet| applet.applet_id.as_str())
        .collect();
    assert_eq!(ids, ["app-progress", "build-times", "release-board"]);
    // Every applet the demo serves builds a page; the one it doesn't serve is the fallback.
    for id in ["app-progress", "build-times"] {
        let source = demo["applets"][id]["source"].to_string();
        assert!(
            mobile_applet_document(source, None, appearance(true)).is_some(),
            "{id}"
        );
    }
    assert!(demo["applets"]["release-board"].is_null());

    // Must fail: a card of a kind the phone doesn't know, or one that doesn't parse, isn't drawn.
    let broken =
        json!({"cards":[{"type":"progress","label":"x","done":9,"total":5},{"type":"poll"}]});
    assert!(mobile_show_cards(broken.to_string()).is_empty());
    assert!(mobile_show_cards("not json".into()).is_empty());
    assert!(
        mobile_bot_applets(json!({"applets":[{"reference":{"appletId":"a b"}}]}).to_string())
            .is_empty()
    );
}
