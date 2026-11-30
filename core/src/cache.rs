//! What the phone last read from each computer, kept on disk so screens open at
//! once and then refresh: the thread list, thread tails, bots and bot chats, and
//! bot faces. Each computer has its own folder, named by its pinned key, and the
//! whole cache is bounded by file count and bytes; the least recently used files
//! go first. Nothing here is ever sent anywhere or trusted for writes: every
//! screen still reads live over the computer's pinned connection and replaces
//! what it showed from here.

use mousse_net_io::store::{hex, write_atomic};
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

/// At most this many bytes in one file.
const FILE_BYTES: u64 = 2 * 1024 * 1024;
/// At most this many bytes and files across every computer.
const TOTAL_BYTES: u64 = 24 * 1024 * 1024;
const TOTAL_FILES: usize = 256;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
/// Held while files change. It also holds the computers forgotten since they were
/// last paired: a screen still closing must not write their cache back.
static FILES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Where the cache lives: set once from the app's private, non-backed-up folder.
pub(crate) fn open(sandbox: &Path) {
    let _ = ROOT.set(sandbox.join("view-cache"));
}

fn root() -> Option<&'static PathBuf> {
    ROOT.get()
}

/// Folder names are the computer's key in hex; anything else is refused.
fn folder(computer: &str) -> Option<PathBuf> {
    let valid = !computer.is_empty()
        && computer.len() <= 256
        && computer.bytes().all(|byte| byte.is_ascii_hexdigit());
    valid.then(|| root().map(|root| root.join(computer)))?
}

fn file(computer: &str, kind: &str, id: &str) -> Option<PathBuf> {
    let digest = Sha256::digest(format!("{kind}\0{id}").as_bytes());
    Some(folder(computer)?.join(format!("{kind}-{}", hex(&digest[..12]))))
}

pub(crate) fn read_bytes(computer: &str, kind: &str, id: &str) -> Option<Vec<u8>> {
    let path = file(computer, kind, id)?;
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .ok()?
        .take(FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > FILE_BYTES {
        return None;
    }
    // Reading counts as use, so eviction keeps what is opened.
    let _ = fs::File::options()
        .append(true)
        .open(&path)
        .and_then(|file| file.set_modified(SystemTime::now()));
    Some(bytes)
}

pub(crate) fn read<T: DeserializeOwned>(computer: &str, kind: &str, id: &str) -> Option<T> {
    serde_json::from_slice(&read_bytes(computer, kind, id)?).ok()
}

pub(crate) fn write_bytes(computer: &str, kind: &str, id: &str, bytes: &[u8]) {
    let Some(path) = file(computer, kind, id) else {
        return;
    };
    if bytes.len() as u64 > FILE_BYTES {
        let _ = fs::remove_file(path);
        return;
    }
    let forgotten = FILES.lock().unwrap();
    if forgotten.iter().any(|gone| gone == computer) {
        return;
    }
    if write_atomic(&path, bytes).is_ok() {
        trim();
    }
}

pub(crate) fn write<T: Serialize>(computer: &str, kind: &str, id: &str, value: &T) {
    if let Ok(bytes) = serde_json::to_vec(value) {
        write_bytes(computer, kind, id, &bytes);
    }
}

/// Drop everything kept for a forgotten computer, and keep screens still closing
/// from writing it back until it is paired again.
pub(crate) fn forget(computer: &str) -> std::io::Result<()> {
    remove(computer, true)
}

/// Drop everything kept for a computer that refused this phone. It stays paired, so
/// what it shows later may be kept again.
pub(crate) fn clear(computer: &str) -> std::io::Result<()> {
    remove(computer, false)
}

fn remove(computer: &str, forgotten_now: bool) -> std::io::Result<()> {
    let Some(folder) = folder(computer) else {
        return Ok(());
    };
    let mut forgotten = FILES.lock().unwrap();
    if forgotten_now && !forgotten.iter().any(|gone| gone == computer) {
        forgotten.push(computer.to_owned());
    }
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Computers paired now may be cached again, including one paired again after it
/// was forgotten.
pub(crate) fn paired<'a>(computers: impl Iterator<Item = &'a str>) {
    let paired: Vec<_> = computers.collect();
    FILES
        .lock()
        .unwrap()
        .retain(|gone| !paired.contains(&gone.as_str()));
}

/// Keep the cache under its bounds, removing the least recently used files.
fn trim() {
    let Some(root) = root() else {
        return;
    };
    let mut files = Vec::new();
    for folder in fs::read_dir(root).into_iter().flatten().flatten() {
        for entry in fs::read_dir(folder.path()).into_iter().flatten().flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    let used = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    files.push((used, meta.len(), entry.path()));
                }
            }
        }
    }
    files.sort_by_key(|file| std::cmp::Reverse(file.0));
    let mut bytes = 0u64;
    for (index, (_, size, path)) in files.into_iter().enumerate() {
        bytes += size;
        if index >= TOTAL_FILES || bytes > TOTAL_BYTES {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
pub(crate) fn use_root_for_tests(root: &Path) {
    let _ = ROOT.set(root.to_owned());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_per_computer_bounded_and_forgotten() {
        let root = std::env::temp_dir().join(format!(
            "mousse-mobile-cache-{}",
            hex(&mousse_net_io::rng::random_bytes::<8>())
        ));
        use_root_for_tests(&root);
        let Some(active) = super::root().cloned() else {
            unreachable!()
        };
        write("ab12", "thread", "t1", &vec!["hello"]);
        assert_eq!(
            read::<Vec<String>>("ab12", "thread", "t1").unwrap(),
            ["hello"]
        );
        // Another computer, or a name that is not a key, never sees it.
        assert!(read::<Vec<String>>("cd34", "thread", "t1").is_none());
        assert!(read::<Vec<String>>("../ab12", "thread", "t1").is_none());
        write("../escape", "thread", "t1", &vec!["x"]);
        assert!(!active.parent().unwrap().join("escape").exists());
        // An entry over the per-file bound is dropped, not kept stale.
        write_bytes("ab12", "thread", "t1", &vec![b' '; FILE_BYTES as usize + 1]);
        assert!(read_bytes("ab12", "thread", "t1").is_none());
        for index in 0..TOTAL_FILES + 8 {
            write("ab12", "face", &index.to_string(), &index);
        }
        let kept = fs::read_dir(active.join("ab12")).unwrap().count();
        assert!(kept <= TOTAL_FILES, "{kept} files kept");
        forget("ab12").unwrap();
        assert!(read::<usize>("ab12", "face", "0").is_none());
        // A screen still closing does not write a forgotten computer back.
        write("ab12", "thread", "t1", &vec!["late"]);
        assert!(read::<Vec<String>>("ab12", "thread", "t1").is_none());
        paired(["ab12"].into_iter());
        write("ab12", "thread", "t1", &vec!["again"]);
        assert_eq!(
            read::<Vec<String>>("ab12", "thread", "t1").unwrap(),
            ["again"]
        );
        // A refusal clears what is kept, and what the computer shows later is kept again.
        clear("ab12").unwrap();
        assert!(read::<Vec<String>>("ab12", "thread", "t1").is_none());
        write("ab12", "thread", "t1", &vec!["later"]);
        assert_eq!(
            read::<Vec<String>>("ab12", "thread", "t1").unwrap(),
            ["later"]
        );
        let _ = fs::remove_dir_all(&active);
    }
}
