use super::{
    records::{Assembler, Binding, Cursor},
    rpc::{self, RpcError},
    Channel,
};
use crate::{pairing::runtime, CallFailureKind, ComputerStatusKind, MobileSessions, PairingError};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};
use tokio::{sync::watch, time};

const MAX_ROWS: usize = 10_000;
const MAX_DISPLAY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileThreadRow {
    pub id: String,
    pub title: String,
    pub project: Option<String>,
    pub activity: Option<String>,
    /// The desktop's `updatedAt`, as sent, for the row's age.
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct MobileThreadList {
    pub revision: u64,
    pub loaded: bool,
    pub model_revision: Option<String>,
    pub threads: Vec<MobileThreadRow>,
    pub failure: Option<CallFailureKind>,
    pub reason: Option<String>,
}

/// One foreground screen owns this watch. Its last authenticated projection stays in memory
/// across reconnects, and is released when the screen closes.
#[derive(uniffi::Object)]
pub struct MobileLists {
    updates: watch::Receiver<MobileThreadList>,
    task: tokio::task::JoinHandle<()>,
}

#[uniffi::export]
impl MobileLists {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>, computer: String) -> Result<Arc<Self>, PairingError> {
        let (send, updates) = watch::channel(MobileThreadList::default());
        let task = runtime()?.spawn(watch_lists(sessions, computer, send));
        Ok(Arc::new(Self { updates, task }))
    }

    pub fn current(&self) -> MobileThreadList {
        self.updates.borrow().clone()
    }

    pub async fn next(&self, after: u64) -> MobileThreadList {
        let mut updates = self.updates.clone();
        let _ = updates.wait_for(|state| state.revision > after).await;
        let current = updates.borrow().clone();
        current
    }

    pub fn stop(&self) {
        self.task.abort();
    }
}

impl Drop for MobileLists {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn publish(
    send: &watch::Sender<MobileThreadList>,
    loaded: bool,
    threads: Vec<MobileThreadRow>,
    failure: Option<CallFailureKind>,
    reason: Option<&str>,
    model_revision: Option<String>,
) {
    send.send_if_modified(|state| {
        let next = MobileThreadList {
            revision: state.revision,
            loaded,
            model_revision,
            threads,
            failure,
            reason: reason.map(str::to_owned),
        };
        if *state == next {
            return false;
        }
        *state = MobileThreadList {
            revision: next.revision + 1,
            ..next
        };
        true
    });
}

fn rows(
    projects: &Value,
    threads: &Value,
    statuses: &Value,
    chats: &Value,
) -> Result<Vec<MobileThreadRow>, RpcError> {
    let projects = projects
        .as_array()
        .filter(|rows| rows.len() <= MAX_ROWS)
        .ok_or_else(RpcError::protocol)?;
    let threads = threads
        .as_array()
        .filter(|rows| rows.len() <= MAX_ROWS)
        .ok_or_else(RpcError::protocol)?;
    let names: HashMap<_, _> = projects
        .iter()
        .filter_map(|row| Some((row["id"].as_str()?, row["name"].as_str()?)))
        .collect();
    let chats: HashSet<_> = chats
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["threadId"].as_str())
        .collect();
    let mut seen = HashSet::new();
    let mut display = Vec::new();
    let mut bytes = 0usize;
    for row in threads {
        let Some(id) = row["id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        let title = row["name"].as_str().unwrap_or_default().trim();
        let draft = title.is_empty()
            || title.eq_ignore_ascii_case("new thread")
            || title.eq_ignore_ascii_case("new chat");
        if row["hidden"] == true
            || row["botOwned"] == true
            || row["localOnly"] == true
            || !row["lineage"].is_null()
            || !row["archivedAt"].is_null()
            || !row["settledAt"].is_null()
            || (draft && row["startedAt"].is_null())
            || chats.contains(id)
            || !seen.insert(id)
        {
            continue;
        }
        let title = if title.is_empty() {
            "New thread"
        } else {
            title
        };
        let project = row["projectId"]
            .as_str()
            .and_then(|id| names.get(id).copied());
        let activity = match statuses[id]["state"].as_str() {
            Some("processing") => Some("Working"),
            Some("awaiting_input") => Some("Input"),
            Some("waiting") => Some("Waiting"),
            Some("paused") => Some("Paused"),
            Some("completed") => Some("Done"),
            Some("failed") => Some("Failed"),
            _ => None,
        };
        let updated_at = row["updatedAt"].as_str().filter(|value| value.len() <= 40);
        bytes += id.len()
            + title.len()
            + project.map_or(0, str::len)
            + activity.map_or(0, str::len)
            + updated_at.map_or(0, str::len);
        if bytes > MAX_DISPLAY_BYTES {
            return Err(RpcError::protocol());
        }
        display.push((
            !row["pinnedAt"].is_null(),
            row["updatedAt"].as_str().unwrap_or_default(),
            MobileThreadRow {
                id: id.into(),
                title: title.into(),
                project: project.map(str::to_owned),
                activity: activity.map(str::to_owned),
                updated_at: updated_at.map(str::to_owned),
            },
        ));
    }
    display.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(a.1))
            .then_with(|| a.2.id.cmp(&b.2.id))
    });
    Ok(display.into_iter().map(|(_, _, row)| row).collect())
}

pub(super) fn has_stream(info: &Value) -> bool {
    info["routed"].get("stream.open").is_some()
}

enum Read {
    Poll(Vec<MobileThreadRow>),
    Stream(Binding, Cursor, Channel),
}

#[derive(Default)]
struct Resume {
    binding: Option<Binding>,
    cursor: Cursor,
}

async fn watch_lists(
    sessions: Arc<MobileSessions>,
    computer: String,
    send: watch::Sender<MobileThreadList>,
) {
    let mut resume = Resume::default();
    let mut statuses = sessions.status_receiver();
    loop {
        let before = statuses
            .borrow_and_update()
            .computers
            .iter()
            .find(|row| row.identity == computer)
            .map(|row| row.kind);
        let active: Result<Result<Read, RpcError>, _> = sessions
            .call_app(&computer, false, |app| async move {
                let result = async {
                    let stream = has_stream(app.info().await?);
                    let connection = &app.transport;
                    if stream {
                        let opened =
                            rpc::routed(connection, "routed.stream.open", json!({"kind":"lists"}))
                                .await?;
                        let binding = Binding::parse(&opened)?;
                        let head = Cursor::parse(&opened["head"])?;
                        let channel = Channel::open(connection, "mousse.sub").await?;
                        Ok(Read::Stream(binding, head, channel))
                    } else {
                        let (projects, threads) = tokio::try_join!(
                            rpc::routed(connection, "routed.projects.list", json!({})),
                            rpc::routed(connection, "routed.threads.list", json!({})),
                        )?;
                        Ok(Read::Poll(rows(
                            &projects["projects"],
                            &threads["threads"],
                            &Value::Null,
                            &Value::Null,
                        )?))
                    }
                }
                .await;
                Ok(result)
            })
            .await;
        let delay = match active {
            Ok(Ok(Read::Poll(rows))) => {
                resume = Resume::default();
                publish(&send, true, rows, None, None, None);
                Duration::from_secs(10)
            }
            Ok(Ok(Read::Stream(binding, head, channel))) => {
                if resume.binding.as_ref() != Some(&binding) {
                    resume = Resume {
                        binding: Some(binding.clone()),
                        cursor: Cursor::default(),
                    };
                }
                if let Err(error) = follow(channel, &binding, head, &mut resume.cursor, &send).await
                {
                    if !matches!(
                        error.kind(),
                        CallFailureKind::Offline | CallFailureKind::Connecting
                    ) {
                        resume.cursor = Cursor::default();
                    }
                    show_failure(&send, error.kind(), error.reason());
                }
                Duration::from_secs(1)
            }
            Ok(Err(error)) => {
                show_failure(&send, error.kind(), error.reason());
                Duration::from_secs(3)
            }
            Err(error) => {
                let error = rpc::call_failure(error.kind);
                show_failure(&send, error.kind(), error.reason());
                Duration::from_secs(3)
            }
        };
        // A reconnect can start immediately. Ignore status changes on other computers.
        let _ = time::timeout(
            delay,
            statuses.wait_for(|state| {
                state
                    .computers
                    .iter()
                    .find(|row| row.identity == computer)
                    .map(|row| row.kind)
                    != before
            }),
        )
        .await;
        if !statuses
            .borrow()
            .computers
            .iter()
            .any(|row| row.identity == computer && row.kind == ComputerStatusKind::Online)
        {
            // Keep the checkpoint during an ordinary reconnect, but clear everything on removal.
            if !statuses
                .borrow()
                .computers
                .iter()
                .any(|row| row.identity == computer)
            {
                resume = Resume::default();
                publish(
                    &send,
                    false,
                    Vec::new(),
                    Some(CallFailureKind::Offline),
                    None,
                    None,
                );
            }
        }
    }
}

fn show_failure(
    send: &watch::Sender<MobileThreadList>,
    kind: CallFailureKind,
    reason: Option<&str>,
) {
    let mut old = send.borrow().clone();
    if matches!(
        kind,
        CallFailureKind::AccessDenied | CallFailureKind::UpdateNeeded
    ) {
        old.threads.clear();
        old.loaded = false;
    }
    publish(
        send,
        old.loaded,
        old.threads,
        Some(kind),
        reason,
        old.model_revision,
    );
}

async fn follow(
    mut channel: Channel,
    binding: &Binding,
    head: Cursor,
    checkpoint: &mut Cursor,
    send: &watch::Sender<MobileThreadList>,
) -> Result<(), RpcError> {
    let mut cursor = if checkpoint.epoch == 0 {
        Cursor {
            epoch: head.epoch,
            seq: 0,
        }
    } else {
        *checkpoint
    };
    channel.send(binding.subscribe(cursor)).await?;
    let mut assembler = Assembler::default();
    let mut snapshot_target = None;
    let mut snapshot_rows = None;
    let mut recovering = false;
    let mut caught = false;
    loop {
        let message = if caught {
            channel.read().await?
        } else {
            time::timeout(Duration::from_secs(15), channel.read())
                .await
                .map_err(|_| rpc::refusal(&json!({"code":"deadline_exceeded"})))??
        };
        let header = &message.header;
        let tag = header["t"].as_str().ok_or_else(RpcError::protocol)?;
        if tag != "snapshot" && tag != "records" && !message.parts.is_empty() {
            return Err(RpcError::protocol());
        }
        match tag {
            "subscribed" if !recovering => {
                Cursor::parse(&header["head"])?;
            }
            "caughtUp" if !recovering => {
                caught = true;
                let old = send.borrow().clone();
                if old.loaded {
                    publish(send, true, old.threads, None, None, old.model_revision);
                }
            }
            "snapshotRequired" if !recovering => {
                Cursor::parse(&header["head"])?;
                recovering = true;
                caught = false;
                cursor = Cursor::default();
                assembler = Assembler::default();
                channel.send(json!({"t":"snapshot.get"})).await?;
            }
            "snapshot" | "records" if recovering == (tag == "snapshot") => {
                let done = if recovering {
                    let target = Cursor::parse(&header["target"])?;
                    if *snapshot_target.get_or_insert(target) != target {
                        return Err(RpcError::protocol());
                    }
                    header["done"].as_bool().ok_or_else(RpcError::protocol)?
                } else {
                    false
                };
                let records = binding.records(message)?;
                if records.is_empty() && !done {
                    return Err(RpcError::protocol());
                }
                for (position, envelope) in records {
                    if recovering && cursor == Cursor::default() {
                        cursor = Cursor {
                            epoch: position.epoch,
                            seq: position.seq.saturating_sub(1),
                        };
                    }
                    if position.epoch != cursor.epoch || position.seq != cursor.seq + 1 {
                        return Err(RpcError::protocol());
                    }
                    cursor = position;
                    if let Some(snapshot) = assembler.apply(envelope)? {
                        if snapshot["kind"] != "mousse.lists" || snapshot["version"] != 1 {
                            return Err(RpcError::protocol());
                        }
                        let projected = rows(
                            &snapshot["projects"],
                            &snapshot["threads"],
                            &snapshot["status"],
                            &snapshot["chats"],
                        )?;
                        let models = snapshot["models"].as_str().map(str::to_owned);
                        if recovering {
                            snapshot_rows = Some((projected, models));
                        } else {
                            *checkpoint = cursor;
                            publish(send, true, projected, None, None, models);
                        }
                    }
                }
                if done {
                    let target = snapshot_target.take().unwrap();
                    let (projected, models) =
                        snapshot_rows.take().ok_or_else(RpcError::protocol)?;
                    if target != cursor {
                        return Err(RpcError::protocol());
                    }
                    *checkpoint = target;
                    publish(send, true, projected, None, None, models);
                    channel.send(binding.subscribe(target)).await?;
                    recovering = false;
                }
            }
            // The desktop sends lists as full snapshots, including for changes during a turn.
            // Volatile deltas are for thread views and have no authority over this list.
            "delta" if caught => {}
            "error" | "end" => return Err(rpc::refusal(&header["error"])),
            _ => return Err(RpcError::protocol()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_uses_routed_versions() {
        assert!(has_stream(&json!({"routed":{"stream.open":1}})));
        assert!(!has_stream(&json!({"routed":{"threads.list":1}})));
    }

    #[test]
    fn list_projection_replaces_by_id_and_hides_drafts() {
        let projects = json!([{"id":"p","name":"Project"}]);
        let threads = json!([
            {"id":"t","name":"Renamed","projectId":"p","updatedAt":"2026-11-30"},
            {"id":"t","name":"Duplicate"},
            {"id":"draft","name":"New thread"},
            {"id":"archived","name":"Old","archivedAt":"2026-11-29"}
        ]);
        let status = json!({"t":{"state":"processing"}});
        let rows = rows(&projects, &threads, &status, &Value::Null).unwrap();
        assert_eq!(
            rows,
            vec![MobileThreadRow {
                id: "t".into(),
                title: "Renamed".into(),
                project: Some("Project".into()),
                activity: Some("Working".into()),
                updated_at: Some("2026-11-30".into())
            }]
        );
    }
}
