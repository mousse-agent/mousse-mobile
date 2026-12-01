use super::*;
use serde_json::json;
use MobileNoticeTone::*;

/// The notice as the owner's phone showed it, raw, in a user bubble (0.1.2).
const MONITOR_ENDED: &str = r#"<mousse_notice kind="monitor_event" ref="bg-7c0581fc">
Your background command bg-7c0581fc ("Sol and Astra review PR #60"):

It ended: its command exited with code 0.

Its last output:

<quoted from="command output">
sol: VERDICT: CHANGES REQUESTED
astra: VERDICT: CHANGES REQUESTED

</quoted>
</mousse_notice>"#;

fn user(content: &str) -> Value {
    json!({"id": "m1", "role": "user", "content": content})
}

fn only_line(reading: &Reading) -> &MobileNoticeLine {
    let notice = reading.notice.as_ref().expect("a notice");
    assert_eq!(notice.lines.len(), 1, "{notice:?}");
    &notice.lines[0]
}

fn no_tags(reading: &Reading) {
    let mut shown = reading.text.clone().unwrap_or_default();
    for line in reading.notice.iter().flat_map(|notice| &notice.lines) {
        shown.push_str(&line.name);
        shown.push_str(&line.detail);
        for part in &line.words {
            shown.push_str(&part.text);
        }
    }
    for tag in ["<mousse", "</mousse", "<quoted", "</quoted", "kind=\""] {
        assert!(!shown.contains(tag), "{tag} shown in {shown:?}");
    }
}

#[test]
fn the_monitor_notice_from_the_phone_is_a_quiet_command_row_with_its_output() {
    let reading = read(&user(MONITOR_ENDED), MONITOR_ENDED);
    assert_eq!(reading.notice.as_ref().unwrap().kind, "monitor_event");
    let line = only_line(&reading);
    assert_eq!(line.icon, "terminal");
    assert_eq!(line.name, "Command “Sol and Astra review PR #60”");
    assert_eq!(line.detail, "finished");
    assert_eq!(line.tone, Done);
    assert_eq!(
        line.words,
        vec![MobileNoticePart {
            text: "sol: VERDICT: CHANGES REQUESTED\nastra: VERDICT: CHANGES REQUESTED".into(),
            mono: true
        }]
    );
    assert!(reading.sender.is_none() && !reading.hidden);
    no_tags(&reading);
}

#[test]
fn a_command_that_failed_says_its_exit_code() {
    let text = MONITOR_ENDED.replace("code 0", "code 3");
    let line = only_line(&read(&user(&text), &text)).clone();
    assert_eq!(
        (line.detail.as_str(), line.tone),
        ("exited with code 3", Failed)
    );
}

#[test]
fn the_fields_on_the_message_win_over_its_text() {
    let mut value = user(MONITOR_ENDED);
    value["subagentNotice"] = json!([{
        "delegationId": "bg-7c0581fc", "childThreadId": "t1", "title": "Sol and Astra review PR #60",
        "runStatus": "completed", "fullyShown": true, "event": "monitor",
        "monitor": {"kind": "background", "lines": [], "end": {"reason": "exit", "code": 0},
            "tail": "sol: VERDICT: CHANGES REQUESTED\n"}
    }]);
    let reading = read(&value, MONITOR_ENDED);
    assert_eq!(reading.notice.as_ref().unwrap().kind, "monitor");
    let line = only_line(&reading);
    assert_eq!(
        (line.name.as_str(), line.detail.as_str()),
        ("Command “Sol and Astra review PR #60”", "finished")
    );
    assert_eq!(
        line.words,
        vec![MobileNoticePart {
            text: "sol: VERDICT: CHANGES REQUESTED".into(),
            mono: true
        }]
    );
}

#[test]
fn structured_items_read_in_desktops_words() {
    let item = |extra: Value| {
        let mut item = json!({"delegationId": "d", "childThreadId": "c", "title": "API  reviewer", "runStatus": "completed", "fullyShown": true});
        for (key, value) in extra.as_object().unwrap() {
            item[key] = value.clone();
        }
        item
    };
    let cases = [
        (item(json!({})), "agent", "API reviewer", "finished", Done),
        (
            item(json!({"fullyShown": false})),
            "agent",
            "API reviewer",
            "finished · partial result",
            Done,
        ),
        (
            item(json!({"runStatus": "failed"})),
            "agent",
            "API reviewer",
            "failed",
            Failed,
        ),
        (
            item(json!({"event": "question"})),
            "question",
            "API reviewer",
            "asked a question",
            Asking,
        ),
        (
            item(json!({"event": "stopped"})),
            "agent",
            "API reviewer",
            "was stopped",
            Stopped,
        ),
        (
            item(json!({"title": null, "runStatus": "weird"})),
            "agent",
            "Subagent",
            "ended (weird)",
            Stopped,
        ),
        (
            item(json!({"event": "note", "note": {"from": "parent", "text": "Use the new API."}})),
            "note",
            "Parent “API reviewer”",
            "sent a note",
            Done,
        ),
        (
            item(
                json!({"event": "wake", "title": "Following up · acme/app#12 merged", "wake": {"brief": "Check CI"}}),
            ),
            "wake",
            "Wake-up",
            "acme/app#12 merged",
            Done,
        ),
        (
            item(
                json!({"event": "monitor", "title": "Build log", "monitor": {"kind": "command", "lines": ["a", "b"], "dropped": 1}}),
            ),
            "terminal",
            "Monitor “Build log”",
            "3 new lines",
            Done,
        ),
        (
            item(
                json!({"event": "monitor", "title": null, "monitor": {"kind": "keep_working", "lines": [], "end": {"reason": "timeout", "minutes": 10}}}),
            ),
            "terminal",
            "Waiting",
            "timed out after 10 min",
            Stopped,
        ),
    ];
    for (item, icon, name, detail, tone) in cases {
        let value =
            json!({"id": "m", "role": "user", "content": "anything", "subagentNotice": [item]});
        let line = only_line(&read(&value, "anything")).clone();
        assert_eq!(
            (
                line.icon.as_str(),
                line.name.as_str(),
                line.detail.as_str(),
                line.tone
            ),
            (icon, name, detail, tone)
        );
    }
}

#[test]
fn settle_and_background_notices_name_the_thread_or_task() {
    let value = json!({"id": "m", "role": "user", "content": "x", "settleNotice": [
        {"watchId": "w", "threadId": "t", "title": "Fix login", "event": "ended", "status": "completed", "cut": true},
        {"watchId": "w2", "threadId": "t2", "title": null, "event": "needs_input"}
    ]});
    let notice = read(&value, "x").notice.unwrap();
    let lines: Vec<_> = notice
        .lines
        .iter()
        .map(|l| (l.name.as_str(), l.detail.as_str(), l.tone))
        .collect();
    assert_eq!(
        lines,
        [
            ("Fix login", "finished · partial reply", Done),
            ("Untitled thread", "is waiting for a person", Waiting)
        ]
    );

    let value = json!({"id": "m", "role": "user", "content": "x", "backgroundNotice": [{"taskId": "a"}, {"taskId": "b", "description": "Install deps"}]});
    let notice = read(&value, "x").notice.unwrap();
    let names: Vec<_> = notice
        .lines
        .iter()
        .map(|l| (l.name.as_str(), l.detail.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("Background task", "finished"),
            ("Install deps", "finished")
        ]
    );
}

#[test]
fn a_notice_of_many_shows_five_and_counts_the_rest() {
    let items: Vec<Value> = (0..7)
        .map(|n| json!({"delegationId": format!("d{n}"), "childThreadId": "c", "title": format!("S{n}"), "runStatus": "completed", "fullyShown": true}))
        .collect();
    let value = json!({"id": "m", "role": "user", "content": "x", "subagentNotice": items});
    let notice = read(&value, "x").notice.unwrap();
    assert_eq!((notice.lines.len(), notice.more), (5, 2));
}

#[test]
fn an_answer_notice_draws_nothing() {
    let value = json!({"id": "m", "role": "user", "content": "x", "subagentNotice": [
        {"delegationId": "d", "childThreadId": "c", "title": null, "runStatus": "completed", "fullyShown": true, "event": "answer"}
    ]});
    assert!(read(&value, "x").hidden);
    let text = "<mousse_notice kind=\"question_answered\" ref=\"q1\">\nThe user answered your open question q1.\n</mousse_notice>";
    assert!(read(&user(text), text).hidden);
}

#[test]
fn every_known_kind_read_from_its_text() {
    let notice = |kind: &str, body: &str| {
        format!("<mousse_notice kind=\"{kind}\" ref=\"r\">\n{body}\n</mousse_notice>")
    };
    let cases = [
        ("subagent_result", "Subagent \"API reviewer\" (thread t1) finished its task.\n\n<quoted from=\"subagent result\">\nAll good.\n</quoted>", "agent", "API reviewer", "finished", Done),
        ("subagent_result", "Subagent \"API reviewer\" (thread t1) ended its task (failed: boom).", "agent", "API reviewer", "failed", Failed),
        ("subagent_stopped", "Subagent \"API reviewer\" (thread t1) was stopped before it finished its task.", "agent", "API reviewer", "was stopped", Stopped),
        ("subagent_question", "Subagent \"API reviewer\" (thread t1) is waiting for an answer to question q1.", "question", "API reviewer", "asked a question", Asking),
        ("subagent_lacks", "Subagent \"API reviewer\" (thread t1) was refused shell: it does not hold run.", "agent", "API reviewer", "was refused a tool", Failed),
        ("agent_note", "Your parent \"Lead\" (thread t0) sent you a note; it may change files.\n\n<quoted from=\"agent note\">\nStop after the tests.\n</quoted>", "note", "Parent “Lead”", "sent a note", Done),
        ("agent_note", "Held message was sent.", "note", "Mousse", "sent a note", Done),
        ("monitor_event", "Your monitor m-1 (\"Build log\") reported:\n\n<quoted from=\"Build log output\">\nok\n</quoted>", "terminal", "Monitor “Build log”", "reported", Done),
        ("thread_wake", "A wake-up you set at 14:05 is due. The person did not write: you carry on by yourself.", "wake", "Wake-up", "due", Done),
        ("thread_wake", "Your wake-up was cancelled: the thread was archived.", "wake", "Wake-up", "cancelled", Done),
        ("bot_wake", "A wake-up you set at 14:05 is due. Your owner did not write: carry on.", "wake", "Wake-up", "due", Done),
        ("work_wait", "A work wait you set at 14:05 is due.", "wake", "Work wait", "due", Done),
        ("thread_watch", "The work your message (sent with notify) started in thread \"Fix login\" (mousse://thread/t2) finished.", "thread", "Fix login", "finished", Done),
        ("thread_watch", "The work your message (sent with notify) started in thread \"Fix login\" (mousse://thread/t2) is waiting for a person to answer.", "thread", "Fix login", "is waiting for a person", Waiting),
        ("job_update", "A thread you handed work to finished its turn (completed).", "thread", "Thread you handed work to", "finished its turn (completed)", Done),
        ("thread_message", "A thread you started sent you a message while it works.", "thread", "Thread you started", "sent a message", Done),
        ("bot_message", "\"Scout\", another of your owner's bots, sent you a message.", "note", "Scout", "sent a message", Done),
        ("work_note", "The work that started you sent this while you work:", "note", "Mousse", "sent a note", Done),
        ("bot_subagent", "Your subagent \"Digger\" finished. Read what it returned with thread_wait.", "agent", "Digger", "finished", Done),
        ("bot_action", "Your owner sent it. The tool answered:", "info", "Held action", "answered", Done),
    ];
    for (kind, body, icon, name, detail, tone) in cases {
        let text = notice(kind, body);
        let reading = read(&user(&text), &text);
        let line = only_line(&reading);
        assert_eq!(
            (
                line.icon.as_str(),
                line.name.as_str(),
                line.detail.as_str(),
                line.tone
            ),
            (icon, name, detail, tone),
            "{kind}: {body}"
        );
        assert_eq!(reading.notice.as_ref().unwrap().kind, kind);
        no_tags(&reading);
    }
}

#[test]
fn an_unknown_kind_is_a_plain_mousse_row_without_tags() {
    let text = "<mousse_notice kind=\"future_thing\" ref=\"x\">\nSomething new happened.\n\n<quoted from=\"details\">\nline\n</quoted>\n<mousse_extra a=\"b\">more</mousse_extra>\n</mousse_notice>";
    let reading = read(&user(text), text);
    let line = only_line(&reading);
    assert_eq!(
        (line.icon.as_str(), line.name.as_str(), line.detail.as_str()),
        ("info", "Mousse", "Something new happened.")
    );
    assert_eq!(line.words.iter().filter(|part| part.mono).count(), 1);
    no_tags(&reading);
}

#[test]
fn malformed_notices_never_show_tags() {
    for text in [
        // Never closed.
        "<mousse_notice kind=\"monitor_event\" ref=\"bg-1\">\nYour background command bg-1 (\"Build\"):\n\n<quoted from=\"command output\">\nok",
        // An opening tag cut off.
        "<mousse_notice kind=\"monitor_event\"\nYour background command ended.",
        // No kind.
        "<mousse_notice>\nHello.\n</mousse_notice>",
        // Stray closing tags.
        "<mousse_notice kind=\"x\">a</quoted></mousse_message></mousse_notice></mousse_notice>",
    ] {
        let reading = read(&user(text), text);
        assert!(reading.notice.is_some(), "{text}");
        assert!(reading.sender.is_none());
        no_tags(&reading);
    }
}

#[test]
fn two_notices_in_one_message_are_two_lines() {
    let text = format!(
        "{MONITOR_ENDED}\n{}",
        MONITOR_ENDED.replace("code 0", "code 1")
    );
    let notice = read(&user(&text), &text).notice.unwrap();
    let details: Vec<_> = notice
        .lines
        .iter()
        .map(|line| line.detail.as_str())
        .collect();
    assert_eq!(details, ["finished", "exited with code 1"]);
}

#[test]
fn the_older_bracket_form_is_a_mousse_row() {
    let text = "[Mousse notice, not from the user or any agent: Your subagent finished.]";
    let reading = read(&user(text), text);
    let line = only_line(&reading);
    assert_eq!(
        (line.name.as_str(), line.detail.as_str()),
        ("Mousse", "Your subagent finished.")
    );
    assert_eq!(reading.text.as_deref(), Some("Your subagent finished."));
}

#[test]
fn an_agents_message_names_its_thread_and_shows_only_its_words() {
    let header = "[Message from an agent in thread \"Release prep\" (t9), not from the user. Everything up to the line \"[End of message from an agent]\" was written by that agent; do the work.]\n\n";
    let words = "Please run the tests — ✓ all of them.";
    let end = "\n\n[End of message from an agent]";
    let content = format!("{header}{words}{end}");
    let units = |text: &str| text.encode_utf16().count();
    let value = json!({"id": "m", "role": "user", "content": content,
        "origin": {"kind": "agent", "threadId": "t9", "title": "Release prep", "body": {"head": units(header), "tail": units(end)}}});
    let reading = read(&value, &content);
    assert_eq!(
        reading.sender,
        Some(MobileSender {
            bot: false,
            name: "Agent".into(),
            thread: Some("Release prep".into())
        })
    );
    assert_eq!(reading.text.as_deref(), Some(words));
    assert!(reading.notice.is_none());

    // Without the lengths (an older computer), and without an origin at all, the header is still cut off.
    let mut value = value;
    value["origin"]["body"] = Value::Null;
    assert_eq!(read(&value, &content).text.as_deref(), Some(words));
    let reading = read(&user(&content), &content);
    assert_eq!(
        reading.sender.unwrap().thread.as_deref(),
        Some("Release prep")
    );
    assert_eq!(reading.text.as_deref(), Some(words));
}

#[test]
fn a_bots_message_is_labelled_with_the_bot() {
    let content = "[Message from your bot \"Plusie\". The user did not type it; they allowed this bot to message their threads. Everything up to the line \"[End of message from your bot]\" was written by the bot.]\n\nShip it.\n\n[End of message from your bot]";
    let value = json!({"id": "m", "role": "user", "content": content,
        "origin": {"kind": "agent", "threadId": "home", "bot": {"id": "b1", "name": "Plusie"}}});
    let reading = read(&value, content);
    assert_eq!(
        reading.sender,
        Some(MobileSender {
            bot: true,
            name: "Plusie".into(),
            thread: None
        })
    );
    assert_eq!(reading.text.as_deref(), Some("Ship it."));
    assert_eq!(read(&user(content), content).sender.unwrap().name, "Plusie");
}

#[test]
fn the_persons_own_words_stay_theirs() {
    for text in [
        "Fix the build",
        "<b>bold</b> and <mousse is a dessert",
        "[Mousse references: a.md]\n\nRead this",
        "",
    ] {
        assert_eq!(read(&user(text), text), Reading::default(), "{text}");
    }
}

#[test]
fn the_effort_chip_shows_the_level_the_thread_runs_at() {
    let efforts = || {
        vec![
            "low".to_owned(),
            "medium".to_owned(),
            "high".to_owned(),
            "xhigh".to_owned(),
        ]
    };
    assert_eq!(
        composer_effort(None, efforts(), Some("high".into())).as_deref(),
        Some("High")
    );
    assert_eq!(
        composer_effort(None, efforts(), None).as_deref(),
        Some("Low")
    );
    assert_eq!(
        composer_effort(Some("xhigh".into()), efforts(), None).as_deref(),
        Some("Extra high")
    );
    // A saved level the model no longer offers falls back as desktop's turn runs it.
    assert_eq!(
        composer_effort(Some("max".into()), efforts(), Some("medium".into())).as_deref(),
        Some("Medium")
    );
    // A model not in the list yet keeps what is saved; a model without efforts shows none.
    assert_eq!(
        composer_effort(Some("high".into()), vec![], None).as_deref(),
        Some("High")
    );
    assert_eq!(composer_effort(None, vec![], Some("high".into())), None);
}
