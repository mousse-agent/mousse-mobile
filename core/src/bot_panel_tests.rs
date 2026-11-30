use super::*;
use serde_json::json;

/// A bot row as desktop's chat stream sends it (`BotStreamRow`, `shared/bots/personal/chat.ts`).
fn row() -> Value {
    json!({
        "id": "b-plusie",
        "name": "Plusie",
        "stateText": "Managing 2 threads",
        "needsOwner": true,
        "createdAt": "2026-10-01T09:00:00.000Z",
        "activity": {"text": "Using the browser", "icon": "web"},
        "chainHold": {"holdId": "h1", "held": 2, "to": ["Scout"], "wakes": 0},
        "work": [
            {"id": "w1", "title": "Release notes", "status": "running", "startedAt": "2026-12-01T10:00:00.000Z",
             "model": {"name": "Opus 5.5", "detail": "Opus 5.5 on Claude Code"},
             "subagents": [{"title": "Changelog reader", "model": "Sonnet 5.5 on Claude Code"}]},
            {"id": "w2", "title": "Upload the build", "status": "paused", "waitsFor": "answer", "startedAt": "2026-12-01T10:05:00.000Z"},
            {"id": "w3", "title": "Morning digest", "status": "paused", "wait": {"dueAt": "2026-12-02T08:00:00.000Z", "event": null}, "scheduled": true, "startedAt": "2026-12-01T08:00:00.000Z"},
            {"title": "No id, not shown", "status": "running", "startedAt": "2026-12-01T10:00:00.000Z"}
        ],
        "threads": [
            {"threadId": "t-ci", "title": "Fix the CI", "project": "mousse-mobile", "status": "subagents", "startedAt": "2026-12-01T09:00:00.000Z", "updatedAt": "2026-12-01T10:00:00.000Z"},
            {"threadId": "t-ask", "title": "Pick a name", "status": "needs_input", "startedAt": "2026-12-01T09:30:00.000Z", "updatedAt": "2026-12-01T09:40:00.000Z"},
            {"threadId": "t-old", "title": "Old check", "status": "stopped", "startedAt": "2026-12-01T07:00:00.000Z", "updatedAt": "2026-12-01T07:30:00.000Z", "hidden": true}
        ],
        "tasks": [
            {"id": "1", "text": "Read the changes", "status": "completed"},
            {"id": "2", "text": "Write the notes", "status": "in_progress", "note": "half way"},
            {"id": "3", "text": "", "status": "pending"}
        ],
        "watchers": [{"id": "x1", "title": "", "command": "npm run watch", "startedAt": "2026-12-01T10:00:00.000Z", "until": "2026-12-01T11:00:00.000Z", "lastLine": "ok"}],
        "talk": {"usage": {"state": "shown", "provider": "claude-code",
            "limits": [{"label": "5-hour", "left": 62.4, "resetsAt": "2026-12-01T13:00:00.000Z"}, {"label": "Weekly", "left": 140}, {"label": "Bad", "left": "x"}],
            "budgetLeft": -3, "readAt": "2026-12-01T10:00:00.000Z"}}
    })
}

#[test]
fn reads_what_the_bot_does_now() {
    let live = live(&row());
    assert_eq!(live.line.as_deref(), Some("Managing 2 threads"));
    assert!(live.browsing);
    assert_eq!(live.held.as_deref(), Some("Bots paused · 2 waiting"));
    let work: Vec<_> = live
        .work
        .iter()
        .map(|w| (w.id.as_str(), w.label.as_str(), w.tone))
        .collect();
    assert_eq!(
        work,
        [
            ("w1", "Working", MobileWorkTone::Working),
            ("w2", "Waiting on you", MobileWorkTone::Waiting),
            ("w3", "Waiting", MobileWorkTone::Idle),
        ],
        "a row without an id is left out"
    );
    assert_eq!(live.work[0].model.as_deref(), Some("Opus 5.5"));
    assert_eq!(live.work[0].subagents[0].title, "Changelog reader");
    assert!(live.work[2].scheduled);
    let threads: Vec<_> = live
        .threads
        .iter()
        .map(|t| (t.id.as_str(), t.label.as_str(), t.going))
        .collect();
    assert_eq!(
        threads,
        [
            ("t-ci", "Waiting on subagents", true),
            ("t-ask", "Waiting on you", true),
            ("t-old", "Stopped", false),
        ]
    );
    assert_eq!(live.tasks.len(), 2, "a task with no words is left out");
    assert!(live.tasks[0].done && live.tasks[1].active);
    assert_eq!(live.watchers[0].title, "npm run watch");
}

#[test]
fn an_idle_bot_has_nothing_going() {
    let live = live(&json!({"id": "b", "name": "B", "stateText": "Idle"}));
    assert!(live.work.is_empty() && live.threads.is_empty() && !live.browsing);
    assert_eq!(live.held, None);
}

/// `bots.get` as desktop answers another device (`BotDetail`).
fn detail() -> Value {
    json!({
        "summary": {"id": "b-plusie"},
        "permissions": [
            {"id": "p-mcp", "title": "MCP", "note": "Every server", "enabled": true, "builtIn": true, "grantedAt": "x"},
            {"id": "p-gh", "title": "github", "note": "", "enabled": false, "under": "p-mcp", "mark": "Switched off", "grantedAt": "x"},
            {"id": "p-old", "title": "notion", "note": "Removed", "gone": true, "grantedAt": "x"}
        ],
        "fullTrust": false,
        "runs": [{"id": "r1", "kind": "schedule", "label": "every weekday · 09:00", "name": "Morning digest", "nextAt": "2026-12-02T09:00:00.000Z", "lastOutcome": "ok", "paused": true}],
        "reminders": [{"id": "m1", "dueAt": "2026-12-03T09:00:00.000Z", "text": "Check the release", "wake": "when acme/app#12 merges"}],
        "usage": {"turns": 42, "inputPerTurn": 12000.4, "outputPerTurn": 800, "cachedShare": 0.7},
        "context": {"used": 48000, "window": 200000, "turn": {"cacheRead": 1, "cacheWrite": 1, "fresh": 1}, "lastRequestAt": 1}
    })
}

/// `bots.model.get` at Full.
fn models() -> Value {
    json!({
        "slots": {
            "talk": {"instanceId": "cc", "model": "opus", "effort": "high"},
            "light": null,
            "medium": {"model": "sonnet"},
            "hard": {"instanceId": "cc", "model": "opus"}
        },
        "providers": [{"id": "claude", "instanceId": "cc", "label": "Claude Code", "models": [{"id": "opus", "label": "Opus 5.5"}, {"id": "sonnet", "label": "Sonnet 5.5"}]}],
        "images": {"today": 3, "perDay": 20, "perTurn": 4}
    })
}

#[test]
fn reads_the_setup_and_names_models_like_the_picker() {
    let details = details(&detail(), Some(&models()), true);
    assert!(details.loaded && details.full);
    let permissions: Vec<_> = details
        .permissions
        .iter()
        .map(|p| (p.title.as_str(), p.enabled, p.inset, p.mark.as_deref()))
        .collect();
    assert_eq!(
        permissions,
        [
            ("MCP", Some(true), false, None),
            ("github", Some(false), true, Some("Switched off")),
            ("notion", None, false, Some("Gone from Mousse")),
        ]
    );
    assert_eq!(details.schedules[0].name.as_deref(), Some("Morning digest"));
    assert!(details.schedules[0].paused);
    assert_eq!(
        details.reminders[0].wake.as_deref(),
        Some("when acme/app#12 merges")
    );
    assert_eq!(
        (details.context_used, details.context_window),
        (Some(48000), Some(200000))
    );
    assert_eq!(details.week_input_per_turn, Some(12000));
    let rows: Vec<_> = details
        .models
        .iter()
        .map(|m| (m.level.as_str(), m.model.as_deref(), m.detail.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("Talk", Some("Opus 5.5"), Some("Claude Code · high")),
            ("Light work", None, Some("Same as another row")),
            ("Medium work", Some("Sonnet 5.5"), Some("Claude Code")),
            ("Hard work", Some("Opus 5.5"), Some("Claude Code")),
        ]
    );
    assert_eq!(
        (details.images_today, details.images_per_day),
        (Some(3), Some(20))
    );
}

#[test]
fn below_full_there_are_no_models() {
    let details = details(&detail(), None, false);
    assert!(!details.full && details.models.is_empty() && details.images_today.is_none());
    assert_eq!(details.permissions.len(), 3);
}

#[test]
fn lists_live_children_only() {
    let answer = json!({
        "threadId": "t-ci",
        "subagents": [
            {"childThreadId": "c1", "title": "Run the tests", "state": "working", "model": "sonnet", "updatedAt": "2026-12-01T10:00:00.000Z"},
            {"childThreadId": "c2", "title": "Ask about flaky test", "state": "needs_input", "computer": {"node": "nod_x", "name": "Mac mini", "online": true}},
            {"childThreadId": "c3", "title": "Gone", "state": "done", "removed": true},
            {"title": "No id", "state": "done"}
        ],
        "removed": []
    });
    let rows: Vec<_> = children(&answer)
        .into_iter()
        .map(|c| (c.id, c.label, c.computer))
        .collect();
    assert_eq!(
        rows,
        [
            ("c1".to_string(), "Working".to_string(), None),
            (
                "c2".to_string(),
                "Waiting on you".to_string(),
                Some("Mac mini".to_string())
            ),
        ]
    );
}

#[test]
fn a_change_carries_its_own_idempotency_key() {
    // Desktop refuses a change call on the bot lane without `idem` (`rpcDispatcher.ts`), before it runs.
    let header = change_header(
        "bots.work.stop",
        json!({"botId":"b","workId":"w1"}),
        "rpc_1",
    );
    assert_eq!(header["t"], "call");
    assert_eq!(header["method"], "bots.work.stop");
    assert_eq!(header["id"], "rpc_1");
    assert_eq!(header["idem"], "bots.work.stop:rpc_1");
    assert_eq!(header["params"]["workId"], "w1");
}

#[test]
fn a_dropped_change_leaves_the_next_one_free() {
    let busy = AtomicBool::new(false);
    {
        assert!(!busy.swap(true, Ordering::AcqRel));
        let _guard = Busy(&busy);
        // The caller stops waiting here: the future, and the guard with it, is dropped.
    }
    assert!(!busy.load(Ordering::Acquire));
}
