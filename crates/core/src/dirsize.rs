//! Folder sizes.
//!
//! A folder's size is the apparent size of every regular file under it —
//! what copying it would move — with each hard-linked file counted once.
//! The walk is the kind that must never surprise:
//! - symlinks are never followed (a link to `/` or to a parent);
//! - it never enters a mount, even if the row itself is the mount point;
//! - it is bounded, cancellable, and reports when it could not see
//!   everything, so a partial number is never shown as exact.

use crate::lister::CancelToken;
use rustix::fs::{
    fstat, open, openat2, statat, AtFlags, FileType, Mode, OFlags, RawDir, ResolveFlags,
};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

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
    let Ok(root_fd) = open(parent, flags, Mode::empty())
        .and_then(|fd| openat2(fd, name, flags, Mode::empty(), resolve))
    else {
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
            // Defer directory admission to openat2 above. Even an ordinary
            // stat of a mounted remote directory could block on its server.
            if e.file_type() == FileType::Directory {
                stack.push(dir.join(OsStr::from_bytes(name.to_bytes())));
                continue;
            }
            let Ok(md) = statat(&fd, name, AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT)
            else {
                out.complete = false;
                continue;
            };
            let ft = FileType::from_raw_mode(md.st_mode);
            if ft == FileType::Directory {
                stack.push(dir.join(OsStr::from_bytes(name.to_bytes())));
                continue;
            }
            if ft != FileType::RegularFile {
                continue;
            }
            if md.st_dev != root_md.st_dev {
                out.complete = false;
                continue;
            }
            if md.st_nlink > 1 && !seen.insert((md.st_dev, md.st_ino)) {
                continue;
            }
            out.bytes = out.bytes.saturating_add(md.st_size.max(0) as u64);
            out.files += 1;
        }
    }
    out
}

#[cfg(test)]
mod view_tests {
    use super::rows_in_view;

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
