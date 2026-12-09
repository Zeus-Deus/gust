//! Descriptor-based Linux filesystem identity for persisted receipts.
//!
//! Btrfs derives its statfs ID from the filesystem and subvolume rather than
//! its mount-time anonymous device number. Callers must still prove the
//! current mount and rename-domain boundaries with live descriptor checks.

use rustix::fd::BorrowedFd;
use serde::{Deserialize, Serialize};
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FilesystemIdentity {
    kind: u64,
    id: [i32; 2],
}

impl FilesystemIdentity {
    /// Read the kernel ID from an already-held descriptor, without following
    /// a candidate pathname. A zero ID supplies no stable evidence.
    pub(crate) fn read(fd: BorrowedFd<'_>) -> io::Result<Option<Self>> {
        let stat = rustix::fs::fstatfs(fd)?;
        // SAFETY: Linux fsid_t is a C struct containing two initialized
        // 32-bit integers. Both the libc and linux_raw backends use that ABI.
        let id = unsafe { std::mem::transmute::<rustix::fs::Fsid, [i32; 2]>(stat.f_fsid) };
        Ok((id != [0; 2]).then_some(Self {
            kind: stat.f_type as u64,
            id,
        }))
    }

    /// The legacy renumbering exception is specific to Btrfs anonymous devices.
    pub(crate) fn is_btrfs(self) -> bool {
        self.kind == 0x9123_683e
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, os::fd::AsFd};

    #[test]
    fn held_descriptors_on_one_filesystem_have_the_same_id() {
        let temp = std::env::temp_dir();
        let first = File::open(&temp).unwrap();
        let second = File::open(&temp).unwrap();
        let fs = FilesystemIdentity::read(first.as_fd()).unwrap().unwrap();
        assert_eq!(FilesystemIdentity::read(second.as_fd()).unwrap(), Some(fs));
        assert_eq!(
            serde_json::from_slice::<FilesystemIdentity>(&serde_json::to_vec(&fs).unwrap())
                .unwrap(),
            fs
        );
    }
}
