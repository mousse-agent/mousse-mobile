//! Pictures and files read from a computer, kept on the phone's disk so a chat opened again shows them at once and
//! while the computer is away. Bounded by count and size; the least recently used go first. Each copy keeps the
//! stamp it was read with (its size and a hash of its first page, or the host's modified time), so a file that
//! changed on the computer is read again.

use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

pub(crate) const MAX_BYTES: u64 = 96 * 1024 * 1024;
pub(crate) const MAX_FILES: usize = 400;
const TEMP: &str = ".tmp-";

pub(crate) struct MediaCache {
    dir: PathBuf,
    max_bytes: u64,
    max_files: usize,
    lock: Mutex<()>,
}

static CACHE: OnceLock<MediaCache> = OnceLock::new();

/// Where the phone keeps copies of pictures and files from its computers: a folder of the app's own cache, which the
/// system may also clear. Called once at start; later calls are ignored.
#[uniffi::export]
pub fn media_cache_open(dir: String) {
    let cache = MediaCache::new(PathBuf::from(dir), MAX_BYTES, MAX_FILES);
    cache.clear_temp();
    let _ = CACHE.set(cache);
}

/// Forget every copy, as when a computer is forgotten.
#[uniffi::export]
pub fn media_cache_clear() {
    if let Some(cache) = CACHE.get() {
        cache.clear();
    }
}

pub(crate) fn shared() -> Option<&'static MediaCache> {
    CACHE.get()
}

/// The cache key for a file: who it belongs to and where it is, hashed so nothing of it is in a file name.
pub(crate) fn key(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    hash.finalize()
        .iter()
        .take(20)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A short stamp of bytes: what a copy's first page was.
pub(crate) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(12)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl MediaCache {
    pub(crate) fn new(dir: PathBuf, max_bytes: u64, max_files: usize) -> Self {
        Self {
            dir,
            max_bytes,
            max_files,
            lock: Mutex::new(()),
        }
    }

    fn place(&self, key: &str) -> PathBuf {
        self.dir.join(key)
    }

    /// The copy kept for `key` and the stamp it was read with.
    pub(crate) fn get(&self, key: &str) -> Option<(String, Vec<u8>)> {
        let path = self.place(key);
        let raw = fs::read(&path).ok()?;
        let length = u16::from_le_bytes(raw.get(..2)?.try_into().ok()?) as usize;
        let stamp = String::from_utf8(raw.get(2..2 + length)?.to_vec()).ok()?;
        let bytes = raw.get(2 + length..)?.to_vec();
        // Most recently used: kept longest.
        if let Ok(file) = fs::File::options().append(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        Some((stamp, bytes))
    }

    /// Keep `bytes` for `key`, then drop the least recently used copies past the limits. A copy larger than the
    /// whole cache is not kept.
    pub(crate) fn put(&self, key: &str, stamp: &str, bytes: &[u8]) {
        if stamp.len() > 1024 || bytes.len() as u64 > self.max_bytes / 2 {
            return;
        }
        let _guard = self
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let temp = self.dir.join(format!("{TEMP}{key}"));
        let written = (|| -> std::io::Result<()> {
            let mut file = fs::File::create(&temp)?;
            file.write_all(&(stamp.len() as u16).to_le_bytes())?;
            file.write_all(stamp.as_bytes())?;
            file.write_all(bytes)?;
            file.sync_all()
        })();
        if written.is_err() || fs::rename(&temp, self.place(key)).is_err() {
            let _ = fs::remove_file(&temp);
            return;
        }
        self.prune(Some(key));
    }

    fn entries(&self) -> Vec<(PathBuf, u64, SystemTime)> {
        let Ok(list) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        list.flatten()
            .filter(|entry| !entry.file_name().to_string_lossy().starts_with(TEMP))
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                meta.is_file().then(|| {
                    (
                        entry.path(),
                        meta.len(),
                        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    )
                })
            })
            .collect()
    }

    fn prune(&self, keep: Option<&str>) {
        let mut entries = self.entries();
        entries.sort_by_key(|(_, _, used)| *used);
        let mut total: u64 = entries.iter().map(|(_, size, _)| size).sum();
        let mut count = entries.len();
        for (path, size, _) in entries {
            if total <= self.max_bytes && count <= self.max_files {
                break;
            }
            if keep.is_some_and(|key| path.file_name() == Some(key.as_ref())) {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                total -= size;
                count -= 1;
            }
        }
    }

    fn clear_temp(&self) {
        if let Ok(list) = fs::read_dir(&self.dir) {
            for entry in list.flatten() {
                if entry.file_name().to_string_lossy().starts_with(TEMP) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    fn clear(&self) {
        let _guard = self
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for (path, _, _) in self.entries() {
            let _ = fs::remove_file(path);
        }
    }

    #[cfg(test)]
    pub(crate) fn dir(&self) -> &std::path::Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mousse-media-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn keeps_and_returns_a_copy_with_its_stamp() {
        let cache = MediaCache::new(folder("keep"), 1024, 8);
        cache.put("a", "10|abc", b"0123456789");
        assert_eq!(
            cache.get("a"),
            Some(("10|abc".into(), b"0123456789".to_vec()))
        );
        assert_eq!(cache.get("b"), None);
        let _ = fs::remove_dir_all(cache.dir());
    }

    #[test]
    fn drops_least_recently_used_past_count_and_size() {
        let cache = MediaCache::new(folder("bound"), 64, 2);
        cache.put("a", "", &[1; 10]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        cache.put("b", "", &[2; 10]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(cache.get("a").is_some());
        std::thread::sleep(std::time::Duration::from_millis(20));
        cache.put("c", "", &[3; 10]);
        // Count: "b" was used least recently.
        assert!(cache.get("b").is_none());
        assert!(cache.get("a").is_some() && cache.get("c").is_some());
        // Size: a 30-byte copy pushes the others out, never itself.
        cache.put("d", "", &[4; 30]);
        assert!(cache.get("d").is_some());
        let total: u64 = cache.entries().iter().map(|(_, size, _)| size).sum();
        assert!(total <= 64, "{total}");
        // Larger than half the cache: not kept.
        cache.put("e", "", &[5; 40]);
        assert!(cache.get("e").is_none());
        let _ = fs::remove_dir_all(cache.dir());
    }

    #[test]
    fn keys_hide_the_path_and_differ_by_owner() {
        let one = key(&["studio", "bot-1", "gallery/a.png"]);
        assert_eq!(one.len(), 40);
        assert!(!one.contains("gallery"));
        assert_ne!(one, key(&["laptop", "bot-1", "gallery/a.png"]));
        // Parts are length-framed, so moving a separator changes the key.
        assert_ne!(key(&["ab", "c"]), key(&["a", "bc"]));
    }
}
