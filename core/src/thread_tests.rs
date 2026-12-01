use super::*;
use base64ct::{Base64UrlUnpadded, Encoding};
use sha2::{Digest, Sha256};

fn snapshot(messages: Value) -> Value {
    json!({"thread":{"id":"thread-1"},"messages":messages})
}

fn row(id: &str, text: &str) -> Value {
    json!({"id":id,"role":"assistant","content":text})
}

fn event(kind: &str, data: Value) -> Value {
    json!({"threadId":"thread-1","type":kind,"data":data})
}

#[test]
fn partial_only_updates_supplied_rows_and_live_text_is_staged() {
    let mut state = Projection::default();
    state
        .install(
            &snapshot(json!([row("1", "first"), row("2", "second")])),
            "thread-1",
        )
        .unwrap();
    state
        .event(
            &event(
                "thread.message-updated",
                json!({"message":row("2","growing")}),
            ),
            "thread-1",
            true,
        )
        .unwrap();
    let (send, view) = watch::channel(MobileConversation::default());
    state.publish(&send);
    assert_eq!(view.borrow().messages[1].text, "growing");

    let bad = event(
        "thread.message-appended",
        json!({"message":row("2","wrong"),"content":{"offset":40,"text":"corrupt"}}),
    );
    let error = state.event(&bad, "thread-1", true).unwrap_err();
    assert!(error.needs_snapshot());
    state
        .install(
            &snapshot(json!([row("1", "first"), row("2", "recovered")])),
            "thread-1",
        )
        .unwrap();
    state
        .event(
            &event(
                "thread.messages",
                json!({"partial":true,"replace":true,"messages":[row("2","done")]}),
            ),
            "thread-1",
            false,
        )
        .unwrap();
    state.publish(&send);
    assert_eq!(
        view.borrow()
            .messages
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["first", "done"]
    );
}

#[test]
fn caps_rows_and_bytes_and_respects_repeated_cursor() {
    let prefix = "🙂".repeat(3000);
    let mut long: Vec<_> = (0..5200).map(|id| row(&id.to_string(), "")).collect();
    long[5000] = row("repeated", "");
    long[5199] = row("repeated", &prefix);
    let mut value = snapshot(json!(long));
    value["earlier"] = json!({"before":"opaque\u{1f}3","count":6});
    let page = Page::read(&value).unwrap();
    assert_eq!(page.rows.len(), 199);
    assert_eq!(page.before.as_deref(), Some("5001"));
    assert!(page.rows.last().unwrap().text.len() <= TEXT_BYTES + 40);
    let page = Page::read(&json!({"messages":[row("duplicate","old")],"earlier":{"before":"duplicate\u{1f}9","count":40}})).unwrap();
    assert_eq!(page.before.as_deref(), Some("duplicate\u{1f}9"));
}

#[test]
fn checks_snapshot_integrity_and_treats_wire_vectors_as_framing_only() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../contracts/app-session/session.json")).unwrap();
    let cases = vectors["cases"].as_array().unwrap();
    let stale = cases
        .iter()
        .find(|case| case["name"] == "stale cursor requires snapshot")
        .unwrap();
    assert_eq!(stale["steps"][1]["receive"]["t"], "snapshotRequired");
    let stream = stale["steps"][0]["send"]["stream"].as_str().unwrap();
    let authority = "nod_00000000000000000000000001";
    let binding = Binding::for_subject(&json!({"kind":"thread","subject":"thread-1","descriptor":{"kind":"node.thread","id":stream,"authority":authority}}), "thread", "thread-1").unwrap();
    let wire = &stale["steps"][3];
    assert_eq!(wire["partsHex"], json!(["7b7d", "0102"]));
    assert!(binding
        .records(super::super::Frame {
            header: wire["receive"].clone(),
            parts: vec![b"{}".to_vec(), vec![1, 2]]
        })
        .is_err());
    let bytes = serde_json::to_vec(&snapshot(json!([row("1", "saved")]))).unwrap();
    let hash = Base64UrlUnpadded::encode_string(&Sha256::digest(&bytes));
    for valid in [true, false] {
        let mut assembler = Assembler::default();
        assembler.apply(json!({"type":"thread.snapshot.begin","body":{"snapshot":"a","totalBytes":bytes.len(),"chunks":1,"sha256":hash}})).unwrap();
        assembler.apply(json!({"type":"thread.snapshot.chunk","body":{"snapshot":"a","index":0,"data":Base64UrlUnpadded::encode_string(&bytes)}})).unwrap();
        let end = assembler.apply(json!({"type":"thread.snapshot.end","body":{"snapshot":"a","sha256":if valid { &hash } else { "wrong" }}}));
        assert_eq!(end.is_ok(), valid);
        if let Ok(Some(value)) = end {
            let mut state = Projection::default();
            state.install(&value, "thread-1").unwrap();
            let delta = cases
                .iter()
                .find(|case| case["name"] == "replay from current cursor")
                .unwrap();
            state
                .event(&delta["steps"][4]["receive"]["data"], "thread-1", true)
                .unwrap();
            assert_eq!(state.live.rows[0].text, "saved");
        }
    }
}

#[test]
fn a_live_request_is_cleared_and_cannot_move_between_threads() {
    let mut state = Projection::default();
    state.install(&snapshot(json!([])), "thread-1").unwrap();
    let request = json!({
        "requestId":"request-1","threadId":"thread-1",
        "approval":{"answerPath":"live","reason":"Needs access"},
        "questions":[{"id":"permission","prompt":"Run: pwd","options":[
            {"id":"allow","label":"Approve once","decision":"allow","scope":"once"},
            {"id":"always","label":"Always for this thread","decision":"allow","scope":"always"},
            {"id":"reject","label":"Deny","decision":"reject"}
        ]}]
    });
    let mut foreign = request.clone();
    foreign["threadId"] = json!("thread-2");
    foreign["requestId"] = json!("foreign");
    state
        .event(
            &event("questions.updated", json!({"pending":[request,foreign]})),
            "thread-1",
            true,
        )
        .unwrap();
    assert_eq!(state.requests.len(), 1);
    let card = &state.requests[0];
    assert!(card.approval);
    assert_eq!(card.questions[0].prompt, "Run: pwd");
    assert_eq!(card.notes, ["Needs access"]);
    assert_eq!(
        card.questions[0]
            .options
            .iter()
            .map(|o| o.id.as_str())
            .collect::<Vec<_>>(),
        ["allow", "reject"]
    );
    state
        .event(
            &event("questions.updated", json!({"pending":[]})),
            "thread-1",
            true,
        )
        .unwrap();
    assert!(state.requests.is_empty());
}

#[test]
fn thread_settings_follow_snapshot_and_metadata() {
    let mut projection = Projection::default();
    let mut initial = snapshot(json!([]));
    initial["thread"]["modelOverride"] = json!({
        "model": "example",
        "llmProvider": "provider",
        "instanceId": "account-one",
        "effort": "low"
    });
    initial["thread"]["permissionMode"] = json!("ask");
    initial["thread"]["settingsRevision"] = json!(8);
    projection.install(&initial, "thread-1").unwrap();
    let (send, view) = watch::channel(MobileConversation::default());
    projection.publish(&send);
    assert_eq!(
        view.borrow().model.as_ref().unwrap().effort.as_deref(),
        Some("low")
    );
    assert_eq!(view.borrow().access.as_deref(), Some("ask"));

    let mut metadata = initial["thread"].clone();
    metadata["modelOverride"]["instanceId"] = json!("account-two");
    metadata["modelOverride"]["effort"] = json!("high");
    metadata["permissionMode"] = json!("accept_edits");
    metadata["settingsRevision"] = json!(9);
    projection
        .event(
            &event("thread.metadata", json!({"thread": metadata})),
            "thread-1",
            false,
        )
        .unwrap();
    projection.publish(&send);
    let updated = view.borrow();
    assert_eq!(updated.settings_revision, Some(9));
    assert_eq!(
        updated.model.as_ref().unwrap().instance.as_deref(),
        Some("account-two")
    );
    assert_eq!(
        updated.model.as_ref().unwrap().effort.as_deref(),
        Some("high")
    );
    assert_eq!(updated.access.as_deref(), Some("accept_edits"));
}

#[test]
fn turn_outcomes_project_in_desktop_words_not_as_steps() {
    let system = |extra: Value| {
        let mut row = json!({"id":"end","role":"system","content":"Turn stopped."});
        row.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let row = message(&row).unwrap();
        (row.outcome, row.step, row.text)
    };
    let failed =
        |error: Value| system(json!({"content":"[provider_error] fallback","error":error}));
    // Inputs: the turnEnd causes, the lines written before turnEnd existed, and error
    // codes with and without retries and a reference.
    for (row, end, title, text) in [
        (
            system(json!({"turnEnd":{"cause":"user"}})),
            MobileTurnEnd::Stopped,
            "Stopped",
            "You stopped this turn before it finished.",
        ),
        (
            system(json!({"turnEnd":{"cause":"agent"}})),
            MobileTurnEnd::Stopped,
            "Stopped",
            "An agent in another thread stopped this turn.",
        ),
        (
            system(json!({"turnEnd":{"cause":"daemon_restart"}})),
            MobileTurnEnd::Interrupted,
            "Interrupted",
            "Mousse restarted during this turn.",
        ),
        (
            system(json!({"turnEnd":{"cause":"crash"}})),
            MobileTurnEnd::Interrupted,
            "Interrupted",
            "Mousse quit during this turn.",
        ),
        (
            system(json!({})),
            MobileTurnEnd::Stopped,
            "Stopped",
            "You stopped this turn before it finished.",
        ),
        (
            system(json!({"content":"Turn interrupted by a Mousse restart."})),
            MobileTurnEnd::Interrupted,
            "Interrupted",
            "Mousse restarted during this turn.",
        ),
        (
            failed(json!({"code":"provider_error","message":"Overloaded.",
            "details":{"supportId":"ref-1"}})),
            MobileTurnEnd::Failed,
            "Provider error",
            "Overloaded. Reference: ref-1",
        ),
        (
            failed(
                json!({"code":"provider_error","message":"Overloaded (ref-1).",
            "details":{"supportId":"ref-1","retries":{"attempt":10,"max":10}}}),
            ),
            MobileTurnEnd::Failed,
            "Provider error after 10/10 retries",
            "Overloaded (ref-1).",
        ),
        (
            failed(json!({"code":"internal_error","details":{"retries":{"attempt":1}}})),
            MobileTurnEnd::Failed,
            "Request failed after 1 retry",
            "[provider_error] fallback",
        ),
        (
            failed(json!({"code":"provider_usage_limit","message":"Limit."})),
            MobileTurnEnd::Failed,
            "Usage limit reached",
            "Limit.",
        ),
        (
            failed(json!({"code":"provider_app_limit","message":"App limit."})),
            MobileTurnEnd::Failed,
            "App limit reached",
            "App limit.",
        ),
    ] {
        assert_eq!(row, (Some(end), Some(title.to_owned()), text.to_owned()));
    }
    // Only Mousse's own lines carry an outcome.
    let said = message(&json!({"id":"1","role":"assistant","content":"Turn stopped."})).unwrap();
    assert_eq!((said.outcome, said.step), (None, None));
    let unrelated = system(json!({"content":"Model changed."}));
    assert_eq!(unrelated.0, None);

    // A failed turn shows in the conversation as its outcome.
    let mut state = Projection::default();
    state
        .install(&snapshot(json!([row("1", "Hello")])), "thread-1")
        .unwrap();
    state
        .event(
            &event(
                "thread.message",
                json!({"message":{"id":"2","role":"system",
                "content":"[provider_error] Overloaded.","error":{"code":"provider_error",
                "message":"Overloaded."}}}),
            ),
            "thread-1",
            false,
        )
        .unwrap();
    let (send, view) = watch::channel(MobileConversation::default());
    state.publish(&send);
    let last = view.borrow().messages.last().cloned().unwrap();
    assert_eq!(last.outcome, Some(MobileTurnEnd::Failed));
    assert_eq!(last.step.as_deref(), Some("Provider error"));
    assert_eq!(last.text, "Overloaded.");
}

fn view(state: &Projection) -> MobileConversation {
    let (send, receive) = watch::channel(MobileConversation::default());
    state.publish(&send);
    let mut view = receive.borrow().clone();
    view.revision = 0;
    view
}

#[test]
fn a_saved_thread_reads_on_from_its_position_to_what_a_fresh_read_shows() {
    let request = json!({"requestId":"request-1","threadId":"thread-1",
        "questions":[{"id":"color","prompt":"Which color?","options":[{"id":"blue","label":"Blue"}]}]});
    let start = json!({"thread":{"id":"thread-1","updatedAt":"2026-12-01T10:00:00Z","settingsRevision":3},
        "messages":[row("a","first"),row("b","second")],"activeTurn":{"running":true},
        "turnState":{"turnId":"run-1"},"pendingQuestions":[request]});
    let before = [event("thread.message", json!({"message":row("c","third")}))];
    let after = [
        event(
            "thread.message-updated",
            json!({"message":row("b","second, edited")}),
        ),
        event("thread.message", json!({"message":row("d","fourth")})),
        event("turn.completed", json!({})),
    ];
    // Read live from the start: the snapshot, then every event.
    let mut fresh = Projection::default();
    fresh.install(&start, "thread-1").unwrap();
    for item in before.iter().chain(&after) {
        fresh.event(item, "thread-1", false).unwrap();
    }
    // Saved after the first event, as the cache keeps it.
    let mut first = Projection::default();
    first.install(&start, "thread-1").unwrap();
    first.event(&before[0], "thread-1", false).unwrap();
    let binding = Binding::for_subject(
        &json!({"kind":"thread","subject":"thread-1","descriptor":{"kind":"node.thread",
            "id":"str_00000000000000000000000001","authority":"nod_00000000000000000000000001"}}),
        "thread",
        "thread-1",
    )
    .unwrap();
    let at = Cursor { epoch: 4, seq: 9 };
    let bytes = first.save(Some(&(binding.clone(), at))).unwrap();
    let mut reopened = Projection::default();
    let resume = reopened.restore(serde_json::from_slice(&bytes).unwrap());
    assert_eq!(resume, Some((binding, at)));
    // Until the computer confirms it, the cached view shows no running turn or question.
    let cached = view(&reopened);
    assert!(cached.loaded && !cached.working && cached.requests.is_empty());
    assert_eq!(cached.messages.len(), 3);
    // Reading on from the saved position ends where a fresh read does.
    for item in &after {
        reopened.event(item, "thread-1", false).unwrap();
    }
    reopened.cached = false;
    assert_eq!(view(&reopened), view(&fresh));
    assert_eq!(view(&fresh).requests.len(), 1);
    assert_eq!(reopened.updated_at.as_deref(), Some("2026-12-01T10:00:00Z"));
}

#[test]
fn a_thread_too_large_to_save_whole_keeps_only_its_newest_rows_and_no_position() {
    let big = "x".repeat(4000);
    let rows = (0..200)
        .map(|index| row(&format!("m{index}"), &big))
        .collect::<Vec<_>>();
    let mut state = Projection::default();
    state.install(&snapshot(json!(rows)), "thread-1").unwrap();
    // Media and keys make each saved row larger than its text; force the bound.
    for row in &mut state.live.rows {
        row.text = "y".repeat(8000);
    }
    let binding = Binding::for_subject(
        &json!({"kind":"thread","subject":"thread-1","descriptor":{"kind":"node.thread",
            "id":"str_00000000000000000000000001","authority":"nod_00000000000000000000000001"}}),
        "thread",
        "thread-1",
    )
    .unwrap();
    let bytes = state
        .save(Some(&(binding, Cursor { epoch: 1, seq: 2 })))
        .unwrap();
    assert!(bytes.len() <= SAVED_BYTES);
    let mut shown = Projection::default();
    assert_eq!(shown.restore(serde_json::from_slice(&bytes).unwrap()), None);
    assert_eq!(shown.live.rows.len(), SAVED_ROWS_TRIMMED);
    assert_eq!(shown.live.rows.last().unwrap().id, "m199");
    // Older rows are read from the computer before paging back.
    assert_eq!(shown.live.before.as_deref(), Some(""));
}

#[test]
fn a_notice_with_the_users_role_is_read_as_mousses_not_the_persons() {
    let content = "<mousse_notice kind=\"monitor_event\" ref=\"bg-1\">
Your background command bg-1 (\"Build\"):

It ended: its command exited with code 0.
</mousse_notice>";
    let row =
        message(&json!({"id": "n", "role": "user", "content": content, "steered": true})).unwrap();
    assert_eq!(row.notice.unwrap().lines[0].name, "Command “Build”");
    assert!(row.steered && row.sender.is_none());
    assert!(!row.text.contains("<mousse_notice"));
    // A reply that quotes a notice is still the agent's reply.
    let reply = message(&json!({"id": "a", "role": "assistant", "content": content})).unwrap();
    assert!(reply.notice.is_none() && reply.text == content);
}

#[test]
fn rows_cached_before_notices_still_read() {
    let old = json!({"id": "1", "role": "user", "step": null, "text": "hi", "attachments": false, "shortened": false,
        "media": [], "hidden": false, "send_keys": [], "outcome": null});
    let row: MobileMessage = serde_json::from_value(old).unwrap();
    assert!(row.notice.is_none() && row.sender.is_none() && !row.steered);
}

#[test]
fn attached_files_show_as_chips_not_as_a_line_of_text() {
    let row = message(&json!({"id":"u","role":"user",
        "content":"Logs attached.\n[Attached files: crash.log (12.5 KB)]"}))
    .unwrap();
    assert_eq!(row.text, "Logs attached.");
    assert_eq!(row.media.len(), 1);
    assert_eq!(row.media[0].name, "crash.log");
    // Must-fail control: a reply that quotes the line keeps it as words.
    let reply = message(&json!({"id":"a","role":"assistant",
        "content":"[Attached files: crash.log (12.5 KB)]"}))
    .unwrap();
    assert_eq!(reply.text, "[Attached files: crash.log (12.5 KB)]");
}
