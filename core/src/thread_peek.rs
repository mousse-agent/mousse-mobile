//! What the phone can learn of a thread a link names, by its id: on which paired computer it is, its title and how it
//! stands now. A link's thread is often not in any list the phone has (a bot's thread is hidden, a subagent is never
//! listed), so it is asked for by id with the same read a thread screen opens with, without its transcript.
//!
//! Desktop answers a thread that is gone, private or a bot's own work with the same refusal (`thread_not_found` from its
//! owner routes, `stream_unknown` from older paths, both "Thread not found"), so the phone can only say it can't open it
//! here (docs/phone-links.md, desktop gap 2).

use super::{rpc::RpcError, thread::read};
use crate::{CallFailureKind, MobileSessions};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

/// Links on screen at once are a handful per message; this keeps every one a long chat shows without growing.
const KEPT: usize = 128;
/// How long a thread's state is shown without asking again: titles change rarely, a run's state within seconds.
const FRESH: Duration = Duration::from_secs(20);
const MAX_TITLE: usize = 200;
/// Desktop takes a device's thread snapshots a few at a time and answers `busy` past that; a screen of links asks each
/// computer this many at once, and one slow computer never holds up another.
const PER_COMPUTER: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MobileThreadReach {
    /// The phone can open it, on `computer`.
    Readable,
    /// No paired computer the phone could ask has it to show: it is gone, private, or a bot's own work.
    NotHere,
    /// The computer that has it could not be asked now (offline, connecting, or it did not answer).
    Unreachable,
    /// The computer refused this phone (it was removed, or it needs an update).
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileThreadPeek {
    pub thread: String,
    /// The paired computer that has it, when one does.
    pub computer: Option<String>,
    pub reach: MobileThreadReach,
    pub title: Option<String>,
    /// The core's activity word, as in the lists: `Working`, `Input` (needs you), `Paused`; none when settled.
    pub activity: Option<String>,
    pub archived: bool,
    /// Why the computer could not be asked, for `Unreachable` and `Refused`.
    pub failure: Option<CallFailureKind>,
}

struct Kept {
    computer: Option<String>,
    peek: MobileThreadPeek,
    at: Instant,
}

#[derive(uniffi::Object)]
pub struct MobileThreadLinks {
    sessions: Arc<MobileSessions>,
    memory: Memory,
}

/// The answers kept, and each computer's turns to be asked.
#[derive(Default)]
struct Memory {
    kept: Mutex<VecDeque<Kept>>,
    turns: Mutex<HashMap<String, Arc<Semaphore>>>,
}

#[uniffi::export]
impl MobileThreadLinks {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            memory: Memory::default(),
        })
    }

    /// The last answer for this thread, at once and without asking, when there is one.
    pub fn kept(&self, computer: Option<String>, thread: String) -> Option<MobileThreadPeek> {
        let kept = self.memory.kept.lock().ok()?;
        kept.iter()
            .find(|entry| entry.computer == computer && entry.peek.thread == thread)
            .map(|entry| entry.peek.clone())
    }

    /// Asks for a thread by id: on `computer` when the link says where it is, else on every paired computer, the
    /// first that has it winning. A fresh answer is given again without asking.
    pub async fn peek(
        self: Arc<Self>,
        computer: Option<String>,
        thread: String,
    ) -> MobileThreadPeek {
        let failed = MobileThreadPeek {
            thread: thread.clone(),
            computer: computer.clone(),
            reach: MobileThreadReach::Unreachable,
            title: None,
            activity: None,
            archived: false,
            failure: Some(CallFailureKind::DidNotAnswer),
        };
        if !crate::is_link_id(&thread) {
            return MobileThreadPeek {
                reach: MobileThreadReach::NotHere,
                failure: None,
                ..failed
            };
        }
        if let Some(peek) = self.memory.fresh(&computer, &thread) {
            return peek;
        }
        let Ok(runtime) = crate::pairing::runtime() else {
            return failed;
        };
        let this = self.clone();
        let (asked, id) = (computer.clone(), thread.clone());
        let peek = runtime
            .spawn(async move { this.ask(asked, id).await })
            .await
            .unwrap_or(failed);
        self.memory.keep(computer, peek.clone());
        peek
    }
}

impl Memory {
    fn fresh(&self, computer: &Option<String>, thread: &str) -> Option<MobileThreadPeek> {
        let kept = self.kept.lock().ok()?;
        kept.iter()
            .find(|entry| {
                &entry.computer == computer
                    && entry.peek.thread == thread
                    && entry.at.elapsed() < FRESH
            })
            .map(|entry| entry.peek.clone())
    }

    /// Keeps an answer a computer gave. One that couldn't be asked (offline, connecting, refused) says nothing of the
    /// next moment, so it only drops what was kept: the next look asks again.
    fn keep(&self, computer: Option<String>, peek: MobileThreadPeek) {
        let Ok(mut kept) = self.kept.lock() else {
            return;
        };
        kept.retain(|entry| !(entry.computer == computer && entry.peek.thread == peek.thread));
        if !matches!(
            peek.reach,
            MobileThreadReach::Readable | MobileThreadReach::NotHere
        ) {
            return;
        }
        if kept.len() == KEPT {
            kept.pop_front();
        }
        kept.push_back(Kept {
            computer,
            peek,
            at: Instant::now(),
        });
    }

    /// A computer's turns to be asked. Only computers being asked now are kept.
    fn turn(&self, computer: &str) -> Arc<Semaphore> {
        let Ok(mut turns) = self.turns.lock() else {
            return Arc::new(Semaphore::new(PER_COMPUTER));
        };
        turns.retain(|_, turn| Arc::strong_count(turn) > 1);
        turns
            .entry(computer.into())
            .or_insert_with(|| Arc::new(Semaphore::new(PER_COMPUTER)))
            .clone()
    }
}

impl MobileThreadLinks {
    async fn ask(&self, computer: Option<String>, thread: String) -> MobileThreadPeek {
        let computers = match computer {
            Some(computer) => vec![computer],
            None => self
                .sessions
                .statuses()
                .computers
                .into_iter()
                .map(|computer| computer.identity)
                .collect(),
        };
        let mut asks = tokio::task::JoinSet::new();
        for computer in computers {
            let sessions = self.sessions.clone();
            let thread = thread.clone();
            let turn = self.memory.turn(&computer);
            asks.spawn(async move {
                let answer = ask_one(&sessions, &turn, &computer, &thread).await;
                (computer, answer)
            });
        }
        let mut answers = Vec::new();
        while let Some(done) = asks.join_next().await {
            let Ok((computer, answer)) = done else {
                continue;
            };
            let peek = peek_from(&thread, &computer, answer);
            if peek.reach == MobileThreadReach::Readable {
                asks.abort_all();
                return peek;
            }
            answers.push(peek);
        }
        settle(&thread, answers)
    }
}

/// Asks one computer in its turn (`PER_COMPUTER` at a time). A busy answer is asked again a little later.
async fn ask_one(
    sessions: &MobileSessions,
    turn: &Semaphore,
    computer: &str,
    thread: &str,
) -> Result<Value, RpcError> {
    let mut tries = 0u64;
    loop {
        let answer = {
            let _turn = turn
                .acquire()
                .await
                .map_err(|_| RpcError::Gate(CallFailureKind::Busy))?;
            read(
                sessions,
                computer,
                "routed.thread.snapshot",
                json!({"threadId":thread,"transcript":false}),
            )
            .await
        };
        match answer {
            Err(error) if error.kind() == CallFailureKind::Busy && tries < 3 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(400 * tries)).await;
            }
            answer => return answer,
        }
    }
}

/// One computer's answer for a thread.
fn peek_from(thread: &str, computer: &str, answer: Result<Value, RpcError>) -> MobileThreadPeek {
    let mut peek = MobileThreadPeek {
        thread: thread.into(),
        computer: Some(computer.into()),
        reach: MobileThreadReach::NotHere,
        title: None,
        activity: None,
        archived: false,
        failure: None,
    };
    match answer {
        Ok(value) if value["thread"]["id"] == thread => {
            let row = &value["thread"];
            peek.reach = MobileThreadReach::Readable;
            peek.title = row["name"]
                .as_str()
                .or_else(|| row["title"].as_str())
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .map(|title| limited(title, MAX_TITLE));
            peek.archived = !row["archivedAt"].is_null() || !row["settledAt"].is_null();
            let questions = value["pendingQuestions"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty());
            peek.activity = if questions {
                Some("Input".into())
            } else if value["activeTurn"]["running"] == true
                || value["activeTurn"]["active"] == true
            {
                Some("Working".into())
            } else if value["activeTurn"]["paused"].is_object() {
                Some("Paused".into())
            } else {
                None
            };
        }
        Ok(_) => {}
        Err(error) => match error {
            RpcError::Refused { ref code, .. }
                if matches!(
                    code.as_str(),
                    "thread_not_found" | "stream_unknown" | "not_found"
                ) => {}
            error => {
                let kind = error.kind();
                peek.reach = match kind {
                    CallFailureKind::AccessDenied | CallFailureKind::UpdateNeeded => {
                        MobileThreadReach::Refused
                    }
                    _ => MobileThreadReach::Unreachable,
                };
                peek.failure = Some(kind);
            }
        },
    }
    peek
}

/// What to say when no computer had it to show: a computer that could not be asked may still have it.
fn settle(thread: &str, answers: Vec<MobileThreadPeek>) -> MobileThreadPeek {
    let pick = answers
        .iter()
        .find(|peek| peek.reach == MobileThreadReach::Unreachable)
        .or_else(|| {
            answers
                .iter()
                .find(|peek| peek.reach == MobileThreadReach::Refused)
        })
        .or_else(|| answers.first());
    match pick {
        Some(peek) if answers.len() == 1 || peek.reach != MobileThreadReach::NotHere => {
            peek.clone()
        }
        _ => MobileThreadPeek {
            thread: thread.into(),
            computer: None,
            reach: MobileThreadReach::NotHere,
            title: None,
            activity: None,
            archived: false,
            failure: None,
        },
    }
}

fn limited(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(code: &str) -> RpcError {
        RpcError::Refused {
            code: code.into(),
            reason: None,
            message: Some("Thread not found.".into()),
        }
    }

    #[test]
    fn reads_a_thread_as_its_lists_would() {
        let answer = json!({
            "thread": {"id":"t-1","name":"  Release 0.1.3 test build  ","hidden":true,"archivedAt":null},
            "pendingQuestions": [],
            "activeTurn": {"active":true,"running":true},
        });
        let peek = peek_from("t-1", "pc", Ok(answer));
        assert_eq!(peek.reach, MobileThreadReach::Readable);
        assert_eq!(peek.title.as_deref(), Some("Release 0.1.3 test build"));
        assert_eq!(peek.activity.as_deref(), Some("Working"));
        assert_eq!(peek.computer.as_deref(), Some("pc"));

        let asks = json!({"thread":{"id":"t-1","name":""},"pendingQuestions":[{"id":"q"}],"activeTurn":{"running":true}});
        let peek = peek_from("t-1", "pc", Ok(asks));
        assert_eq!(
            (peek.title, peek.activity.as_deref()),
            (None, Some("Input"))
        );

        let settled = json!({"thread":{"id":"t-1","name":"x","archivedAt":"2026-12-01T00:00:00Z"},"activeTurn":{}});
        let peek = peek_from("t-1", "pc", Ok(settled));
        assert!(peek.archived);
        assert_eq!(peek.activity, None);
    }

    #[test]
    fn another_threads_answer_is_not_this_one() {
        let peek = peek_from(
            "t-1",
            "pc",
            Ok(json!({"thread":{"id":"t-2","name":"Other"}})),
        );
        assert_eq!(peek.reach, MobileThreadReach::NotHere);
        assert_eq!(peek.title, None);
    }

    #[test]
    fn says_why_it_cant_open() {
        assert_eq!(
            peek_from("t", "pc", Err(refused("thread_not_found"))).reach,
            MobileThreadReach::NotHere
        );
        assert_eq!(
            peek_from("t", "pc", Err(refused("stream_unknown"))).reach,
            MobileThreadReach::NotHere
        );
        // Any other refusal is not "not here": the computer didn't say it lacks the thread.
        assert_eq!(
            peek_from("t", "pc", Err(refused("rate_limited"))).reach,
            MobileThreadReach::Unreachable
        );
        let offline = peek_from("t", "pc", Err(RpcError::Gate(CallFailureKind::Offline)));
        assert_eq!(
            (offline.reach, offline.failure),
            (
                MobileThreadReach::Unreachable,
                Some(CallFailureKind::Offline)
            )
        );
        assert_eq!(
            peek_from("t", "pc", Err(refused("forbidden"))).reach,
            MobileThreadReach::Refused
        );
    }

    #[test]
    fn an_offline_computer_may_still_have_it() {
        let here = |computer: &str, reach| MobileThreadPeek {
            thread: "t".into(),
            computer: Some(computer.into()),
            reach,
            title: None,
            activity: None,
            archived: false,
            failure: None,
        };
        let settled = settle(
            "t",
            vec![
                here("a", MobileThreadReach::NotHere),
                here("b", MobileThreadReach::Unreachable),
            ],
        );
        assert_eq!(
            (settled.reach, settled.computer.as_deref()),
            (MobileThreadReach::Unreachable, Some("b"))
        );
        let gone = settle(
            "t",
            vec![
                here("a", MobileThreadReach::NotHere),
                here("b", MobileThreadReach::NotHere),
            ],
        );
        assert_eq!(
            (gone.reach, gone.computer),
            (MobileThreadReach::NotHere, None)
        );
        let one = settle("t", vec![here("a", MobileThreadReach::NotHere)]);
        assert_eq!(one.computer.as_deref(), Some("a"));
        assert_eq!(settle("t", Vec::new()).reach, MobileThreadReach::NotHere);
    }

    #[test]
    fn only_an_answer_a_computer_gave_is_kept() {
        let links = Memory::default();
        let answer = |reach| MobileThreadPeek {
            thread: "t".into(),
            computer: Some("pc".into()),
            reach,
            title: None,
            activity: None,
            archived: false,
            failure: None,
        };
        // Offline or refused now says nothing of a minute later: the next look asks again.
        links.keep(None, answer(MobileThreadReach::Unreachable));
        assert_eq!(links.fresh(&None, "t"), None);
        links.keep(None, answer(MobileThreadReach::Refused));
        assert_eq!(links.fresh(&None, "t"), None);
        links.keep(None, answer(MobileThreadReach::NotHere));
        assert_eq!(
            links.fresh(&None, "t").map(|peek| peek.reach),
            Some(MobileThreadReach::NotHere)
        );
        // An unreachable answer later drops the kept one rather than stand beside it.
        links.keep(None, answer(MobileThreadReach::Unreachable));
        assert_eq!(links.fresh(&None, "t"), None);
    }

    #[test]
    fn each_computer_is_asked_on_its_own() {
        let links = Memory::default();
        let a = links.turn("a");
        let busy: Vec<_> = (0..PER_COMPUTER)
            .map(|_| a.clone().try_acquire_owned().unwrap())
            .collect();
        assert!(a.clone().try_acquire_owned().is_err());
        assert!(links.turn("b").try_acquire_owned().is_ok());
        assert!(Arc::ptr_eq(&a, &links.turn("a")));
        drop(busy);
        drop(a);
        // Turns of computers no longer asked are not kept.
        links.turn("c");
        assert_eq!(links.turns.lock().unwrap().len(), 1);
    }
}
