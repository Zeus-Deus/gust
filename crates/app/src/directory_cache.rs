//! Worker-only reuse of sorted local names; file metadata is always refreshed.

use gust_core::entry::{Completeness, DirectorySnapshot, Entry, EntryKind};
use gust_core::lister::{list_names, list_names_unordered, CancelToken};
use gust_core::LocationKey;
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_LOCATIONS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp(u64, u64, i64, i64, i64, i64);

fn stamp(path: &Path) -> Option<Stamp> {
    let m = path.metadata().ok()?;
    m.is_dir().then(|| {
        Stamp(
            m.dev(),
            m.ino(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    })
}

struct Names {
    path: PathBuf,
    stamp: Stamp,
    names: Vec<u8>,
    rows: Vec<(u32, EntryKind)>,
    bytes: usize,
}

impl Names {
    // The byte budget bounds every end offset. Preserve the OS bytes without
    // keeping a second heap allocation and an OsString header for every name.
    fn pack(
        path: &Path,
        stamp: Stamp,
        snapshot: &DirectorySnapshot,
        cancel: &CancelToken,
    ) -> Option<Self> {
        let count = snapshot.entries.len();
        let fixed = std::mem::size_of::<Self>()
            + path.as_os_str().len()
            + count * std::mem::size_of::<(u32, EntryKind)>();
        let budget = MAX_BYTES.checked_sub(fixed)?;
        let mut length = 0;
        for (i, entry) in snapshot.entries.iter().enumerate() {
            if i % 128 == 0 && cancel.is_cancelled() {
                return None;
            }
            length += entry.name.len();
            if length > budget {
                return None;
            }
        }
        let mut names = Vec::with_capacity(length);
        let mut rows = Vec::with_capacity(count);
        for (i, entry) in snapshot.entries.iter().enumerate() {
            if i % 128 == 0 && cancel.is_cancelled() {
                return None;
            }
            names.extend_from_slice(entry.name.as_bytes());
            rows.push((u32::try_from(names.len()).ok()?, entry.kind));
        }
        Some(Self {
            path: path.to_owned(),
            stamp,
            names,
            rows,
            bytes: fixed + length,
        })
    }

    fn unpack(&self, cancel: &CancelToken) -> Option<Vec<Entry>> {
        let mut entries = Vec::with_capacity(self.rows.len());
        let mut start = 0;
        for (i, &(end, kind)) in self.rows.iter().enumerate() {
            if i % 128 == 0 && cancel.is_cancelled() {
                return None;
            }
            let name = OsStr::from_bytes(&self.names[start..end as usize]);
            entries.push(Entry::new(name.to_owned(), kind));
            start = end as usize;
        }
        Some(entries)
    }
}

#[derive(Default)]
struct Cache {
    recent: VecDeque<Arc<Names>>,
    bytes: usize,
}

impl Cache {
    fn get(&mut self, path: &Path, stamp: Stamp) -> Option<Arc<Names>> {
        let index = self.recent.iter().position(|n| n.path == path)?;
        let names = self.recent.remove(index)?;
        if names.stamp != stamp {
            self.bytes -= names.bytes;
            return None;
        }
        self.recent.push_back(names.clone());
        Some(names)
    }

    fn replace(&mut self, path: &Path, names: Option<Names>) {
        if let Some(i) = self.recent.iter().position(|n| n.path == path) {
            self.bytes -= self.recent.remove(i).unwrap().bytes;
        }
        let Some(names) = names else { return };
        while self.bytes + names.bytes > MAX_BYTES || self.recent.len() >= MAX_LOCATIONS {
            if let Some(old) = self.recent.pop_front() {
                self.bytes -= old.bytes;
            }
        }
        self.bytes += names.bytes;
        self.recent.push_back(Arc::new(names));
    }
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::default()))
}

#[cfg(test)]
pub fn list(
    key: &LocationKey,
    generation: u64,
    cancel: &CancelToken,
    reuse: bool,
) -> DirectorySnapshot {
    list_impl(key, generation, cancel, reuse, false)
}
pub fn list_unordered(
    key: &LocationKey,
    generation: u64,
    cancel: &CancelToken,
    reuse: bool,
) -> DirectorySnapshot {
    list_impl(key, generation, cancel, reuse, true)
}
fn list_impl(
    key: &LocationKey,
    generation: u64,
    cancel: &CancelToken,
    reuse: bool,
    unordered: bool,
) -> DirectorySnapshot {
    let local = key.as_path().filter(|p| !gust_core::stall::needs_probe(p));
    let before = local.and_then(stamp);
    if reuse && !cancel.is_cancelled() {
        if let (Some(path), Some(before)) = (local, before) {
            let names = cache().lock().ok().and_then(|mut c| c.get(path, before));
            if let Some(names) = names {
                let mut snapshot = DirectorySnapshot::empty(key.clone(), generation);
                let Some(entries) = names.unpack(cancel) else {
                    snapshot.complete = Completeness::Failed {
                        error: "cancelled".into(),
                    };
                    return snapshot;
                };
                snapshot.entries = entries;
                if !cancel.is_cancelled() && stamp(path) == Some(before) {
                    snapshot.complete = Completeness::Complete;
                    snapshot.settled = false;
                    if !unordered {
                        snapshot.sort_entries();
                        snapshot.settled = true;
                    }
                    return snapshot;
                }
            }
        }
    }
    let snapshot = if unordered {
        list_names_unordered(key, generation, cancel, |_| {})
    } else {
        list_names(key, generation, cancel, |_| {})
    };
    if !cancel.is_cancelled() && snapshot.complete == Completeness::Complete {
        if let (Some(path), Some(before)) = (local, before) {
            let packed = Names::pack(path, before, &snapshot, cancel);
            if !cancel.is_cancelled() && stamp(path) == Some(before) {
                if let Ok(mut cache) = cache().lock() {
                    cache.replace(path, packed);
                }
            }
        }
    }
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn fixture() -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "gust-name-cache-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn reuse_preserves_order_bytes_and_new_generation_but_never_metadata() {
        use std::os::unix::ffi::OsStringExt;
        let path = fixture();
        for name in [
            OsString::from("photo10"),
            OsString::from("photo2"),
            OsString::from_vec(vec![0xff]),
        ] {
            std::fs::write(path.join(name), b"old").unwrap();
        }
        let key = LocationKey::local(&path);
        let cancel = CancelToken::new();
        let original = list(&key, 1, &cancel, false);
        std::fs::write(path.join("photo2"), b"new contents").unwrap();
        let reused = list(&key, 9, &cancel, true);
        assert_eq!(reused.generation, 9);
        assert_eq!(
            original.entries.iter().map(|e| &e.name).collect::<Vec<_>>(),
            reused.entries.iter().map(|e| &e.name).collect::<Vec<_>>()
        );
        assert!(reused.entries.iter().all(|e| e.meta.is_none()));
        assert!(cache()
            .lock()
            .unwrap()
            .get(&path, stamp(&path).unwrap())
            .is_some());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn membership_changes_and_refresh_replace_cached_names() {
        let path = fixture();
        let key = LocationKey::local(&path);
        let cancel = CancelToken::new();
        list(&key, 1, &cancel, true);
        std::fs::write(path.join("new"), b"x").unwrap();
        assert_eq!(list(&key, 2, &cancel, true).entries.len(), 1);
        std::fs::remove_file(path.join("new")).unwrap();
        assert!(list(&key, 3, &cancel, false).entries.is_empty());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn explicit_refresh_bypasses_even_a_matching_cached_stamp() {
        let path = fixture();
        let key = LocationKey::local(&path);
        let cancel = CancelToken::new();
        let mut old = DirectorySnapshot::empty(key.clone(), 1);
        old.entries
            .push(Entry::new(OsString::from("cached-only"), EntryKind::File));
        let packed = Names::pack(&path, stamp(&path).unwrap(), &old, &cancel);
        cache().lock().unwrap().replace(&path, packed);
        assert_eq!(list(&key, 2, &cancel, true).entries.len(), 1);
        assert!(list(&key, 3, &cancel, false).entries.is_empty());
        assert!(list(&key, 4, &cancel, true).entries.is_empty());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn packed_names_preserve_boundaries_kinds_and_allow_cancellation() {
        use std::os::unix::ffi::OsStringExt;
        let path = Path::new("/compact");
        let stamp = Stamp(1, 2, 3, 4, 5, 6);
        let cancel = CancelToken::new();
        let mut snapshot = DirectorySnapshot::empty(LocationKey::local(path), 1);
        for i in 0..100_000 {
            let kind = if i % 2 == 0 {
                EntryKind::Dir
            } else {
                EntryKind::Symlink
            };
            let mut raw = format!("file-{i}").into_bytes();
            raw.push(0xff);
            snapshot
                .entries
                .push(Entry::new(OsString::from_vec(raw), kind));
        }
        let packed = Names::pack(path, stamp, &snapshot, &cancel).unwrap();
        assert!(packed.bytes < 2 * 1024 * 1024);
        let entries = packed.unpack(&cancel).unwrap();
        assert_eq!(entries.len(), snapshot.entries.len());
        for (entry, original) in entries.iter().zip(&snapshot.entries) {
            assert_eq!(entry.name, original.name);
            assert_eq!(entry.kind, original.kind);
            assert_eq!(entry.id, original.id);
            assert!(entry.meta.is_none());
        }
        cancel.cancel();
        assert!(Names::pack(path, stamp, &snapshot, &cancel).is_none());
        assert!(packed.unpack(&cancel).is_none());
    }

    #[test]
    fn lru_budget_and_stamps_are_enforced() {
        let mut cache = Cache::default();
        let key = LocationKey::local("/fixture");
        let mut snapshot = DirectorySnapshot::empty(key, 1);
        let s = Stamp(1, 2, 3, 4, 5, 6);
        for i in 0..MAX_LOCATIONS + 1 {
            let path = PathBuf::from(format!("/{i}"));
            cache.replace(&path, Names::pack(&path, s, &snapshot, &CancelToken::new()));
        }
        assert!(cache.get(Path::new("/0"), s).is_none());
        assert!(cache
            .get(Path::new("/1"), Stamp(1, 2, 3, 7, 5, 6))
            .is_none());
        snapshot.entries.push(Entry::new(
            OsString::from("x".repeat(MAX_BYTES)),
            EntryKind::File,
        ));
        let large = Path::new("/large");
        cache.replace(large, Names::pack(large, s, &snapshot, &CancelToken::new()));
        assert!(cache.get(Path::new("/large"), s).is_none());
        assert!(cache.bytes <= MAX_BYTES && cache.recent.len() <= MAX_LOCATIONS);
    }
}
