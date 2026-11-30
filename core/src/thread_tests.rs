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
