use super::thread::read;
use crate::MobileSessions;
use base64ct::{Base64, Encoding};
use serde_json::{json, Value};
use std::sync::Arc;

const IMAGE_LIMIT: usize = 16 * 1024 * 1024;
const PIECE: usize = 24 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileMedia {
    pub name: String,
    pub index: Option<u32>,
    pub source: Option<String>,
}

#[derive(uniffi::Record)]
pub struct MobileImage {
    pub bytes: Vec<u8>,
    pub reason: Option<String>,
}

pub(super) fn media(value: &Value, text: &str) -> Vec<MobileMedia> {
    let images = value["images"]
        .as_array()
        .into_iter()
        .flatten()
        .take(16)
        .enumerate()
        .map(|(index, image)| MobileMedia {
            name: image["name"]
                .as_str()
                .unwrap_or("Picture")
                .chars()
                .take(256)
                .collect(),
            index: Some(index as u32),
            source: None,
        });
    let files = value["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .take(16)
        .filter_map(|file| {
            Some(MobileMedia {
                name: file["name"].as_str()?.chars().take(256).collect(),
                index: None,
                source: None,
            })
        });
    let mut result: Vec<_> = images.chain(files).collect();
    for line in text
        .get(..text.floor_char_boundary(text.len().min(16 * 1024)))
        .unwrap_or_default()
        .lines()
    {
        if result.len() >= 32 {
            break;
        }
        if value["role"] == "user" {
            if let Some(list) = line
                .trim()
                .strip_prefix("[Attached files: ")
                .and_then(|s| s.strip_suffix(']'))
            {
                result.extend(list.split(", ").take(32 - result.len()).map(|entry| {
                    MobileMedia {
                        name: entry
                            .split(" (")
                            .next()
                            .unwrap_or(entry)
                            .chars()
                            .take(256)
                            .collect(),
                        index: None,
                        source: None,
                    }
                }));
            }
        } else if value["role"] == "assistant" {
            for reference in line.split("![").skip(1).take(32 - result.len()) {
                if let Some((alt, source)) = reference
                    .split_once("](")
                    .and_then(|(alt, tail)| tail.rsplit_once(')').map(|(src, _)| (alt, src)))
                {
                    if source.len() <= 1024
                        && !source.starts_with("https:")
                        && !source.starts_with("http:")
                    {
                        result.push(MobileMedia {
                            name: alt.chars().take(256).collect(),
                            index: None,
                            source: Some(source.trim_matches(['<', '>']).to_owned()),
                        });
                    }
                }
            }
        }
    }
    result
}

#[derive(uniffi::Object)]
pub struct MobileThreadMedia {
    sessions: Arc<MobileSessions>,
    computer: String,
    thread: String,
}

#[uniffi::export]
impl MobileThreadMedia {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>, computer: String, thread: String) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            computer,
            thread,
        })
    }

    pub async fn image(self: Arc<Self>, message: String, item: MobileMedia) -> MobileImage {
        let result = match crate::pairing::runtime() {
            Ok(runtime) => runtime
                .spawn(async move { self.read_image(&message, item).await })
                .await
                .unwrap_or(Err("Can’t be read")),
            Err(_) => Err("Can’t be read"),
        };
        match result {
            Ok(bytes) => MobileImage {
                bytes,
                reason: None,
            },
            Err(reason) => MobileImage {
                bytes: Vec::new(),
                reason: Some(reason.into()),
            },
        }
    }

    pub async fn full_text(
        self: Arc<Self>,
        message: String,
        previous: Option<String>,
        next: Option<String>,
    ) -> Option<String> {
        crate::pairing::runtime()
            .ok()?
            .spawn(async move { self.read_full_text(message, previous, next).await })
            .await
            .ok()?
    }
}

impl MobileThreadMedia {
    async fn read_full_text(
        &self,
        message: String,
        previous: Option<String>,
        next: Option<String>,
    ) -> Option<String> {
        let mut params = json!({"threadId":self.thread,"limit":1});
        let method = if let Some(next) = next {
            params["before"] = next.into();
            "routed.thread.messages"
        } else if let Some(previous) = previous {
            params["after"] = previous.into();
            "routed.thread.messages"
        } else {
            params = json!({"threadId":self.thread,"transcript":true});
            "routed.thread.snapshot"
        };
        let result = read(&self.sessions, &self.computer, method, params)
            .await
            .ok()?;
        let row = result["messages"]
            .as_array()?
            .iter()
            .find(|row| row["id"] == message)?;
        let text = row["thinking"]["content"]
            .as_str()
            .or_else(|| row["content"].as_str())?;
        // An agent's message shows its words without Mousse's header, here as in the transcript.
        if row["role"] == "user" {
            if let Some(words) = super::notice::read(row, text).text {
                return Some(words);
            }
        }
        Some(text.to_owned())
    }

    async fn read_image(&self, message: &str, item: MobileMedia) -> Result<Vec<u8>, &'static str> {
        static DOWNLOADS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
        let _download = DOWNLOADS.acquire().await.map_err(|_| "Can’t be read")?;
        if let Some(index) = item.index {
            let reply = read(
                &self.sessions,
                &self.computer,
                "routed.thread.messageImage",
                json!({"threadId":self.thread,"messageId":message,"index":index}),
            )
            .await
            .map_err(picture_error)?;
            let data = reply["data"].as_str().ok_or("Can't be read")?;
            return decode_picture(data, IMAGE_LIMIT);
        }
        let source = item.source.ok_or("Open this on the computer.")?;
        let mut bytes = Vec::new();
        let mut identity = None;
        loop {
            let reply = read(&self.sessions, &self.computer, "routed.thread.replyImage",
                json!({"threadId":self.thread,"messageId":message,"src":source,"offset":bytes.len(),"length":PIECE})).await.map_err(picture_error)?;
            let size = reply["size"].as_u64().ok_or("Can't be read")?;
            if size > IMAGE_LIMIT as u64 {
                return Err("Too large to show");
            }
            let stamp = (size, reply["mtimeMs"].clone());
            if reply["offset"] != bytes.len()
                || identity.as_ref().is_some_and(|previous| previous != &stamp)
            {
                return Err("Can't be read");
            }
            identity = Some(stamp);
            let data = reply["data"].as_str().ok_or("Can't be read")?;
            let chunk = decode_picture(data, PIECE)?;
            if chunk.is_empty() || bytes.len() + chunk.len() > size as usize {
                return Err("Can't be read");
            }
            bytes.extend(chunk);
            if bytes.len() == size as usize {
                return Ok(bytes);
            }
        }
    }
}

fn decode_picture(data: &str, max: usize) -> Result<Vec<u8>, &'static str> {
    let data = if data.starts_with("data:") {
        data.split_once(",").ok_or("Can't be read")?.1
    } else {
        data
    };
    if data.len() > max.div_ceil(3) * 4 {
        return Err("Too large to show");
    }
    let bytes = Base64::decode_vec(data).map_err(|_| "Can't be read")?;
    if bytes.len() > max {
        return Err("Too large to show");
    }
    Ok(bytes)
}

fn picture_error(error: super::rpc::RpcError) -> &'static str {
    use crate::CallFailureKind::*;
    if let super::rpc::RpcError::Refused { code, reason, .. } = &error {
        match code.as_str() {
            "image_not_found" | "not_found" | "file_not_found" | "file_unavailable"
            | "thread_not_found" => return "File not found",
            "image_too_large" | "too_large" => return "Too large to show",
            "not_an_image" => return "Not a picture",
            "path_outside_root" => return "Outside the allowed folder",
            "conflict" if reason.as_deref() != Some("linked") => return "Not a picture",
            _ => {}
        }
    }
    match error.kind() {
        Connecting => "Connecting",
        Offline => "Computer offline",
        Busy => "Computer busy",
        AccessDenied => "Access denied",
        UpdateNeeded => "Update needed",
        DidNotAnswer | MayHaveHappened => "Can't be read",
    }
}
