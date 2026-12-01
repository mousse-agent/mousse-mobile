use super::*;
use crate::app_session::{Frame, MobileShowCard};

fn feed(grant: &str, rows: Value) -> Value {
    json!({"kind":"mousse.bots","version":1,"grant":grant,"bots":rows})
}

fn row_value(id: &str) -> Value {
    json!({"id":id,"name":id,"look":{"colour":"purple"}})
}

#[test]
fn feed_replaces_lost_bots_and_never_projects_off_grant() {
    let mut state = Projection::default();
    state
        .snapshot(
            &feed("use", json!([row_value("shared"), row_value("revoked")])),
            None,
        )
        .unwrap();
    assert_eq!(state.view.bots.len(), 2);
    state
        .snapshot(&feed("use", json!([row_value("shared")])), None)
        .unwrap();
    assert_eq!(
        state
            .view
            .bots
            .iter()
            .map(|bot| bot.id.as_str())
            .collect::<Vec<_>>(),
        ["shared"]
    );
    let denied = state
        .snapshot(&feed("off", json!([row_value("revoked")])), None)
        .unwrap_err();
    assert_eq!(denied.kind(), CallFailureKind::AccessDenied);
    assert_eq!(
        denied.reason(),
        Some("This computer doesn't let this device reach its bots.")
    );
    state
        .snapshot(
            &json!({"kind":"mousse.bots","version":1,"bots":[],"emptyReason":"no_bots_shared"}),
            None,
        )
        .unwrap();
    assert!(state.view.bots.is_empty());
    assert_eq!(
        state.view.reason.as_deref(),
        Some("No bots shared with this phone.")
    );
}

#[test]
fn bot_record_requires_the_opened_stream_owner_and_subject() {
    let stream = format!("str_{}", "a".repeat(26));
    let owner = format!("nod_{}", "b".repeat(26));
    let subject = "mousse:bot:shared";
    let binding = Binding::for_subject(
        &json!({
            "kind":"bot","subject":subject,
            "descriptor":{"kind":"node.thread","id":stream,"authority":owner},
        }),
        "bot",
        subject,
    )
    .unwrap();
    for (stream_id, author, record_subject, allowed) in [
        (stream.as_str(), owner.as_str(), subject, true),
        ("foreign", owner.as_str(), subject, false),
        (stream.as_str(), "foreign", subject, false),
        (stream.as_str(), owner.as_str(), "mousse:bot:denied", false),
    ] {
        let frame = Frame {
            header: json!({"t":"records","records":[{"epoch":1,"seq":1}]}),
            parts: vec![
                serde_json::to_vec(&json!({
                    "v":1,"minor":0,"stream":stream_id,"author":{"node":author},
                    "body":{"threadId":record_subject}
                }))
                .unwrap(),
                vec![0; 64],
            ],
        };
        assert_eq!(binding.records(frame).is_ok(), allowed);
    }
}

#[test]
fn bot_chat_projects_its_transcript_and_updates_live() {
    let mut state = Projection::default();
    let bot = Some("shared");
    let subject = "mousse:bot:shared";
    let snapshot = json!({"kind":"mousse.bot","version":1,"bot":row_value("shared"),
        "page":{"messages":[{"seq":1,"id":"first","author":"bot","text":"😀 Hello\n\n_Applet: Demo._",
            "plainFrom":8,"applets":[{"reference":{"title":"Demo"}}]}]}});
    assert!(state.snapshot(&snapshot, Some("denied")).is_err());
    state.snapshot(&snapshot, bot).unwrap();
    assert_eq!(state.view.bots.len(), 1);
    assert_eq!(state.view.bots[0].id, "shared");
    assert_eq!(
        state.view.bots[0].face_layers,
        ["mouse-idle-body-purple.webp", "mouse-idle-eyes-pill.webp",]
    );
    assert_eq!(state.messages[&1].text, "😀 Hello");
    assert_eq!(
        state.messages[&1].placeholder.as_deref(),
        Some("Applet · Open on your computer")
    );
    let changed = json!({"threadId":subject,"type":"bots.changed","data":{"botId":"shared",
        "bot":{"id":"shared","name":"Shared","state":"working","look":{
            "kind":"mousse","colour":"yellow","accessory":"crown","eyes":"heart"
        }}
    }});
    assert!(state.event(&changed, subject, bot, false).unwrap());
    assert_eq!(state.view.bots[0].state.as_deref(), Some("working"));
    // Without a saved drawing or a finished run, neither shows.
    assert_eq!(
        (
            state.view.bots[0].face_drawn,
            state.view.bots[0].last_outcome.as_deref()
        ),
        (false, None)
    );
    let done = json!({"threadId":subject,"type":"bots.changed","data":{"botId":"shared",
        "bot":{"id":"shared","name":"Shared","state":"idle","lastOutcome":"ok",
            "facePicture":{"key":"mousse|yellow|crown|heart|full|512|7"},"look":{
            "kind":"mousse","colour":"yellow","accessory":"crown","eyes":"heart"
        }}
    }});
    assert!(state.event(&done, subject, bot, false).unwrap());
    assert_eq!(
        (
            state.view.bots[0].face_drawn,
            state.view.bots[0].last_outcome.as_deref()
        ),
        (true, Some("ok"))
    );
    assert!(state.event(&changed, subject, bot, false).unwrap());
    assert_eq!(
        state.view.bots[0].face_layers,
        [
            "mousse-working-body-yellow.webp",
            "mousse-working-acc-crown.webp",
            "mousse-working-eyes-heart.webp",
        ]
    );
    let reply = json!({"threadId":subject,"type":"bots.reply","data":{"botId":"shared","role":"assistant","messageId":"live","text":"Growing reply"}});
    assert!(state.event(&reply, subject, bot, true).unwrap());
    assert_eq!(
        state.live.as_ref().map(|row| row.text.as_str()),
        Some("Growing reply")
    );
    let mut message = json!({"threadId":subject,"type":"bots.message","data":{"botId":"denied",
        "message":{"seq":2,"id":"second","author":"bot","text":"Settled reply","at":"2026-11-30T11:00:01.000Z"}}});
    assert!(state.event(&message, subject, bot, false).is_err());
    message["data"]["botId"] = json!("shared");
    assert!(state.event(&message, subject, bot, false).unwrap());
    assert_eq!(state.messages[&2].text, "Settled reply");
    assert!(state.live.is_none());
    assert!(!state.event(&reply, subject, bot, true).unwrap());
    let mut late = reply.clone();
    late["data"]["messageId"] = json!("arrived-late");
    late["data"]["timestamp"] = json!("2026-11-30T11:00:00.000Z");
    assert!(!state.event(&late, subject, bot, true).unwrap());
    assert!(state.live.is_none());
}

#[test]
fn streamed_applet_source_stays_out_of_the_transcript() {
    assert_eq!(
        live_text("Hello\n```mousse-applet\n{privateSource}"),
        "Hello\n"
    );
    assert!(live_text("~~~mousse-applet\n{privateSource}").is_empty());
}

#[test]
fn a_bot_chat_shows_its_pictures_and_files_instead_of_a_placeholder() {
    let mut state = Projection::default();
    let folder = r"C:\Users\me\.mousse\profiles\p\bots\files\bot-5f6a410ce4c1";
    let snapshot = json!({"kind":"mousse.bot","version":1,"bot":row_value("bot-5f6a410ce4c1"),
    "page":{"messages":[
        {"seq":1,"id":"sent","author":"owner","text":"Here",
            "attachments":[{"name":"shot.png","mime":"image/png","image":true,"path":"attachments/shot.png"}]},
        {"seq":2,"id":"reply","author":"bot","text":format!("Done:\n\n![Chat]({folder}/gallery/chat.png)"),
            "cards":[{"type":"gallery","files":[{"name":"chat.png","path":"gallery/chat.png"}]}],
            "plainFrom":7}
    ]}});
    state.snapshot(&snapshot, Some("bot-5f6a410ce4c1")).unwrap();
    let sent = &state.messages[&1];
    assert_eq!(sent.placeholder, None);
    assert_eq!(sent.media[0].path.as_deref(), Some("attachments/shot.png"));
    let reply = &state.messages[&2];
    // A gallery's picture shows once, on its card, and the message needs no "open on your computer".
    assert_eq!(reply.placeholder, None);
    assert!(reply.media.is_empty());
    let [MobileShowCard::Gallery { pictures, .. }] = reply.cards.as_slice() else {
        panic!("one gallery card: {:?}", reply.cards);
    };
    assert_eq!(pictures[0].path.as_deref(), Some("gallery/chat.png"));
    assert_eq!(reply.text, "Done:\n\n");
}

fn chat(messages: Value) -> Value {
    json!({"kind":"mousse.bot","version":1,"bot":row_value("bot-1"),"page":{"messages":messages}})
}

#[test]
fn cards_and_applets_draw_on_the_phone_and_a_revised_message_replaces_its_cards() {
    let mut state = Projection::default();
    let applet = json!({"reference":{"appletId":"applet_1","revisionId":"rev_1","sourceHash":"ab","title":"Phone app progress","description":""}});
    state
        .snapshot(
            &chat(json!([{"seq":1,"id":"m","author":"bot","text":"Status\n\nBuild: 2 of 5\n_Applet: Phone app progress. It opens on the computer._",
                "plainFrom":6,"cards":[{"type":"progress","label":"Build","done":2,"total":5}],"applets":[applet]}])),
            Some("bot-1"),
        )
        .unwrap();
    let first = &state.messages[&1];
    assert_eq!(first.placeholder, None);
    assert_eq!(first.text, "Status");
    assert_eq!(first.applets[0].title, "Phone app progress");
    assert!(matches!(
        first.cards[0],
        MobileShowCard::Progress {
            done: 2,
            total: 5,
            ..
        }
    ));
    // The bot revises the card: the computer sends the message again under its seq, and the new card replaces the old.
    let revised = json!({"threadId":"mousse:bot:bot-1","type":"bots.message","data":{"botId":"bot-1","message":
        {"seq":1,"id":"m","author":"bot","text":"Status\n\nBuild: 5 of 5","plainFrom":6,
         "cards":[{"type":"progress","label":"Build","done":5,"total":5}]}}});
    assert!(state
        .event(&revised, "mousse:bot:bot-1", Some("bot-1"), false)
        .unwrap());
    let shown = &state.messages[&1];
    assert_eq!(shown.cards.len(), 1);
    assert!(matches!(
        shown.cards[0],
        MobileShowCard::Progress {
            done: 5,
            total: 5,
            ..
        }
    ));
    assert!(shown.applets.is_empty());
}

#[test]
fn a_card_or_applet_the_phone_cant_draw_still_says_to_open_it_on_the_computer() {
    let mut state = Projection::default();
    state
        .snapshot(
            &chat(json!([
                {"seq":1,"id":"a","author":"bot","text":"x","cards":[{"type":"poll","options":[]}]},
                {"seq":2,"id":"b","author":"bot","text":"x","applets":[{"reference":{"title":"Broken"}}]},
                {"seq":3,"id":"c","author":"bot","text":"x","cards":[{"type":"facts","rows":[{"label":"OS","value":"Android"}]}]}
            ])),
            Some("bot-1"),
        )
        .unwrap();
    assert_eq!(
        state.messages[&1].placeholder.as_deref(),
        Some("Card · Open on your computer")
    );
    assert_eq!(
        state.messages[&2].placeholder.as_deref(),
        Some("Applet · Open on your computer")
    );
    assert_eq!(state.messages[&3].placeholder, None);
    assert_eq!(state.messages[&3].cards.len(), 1);
}
