//! Client for the app protocol on an authenticated Mousse Net stream.
#[path = "applet_document.rs"]
mod applet_document;
pub use applet_document::*;
#[path = "applets.rs"]
mod applets;
pub use applets::*;
#[path = "bot_cards.rs"]
mod bot_cards;
pub use bot_cards::*;
#[path = "show_cards.rs"]
mod show_cards;
pub use show_cards::*;
#[path = "bot_media.rs"]
mod bot_media;
pub use bot_media::*;
#[path = "bots.rs"]
mod bots;
pub use bots::*;
#[path = "bot_browser.rs"]
mod bot_browser;
pub use bot_browser::*;
#[path = "bot_panel.rs"]
mod bot_panel;
pub use bot_panel::*;
#[path = "bot_reactions.rs"]
mod bot_reactions;
pub use bot_reactions::*;
mod lists;
mod records;
#[path = "thread_media.rs"]
mod thread_media;
pub use thread_media::*;
#[path = "thread_peek.rs"]
mod thread_peek;
pub use thread_peek::*;
pub(crate) mod rpc;
#[path = "send.rs"]
mod send;
pub use send::*;
#[path = "workspace.rs"]
mod workspace;
pub use workspace::*;
#[path = "terminal.rs"]
mod terminal;
pub use terminal::*;
#[path = "notice.rs"]
mod notice;
pub use notice::*;
#[path = "thread.rs"]
mod thread;
#[path = "thread_actions.rs"]
mod thread_actions;
pub use lists::*;
use mousse_net_core::mux::PriorityClass;
use mousse_net_io::{Connection, NetError, StreamReader, StreamWriter};
use serde_json::{json, Value};
use std::sync::Arc;
pub use thread::*;
pub use thread_actions::*;
#[path = "thread_start.rs"]
mod thread_start;
pub use thread_start::*;
#[path = "home.rs"]
mod home;
pub use home::*;
#[path = "home_view.rs"]
mod home_view;
pub use home_view::*;
#[path = "home_cache.rs"]
pub(crate) mod home_cache;
#[path = "suggestions.rs"]
mod suggestions;
#[path = "usage.rs"]
mod usage;
pub use suggestions::*;
use tokio::sync::OnceCell;
pub use usage::*;

pub(crate) struct AppConnection {
    pub transport: Arc<Connection>,
    info: OnceCell<Value>,
    _hello: Hello,
    /// App calls running on this connection now.
    calls: tokio::sync::watch::Sender<usize>,
}

/// One app call running on a connection, until dropped.
pub(crate) struct Busy(Arc<AppConnection>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0
            .calls
            .send_modify(|calls| *calls = calls.saturating_sub(1));
    }
}

impl AppConnection {
    pub fn new(transport: Connection, hello: Hello) -> Self {
        Self {
            transport: Arc::new(transport),
            info: OnceCell::new(),
            _hello: hello,
            calls: tokio::sync::watch::channel(0).0,
        }
    }

    /// Count a call on `connection` until the guard drops.
    pub(crate) fn busy(connection: &Arc<Self>) -> Busy {
        connection.calls.send_modify(|calls| *calls += 1);
        Busy(connection.clone())
    }

    /// Wait until no call runs on this connection, for at most `within`.
    pub(crate) async fn idle(&self, within: std::time::Duration) {
        let mut calls = self.calls.subscribe();
        let _ = tokio::time::timeout(within, calls.wait_for(|calls| *calls == 0)).await;
    }

    pub(crate) async fn info(&self) -> Result<&Value, rpc::RpcError> {
        self.info
            .get_or_try_init(|| rpc::info(&self.transport))
            .await
    }
}

const MAX_FRAME: usize = 65_536;
const PREFIX: usize = 4;

#[derive(Debug)]
pub(crate) enum AppError {
    Net(NetError),
    Protocol,
    Version,
}

impl From<NetError> for AppError {
    fn from(error: NetError) -> Self {
        Self::Net(error)
    }
}

#[derive(Debug)]
struct Frame {
    header: Value,
    parts: Vec<Vec<u8>>,
}

impl Frame {
    fn lengths(header: &Value) -> Result<Vec<usize>, AppError> {
        if !header.is_object() || !header["t"].is_string() {
            return Err(AppError::Protocol);
        }
        let Some(parts) = header.get("parts") else {
            return Ok(Vec::new());
        };
        parts
            .as_array()
            .ok_or(AppError::Protocol)?
            .iter()
            .map(|item| {
                item.as_u64()
                    .filter(|&size| size <= MAX_FRAME as u64)
                    .map(|size| size as usize)
                    .ok_or(AppError::Protocol)
            })
            .collect()
    }

    fn decode(input: &[u8]) -> Result<Option<(Self, usize)>, AppError> {
        let Some(prefix) = input.get(..PREFIX) else {
            return Ok(None);
        };
        let header_len = u32::from_be_bytes(prefix.try_into().unwrap()) as usize;
        if header_len > MAX_FRAME - PREFIX {
            return Err(AppError::Protocol);
        }
        let header_end = PREFIX + header_len;
        let Some(bytes) = input.get(PREFIX..header_end) else {
            return Ok(None);
        };
        let header = serde_json::from_slice(bytes).map_err(|_| AppError::Protocol)?;
        let lengths = Self::lengths(&header)?;
        let total = lengths.iter().try_fold(header_end, |offset, length| {
            let end = offset + length;
            (end <= MAX_FRAME).then_some(end).ok_or(AppError::Protocol)
        })?;
        if input.len() < total {
            return Ok(None);
        }
        let mut offset = header_end;
        let parts = lengths
            .into_iter()
            .map(|length| {
                let start = offset;
                offset += length;
                input[start..offset].to_vec()
            })
            .collect();
        Ok(Some((Self { header, parts }, total)))
    }

    fn encode_json(header: &Value) -> Result<Vec<u8>, AppError> {
        if !Self::lengths(header)?.is_empty() {
            return Err(AppError::Protocol);
        }
        let bytes = serde_json::to_vec(header).map_err(|_| AppError::Protocol)?;
        if bytes.len() > MAX_FRAME - PREFIX {
            return Err(AppError::Protocol);
        }
        let mut frame = (bytes.len() as u32).to_be_bytes().to_vec();
        frame.extend(bytes);
        Ok(frame)
    }
}

struct Channel {
    reader: StreamReader,
    writer: StreamWriter,
    pending: Vec<u8>,
    finished: bool,
}

impl Channel {
    async fn open(connection: &Connection, label: &str) -> Result<Self, AppError> {
        Self::open_at(connection, label, PriorityClass::Interactive).await
    }

    async fn open_at(
        connection: &Connection,
        label: &str,
        priority: PriorityClass,
    ) -> Result<Self, AppError> {
        let (reader, writer) = connection.open_stream(priority, label).await?.split();
        Ok(Self {
            reader,
            writer,
            pending: Vec::new(),
            finished: false,
        })
    }

    fn finish(&mut self) {
        self.writer.finish();
        self.finished = true;
    }

    async fn send(&self, header: Value) -> Result<(), AppError> {
        let frame = Frame::encode_json(&header)?;
        crate::perf::count_out(frame.len());
        self.writer.write(&frame).await?;
        Ok(())
    }

    async fn send_part(&self, part: &[u8]) -> Result<(), AppError> {
        let header = serde_json::to_vec(&json!({"t":"bytes","parts":[part.len()]}))
            .map_err(|_| AppError::Protocol)?;
        if PREFIX + header.len() + part.len() > MAX_FRAME {
            return Err(AppError::Protocol);
        }
        let mut frame = (header.len() as u32).to_be_bytes().to_vec();
        frame.extend(header);
        frame.extend(part);
        crate::perf::count_out(frame.len());
        self.writer.write(&frame).await?;
        Ok(())
    }

    async fn read(&mut self) -> Result<Frame, AppError> {
        loop {
            if let Some((frame, used)) = Frame::decode(&self.pending)? {
                self.pending.drain(..used);
                return Ok(frame);
            }
            let chunk = self.reader.read().await?.ok_or(AppError::Protocol)?;
            crate::perf::count_in(chunk.len());
            self.pending.extend(chunk);
        }
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        if !self.finished {
            self.writer.reset(mousse_net_core::ErrorCode::Cancelled);
        }
    }
}

fn hello_request(name: &str) -> Value {
    json!({"t":"hello", "proto":1, "name":name, "features":["one-way"], "deviceKind":"phone"})
}

pub(crate) struct Hello {
    pub _features: Vec<String>,
    pub _role: Option<String>,
}

fn parse_hello(frame: Frame) -> Result<Hello, AppError> {
    let header = frame.header;
    if header["t"] != "hello" || !frame.parts.is_empty() {
        return Err(AppError::Protocol);
    }
    match header["proto"].as_u64() {
        Some(1) => {}
        Some(_) => return Err(AppError::Version),
        None => return Err(AppError::Protocol),
    }
    let features = header["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let role = header["role"].as_str().map(str::to_owned);
    Ok(Hello {
        _features: features,
        _role: role,
    })
}

pub(crate) async fn hello(connection: &Connection, name: &str) -> Result<Hello, AppError> {
    let mut channel = Channel::open(connection, "mousse.hello").await?;
    channel.send(hello_request(name)).await?;
    let reply = parse_hello(channel.read().await?)?;
    channel.finish();
    Ok(reply)
}

#[cfg(test)]
mod tests;
