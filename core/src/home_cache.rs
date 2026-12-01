//! The home's saved copy of each computer's lists, so the home opens at once and shows an offline
//! computer's threads. Display only: every action still goes to the computer over its own pinned
//! connection. Bounded by count and size; statuses are not kept, as desktop drops them for an
//! offline computer.

use super::home_view::Recents;
use super::lists::{Listed, ListedProject, ListedThread};
use super::thread::limited;
use super::MobileBotRow;
use mousse_net_io::store::hex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const VERSION: u32 = 1;
pub(crate) const MAX_THREADS: usize = 400;
pub(crate) const MAX_ARCHIVED: usize = 100;
pub(crate) const MAX_PROJECTS: usize = 300;
pub(crate) const MAX_BOTS: usize = 64;
pub(crate) const MAX_BYTES: usize = 512 * 1024;

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    saved_at: i64,
    threads: Vec<SavedThread>,
    projects: Vec<SavedProject>,
    bots: Vec<SavedBot>,
}

#[derive(Serialize, Deserialize)]
struct SavedThread {
    id: String,
    title: String,
    project_id: Option<String>,
    project: Option<String>,
    updated_at: Option<String>,
    updated: i64,
    pinned: bool,
    archived: bool,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct SavedProject {
    id: String,
    name: String,
}

#[derive(Serialize, Deserialize)]
struct SavedBot {
    id: String,
    name: String,
    colour: u32,
    appearance: String,
    face_layers: Vec<String>,
    description: Option<String>,
    face_drawn: bool,
    last_text: Option<String>,
    last_at: Option<i64>,
    last_from_owner: bool,
}

pub(crate) fn root(sandbox: &Path) -> PathBuf {
    sandbox.join("home")
}

pub(crate) fn file(root: &Path, computer: &str) -> PathBuf {
    computer_file(root, computer)
}

fn computer_file(root: &Path, computer: &str) -> PathBuf {
    root.join(format!(
        "computer-{}.json",
        hex(&Sha256::digest(computer.as_bytes()))
    ))
}

/// A bot as it looks at rest: a saved copy, or a computer that can't be reached, says nothing about
/// what it is doing now.
pub(crate) fn at_rest(bot: &MobileBotRow) -> MobileBotRow {
    MobileBotRow {
        face_layers: bot
            .face_layers
            .iter()
            .map(|layer| idle_layer(layer))
            .collect(),
        status: None,
        state: None,
        last_outcome: None,
        unread: 0,
        needs_owner: false,
        usage: None,
        ..bot.clone()
    }
}

fn idle_layer(name: &str) -> String {
    let mut parts = name.splitn(3, '-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(kind), Some(_state), Some(rest)) => format!("{kind}-idle-{rest}"),
        _ => name.to_owned(),
    }
}

fn saved_thread(row: &ListedThread) -> SavedThread {
    SavedThread {
        id: limited(&row.id, 256),
        title: limited(&row.title, 512),
        project_id: row.project_id.as_deref().map(|id| limited(id, 256)),
        project: row.project.as_deref().map(|name| limited(name, 256)),
        updated_at: row.updated_at.clone(),
        updated: row.updated,
        pinned: row.pinned,
        archived: row.archived,
        provider: row.provider.clone(),
        model: row.model.clone(),
    }
}

fn encode(listed: &Listed, bots: &[MobileBotRow], saved_at: i64) -> Option<Vec<u8>> {
    let mut threads: Vec<SavedThread> = listed
        .threads
        .iter()
        .filter(|row| !row.archived)
        .take(MAX_THREADS)
        .map(saved_thread)
        .collect();
    threads.extend(
        listed
            .threads
            .iter()
            .filter(|row| row.archived)
            .take(MAX_ARCHIVED)
            .map(saved_thread),
    );
    let mut saved = Saved {
        version: VERSION,
        saved_at,
        threads,
        projects: listed
            .projects
            .iter()
            .take(MAX_PROJECTS)
            .map(|project| SavedProject {
                id: project.id.clone(),
                name: project.name.clone(),
            })
            .collect(),
        bots: bots
            .iter()
            .take(MAX_BOTS)
            .map(|bot| SavedBot {
                id: bot.id.clone(),
                name: bot.name.clone(),
                colour: bot.colour,
                appearance: bot.appearance.clone(),
                face_layers: bot
                    .face_layers
                    .iter()
                    .map(|layer| idle_layer(layer))
                    .collect(),
                description: bot.description.clone(),
                face_drawn: bot.face_drawn,
                last_text: bot.last_text.clone(),
                last_at: bot.last_at,
                last_from_owner: bot.last_from_owner,
            })
            .collect(),
    };
    loop {
        let bytes = serde_json::to_vec(&saved).ok()?;
        if bytes.len() <= MAX_BYTES {
            return Some(bytes);
        }
        // Keep the newest half each time; the list is newest first.
        if saved.threads.len() > 1 {
            saved.threads.truncate(saved.threads.len() / 2);
        } else if !saved.bots.is_empty() {
            saved.bots.clear();
        } else if !saved.projects.is_empty() {
            saved.projects.truncate(saved.projects.len() / 2);
        } else {
            return None;
        }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension(format!(
        "tmp-{}",
        mousse_net_io::store::hex(&mousse_net_io::rng::random_bytes::<6>())
    ));
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(&temporary, path)
}

pub(crate) fn save(
    root: &Path,
    computer: &str,
    listed: &Listed,
    bots: &[MobileBotRow],
    saved_at: i64,
) -> std::io::Result<()> {
    let bytes = encode(listed, bots, saved_at)
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidData))?;
    write_atomic(&computer_file(root, computer), &bytes)
}

/// The saved copy of one computer: its lists, its bots at rest and when it was taken.
pub(crate) fn load(root: &Path, computer: &str) -> Option<(Listed, Vec<MobileBotRow>, i64)> {
    let path = computer_file(root, computer);
    if std::fs::metadata(&path).ok()?.len() > MAX_BYTES as u64 {
        return None;
    }
    let saved: Saved = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    if saved.version != VERSION {
        return None;
    }
    let threads = saved
        .threads
        .into_iter()
        .take(MAX_THREADS + MAX_ARCHIVED)
        .map(|row| ListedThread {
            id: row.id,
            title: row.title,
            project_id: row.project_id,
            project: row.project,
            activity: None,
            since: None,
            updated_at: row.updated_at,
            updated: row.updated,
            pinned: row.pinned,
            archived: row.archived,
            unread: false,
            provider: row.provider,
            model: row.model,
        })
        .collect();
    let projects = saved
        .projects
        .into_iter()
        .take(MAX_PROJECTS)
        .map(|project| ListedProject {
            id: project.id,
            name: project.name,
        })
        .collect();
    let bots = saved
        .bots
        .into_iter()
        .take(MAX_BOTS)
        .map(|bot| {
            at_rest(&MobileBotRow {
                id: bot.id,
                name: bot.name,
                colour: bot.colour,
                appearance: bot.appearance,
                face_layers: bot.face_layers,
                description: bot.description,
                status: None,
                state: None,
                last_outcome: None,
                face_drawn: bot.face_drawn,
                unread: 0,
                last_text: bot.last_text,
                last_at: bot.last_at,
                last_from_owner: bot.last_from_owner,
                needs_owner: false,
                usage: None,
            })
        })
        .collect();
    Some((Listed { threads, projects }, bots, saved.saved_at))
}

fn recents_file(root: &Path) -> PathBuf {
    root.join("recents.json")
}

pub(crate) fn load_recents(root: &Path) -> Recents {
    std::fs::read(recents_file(root))
        .ok()
        .filter(|bytes| bytes.len() <= 64 * 1024)
        .and_then(|bytes| serde_json::from_slice::<Recents>(&bytes).ok())
        .map(|mut recents| {
            recents.projects.truncate(super::home_view::MAX_RECENTS);
            recents
        })
        .unwrap_or_default()
}

pub(crate) fn save_recents(root: &Path, recents: &Recents) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(recents)
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidData))?;
    write_atomic(&recents_file(root), &bytes)
}

/// Deletes what the home kept of one computer.
pub(crate) fn forget(root: &Path, computer: &str) -> std::io::Result<()> {
    match std::fs::remove_file(computer_file(root, computer)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut recents = load_recents(root);
    let before = recents.clone();
    recents.forget(computer);
    if recents != before {
        save_recents(root, &recents)?;
    }
    Ok(())
}
