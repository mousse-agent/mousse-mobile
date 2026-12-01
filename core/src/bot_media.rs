//! The pictures and files of a bot's chat, as desktop shows them to another device (`RemoteBots.ts`,
//! `botReplyImages.ts`): a file the owner sent or a tool saved is in the bot's files folder and comes as its place
//! there; a picture the bot names in its words by a full path on its computer shows when that path is inside its files
//! folder. Both are read a page at a time with `bots.chat.file`, which reads only inside that folder.

use super::{
    rpc,
    thread_media::{
        away, decode_picture, file_name, image_result, is_picture, is_picture_name,
        markdown_images, picture_error, source_of, web_link, MobileFileInfo, MobileImage,
        MobileMedia, MobileMediaKind, Source, DOWNLOADS, IMAGE_LIMIT, MAX_MEDIA, ON_COMPUTER,
    },
};
use crate::{media_cache, pairing::runtime, MobileSessions};
use base64ct::{Base64, Encoding};
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};

/// The largest file read from a bot's files folder (desktop's `REMOTE_BOT_FILE_BYTES`).
const FILE_LIMIT: u64 = 25 * 1024 * 1024;
/// One page of `bots.chat.file` (desktop's `REMOTE_BOT_FILE_PAGE_BYTES`).
const PAGE: usize = 40 * 1024;
/// What the phone says about a picture outside the bot's files folder, which its computer doesn't send.
pub(super) const OUTSIDE: &str = "Not in the bot’s files folder · open it on your computer";

/// A bot's own id on its computer, as its files folder is named (`bot-8f8fe6503ab3`).
fn is_bot_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=64).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

/// A file's place inside a bot's files folder as another device names it (desktop's `isBotFileRef`).
pub(super) fn is_bot_file_ref(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 1024
        && !value
            .chars()
            .any(|ch| ch.is_control() || ch == '\\' || ch == ':')
        && !value.starts_with('/')
        && !value.starts_with('~')
        && value.split('/').all(|part| {
            !part.is_empty() && part != "." && part != ".." && !part.ends_with(['.', ' '])
        })
}

/// The place of `path` (a full path on the bot's computer) in the files folder of `bot`, as desktop's `botFileRef`
/// works it out: what follows the first `/bots/files/<bot id>/` in the path, when that bot is this one.
pub(super) fn bot_file_ref(path: &str, bot: &str) -> Option<String> {
    let own = bot.split_once(':').map_or(bot, |(_, id)| id);
    let slashed = path.replace('\\', "/");
    const MARK: &str = "/bots/files/";
    let mut from = 0;
    while let Some(found) = slashed[from..].find(MARK) {
        let start = from + found + MARK.len();
        let end = start + slashed[start..].find('/')?;
        let id = &slashed[start..end];
        if !id.is_empty() {
            if !is_bot_id(id) {
                from = end + 1;
                continue;
            }
            if id != own {
                return None;
            }
            let place = &slashed[end + 1..];
            return is_bot_file_ref(place).then(|| place.to_owned());
        }
        from = end;
    }
    None
}

/// The pictures and files a bot chat message shows: the owner's attachments first, then pictures in their words; a
/// bot's pictures in its words first, then the files it sent (desktop's `botChatImages` order). Each file once.
pub(super) fn bot_media(value: &Value, text: &str, bot: &str) -> Vec<MobileMedia> {
    let mut words = Vec::new();
    for (alt, src) in markdown_images(text) {
        match source_of(&src) {
            Source::Web(url) => words.push(web_link(&alt, &url)),
            Source::Data(data) => {
                let mut item = MobileMedia::new(
                    MobileMediaKind::Picture,
                    if alt.is_empty() { "Picture" } else { &alt },
                );
                item.source = Some(data);
                words.push(item);
            }
            Source::Path(path) => {
                let label = if alt.is_empty() {
                    file_name(&path)
                } else {
                    &alt
                };
                let mut item = MobileMedia::new(MobileMediaKind::Picture, label);
                match bot_file_ref(&path, bot) {
                    Some(place) => item.path = Some(place),
                    None => item.note = Some(OUTSIDE.into()),
                }
                words.push(item);
            }
            Source::Other => {}
        }
    }
    let mut files = Vec::new();
    for file in value["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_MEDIA)
    {
        let Some(name) = file["name"].as_str() else {
            continue;
        };
        let picture = file["image"] == true;
        let mut item = MobileMedia::new(
            if picture {
                MobileMediaKind::Picture
            } else {
                MobileMediaKind::File
            },
            name,
        );
        item.mime = file["mime"]
            .as_str()
            .map(|mime| mime.chars().take(128).collect());
        match file["path"].as_str().filter(|place| is_bot_file_ref(place)) {
            Some(place) => item.path = Some(place.into()),
            None => item.note = Some(ON_COMPUTER.into()),
        }
        files.push(item);
    }
    // A gallery's pictures come as files too; one that didn't fit among them still shows.
    for card in value["cards"].as_array().into_iter().flatten() {
        if card["type"] != "gallery" {
            continue;
        }
        for file in card["files"].as_array().into_iter().flatten() {
            let (Some(name), Some(place)) = (file["name"].as_str(), file["path"].as_str()) else {
                continue;
            };
            if is_bot_file_ref(place) && is_picture_name(name) {
                let mut item = MobileMedia::new(MobileMediaKind::Picture, name);
                item.path = Some(place.into());
                files.push(item);
            }
        }
    }
    let (first, second) = if value["author"] == "owner" {
        (files, words)
    } else {
        (words, files)
    };
    let mut result: Vec<MobileMedia> = Vec::new();
    for item in first.into_iter().chain(second) {
        if result.len() >= MAX_MEDIA {
            break;
        }
        let shown = item.path.is_some() && result.iter().any(|known| known.path == item.path);
        if !shown {
            result.push(item);
        }
    }
    result
}

/// Whether every card of a message is a gallery, whose pictures the phone shows as the message's files.
pub(super) fn only_galleries(value: &Value) -> bool {
    value["cards"]
        .as_array()
        .is_some_and(|cards| cards.iter().all(|card| card["type"] == "gallery"))
}

/// Reads the pictures and files of one bot's chat from its computer, keeping copies in the phone's media cache.
#[derive(uniffi::Object)]
pub struct MobileBotMedia {
    sessions: Arc<MobileSessions>,
    computer: String,
    bot: String,
}

struct Read {
    size: u64,
    mime: String,
    bytes: Vec<u8>,
}

#[uniffi::export]
impl MobileBotMedia {
    #[uniffi::constructor]
    pub fn new(sessions: Arc<MobileSessions>, computer: String, bot: String) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            computer,
            bot,
        })
    }

    /// A picture's bytes, read from the computer (or the kept copy when it is unchanged or the computer is away).
    pub async fn image(self: Arc<Self>, item: MobileMedia) -> MobileImage {
        let result = match runtime() {
            Ok(runtime) => runtime
                .spawn(async move { self.picture(item).await })
                .await
                .unwrap_or(Err("Can’t be read")),
            Err(_) => Err("Can’t be read"),
        };
        image_result(result)
    }

    /// A file's size and type, from its first page.
    pub async fn info(self: Arc<Self>, item: MobileMedia) -> MobileFileInfo {
        let Some(path) = item.path.clone() else {
            return MobileFileInfo::failed(ON_COMPUTER);
        };
        let Ok(runtime) = runtime() else {
            return MobileFileInfo::failed("Can’t be read");
        };
        runtime
            .spawn(async move {
                match self.read(&path, FILE_LIMIT, true).await {
                    Ok(read) => MobileFileInfo {
                        size: read.size,
                        mime: read.mime,
                        reason: None,
                    },
                    Err(reason) => MobileFileInfo::failed(reason),
                }
            })
            .await
            .unwrap_or_else(|_| MobileFileInfo::failed("Can’t be read"))
    }

    /// Reads the whole file and writes it to `to`, a file of the app's own.
    pub async fn save(self: Arc<Self>, item: MobileMedia, to: String) -> MobileFileInfo {
        let Some(path) = item.path.clone() else {
            return MobileFileInfo::failed(ON_COMPUTER);
        };
        let Ok(runtime) = runtime() else {
            return MobileFileInfo::failed("Can’t be read");
        };
        runtime
            .spawn(async move {
                let read = match self.read(&path, FILE_LIMIT, false).await {
                    Ok(read) => read,
                    Err(reason) => return MobileFileInfo::failed(reason),
                };
                let written = tokio::task::spawn_blocking(move || {
                    std::fs::write(&to, &read.bytes).map(|_| read)
                })
                .await;
                match written {
                    Ok(Ok(read)) => MobileFileInfo {
                        size: read.size,
                        mime: read.mime,
                        reason: None,
                    },
                    _ => MobileFileInfo::failed("Couldn’t save it on this phone"),
                }
            })
            .await
            .unwrap_or_else(|_| MobileFileInfo::failed("Can’t be read"))
    }
}

impl MobileBotMedia {
    async fn picture(&self, item: MobileMedia) -> Result<Vec<u8>, &'static str> {
        if item.note.is_some() {
            return Err("Open this on the computer.");
        }
        if let Some(data) = item.source.as_deref() {
            let bytes = decode_picture(data, IMAGE_LIMIT)?;
            return if is_picture(&bytes) {
                Ok(bytes)
            } else {
                Err("Not a picture")
            };
        }
        let path = item.path.ok_or("Open this on the computer.")?;
        let read = self.read(&path, IMAGE_LIMIT as u64, false).await?;
        if !read.mime.starts_with("image/") || !is_picture(&read.bytes) {
            return Err("Not a picture");
        }
        Ok(read.bytes)
    }

    async fn page(&self, path: &str, offset: usize) -> Result<Value, &'static str> {
        let own = self
            .bot
            .split_once(':')
            .map_or(self.bot.as_str(), |(_, id)| id)
            .to_owned();
        let params = json!({"botId":own,"path":path,"offset":offset});
        self.sessions
            .call_app_for(
                &self.computer,
                false,
                Duration::from_secs(20),
                |app| async move { Ok(rpc::bot(&app.transport, "bots.chat.file", params).await) },
            )
            .await
            .map_err(|error| picture_error(rpc::call_failure(error.kind)))?
            .map_err(picture_error)
    }

    /// The file at `path`, a page at a time. `head`: only its first page (for its size and type). A copy kept here is
    /// used when its size and first page match the file's now, or when the computer can't be asked.
    async fn read(&self, path: &str, limit: u64, head: bool) -> Result<Read, &'static str> {
        let cache = media_cache::shared();
        let key = media_cache::key(&[&self.computer, &self.bot, path]);
        let kept = cache.and_then(|cache| cache.get(&key));
        let _download = DOWNLOADS.acquire().await.map_err(|_| "Can’t be read")?;
        let mut bytes: Vec<u8> = Vec::new();
        let mut known: Option<(u64, String)> = None;
        let mut stamp = String::new();
        loop {
            let page = match self.page(path, bytes.len()).await {
                Ok(page) => page,
                Err(reason) if bytes.is_empty() && away(reason) => {
                    let (stamp, copy) = kept.ok_or(reason)?;
                    let mime = stamp.splitn(3, '|').nth(2).unwrap_or_default().to_owned();
                    return Ok(Read {
                        size: copy.len() as u64,
                        mime,
                        bytes: if head { Vec::new() } else { copy },
                    });
                }
                Err(reason) => return Err(reason),
            };
            let size = page["size"].as_u64().ok_or("Can't be read")?;
            let mime = page["mime"].as_str().unwrap_or("application/octet-stream");
            if size > limit {
                return Err("Too large to show");
            }
            if page["offset"].as_u64() != Some(bytes.len() as u64)
                || known
                    .as_ref()
                    .is_some_and(|(was, kind)| *was != size || kind != mime)
            {
                return Err("Can't be read");
            }
            let data = page["dataB64"].as_str().ok_or("Can't be read")?;
            if data.len() > PAGE.div_ceil(3) * 4 {
                return Err("Can't be read");
            }
            let part = Base64::decode_vec(data).map_err(|_| "Can't be read")?;
            if (part.is_empty() && (bytes.len() as u64) < size)
                || bytes.len() as u64 + part.len() as u64 > size
            {
                return Err("Can't be read");
            }
            let mime = mime.chars().take(128).collect::<String>();
            if bytes.is_empty() {
                stamp = format!("{size}|{}|{mime}", media_cache::digest(&part));
                if head {
                    return Ok(Read {
                        size,
                        mime,
                        bytes: Vec::new(),
                    });
                }
                if let Some((_, copy)) = kept
                    .as_ref()
                    .filter(|(was, copy)| *was == stamp && copy.len() as u64 == size)
                {
                    return Ok(Read {
                        size,
                        mime,
                        bytes: copy.clone(),
                    });
                }
            }
            bytes.extend(part);
            known.get_or_insert((size, mime.clone()));
            if bytes.len() as u64 == size {
                if let Some(cache) = cache {
                    cache.put(&key, &stamp, &bytes);
                }
                return Ok(Read { size, mime, bytes });
            }
        }
    }
}
