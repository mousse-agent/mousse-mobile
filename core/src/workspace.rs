use super::rpc::{self, RpcError};
use crate::{pairing::runtime, CallFailureKind, MobileSessions};
use base64ct::{Base64, Encoding};
use serde_json::{json, Value};
use std::sync::Arc;

const IMAGE_PIECE: usize = 1024 * 1024;
const IMAGE_CAP: usize = 100 * IMAGE_PIECE;

#[derive(Debug, uniffi::Error)]
pub enum WorkspaceError {
    Call {
        kind: CallFailureKind,
        detail: String,
    },
}

impl std::fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self::Call { detail, .. } = self;
        f.write_str(detail)
    }
}

impl std::error::Error for WorkspaceError {}

#[derive(uniffi::Record)]
pub struct WorkspaceEntry {
    pub name: String,
    pub path: String,
    pub directory: bool,
}

#[derive(uniffi::Enum)]
pub enum WorkspacePreview {
    Text { content: String },
    Image { bytes: Vec<u8> },
}

#[derive(uniffi::Object)]
pub struct MobileWorkspace {
    pub(super) sessions: Arc<MobileSessions>,
    pub(super) computer: String,
    pub(super) thread: String,
}

#[uniffi::export]
impl MobileWorkspace {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>, computer: String, thread: String) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            computer,
            thread,
        })
    }

    pub async fn files(
        self: Arc<Self>,
        path: String,
    ) -> Result<Vec<WorkspaceEntry>, WorkspaceError> {
        self.execute(|workspace| async move {
            let result = workspace
                .call("files.list", json!({"path":path}), false)
                .await?;
            result["entries"]
                .as_array()
                .ok_or_else(RpcError::protocol)?
                .iter()
                .map(|entry| {
                    Ok(WorkspaceEntry {
                        name: field(entry, "name")?.into(),
                        path: field(entry, "path")?.into(),
                        directory: match field(entry, "kind")? {
                            "directory" => true,
                            "file" => false,
                            _ => return Err(RpcError::protocol()),
                        },
                    })
                })
                .collect()
        })
        .await
    }

    pub async fn preview(
        self: Arc<Self>,
        path: String,
    ) -> Result<WorkspacePreview, WorkspaceError> {
        self.execute(|workspace| async move {
            let extension = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if matches!(
                extension.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "avif"
            ) {
                return workspace
                    .image(path)
                    .await
                    .map(|bytes| WorkspacePreview::Image { bytes });
            }
            let file = workspace
                .call("files.read", json!({"path":path}), false)
                .await?;
            let content = field(&file, "content")?;
            if content.contains('\0') {
                return Err(rpc::refusal(
                    &json!({"code":"binary_file", "message":"This file has no text preview."}),
                ));
            }
            Ok(WorkspacePreview::Text {
                content: content.into(),
            })
        })
        .await
    }
}

impl MobileWorkspace {
    pub(super) async fn execute<
        T: Send + 'static,
        F: std::future::Future<Output = Result<T, RpcError>> + Send,
    >(
        self: Arc<Self>,
        work: impl FnOnce(Arc<Self>) -> F + Send + 'static,
    ) -> Result<T, WorkspaceError> {
        // UniFFI futures are driven by the native executor; Net I/O needs the core runtime.
        let handle = runtime()
            .map_err(|_| self.failure(RpcError::protocol()))?
            .spawn(async move {
                let result = work(self.clone()).await;
                result.map_err(|error| self.failure(error))
            });
        let mut task = CancelTask(handle);
        (&mut task.0).await.unwrap_or_else(|_| {
            Err(WorkspaceError::Call {
                kind: CallFailureKind::DidNotAnswer,
                detail: "The computer didn’t answer.".into(),
            })
        })
    }

    pub(super) async fn call(
        &self,
        name: &'static str,
        mut args: Value,
        write: bool,
    ) -> Result<Value, RpcError> {
        args["threadId"] = json!(self.thread);
        let method = format!("routed.{name}");
        self.sessions
            .call_app(&self.computer, write, |app| async move {
                let info = match app.info().await {
                    Ok(info) => info,
                    Err(RpcError::App(super::AppError::Net(error))) => return Err(error),
                    Err(error) => return Ok(Err(error)),
                };
                if info
                    .get("routed")
                    .and_then(|routes| routes.get(name))
                    .is_none()
                {
                    return Ok(Err(rpc::call_failure(CallFailureKind::UpdateNeeded)));
                }
                let request = if write {
                    match rpc::request_id() {
                        Ok(id) => Some(id),
                        Err(error) => return Ok(Err(error)),
                    }
                } else {
                    None
                };
                match rpc::routed_call(&app.transport, &method, args, request.as_deref()).await {
                    Err(RpcError::App(super::AppError::Net(error))) => Err(error),
                    Err(RpcError::App(super::AppError::Protocol)) if write => {
                        Ok(Err(rpc::call_failure(CallFailureKind::MayHaveHappened)))
                    }
                    other => Ok(other),
                }
            })
            .await
            .map_err(|error| rpc::call_failure(error.kind))?
    }

    async fn image(&self, path: String) -> Result<Vec<u8>, RpcError> {
        let mut bytes = Vec::new();
        let mut version = None;
        loop {
            let offset = bytes.len();
            let piece = self
                .call(
                    "files.readAsset",
                    json!({"path":path,"offset":offset,"length":IMAGE_PIECE}),
                    false,
                )
                .await?;
            let size = piece["size"]
                .as_u64()
                .filter(|size| *size <= IMAGE_CAP as u64)
                .ok_or_else(RpcError::protocol)? as usize;
            let modified = piece["mtimeMs"].as_f64().ok_or_else(RpcError::protocol)?;
            let mime = field(&piece, "mimeType")?;
            if !mime.starts_with("image/")
                || piece["offset"].as_u64() != Some(offset as u64)
                || version.get_or_insert((size, modified, mime.to_owned()))
                    != &(size, modified, mime.to_owned())
                || offset > size
            {
                return Err(RpcError::protocol());
            }
            let data =
                Base64::decode_vec(field(&piece, "data")?).map_err(|_| RpcError::protocol())?;
            if data.len() != (size - offset).min(IMAGE_PIECE) {
                return Err(RpcError::protocol());
            }
            bytes.extend(data);
            if bytes.len() == size {
                return Ok(bytes);
            }
        }
    }

    pub(super) fn failure(&self, error: RpcError) -> WorkspaceError {
        let name = self
            .sessions
            .status_receiver()
            .borrow()
            .computers
            .iter()
            .find(|row| row.identity == self.computer)
            .map(|row| row.name.clone())
            .unwrap_or_else(|| "this computer".into());
        let kind = error.kind();
        let message = match error.reason_code() {
            Some("terminal_off") => format!("Terminals from this device are off on {name}."),
            Some("work_off") => format!("{name} lets this computer view threads only."),
            _ => error
                .reason()
                .map(str::to_owned)
                .or_else(|| error.workspace_message().map(str::to_owned))
                .unwrap_or_else(|| match kind {
                    CallFailureKind::Connecting => format!("Connecting to {name}…"),
                    CallFailureKind::Offline => format!("{name} is offline."),
                    CallFailureKind::Busy => format!("{name} is busy."),
                    CallFailureKind::DidNotAnswer => format!("{name} didn’t answer."),
                    CallFailureKind::AccessDenied => format!("{name} denied access."),
                    CallFailureKind::UpdateNeeded => {
                        format!("Update Mousse on {name} to use this feature.")
                    }
                    CallFailureKind::MayHaveHappened => {
                        format!("{name} may have received the request.")
                    }
                }),
        };
        WorkspaceError::Call {
            kind,
            detail: message,
        }
    }
}

struct CancelTask<T>(tokio::task::JoinHandle<T>);
impl<T> Drop for CancelTask<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(super) fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str, RpcError> {
    value[name].as_str().ok_or_else(RpcError::protocol)
}
