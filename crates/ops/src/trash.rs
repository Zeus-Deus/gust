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
    existing_locations, locations, select_location, LegacyTrashNeedsRepair, RestoredReceipt,
    TrashLocation, TrashPartial, TrashReceipt,
};

use crate::anchor::{resolve_parent, FileIdentity};
use gust_core::lister::CancelToken;
use gust_core::location::Cap;
use gust_core::mount_table::{MountInfo, MountRecord};
use std::io;
use std::os::unix::fs::MetadataExt;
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

/// Is `item` itself on the Trash's filesystem? Its own no-follow device, as
/// `TrashLocation::trash_path` checks it: a btrfs subvolume root (or a mount
/// point) has its own device even where its parent matches. A path that does
/// not exist yet answers for the folder it would be in.
fn item_capability(item: &Path, trash_dev: Option<u64>) -> Cap {
    let own = match std::fs::symlink_metadata(item) {
        Ok(meta) => Some(meta.dev()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => item.parent().and_then(dev_of),
        Err(_) => None,
    };
    match (own, trash_dev) {
        (Some(a), Some(b)) if a == b => Cap::Yes,
        (Some(_), Some(_)) => Cap::No,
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

pub enum DeletePlan {
    Trash(Vec<PlannedTrash>),
    Permanent(Vec<FileIdentity>),
    Refused(String),
}

/// A read-only admission of one exact source to its chosen Trash location.
pub struct PlannedTrash {
    path: PathBuf,
    location: TrashLocation,
    source: FileIdentity,
    trash_roots: std::sync::Arc<[PathBuf]>,
}

impl PlannedTrash {
    /// Keep a batch's total retained inventory within the per-tree bound.
    pub const MAX_BATCH_ENTRIES: usize = crate::history_tree::MAX_ENTRIES;

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn execute(
        self,
        remaining_entries: usize,
        cancel: &CancelToken,
    ) -> io::Result<TrashReceipt> {
        let mounts = volume::mounts()?;
        if let DeleteRoute::Refused(why) = permanent_route(
            &[(self.path.clone(), self.path.display().to_string())],
            &self.trash_roots,
            &mounts,
        ) {
            return Err(io::Error::other(why));
        }
        self.location
            .trash_path_matching(&self.path, Some(self.source), remaining_entries, cancel)
    }
}

/// Plan the normal Delete command without creating Trash directories or moving
/// data. Permanent fallback retains the legacy scope and never includes an
/// item that has a usable Trash.
pub fn plan_delete(paths: &[PathBuf], folder: &Path, home: Option<&TrashDir>) -> DeletePlan {
    match plan_delete_checked(paths, folder, home) {
        Ok(plan) => plan,
        Err(why) => DeletePlan::Refused(why),
    }
}

fn plan_delete_checked(
    paths: &[PathBuf],
    folder: &Path,
    home: Option<&TrashDir>,
) -> Result<DeletePlan, String> {
    if paths.is_empty() {
        return Err("Nothing is selected.".into());
    }
    let mounts = volume::mounts().map_err(|e| {
        format!(
            "Could not tell which filesystem this is on ({}) — nothing was deleted.",
            io_words(&e)
        )
    })?;
    let mut resolve = resolve_parent_dirs();
    let trash_roots = std::sync::Arc::<[PathBuf]>::from(protected_trash_roots(home, &mut resolve)?);
    let mut resolved = Vec::with_capacity(paths.len());
    for path in paths {
        resolved.push(checked_target(path, &trash_roots, &mounts, &mut resolve)?);
    }
    if let DeleteRoute::Refused(why) = permanent_route(&resolved, &trash_roots, &mounts) {
        return Err(why);
    }

    let mut admitted = Vec::with_capacity(paths.len());
    let mut unavailable = None;
    for (path, (real, name)) in paths.iter().zip(resolved) {
        match volume::select_location_with_home(&real, home, &mounts) {
            Ok(location) => {
                if path != &real {
                    return Err(linked_source(&name));
                }
                location
                    .admit(path, &mounts)
                    .map_err(|e| trash_refusal(&name, &e))?;
                let source = FileIdentity::of_path(path).map_err(|e| trash_refusal(&name, &e))?;
                admitted.push(PlannedTrash {
                    path: path.clone(),
                    location,
                    source,
                    trash_roots: trash_roots.clone(),
                });
            }
            Err(e) if e.kind() == io::ErrorKind::Unsupported => {
                unavailable.get_or_insert_with(|| trash_refusal(&name, &e));
            }
            Err(e) => return Err(trash_refusal(&name, &e)),
        }
    }
    if let Some(why) = unavailable {
        if !admitted.is_empty() {
            return Err(why);
        }
        let route = delete_route(paths, home);
        if route == DeleteRoute::Permanent
            && home
                .is_none_or(|home| is_destructive_without_recovery(trash_capability(folder, home)))
        {
            let identities = paths
                .iter()
                .map(|path| FileIdentity::of_path(path))
                .collect::<io::Result<Vec<_>>>()
                .map_err(|error| {
                    format!(
                        "Could not verify the selected items ({}) — nothing was deleted.",
                        io_words(&error)
                    )
                })?;
            return Ok(DeletePlan::Permanent(identities));
        }
        return Err(why);
    }
    volume::writable_source_parents(paths).map_err(|e| {
        format!(
            "Could not move the selected items to the Trash ({}) — nothing was deleted.",
            io_words(&e)
        )
    })?;
    Ok(DeletePlan::Trash(admitted))
}

/// The system's own words for an error, without its number: "Permission
/// denied", never "Permission denied (os error 13)".
pub fn io_words(error: &io::Error) -> String {
    let text = error.to_string();
    match text.split_once(" (os error") {
        Some((words, _)) => words.to_string(),
        None => text,
    }
}

fn trash_refusal(name: &str, error: &io::Error) -> String {
    format!(
        "{name} cannot be moved to the Trash ({}) — nothing was deleted.",
        io_words(error)
    )
}

fn linked_source(name: &str) -> String {
    format!("{name} is in a folder opened through a link — open the folder itself to move it to the Trash; nothing was deleted.")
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
            let trash_dev = match trash.map(|t| volume::nearest_dev(t.root())).transpose() {
                Ok(device) => device,
                Err(e) => {
                    return DeleteRoute::Refused(format!(
                        "Could not locate a usable Trash ({}) — nothing was deleted.",
                        io_words(&e)
                    ));
                }
            };
            let route = delete_route_with(paths, trash, &mounts, resolve_parent_dirs(), |p| {
                item_capability(p, trash_dev)
            });
            if let (DeleteRoute::Trash, Some((trash, dev))) = (&route, trash.zip(trash_dev)) {
                let location = TrashLocation {
                    trash: trash.clone(),
                    topdir: None,
                };
                if let Err(e) = volume::usable(&location, dev) {
                    return DeleteRoute::Refused(format!(
                        "Could not use the Trash ({}) — nothing was deleted.",
                        io_words(&e)
                    ));
                }
                if let Err(e) = volume::writable_source_parents(paths) {
                    return DeleteRoute::Refused(format!(
                        "Could not move the selected items to the Trash ({}) — nothing was deleted.",
                        io_words(&e)
                    ));
                }
            }
            route
        }
        Err(e) => DeleteRoute::Refused(format!(
            "Could not tell which filesystem this is on ({}) — nothing was deleted.",
            io_words(&e)
        )),
    }
}

/// `path` with its parent directories' symlinks resolved and its final
/// component kept as is (a symlink item is unlinked, never followed). The
/// nearest existing ancestor is resolved and any missing tail kept; each
/// folder is resolved once.
fn resolve_parent_dirs() -> impl FnMut(&Path) -> Option<PathBuf> {
    let mut seen: std::collections::HashMap<PathBuf, Option<PathBuf>> = Default::default();
    move |p: &Path| {
        let (Some(parent), Some(name)) = (p.parent(), p.file_name()) else {
            return Some(p.to_path_buf());
        };
        seen.entry(parent.to_path_buf())
            .or_insert_with(|| {
                for ancestor in parent.ancestors() {
                    match std::fs::canonicalize(ancestor) {
                        Ok(real) => return Some(real.join(parent.strip_prefix(ancestor).ok()?)),
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(_) => return None,
                    }
                }
                None
            })
            .as_ref()
            .map(|dir| dir.join(name))
    }
}

fn overlaps(p: &Path, root: &Path) -> bool {
    p.starts_with(root) || root.starts_with(p)
}

/// Why the ordinary Delete must not touch `p`, judged by this one spelling.
fn protected(p: &Path, name: &str, trash_roots: &[PathBuf], mounts: &MountInfo) -> Option<String> {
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
        .any(|r| overlaps(p, r))
        .then(|| format!("{name} holds the Trash — use Empty Trash instead; nothing was deleted."))
}

fn protected_trash_roots(
    trash: Option<&TrashDir>,
    resolve: &mut impl FnMut(&Path) -> Option<PathBuf>,
) -> Result<Vec<PathBuf>, String> {
    let Some(trash) = trash else {
        return Ok(Vec::new());
    };
    let real = resolve(trash.root()).ok_or("Could not locate the Trash — nothing was deleted.")?;
    Ok(vec![trash.root().to_path_buf(), real])
}

fn checked_target(
    path: &Path,
    trash_roots: &[PathBuf],
    mounts: &MountInfo,
    resolve: &mut impl FnMut(&Path) -> Option<PathBuf>,
) -> Result<(PathBuf, String), String> {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    // Both spellings protect the actual mount and Trash when browsing a link.
    let real = resolve(path).ok_or_else(|| {
        format!("Could not resolve the folder containing {name} — nothing was deleted.")
    })?;
    for spelling in [path, &real] {
        if let Some(why) = protected(spelling, &name, trash_roots, mounts) {
            return Err(why);
        }
    }
    Ok((real, name))
}

fn delete_route_with<P: AsRef<Path>>(
    paths: &[P],
    trash: Option<&TrashDir>,
    mounts: &MountInfo,
    mut resolve: impl FnMut(&Path) -> Option<PathBuf>,
    device: impl Fn(&Path) -> Cap,
) -> DeleteRoute {
    if paths.is_empty() {
        return DeleteRoute::Refused("Nothing is selected.".into());
    }
    let location = trash.map(|trash| TrashLocation {
        trash: trash.clone(),
        topdir: None,
    });
    let trash_roots = match protected_trash_roots(trash, &mut resolve) {
        Ok(roots) => roots,
        Err(why) => return DeleteRoute::Refused(why),
    };
    let mut permanent = location.is_none();
    let mut resolved = Vec::with_capacity(paths.len());
    for p in paths.iter().map(AsRef::as_ref) {
        let (real, name) = match checked_target(p, &trash_roots, mounts, &mut resolve) {
            Ok(target) => target,
            Err(why) => return DeleteRoute::Refused(why),
        };
        if let Some(location) = &location {
            match device(p) {
                Cap::Yes => {
                    if real != p {
                        return DeleteRoute::Refused(linked_source(&name));
                    }
                    if let Err(e) = location.admit(p, mounts) {
                        return DeleteRoute::Refused(trash_refusal(&name, &e));
                    }
                }
                Cap::No => permanent = true,
                Cap::Unknown => {
                    return DeleteRoute::Refused(format!(
                        "Could not compare the filesystem for {name} with the Trash — nothing was deleted."
                    ));
                }
            }
        }
        resolved.push((real, name));
    }
    if permanent {
        permanent_route(&resolved, &trash_roots, mounts)
    } else {
        DeleteRoute::Trash
    }
}

fn permanent_route(
    paths: &[(PathBuf, String)],
    trash_roots: &[PathBuf],
    mounts: &MountInfo,
) -> DeleteRoute {
    let Ok(visible) = mounts.visible_mounts() else {
        return DeleteRoute::Refused(
            "Could not check for mounted filesystems — nothing was deleted.".into(),
        );
    };
    let private = format!(".Trash-{}", rustix::process::geteuid().as_raw());
    let volume_dirs = [".Trash", private.as_str()];
    let mut protected_roots = Vec::new();
    for m in &visible {
        if let Some(root) = &m.root {
            for dir in volume_dirs {
                protected_roots.push((m.device, root.join(dir)));
            }
        }
    }
    for trash_root in trash_roots {
        let Ok(MountRecord {
            root: Some(root),
            mount_point,
            device,
            ..
        }) = mounts.resolve(trash_root)
        else {
            return DeleteRoute::Refused(
                "Could not locate the Trash — nothing was deleted.".into(),
            );
        };
        let relative = trash_root
            .strip_prefix(mount_point)
            .expect("resolved mount");
        protected_roots.push((*device, root.join(relative)));
    }
    for (path, name) in paths {
        // The legacy recursive remover would walk into one of these mounts.
        if visible.iter().any(|m| m.mount_point.starts_with(path)) {
            return DeleteRoute::Refused(format!(
                "{name} contains a mounted filesystem — unmount it instead; nothing was deleted."
            ));
        }
        let Ok(MountRecord {
            root: Some(root),
            mount_point,
            device,
            ..
        }) = mounts.resolve(path)
        else {
            return DeleteRoute::Refused(format!(
                "Could not verify the filesystem path for {name} — nothing was deleted."
            ));
        };
        let relative = path.strip_prefix(mount_point).expect("resolved mount");
        let underlying = root.join(relative);
        // Compare paths in the filesystem, so bind mounts cannot hide Trash.
        // A Trash component in the mount root also covers a bind whose
        // original mount is no longer visible.
        if root
            .components()
            .any(|c| volume_dirs.iter().any(|&d| c.as_os_str() == d))
            || protected_roots
                .iter()
                .any(|(trash_dev, root)| trash_dev == device && overlaps(&underlying, root))
        {
            return DeleteRoute::Refused(format!(
                "{name} holds the Trash — use Empty Trash instead; nothing was deleted."
            ));
        }
    }
    DeleteRoute::Permanent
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
    data_id: FileIdentity,
    info_id: FileIdentity,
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
    fn system_errors_reach_the_user_without_their_number() {
        let denied = io::Error::from_raw_os_error(13);
        assert_eq!(io_words(&denied), "Permission denied");
        assert!(!trash_refusal("a.txt", &denied).contains("os error"));
        // Gust's own sentences pass through whole.
        assert_eq!(io_words(&io::Error::other("It changed.")), "It changed.");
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
    fn planned_trash_refuses_a_replaced_selection_without_creating_trash() {
        let (root, trash) = fixture("changed-plan");
        let folder = root.join("work");
        let path = folder.join("item");
        fs::write(&path, b"original").unwrap();
        let DeletePlan::Trash(mut plan) =
            plan_delete(std::slice::from_ref(&path), &folder, Some(&trash))
        else {
            panic!("the fixture has a same-volume Trash");
        };
        assert!(!trash.root().exists());
        let original = folder.join("original");
        fs::rename(&path, &original).unwrap();
        fs::write(&path, b"replacement").unwrap();
        let error = plan
            .pop()
            .unwrap()
            .execute(PlannedTrash::MAX_BATCH_ENTRIES, &CancelToken::new())
            .unwrap_err();
        assert!(error
            .to_string()
            .contains("changed after Trash was requested"));
        assert!(!trash.root().exists());
        assert_eq!(fs::read(path).unwrap(), b"replacement");
        assert_eq!(fs::read(original).unwrap(), b"original");
        fs::remove_dir_all(root).unwrap();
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
        let trash_dev = volume::nearest_dev(trash.root()).unwrap();
        assert_ne!(item_capability(mount, Some(trash_dev)), Cap::Yes);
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

    fn unchanged(path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    #[test]
    fn delete_route_refuses_mounts_and_the_trash_before_offering_deletion() {
        // Equal devices throughout: only mount identity tells them apart.
        let mounts = rows(&[(1, 0, "/"), (2, 1, "/home"), (3, 2, "/home/u/bound")]);
        let trash = TrashDir::at("/home/u/.local/share/Trash");
        let route = |paths: &[&str], cap: Cap| {
            let paths: Vec<&Path> = paths.iter().map(Path::new).collect();
            delete_route_with(&paths, Some(&trash), &mounts, unchanged, |_| cap)
        };
        let refused = |r: DeleteRoute| matches!(r, DeleteRoute::Refused(_));

        assert_eq!(route(&["/home/u/notes"], Cap::Yes), DeleteRoute::Trash);
        assert_eq!(route(&["/home/u/notes"], Cap::No), DeleteRoute::Permanent);
        assert!(refused(route(&["/home/u/notes"], Cap::Unknown)));
        assert!(
            refused(route(&["/home/u/bound/duet.png"], Cap::Yes)),
            "a same-device mount admission refusal cannot authorize permanent deletion"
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
                delete_route_with(&paths, Some(&trash), &mounts, unchanged, |_| Cap::No),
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
        let route = delete_route_with(&paths, Some(&trash), &mounts, unchanged, |p| {
            if p.ends_with("subvol") {
                Cap::No
            } else {
                Cap::Yes
            }
        });
        assert_eq!(route, DeleteRoute::Permanent);
        assert_eq!(DeleteRoute::Trash.label(), action_label(Cap::Yes));
        assert_eq!(DeleteRoute::Permanent.label(), action_label(Cap::No));
    }

    #[test]
    fn permanent_route_refuses_bind_views_of_trash() {
        let uid = rustix::process::geteuid().as_raw();
        let mounts = volume::parse_mounts(
            format!(
                "1 0 0:1 / / rw - ext4 source rw\n\
                 2 1 0:1 /home/u/.local/data\\040dir/Trash/files /home-view rw - ext4 source rw\n\
                 3 1 0:2 / /media/usb rw - ext4 usb rw\n\
                 4 1 0:2 /.Trash-{uid}/files /volume-view rw - ext4 usb rw\n\
                 5 1 0:1 /home/u /user-view rw - ext4 source rw\n\
                 6 1 0:3 / /other rw - ext4 other rw\n"
            )
            .as_bytes(),
        )
        .unwrap();
        let trash = TrashDir::at("/home/u/.local/data dir/Trash");
        let route =
            |p: &Path, cap| delete_route_with(&[p], Some(&trash), &mounts, unchanged, |_| cap);
        let home = Path::new("/home-view/receipt");
        assert!(matches!(route(home, Cap::Yes), DeleteRoute::Refused(_)));
        for p in [
            home,
            Path::new("/volume-view/receipt"),
            Path::new("/user-view/.local"),
        ] {
            let result = route(p, Cap::No);
            assert!(
                matches!(result, DeleteRoute::Refused(why) if why.contains("holds the Trash")),
                "{p:?}"
            );
        }
        assert_eq!(
            route(Path::new("/other/home/u/.local"), Cap::No),
            DeleteRoute::Permanent,
            "the same filesystem-relative path on a different device is unrelated"
        );
    }

    #[test]
    fn permanent_route_refuses_nested_mounts_and_checks_every_item() {
        let mounts = rows(&[
            (1, 0, "/"),
            (2, 1, "/media/usb"),
            (3, 2, "/media/usb/folder/bind"),
            (4, 1, "/work/folder/bind"),
            (5, 1, "/work/alias"),
        ]);
        let trash = TrashDir::at("/home/u/.local/share/Trash");
        let different = Path::new("/media/usb/plain");
        let route = |paths: &[&Path]| {
            delete_route_with(paths, Some(&trash), &mounts, unchanged, |p| {
                if p.starts_with("/media/usb") {
                    Cap::No
                } else {
                    Cap::Yes
                }
            })
        };
        assert_eq!(route(&[different]), DeleteRoute::Permanent);
        for paths in [
            vec![Path::new("/media/usb/folder")],
            vec![different, Path::new("/work/folder")],
        ] {
            assert!(
                matches!(route(&paths), DeleteRoute::Refused(why) if why.contains("contains a mounted filesystem")),
                "{paths:?}"
            );
        }
        assert!(matches!(
            route(&[different, Path::new("/work/alias/item")]),
            DeleteRoute::Refused(why) if why.contains("cannot be moved to the Trash")
        ));
    }

    #[test]
    fn namespace_mounts_allow_unrelated_trash_and_block_recursive_deletion() {
        let mounts = volume::parse_mounts(
            b"1 0 0:1 / / rw - ext4 source rw\n\
              2 1 0:2 /Projects /projects rw - btrfs bulk rw\n\
              3 2 0:7 net:[4026533447] /projects/runtime/netns rw - nsfs nsfs rw\n",
        )
        .unwrap();
        let trash = TrashDir::at("/projects/.Trash-1000");
        let route = |path: &str, cap| {
            delete_route_with(&[Path::new(path)], Some(&trash), &mounts, unchanged, |_| {
                cap
            })
        };
        assert_eq!(route("/projects/notes", Cap::Yes), DeleteRoute::Trash);
        assert_eq!(route("/projects/notes", Cap::No), DeleteRoute::Permanent);
        assert!(matches!(
            route("/projects/runtime", Cap::No),
            DeleteRoute::Refused(why) if why.contains("contains a mounted filesystem")
        ));
        assert!(matches!(
            route("/projects/runtime/netns", Cap::No),
            DeleteRoute::Refused(why) if why.contains("is a mounted filesystem")
        ));
        assert!(matches!(
            route("/projects/runtime/netns/item", Cap::No),
            DeleteRoute::Refused(why) if why.contains("Could not verify the filesystem path")
        ));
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
    fn delete_route_refuses_a_linked_trash_destination() {
        let (root, _) = fixture("linked-data-home");
        let data = root.join("data");
        let linked_data = root.join("linked-data");
        fs::create_dir(&data).unwrap();
        std::os::unix::fs::symlink(&data, &linked_data).unwrap();
        let real_trash = TrashDir::at(data.join("Trash"));
        let linked_trash = TrashDir::at(linked_data.join("Trash"));
        let file = root.join("work/doc.txt");
        fs::write(&file, b"keep").unwrap();

        assert_eq!(
            delete_route(&[&file], Some(&real_trash)),
            DeleteRoute::Trash
        );
        assert!(trash_path(&file, &linked_trash).is_err());
        let route = delete_route(&[&file], Some(&linked_trash));
        assert_eq!(fs::read(&file).unwrap(), b"keep");
        fs::remove_dir_all(&root).unwrap();
        assert!(matches!(route, DeleteRoute::Refused(_)), "{route:?}");
    }

    #[test]
    fn delete_route_refuses_linked_trash_children_without_creating_them() {
        use std::os::unix::fs::DirBuilderExt;

        let (root, trash) = fixture("linked-trash-children");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(trash.root())
            .unwrap();
        let folder = root.join("work");
        let file = folder.join("doc.txt");
        fs::write(&file, b"keep").unwrap();

        let available = delete_route(&[&file], Some(&trash));
        let children_stayed_missing = !trash.files.exists() && !trash.info.exists();
        std::os::unix::fs::symlink(&folder, &trash.files).unwrap();
        let linked_files = delete_route(&[&file], Some(&trash));
        fs::remove_file(&trash.files).unwrap();
        std::os::unix::fs::symlink(&folder, &trash.info).unwrap();
        let linked_info = delete_route(&[&file], Some(&trash));
        assert_eq!(fs::read(&file).unwrap(), b"keep");
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(available, DeleteRoute::Trash);
        assert!(children_stayed_missing);
        assert!(
            matches!(linked_files, DeleteRoute::Refused(_)),
            "{linked_files:?}"
        );
        assert!(
            matches!(linked_info, DeleteRoute::Refused(_)),
            "{linked_info:?}"
        );
    }

    #[test]
    fn delete_route_refuses_missing_trash_under_unwritable_ancestor() {
        use std::os::unix::fs::PermissionsExt;

        if rustix::process::geteuid().is_root() {
            gust_testkit::skip!("NONROOT", "root can write to the restricted directory");
        }
        let (root, _) = fixture("unwritable-data-home");
        let ancestor = root.join("unwritable");
        fs::create_dir(&ancestor).unwrap();
        fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o500)).unwrap();
        let trash = TrashDir::at(ancestor.join("missing/Trash"));
        let file = root.join("work/doc.txt");
        fs::write(&file, b"keep").unwrap();

        let route = delete_route(&[&file], Some(&trash));
        let trash_stayed_missing = !ancestor.join("missing").exists();
        assert_eq!(fs::read(&file).unwrap(), b"keep");
        fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o700)).unwrap();
        fs::remove_dir_all(&root).unwrap();

        assert!(trash_stayed_missing);
        assert!(matches!(route, DeleteRoute::Refused(_)), "{route:?}");
    }

    #[test]
    fn delete_route_refuses_trash_from_an_unwritable_source_parent() {
        use std::os::unix::fs::PermissionsExt;

        if rustix::process::geteuid().is_root() {
            gust_testkit::skip!("NONROOT", "root can write to the restricted directory");
        }
        let (root, trash) = fixture("unwritable-source-parent");
        let folder = root.join("work");
        let file = folder.join("doc.txt");
        fs::write(&file, b"keep").unwrap();
        assert_eq!(delete_route(&[&file], Some(&trash)), DeleteRoute::Trash);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();

        let route = delete_route(&[&file], Some(&trash));
        let kept_file = fs::read(&file).unwrap();
        let trash_stayed_missing = !trash.root().exists();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(kept_file, b"keep");
        assert!(trash_stayed_missing);
        assert!(matches!(route, DeleteRoute::Refused(_)), "{route:?}");
    }

    #[test]
    fn protections_hold_without_a_home_trash() {
        let mounts = rows(&[(1, 0, "/"), (2, 1, "/media/usb")]);
        let uid = rustix::process::geteuid().as_raw();
        let route =
            |p: &str| delete_route_with(&[Path::new(p)], None, &mounts, unchanged, |_| Cap::Yes);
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
