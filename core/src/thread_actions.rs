use super::{
    rpc::{self, RpcError},
    MobileConversation, MobileLists,
};
use crate::{CallFailureKind, MobileSessions, PairingError};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    future::{poll_fn, Future},
    sync::{Arc, Mutex},
};
use tokio::sync::watch;

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileOption {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileQuestion {
    pub id: String,
    pub prompt: String,
    pub multiple: bool,
    pub options: Vec<MobileOption>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileRequest {
    pub id: String,
    pub approval: bool,
    pub notes: Vec<String>,
    pub questions: Vec<MobileQuestion>,
}

impl MobileRequest {
    pub(super) fn list(value: &Value, thread: &str) -> Vec<Self> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["threadId"].is_null() || row["threadId"] == thread)
            .take(64)
            .filter_map(Self::parse)
            .collect()
    }

    fn parse(row: &Value) -> Option<Self> {
        let id = row["requestId"].as_str()?.to_owned();
        // An oversized prompt is never shortened on an actionable approval card.
        if serde_json::to_vec(row).ok()?.len() > 128 * 1024 {
            return None;
        }
        let items = row["questions"].as_array()?;
        let approval = row.get("approval").is_some_and(Value::is_object)
            || items.iter().any(|q| {
                q["options"]
                    .as_array()
                    .is_some_and(|options| options.iter().any(|o| o["decision"].is_string()))
            });
        if items.is_empty() || items.len() > 32 {
            return None;
        }
        let mut ids = HashSet::new();
        let questions = items
            .iter()
            .map(|q| {
                let id = q["id"].as_str()?;
                if !ids.insert(id) {
                    return None;
                }
                let options = q["options"].as_array()?;
                if options.len() > 64 {
                    return None;
                }
                Some(MobileQuestion {
                    id: id.into(),
                    prompt: q["prompt"].as_str()?.into(),
                    multiple: q["allowMultiple"] == true && !approval,
                    options: options
                        .iter()
                        .filter(|o| o["scope"] != "always")
                        .map(|o| {
                            Some(MobileOption {
                                id: o["id"].as_str()?.into(),
                                label: o["label"].as_str()?.into(),
                            })
                        })
                        .collect::<Option<_>>()?,
                })
            })
            .collect::<Option<_>>()?;
        let mut notes = Vec::new();
        let info = &row["approval"];
        if let Some(reason) = info["reason"].as_str() {
            notes.push(reason.to_owned());
        }
        if info["answerPath"] == "continue" {
            let tools = info["uncertainTools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            let tools = if tools.is_empty() { "a tool" } else { &tools };
            if info["uncertain"] == true {
                notes.push(format!("The agent's process ended; {tools} may already have run. Approve or deny to continue the thread."));
            } else {
                notes.push(
                    "The agent's process ended. Approve or deny to continue the thread.".into(),
                );
            }
            if let Some(total) = info["total"].as_u64().filter(|&total| total > 1) {
                let answered = info["answered"].as_u64().unwrap_or(0);
                notes.push(format!(
                    "{answered} of {total} answered. The thread continues once all are."
                ));
            }
        }
        Some(Self {
            id,
            approval,
            notes,
            questions,
        })
    }

    fn answers(&self, selections: HashMap<String, Vec<String>>) -> Option<Value> {
        if selections.len() != self.questions.len() {
            return None;
        }
        let mut answers = serde_json::Map::new();
        for q in &self.questions {
            let values = selections.get(&q.id)?;
            if values.is_empty()
                || values.iter().any(|v| v.trim().is_empty())
                || (!q.multiple && values.len() != 1)
                || (self.approval && !q.options.iter().any(|o| o.id == values[0]))
            {
                return None;
            }
            answers.insert(
                q.id.clone(),
                if q.multiple {
                    json!(values)
                } else {
                    json!(values[0])
                },
            );
        }
        Some(Value::Object(answers))
    }
}

// UniFFI polls these futures on the Swift or Kotlin executor. Enter the
// core's reactor for each poll, without holding a runtime guard across an await.
pub(super) async fn on_core_runtime<T>(future: impl Future<Output = T>) -> Result<T, RpcError> {
    let runtime = crate::pairing::runtime().map_err(|_| RpcError::protocol())?;
    let mut future = std::pin::pin!(future);
    Ok(poll_fn(|context| {
        let _guard = runtime.enter();
        future.as_mut().poll(context)
    })
    .await)
}

fn expired_request() -> RpcError {
    rpc::refusal(
        &json!({"code":"expired","message":"These questions were already answered or expired."}),
    )
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct MobileActionFailure {
    pub kind: CallFailureKind,
    pub reason: String,
}

impl MobileActionFailure {
    fn new(kind: CallFailureKind, reason: &str) -> Self {
        Self {
            kind,
            reason: reason.into(),
        }
    }
}

impl From<RpcError> for MobileActionFailure {
    fn from(error: RpcError) -> Self {
        let kind = error.kind();
        Self::new(
            kind,
            error.message().unwrap_or(match kind {
                CallFailureKind::Connecting => "Connecting…",
                CallFailureKind::Offline => "This computer is offline.",
                CallFailureKind::Busy => "This computer is busy.",
                CallFailureKind::DidNotAnswer => "This computer didn’t answer.",
                CallFailureKind::AccessDenied => "Access denied.",
                CallFailureKind::UpdateNeeded => "This computer needs an update.",
                CallFailureKind::MayHaveHappened => "The action may have happened.",
            }),
        )
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct MobileModel {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub provider_label: String,
    pub instance: Option<String>,
    pub efforts: Vec<String>,
    /// The level its agent runs when none is saved, when it says (desktop's `defaultEffort`).
    #[uniffi(default)]
    pub default_effort: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileModelSelection {
    pub id: String,
    pub provider: Option<String>,
    pub instance: Option<String>,
    pub effort: Option<String>,
}

impl MobileModelSelection {
    pub(super) fn parse(value: &Value) -> Option<Self> {
        Some(Self {
            id: value["model"].as_str()?.to_owned(),
            provider: value["llmProvider"].as_str().map(str::to_owned),
            instance: value["instanceId"].as_str().map(str::to_owned),
            effort: value["effort"].as_str().map(str::to_owned),
        })
    }
}

fn settings_method_version(method: &str) -> Option<u64> {
    match method {
        "routed.threads.setModel" => Some(2),
        "routed.threads.setPermissionMode" => Some(3),
        _ => None,
    }
}

pub(super) fn offers_method(info: &Value, method: &str, minimum: u64) -> bool {
    method
        .strip_prefix("routed.")
        .and_then(|name| info["routed"][name].as_u64())
        .is_some_and(|version| version >= minimum)
}

const ACCESS: [&str; 4] = ["ask", "accept_edits", "auto", "full"];

#[derive(Clone, Debug, Default, uniffi::Record)]
pub struct MobileModels {
    pub revision: Option<String>,
    pub choices: Vec<MobileModel>,
    pub can_set_model: bool,
    pub default_model: Option<MobileModelSelection>,
    pub default_access: Option<String>,
    pub access_choices: Vec<String>,
    pub failure: Option<MobileActionFailure>,
}

#[derive(uniffi::Object)]
pub struct MobileThreadActions {
    sessions: Arc<MobileSessions>,
    computer: String,
    thread: String,
    state: watch::Receiver<MobileConversation>,
    submitted: Mutex<HashSet<String>>,
}

impl MobileThreadActions {
    pub(super) fn new(
        sessions: Arc<MobileSessions>,
        computer: String,
        thread: String,
        state: watch::Receiver<MobileConversation>,
    ) -> Self {
        Self {
            sessions,
            computer,
            thread,
            state,
            submitted: Mutex::default(),
        }
    }

    async fn write(
        &self,
        method: &'static str,
        args: Value,
        id: String,
        answers_request: Option<MobileRequest>,
    ) -> Result<(), MobileActionFailure> {
        let state = self.state.clone();
        let result = on_core_runtime(self.sessions.call_app(
            &self.computer,
            true,
            |app| async move {
                if let Some(required) = settings_method_version(method) {
                    let info = match app.info().await {
                        Ok(info) => info,
                        Err(RpcError::App(super::AppError::Net(error))) => return Err(error),
                        Err(error) => return Ok(Err(error)),
                    };
                    if !offers_method(info, method, required) {
                        return Ok(Err(rpc::call_failure(CallFailureKind::UpdateNeeded)));
                    }
                }
                if let Some(request) = answers_request {
                    if !state.borrow().requests.contains(&request) {
                        return Ok(Err(expired_request()));
                    }
                    // The stream can trail a decision on another device. Check the same
                    // pinned host again before sending the write. The host settles races
                    // that occur between this read and the write.
                    let current = match rpc::routed(
                        &app.transport,
                        "routed.orchestrator.pendingQuestions",
                        json!({"threadId":args["threadId"]}),
                    )
                    .await
                    {
                        Ok(value) => value,
                        Err(error) => return Ok(Err(error)),
                    };
                    let Some(thread) = args["threadId"].as_str() else {
                        return Ok(Err(RpcError::protocol()));
                    };
                    if !MobileRequest::list(&current["pending"], thread).contains(&request) {
                        return Ok(Err(expired_request()));
                    }
                }
                match rpc::routed_call(&app.transport, method, args, Some(&id)).await {
                    Err(RpcError::App(super::AppError::Net(error))) => Err(error),
                    Err(RpcError::App(super::AppError::Protocol)) => {
                        Ok(Err(rpc::call_failure(CallFailureKind::MayHaveHappened)))
                    }
                    result => Ok(result),
                }
            },
        ))
        .await?
        .map_err(|failure| rpc::call_failure(failure.kind))??;
        if result["ok"] == false {
            let reason = result["message"]
                .as_str()
                .or_else(|| result["error"].as_str())
                .unwrap_or_else(|| match result["reason"].as_str() {
                    Some("already_answered") => "Already answered on another device.",
                    Some("cancelled") => "This request was closed.",
                    _ if method == "routed.orchestrator.answerQuestions" => {
                        "These questions were already answered or expired."
                    }
                    _ => "This computer refused the action.",
                });
            return Err(MobileActionFailure::new(
                CallFailureKind::DidNotAnswer,
                reason,
            ));
        }
        Ok(())
    }
}

#[uniffi::export]
impl MobileThreadActions {
    pub fn watch_catalog(&self) -> Result<Arc<MobileLists>, PairingError> {
        MobileLists::new(self.sessions.clone(), self.computer.clone())
    }

    pub async fn models(&self, revision: Option<String>) -> MobileModels {
        let result = on_core_runtime(self.sessions.call_app(
            &self.computer,
            false,
            |app| async move {
                let info = match app.info().await {
                    Ok(info) => info,
                    Err(RpcError::App(super::AppError::Net(error))) => return Err(error),
                    Err(error) => return Ok(Err(error)),
                };
                let can_set_model = offers_method(info, "routed.threads.setModel", 2);
                let can_set_access = offers_method(info, "routed.threads.setPermissionMode", 3);
                Ok(rpc::routed(
                    &app.transport,
                    "routed.composer.options",
                    json!({"threadId":self.thread}),
                )
                .await
                .map(|value| (value, can_set_model, can_set_access)))
            },
        ))
        .await
        .and_then(|result| result.map_err(|failure| rpc::call_failure(failure.kind)))
        .and_then(|result| result);
        match result {
            Ok((value, can_set_model, can_set_access)) => {
                // The same answer carries the `/` list; keeping it here means the list opens at once.
                super::suggestions::remember(
                    &self.computer,
                    &self.thread,
                    super::suggestions::parse(&value),
                );
                let choices = value["providers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(128)
                    .flat_map(|provider| {
                        provider["models"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(move |model| {
                                let id = model["id"].as_str()?;
                                Some(MobileModel {
                                    id: id.into(),
                                    label: model["label"].as_str().unwrap_or(id).into(),
                                    provider: provider["id"].as_str()?.into(),
                                    provider_label: provider["label"]
                                        .as_str()
                                        .or_else(|| provider["id"].as_str())?
                                        .into(),
                                    instance: provider["instanceId"].as_str().map(str::to_owned),
                                    efforts: model["efforts"]
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .filter_map(Value::as_str)
                                        .filter(|effort| !effort.is_empty() && effort.len() <= 64)
                                        .take(16)
                                        .map(str::to_owned)
                                        .collect(),
                                    default_effort: model["defaultEffort"]
                                        .as_str()
                                        .filter(|effort| !effort.is_empty() && effort.len() <= 64)
                                        .map(str::to_owned),
                                })
                            })
                    })
                    .take(4096)
                    .collect();
                let permission = &value["permission"];
                let default_access = permission["defaultMode"]
                    .as_str()
                    .filter(|mode| ACCESS.contains(mode))
                    .map(str::to_owned);
                let access_choices = permission["limit"]
                    .as_str()
                    .filter(|_| can_set_access)
                    .and_then(|limit| ACCESS.iter().position(|mode| *mode == limit))
                    .map(|index| {
                        ACCESS[..=index]
                            .iter()
                            .map(|mode| (*mode).to_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                MobileModels {
                    revision,
                    choices,
                    can_set_model,
                    default_model: MobileModelSelection::parse(&value["defaultModel"]),
                    default_access,
                    access_choices,
                    failure: None,
                }
            }
            Err(error) => MobileModels {
                revision,
                failure: Some(error.into()),
                ..Default::default()
            },
        }
    }

    /// The `/` list kept for this thread (or, until it is read, the computer's newest one), at once.
    pub fn kept_suggestions(&self) -> super::MobileSuggestions {
        super::suggestions::kept(&self.computer, &self.thread)
    }

    /// Reads this thread's `/` list from its computer and keeps it. On failure the kept list stays.
    pub async fn suggestions(&self) -> super::MobileSuggestions {
        let result = on_core_runtime(self.sessions.call_app(
            &self.computer,
            false,
            |app| async move {
                Ok(rpc::routed(
                    &app.transport,
                    "routed.composer.options",
                    json!({"threadId":self.thread}),
                )
                .await)
            },
        ))
        .await
        .and_then(|result| result.map_err(|failure| rpc::call_failure(failure.kind)))
        .and_then(|result| result);
        match result {
            Ok(value) => {
                let items = super::suggestions::parse(&value);
                super::suggestions::remember(&self.computer, &self.thread, items.clone());
                super::MobileSuggestions {
                    items,
                    fresh: true,
                    failure: None,
                }
            }
            Err(error) => super::MobileSuggestions {
                failure: Some(MobileActionFailure::from(error).reason),
                ..self.kept_suggestions()
            },
        }
    }

    /// Files and folders of the thread's workspace that match an `@` query, from its computer's
    /// own search (`files.search`), at most 20.
    pub async fn search_files(&self, query: String) -> super::MobileFileMatches {
        let wanted = super::thread::limited(query.trim(), 256);
        let args = json!({"threadId":self.thread, "query":wanted, "limit":20});
        let result = on_core_runtime(self.sessions.call_app(
            &self.computer,
            false,
            |app| async move {
                let info = match app.info().await {
                    Ok(info) => info,
                    Err(RpcError::App(super::AppError::Net(error))) => return Err(error),
                    Err(error) => return Ok(Err(error)),
                };
                if !offers_method(info, "routed.files.search", 1) {
                    return Ok(Err(rpc::call_failure(CallFailureKind::UpdateNeeded)));
                }
                Ok(rpc::routed(&app.transport, "routed.files.search", args).await)
            },
        ))
        .await
        .and_then(|result| result.map_err(|failure| rpc::call_failure(failure.kind)))
        .and_then(|result| result);
        match result {
            Ok(value) => super::suggestions::file_matches(query, &value),
            Err(error) => super::MobileFileMatches {
                query,
                failure: Some(MobileActionFailure::from(error).reason),
                ..Default::default()
            },
        }
    }

    pub async fn answer(
        &self,
        request: String,
        selections: HashMap<String, Vec<String>>,
    ) -> Option<MobileActionFailure> {
        self.answer_once(request, selections).await.err()
    }

    pub async fn stop_turn(&self, run: String) -> Option<MobileActionFailure> {
        self.run_action(run, None).await.err()
    }

    pub async fn steer(&self, run: String, text: String) -> Option<MobileActionFailure> {
        self.run_action(run, Some(text)).await.err()
    }

    pub async fn set_model(
        &self,
        model: MobileModel,
        effort: Option<String>,
        revision: Option<u64>,
    ) -> Option<MobileActionFailure> {
        async {
            let id = rpc::request_id()?;
            let mut model_json = json!({"model": model.id, "llmProvider": model.provider});
            if let Some(instance) = model.instance {
                model_json["instanceId"] = json!(instance);
            }
            if let Some(effort) = effort {
                model_json["effort"] = json!(effort);
            }
            let mut args = json!({"threadId":self.thread, "model":model_json});
            if let Some(revision) = revision {
                args["ifRevision"] = json!(revision);
            }
            self.write("routed.threads.setModel", args, id, None).await
        }
        .await
        .err()
    }
    pub async fn set_access(&self, mode: String, revision: u64) -> Option<MobileActionFailure> {
        async {
            let id = rpc::request_id()?;
            self.write(
                "routed.threads.setPermissionMode",
                json!({"threadId":self.thread, "mode":mode, "ifRevision":revision}),
                id,
                None,
            )
            .await
        }
        .await
        .err()
    }
}

impl MobileThreadActions {
    async fn answer_once(
        &self,
        request: String,
        selections: HashMap<String, Vec<String>>,
    ) -> Result<(), MobileActionFailure> {
        let current = self
            .state
            .borrow()
            .requests
            .iter()
            .find(|row| row.id == request)
            .cloned()
            .ok_or_else(|| {
                MobileActionFailure::new(
                    CallFailureKind::DidNotAnswer,
                    "These questions were already answered or expired.",
                )
            })?;
        let answers = current.answers(selections).ok_or_else(|| {
            MobileActionFailure::new(
                CallFailureKind::DidNotAnswer,
                "Choose an answer for each question.",
            )
        })?;
        let id = rpc::request_id()?;
        if !self.submitted.lock().unwrap().insert(request.clone()) {
            return Err(MobileActionFailure::new(
                CallFailureKind::MayHaveHappened,
                "Your answer was already sent.",
            ));
        }
        self.write(
            "routed.orchestrator.answerQuestions",
            json!({"threadId":self.thread,"requestId":request,"answers":answers}),
            id,
            Some(current),
        )
        .await
    }

    async fn run_action(
        &self,
        run: String,
        text: Option<String>,
    ) -> Result<(), MobileActionFailure> {
        if !self.state.borrow().working || self.state.borrow().run_id.as_deref() != Some(&run) {
            return Err(MobileActionFailure::new(
                CallFailureKind::DidNotAnswer,
                "This turn has ended.",
            ));
        }
        let id = rpc::request_id()?;
        let mut args = json!({"threadId":self.thread,"runId":run,"clientRequestId":id});
        let method = match text {
            Some(text) => {
                let text = text.trim();
                if text.is_empty() {
                    return Err(MobileActionFailure::new(
                        CallFailureKind::DidNotAnswer,
                        "Write the guidance first.",
                    ));
                }
                args["text"] = json!(text);
                "routed.orchestrator.steer"
            }
            None => "routed.orchestrator.abort",
        };
        self.write(method, args, id, None).await
    }
}
