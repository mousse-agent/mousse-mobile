use super::{
    records::{Assembler, Binding, Cursor},
    rpc::{self, RpcError},
    workspace::{field, MobileWorkspace, WorkspaceError},
    AppConnection, AppError, Channel,
};
use crate::{pairing::runtime, CallFailureKind, PairingError};
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, watch, Mutex},
    time,
};

const OUTPUT_BATCH: usize = 32 * 1024;
const INPUT_BYTES: usize = 512 * 1024;
const INPUT_PART: usize = 8 * 1024;

#[derive(uniffi::Record)]
pub struct TerminalRow {
    pub id: String,
    pub label: String,
}

#[derive(uniffi::Enum)]
pub enum TerminalEvent {
    Output {
        bytes: Vec<u8>,
        reset: bool,
    },
    Ready {
        generation: u64,
    },
    Paused {
        kind: CallFailureKind,
        message: String,
    },
    Exited,
}

enum Action {
    Write(String),
    Resize(u32, u32),
}

#[derive(uniffi::Object)]
pub struct MobileTerminal {
    output: Mutex<mpsc::Receiver<TerminalEvent>>,
    input: mpsc::Sender<(u64, Action)>,
    stop: watch::Sender<bool>,
}

#[uniffi::export]
impl MobileWorkspace {
    pub async fn terminals(self: Arc<Self>) -> Result<Vec<TerminalRow>, WorkspaceError> {
        self.execute(|workspace| async move {
            let result = workspace.call("pty.list", json!({}), false).await?;
            result["ptys"]
                .as_array()
                .ok_or_else(RpcError::protocol)?
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    Ok(TerminalRow {
                        id: field(row, "ptyId")?.into(),
                        label: row["label"]
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("Terminal {}", index + 1)),
                    })
                })
                .collect()
        })
        .await
    }

    pub async fn create_terminal(self: Arc<Self>) -> Result<String, WorkspaceError> {
        self.execute(|workspace| async move {
            let result = workspace
                .call("pty.create", json!({"agentId":"__project-shell__"}), true)
                .await?;
            Ok(field(&result, "ptyId")?.into())
        })
        .await
    }

    pub async fn kill_terminal(self: Arc<Self>, terminal: String) -> Result<(), WorkspaceError> {
        self.execute(|workspace| async move {
            workspace
                .call("pty.kill", json!({"ptyId":terminal}), true)
                .await?;
            Ok(())
        })
        .await
    }

    pub fn attach(self: Arc<Self>, terminal: String) -> Result<Arc<MobileTerminal>, PairingError> {
        let (events, output) = mpsc::channel(4);
        let (input, actions) = mpsc::channel(16);
        let (stop, cancelled) = watch::channel(false);
        runtime()?.spawn(run(self, terminal, events, actions, cancelled));
        Ok(Arc::new(MobileTerminal {
            output: Mutex::new(output),
            input,
            stop,
        }))
    }
}

#[uniffi::export]
impl MobileTerminal {
    pub async fn next(&self) -> Option<TerminalEvent> {
        self.output.lock().await.recv().await
    }

    pub fn write(&self, generation: u64, data: Vec<u8>) -> bool {
        if generation == 0 || data.is_empty() || data.len() > INPUT_BYTES {
            return false;
        }
        let Ok(text) = String::from_utf8(data) else {
            return false;
        };
        self.input
            .try_send((generation, Action::Write(text)))
            .is_ok()
    }

    pub fn resize(&self, generation: u64, cols: u32, rows: u32) -> bool {
        generation != 0
            && self
                .input
                .try_send((
                    generation,
                    Action::Resize(cols.clamp(2, 512), rows.clamp(2, 256)),
                ))
                .is_ok()
    }

    pub fn stop(&self) {
        self.stop.send_replace(true);
    }
}

impl Drop for MobileTerminal {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Attached {
    app: Arc<AppConnection>,
    channel: Channel,
    binding: Binding,
    head: Cursor,
    input_sequence: u64,
}

async fn open(
    workspace: &MobileWorkspace,
    pty: &str,
    target: Value,
) -> Result<Option<Attached>, RpcError> {
    let params = json!({"threadId":workspace.thread, "ptyId":pty});
    let subject = format!("mousse:pty:{pty}");
    workspace
        .sessions
        .call_app(&workspace.computer, false, |app| async move {
            Ok(async {
                let info = app.info().await?;
                if !super::lists::has_stream(info) || info["routed"].get("pty.lookup").is_none() {
                    return Err(rpc::call_failure(CallFailureKind::UpdateNeeded));
                }
                let found = rpc::routed(&app.transport, "routed.pty.lookup", params).await?;
                if found["alive"] == false {
                    return Ok(None);
                }
                if found["alive"] != true
                    || found["ptyId"] != pty
                    || found["threadId"] != workspace.thread
                {
                    return Err(RpcError::protocol());
                }
                let input_sequence = found["lastSeq"].as_u64().ok_or_else(RpcError::protocol)?;
                let opened = rpc::routed(&app.transport, "routed.stream.open", target).await?;
                let binding = Binding::for_subject(&opened, "terminal", &subject)?;
                let head = Cursor::parse(&opened["head"])?;
                let channel = Channel::open(&app.transport, "mousse.sub").await?;
                Ok(Some(Attached {
                    app,
                    channel,
                    binding,
                    head,
                    input_sequence,
                }))
            }
            .await)
        })
        .await
        .map_err(|error| rpc::call_failure(error.kind))?
}

async fn run(
    workspace: Arc<MobileWorkspace>,
    pty: String,
    events: mpsc::Sender<TerminalEvent>,
    mut actions: mpsc::Receiver<(u64, Action)>,
    mut stop: watch::Receiver<bool>,
) {
    let target = json!({"kind":"terminal","threadId":workspace.thread,"ptyId":pty});
    let mut generation = 0;
    let mut status = workspace.sessions.status_receiver();
    loop {
        status.borrow_and_update();
        generation += 1;
        let result = tokio::select! {
            _ = stop.changed() => break,
            result = open(&workspace, &pty, target.clone()) => result,
        };
        let error = match result {
            Ok(Some(attached)) => {
                let connection = attached.app.clone();
                let args = target.clone();
                let result = tokio::select! {
                    _ = stop.changed() => None,
                    result = follow(attached, &workspace, &pty, generation, &events, &mut actions) => Some(result),
                };
                // Close only on the connection that allocated the subscription.
                let _ = workspace
                    .sessions
                    .call_app(&workspace.computer, false, |app| async move {
                        if Arc::ptr_eq(&app, &connection) {
                            let _ = time::timeout(
                                Duration::from_millis(500),
                                rpc::routed(&app.transport, "routed.stream.close", args),
                            )
                            .await;
                        }
                        Ok(())
                    })
                    .await;
                match result {
                    None => break,
                    Some(Ok(())) => {
                        let _ = events.send(TerminalEvent::Exited).await;
                        break;
                    }
                    Some(Err(error)) => error,
                }
            }
            Ok(None) => {
                let _ = events.send(TerminalEvent::Exited).await;
                break;
            }
            Err(error) if error.is_missing_terminal() => {
                let _ = events.send(TerminalEvent::Exited).await;
                break;
            }
            Err(error) => error,
        };
        let WorkspaceError::Call {
            kind,
            detail: message,
        } = workspace.failure(error);
        let event = TerminalEvent::Paused { kind, message };
        tokio::select! {
            _ = stop.changed() => break,
            sent = events.send(event) => if sent.is_err() { break; },
        }
        if matches!(
            kind,
            CallFailureKind::AccessDenied | CallFailureKind::UpdateNeeded
        ) {
            break;
        }
        tokio::select! {
            _ = stop.changed() => break,
            _ = status.changed() => {},
            _ = time::sleep(Duration::from_secs(1)) => {},
        }
    }
}

async fn follow(
    mut attached: Attached,
    workspace: &MobileWorkspace,
    pty: &str,
    generation: u64,
    events: &mpsc::Sender<TerminalEvent>,
    actions: &mut mpsc::Receiver<(u64, Action)>,
) -> Result<(), RpcError> {
    let output = receive_output(
        &mut attached.channel,
        &attached.binding,
        attached.head,
        &workspace.thread,
        pty,
        generation,
        events,
    );
    let input = send_input(
        workspace,
        &attached.app,
        pty,
        generation,
        attached.input_sequence,
        actions,
    );
    // Dropping this generation also drops its in-flight call. Its queued input is discarded
    // by the next generation. A new connection can never dispatch an old generation's input.
    tokio::select! {
        result = output => result,
        result = input => result,
    }
}

async fn send_input(
    workspace: &MobileWorkspace,
    connection: &Arc<AppConnection>,
    pty: &str,
    generation: u64,
    mut seq: u64,
    actions: &mut mpsc::Receiver<(u64, Action)>,
) -> Result<(), RpcError> {
    while let Some(action) = next_input(actions, generation).await {
        match action {
            Action::Resize(cols, rows) => {
                apply(
                    workspace,
                    connection,
                    pty,
                    &mut seq,
                    "routed.pty.resize",
                    json!({"cols":cols,"rows":rows}),
                )
                .await?;
            }
            Action::Write(text) => {
                let mut remaining = text.as_str();
                while !remaining.is_empty() {
                    let end = remaining.floor_char_boundary(remaining.len().min(INPUT_PART));
                    apply(
                        workspace,
                        connection,
                        pty,
                        &mut seq,
                        "routed.pty.write",
                        json!({"data": &remaining[..end]}),
                    )
                    .await?;
                    remaining = &remaining[end..];
                }
            }
        }
    }
    Ok(())
}

async fn next_input(
    actions: &mut mpsc::Receiver<(u64, Action)>,
    generation: u64,
) -> Option<Action> {
    while let Some((from, action)) = actions.recv().await {
        if from == generation {
            return Some(action);
        }
    }
    None
}

async fn apply(
    workspace: &MobileWorkspace,
    connection: &Arc<AppConnection>,
    pty: &str,
    seq: &mut u64,
    method: &str,
    mut params: Value,
) -> Result<(), RpcError> {
    *seq = seq.checked_add(1).ok_or_else(RpcError::protocol)?;
    params["seq"] = json!(seq);
    params["threadId"] = json!(workspace.thread);
    params["ptyId"] = json!(pty);
    workspace
        .sessions
        .call_app(&workspace.computer, true, |app| async move {
            if !Arc::ptr_eq(&app, connection) {
                return Ok(Err(rpc::call_failure(CallFailureKind::Offline)));
            }
            match rpc::routed(&app.transport, method, params).await {
                Ok(reply) if reply["duplicate"] == true => {
                    Ok(Err(rpc::call_failure(CallFailureKind::MayHaveHappened)))
                }
                Ok(_) => Ok(Ok(())),
                Err(RpcError::App(AppError::Net(error))) => Err(error),
                Err(RpcError::App(AppError::Protocol)) => {
                    Ok(Err(rpc::call_failure(CallFailureKind::MayHaveHappened)))
                }
                Err(error) => Ok(Err(error)),
            }
        })
        .await
        .map_err(|error| rpc::call_failure(error.kind))?
}

async fn receive_output(
    channel: &mut Channel,
    binding: &Binding,
    head: Cursor,
    thread: &str,
    pty: &str,
    generation: u64,
    events: &mpsc::Sender<TerminalEvent>,
) -> Result<(), RpcError> {
    let mut cursor = Cursor {
        epoch: head.epoch,
        seq: 0,
    };
    channel.send(binding.subscribe(cursor)).await?;
    let mut assembler = Assembler::default();
    let mut recovering = false;
    let mut target = None;
    let mut ready = false;
    let mut sequence = None;
    let mut next_part = 0;
    let deadline = time::sleep(Duration::from_secs(20));
    tokio::pin!(deadline);
    loop {
        let frame = tokio::select! {
            _ = &mut deadline, if !ready => return Err(rpc::call_failure(CallFailureKind::DidNotAnswer)),
            frame = channel.read() => frame?,
        };
        let tag = field(&frame.header, "t")?;
        if !matches!(tag, "records" | "snapshot") && !frame.parts.is_empty() {
            return Err(RpcError::protocol());
        }
        match tag {
            "subscribed" => {}
            "snapshotRequired" if ready => return Err(RpcError::protocol()),
            "snapshotRequired" if !recovering => {
                recovering = true;
                ready = false;
                sequence = None;
                cursor = Cursor::default();
                assembler = Assembler::default();
                channel.send(json!({"t":"snapshot.get"})).await?;
            }
            "caughtUp" if sequence.is_some() && !recovering => {
                ready = true;
                event(events, TerminalEvent::Ready { generation }).await?;
            }
            "records" | "snapshot" if recovering == (tag == "snapshot") => {
                let done = if recovering {
                    let next = Cursor::parse(&frame.header["target"])?;
                    if *target.get_or_insert(next) != next {
                        return Err(RpcError::protocol());
                    }
                    frame.header["done"]
                        .as_bool()
                        .ok_or_else(RpcError::protocol)?
                } else {
                    false
                };
                for (position, envelope) in binding.records(frame)? {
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
                    if envelope["type"] == "thread.event" {
                        if sequence.is_none() {
                            return Err(RpcError::protocol());
                        }
                        let body = &envelope["body"];
                        let data = &body["data"];
                        if data["ptyId"] != pty {
                            return Err(rpc::refusal(&json!({"code":"forbidden"})));
                        }
                        match field(body, "type")? {
                            "pty.exit" => return Ok(()),
                            "pty.data" => {
                                let pos =
                                    data["sequence"].as_u64().ok_or_else(RpcError::protocol)?;
                                let part = data["part"].as_u64().unwrap_or(0);
                                let parts = data["parts"].as_u64().unwrap_or(1);
                                if pos <= sequence.unwrap() {
                                    continue;
                                }
                                if Some(pos) != sequence.and_then(|s| s.checked_add(1))
                                    || part != next_part
                                    || part >= parts
                                {
                                    return Err(RpcError::protocol());
                                }
                                bytes(events, field(data, "data")?, false).await?;
                                next_part += 1;
                                if next_part == parts {
                                    sequence = Some(pos);
                                    next_part = 0;
                                }
                            }
                            _ => {}
                        }
                    } else if let Some(snapshot) = assembler.apply(envelope)? {
                        if snapshot["kind"] != "mousse.terminal"
                            || snapshot["version"] != 1
                            || snapshot["threadId"] != thread
                            || snapshot["ptyId"] != pty
                        {
                            return Err(rpc::refusal(&json!({"code":"forbidden"})));
                        }
                        sequence = Some(
                            snapshot["sequence"]
                                .as_u64()
                                .ok_or_else(RpcError::protocol)?,
                        );
                        next_part = 0;
                        bytes(events, field(&snapshot, "scrollback")?, true).await?;
                        if snapshot["alive"] == false {
                            return Ok(());
                        }
                    }
                }
                if done {
                    if target.take() != Some(cursor) || sequence.is_none() {
                        return Err(RpcError::protocol());
                    }
                    recovering = false;
                    channel.send(binding.subscribe(cursor)).await?;
                }
            }
            "error" | "end" => return Err(rpc::refusal(&frame.header["error"])),
            _ => return Err(RpcError::protocol()),
        }
    }
}

async fn bytes(
    events: &mpsc::Sender<TerminalEvent>,
    text: &str,
    reset: bool,
) -> Result<(), RpcError> {
    if reset {
        event(
            events,
            TerminalEvent::Output {
                bytes: Vec::new(),
                reset: true,
            },
        )
        .await?;
    }
    for batch in text.as_bytes().chunks(OUTPUT_BATCH) {
        event(
            events,
            TerminalEvent::Output {
                bytes: batch.to_vec(),
                reset: false,
            },
        )
        .await?;
    }
    Ok(())
}

async fn event(events: &mpsc::Sender<TerminalEvent>, data: TerminalEvent) -> Result<(), RpcError> {
    events.send(data).await.map_err(|_| RpcError::protocol())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn input_cannot_follow_a_terminal_to_its_next_connection() {
        let (send, mut queue) = mpsc::channel(4);
        send.send((1, Action::Write("first generation".into())))
            .await
            .unwrap();
        send.send((1, Action::Resize(80, 24))).await.unwrap();
        send.send((2, Action::Write("second generation".into())))
            .await
            .unwrap();
        drop(send);
        assert!(matches!(next_input(&mut queue, 2).await,
            Some(Action::Write(text)) if text == "second generation"));
        assert!(next_input(&mut queue, 2).await.is_none());
    }

    #[test]
    fn terminal_records_must_belong_to_the_bound_owner() {
        let authority = "nod_00000000000000000000000001";
        let stream = "str_00000000000000000000000002";
        let subject = "mousse:pty:terminal";
        let binding = Binding::for_subject(
            &json!({
                "kind":"terminal", "subject":subject,
                "descriptor":{"kind":"node.thread","id":stream,"authority":authority}
            }),
            "terminal",
            subject,
        )
        .unwrap();
        let output = |owner: &str| {
            super::super::Frame {
            header: json!({"t":"records","records":[{"epoch":1,"seq":1}]}),
            parts: vec![serde_json::to_vec(&json!({
                "v":1,"minor":0,"stream":stream,"author":{"node":owner},"type":"thread.event",
                "body":{"threadId":subject,"type":"pty.data","data":{"ptyId":"terminal","sequence":1,"data":"echo"}}
            })).unwrap(), vec![0;64]],
        }
        };
        assert_eq!(binding.records(output(authority)).unwrap().len(), 1);
        assert_eq!(
            binding
                .records(output("nod_00000000000000000000000003"))
                .unwrap_err()
                .kind(),
            CallFailureKind::AccessDenied
        );
    }
}
