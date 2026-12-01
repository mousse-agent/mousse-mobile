use super::{AppError, Channel, Frame};
use crate::CallFailureKind;
use serde_json::{json, Value};
use std::fmt::Write;

const DEADLINE: u32 = 5000;
/// The desktop's words for a computer that removed it, as this phone says them.
pub(crate) const REMOVED: &str =
    "This computer removed this phone. Forget it here, then pair again to use it.";
const MAX_REPLY: usize = 32 * 1024 * 1024;

#[derive(Debug)]
pub(crate) enum RpcError {
    App(AppError),
    Gate(CallFailureKind),
    Refused {
        code: String,
        reason: Option<String>,
        message: Option<String>,
    },
}

impl From<AppError> for RpcError {
    fn from(error: AppError) -> Self {
        Self::App(error)
    }
}

impl RpcError {
    pub(super) fn protocol() -> Self {
        AppError::Protocol.into()
    }

    pub(super) fn kind(&self) -> CallFailureKind {
        use CallFailureKind::*;
        match self {
            Self::Gate(kind) => *kind,
            Self::App(AppError::Net(error)) => CallFailureKind::from_net(error),
            Self::App(AppError::Version) => UpdateNeeded,
            Self::App(AppError::Protocol) => DidNotAnswer,
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "bot_unavailable" => AccessDenied,
            Self::Refused { code, .. } => match code.as_str() {
                "forbidden" | "computer_forbidden" | "not_authorized" => AccessDenied,
                "rate_limited" | "busy" | "computer_busy" => Busy,
                "peer_offline" | "computer_offline" => Offline,
                "not_supported" | "unsupported_version" | "computer_outdated" => UpdateNeeded,
                "outcome_uncertain" | "computer_outcome_uncertain" => MayHaveHappened,
                _ => DidNotAnswer,
            },
        }
    }

    pub(super) fn message(&self) -> Option<&str> {
        match self {
            Self::Refused { message, .. } => message.as_deref().or_else(|| self.reason()),
            _ => self.reason(),
        }
    }

    pub(super) fn is_missing_terminal(&self) -> bool {
        matches!(self, Self::Refused { code, .. } if code == "pty_not_found")
    }

    pub(super) fn reason_code(&self) -> Option<&str> {
        match self {
            Self::Refused { reason, .. } => reason.as_deref(),
            _ => None,
        }
    }

    pub(super) fn workspace_message(&self) -> Option<&str> {
        match self {
            Self::Refused { code, message, .. }
                if matches!(
                    code.as_str(),
                    "binary_file"
                        | "file_unavailable"
                        | "file_too_large"
                        | "path_outside_folder"
                        | "folder_missing"
                        | "thread_has_no_folder"
                        | "terminal_not_allowed"
                        | "thread_not_found"
                        | "pty_not_found"
                ) =>
            {
                message.as_deref().filter(|text| text.len() <= 1024)
            }
            _ => None,
        }
    }

    pub(super) fn needs_snapshot(&self) -> bool {
        matches!(self, Self::Refused { code, .. } if code == "snapshot_required")
    }

    pub(super) fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "bots_off" => {
                Some("This computer doesn't let this device reach its bots.")
            }
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "bot_unavailable" => Some("This bot is gone."),
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "stage_too_large" => {
                Some("That file is larger than another device may send.")
            }
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "stage_full" => {
                Some("Too many files are on their way. Send again when these are sent.")
            }
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "stage_unavailable" => {
                Some("The computer could not keep that file. Try again shortly.")
            }
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "stage_not_found" => Some("That file is no longer held. Send it again."),
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "send_incomplete" => {
                Some("Not every file of that message has arrived. Send it again.")
            }
            Self::Refused {
                reason: Some(reason),
                ..
            } if reason == "stage_in_use" => {
                Some("Another message is using that file. Send it again.")
            }
            Self::Refused { code, .. } if code == "stream_unknown" => {
                Some("This thread is no longer available on this computer.")
            }
            Self::Refused { reason, .. } => match reason.as_deref() {
                Some("blocked") => Some("This computer blocked this device."),
                Some("setting_off") => Some("Sharing is turned off on this computer."),
                Some("not_connected") => Some("This computer hasn’t connected this device."),
                _ => None,
            },
            // Refused at the connection, not by an app call: the computer no longer
            // has this phone's pairing.
            Self::Gate(CallFailureKind::AccessDenied) => Some(REMOVED),
            Self::App(AppError::Net(error))
                if CallFailureKind::from_net(error) == CallFailureKind::AccessDenied =>
            {
                Some(REMOVED)
            }
            _ => None,
        }
    }
}

pub(super) fn request_id() -> Result<String, RpcError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| RpcError::protocol())?;
    let mut number = u128::from_be_bytes(bytes);
    let mut body = [b'0'; 26];
    let alphabet = b"0123456789abcdefghjkmnpqrstvwxyz";
    for digit in body.iter_mut().rev() {
        *digit = alphabet[(number & 31) as usize];
        number >>= 5;
    }
    Ok(format!("rpc_{}", std::str::from_utf8(&body).unwrap()))
}

pub(super) fn call_header(id: &str, method: &str, params: Value, deadline: u32) -> Value {
    json!({"t":"call","id":id,"method":method,"params":params,"deadline":deadline})
}

pub(super) fn refusal(error: &Value) -> RpcError {
    let Some(code) = error["code"].as_str() else {
        return RpcError::protocol();
    };
    RpcError::Refused {
        code: code.to_owned(),
        message: error["message"].as_str().map(str::to_owned),
        reason: error["reason"]
            .as_str()
            .or_else(|| error["details"]["reason"].as_str())
            .map(str::to_owned),
    }
}

pub(super) fn reply(frame: Frame) -> Result<Option<Value>, RpcError> {
    if !frame.parts.is_empty() {
        return Err(RpcError::protocol());
    }
    let header = frame.header;
    match header["t"].as_str() {
        Some("progress") => Ok(None),
        Some("error") => Err(refusal(&header["error"])),
        Some("result") => header
            .get("result")
            .cloned()
            .map(Some)
            .ok_or_else(RpcError::protocol),
        _ => Err(RpcError::protocol()),
    }
}

async fn call_on(
    lane: &str,
    connection: &mousse_net_io::Connection,
    method: &str,
    params: Value,
    idem: Option<&str>,
) -> Result<Value, RpcError> {
    let deadline = if matches!(method, "routed.pty.create" | "routed.pty.kill") {
        10_000
    } else {
        DEADLINE
    };
    let mut header = call_header(&request_id()?, method, params, deadline);
    if let Some(id) = idem {
        header["idem"] = json!(id);
    }
    exchange_on(lane, connection, header).await
}

pub(super) async fn exchange(
    connection: &mousse_net_io::Connection,
    header: Value,
) -> Result<Value, RpcError> {
    exchange_on("mousse.rpc", connection, header).await
}

pub(super) async fn exchange_on(
    lane: &str,
    connection: &mousse_net_io::Connection,
    header: Value,
) -> Result<Value, RpcError> {
    let trace_send = matches!(
        header["method"].as_str(),
        Some("routed.orchestrator.send" | "bots.chat.send")
    ) && super::send::tracing();
    let channel = Channel::open(connection, lane).await?;
    crate::perf::count_call();
    channel.send(header).await?;
    if trace_send {
        super::send::trace_event("call queued on live stream");
    }
    answer(channel).await
}

/// A call's stream on `lane`, open before anything is sent on it: a write can tell "never left" from "may have left".
pub(super) async fn open_lane(
    lane: &str,
    connection: &mousse_net_io::Connection,
) -> Result<Channel, RpcError> {
    Ok(Channel::open(connection, lane).await?)
}

/// Sends one call on a stream opened with [open_lane] and reads its answer.
pub(super) async fn exchange_in(channel: Channel, header: Value) -> Result<Value, RpcError> {
    crate::perf::count_call();
    channel.send(header).await?;
    answer(channel).await
}

async fn answer(mut channel: Channel) -> Result<Value, RpcError> {
    loop {
        if let Some(result) = reply(channel.read().await?)? {
            channel.finish();
            return Ok(result);
        }
    }
}

async fn call(
    connection: &mousse_net_io::Connection,
    method: &str,
    params: Value,
    idem: Option<&str>,
) -> Result<Value, RpcError> {
    call_on("mousse.rpc", connection, method, params, idem).await
}

pub(super) async fn bot(
    connection: &mousse_net_io::Connection,
    method: &str,
    params: Value,
) -> Result<Value, RpcError> {
    call_on("mousse.botrpc", connection, method, params, None).await
}

pub(super) async fn info(connection: &mousse_net_io::Connection) -> Result<Value, RpcError> {
    call(connection, "net.info", json!({}), None).await
}

/// What the computer lets this device do there now (`net.info` lists it as `access`).
pub(super) async fn access_mine(connection: &mousse_net_io::Connection) -> Result<Value, RpcError> {
    call(connection, "bridge.access.mine", json!({}), None).await
}

pub(super) fn unwrap_routed(value: Value) -> Result<Value, RpcError> {
    match value["ok"].as_bool() {
        Some(true) => value.get("result").cloned().ok_or_else(RpcError::protocol),
        Some(false) => Err(refusal(&value["error"])),
        None => Err(RpcError::protocol()),
    }
}

pub(super) async fn routed(
    connection: &mousse_net_io::Connection,
    method: &str,
    params: Value,
) -> Result<Value, RpcError> {
    routed_call(connection, method, params, None).await
}

pub(super) async fn routed_call(
    connection: &mousse_net_io::Connection,
    method: &str,
    params: Value,
    idem: Option<&str>,
) -> Result<Value, RpcError> {
    use base64ct::{Base64, Encoding};
    use sha2::{Digest, Sha256};

    let value = call(connection, method, params, idem).await?;
    let Some(paged) = value.get("paged").filter(|_| value["ok"] == true) else {
        return unwrap_routed(value);
    };
    let id = paged["id"].as_str().ok_or_else(RpcError::protocol)?;
    let bytes = paged["bytes"]
        .as_u64()
        .filter(|&n| n <= MAX_REPLY as u64)
        .ok_or_else(RpcError::protocol)? as usize;
    let pages = paged["pages"]
        .as_u64()
        .filter(|&n| n > 0 && n <= 2048)
        .ok_or_else(RpcError::protocol)?;
    let mut body = Vec::with_capacity(bytes);
    let load_page = |index| async move {
        if index >= pages {
            return Ok(Vec::new());
        }
        let page = unwrap_routed(
            call(
                connection,
                "routed.page",
                json!({ "id":id, "index":index }),
                None,
            )
            .await?,
        )?;
        if method == "routed.files.readAsset" && page["index"].as_u64() != Some(index) {
            return Err(RpcError::protocol());
        }
        Base64::decode_vec(page["data"].as_str().ok_or_else(RpcError::protocol)?)
            .map_err(|_| RpcError::protocol())
    };
    let mut append = |data: Vec<u8>| {
        if data.len() > bytes - body.len() {
            return Err(RpcError::protocol());
        }
        body.extend(data);
        Ok(())
    };
    // Keep a few page requests in flight: each is a round trip, and the owner serves
    // any page in any order. Append and check them in index order even if the owner
    // answers one early.
    for index in (0..pages).step_by(4) {
        let (a, b, c, d) = tokio::try_join!(
            load_page(index),
            load_page(index + 1),
            load_page(index + 2),
            load_page(index + 3)
        )?;
        for data in [a, b, c, d] {
            append(data)?;
        }
    }
    let digest = Sha256::digest(&body)
        .iter()
        .fold(String::new(), |mut out, byte| {
            write!(&mut out, "{byte:02x}").unwrap();
            out
        });
    if body.len() != bytes || paged["sha256"] != digest {
        return Err(RpcError::protocol());
    }
    unwrap_routed(serde_json::from_slice(&body).map_err(|_| RpcError::protocol())?)
}

pub(super) fn call_failure(kind: CallFailureKind) -> RpcError {
    RpcError::Gate(kind)
}
