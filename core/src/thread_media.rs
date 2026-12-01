use super::thread::read;
use crate::{media_cache, CallFailureKind, MobileSessions};
use base64ct::{Base64, Encoding};
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) const IMAGE_LIMIT: usize = 16 * 1024 * 1024;
const PIECE: usize = 24 * 1024;
pub(super) const MAX_MEDIA: usize = 32;

/// What a picture or file in a message is, and so how the phone shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum MobileMediaKind {
    /// A picture shown in the message, read from the computer (or, with `note`, one the phone can't read).
    Picture,
    /// A file shown as a chip with its name and type; saved from the computer when it has a `path`.
    File,
    /// A web picture, never loaded by itself (that would tell its server who read the chat): opens in the browser.
    Link,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileMedia {
    pub kind: MobileMediaKind,
    pub name: String,
    /// A thread message's own picture, by its place among the message's pictures (`thread.messageImage`).
    pub index: Option<u32>,
    /// A picture a thread reply shows by its path (`thread.replyImage`), or a `data:` picture.
    pub source: Option<String>,
    /// A file of a bot's chat, by its place in the bot's files folder (`bots.chat.file`).
    pub path: Option<String>,
    /// A web picture's address (`Link`).
    pub url: Option<String>,
    pub mime: Option<String>,
    pub size: Option<u64>,
    /// Why the phone can't read it, when it can't: shown with its name instead of the picture or a Save button.
    pub note: Option<String>,
}

pub(super) const ON_COMPUTER: &str = "Open it on your computer";

impl MobileMedia {
    pub(super) fn new(kind: MobileMediaKind, name: &str) -> Self {
        Self {
            kind,
            name: name.chars().take(256).collect(),
            index: None,
            source: None,
            path: None,
            url: None,
            mime: None,
            size: None,
            note: None,
        }
    }

    pub(super) fn noted(mut self, note: &str) -> Self {
        self.note = Some(note.into());
        self
    }
}

#[derive(uniffi::Record)]
pub struct MobileImage {
    pub bytes: Vec<u8>,
    pub reason: Option<String>,
}

/// A file's size and type as its computer says them, or why it can't be read.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MobileFileInfo {
    pub size: u64,
    pub mime: String,
    pub reason: Option<String>,
}

impl MobileFileInfo {
    pub(super) fn failed(reason: &str) -> Self {
        Self {
            size: 0,
            mime: String::new(),
            reason: Some(reason.into()),
        }
    }
}

/// A Markdown image, as desktop reads one (`![alt](src)`, `![alt](<src> "title")`): its alt text and source. Fenced
/// code is skipped.
pub(super) fn markdown_images(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let text = text
        .get(..text.floor_char_boundary(text.len().min(24 * 1024)))
        .unwrap_or_default();
    for line in text.lines() {
        let trimmed = line.trim_start_matches(' ');
        let marker = (line.len() - trimmed.len() <= 3)
            .then(|| {
                let first = trimmed.chars().next()?;
                let width = trimmed.chars().take_while(|ch| *ch == first).count();
                (matches!(first, '`' | '~') && width >= 3).then_some((first, width))
            })
            .flatten();
        if let Some((ch, width)) = fence {
            if marker.is_some_and(|(mark, size)| {
                mark == ch && size >= width && trimmed[size..].trim().is_empty()
            }) {
                fence = None;
            }
            continue;
        }
        if marker.is_some() {
            fence = marker;
            continue;
        }
        let mut rest = line;
        while let Some(start) = rest.find("![") {
            rest = &rest[start + 2..];
            let Some(close) = rest.find(']') else { break };
            let alt = &rest[..close];
            if alt.contains('[') {
                continue;
            }
            let Some(tail) = rest[close + 1..].strip_prefix('(') else {
                continue;
            };
            let tail = tail.trim_start();
            let (source, after) = if let Some(inner) = tail.strip_prefix('<') {
                let Some(end) = inner.find('>') else { continue };
                (&inner[..end], &inner[end + 1..])
            } else {
                let end = tail
                    .find(|ch: char| ch == ')' || ch.is_whitespace())
                    .unwrap_or(tail.len());
                (&tail[..end], &tail[end..])
            };
            let after = after.trim_start();
            let after = match after.strip_prefix('"') {
                Some(title) => match title.find('"') {
                    Some(end) => title[end + 1..].trim_start(),
                    None => continue,
                },
                None => after,
            };
            let Some(after) = after.strip_prefix(')') else {
                continue;
            };
            if !source.is_empty() && source.len() <= 4096 {
                found.push((alt.trim().to_owned(), source.trim().to_owned()));
            }
            rest = after;
            if found.len() >= MAX_MEDIA {
                return found;
            }
        }
    }
    found
}

/// What a Markdown image's source is.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// A `data:` picture of a raster type.
    Data(String),
    /// A web address (`http:` or `https:`).
    Web(String),
    /// A full path of a picture on the computer.
    Path(String),
    Other,
}

const PICTURE_NAMES: [&str; 5] = [".png", ".jpg", ".jpeg", ".gif", ".webp"];

pub(super) fn is_picture_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    PICTURE_NAMES.iter().any(|ext| lower.ends_with(ext))
}

fn percent_decoded(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = value.get(at + 1..at + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// As desktop's `botImageSource` and `localImagePath` read a source.
pub(super) fn source_of(src: &str) -> Source {
    let value = src.trim();
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("data:") {
        let raster = ["png", "jpeg", "jpg", "gif", "webp"]
            .iter()
            .any(|kind| lower.starts_with(&format!("data:image/{kind};base64,")));
        return if raster {
            Source::Data(value.into())
        } else {
            Source::Other
        };
    }
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Source::Web(value.into());
    }
    let path = if lower.starts_with("file:") {
        let rest = &value[5..];
        let Some(rest) = rest.strip_prefix("//") else {
            return Source::Other;
        };
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
            return Source::Other;
        }
        let Some(path) = percent_decoded(path) else {
            return Source::Other;
        };
        let drive = path.as_bytes();
        if drive.len() > 3
            && drive[0] == b'/'
            && drive[1].is_ascii_alphabetic()
            && drive[2] == b':'
            && matches!(drive[3], b'/' | b'\\')
        {
            path[1..].to_owned()
        } else {
            path
        }
    } else {
        match percent_decoded(value) {
            Some(path) => path,
            None => value.to_owned(),
        }
    };
    let bytes = path.as_bytes();
    let drive = bytes.len() > 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    if path.contains('\0')
        || path.starts_with("//")
        || path.starts_with("\\\\")
        || path.starts_with("/\\")
        || path.starts_with("\\/")
        || !(drive || path.starts_with('/'))
        || !is_picture_name(&path)
    {
        return Source::Other;
    }
    Source::Path(path)
}

/// The last part of a path, for a label.
pub(super) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(path)
}

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.rsplit('@').next().unwrap_or(host)
}

/// A web picture as a link.
pub(super) fn web_link(alt: &str, url: &str) -> MobileMedia {
    let mut item = MobileMedia::new(
        MobileMediaKind::Link,
        if alt.is_empty() { host_of(url) } else { alt },
    );
    item.url = Some(url.chars().take(2048).collect());
    item
}

/// "12.5 KB" as desktop's attached-files line writes a size.
fn parse_size(text: &str) -> Option<u64> {
    let (number, unit) = text.trim().split_once(' ')?;
    let number: f64 = number.parse().ok()?;
    let scale = match unit {
        "B" | "bytes" => 1.0,
        "KB" => 1024.0,
        "MB" => 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    (number.is_finite() && number >= 0.0).then(|| (number * scale).round() as u64)
}

pub(super) fn media(value: &Value, text: &str) -> Vec<MobileMedia> {
    let images = value["images"]
        .as_array()
        .into_iter()
        .flatten()
        .take(16)
        .enumerate()
        .map(|(index, image)| {
            let mut item = MobileMedia::new(
                MobileMediaKind::Picture,
                image["name"].as_str().unwrap_or("Picture"),
            );
            item.index = Some(index as u32);
            item.mime = image["mimeType"]
                .as_str()
                .map(|mime| mime.chars().take(128).collect());
            item
        });
    let files = value["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .take(16)
        .filter_map(|file| {
            let mut item = MobileMedia::new(MobileMediaKind::File, file["name"].as_str()?);
            item.size = file["size"].as_u64();
            item.mime = file["mimeType"]
                .as_str()
                .or_else(|| file["mime"].as_str())
                .map(|mime| mime.chars().take(128).collect());
            Some(item.noted(ON_COMPUTER))
        });
    let mut result: Vec<_> = images.chain(files).collect();
    if value["role"] == "user" {
        for line in text
            .get(..text.floor_char_boundary(text.len().min(16 * 1024)))
            .unwrap_or_default()
            .lines()
        {
            if let Some(list) = line
                .trim()
                .strip_prefix("[Attached files: ")
                .and_then(|s| s.strip_suffix(']'))
            {
                for entry in list.split(", ") {
                    if result.len() >= MAX_MEDIA {
                        break;
                    }
                    let (name, size) = match entry.rsplit_once(" (") {
                        Some((name, size)) => (name, size.strip_suffix(')').and_then(parse_size)),
                        None => (entry, None),
                    };
                    let mut item = MobileMedia::new(MobileMediaKind::File, name);
                    item.size = size;
                    result.push(item.noted(ON_COMPUTER));
                }
            }
        }
    } else if value["role"] == "assistant" {
        for (alt, source) in markdown_images(text) {
            if result.len() >= MAX_MEDIA {
                break;
            }
            match source_of(&source) {
                Source::Web(url) => result.push(web_link(&alt, &url)),
                Source::Other if !source.contains(':') && is_picture_name(&source) => {
                    // A relative path: desktop reads only full paths a reply shows.
                    let label = if alt.is_empty() {
                        file_name(&source)
                    } else {
                        &alt
                    };
                    result
                        .push(MobileMedia::new(MobileMediaKind::Picture, label).noted(ON_COMPUTER));
                }
                Source::Other => {}
                Source::Data(_) | Source::Path(_) => {
                    let label = if alt.is_empty() {
                        file_name(&source).to_owned()
                    } else {
                        alt
                    };
                    let mut item = MobileMedia::new(MobileMediaKind::Picture, &label);
                    if source.len() <= 1024 || source.starts_with("data:") {
                        item.source = Some(source);
                        result.push(item);
                    }
                }
            }
        }
    }
    result.truncate(MAX_MEDIA);
    result
}

pub(super) static DOWNLOADS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// The first bytes of a PNG, JPEG, GIF or WebP.
pub(super) fn is_picture(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

/// Whether a failure means the computer can't be asked now, so a kept copy should show.
pub(super) fn away(reason: &str) -> bool {
    matches!(
        reason,
        "Connecting" | "Computer offline" | "Computer busy" | "Can't be read"
    )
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
        image_result(result)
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

pub(super) fn image_result(result: Result<Vec<u8>, &'static str>) -> MobileImage {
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
        if item.note.is_some() {
            return Err("Open this on the computer.");
        }
        if let Some(data) = item.source.as_deref().filter(|s| s.starts_with("data:")) {
            let bytes = decode_picture(data, IMAGE_LIMIT)?;
            return if is_picture(&bytes) {
                Ok(bytes)
            } else {
                Err("Not a picture")
            };
        }
        let cache = media_cache::shared();
        if let Some(index) = item.index {
            // A message's own picture never changes.
            let key = media_cache::key(&[
                &self.computer,
                &self.thread,
                message,
                "image",
                &index.to_string(),
            ]);
            if let Some((_, bytes)) = cache.and_then(|cache| cache.get(&key)) {
                return Ok(bytes);
            }
            let _download = DOWNLOADS.acquire().await.map_err(|_| "Can’t be read")?;
            let reply = read(
                &self.sessions,
                &self.computer,
                "routed.thread.messageImage",
                json!({"threadId":self.thread,"messageId":message,"index":index}),
            )
            .await
            .map_err(picture_error)?;
            let data = reply["data"].as_str().ok_or("Can't be read")?;
            let bytes = decode_picture(data, IMAGE_LIMIT)?;
            if let Some(cache) = cache {
                cache.put(&key, "", &bytes);
            }
            return Ok(bytes);
        }
        let source = item.source.ok_or("Open this on the computer.")?;
        let key = media_cache::key(&[&self.computer, &self.thread, message, "reply", &source]);
        let kept = cache.and_then(|cache| cache.get(&key));
        let _download = DOWNLOADS.acquire().await.map_err(|_| "Can’t be read")?;
        let mut bytes = Vec::new();
        let mut identity = None;
        loop {
            let reply = match read(&self.sessions, &self.computer, "routed.thread.replyImage",
                json!({"threadId":self.thread,"messageId":message,"src":source,"offset":bytes.len(),"length":PIECE})).await {
                Ok(reply) => reply,
                Err(error) => {
                    let reason = picture_error(error);
                    return match kept {
                        Some((_, bytes)) if away(reason) => Ok(bytes),
                        _ => Err(reason),
                    };
                }
            };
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
            if bytes.is_empty() {
                let written = format!("{}|{}", stamp.0, stamp.1);
                if let Some((_, copy)) = kept.as_ref().filter(|(kept, copy)| {
                    *kept == written && copy.len() as u64 == size && !stamp.1.is_null()
                }) {
                    return Ok(copy.clone());
                }
            }
            identity = Some(stamp);
            let data = reply["data"].as_str().ok_or("Can't be read")?;
            let chunk = decode_picture(data, PIECE)?;
            if chunk.is_empty() || bytes.len() + chunk.len() > size as usize {
                return Err("Can't be read");
            }
            bytes.extend(chunk);
            if bytes.len() == size as usize {
                if let (Some(cache), Some((size, time))) = (cache, identity) {
                    cache.put(&key, &format!("{size}|{time}"), &bytes);
                }
                return Ok(bytes);
            }
        }
    }
}

pub(super) fn decode_picture(data: &str, max: usize) -> Result<Vec<u8>, &'static str> {
    let data = if data.starts_with("data:") {
        data.split_once(",").ok_or("Can't be read")?.1
    } else {
        data
    };
    if data.len() > max.div_ceil(3) * 4 + 4 {
        return Err("Too large to show");
    }
    let data: String = data.chars().filter(|ch| !ch.is_whitespace()).collect();
    let bytes = Base64::decode_vec(&data).map_err(|_| "Can't be read")?;
    if bytes.len() > max {
        return Err("Too large to show");
    }
    Ok(bytes)
}

pub(super) fn picture_error(error: super::rpc::RpcError) -> &'static str {
    use CallFailureKind::*;
    if let super::rpc::RpcError::Refused { code, reason, .. } = &error {
        match code.as_str() {
            "image_not_found" | "not_found" | "file_not_found" | "file_unavailable"
            | "thread_not_found" | "stream_unknown" => return "File not found",
            "image_too_large" | "too_large" => return "Too large to show",
            "not_an_image" => return "Not a picture",
            "path_outside_root" => return "Outside the allowed folder",
            "conflict" if reason.as_deref() == Some("svg") => {
                return "SVG files don’t open on a phone"
            }
            "conflict" if reason.as_deref() != Some("linked") => return "Not a picture",
            "conflict" => return "Open it on your computer",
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

#[cfg(test)]
#[path = "thread_media_tests.rs"]
mod tests;
