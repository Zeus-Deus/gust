//! Folder sizes.
//!
//! A folder's size is the apparent size of every regular file under it —
//! what copying it would move — with each hard-linked file counted once.
//! The walk is the kind that must never surprise:
//! - the containing folder may be an alias, but the row and its contents
//!   never follow symlinks (a link to `/` or to a parent);
//! - it never enters a mount, even if the row itself is the mount point;
//! - it is bounded, cancellable, and reports when it could not see
//!   everything, so a partial number is never shown as exact.

use crate::lister::CancelToken;
use rustix::fd::{AsFd, BorrowedFd, OwnedFd};
use rustix::fs::{
    fstat, makedev, openat2, statx, AtFlags, FileType, Mode, OFlags, RawDir, ResolveFlags, Statx,
    StatxAttributes, StatxFlags, CWD,
};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeLimits {
    /// Stop after this many entries; the answer is then a lower bound.
    pub max_entries: u64,
}

impl Default for SizeLimits {
    fn default() -> Self {
        SizeLimits {
            max_entries: 2_000_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sized {
    pub bytes: u64,
    pub files: u64,
    /// False when anything was skipped (unreadable, limit, cancel): the
    /// size is then "at least" this much.
    pub complete: bool,
}

/// The rows whose folder sizes are worth measuring: the ones on screen plus
/// half a screen either way. `count` is what the view reported; before it
/// reports (0), one generous screen is assumed. Flea 0.3.7 (#66): sizes are
/// walked only where a size is drawn, never for the whole folder.
pub fn rows_in_view(first: i32, count: i32, n: usize) -> std::ops::Range<usize> {
    if n == 0 {
        return 0..0;
    }
    let count = if count <= 0 { 60 } else { count as usize };
    let first = (first.max(0) as usize).min(n - 1);
    let lo = first.saturating_sub(count / 2);
    let hi = (first + count + count / 2).min(n);
    lo..hi
}

pub fn dir_size(root: &Path, cancel: &CancelToken, limits: SizeLimits) -> Sized {
    if cancel.is_cancelled() {
        return Sized::default();
    }
    // Without a usable table even probing the requested row may contact a
    // stalled server. A known ambiguous subtree is handled locally below.
    let (Ok(root), Some(mounts)) = (std::path::absolute(root), crate::stall::current_mounts())
    else {
        return Sized::default();
    };
    measure(&root, cancel, limits, &mounts, probe)
}

/// What a folder holds directly, for its tile: how many entries, and a
/// picture to show in it when it is a folder of pictures.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Children {
    pub shown: u32,
    pub hidden: u32,
    /// The first picture by name, when at least half of the files are.
    pub cover: Option<std::ffi::OsString>,
}

/// Count one local folder without entering anything in it. `None` when it
/// cannot be read, is a mount point or is on a share: the same rows
/// [`dir_size`] refuses. A cancelled count is `None` too.
pub fn children(root: &Path, cancel: &CancelToken) -> Option<Children> {
    let root = std::path::absolute(root).ok()?;
    let mounts = crate::stall::current_mounts()?;
    if cancel.is_cancelled() || !local_row(&root, &mounts) {
        return None;
    }
    let (parent, name) = (root.parent()?, root.file_name()?);
    let parent = match openat2(
        CWD,
        parent,
        OFlags::PATH | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    ) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::LOOP) => {
            let (fd, path) = alias_parent(parent, &mounts, cancel)?;
            if !local_row(&path.join(name), &mounts) {
                return None;
            }
            fd
        }
        Err(_) => return None,
    };
    if !probe(parent.as_fd(), name).is_ok_and(|md| !boundary(&md)) {
        return None;
    }
    let fd = openat2(
        &parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_XDEV | ResolveFlags::NO_SYMLINKS,
    )
    .ok()?;
    let mut out = Children::default();
    let (mut files, mut pictures) = (0u32, 0u32);
    let mut buffer = [MaybeUninit::uninit(); 32 * 1024];
    let mut rd = RawDir::new(&fd, &mut buffer);
    while let Some(item) = rd.next() {
        let e = match item {
            Ok(e) => e,
            Err(rustix::io::Errno::INTR) => continue,
            Err(_) => return None,
        };
        let name = e.file_name().to_bytes();
        if matches!(name, b"." | b"..") {
            continue;
        }
        if name.starts_with(b".") {
            out.hidden += 1;
            continue;
        }
        out.shown += 1;
        if out.shown.is_multiple_of(1024) && cancel.is_cancelled() {
            return None;
        }
        if e.file_type() != FileType::RegularFile {
            continue;
        }
        files += 1;
        let name = OsStr::from_bytes(name);
        if crate::mime::thumbnail_mime(name).is_some_and(|m| m.starts_with("image/")) {
            pictures += 1;
            if out.cover.as_deref().is_none_or(|have| name < have) {
                out.cover = Some(name.to_owned());
            }
        }
    }
    if pictures * 2 < files {
        out.cover = None;
    }
    Some(out)
}

fn probe(parent: BorrowedFd<'_>, name: &OsStr) -> rustix::io::Result<Statx> {
    statx(
        parent,
        name,
        AtFlags::NO_AUTOMOUNT | AtFlags::SYMLINK_NOFOLLOW | AtFlags::STATX_DONT_SYNC,
        StatxFlags::TYPE | StatxFlags::INO | StatxFlags::NLINK | StatxFlags::SIZE,
    )
}

fn boundary(stat: &Statx) -> bool {
    stat.stx_attributes
        .intersects(StatxAttributes::AUTOMOUNT | StatxAttributes::MOUNT_ROOT)
}

fn local_row(root: &Path, mounts: &crate::mount_table::MountInfo) -> bool {
    mounts.resolve(root).is_ok_and(|owner| {
        !crate::stall::can_stall(&owner.fs_type)
            && (root == Path::new("/") || owner.mount_point != root)
    })
}

/// Slow path only for an already browsed parent containing a symlink.
/// Resolve one link at a time so an alias cannot take the next lookup
/// onto a known remote mount. Keep the final directory descriptor for
/// the row lookup, and the resolved path for the mount boundary index.
fn alias_parent(
    parent: &Path,
    mounts: &crate::mount_table::MountInfo,
    cancel: &CancelToken,
) -> Option<(OwnedFd, PathBuf)> {
    let flags = OFlags::PATH | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let mut path = parent.to_owned();
    // Linux permits up to 40 symbolic links in a pathname.
    'resolve: for _ in 0..=40 {
        let mut dir = rustix::fs::open("/", flags, Mode::empty()).ok()?;
        let mut resolved = PathBuf::from("/");
        let mut parts = path.components();
        while let Some(part) = parts.next() {
            if cancel.is_cancelled() {
                return None;
            }
            let name = match part {
                Component::RootDir | Component::CurDir => continue,
                Component::Normal(name) => {
                    resolved.push(name);
                    name
                }
                Component::ParentDir => {
                    resolved.pop();
                    OsStr::new("..")
                }
                Component::Prefix(_) => return None,
            };
            let owner = mounts.resolve(&resolved).ok()?;
            // Unlike a direct listing, resolving an alias can introduce a
            // new filesystem at any step. An unknown FUSE daemon may serve
            // remote data even for openat/readlink. Don't probe it here.
            if crate::stall::can_stall(&owner.fs_type) || owner.fs_type.starts_with("fuse.") {
                return None;
            }
            // O_PATH without O_DIRECTORY can pin an idle automount without
            // triggering it. Never take the next step from such a descriptor.
            let child = rustix::fs::openat(&dir, name, flags, Mode::empty()).ok()?;
            let md = statx(
                &child,
                "",
                AtFlags::EMPTY_PATH | AtFlags::NO_AUTOMOUNT | AtFlags::STATX_DONT_SYNC,
                StatxFlags::TYPE,
            )
            .ok()?;
            if md.stx_attributes.contains(StatxAttributes::AUTOMOUNT) {
                return None;
            }
            match FileType::from_raw_mode(md.stx_mode.into()) {
                FileType::Directory => dir = child,
                FileType::Symlink if owner.fs_type != "proc" => {
                    let target = rustix::fs::readlinkat(&child, "", Vec::new()).ok()?;
                    resolved.pop();
                    resolved.push(OsStr::from_bytes(target.to_bytes()));
                    resolved.push(parts.as_path());
                    path = resolved;
                    continue 'resolve;
                }
                _ => return None,
            }
        }
        return Some((dir, resolved));
    }
    None
}

fn measure(
    root: &Path,
    cancel: &CancelToken,
    limits: SizeLimits,
    mounts: &crate::mount_table::MountInfo,
    inspect: impl Fn(BorrowedFd<'_>, &OsStr) -> rustix::io::Result<Statx>,
) -> Sized {
    // Even statx(DONT_SYNC) can require path revalidation on a mounted
    // server. Reject known boundaries before lookup.
    if !local_row(root, mounts) {
        return Sized::default();
    }
    // The device of a mounted row already belongs to the share. Anchor at
    // its parent so NO_XDEV refuses the very first crossing, including bind
    // mounts. Resolve queued directories the same way, even after a rename.
    let (parent, name) = match (root.parent(), root.file_name()) {
        (Some(p), Some(n)) if !p.as_os_str().is_empty() => (p, n),
        (Some(_), Some(n)) => (Path::new("."), n),
        _ => (root, OsStr::new(".")),
    };
    let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_XDEV | ResolveFlags::NO_SYMLINKS;
    let resolved;
    let (parent, root) = match openat2(
        CWD,
        parent,
        OFlags::PATH | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    ) {
        Ok(fd) => (fd, root),
        Err(rustix::io::Errno::LOOP) => {
            let Some((fd, path)) = alias_parent(parent, mounts, cancel) else {
                return Sized::default();
            };
            resolved = path.join(name);
            if !local_row(&resolved, mounts) {
                return Sized::default();
            }
            (fd, resolved.as_path())
        }
        Err(_) => return Sized::default(),
    };
    // Index by physical parent so ordinary files need neither an allocated
    // path nor a mount-table scan.
    let mut mounted: HashMap<&Path, HashSet<&OsStr>> = HashMap::new();
    for boundary in mounts.walk_boundaries() {
        if let Ok(rel) = boundary.strip_prefix(root) {
            if let (Some(parent), Some(name)) = (rel.parent(), rel.file_name()) {
                mounted.entry(parent).or_default().insert(name);
            }
        }
    }
    // NO_XDEV can reject a crossing after lookup has already requested an
    // automount. Check the final component before asking for a directory.
    if name != "." && !matches!(inspect(parent.as_fd(), name), Ok(md) if !boundary(&md)) {
        return Sized::default();
    }
    let Ok(root_fd) = openat2(parent, name, flags, Mode::empty(), resolve) else {
        return Sized::default();
    };
    let Ok(root_md) = fstat(&root_fd) else {
        return Sized::default();
    };
    let mut out = Sized {
        complete: true,
        ..Sized::default()
    };
    let mut seen: HashSet<(u64, u64)> = HashSet::new();
    let mut stack = vec![PathBuf::from(".")];
    let mut entries = 0u64;
    let mut buffer = [MaybeUninit::uninit(); 32 * 1024];

    while let Some(dir) = stack.pop() {
        if cancel.is_cancelled() {
            out.complete = false;
            return out;
        }
        let Ok(fd) = openat2(
            &root_fd,
            &dir,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
            resolve,
        ) else {
            out.complete = false;
            continue;
        };
        // A Btrfs subvolume can change device without crossing a mount.
        if !matches!(fstat(&fd), Ok(md) if md.st_dev == root_md.st_dev) {
            out.complete = false;
            continue;
        }
        let mount_names = mounted.get(dir.strip_prefix(".").unwrap_or(&dir));
        let mut rd = RawDir::new(&fd, &mut buffer);
        while let Some(item) = rd.next() {
            let e = match item {
                Ok(e) => e,
                Err(rustix::io::Errno::INTR) => continue,
                Err(_) => {
                    out.complete = false;
                    break;
                }
            };
            let name = e.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            entries += 1;
            if entries > limits.max_entries {
                out.complete = false;
                return out;
            }
            if entries.is_multiple_of(1024) && cancel.is_cancelled() {
                out.complete = false;
                return out;
            }
            // d_type cannot distinguish an idle automount from a folder.
            let name = OsStr::from_bytes(name.to_bytes());
            if mount_names.is_some_and(|names| names.contains(name)) {
                out.complete = false;
                continue;
            }
            let Ok(md) = inspect(fd.as_fd(), name) else {
                out.complete = false;
                continue;
            };
            if boundary(&md) {
                out.complete = false;
                continue;
            }
            let ft = FileType::from_raw_mode(md.stx_mode.into());
            if ft == FileType::Directory {
                stack.push(dir.join(name));
                continue;
            }
            if ft != FileType::RegularFile {
                continue;
            }
            let dev = makedev(md.stx_dev_major, md.stx_dev_minor);
            if dev != root_md.st_dev {
                out.complete = false;
                continue;
            }
            if md.stx_nlink > 1 && !seen.insert((dev, md.stx_ino)) {
                continue;
            }
            out.bytes = out.bytes.saturating_add(md.stx_size);
            out.files += 1;
        }
    }
    out
}

#[cfg(test)]
mod view_tests {
    use super::*;

    #[test]
    fn children_counts_one_level_and_only_a_folder_of_pictures_has_a_cover() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("Trip");
        std::fs::create_dir_all(root.join("Day 1/deeper")).unwrap();
        for name in ["b.jpg", "a.png", ".hidden", "notes.txt"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        let look = |p: &Path| children(p, &CancelToken::new());
        let got = look(&root).unwrap();
        assert_eq!((got.shown, got.hidden), (4, 1));
        assert_eq!(got.cover.as_deref(), Some(OsStr::new("a.png")));
        for name in ["one.md", "two.md"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        assert_eq!(look(&root).unwrap().cover, None);
        assert_eq!(look(&root.join("Day 1")).unwrap().shown, 1);
        // A link is not followed, and a cancelled count says nothing.
        std::os::unix::fs::symlink(&root, home.path().join("link")).unwrap();
        assert_eq!(look(&home.path().join("link")), None);
        assert_eq!(look(&home.path().join("gone")), None);
        let cancel = CancelToken::new();
        cancel.cancel();
        assert_eq!(children(&root, &cancel), None);
    }

    // Synthetic mountinfo names the physical paths the kernel would show,
    // even if the temporary directory itself sits under an alias.
    fn mount_name(path: &Path) -> String {
        path.canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "\\134")
            .replace(' ', "\\040")
            .replace('\t', "\\011")
            .replace('\n', "\\012")
    }

    #[test]
    fn ambiguous_mounts_only_limit_the_affected_subtree() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let local = root.join("local");
        let stacked = root.join("stacked");
        std::fs::create_dir(&local).unwrap();
        std::fs::create_dir(&stacked).unwrap();
        std::fs::write(local.join("file"), b"local").unwrap();
        let table = format!(
            "1 0 0:1 / / rw - ext4 /dev/root rw\n\
             2 1 0:2 / {0} rw - tmpfs tmpfs rw\n\
             3 1 0:3 / {0} rw - nfs server:/offline rw\n",
            mount_name(&stacked)
        );
        let mounts = crate::mount_table::MountInfo::parse(table.as_bytes()).unwrap();
        assert!(mounts.visible_mounts().is_err());
        let size = |path: &Path| {
            measure(
                path,
                &CancelToken::new(),
                SizeLimits::default(),
                &mounts,
                |dir, name| {
                    assert_ne!(name, "stacked", "probed an ambiguous mount");
                    probe(dir, name)
                },
            )
        };
        let exact = Sized {
            files: 1,
            bytes: 5,
            complete: true,
        };
        assert_eq!(size(&local), exact);
        assert_eq!(
            size(root),
            Sized {
                complete: false,
                ..exact
            }
        );
        assert_eq!(size(&stacked), Sized::default());
    }

    #[test]
    fn local_alias_uses_the_resolved_mount_boundaries() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let parent = root.join("local data");
        let row = parent.join("row");
        std::fs::create_dir_all(row.join("share")).unwrap();
        std::fs::write(row.join("file"), b"local").unwrap();
        std::fs::write(row.join("share/other"), b"more").unwrap();
        std::fs::create_dir(root.join("links")).unwrap();
        std::os::unix::fs::symlink("../local data", root.join("links/data")).unwrap();
        std::os::unix::fs::symlink(root.join("links/data"), root.join("alias")).unwrap();
        let alias = root.join("alias/row");
        assert_eq!(
            dir_size(&alias, &CancelToken::new(), SizeLimits::default()),
            Sized {
                files: 2,
                bytes: 9,
                complete: true
            }
        );

        for mount in [&parent, &row, &row.join("share")] {
            let table = format!(
                "1 0 0:1 / / rw - ext4 /dev/root rw\n\
                 2 1 0:2 / {} rw - nfs server:/share rw\n",
                mount_name(mount)
            );
            let mounts = crate::mount_table::MountInfo::parse(table.as_bytes()).unwrap();
            let nested = mount.ends_with("share");
            let size = measure(
                &alias,
                &CancelToken::new(),
                SizeLimits::default(),
                &mounts,
                |dir, name| {
                    assert!(
                        nested && name != "share",
                        "probed a remote path via an alias"
                    );
                    probe(dir, name)
                },
            );
            if nested {
                assert_eq!(
                    size,
                    Sized {
                        files: 1,
                        bytes: 5,
                        complete: false
                    }
                );
            } else {
                assert_eq!(size, Sized::default());
            }
        }
    }

    #[test]
    fn alias_resolution_stops_at_unknown_fuse_and_proc_links() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let mount = root.join("mount");
        std::fs::create_dir_all(mount.join("folder")).unwrap();
        std::os::unix::fs::symlink("folder", mount.join("link")).unwrap();
        std::os::unix::fs::symlink("mount", root.join("alias")).unwrap();
        for (fs, child) in [("fuse.custom-peer", "folder"), ("proc", "link")] {
            let table = format!(
                "1 0 0:1 / / rw - ext4 /dev/root rw\n\
                 2 1 0:2 / {} rw - {fs} source rw\n",
                mount_name(&mount)
            );
            let mounts = crate::mount_table::MountInfo::parse(table.as_bytes()).unwrap();
            let path = root.join("alias").join(child);
            assert!(alias_parent(&path, &mounts, &CancelToken::new()).is_none());
        }
    }

    #[test]
    fn only_ancestors_may_be_aliases_and_cycles_stop() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        std::fs::create_dir(root.join("folder")).unwrap();
        std::os::unix::fs::symlink("folder", root.join("alias")).unwrap();
        std::os::unix::fs::symlink("cycle", root.join("cycle")).unwrap();
        for path in ["alias", "cycle/row"] {
            assert_eq!(
                dir_size(&root.join(path), &CancelToken::new(), SizeLimits::default()),
                Sized::default()
            );
        }
    }

    #[test]
    fn known_mounts_are_skipped_before_even_a_metadata_lookup() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        std::fs::create_dir_all(root.join("sub/offline")).unwrap();
        std::fs::create_dir(root.join("share")).unwrap();
        std::fs::write(root.join("sub/local"), b"ok").unwrap();
        let table = format!(
            "1 0 0:1 / / rw - ext4 /dev/root rw\n\
             2 1 0:2 / {0}/share rw - nfs server:/share rw\n\
             3 1 0:3 / {0}/sub/offline rw - nfs4 server:/offline rw\n",
            mount_name(root)
        );
        let mounts = crate::mount_table::MountInfo::parse(table.as_bytes()).unwrap();
        let size = |path: &Path| {
            measure(
                path,
                &CancelToken::new(),
                SizeLimits::default(),
                &mounts,
                |dir, name| {
                    assert!(name != "share" && name != "offline", "probed a known mount");
                    probe(dir, name)
                },
            )
        };
        assert_eq!(size(&root.join("share")), Sized::default());
        assert_eq!(
            size(root),
            Sized {
                files: 1,
                bytes: 2,
                complete: false
            }
        );
    }

    #[test]
    fn automount_rows_and_children_are_never_opened() {
        use rustix::fs::inotify;
        let home = tempfile::tempdir().unwrap();
        let share = home.path().join("share");
        std::fs::create_dir(&share).unwrap();
        std::fs::write(share.join("remote"), b"remote").unwrap();
        std::fs::write(home.path().join("local"), b"ok").unwrap();
        let watch = inotify::init(inotify::CreateFlags::NONBLOCK).unwrap();
        inotify::add_watch(&watch, &share, inotify::WatchFlags::OPEN).unwrap();

        // Only the kernel attribute is synthetic. Watch actual opens on an
        // ordinary directory that NO_XDEV by itself would let us traverse.
        let mounts = crate::stall::current_mounts().unwrap();
        let size = |path: &Path| {
            measure(
                path,
                &CancelToken::new(),
                SizeLimits::default(),
                &mounts,
                |dir, name| {
                    let mut md = probe(dir, name)?;
                    if name == "share" {
                        md.stx_attributes |= StatxAttributes::AUTOMOUNT;
                    }
                    Ok(md)
                },
            )
        };
        assert_eq!(size(&share), Sized::default());
        assert_eq!(
            size(home.path()),
            Sized {
                files: 1,
                bytes: 2,
                complete: false
            }
        );
        assert_eq!(
            rustix::io::read(&watch, &mut [0u8; 512]),
            Err(rustix::io::Errno::AGAIN)
        );
    }

    #[test]
    fn only_rows_near_the_screen_are_measured() {
        assert_eq!(rows_in_view(0, 20, 400), 0..30);
        assert_eq!(rows_in_view(200, 20, 400), 190..230);
        assert_eq!(rows_in_view(395, 20, 400), 385..400);
        assert_eq!(rows_in_view(0, 0, 400), 0..90, "before the view reports");
        assert_eq!(rows_in_view(-5, 20, 3), 0..3);
        assert_eq!(rows_in_view(0, 20, 0), 0..0);
    }
}
