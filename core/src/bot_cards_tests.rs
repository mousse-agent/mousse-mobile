use super::*;

fn message(field: &str, card: Value) -> Value {
    let mut message = json!({"seq":7,"id":"m7","author":"bot","text":"…"});
    message[field] = card;
    message
}

fn labels(card: &MobileBotCard) -> Vec<&str> {
    card.choices
        .iter()
        .map(|choice| choice.label.as_str())
        .collect()
}

#[test]
fn asks_offer_the_desktop_choices_until_settled_then_say_what_happened() {
    let ask = |extra: Value| {
        let mut ask = json!({"askId":"esc_1","title":"use the browser","status":"open"});
        ask.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        MobileBotCard::parse(&message("ask", ask), "Scout")
    };
    // Inputs: status × once × loading × the automation title form.
    let open = ask(json!({})).unwrap();
    assert_eq!(labels(&open), ["Allow", "Not now"]);
    assert!(open
        .choices
        .iter()
        .all(|choice| choice.unavailable.is_none()));
    let once = ask(json!({"once":true})).unwrap();
    assert_eq!(
        labels(&once),
        ["Allow once", "Allow Full commands", "Not now"]
    );
    let loading = ask(json!({"loading":true})).unwrap();
    assert_eq!(
        loading.choices[0].unavailable.as_deref(),
        Some("Its tools are still loading")
    );
    assert_eq!(loading.choices[1].unavailable, None, "Not now stays open");
    for (status, title, note, line) in [
        (
            "allowed",
            "use the browser",
            None,
            "You let Scout use the browser",
        ),
        (
            "allowed",
            "let ‘Daily’ run",
            None,
            "You let Scout’s automation ‘Daily’ run",
        ),
        (
            "not_now",
            "use the browser",
            None,
            "You said not now to Scout: use the browser",
        ),
        (
            "withdrawn",
            "use the browser",
            None,
            "Scout no longer needs to use the browser",
        ),
        (
            "withdrawn",
            "let ‘Daily’ run",
            Some("It ended. Nothing was allowed."),
            "It ended. Nothing was allowed.",
        ),
    ] {
        let card = ask(json!({"status":status,"title":title,"note":note})).unwrap();
        assert_eq!(card.settled.as_deref(), Some(line));
        assert!(card.choices.is_empty() && !card.open());
    }
    let details = ask(json!({"note":"Only this folder.",
        "details":{"summary":"Folders","items":["~/A","~/B"],"more":"And 2 more"}}))
    .unwrap();
    assert_eq!(
        details.lines,
        ["Only this folder.", "Folders: ~/A, ~/B", "And 2 more"]
    );
    assert!(ask(json!({"status":"unknown"})).is_none());
}

#[test]
fn questions_follow_the_desktop_statuses() {
    let question = |extra: Value| {
        let mut question = json!({"questionId":"q_1","status":"open",
            "choices":[{"label":"Blue"},{"label":"Green","detail":"Darker"}]});
        question
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        MobileBotCard::parse(&message("question", question), "Scout")
    };
    let open = question(json!({"other":true})).unwrap();
    assert_eq!(labels(&open), ["Blue", "Green"]);
    assert_eq!(open.choices[1].detail.as_deref(), Some("Darker"));
    assert!(open.other && open.title.is_empty());
    for (extra, settled, answerable) in [
        (json!({"status":"moved_on"}), None, true),
        (
            json!({"status":"answered","by":"chat","answer":"teal"}),
            Some("Answered in chat: teal"),
            false,
        ),
        (
            json!({"status":"answered","answer":"Blue"}),
            Some("Answered: Blue"),
            false,
        ),
        (
            json!({"status":"withdrawn"}),
            Some("No longer needed"),
            false,
        ),
        (
            json!({"status":"defaulted","answer":"Blue"}),
            Some("No answer · went with Blue"),
            true,
        ),
        (
            json!({"status":"defaulted"}),
            Some("No answer · went ahead"),
            true,
        ),
        (
            json!({"status":"defaulted","answer":"Blue","late":"Green"}),
            Some("Went with Blue · you said Green"),
            false,
        ),
    ] {
        let card = question(extra.clone()).unwrap();
        assert_eq!(card.settled.as_deref(), settled, "{extra}");
        assert_eq!(!card.choices.is_empty(), answerable, "{extra}");
        assert_eq!(card.open(), answerable, "{extra}");
    }
    // Only the latest row of a nudged question carries it.
    assert!(question(json!({"nudged":true})).is_none());
    assert!(question(json!({"status":"answered","nudge":"Still there?"})).is_none());
    assert!(question(json!({"nudge":"Still there?"})).is_some());
}

#[test]
fn held_actions_show_everything_they_send_or_are_not_offered() {
    let action = |extra: Value| {
        let mut action = json!({"actionId":"act_1","digest":"d1","title":"Send\n email",
            "serverName":"Mail","status":"open","hasHiddenValues":false,"hiddenPaths":[],
            "args":{"body":"Hi\nthere","cc":[],"meta":{"$mousse":"literal",
                "value":{"$mousse":"hidden","text":"hidden · will be sent"}},
                "nested":{"n":1,"ok":true},"to":"a@example.com"}});
        action
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        MobileBotCard::parse(&message("action", action), "Scout").unwrap()
    };
    let open = action(json!({}));
    assert_eq!(open.title, "Send email · Mail");
    assert_eq!(open.digest.as_deref(), Some("d1"));
    assert_eq!(labels(&open), ["Send", "Not now"]);
    // A literal wrapper is shown as it is, never read as a hidden marker.
    assert_eq!(
        open.content.as_deref(),
        Some(
            "body:\n  Hi\n  there\ncc: []\nmeta:\n  $mousse: hidden\n  text: hidden · will be sent\nnested:\n  n: 1\n  ok: true\nto: a@example.com"
        )
    );
    let hidden = action(
        json!({"hasHiddenValues":true,"hiddenPaths":[["auth","token"],["key"]],
        "args":{"key":{"$mousse":"hidden","text":"hidden · will be sent"}}}),
    );
    assert_eq!(
        hidden.content.as_deref(),
        Some("key: hidden · will be sent")
    );
    assert_eq!(
        hidden.lines,
        ["Hidden values will be sent: auth → token; key"]
    );
    // Too large to show in full: never offered for sending.
    for extra in [
        json!({"tooLarge":true,"args":null}),
        json!({"args":{"body":"x".repeat(CONTENT_BYTES + 1)}}),
    ] {
        let card = action(extra);
        assert_eq!(card.content, None);
        assert_eq!(labels(&card), ["Not now"]);
        assert_eq!(card.lines, [TOO_LARGE]);
    }
    for (extra, settled) in [
        (json!({"status":"approved"}), "Waiting for Mail…"),
        (json!({"status":"running"}), "Sending…"),
        (json!({"status":"done"}), "Sent"),
        (json!({"status":"failed"}), "Not sent"),
        (
            json!({"status":"failed","result":{"toolReportedError":true}}),
            "The tool reported an error",
        ),
        (
            json!({"status":"failed","result":{"notSentInTime":true,"text":"Too late."}}),
            "Too late.",
        ),
        (
            json!({"status":"uncertain"}),
            "Couldn't tell if it went through",
        ),
        (json!({"status":"expired"}), "Expired · not sent"),
        (json!({"status":"declined"}), "Not sent"),
        (json!({"forgotten":true}), "Forgotten"),
    ] {
        let card = action(extra.clone());
        assert_eq!(card.settled.as_deref(), Some(settled), "{extra}");
        assert!(card.choices.is_empty(), "{extra}");
    }
}

#[test]
fn a_card_shown_must_match_the_computer_before_an_answer_goes() {
    let card = |title: &str, digest: &str| {
        MobileBotCard::parse(
            &message(
                "action",
                json!({"actionId":"act_1","digest":digest,"title":title,"serverName":"Mail",
                "status":"open","args":{}}),
            ),
            "Scout",
        )
        .unwrap()
    };
    let shown = card("Send", "d1");
    assert!(same(&card("Send", "d1"), &shown));
    assert!(!same(&card("Send", "d2"), &shown));
    assert!(!same(&card("Delete", "d1"), &shown));
    let mut blocked = shown.clone();
    blocked.blocked = Some(FULL_NEEDED.into());
    assert!(
        same(&shown, &blocked),
        "this phone's own access is not compared"
    );
}

#[test]
fn refusals_use_the_desktop_words() {
    let conflict = |reason: &str| {
        refused(rpc::refusal(&json!({"code":"conflict","message":"The same identifier was used with different content.","details":{"reason":reason}})))
            .reason
    };
    assert_eq!(conflict("bot_action_settled"), ANSWERED);
    assert_eq!(conflict("bot_action_changed"), CHANGED);
    assert_eq!(
        conflict("bot_action_unreachable"),
        "This could not be sent from here. Open it on the computer to see what happened."
    );
    let ask = refused(rpc::refusal(
        &json!({"code":"conflict","message":"This was already answered."}),
    ));
    assert_eq!(ask.reason, ANSWERED);
    let access = refused(rpc::refusal(&json!({"code":"forbidden",
        "message":"Allow this on the computer.","details":{"reason":"full_access_needed"}})));
    assert_eq!(access.kind, CallFailureKind::AccessDenied);
    assert_eq!(access.reason, "Allow this on the computer.");
}
