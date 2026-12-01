use super::*;
use crate::app_session::MobileBotMessage;

fn folder() -> PathBuf {
    std::env::temp_dir().join(rpc::request_id().unwrap())
}

fn file(dir: &Path) -> PathBuf {
    dir.join("reactions.json")
}

fn message(id: &str, owner: bool, reaction: Option<&str>) -> MobileBotMessage {
    MobileBotMessage {
        id: id.into(),
        owner,
        text: "Both builds passed.".into(),
        placeholder: None,
        media: Vec::new(),
        send_keys: Vec::new(),
        card: None,
        reply_to: None,
        reaction: reaction.map(str::to_owned),
        reaction_pending: false,
        cards: Vec::new(),
        applets: Vec::new(),
    }
}

fn view(revision: u64, messages: Vec<MobileBotMessage>) -> MobileBotView {
    MobileBotView {
        revision,
        loaded: true,
        messages,
        ..MobileBotView::default()
    }
}

fn phases(reactions: &Reactions) -> Vec<(String, Option<String>, Phase)> {
    reactions
        .entries
        .lock()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry.wish.message.clone(),
                entry.wish.emoji.clone(),
                entry.phase.clone(),
            )
        })
        .collect()
}

#[test]
fn only_a_bots_row_carries_the_owners_reaction() {
    let bot = json!({"id":"m1","author":"bot","text":"Done.","reaction":"👍"});
    assert_eq!(reaction_of(&bot).as_deref(), Some("👍"));
    // Must-fail control: the same reaction on the owner's own row is never shown.
    let owner = json!({"id":"m2","author":"owner","text":"Thanks","reaction":"👍"});
    assert_eq!(reaction_of(&owner), None);
    // Words, spaces and long runs are no reaction.
    for wrong in ["ok", "👍 ", "", &"👍".repeat(17)] {
        assert_eq!(
            reaction_of(&json!({"author":"bot","reaction":wrong})),
            None,
            "{wrong:?}"
        );
    }
    assert_eq!(
        reaction_of(&json!({"author":"bot","reaction":"❤️"})).as_deref(),
        Some("❤️")
    );
}

#[test]
fn reactions_need_a_chat_that_sends_and_a_computer_that_lists_them() {
    let info = json!({"bots":{"bots.chat.send":1,"bots.chat.react":1}});
    assert!(can_react(&info, true));
    // Must-fail controls: an older computer without the method, and a chat this phone can't send to.
    assert!(!can_react(&json!({"bots":{"bots.chat.send":1}}), true));
    assert!(!can_react(&info, false));
}

#[test]
fn picking_the_reaction_already_there_takes_it_off() {
    assert_eq!(reaction_toggled(Some("👍".into()), "👍".into()), None);
    assert_eq!(
        reaction_toggled(Some("👍".into()), "❤️".into()).as_deref(),
        Some("❤️")
    );
    assert_eq!(reaction_toggled(None, "👍".into()).as_deref(), Some("👍"));
    assert!(bot_quick_reactions()
        .iter()
        .all(|emoji| bot_reaction_emoji().contains(emoji)));
}

#[test]
fn a_newer_wish_replaces_one_not_sent_yet_but_never_one_sent() {
    let dir = folder();
    let reactions = Reactions::open(file(&dir));
    let first = reactions.wish("m1", Some("👍")).unwrap();
    let second = reactions.wish("m1", Some("❤️")).unwrap();
    assert_ne!(first, second, "each wish has its own request ID");
    assert_eq!(
        phases(&reactions),
        vec![("m1".into(), Some("❤️".into()), Phase::Waiting)]
    );
    assert_eq!(reactions.next_to_send().unwrap().request, second);
    // Must-fail control: once a wish is on its way, a newer one waits behind it instead of replacing it.
    reactions.claim(&second).unwrap();
    let third = reactions.wish("m1", None).unwrap();
    assert_eq!(
        phases(&reactions),
        vec![
            ("m1".into(), Some("❤️".into()), Phase::Sending),
            ("m1".into(), None, Phase::Waiting),
        ]
    );
    assert!(
        reactions.next_to_send().is_none(),
        "it waits for the one on its way"
    );
    reactions.finish(&second, Outcome::Applied(Some("❤️".into())));
    assert_eq!(reactions.next_to_send().unwrap().request, third);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_sent_wish_is_never_sent_again_also_after_a_restart() {
    let dir = folder();
    let reactions = Reactions::open(file(&dir));
    let sent = reactions.wish("m1", Some("👍")).unwrap();
    let unsent = reactions.wish("m2", Some("🔥")).unwrap();
    // Marked sent on disk before it leaves; the reply is lost.
    reactions.claim(&sent).unwrap();
    reactions.finish(&sent, Outcome::Lost);
    drop(reactions);
    let reopened = Reactions::open(file(&dir));
    assert_eq!(
        phases(&reopened),
        vec![
            ("m1".into(), Some("👍".into()), Phase::Lost),
            ("m2".into(), Some("🔥".into()), Phase::Waiting),
        ]
    );
    // Must-fail control: the unsent one is still offered, the sent one never is.
    assert_eq!(reopened.next_to_send().unwrap().request, unsent);
    reopened.claim(&unsent).unwrap();
    assert!(reopened.next_to_send().is_none());
    assert!(reopened.claim(&sent).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn waiting_reactions_survive_a_restart_and_leave_no_file_when_done() {
    let dir = folder();
    let path = file(&dir);
    let reactions = Reactions::open(path.clone());
    let request = reactions.wish("m1", Some("🙏")).unwrap();
    let reopened = Reactions::open(path.clone());
    assert_eq!(reopened.next_to_send().unwrap().request, request);
    // Must-fail control: another chat's file holds nothing.
    assert!(Reactions::open(dir.join("other.json"))
        .next_to_send()
        .is_none());
    reopened.claim(&request).unwrap();
    reopened.finish(&request, Outcome::Applied(Some("🙏".into())));
    assert!(!path.exists(), "a confirmed wish is not kept on disk");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_queue_is_bounded_by_count_and_bytes() {
    let dir = folder();
    let path = file(&dir);
    let reactions = Reactions::open(path.clone());
    for index in 0..MAX_WISHES {
        reactions.wish(&format!("m{index}"), Some("👍")).unwrap();
    }
    // A wish for a message already waiting replaces it, so it still fits.
    reactions.wish("m0", Some("❤️")).unwrap();
    // Must-fail control: one more message does not.
    let refused = reactions.wish("one-more", Some("👍")).unwrap_err();
    assert_eq!(refused.kind, CallFailureKind::Busy);
    assert!(fs::metadata(&path).unwrap().len() as usize <= FILE_BYTES);
    // Long IDs fill the bytes before the count.
    let long = Reactions::open(dir.join("long.json"));
    let id = "x".repeat(ID_BYTES);
    let mut kept = 0;
    while long
        .wish(&format!("{kept:03}{}", &id[3..]), Some("👍"))
        .is_ok()
    {
        kept += 1;
    }
    assert!(kept < MAX_WISHES, "{kept}");
    assert!(fs::metadata(dir.join("long.json")).unwrap().len() as usize <= FILE_BYTES);
    // An oversized file on disk is not read.
    fs::write(&path, vec![b' '; FILE_BYTES + 1]).unwrap();
    assert!(Reactions::open(path).next_to_send().is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_wish_shows_dimmed_at_once_then_as_the_computer_set_it() {
    let dir = folder();
    let reactions = Reactions::open(file(&dir));
    let raw = view(
        5,
        vec![
            message("m1", false, None),
            message("m2", false, Some("😂")),
            message("m3", true, None),
        ],
    );
    let request = reactions.wish("m1", Some("👍")).unwrap();
    let mut shown = raw.clone();
    reactions.show(&mut shown);
    assert_eq!(shown.messages[0].reaction.as_deref(), Some("👍"));
    assert!(shown.messages[0].reaction_pending);
    // Must-fail control: a message without a wish shows its computer's reaction, undimmed.
    assert_eq!(shown.messages[1].reaction.as_deref(), Some("😂"));
    assert!(!shown.messages[1].reaction_pending);
    reactions.claim(&request).unwrap();
    reactions.finish(&request, Outcome::Applied(Some("👍".into())));
    // Confirmed before the stream shows it: shown as set, not dimmed.
    assert!(!reactions.settle(&raw));
    let mut shown = raw.clone();
    reactions.show(&mut shown);
    assert_eq!(shown.messages[0].reaction.as_deref(), Some("👍"));
    assert!(!shown.messages[0].reaction_pending);
    // The stream brings the row: the computer's own row shows from then on.
    reactions.seen("m1", 5);
    assert!(reactions.settle(&view(6, vec![message("m1", false, Some("👍"))])));
    assert!(phases(&reactions).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_refused_wish_goes_and_says_why() {
    let dir = folder();
    let reactions = Reactions::open(file(&dir));
    let waited = reactions.wish("m1", Some("👍")).unwrap();
    reactions.wait_for(&waited);
    reactions.claim(&waited).unwrap();
    reactions.finish(
        &waited,
        Outcome::Refused(failure(CallFailureKind::DidNotAnswer, NOT_REACTABLE)),
    );
    assert!(phases(&reactions).is_empty());
    assert_eq!(
        reactions.take_outcome(&waited).unwrap().reason,
        NOT_REACTABLE
    );
    let mut shown = view(1, vec![message("m1", false, None)]);
    reactions.show(&mut shown);
    assert!(shown.reaction_failure.is_none(), "its caller says it");
    // Must-fail control: a refusal nobody waits for (sent after a restart) shows in the chat.
    let queued = reactions.wish("m1", Some("❤️")).unwrap();
    reactions.claim(&queued).unwrap();
    reactions.finish(
        &queued,
        Outcome::Refused(failure(CallFailureKind::DidNotAnswer, NOT_REACTABLE)),
    );
    reactions.show(&mut shown);
    assert_eq!(shown.reaction_failure.unwrap().reason, NOT_REACTABLE);
    assert_eq!(shown.messages[0].reaction, None);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_lost_reply_waits_for_the_stream_to_bring_the_row() {
    let dir = folder();
    let reactions = Reactions::open(file(&dir));
    let request = reactions.wish("m1", Some("👍")).unwrap();
    reactions.claim(&request).unwrap();
    reactions.finish(&request, Outcome::Lost);
    // Must-fail control: views that did not come with the row keep it dimmed.
    let unchanged = view(7, vec![message("m1", false, None)]);
    assert!(!reactions.settle(&unchanged));
    let mut shown = unchanged.clone();
    reactions.show(&mut shown);
    assert!(shown.messages[0].reaction_pending);
    // A new snapshot settles it, whatever it shows: it was not set.
    reactions.connected(7, true);
    assert!(
        !reactions.settle(&unchanged),
        "not before the snapshot shows"
    );
    assert!(reactions.settle(&view(8, vec![message("m1", false, None)])));
    assert!(phases(&reactions).is_empty());
    assert!(!file(&dir).exists());
    let _ = fs::remove_dir_all(dir);
}

fn sent(dispatched: bool) -> Result<(), RpcError> {
    if dispatched {
        Ok(())
    } else {
        Err(RpcError::protocol())
    }
}

#[tokio::test]
async fn a_wish_is_marked_sent_only_once_its_stream_is_open() {
    let dir = folder();
    let path = file(&dir);
    let reactions = Reactions::open(path.clone());
    let request = reactions.wish("m1", Some("👍")).unwrap();
    let wish = reactions.next_to_send().unwrap();
    // The stream doesn't open: nothing left, so it stays unsent for the next connection, also after a restart.
    let claimed = AtomicBool::new(false);
    let went = dispatch(
        &reactions,
        &wish,
        &claimed,
        || async { sent(false) },
        |_: ()| async { Ok(json!({})) },
    )
    .await;
    assert!(!went && !claimed.load(Ordering::SeqCst));
    assert_eq!(
        Reactions::open(path.clone())
            .next_to_send()
            .unwrap()
            .request,
        request
    );
    assert_eq!(reactions.next_to_send().unwrap().request, request);
    // Must-fail control: once the stream is open it is marked sent on disk before it goes, and a lost answer never
    // sends it again.
    let went = dispatch(
        &reactions,
        &wish,
        &claimed,
        || async { sent(true) },
        |_: ()| async {
            assert_eq!(
                phases(&Reactions::open(file(&dir))),
                vec![("m1".into(), Some("👍".into()), Phase::Lost)],
                "marked sent before it leaves"
            );
            Err(RpcError::protocol())
        },
    )
    .await;
    assert!(went && claimed.load(Ordering::SeqCst));
    assert_eq!(
        phases(&reactions),
        vec![("m1".into(), Some("👍".into()), Phase::Lost)]
    );
    assert!(reactions.next_to_send().is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn the_computers_answer_settles_a_sent_wish() {
    let dir = folder();
    let reactions = Reactions::open(file(&dir));
    let claimed = AtomicBool::new(false);
    reactions.wish("m1", Some("👍")).unwrap();
    let wish = reactions.next_to_send().unwrap();
    let reply = json!({"message":{"id":"m1","author":"bot","text":"Done.","reaction":"👍"}});
    dispatch(
        &reactions,
        &wish,
        &claimed,
        || async { sent(true) },
        |_: ()| async move { Ok(reply) },
    )
    .await;
    assert_eq!(
        phases(&reactions),
        vec![(
            "m1".into(),
            Some("👍".into()),
            Phase::Confirmed(Some("👍".into()))
        )]
    );
    // Must-fail control: a refusal drops it and says why.
    reactions.wish("m2", None).unwrap();
    let wish = reactions.next_to_send().unwrap();
    dispatch(
        &reactions,
        &wish,
        &claimed,
        || async { sent(true) },
        |_: ()| async {
            Err(rpc::refusal(
                &json!({"code":"not_reactable","message":NOT_REACTABLE}),
            ))
        },
    )
    .await;
    assert!(!phases(&reactions)
        .iter()
        .any(|(message, ..)| message == "m2"));
    let mut shown = view(1, vec![message("m2", false, None)]);
    reactions.show(&mut shown);
    assert_eq!(shown.reaction_failure.unwrap().reason, NOT_REACTABLE);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_computer_that_does_not_take_reactions_drops_the_waiting_ones() {
    let dir = folder();
    let path = file(&dir);
    let reactions = Reactions::open(path.clone());
    reactions.wish("m1", Some("👍")).unwrap();
    // Must-fail control: a computer that takes them keeps them waiting to be sent.
    reactions.connected(3, true);
    assert_eq!(
        phases(&reactions),
        vec![("m1".into(), Some("👍".into()), Phase::Waiting)]
    );
    reactions.connected(4, false);
    assert!(phases(&reactions).is_empty());
    assert!(!path.exists());
    let mut shown = view(5, vec![message("m1", false, Some("😂"))]);
    reactions.show(&mut shown);
    assert_eq!(shown.messages[0].reaction.as_deref(), Some("😂"));
    assert!(!shown.messages[0].reaction_pending);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_row_that_came_while_a_wish_was_on_its_way_does_not_settle_it() {
    let dir = folder();
    let reactions = Reactions::open(file(&dir));
    let request = reactions.wish("m1", Some("👍")).unwrap();
    reactions.claim(&request).unwrap();
    // An older row of the message comes while the wish is on its way, then the computer confirms it.
    reactions.seen("m1", 4);
    reactions.connected(4, true);
    reactions.finish(&request, Outcome::Applied(Some("👍".into())));
    assert!(!reactions.settle(&view(5, vec![message("m1", false, None)])));
    let mut shown = view(5, vec![message("m1", false, None)]);
    reactions.show(&mut shown);
    assert_eq!(shown.messages[0].reaction.as_deref(), Some("👍"));
    // Must-fail control: a row brought after the answer settles it.
    reactions.seen("m1", 5);
    assert!(reactions.settle(&view(6, vec![message("m1", false, None)])));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_forgotten_computers_reactions_never_write_again() {
    let dir = folder();
    let sandbox = dir.join("sandbox");
    let reactions = Reactions::shared(&sandbox, "computer-a", "bot-1");
    let other = Reactions::shared(&sandbox, "computer-b", "bot-1");
    let request = reactions.wish("m1", Some("👍")).unwrap();
    reactions.claim(&request).unwrap();
    other.wish("m1", Some("❤️")).unwrap();
    forget_reactions(&sandbox, "computer-a");
    let root = super::super::send::outbox_root(&sandbox, "computer-a");
    fs::remove_dir_all(&root).unwrap();
    // The send still on its way ends after Forget: it writes nothing back.
    reactions.finish(&request, Outcome::Lost);
    assert!(!root.exists());
    assert!(phases(&reactions).is_empty());
    assert!(reactions.wish("m2", Some("👍")).is_err());
    // Paired again, the chat starts empty.
    assert!(Reactions::shared(&sandbox, "computer-a", "bot-1")
        .next_to_send()
        .is_none());
    // Must-fail control: another computer's reactions are untouched.
    assert!(other.next_to_send().is_some());
    fs::remove_dir_all(dir).unwrap();
}
