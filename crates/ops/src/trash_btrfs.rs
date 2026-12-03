//! Btrfs subvolumes are separate rename domains even within one VFS mount.

use crate::{anchor::DirHandle, history_tree, permanent};
use gust_core::mount_table::{MountInfo, MountRecord};
use rustix::{io::Errno, ioctl};
use std::{
    ffi::OsStr,
    io,
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
};

const ROOT_INODE: u64 = 256;
const MAX_REFERENCES: usize = 65_536;
const BTRFS_IOCTL_MAGIC: u8 = 0x94;

/// Walk the known local mount down to the source parent, without following
/// symlinks. The last device transition, if any, must be a subvolume root.
pub(super) fn rename_top(parent: &DirHandle, mount: &MountRecord) -> io::Result<PathBuf> {
    let tail = parent
        .path()
        .strip_prefix(&mount.mount_point)
        .map_err(io::Error::other)?;
    check_mount(parent, mount.id)?;
    if tail.as_os_str().is_empty() {
        return Ok(mount.mount_point.clone());
    }
    let mut top = mount.mount_point.clone();
    let mut dir = history_tree::open_dir(&top)?;
    check_mount(&dir, mount.id)?;
    let mut stat = dir.stat_self()?;
    for component in tail.components() {
        let Component::Normal(name) = component else {
            return Err(io::Error::other("Invalid Btrfs path component"));
        };
        dir = dir.open_child_dir(name)?;
        check_mount(&dir, mount.id)?;
        let next = dir.stat_self()?;
        if next.st_dev != stat.st_dev {
            if next.st_ino != ROOT_INODE {
                return Err(io::Error::other(
                    "Cannot verify the Btrfs subvolume boundary",
                ));
            }
            top = dir.path().to_path_buf();
        }
        stat = next;
    }
    let held = parent.stat_self()?;
    if (stat.st_dev, stat.st_ino) != (held.st_dev, held.st_ino) {
        return Err(io::Error::other("The Btrfs source parent changed"));
    }
    Ok(top)
}

// linux/btrfs.h. These read-only queries fill fixed-size UAPI buffers.
#[repr(C)]
#[derive(Clone, Copy)]
struct RootRef {
    tree_id: u64,
    dir_id: u64,
}

#[repr(C)]
struct RootRefs {
    next_tree_id: u64,
    refs: [RootRef; 255],
    count: u8,
    padding: [u8; 7],
}

#[repr(C)]
struct UserLookup {
    dir_id: u64,
    tree_id: u64,
    name: [u8; 256],
    parent: [u8; 3824],
}

#[repr(C)]
struct SubvolumeInfo {
    tree_id: u64,
    name: [u8; 256],
    parent_id: u64,
    dir_id: u64,
    generation: u64,
    flags: u64,
    uuid: [u8; 16],
    parent_uuid: [u8; 16],
    received_uuid: [u8; 16],
    transactions_times_and_reserved: [u64; 20],
}

impl SubvolumeInfo {
    fn live_trash(&self) -> bool {
        const READ_ONLY: u64 = 1 << 1;
        self.flags & READ_ONLY == 0 && self.parent_uuid == [0; 16] && self.received_uuid == [0; 16]
    }
}

const _: () = {
    assert!(size_of::<RootRefs>() == 4096);
    assert!(size_of::<UserLookup>() == 4096);
    assert!(size_of::<SubvolumeInfo>() == 504);
};
const GET_ROOT_REFS: ioctl::Opcode = ioctl::opcode::read_write::<RootRefs>(BTRFS_IOCTL_MAGIC, 61);
const LOOKUP_USER: ioctl::Opcode = ioctl::opcode::read_write::<UserLookup>(BTRFS_IOCTL_MAGIC, 62);
const GET_SUBVOLUME: ioctl::Opcode = ioctl::opcode::read::<SubvolumeInfo>(BTRFS_IOCTL_MAGIC, 60);

fn c_bytes(bytes: &[u8]) -> Option<&[u8]> {
    Some(&bytes[..bytes.iter().position(|byte| *byte == 0)?])
}

fn child_path(parent: &[u8], name: &[u8]) -> Option<PathBuf> {
    let parent = Path::new(OsStr::from_bytes(c_bytes(parent)?));
    let name = OsStr::from_bytes(c_bytes(name)?);
    if !parent
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
        || name.is_empty()
        || name.as_bytes().contains(&b'/')
        || matches!(name.as_bytes(), b"." | b"..")
    {
        return None;
    }
    Some(parent.join(name))
}

fn lookup_child(dir: &DirHandle, item: RootRef) -> Option<PathBuf> {
    let mut query = UserLookup {
        dir_id: item.dir_id,
        tree_id: item.tree_id,
        name: [0; 256],
        parent: [0; 3824],
    };
    // SAFETY: LOOKUP_USER takes a writable btrfs_ioctl_ino_lookup_user_args buffer.
    unsafe {
        ioctl::ioctl(
            dir.as_fd(),
            ioctl::Updater::<LOOKUP_USER, _>::new(&mut query),
        )
    }
    .ok()?;
    child_path(&query.parent, &query.name)
}

fn subvolume_info(dir: &DirHandle) -> io::Result<SubvolumeInfo> {
    // SAFETY: GET_SUBVOLUME writes btrfs_ioctl_get_subvol_info_args, all of
    // whose fields have integer or byte-array representations.
    Ok(unsafe {
        ioctl::ioctl(
            dir.as_fd(),
            ioctl::Getter::<GET_SUBVOLUME, SubvolumeInfo>::new(),
        )
    }?)
}

pub(super) fn check_live_root(path: &Path, mount: u64) -> io::Result<()> {
    let dir = history_tree::open_dir(path)?;
    check_mount(&dir, mount)?;
    if dir.stat_self()?.st_ino != ROOT_INODE || !subvolume_info(&dir)?.live_trash() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Automatic Trash is unavailable for this Btrfs snapshot or read-only subvolume",
        ));
    }
    Ok(())
}

fn check_mount(dir: &DirHandle, mount: u64) -> io::Result<()> {
    if permanent::mount_id(dir, OsStr::new("")) == Ok(mount) {
        Ok(())
    } else {
        Err(io::Error::other("The Btrfs mount binding changed"))
    }
}

/// The unprivileged kernel lookup resolves descendants relative to any held
/// directory, so an ordinary-directory bind mount works here as well.
pub(super) fn nested_roots(mounts: &MountInfo, visible: &[&MountRecord]) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut remaining = MAX_REFERENCES;
    for mount in visible.iter().filter(|mount| mount.fs_type == "btrfs") {
        let mut pending = vec![(mount.mount_point.clone(), None)];
        while let Some((path, expected)) = pending.pop() {
            let Ok(dir) = history_tree::open_dir(&path) else {
                continue;
            };
            if check_mount(&dir, mount.id).is_err() {
                continue;
            }
            if let Some(expected) = expected {
                let Ok(info) = subvolume_info(&dir) else {
                    continue;
                };
                if !dir.stat_self().is_ok_and(|stat| stat.st_ino == ROOT_INODE)
                    || info.tree_id != expected
                {
                    continue;
                }
                if info.live_trash() {
                    roots.push(path);
                }
            }
            let mut query = RootRefs {
                next_tree_id: 0,
                refs: [RootRef {
                    tree_id: 0,
                    dir_id: 0,
                }; 255],
                count: 0,
                padding: [0; 7],
            };
            while remaining != 0 {
                query.count = 0;
                let previous = query.next_tree_id;
                // SAFETY: GET_ROOT_REFS takes a writable btrfs_ioctl_get_subvol_rootref_args buffer.
                let result = unsafe {
                    ioctl::ioctl(
                        dir.as_fd(),
                        ioctl::Updater::<GET_ROOT_REFS, _>::new(&mut query),
                    )
                };
                if !matches!(result, Ok(()) | Err(Errno::OVERFLOW)) {
                    break;
                }
                for &entry in &query.refs[..usize::from(query.count)] {
                    if remaining == 0 {
                        break;
                    }
                    remaining -= 1;
                    let Some(relative) = lookup_child(&dir, entry) else {
                        continue;
                    };
                    let path = dir.path().join(relative);
                    if path.as_os_str().len() > 4096
                        || !mounts
                            .resolve(&path)
                            .is_ok_and(|record| record.id == mount.id)
                    {
                        continue;
                    }
                    pending.push((path, Some(entry.tree_id)));
                }
                if result.is_ok() || query.count == 0 || query.next_tree_id <= previous {
                    break;
                }
            }
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subvolume_lookup_retains_path_bytes_and_rejects_escaping_names() {
        assert_eq!(
            child_path(b"below/\xff/\0", b"child\0")
                .unwrap()
                .as_os_str()
                .as_bytes(),
            b"below/\xff/child"
        );
        assert_eq!(child_path(b"\0", b"child\0").unwrap(), Path::new("child"));
        for (parent, name) in [
            (b"../\0".as_slice(), b"child\0".as_slice()),
            (b"/outer/\0", b"child\0"),
            (b"\0", b"a/b\0"),
            (b"\0", b"..\0"),
            (b"\0", b"unterminated"),
        ] {
            assert!(child_path(parent, name).is_none());
        }
    }
}
