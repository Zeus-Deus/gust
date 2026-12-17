//! Directory listing. Runs on a worker thread — never the UI thread.
//!
//! Two passes: names+types first (cheap, from `getdents` d_type), then
//! metadata. Both are cancellable and generation-tagged.

use crate::entry::{Completeness, DirectorySnapshot, Entry, EntryKind, Metadata};
use crate::location::LocationKey;
use rustix::fs::{
    makedev, open, statat, statx, AtFlags, FileType, Mode, OFlags, RawDir, StatxAttributes,
    StatxFlags, CWD,
};
use rustix::io::Errno;
use std::ffi::{OsStr, OsString};
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStringExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Cooperative cancellation. Every listing/remote call takes one.
///
/// A transfer's token can also be paused. Workers call [`checkpoint`] where
/// they would check for cancellation: it waits there while paused, and a
/// cancel ends the wait at once. [`is_cancelled`] never waits, so the GUI
/// thread can always ask.
///
/// [`checkpoint`]: CancelToken::checkpoint
/// [`is_cancelled`]: CancelToken::is_cancelled
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }
    pub fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
    }
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst) && !self.is_cancelled()
    }
    /// Worker side: wait while paused, then report cancellation. Never
    /// call from the GUI thread.
    pub fn checkpoint(&self) -> bool {
        while self.paused.load(Ordering::SeqCst) && !self.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        self.is_cancelled()
    }
}

#[cfg(test)]
mod pause_tests {
    use super::CancelToken;
    use std::time::{Duration, Instant};

    #[test]
    fn a_paused_checkpoint_waits_until_resumed() {
        let t = CancelToken::new();
        t.pause();
        let w = t.clone();
        let h = std::thread::spawn(move || {
            let s = Instant::now();
            let c = w.checkpoint();
            (c, s.elapsed())
        });
        std::thread::sleep(Duration::from_millis(250));
        assert!(t.is_paused());
        t.resume();
        let (cancelled, waited) = h.join().unwrap();
        assert!(!cancelled);
        assert!(
            waited >= Duration::from_millis(200),
            "returned early: {waited:?}"
        );
    }

    #[test]
    fn cancel_ends_a_pause_at_once() {
        let t = CancelToken::new();
        t.pause();
        let w = t.clone();
        let h = std::thread::spawn(move || w.checkpoint());
        std::thread::sleep(Duration::from_millis(100));
        let s = Instant::now();
        t.cancel();
        assert!(
            h.join().unwrap(),
            "a cancelled checkpoint reports cancelled"
        );
        assert!(s.elapsed() < Duration::from_millis(500));
        assert!(!t.is_paused(), "a cancelled job is not 'paused'");
    }

    #[test]
    fn is_cancelled_never_waits() {
        let t = CancelToken::new();
        t.pause();
        let s = Instant::now();
        assert!(!t.is_cancelled());
        assert!(s.elapsed() < Duration::from_millis(20));
    }
}

/// How often the lister reports progress while walking a huge directory.
const CHUNK: usize = 2000;

/// List names and types only. Calls `on_chunk` every `CHUNK` entries so the UI
/// can show a partial directory instead of waiting for 100k entries.
pub fn list_names(
    key: &LocationKey,
    generation: u64,
    cancel: &CancelToken,
    on_chunk: impl FnMut(&DirectorySnapshot),
) -> DirectorySnapshot {
    list_names_inner(key, generation, cancel, on_chunk, true)
}

/// Names/types in directory order, without a final CPU sort. Complete raw
/// input remains unsettled, including the terminal callback. The caller must
/// prepare its visible order under CPU admission before publication.
pub fn list_names_unordered(
    key: &LocationKey,
    generation: u64,
    cancel: &CancelToken,
    on_chunk: impl FnMut(&DirectorySnapshot),
) -> DirectorySnapshot {
    list_names_inner(key, generation, cancel, on_chunk, false)
}

fn list_names_inner(
    key: &LocationKey,
    generation: u64,
    cancel: &CancelToken,
    mut on_chunk: impl FnMut(&DirectorySnapshot),
    sort: bool,
) -> DirectorySnapshot {
    let mut snap = DirectorySnapshot::empty(key.clone(), generation);

    let path = match key.as_path() {
        Some(p) => p,
        None => {
            snap.complete = Completeness::Failed {
                error: "non-local listing not handled by this function".into(),
            };
            return snap;
        }
    };

    let fd = match open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(error) => {
            snap.complete = Completeness::Failed {
                error: std::io::Error::from(error).to_string(),
            };
            return snap;
        }
    };

    // Reuse one directory buffer and allocate the name directly into the
    // snapshot. The borrowed raw record never outlives the next read.
    let mut buffer = [MaybeUninit::uninit(); 32 * 1024];
    let mut dir = RawDir::new(&fd, &mut buffer);
    loop {
        if cancel.is_cancelled() {
            snap.complete = Completeness::Failed {
                error: "cancelled".into(),
            };
            return snap;
        }
        let item = match dir.next() {
            Some(Ok(item)) => item,
            Some(Err(Errno::INTR)) => continue,
            Some(Err(error)) => {
                snap.complete = Completeness::Failed {
                    error: std::io::Error::from(error).to_string(),
                };
                return snap;
            }
            None => break,
        };
        let name = item.file_name();
        if matches!(name.to_bytes(), b"." | b"..") {
            continue;
        }
        let mut file_type = item.file_type();
        if file_type == FileType::Unknown {
            // Some filesystems omit d_type. Match DirEntry::file_type's
            // fallback without following symlinks or reopening the path.
            if let Ok(stat) = statat(&fd, name, AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT) {
                file_type = FileType::from_raw_mode(stat.st_mode);
            }
        }
        let kind = match file_type {
            FileType::Directory => EntryKind::Dir,
            FileType::Symlink => EntryKind::Symlink,
            FileType::RegularFile => EntryKind::File,
            FileType::Unknown => EntryKind::Unknown,
            _ => EntryKind::Special,
        };
        let name = OsString::from_vec(name.to_bytes().to_vec());
        snap.entries.push(Entry::new(name, kind));

        if snap.entries.len().is_multiple_of(CHUNK) {
            // Partial chunks arrive in directory order. Sorting each one
            // re-sorted the whole growing list 50 times for a 100k folder,
            // and no caller used the partial order.
            snap.complete = Completeness::Partial {
                seen: snap.entries.len(),
            };
            on_chunk(&snap);
        }
    }

    if sort {
        snap.sort_entries();
    }
    snap.complete = Completeness::Complete;
    // Raw worker input cannot claim ordering readiness.
    snap.settled = sort && !snap.sort_needs_metadata();
    on_chunk(&snap);
    snap
}

/// Read one entry's metadata. Symlinks are lstat'ed (never followed) and
/// separately probed for whether their target exists.
pub fn stat_entry(dir: &Path, name: &OsStr, kind: EntryKind) -> Option<Metadata> {
    let p = dir.join(name);
    // The *first* metadata request must opt out of automounting, including
    // when the row itself is an idle systemd automount. Reuse this stat for
    // the mount flag instead of probing each directory a second time.
    let md = statx(
        CWD,
        &p,
        AtFlags::NO_AUTOMOUNT | AtFlags::SYMLINK_NOFOLLOW,
        StatxFlags::BASIC_STATS,
    )
    .ok()?;
    let (link_ok, link_dir) = if kind == EntryKind::Symlink {
        match statx(CWD, &p, AtFlags::NO_AUTOMOUNT, StatxFlags::TYPE) {
            Ok(t) => (
                Some(true),
                FileType::from_raw_mode(t.stx_mode.into()) == FileType::Directory,
            ),
            Err(_) => (Some(false), false),
        }
    } else {
        (None, false)
    };
    // lgetxattr has no AT_NO_AUTOMOUNT flag. Never request a mount's tags
    // just because its parent was listed.
    let boundary = md
        .stx_attributes
        .intersects(StatxAttributes::AUTOMOUNT | StatxAttributes::MOUNT_ROOT);
    let tags = if boundary {
        0
    } else {
        crate::tags::mask_for(&p)
    };
    Some(Metadata {
        size: md.stx_size,
        mtime: md.stx_mtime.tv_sec,
        mode: md.stx_mode.into(),
        uid: md.stx_uid,
        gid: md.stx_gid,
        dev: makedev(md.stx_dev_major, md.stx_dev_minor),
        ino: md.stx_ino,
        link_ok,
        link_dir,
        mount_root: kind == EntryKind::Dir
            && md.stx_attributes.contains(StatxAttributes::MOUNT_ROOT),
        tags,
    })
}

/// Is `path` the root of a mount? `statx` reports it directly (bind mounts
/// included, which a device-number comparison misses), and AT_NO_AUTOMOUNT
/// keeps an autofs point from being mounted just because it was listed.
/// Unknown (an old kernel) counts as no.
pub fn is_mount_root(path: &Path) -> bool {
    match statx(
        CWD,
        path,
        AtFlags::NO_AUTOMOUNT | AtFlags::SYMLINK_NOFOLLOW,
        StatxFlags::empty(),
    ) {
        Ok(r) => {
            r.stx_attributes_mask.contains(StatxAttributes::MOUNT_ROOT)
                && r.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
        }
        Err(_) => false,
    }
}

/// Fill metadata for a snapshot's entries. Symlinks are lstat'ed (never
/// followed) and separately probed for target existence.
///
/// Every entry is read. Use [`fill_metadata_for`] when only some rows are
/// on screen: a 100k folder whose sort does not depend on metadata settles
/// on the first screenful instead of on 100k `stat` calls.
pub fn fill_metadata(snap: &mut DirectorySnapshot, cancel: &CancelToken) {
    if fill_all_metadata(snap, cancel) {
        snap.sort_entries();
        snap.settled = true;
    }
}

/// Fill all metadata in place without sorting or building an index list.
/// Raw input remains unsettled even when all metadata has been attempted;
/// the caller tracks metadata readiness separately from CPU ordering readiness.
/// Cancellation preserves completed patches and the original entry order.
pub fn fill_metadata_unordered(snap: &mut DirectorySnapshot, cancel: &CancelToken) {
    snap.settled = false;
    fill_all_metadata(snap, cancel);
}

fn fill_all_metadata(snap: &mut DirectorySnapshot, cancel: &CancelToken) -> bool {
    let Some(dir) = snap.key.as_path().map(|p| p.to_path_buf()) else {
        return false;
    };
    for entry in &mut snap.entries {
        if cancel.is_cancelled() {
            return false;
        }
        if entry.meta.is_none() {
            entry.meta = stat_entry(&dir, &entry.name, entry.kind);
        }
    }
    !cancel.is_cancelled()
}

/// Fill metadata for the entries at `indices` only, leaving the rest `None`.
/// Returns false if cancelled part-way (what was read is kept).
pub fn fill_metadata_for(
    snap: &mut DirectorySnapshot,
    indices: &[usize],
    cancel: &CancelToken,
) -> bool {
    let Some(dir) = snap.key.as_path().map(|p| p.to_path_buf()) else {
        return false;
    };
    for &i in indices {
        if cancel.is_cancelled() {
            return false;
        }
        let Some(e) = snap.entries.get_mut(i) else {
            continue;
        };
        if e.meta.is_none() {
            e.meta = stat_entry(&dir, &e.name, e.kind);
        }
    }
    !cancel.is_cancelled()
}

/// How many rows count as "the first screen". Generous: a 4K portrait
/// monitor at compact density shows about 110 rows.
pub const FIRST_WINDOW: usize = 256;

/// Which rows of a listing to read metadata for before calling it settled:
/// the first `size` shown rows, plus `size` rows centred on `focus` (a file
/// the cursor is about to land on, e.g. "Show in folder"). `shown` is the
/// on-screen order as indices into the entries. Returns entry indices,
/// deduplicated, in on-screen order.
pub fn first_window(shown: &[usize], focus: Option<usize>, size: usize) -> Vec<usize> {
    let mut rows: Vec<usize> = (0..shown.len().min(size)).collect();
    if let Some(f) = focus.filter(|f| *f < shown.len()) {
        let lo = f.saturating_sub(size / 2);
        let hi = (lo + size).min(shown.len());
        rows.extend(lo..hi);
    }
    rows.sort_unstable();
    rows.dedup();
    rows.into_iter().map(|r| shown[r]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::SortField;
    use std::collections::HashSet;
    use std::fs;

    pub(super) fn tmpdir(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("gust-list-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn mount_roots_are_recognised() {
        // `/proc` is a mount on every Linux system; a plain folder is not.
        assert!(is_mount_root(Path::new("/proc")));
        assert!(
            stat_entry(Path::new("/"), OsStr::new("proc"), EntryKind::Dir)
                .unwrap()
                .mount_root
        );
        let d = tmpdir("mount");
        fs::create_dir(d.join("plain")).unwrap();
        assert!(!is_mount_root(&d.join("plain")));
        let meta = stat_entry(&d, OsStr::new("plain"), EntryKind::Dir).unwrap();
        assert!(!meta.mount_root);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn row_stat_preserves_the_link_and_file_identity() {
        use std::os::unix::fs::MetadataExt;
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("file"), b"three").unwrap();
        std::os::unix::fs::symlink("file", d.path().join("link")).unwrap();
        for (name, kind) in [("file", EntryKind::File), ("link", EntryKind::Symlink)] {
            let row = stat_entry(d.path(), OsStr::new(name), kind).unwrap();
            let md = fs::symlink_metadata(d.path().join(name)).unwrap();
            assert_eq!(
                (row.dev, row.ino, row.mode),
                (md.dev(), md.ino(), md.mode())
            );
            assert_eq!(
                (row.uid, row.gid, row.size, row.mtime),
                (md.uid(), md.gid(), md.size(), md.mtime())
            );
        }
    }

    #[test]
    fn a_link_to_a_folder_says_so() {
        let d = tmpdir("linkdir");
        fs::create_dir(d.join("sub")).unwrap();
        std::os::unix::fs::symlink("sub", d.join("to-sub")).unwrap();
        std::os::unix::fs::symlink("gone", d.join("dangling")).unwrap();
        let m = stat_entry(&d, OsStr::new("to-sub"), EntryKind::Symlink).unwrap();
        assert_eq!((m.link_ok, m.link_dir), (Some(true), true));
        let m = stat_entry(&d, OsStr::new("dangling"), EntryKind::Symlink).unwrap();
        assert_eq!((m.link_ok, m.link_dir), (Some(false), false));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lists_names_and_types_without_following_symlinks() {
        let d = tmpdir("kinds");
        fs::create_dir(d.join("sub")).unwrap();
        fs::write(d.join("a.txt"), b"hi").unwrap();
        std::os::unix::fs::symlink("/nonexistent-target", d.join("dangling")).unwrap();

        let key = LocationKey::local(&d);
        let snap = list_names(&key, 1, &CancelToken::new(), |_| {});
        assert_eq!(snap.complete, Completeness::Complete);

        let find = |n: &str| {
            snap.entries
                .iter()
                .find(|e| e.display_name() == n)
                .unwrap_or_else(|| panic!("missing {n}"))
                .kind
        };
        assert_eq!(find("sub"), EntryKind::Dir);
        assert_eq!(find("a.txt"), EntryKind::File);
        // A dangling symlink must list as a symlink, not vanish or error.
        assert_eq!(find("dangling"), EntryKind::Symlink);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn metadata_marks_dangling_symlink() {
        let d = tmpdir("dangling");
        std::os::unix::fs::symlink("/definitely/not/here", d.join("broken")).unwrap();
        let key = LocationKey::local(&d);
        let mut snap = list_names(&key, 1, &CancelToken::new(), |_| {});
        fill_metadata(&mut snap, &CancelToken::new());
        let e = snap
            .entries
            .iter()
            .find(|e| e.display_name() == "broken")
            .unwrap();
        assert_eq!(e.meta.unwrap().link_ok, Some(false));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn cancelled_listing_reports_failure_not_partial_success() {
        let d = tmpdir("cancel");
        for i in 0..10 {
            fs::write(d.join(format!("f{i}")), b"x").unwrap();
        }
        let key = LocationKey::local(&d);
        let tok = CancelToken::new();
        tok.cancel();
        let snap = list_names(&key, 1, &tok, |_| {});
        assert!(matches!(snap.complete, Completeness::Failed { .. }));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn missing_directory_fails_cleanly() {
        let key = LocationKey::local("/gust-does-not-exist-xyz");
        let snap = list_names(&key, 7, &CancelToken::new(), |_| {});
        assert!(matches!(snap.complete, Completeness::Failed { .. }));
        assert_eq!(snap.generation, 7, "generation survives failure");
    }

    #[test]
    fn size_sort_only_settles_after_metadata() {
        let d = tmpdir("settle");
        fs::write(d.join("big"), vec![0u8; 4096]).unwrap();
        fs::write(d.join("small"), b"x").unwrap();
        let key = LocationKey::local(&d);
        let mut snap = list_names(&key, 1, &CancelToken::new(), |_| {});
        snap.sort.field = SortField::Size;
        snap.settled = false;
        snap.sort_entries();
        assert!(!snap.settled);
        fill_metadata(&mut snap, &CancelToken::new());
        assert!(snap.settled);
        let names: Vec<_> = snap.entries.iter().map(|e| e.display_name()).collect();
        assert_eq!(names, vec!["small", "big"]);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn first_window_is_the_top_of_the_screen_plus_the_focus() {
        let shown: Vec<usize> = (0..1000).rev().collect(); // on-screen order != entry order
        let w = first_window(&shown, None, 10);
        assert_eq!(w, (990..1000).rev().collect::<Vec<_>>());
        let w = first_window(&shown, Some(500), 10);
        assert_eq!(w.len(), 20, "top 10 plus 10 around the focus: {w:?}");
        assert!(w.contains(&shown[500]));
        // A focus near the top overlaps and is not counted twice.
        assert_eq!(first_window(&shown, Some(3), 10).len(), 10);
        // Small folders: everything.
        assert_eq!(first_window(&[4, 2, 0], None, 256), vec![4, 2, 0]);
        assert!(first_window(&[], Some(9), 256).is_empty());
    }

    #[test]
    fn metadata_for_a_window_reads_only_those_rows() {
        let d = tmpdir("window");
        for i in 0..50 {
            fs::write(d.join(format!("f{i:02}")), vec![b'x'; i]).unwrap();
        }
        let key = LocationKey::local(&d);
        let mut snap = list_names(&key, 1, &CancelToken::new(), |_| {});
        let want = [0usize, 7, 49];
        assert!(fill_metadata_for(&mut snap, &want, &CancelToken::new()));
        for (i, e) in snap.entries.iter().enumerate() {
            assert_eq!(e.meta.is_some(), want.contains(&i), "row {i}");
        }
        // Sizes are real, not defaults.
        let e = &snap.entries[7];
        assert_eq!(
            e.meta.unwrap().size as usize,
            fs::metadata(d.join(&e.name)).unwrap().len() as usize
        );
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_cancelled_window_fill_says_so() {
        let d = tmpdir("window-cancel");
        fs::write(d.join("a"), b"a").unwrap();
        let key = LocationKey::local(&d);
        let mut snap = list_names(&key, 1, &CancelToken::new(), |_| {});
        let tok = CancelToken::new();
        tok.cancel();
        assert!(!fill_metadata_for(&mut snap, &[0], &tok));
        assert!(snap.entries[0].meta.is_none());
        fs::remove_dir_all(&d).ok();
    }

    /// The point of the window: a 100k folder must not cost 100k stats
    /// before it can settle. Guarded by count, not by wall time, so it
    /// cannot flake on a slow CI box.
    #[test]
    fn settling_a_big_name_sorted_folder_stats_one_screenful() {
        let d = tmpdir("window-big");
        let file_count = 3000;
        let mut expected = HashSet::with_capacity(file_count);
        for i in 0..file_count {
            let name = OsString::from(format!("n{i}"));
            fs::File::create(d.join(&name)).unwrap();
            expected.insert(name);
        }
        let key = LocationKey::local(&d);
        let mut callbacks = Vec::new();
        let mut snap = list_names(&key, 1, &CancelToken::new(), |snapshot| {
            callbacks.push((snapshot.complete.clone(), snapshot.entries.len()));
        });
        assert_eq!(snap.complete, Completeness::Complete);
        assert!(snap.settled, "a name sort settles on names alone");
        for entry in &snap.entries {
            assert!(
                expected.remove(&entry.name),
                "unexpected or duplicate entry: {:?}",
                entry.name
            );
        }
        assert!(expected.is_empty(), "{} entries missing", expected.len());
        assert_eq!(
            callbacks,
            [
                (Completeness::Partial { seen: 2000 }, 2000),
                (Completeness::Complete, file_count)
            ]
        );
        let shown: Vec<usize> = (0..snap.entries.len()).collect();
        let w = first_window(&shown, None, FIRST_WINDOW);
        fill_metadata_for(&mut snap, &w, &CancelToken::new());
        let read = snap.entries.iter().filter(|e| e.meta.is_some()).count();
        assert_eq!(read, FIRST_WINDOW);
        fs::remove_dir_all(&d).ok();
    }
}

#[cfg(test)]
mod unordered_tests {
    use super::*;
    use crate::entry::{compare_entries, SortField, SortSpec};
    use std::collections::BTreeMap;
    use std::fs;
    use std::os::unix::ffi::OsStrExt;

    #[test]
    fn raw_listing_and_metadata_match_sorted_wrappers_without_claiming_order() {
        let dir = super::tests::tmpdir("unordered");
        for (name, contents) in [
            (b"z10".as_slice(), b"abcdefgh".as_slice()),
            (b"a9", b"1"),
            (b".\xff", b"123"),
        ] {
            fs::write(dir.join(OsStr::from_bytes(name)), contents).unwrap();
        }
        fs::create_dir(dir.join("folder")).unwrap();
        std::os::unix::fs::symlink("a9", dir.join("link")).unwrap();
        let key = LocationKey::local(&dir);
        let mut terminal = None;
        let mut raw = list_names_unordered(&key, 42, &CancelToken::new(), |chunk| {
            assert!(!chunk.settled);
            if chunk.complete == Completeness::Complete {
                terminal = Some(
                    chunk
                        .entries
                        .iter()
                        .map(|e| e.name.clone())
                        .collect::<Vec<_>>(),
                );
            }
        });
        let mut sorted = list_names(&key, 42, &CancelToken::new(), |_| {});
        assert_eq!(raw.complete, sorted.complete);
        assert_eq!(raw.generation, sorted.generation);
        assert!(!raw.settled);
        assert!(sorted.settled);
        assert_eq!(
            terminal.unwrap(),
            raw.entries
                .iter()
                .map(|e| e.name.clone())
                .collect::<Vec<_>>()
        );
        let kinds = |entries: &[Entry]| {
            entries
                .iter()
                .map(|e| (e.name.clone(), e.kind))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(kinds(&raw.entries), kinds(&sorted.entries));
        assert!(raw.entries.iter().all(|e| e.meta.is_none()));
        // A deliberately reversed snapshot proves metadata never reorders it,
        // independently of filesystem enumeration order.
        raw.entries = sorted.entries.iter().rev().cloned().collect();
        raw.sort = SortSpec {
            field: SortField::Size,
            ascending: true,
            dirs_first: false,
        };
        sorted.sort = raw.sort;
        let before: Vec<_> = raw.entries.iter().map(|e| e.name.clone()).collect();
        fill_metadata_unordered(&mut raw, &CancelToken::new());
        fill_metadata(&mut sorted, &CancelToken::new());
        assert_eq!(
            before,
            raw.entries
                .iter()
                .map(|e| e.name.clone())
                .collect::<Vec<_>>()
        );
        assert!(!raw.settled);
        assert!(sorted.settled);
        assert!(sorted.entries.windows(2).all(|pair| !compare_entries(
            &pair[0],
            &pair[1],
            sorted.sort
        )
        .is_gt()));
        let metadata = |entries: &[Entry]| {
            entries
                .iter()
                .map(|e| (e.name.clone(), e.meta))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(metadata(&raw.entries), metadata(&sorted.entries));
        assert!(raw.entries.iter().all(|e| e.meta.is_some()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unordered_pre_cancel_preserves_order_and_does_not_claim_metadata_readiness() {
        let dir = super::tests::tmpdir("unordered-cancel");
        fs::write(dir.join("file"), b"contents").unwrap();
        let key = LocationKey::local(&dir);
        let mut raw = list_names_unordered(&key, 1, &CancelToken::new(), |_| {});
        let cancel = CancelToken::new();
        cancel.cancel();
        raw.settled = true;
        fill_metadata_unordered(&mut raw, &cancel);
        assert!(!raw.settled);
        assert_eq!(raw.entries[0].name, "file");
        assert!(raw.entries[0].meta.is_none());
        let cancelled =
            list_names_unordered(&key, 1, &cancel, |_| panic!("cancelled listing callback"));
        assert!(matches!(cancelled.complete, Completeness::Failed { .. }));
        assert!(!cancelled.settled);
        fs::remove_dir_all(dir).unwrap();
    }
}
