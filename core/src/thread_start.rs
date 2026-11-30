use super::{
    rpc::{self, RpcError},
    thread_actions::on_core_runtime,
    MobileActionFailure, MobileThreadRow,
};
use crate::{CallFailureKind, MobileSessions};
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Clone, Debug, uniffi::Record)]
pub struct MobileProjectChoice {
    pub id: String,
    pub name: String,
}

#[derive(uniffi::Record)]
pub struct MobileProjectChoices {
    pub projects: Vec<MobileProjectChoice>,
    pub failure: Option<MobileActionFailure>,
}

#[derive(uniffi::Record)]
pub struct MobileThreadStartResult {
    pub thread: Option<MobileThreadRow>,
    pub failure: Option<MobileActionFailure>,
}

#[derive(uniffi::Object)]
pub struct MobileThreadStart {
    sessions: Arc<MobileSessions>,
    computer: String,
}

#[uniffi::export]
impl MobileThreadStart {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>, computer: String) -> Self {
        Self { sessions, computer }
    }

    pub async fn projects(&self) -> MobileProjectChoices {
        match self.call("routed.projects.list", json!({}), None).await {
            Ok(value) => MobileProjectChoices {
                projects: value["projects"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|row| {
                        Some(MobileProjectChoice {
                            id: row["id"].as_str()?.to_owned(),
                            name: row["name"].as_str()?.to_owned(),
                        })
                    })
                    .take(1000)
                    .collect(),
                failure: None,
            },
            Err(error) => MobileProjectChoices {
                projects: Vec::new(),
                failure: Some(error.into()),
            },
        }
    }

    pub async fn create(&self, project: Option<String>) -> MobileThreadStartResult {
        let result = async {
            let id = rpc::request_id()?;
            let mut args = json!({"name":"New Thread"});
            if let Some(project) = project {
                args["projectId"] = json!(project);
            }
            let value = self.call("routed.threads.create", args, Some(id)).await?;
            let row = &value["thread"];
            let id = row["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or_else(|| rpc::call_failure(CallFailureKind::MayHaveHappened))?;
            Ok::<_, RpcError>(MobileThreadRow {
                id: id.into(),
                title: row["name"].as_str().unwrap_or("New Thread").into(),
                project: None,
                activity: None,
                updated_at: None,
            })
        }
        .await;
        match result {
            Ok(thread) => MobileThreadStartResult {
                thread: Some(thread),
                failure: None,
            },
            Err(error) => MobileThreadStartResult {
                thread: None,
                failure: Some(error.into()),
            },
        }
    }
}

impl MobileThreadStart {
    async fn call(&self, method: &str, args: Value, id: Option<String>) -> Result<Value, RpcError> {
        let write = id.is_some();
        on_core_runtime(
            self.sessions
                .call_app(&self.computer, write, |app| async move {
                    match rpc::routed_call(&app.transport, method, args, id.as_deref()).await {
                        Err(RpcError::App(super::AppError::Net(error))) => Err(error),
                        Err(RpcError::App(super::AppError::Protocol)) if write => {
                            Ok(Err(rpc::call_failure(CallFailureKind::MayHaveHappened)))
                        }
                        result => Ok(result),
                    }
                }),
        )
        .await?
        .map_err(|failure| rpc::call_failure(failure.kind))?
    }
}
