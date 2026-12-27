//! What "everywhere" covers: Home, the local disks mounted inside it, and
//! the drives the sidebar shows. Network and cloud places never.

use crate::mount_table::MountInfo;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// One tree of names to search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub path: PathBuf,
    /// The drive's name, or empty for Home.
    pub label: String,
    /// The filesystem updates a folder's time whenever its names change, also
    /// when another system writes to it. Without that (FAT, NTFS) the tree is
    /// read again in full each time.
    pub trust_times: bool,
    /// Mount points below `path` that must not be touched: they are, or may
    /// lead to, another computer.
    pub closed: Vec<PathBuf>,
}

/// Local filesystems whose folder times can be relied on.
fn keeps_times(fs: &str) -> bool {
    matches!(
        fs,
        "btrfs" | "ext2" | "ext3" | "ext4" | "xfs" | "f2fs" | "zfs" | "bcachefs" | "jfs" | "tmpfs"
    )
}

/// Filesystems on a disk in this computer. An allowlist: an unknown kind may
/// be a remote one, and a hung remote read cannot be taken back.
fn is_local(fs: &str) -> bool {
    keeps_times(fs)
        || matches!(
            fs,
            "vfat"
                | "msdos"
                | "exfat"
                | "ntfs"
                | "ntfs3"
                | "fuseblk"
                | "hfsplus"
                | "hfs"
                | "apfs"
                | "iso9660"
                | "udf"
                | "ecryptfs"
        )
}

/// Mount points that /etc/fstab mounts on first use from a local disk. Until
/// then the kernel shows only `autofs`, which could just as well be a server.
pub fn local_automounts(fstab: &str) -> BTreeSet<PathBuf> {
    let rows: Vec<(PathBuf, PathBuf, &str, &str)> = fstab
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let decode = |s: &str| PathBuf::from(crate::mount_table::decode_field(s.as_bytes()));
            Some((decode(f.next()?), decode(f.next()?), f.next()?, f.next()?))
        })
        .collect();
    // The filesystem a path sits on, following bind mounts to their source.
    let local = |mut path: PathBuf| {
        for _ in 0..8 {
            let Some(row) = rows
                .iter()
                .filter(|r| path.starts_with(&r.1))
                .max_by_key(|r| r.1.as_os_str().len())
            else {
                return false;
            };
            if !row.3.split(',').any(|o| o == "bind" || o == "rbind") {
                return is_local(row.2);
            }
            path = row.0.clone();
        }
        false
    };
    rows.iter()
        .filter(|r| r.3.split(',').any(|o| o == "x-systemd.automount"))
        .filter(|r| local(r.1.clone()))
        .map(|r| r.1.clone())
        .collect()
}

/// The trees to search, Home first. `drives` are the sidebar's mounted ones.
/// Pure: everything comes from the kernel's own mount table.
pub fn roots(
    home: &Path,
    mounts: &MountInfo,
    automounts: &BTreeSet<PathBuf>,
    drives: &[(PathBuf, String)],
) -> Vec<Root> {
    let mut out: Vec<Root> = Vec::new();
    let wanted = std::iter::once((home.to_path_buf(), String::new())).chain(drives.iter().cloned());
    for (path, label) in wanted {
        if out.iter().any(|r| path.starts_with(&r.path)) {
            continue; // already covered, as a drive mounted inside Home is
        }
        let Ok(on) = mounts.resolve(&path) else {
            continue;
        };
        if !is_local(&on.fs_type) {
            continue;
        }
        let closed = mounts
            .walk_boundaries()
            .filter(|m| *m != path && m.starts_with(&path))
            .filter(|m| match mounts.resolve(m) {
                Ok(at) if at.fs_type == "autofs" => !automounts.contains(*m),
                Ok(at) => !is_local(&at.fs_type),
                Err(_) => true,
            })
            .map(Path::to_path_buf)
            .collect();
        out.push(Root {
            trust_times: keeps_times(&on.fs_type),
            path,
            label,
            closed,
        });
    }
    out
}

/// [`roots`] for this computer. Asks lsblk and /proc, so: on a worker.
pub fn current(home: &Path) -> Vec<Root> {
    let Some(mounts) = crate::stall::current_mounts() else {
        return Vec::new();
    };
    let fstab = std::fs::read_to_string("/etc/fstab").unwrap_or_default();
    let drives: Vec<_> = crate::devices::list_devices()
        .into_iter()
        .filter_map(|d| Some((d.mount_point.clone()?, d.display())))
        .collect();
    roots(home, &mounts, &local_automounts(&fstab), &drives)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTS: &str = "\
1 0 0:1 / / rw - btrfs /dev/a rw
2 1 0:2 / /home rw - btrfs /dev/a rw
3 2 0:3 / /home/u/Projects rw - autofs systemd-1 rw
4 2 0:4 / /home/u/NAS rw - autofs systemd-1 rw
5 2 0:5 / /home/u/Cloud rw - fuse.rclone r rw
6 2 0:6 /models /home/u/models rw - btrfs /dev/b rw
7 2 0:7 / /home/u/new rw - somethingfs x rw
8 1 8:1 / /run/media/u/STICK rw - vfat /dev/sdb1 rw
9 1 0:9 / /mnt/server rw - nfs4 server:/x rw
";
    const FSTAB: &str = "\
# <file system> <mount point> <type> <options>
UUID=1 / btrfs rw 0 0
UUID=2 /data btrfs nofail,x-systemd.automount 0 0
/data/Projects /home/u/Projects none bind,x-systemd.automount 0 0
server:/x /home/u/NAS nfs4 x-systemd.automount 0 0
server:/y /srv/y nfs4 rw 0 0
/srv/y/z /home/u/NAS2 none bind,x-systemd.automount 0 0
";

    #[test]
    fn everywhere_is_home_its_local_disks_and_drives_but_never_the_network() {
        let autos = local_automounts(FSTAB);
        assert_eq!(
            autos
                .iter()
                .map(|p| p.to_str().unwrap())
                .collect::<Vec<_>>(),
            ["/data", "/home/u/Projects"],
            "a server, or a bind of a folder on one, is not a local disk"
        );
        let mounts = MountInfo::parse(MOUNTS.as_bytes()).unwrap();
        let drive = |p: &str| (PathBuf::from(p), "Stick".to_string());
        let got = roots(
            Path::new("/home/u"),
            &mounts,
            &autos,
            &[
                drive("/run/media/u/STICK"),
                drive("/mnt/server"),
                drive("/home/u/models"),
            ],
        );
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0].path, Path::new("/home/u"));
        assert!(got[0].trust_times);
        assert_eq!(
            got[0].closed,
            ["/home/u/Cloud", "/home/u/NAS", "/home/u/new"].map(PathBuf::from)
        );
        assert_eq!(got[1].label, "Stick");
        assert!(!got[1].trust_times, "FAT times are not reliable");
    }

    #[test]
    fn a_home_on_a_server_is_not_crawled() {
        let mounts = MountInfo::parse(
            b"1 0 0:1 / / rw - ext4 /dev/a rw\n2 1 0:2 / /home rw - nfs4 server:/home rw\n",
        )
        .unwrap();
        assert!(roots(Path::new("/home/u"), &mounts, &BTreeSet::new(), &[]).is_empty());
    }
}
