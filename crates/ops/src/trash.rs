//! Freedesktop Trash.
//!
//! Trash and permanent delete are different commands with different text
//! (DESIGN.md §8). Where trash is unsupported it stays unsupported — a delete
//! is never silently substituted.
//!
//! The trash directory is an explicit parameter, never read from process
//! globals inside the operation. That keeps tests honest (a test can never
//! accidentally touch the user's real Trash) and makes parallel execution
//! race-free.

#[path = "trash_volume.rs"]
mod volume;
pub(crate) use volume::lineage::Binding as TrashLineageBinding;
pub(crate) use volume::{authenticated_info, verify_info_original};
pub use volume::{
    locations, select_location, LegacyTrashNeedsRepair, RestoredReceipt, TrashLocation,
    TrashPartial, TrashReceipt,
};

use crate::anchor::resolve_parent;
use gust_core::location::Cap;
use std::io;
use std::path::{Path, PathBuf};

pub use volume::{
    prepare_empty, ConfirmedEmptyTrash, EmptyTrashError, EmptyTrashFailure, EmptyTrashOutcome,
    EmptyTrashPhase, EmptyTrashPlan, EmptyTrashProgress, EmptyTrashSummary,
};

/// A freedesktop trash location: `files/` holds the data, `info/` the records.
#[derive(Debug, Clone, PartialEq)]
pub struct TrashDir {
    pub files: PathBuf,
    pub info: PathBuf,
}

impl TrashDir {
    /// Build a trash rooted at `base` (i.e. `base/files`, `base/info`).
    pub fn at(base: impl AsRef<Path>) -> Self {
        let b = base.as_ref();
        TrashDir {
            files: b.join("files"),
            info: b.join("info"),
        }
    }

    /// The user's home trash: `$XDG_DATA_HOME/Trash`.
    ///
    /// Resolved once at the call site and passed down, so no deeper function
    /// depends on environment state.
    pub fn home() -> Option<Self> {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
        Some(TrashDir::at(base.join("Trash")))
    }

    /// The directory the trash lives in (used for the same-filesystem test).
    pub fn root(&self) -> &Path {
        self.files.parent().unwrap_or(Path::new("/"))
    }
}

/// Device id of a path, for the "is this the same filesystem?" test.
fn dev_of(p: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(p).ok().map(|m| m.dev())
}

/// Is trash available for `path` given `trash`?
///
/// A trash move is a rename, which cannot cross filesystems. Anything we
/// cannot prove reports `Unknown` rather than pretending.
pub fn trash_capability(path: &Path, trash: &TrashDir) -> Cap {
    // Compare against the nearest existing ancestor of the trash root, since
    // the trash dirs may not have been created yet.
    let mut probe = trash.root().to_path_buf();
    while !probe.exists() {
        match probe.parent() {
            Some(p) => probe = p.to_path_buf(),
            None => return Cap::Unknown,
        }
    }
    let src = path.parent().unwrap_or(path);
    match (dev_of(src), dev_of(&probe)) {
        (Some(a), Some(b)) if a == b => Cap::Yes,
        (Some(_), Some(_)) => {
            // The explicit supplied location is on another volume. Selection
            // is separate; never substitute a permanent delete here.
            Cap::Unknown
        }
        _ => Cap::Unknown,
    }
}

/// Device of the nearest existing ancestor of `trash`'s root: the filesystem
/// its directories are, or would be created, on.
fn trash_dev(trash: &TrashDir) -> Option<u64> {
    trash.root().ancestors().find_map(dev_of)
}

/// Is `item` itself on the Trash's filesystem? Its own no-follow device, as
/// `TrashLocation::trash_path` checks it: a btrfs subvolume root (or a mount
/// point) has its own device even where its parent matches. A path that does
/// not exist yet answers for the folder it would be in.
fn item_capability(item: &Path, trash_dev: Option<u64>) -> Cap {
    use std::os::unix::fs::MetadataExt;
    let own = std::fs::symlink_metadata(item)
        .map(|m| m.dev())
        .ok()
        .or_else(|| item.parent().and_then(dev_of));
    match (own, trash_dev) {
        (Some(a), Some(b)) if a == b => Cap::Yes,
        _ => Cap::Unknown,
    }
}

/// What the ordinary Delete action may do with a batch of items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteRoute {
    /// Every item can be moved to the Trash.
    Trash,
    /// Trash is genuinely unavailable (another filesystem): only a separately
    /// confirmed permanent delete is possible.
    Permanent,
    /// Neither. An item is a mounted filesystem or holds the Trash, or its
    /// filesystem cannot be identified. The reason is a user-facing sentence.
    Refused(String),
}

impl DeleteRoute {
    /// Button and menu wording. Trash and permanent delete never share one.
    pub fn label(&self) -> &'static str {
        match self {
            DeleteRoute::Trash => action_label(Cap::Yes),
            DeleteRoute::Permanent => action_label(Cap::No),
            DeleteRoute::Refused(_) => "Delete…",
        }
    }
}

/// Decide Delete for the exact items it will act on.
///
/// Never from the folder on screen: `trash_capability` answers for a path's
/// parent, and a folder that is a mount point or btrfs subvolume root sits on
/// another filesystem than its parent. Refusals come first, so a mounted
/// child or a Trash directory is never offered as a permanent delete either —
/// including when no home Trash exists (`trash` is `None`).
pub fn delete_route<P: AsRef<Path>>(paths: &[P], trash: Option<&TrashDir>) -> DeleteRoute {
    match volume::mounts() {
        Ok(mounts) => {
            let trash_dev = trash.and_then(trash_dev);
            delete_route_with(paths, trash, &mounts, resolve_parent_dirs(), |p| {
                item_capability(p, trash_dev)
            })
        }
        Err(e) => DeleteRoute::Refused(format!(
            "Could not tell which filesystem this is on ({e}) — nothing was deleted."
        )),
    }
}

/// `path` with its parent directories' symlinks resolved and its final
/// component kept as is (a symlink item is unlinked, never followed). The
/// nearest existing ancestor is resolved and any missing tail kept; each
/// folder is resolved once.
fn resolve_parent_dirs() -> impl FnMut(&Path) -> PathBuf {
    let mut seen: std::collections::HashMap<PathBuf, PathBuf> = Default::default();
    move |p: &Path| {
        let (Some(parent), Some(name)) = (p.parent(), p.file_name()) else {
            return p.to_path_buf();
        };
        seen.entry(parent.to_path_buf())
            .or_insert_with(|| {
                parent
                    .ancestors()
                    .find_map(|a| {
                        let real = std::fs::canonicalize(a).ok()?;
                        Some(real.join(parent.strip_prefix(a).ok()?))
                    })
                    .unwrap_or_else(|| parent.into())
            })
            .join(name)
    }
}

/// Why the ordinary Delete must not touch `p`, judged by this one spelling.
fn protected(
    p: &Path,
    name: &str,
    trash_roots: &[PathBuf],
    mounts: &gust_core::mount_table::MountInfo,
) -> Option<String> {
    let top = match mounts.resolve(p) {
        // Permanent deletion walks into a mount; Trash cannot rename one.
        Ok(mount) if mount.mount_point == p => {
            return Some(format!(
                "{name} is a mounted filesystem — unmount it instead; nothing was deleted."
            ))
        }
        Ok(mount) => &mount.mount_point,
        Err(_) => {
            return Some(format!(
                "Could not tell which filesystem {name} is on — nothing was deleted."
            ))
        }
    };
    // Trash contents leave only through Empty Trash: the home Trash and
    // this volume's freedesktop Trash directories alike.
    let uid = rustix::process::geteuid().as_raw();
    let volume = [top.join(".Trash"), top.join(format!(".Trash-{uid}"))];
    trash_roots
        .iter()
        .chain(&volume)
        .any(|r| p.starts_with(r) || r.starts_with(p))
        .then(|| format!("{name} holds the Trash — use Empty Trash instead; nothing was deleted."))
}

fn delete_route_with<P: AsRef<Path>>(
    paths: &[P],
    trash: Option<&TrashDir>,
    mounts: &gust_core::mount_table::MountInfo,
    mut resolve: impl FnMut(&Path) -> PathBuf,
    device: impl Fn(&Path) -> Cap,
) -> DeleteRoute {
    if paths.is_empty() {
        return DeleteRoute::Refused("Nothing is selected.".into());
    }
    let mut trash_roots = Vec::new();
    if let Some(t) = trash {
        trash_roots.push(t.root().to_path_buf());
        trash_roots.push(resolve(t.root()));
    }
    let mut aliased = None;
    for p in paths.iter().map(AsRef::as_ref) {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string());
        // Both spellings: a folder opened through a directory symlink must
        // not hide the mount or Trash it really is in.
        let real = resolve(p);
        for spelling in [p, real.as_path()] {
            if let Some(why) = protected(spelling, &name, &trash_roots, mounts) {
                return DeleteRoute::Refused(why);
            }
        }
        if real != p && aliased.is_none() {
            aliased = Some(name);
        }
    }
    let Some(trash) = trash else {
        return DeleteRoute::Permanent;
    };
    // Trash and its admission stay on the lexical path: it is the path
    // `trash_path` will be given.
    if paths.iter().any(|p| device(p.as_ref()) != Cap::Yes) {
        return DeleteRoute::Permanent;
    }
    // `trash_path` opens every parent folder without following symlinks, so
    // an item reached through a linked folder cannot be moved to the Trash.
    // Say so up front rather than promise a move that will refuse.
    if let Some(name) = aliased {
        return DeleteRoute::Refused(format!(
            "{name} is in a folder opened through a link — open the folder itself to move it to the Trash; nothing was deleted."
        ));
    }
    // Equal devices are not enough: the move also requires every item's own
    // mount to be the Trash's. An item inside a same-device bind mount is
    // refused by Trash, which leaves permanent deletion.
    let location = TrashLocation {
        trash: trash.clone(),
        topdir: None,
    };
    match location.admits_all_with(paths, mounts) {
        Ok(()) => DeleteRoute::Trash,
        Err(_) => DeleteRoute::Permanent,
    }
}

fn percent_encode(bytes: &[u8]) -> String {
    let mut s = String::new();
    for &b in bytes {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/');
        if unreserved {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Now, in LOCAL time: the freedesktop Trash spec's DeletionDate is local,
/// and GIO/Nautilus write it that way, so records must agree.
fn iso_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + gust_core::properties::local_offset_seconds();
    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil_from_days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}")
}

/// Result of a trash operation — enough to restore it.
#[derive(Debug, Clone)]
pub struct TrashedItem {
    pub original: PathBuf,
    pub trashed_name: std::ffi::OsString,
    pub info_file: PathBuf,
}

/// Move a file into `trash`, writing the `.trashinfo` record first.
///
/// Returns `Err(Unsupported)` if trash is unavailable — the caller must then
/// offer a clearly-labelled permanent delete, not silently perform one.
pub fn trash_path(path: &Path, trash: &TrashDir) -> io::Result<TrashedItem> {
    if trash_capability(path, trash) != Cap::Yes {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "trash is not available for this location",
        ));
    }
    TrashLocation {
        trash: trash.clone(),
        topdir: None,
    }
    .trash_path(path, &gust_core::lister::CancelToken::new())
    .map(|receipt| receipt.item)
}

/// Restore without replacing any current name. Typed callers retain the
/// stronger original data/info identity receipt across this operation.
pub fn restore(item: &TrashedItem, trash: &TrashDir) -> io::Result<()> {
    let location = TrashLocation {
        trash: trash.clone(),
        topdir: None,
    };
    let cancel = gust_core::lister::CancelToken::new();
    let receipt = location.receipt_named(&item.trashed_name, &cancel)?;
    if receipt.item.original != item.original || receipt.item.info_file != item.info_file {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Trash receipt changed; data was preserved",
        ));
    }
    location.restore(&receipt, &cancel).map(|_| ())
}

/// One item in the Trash, as the Trash view lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct TrashEntry {
    /// Name inside `files/` (unique within the Trash).
    pub trashed_name: std::ffi::OsString,
    /// Where it was deleted from.
    pub original: PathBuf,
    /// `YYYY-MM-DDThh:mm:ss`, as the record says.
    pub deleted: String,
}

/// Existing restorable records, newest first. Compatibility callers retain
/// their Vec result; typed location callers can inspect enumeration errors.
pub fn list(trash: &TrashDir) -> Vec<TrashEntry> {
    list_checked(trash).unwrap_or_default()
}
/// Checked compatibility listing: layout and enumeration errors stay visible.
pub fn list_checked(trash: &TrashDir) -> io::Result<Vec<TrashEntry>> {
    TrashLocation {
        trash: trash.clone(),
        topdir: None,
    }
    .list()
}

pub fn restore_named(trash: &TrashDir, name: &std::ffi::OsStr) -> io::Result<()> {
    let location = TrashLocation {
        trash: trash.clone(),
        topdir: None,
    };
    let cancel = gust_core::lister::CancelToken::new();
    let receipt = location.receipt_named(name, &cancel)?;
    location.restore(&receipt, &cancel).map(|_| ())
}

/// Permanently delete. Deliberately separate from `trash_path`, and callers
/// must have shown a distinct confirmation.
pub fn delete_permanently(path: &Path) -> io::Result<()> {
    let (dir, name) = resolve_parent(path)?;
    let st = dir.stat_child(&name)?;
    let is_dir = (st.st_mode & 0o170000) == 0o040000;
    if is_dir {
        rustix::fs::unlinkat(dir.as_fd(), &name, rustix::fs::AtFlags::REMOVEDIR)?;
    } else {
        rustix::fs::unlinkat(dir.as_fd(), &name, rustix::fs::AtFlags::empty())?;
    }
    Ok(())
}

/// Wording shown to the user. Trash and delete must never share a label.
pub fn action_label(cap: Cap) -> &'static str {
    match cap {
        Cap::Yes => "Move to Trash",
        _ => "Delete permanently…",
    }
}

pub fn is_destructive_without_recovery(cap: Cap) -> bool {
    cap != Cap::Yes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Every test gets a PRIVATE trash inside its own temp dir. No environment
    /// variable is touched, so tests are parallel-safe and the user's real
    /// Trash can never be reached.
    fn fixture(tag: &str) -> (PathBuf, TrashDir) {
        let root = std::env::temp_dir().join(format!(
            "gust-trash-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("work")).unwrap();
        let trash = TrashDir::at(root.join("Trash"));
        (root, trash)
    }

    #[test]
    fn trash_then_restore_round_trip() {
        let (root, trash) = fixture("roundtrip");
        let f = root.join("work/doc.txt");
        fs::write(&f, b"important").unwrap();

        let item = trash_path(&f, &trash).unwrap();
        assert!(!f.exists(), "file left its original location");
        assert!(item.info_file.exists(), "trashinfo written");

        restore(&item, &trash).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"important");
        assert!(!item.info_file.exists(), "info cleaned up after restore");
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn trashinfo_percent_encodes_the_original_path() {
        let (root, trash) = fixture("encode");
        let f = root.join("work/a b#c.txt");
        fs::write(&f, b"x").unwrap();
        let item = trash_path(&f, &trash).unwrap();
        let info = fs::read_to_string(&item.info_file).unwrap();
        assert!(info.contains("%20"), "space encoded: {info}");
        assert!(info.contains("%23"), "hash encoded: {info}");
        assert!(info.starts_with("[Trash Info]"));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn second_file_with_same_name_gets_a_distinct_slot() {
        let (root, trash) = fixture("dupe");
        for i in 0..2 {
            let f = root.join("work/same.txt");
            fs::write(&f, format!("copy {i}")).unwrap();
            trash_path(&f, &trash).unwrap();
        }
        let n = fs::read_dir(&trash.files).unwrap().count();
        assert_eq!(n, 2, "both files kept, neither overwritten");
        let infos = fs::read_dir(&trash.info).unwrap().count();
        assert_eq!(infos, 2, "each has its own restore record");
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn restore_refuses_to_overwrite_a_new_file_at_the_original_path() {
        let (root, trash) = fixture("occupied");
        let f = root.join("work/doc.txt");
        fs::write(&f, b"old").unwrap();
        let item = trash_path(&f, &trash).unwrap();
        // The user created NEW work at the same path afterwards.
        fs::write(&f, b"new work").unwrap();
        let err = restore(&item, &trash).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&f).unwrap(), b"new work", "new work preserved");
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn trash_and_delete_have_different_labels() {
        assert_ne!(action_label(Cap::Yes), action_label(Cap::No));
        assert!(action_label(Cap::Yes).contains("Trash"));
        assert!(action_label(Cap::No).contains("permanently"));
        assert!(is_destructive_without_recovery(Cap::Unknown));
        assert!(!is_destructive_without_recovery(Cap::Yes));
    }

    #[test]
    fn cross_filesystem_trash_refuses_instead_of_deleting() {
        // A trash on a different filesystem cannot be reached by rename.
        // The file must survive, and the error must be explicit.
        let (root, _) = fixture("crossfs");
        let f = root.join("work/keepme.txt");
        fs::write(&f, b"precious").unwrap();

        // /dev/shm is a separate tmpfs mount from the test's filesystem.
        let other = TrashDir::at("/dev/shm/gust-not-my-trash");
        if dev_of(Path::new("/dev/shm")) != dev_of(&root) {
            let cap = trash_capability(&f, &other);
            assert_ne!(cap, Cap::Yes, "different filesystem must not claim trash");
            let err = trash_path(&f, &other).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported);
            assert_eq!(
                fs::read(&f).unwrap(),
                b"precious",
                "refused trash must never delete the file"
            );
        }
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn delete_route_answers_for_the_items_not_the_folder() {
        // A file directly inside a mount point: its folder is on another
        // filesystem than the folder's parent. Asking about the folder (as the
        // delete dialog used to) says Yes; trashing the file then refuses.
        struct Owned(PathBuf);
        impl Drop for Owned {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let name = format!(
            "gust-batch-cap-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        // A writable directory that is its own mount, on another filesystem
        // than its parent. /dev/shm is a tmpfs almost everywhere (including
        // CI runners, whose /tmp is on the root filesystem).
        // Exclusive creation: never overwrite, and later remove, only our own.
        let found = ["/dev/shm", "/tmp"]
            .into_iter()
            .map(Path::new)
            .find_map(|m| {
                let parent = m.parent()?;
                if dev_of(m).is_none() || dev_of(m) == dev_of(parent) {
                    return None;
                }
                let created = fs::File::options()
                    .write(true)
                    .create_new(true)
                    .open(m.join(&name))
                    .ok()?;
                Some((m, created, Owned(m.join(&name))))
            });
        let Some((mount, mut created, file)) = found else {
            gust_testkit::skip!(
                "SEPARATE_MOUNT",
                "no writable directory is its own filesystem"
            );
        };
        std::io::Write::write_all(&mut created, b"keep").unwrap();
        // A trash that does not exist yet is probed at its nearest existing
        // ancestor: the mount point's parent filesystem.
        let trash = TrashDir::at(mount.parent().unwrap().join("gust-no-such-dir/Trash"));

        assert_eq!(trash_capability(mount, &trash), Cap::Yes, "folder probe");
        // An entry with its own device under a matching parent — the shape
        // of a btrfs subvolume root selected from its parent — is judged by
        // its own no-follow device, as trash_path judges it.
        assert_ne!(item_capability(mount, trash_dev(&trash)), Cap::Yes);
        assert_eq!(
            delete_route(std::slice::from_ref(&file.0), Some(&trash)),
            DeleteRoute::Permanent,
            "the item itself cannot be trashed"
        );
        assert_eq!(
            trash_path(&file.0, &trash).unwrap_err().kind(),
            io::ErrorKind::Unsupported,
            "and trash_path agrees"
        );
        // The mount point itself, selected from its parent: same device as
        // the Trash, yet neither trashable nor permanently deletable.
        assert!(
            matches!(
                delete_route(&[mount], Some(&trash)),
                DeleteRoute::Refused(_)
            ),
            "a mounted child is refused, never offered as a permanent delete"
        );
        assert_eq!(fs::read(&file.0).unwrap(), b"keep");
    }

    fn rows(rows: &[(u64, u64, &str)]) -> gust_core::mount_table::MountInfo {
        let text: String = rows
            .iter()
            .map(|(id, parent, path)| format!("{id} {parent} 0:1 / {path} rw - ext4 source rw\n"))
            .collect();
        volume::parse_mounts(text.as_bytes()).unwrap()
    }

    #[test]
    fn delete_route_refuses_mounts_and_the_trash_before_offering_deletion() {
        // Equal devices throughout: only mount identity tells them apart.
        let mounts = rows(&[(1, 0, "/"), (2, 1, "/home"), (3, 2, "/home/u/bound")]);
        let trash = TrashDir::at("/home/u/.local/share/Trash");
        let route = |paths: &[&str], cap: Cap| {
            let paths: Vec<&Path> = paths.iter().map(Path::new).collect();
            delete_route_with(&paths, Some(&trash), &mounts, Path::to_path_buf, |_| cap)
        };
        let refused = |r: DeleteRoute| matches!(r, DeleteRoute::Refused(_));

        assert_eq!(route(&["/home/u/notes"], Cap::Yes), DeleteRoute::Trash);
        assert_eq!(
            route(&["/home/u/notes"], Cap::Unknown),
            DeleteRoute::Permanent
        );
        assert_eq!(
            route(&["/home/u/bound/duet.png"], Cap::Yes),
            DeleteRoute::Permanent,
            "a plain file in a same-device bind mount cannot be renamed into Trash"
        );
        for cap in [Cap::Yes, Cap::Unknown] {
            assert!(
                refused(route(&["/home/u/bound"], cap)),
                "a mounted child is never deleted through the file list"
            );
            assert!(refused(route(&["/home/u/notes", "/home/u/bound"], cap)));
            assert!(
                refused(route(&["/home/u/.local"], cap)),
                "an ancestor of the Trash"
            );
            assert!(
                refused(route(&["/home/u/.local/share/Trash/files/x"], cap)),
                "Trash contents leave only through Empty Trash"
            );
        }
        assert!(refused(route(&[], Cap::Yes)));
    }

    #[test]
    fn delete_route_refuses_volume_trash_and_judges_each_item() {
        let uid = rustix::process::geteuid().as_raw();
        let mounts = rows(&[(1, 0, "/"), (2, 1, "/home"), (3, 1, "/media/usb")]);
        let trash = TrashDir::at("/home/u/.local/share/Trash");
        let refused = |paths: &[String]| {
            let paths: Vec<&Path> = paths.iter().map(Path::new).collect();
            matches!(
                delete_route_with(&paths, Some(&trash), &mounts, Path::to_path_buf, |_| {
                    Cap::Unknown
                }),
                DeleteRoute::Refused(_)
            )
        };
        for trash_path in [
            format!("/media/usb/.Trash-{uid}"),
            format!("/media/usb/.Trash-{uid}/files/photo"),
            "/media/usb/.Trash".to_string(),
            format!("/media/usb/.Trash/{uid}/info/photo.trashinfo"),
        ] {
            assert!(refused(std::slice::from_ref(&trash_path)), "{trash_path}");
        }
        assert!(!refused(&["/media/usb/photo".to_string()]));

        // Each item answers for itself; a subvolume root beside a plain file
        // makes the whole batch permanent, as trash_path would refuse it.
        let paths = [Path::new("/home/u/notes"), Path::new("/home/u/subvol")];
        let route = delete_route_with(&paths, Some(&trash), &mounts, Path::to_path_buf, |p| {
            if p.ends_with("subvol") {
                Cap::Unknown
            } else {
                Cap::Yes
            }
        });
        assert_eq!(route, DeleteRoute::Permanent);
        assert_eq!(DeleteRoute::Trash.label(), action_label(Cap::Yes));
        assert_eq!(DeleteRoute::Permanent.label(), action_label(Cap::No));
    }

    #[test]
    fn delete_route_sees_through_directory_aliases() {
        // A folder opened through a symlink: lexically the item is in the
        // fixture, really it is the root volume's own Trash directory.
        let (root, trash) = fixture("alias");
        let alias = root.join("work/volume");
        std::os::unix::fs::symlink("/", &alias).unwrap();
        let uid = rustix::process::geteuid().as_raw();
        for name in [format!(".Trash-{uid}"), ".Trash".to_string()] {
            let item = alias.join(&name).join("files");
            for home in [Some(&trash), None] {
                assert!(
                    matches!(delete_route(&[&item], home), DeleteRoute::Refused(_)),
                    "{} through an alias (home Trash: {})",
                    item.display(),
                    home.is_some()
                );
            }
        }
        // The alias itself is a symlink item: unlinked, never followed.
        assert!(!matches!(
            delete_route(&[&alias], Some(&trash)),
            DeleteRoute::Refused(_)
        ));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn delete_route_and_trash_path_agree_through_a_linked_folder() {
        // Same filesystem as the Trash, but reached through a symlinked
        // folder: trash_path refuses it, so the route must not promise it.
        let (root, trash) = fixture("linked");
        fs::create_dir_all(root.join("work/real")).unwrap();
        fs::write(root.join("work/real/doc.txt"), b"keep").unwrap();
        std::os::unix::fs::symlink(root.join("work/real"), root.join("work/link")).unwrap();
        let direct = root.join("work/real/doc.txt");
        let linked = root.join("work/link/doc.txt");
        assert_eq!(delete_route(&[&direct], Some(&trash)), DeleteRoute::Trash);
        assert!(trash_path(&linked, &trash).is_err(), "the move refuses");
        let route = delete_route(&[&linked], Some(&trash));
        assert!(
            matches!(&route, DeleteRoute::Refused(why) if why.contains("link")),
            "{route:?}"
        );
        assert_eq!(fs::read(&direct).unwrap(), b"keep");
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn protections_hold_without_a_home_trash() {
        let mounts = rows(&[(1, 0, "/"), (2, 1, "/media/usb")]);
        let uid = rustix::process::geteuid().as_raw();
        let route = |p: &str| {
            delete_route_with(&[Path::new(p)], None, &mounts, Path::to_path_buf, |_| {
                Cap::Yes
            })
        };
        assert!(matches!(route("/media/usb"), DeleteRoute::Refused(_)));
        assert!(matches!(
            route(&format!("/media/usb/.Trash-{uid}/files/x")),
            DeleteRoute::Refused(_)
        ));
        assert_eq!(route("/media/usb/photo"), DeleteRoute::Permanent);
    }

    #[test]
    fn delete_route_needs_every_item() {
        let (root, trash) = fixture("batch");
        let a = root.join("work/a");
        fs::write(&a, b"a").unwrap();
        assert_eq!(delete_route(&[&a], Some(&trash)), DeleteRoute::Trash);
        let elsewhere = Path::new("/dev/shm/gust-batch-elsewhere");
        if dev_of(Path::new("/dev/shm")) != dev_of(&root) {
            assert_eq!(
                delete_route(&[a.as_path(), elsewhere], Some(&trash)),
                DeleteRoute::Permanent,
                "one item off the trash volume makes the batch permanent"
            );
        }
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn permanent_delete_removes_file() {
        let (root, _) = fixture("perm");
        let f = root.join("work/gone.txt");
        fs::write(&f, b"x").unwrap();
        delete_permanently(&f).unwrap();
        assert!(!f.exists());
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn home_trash_points_under_the_data_dir() {
        // Resolution only — nothing is created or moved.
        if let Some(t) = TrashDir::home() {
            assert!(t.files.ends_with("Trash/files"));
            assert!(t.info.ends_with("Trash/info"));
        }
    }
}
