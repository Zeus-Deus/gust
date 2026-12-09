//! Removable devices — USB sticks, cards and discs (DESIGN §6.13, plan §3).
//!
//! Discovery is a local read of the kernel's own view via `lsblk --json`. It
//! cannot hang on a network and needs no daemon, so the device list works on
//! a machine with no UDisks at all — the mount and eject *actions* are simply
//! unavailable there, and say so.
//!
//! Gust never mounts anything on its own. A device is a row with a visible
//! action, exactly as a remote place is.

use std::path::PathBuf;
use std::process::Command;

mod evidence;
mod lsblk;
pub use evidence::{
    bind_cleartext_after_unlock, parse_lsblk_evidence_checked, revalidate_device, CleartextBinding,
    DeviceBinding, DeviceEvidence, DeviceEvidenceOrigin, DeviceEvidenceUnavailable, DeviceNumber,
    DeviceObservation, DeviceRevalidation, KernelBlockInstance,
};
pub use lsblk::{
    parse_lsblk_checked, LsblkParseError, MAX_LSBLK_BYTES, MAX_LSBLK_DEPTH, MAX_LSBLK_ROWS,
};

/// What kind of thing this is, in words a person uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    /// A USB stick, SD card or external drive.
    Removable,
    /// An optical drive. May be empty, which is a fact worth stating.
    Disc,
}

/// A volume worth offering the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Kernel name, e.g. `sdb1`.
    pub name: String,
    /// Device node, e.g. `/dev/sdb1`.
    pub path: String,
    pub kind: DeviceKind,
    /// Filesystem label when it has one; otherwise the size is the name.
    pub label: Option<String>,
    pub size: String,
    /// Filesystem type, when the kernel could identify one. `None` on an
    /// empty optical drive or an unformatted stick.
    pub fstype: Option<String>,
    /// Where it is mounted, if it is. For an encrypted drive, where its
    /// unlocked contents are mounted.
    pub mount_point: Option<PathBuf>,
    /// An encrypted (LUKS) drive: it must be unlocked with its passphrase
    /// before there is anything to open.
    pub encrypted: bool,
    /// While an encrypted drive is unlocked, the device its contents are
    /// read through (e.g. `/dev/dm-0`). `None` while locked.
    pub cleartext: Option<String>,
}

impl Device {
    /// What the sidebar shows. A label if there is one, else something
    /// honest: "32 GB drive", never a bare device node.
    pub fn display(&self) -> String {
        if let Some(l) = &self.label {
            if !l.trim().is_empty() {
                return l.clone();
            }
        }
        match self.kind {
            DeviceKind::Disc => "Disc".to_string(),
            DeviceKind::Removable => format!("{} drive", self.size),
        }
    }

    /// The state in words, for the row's second line. Colour alone is not
    /// enough (plan §2 mockup F).
    pub fn state_text(&self) -> String {
        if self.is_empty_drive() {
            return match self.kind {
                DeviceKind::Disc => "nothing in the drive".into(),
                // A stick is always "in the drive"; what is missing is a
                // filesystem the kernel can name (blank or wiped).
                DeviceKind::Removable => "no readable filesystem".into(),
            };
        }
        if self.is_locked() {
            return "locked".into();
        }
        match &self.mount_point {
            Some(_) => "connected".into(),
            None if self.encrypted => "unlocked".into(),
            None => "not connected".into(),
        }
    }

    /// An encrypted drive whose passphrase has not been given yet.
    pub fn is_locked(&self) -> bool {
        self.encrypted && self.cleartext.is_none()
    }

    /// The device a mount or unmount acts on: the unlocked contents of an
    /// encrypted drive, else the device itself.
    pub fn mount_target(&self) -> &str {
        self.cleartext.as_deref().unwrap_or(&self.path)
    }

    /// An optical drive with no disc in it, or a device with no filesystem.
    pub fn is_empty_drive(&self) -> bool {
        self.fstype.is_none() && self.mount_point.is_none()
    }

    /// Is there anything here that mounting could open?
    pub fn can_mount(&self) -> bool {
        !self.is_empty_drive()
    }

    pub fn is_mounted(&self) -> bool {
        self.mount_point.is_some()
    }
}

/// udev keeps these folders of links in step with the kernel's block
/// devices. Watching them (not `/dev`, where every new terminal is an
/// event) tells Gust when a device came, went or got a filesystem.
pub const DEVICE_WATCH_DIRS: [&str; 3] = [
    "/dev/disk/by-diskseq",
    "/dev/disk/by-label",
    "/dev/disk/by-uuid",
];

/// One row of `lsblk --json` output, before Gust decides what to do with it.
#[derive(Debug, Clone)]
pub struct RawBlock {
    pub name: String,
    pub path: String,
    pub size: String,
    pub removable: bool,
    pub hotplug: bool,
    pub kind: String,
    pub fstype: Option<String>,
    pub label: Option<String>,
    pub mount_point: Option<String>,
    /// The kernel name of the device this one sits on (`lsblk` PKNAME): a
    /// partition's disk, an unlocked volume's encrypted drive.
    pub parent: Option<String>,
}

/// Should this block device be offered to the user?
///
/// Removable or hotplug, and not something that is really part of the
/// machine. The exclusions matter as much as the inclusions: showing swap or
/// the root disk as an ejectable device is how somebody unmounts their own
/// system.
pub fn is_offerable(b: &RawBlock) -> bool {
    // A loop device is an image file, not a device. Showing it invites
    // "ejecting" a file, which means nothing.
    if b.kind == "loop" {
        return false;
    }
    // Device-mapper and LVM internals are plumbing, not places.
    if b.name.starts_with("dm-") || b.kind == "lvm" {
        return false;
    }
    // zram and swap are not storage the user browses.
    if b.name.starts_with("zram") || b.fstype.as_deref() == Some("swap") {
        return false;
    }
    if b.kind == "rom" {
        return true;
    }
    b.removable || b.hotplug
}

/// Turn an offerable block device into a Device.
pub fn to_device(b: &RawBlock) -> Device {
    Device {
        name: b.name.clone(),
        path: b.path.clone(),
        kind: if b.kind == "rom" {
            DeviceKind::Disc
        } else {
            DeviceKind::Removable
        },
        label: b.label.clone(),
        size: b.size.clone(),
        fstype: b.fstype.clone(),
        mount_point: b.mount_point.as_ref().map(PathBuf::from),
        encrypted: b.fstype.as_deref() == Some("crypto_LUKS"),
        cleartext: None,
    }
}

/// The devices worth offering, with each encrypted drive joined to its
/// unlocked volume (a `crypt` child), whose mount point it takes. The
/// volume itself is never a row of its own: it is the same drive.
pub fn offerable_devices(raw: &[RawBlock]) -> Vec<Device> {
    raw.iter()
        .filter(|b| is_offerable(b))
        .map(|b| {
            let mut d = to_device(b);
            if d.encrypted {
                if let Some(c) = raw
                    .iter()
                    .find(|c| c.kind == "crypt" && c.parent.as_deref() == Some(b.name.as_str()))
                {
                    d.cleartext = Some(c.path.clone());
                    d.mount_point = c.mount_point.as_ref().map(PathBuf::from);
                }
            }
            d
        })
        .collect()
}

/// Compatibility adapter; errors become an empty list. Fallible refreshes must
/// use `parse_lsblk_checked` to distinguish refusal from an empty inventory.
pub fn parse_lsblk(json: &str) -> Vec<RawBlock> {
    parse_lsblk_checked(json).unwrap_or_default()
}

/// The devices the sidebar shows: only ones a click can do something with.
/// An empty optical drive or a stick with no filesystem the kernel can
/// name has nothing to open, so it gets no row (Flea 0.3.7: "drives with
/// no filesystem no longer leave an unusable sidebar row").
pub fn sidebar_devices(all: Vec<Device>) -> Vec<Device> {
    all.into_iter().filter(|d| !d.is_empty_drive()).collect()
}

/// Ask the kernel what block devices exist.
///
/// A local read: this cannot hang on a network and needs no daemon.
pub fn list_devices() -> Vec<Device> {
    let out = Command::new("lsblk")
        .args([
            "--json",
            "-o",
            "NAME,PATH,PKNAME,SIZE,RM,HOTPLUG,TYPE,FSTYPE,LABEL,MOUNTPOINT",
        ])
        .output();
    let Ok(out) = out else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    offerable_devices(&parse_lsblk(&String::from_utf8_lossy(&out.stdout)))
}

/// Capture the sidebar's full device topology on a worker. Blkid probing is
/// disabled: filesystem signatures come from the udev database.
pub fn observe_sidebar(cancel: &crate::lister::CancelToken) -> Option<Vec<DeviceObservation>> {
    use std::{io::Read, os::unix::fs::MetadataExt, path::Path, process::Stdio};

    fn read(path: &str, limit: u64) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(limit + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(std::io::Error::other("Device inventory exceeds its limit"));
        }
        Ok(bytes)
    }

    if cancel.is_cancelled() {
        return None;
    }
    let mut child = Command::new("lsblk")
        .args([
            "--json", "--tree", "--all", "--properties-by", "udev,none", "--output",
            "NAME,KNAME,PATH,PKNAME,SIZE,RM,HOTPLUG,TYPE,FSTYPE,LABEL,MOUNTPOINT,MOUNTPOINTS,MAJ:MIN,DISK-SEQ,PARTTYPE,UUID,PARTUUID,PARTLABEL",
        ])
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn().ok()?;
    let mut bytes = Vec::new();
    let read_output = child
        .stdout
        .take()
        .expect("piped lsblk stdout")
        .take(MAX_LSBLK_BYTES as u64 + 1)
        .read_to_end(&mut bytes);
    if read_output.is_err() || bytes.len() > MAX_LSBLK_BYTES {
        let _ = child.kill();
    }
    let success = child.wait().ok()?.success();
    if !success || read_output.is_err() || bytes.len() > MAX_LSBLK_BYTES || cancel.is_cancelled() {
        return None;
    }
    let inventory = std::str::from_utf8(&bytes).ok()?;
    let mounts = read(
        "/proc/self/mountinfo",
        crate::mount_table::MAX_MOUNTINFO_BYTES as u64,
    )
    .ok()
    .and_then(|bytes| crate::mount_table::MountInfo::parse(&bytes).ok());
    let fstab = match read("/etc/fstab", 1024 * 1024) {
        Ok(bytes) => parse_fstab(&bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    };
    let resolve = |source: &str| {
        use std::{os::unix::fs::FileTypeExt, path::Component};
        let path = Path::new(source);
        if !path.starts_with("/dev") || path.components().any(|c| matches!(c, Component::ParentDir))
        {
            return None;
        }
        let stat = std::fs::metadata(path).ok()?;
        stat.file_type().is_block_device().then(|| DeviceNumber {
            major: rustix::fs::major(stat.rdev()),
            minor: rustix::fs::minor(stat.rdev()),
        })
    };
    let identity = |number: DeviceNumber| {
        let path = PathBuf::from(format!("/sys/dev/block/{}:{}", number.major, number.minor));
        let identity = std::fs::metadata(&path).ok()?;
        let location = std::fs::read_link(path).ok()?;
        let parent = Path::new("/sys/dev/block").join(location.parent()?);
        let sequence = std::fs::read_to_string(parent.join("diskseq"))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        Some((sequence, (identity.dev(), identity.ino())))
    };
    let kernel_path = |number: DeviceNumber| {
        let path = format!("/sys/dev/block/{}:{}/uevent", number.major, number.minor);
        let data = read(&path, 4096).ok()?;
        let name = std::str::from_utf8(&data)
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("DEVNAME="))?;
        (!name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)))
        .then(|| format!("/dev/{name}"))
    };
    let rows = evidence::sidebar_observations(inventory, identity, kernel_path, |rows| {
        sidebar_offers(
            rows,
            mounts.as_ref(),
            fstab.as_deref(),
            resolve,
            systemd_manages_mount,
        )
    })
    .ok()?;
    (!cancel.is_cancelled()).then_some(rows)
}

struct FstabEntry {
    source: String,
    target: String,
}

fn parse_fstab(bytes: &[u8]) -> Option<Vec<FstabEntry>> {
    bytes
        .split(|byte| *byte == b'\n')
        .filter_map(|line| {
            let fields = crate::mount_table::fields(line)
                .take_while(|field| !field.starts_with(b"#"))
                .take(4)
                .collect::<Vec<_>>();
            (!fields.is_empty()).then_some(fields)
        })
        .map(|fields| {
            let [source, target, _, _] = fields.as_slice() else {
                return None;
            };
            Some(FstabEntry {
                source: crate::mount_table::decode_field(source)
                    .into_string()
                    .ok()?,
                target: crate::mount_table::decode_field(target)
                    .into_string()
                    .ok()?,
            })
        })
        .collect()
}

/// A systemd unit can explicitly mount underneath UDisks' usual media
/// directory too. Check the unit paths without querying the manager.
fn systemd_manages_mount(target: &std::path::Path) -> bool {
    use std::{fmt::Write, os::unix::ffi::OsStrExt};
    let mut unit = String::new();
    for (i, byte) in target
        .as_os_str()
        .as_bytes()
        .iter()
        .skip(1)
        .copied()
        .enumerate()
    {
        match byte {
            b'/' => unit.push('-'),
            b'.' if i != 0 => unit.push('.'),
            b':' | b'_' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => unit.push(char::from(byte)),
            _ => {
                let _ = write!(unit, "\\x{byte:02x}");
            }
        }
    }
    unit.push_str(".mount");
    [
        "/etc/systemd/system",
        "/etc/systemd/system.control",
        "/run/systemd/system",
        "/run/systemd/system.control",
        "/run/systemd/transient",
        "/run/systemd/generator",
        "/run/systemd/generator.early",
        "/run/systemd/generator.late",
        "/usr/local/lib/systemd/system",
        "/usr/lib/systemd/system",
    ]
    .iter()
    .any(
        |dir| match std::fs::symlink_metadata(std::path::Path::new(dir).join(&unit)) {
            Ok(_) => true,
            Err(error) => error.kind() != std::io::ErrorKind::NotFound,
        },
    )
}

fn sidebar_offers(
    rows: &[evidence::Row],
    mounts: Option<&crate::mount_table::MountInfo>,
    fstab: Option<&[FstabEntry]>,
    resolve: impl Fn(&str) -> Option<DeviceNumber>,
    systemd_manages: impl Fn(&std::path::Path) -> bool,
) -> Vec<bool> {
    use std::{
        collections::{HashMap, HashSet, VecDeque},
        path::Path,
    };

    fn system_target(target: &Path) -> bool {
        target == Path::new("/")
            || target.as_os_str().as_encoded_bytes().starts_with(b"/boot")
            || ["/efi", "/home", "/usr", "/var"]
                .iter()
                .any(|path| target == Path::new(path))
    }

    let mut names = HashMap::new();
    let mut uuids = HashMap::<&str, Vec<usize>>::new();
    let mut ancestors = vec![Vec::new(); rows.len()];
    let mut root = HashSet::new();
    let mut protected = HashSet::new();
    let mut internal_in_use = HashSet::new();
    let mut record_mount = |i, path: &Path| {
        if path == Path::new("/") {
            root.insert(i);
        }
        if system_target(path) {
            protected.insert(i);
        } else if path.is_absolute()
            && ((!path.starts_with("/run/media") && !path.starts_with("/media"))
                || systemd_manages(path))
        {
            internal_in_use.insert(i);
        }
    };
    let mut complete = mounts.is_some() && fstab.is_some();
    let observed_mounts = mounts.and_then(|mounts| mounts.visible_mounts().ok());
    complete &= observed_mounts.is_some();
    let mut by_number = HashMap::<_, Vec<usize>>::new();
    for (i, row) in rows.iter().enumerate() {
        if let Some(number) = row.number {
            by_number
                .entry((u64::from(number.major), u64::from(number.minor)))
                .or_default()
                .push(i);
        }
        if let Some(name) = row.kname.as_deref() {
            if let Some(previous) = names.insert(name, i) {
                ancestors[i].push(previous);
                ancestors[previous].push(i);
            }
        }
        if let Some(uuid) = row.sidebar.uuid.as_deref().filter(|s| !s.is_empty()) {
            uuids.entry(uuid).or_default().push(i);
        }
        let points = row
            .sidebar
            .mountpoints
            .iter()
            .flatten()
            .filter_map(|p| p.as_deref())
            .chain(row.block.mount_point.as_deref());
        for path in points {
            record_mount(i, Path::new(path));
        }
    }
    for (i, row) in rows.iter().enumerate() {
        ancestors[i].extend(row.parent);
        if let Some(parent) = row.block.parent.as_deref().and_then(|name| names.get(name)) {
            ancestors[i].push(*parent);
        }
    }
    if let Some(mounts) = observed_mounts {
        for mount in mounts {
            let Some(indices) = by_number.get(&mount.device) else {
                continue;
            };
            for &i in indices {
                record_mount(i, &mount.mount_point);
            }
        }
    }
    for entry in fstab.into_iter().flatten() {
        let target = Path::new(&entry.target);
        let source = entry.source.as_str();
        let tag = source.split_once('=');
        let alias = (tag.is_none()
            && source.starts_with("/dev/")
            && !rows.iter().any(|row| row.block.path == source))
        .then(|| resolve(source))
        .flatten();
        let mut matches = false;
        for (i, row) in rows.iter().enumerate() {
            let matched = match tag {
                Some(("UUID", id)) => row.sidebar.uuid.as_deref() == Some(id),
                Some(("PARTUUID", id)) => row
                    .sidebar
                    .partuuid
                    .as_deref()
                    .is_some_and(|v| v.eq_ignore_ascii_case(id)),
                Some(("PARTLABEL", label)) => row.sidebar.partlabel.as_deref() == Some(label),
                Some(("LABEL", label)) => row.block.label.as_deref() == Some(label),
                _ => row.block.path == source || alias.is_some_and(|id| row.number == Some(id)),
            };
            if matched {
                matches = true;
                if system_target(target) {
                    protected.insert(i);
                } else {
                    internal_in_use.insert(i);
                }
                if target == Path::new("/") {
                    root.insert(i);
                }
            }
        }
        if !matches
            && (source.starts_with("/dev/")
                || matches!(tag, Some(("UUID" | "PARTUUID" | "LABEL" | "PARTLABEL", _))))
        {
            complete = false;
        }
    }

    // Propagate protection through every captured backing edge and filesystem
    // UUID group. Expand each group once, even with repeated md/mapper rows.
    let closure = |seeds: &mut HashSet<usize>| {
        let mut queue = seeds.iter().copied().collect::<VecDeque<_>>();
        let mut groups = HashSet::new();
        while let Some(i) = queue.pop_front() {
            let peers = rows[i]
                .sidebar
                .uuid
                .as_deref()
                .filter(|uuid| groups.insert(*uuid))
                .and_then(|uuid| uuids.get(uuid));
            for next in ancestors[i]
                .iter()
                .chain(peers.into_iter().flatten())
                .copied()
            {
                if seeds.insert(next) {
                    queue.push_back(next);
                }
            }
        }
    };
    complete &= !root.is_empty();
    closure(&mut root);
    closure(&mut protected);
    closure(&mut internal_in_use);
    let system_disks = root
        .iter()
        .copied()
        .filter(|i| rows[*i].block.kind == "disk")
        .filter_map(|i| rows[i].kname.as_deref())
        .collect::<HashSet<_>>();

    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let block = &row.block;
            if protected.contains(&i)
                || root.contains(&i)
                || row.parent.is_some_and(|parent| {
                    rows[parent].block.kind == "disk" && root.contains(&parent)
                })
                || block
                    .parent
                    .as_deref()
                    .is_some_and(|name| system_disks.contains(name))
            {
                return false;
            }
            if block
                .fstype
                .as_deref()
                .is_some_and(|fs| matches!(fs, "swap" | "LVM2_member" | "linux_raid_member"))
                || row.sidebar.parttype.as_deref().is_some_and(|id| {
                    id.eq_ignore_ascii_case("c12a7328-f81f-11d2-ba4b-00a0c93ec93b")
                        || id.eq_ignore_ascii_case("0xef")
                })
            {
                return false;
            }
            if block.kind == "crypt" {
                return false;
            }
            if is_offerable(block) {
                return true;
            }
            complete
                && !internal_in_use.contains(&i)
                && block.kind == "part"
                && row.sidebar.mountpoints.is_some()
                && row
                    .sidebar
                    .parttype
                    .as_ref()
                    .is_some_and(|id| !id.is_empty())
                && row.kname.is_some()
                && row.number.is_some()
                && row.parent.is_some_and(|parent| {
                    rows[parent].block.kind == "disk" && !root.contains(&parent)
                })
                && match block.fstype.as_deref() {
                    Some("btrfs") => row
                        .sidebar
                        .uuid
                        .as_ref()
                        .is_some_and(|uuid| !uuid.is_empty()),
                    Some(
                        "ext2" | "ext3" | "ext4" | "xfs" | "f2fs" | "ntfs" | "ntfs3" | "exfat"
                        | "vfat" | "hfs" | "hfsplus" | "udf" | "iso9660" | "jfs" | "bcachefs"
                        | "crypto_LUKS",
                    ) => true,
                    _ => false,
                }
        })
        .collect()
}

/// Why a mount or eject could not be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceError {
    /// UDisks is not installed. Discovery still works; the actions do not.
    NoUdisks,
    /// A transfer is running on this device.
    Busy(String),
    Refused(String),
}

impl DeviceError {
    pub fn message(&self) -> String {
        match self {
            DeviceError::NoUdisks => {
                "Mounting needs udisks2, which is not installed. The device is \
                 listed, but Gust cannot mount it."
                    .into()
            }
            DeviceError::Busy(what) => {
                format!("{what} is still running. Ejecting now would interrupt it.")
            }
            DeviceError::Refused(why) => why.clone(),
        }
    }
}

/// Is the tool that performs mounts available?
pub fn udisks_available() -> bool {
    Command::new("udisksctl")
        .arg("help")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// The argv for mounting a device. Separated from running it so the safety
/// properties can be tested without touching real hardware.
///
/// No shell: the device node is a separate argument, so a device whose name
/// contains shell metacharacters is still just a device node.
pub fn mount_args(device_path: &str) -> Vec<String> {
    vec![
        "mount".into(),
        "-b".into(),
        device_path.to_string(),
        "--no-user-interaction".into(),
    ]
}

/// The argv for unmounting.
pub fn unmount_args(device_path: &str) -> Vec<String> {
    vec![
        "unmount".into(),
        "-b".into(),
        device_path.to_string(),
        "--no-user-interaction".into(),
    ]
}

/// The argv for unlocking an encrypted drive. The passphrase is NOT here:
/// it is written to the child's stdin, which udisksctl reads as the key
/// (`--key-file /dev/stdin`), so it never appears in argv, the environment
/// or a file (AGENTS.md: no secret in argv, env, logs or config).
pub fn unlock_args(device_path: &str) -> Vec<String> {
    vec![
        "unlock".into(),
        "-b".into(),
        device_path.to_string(),
        "--no-user-interaction".into(),
        "--key-file".into(),
        "/dev/stdin".into(),
    ]
}

/// The argv for locking an encrypted drive again (after its contents are
/// unmounted), so it is safe to unplug.
pub fn lock_args(device_path: &str) -> Vec<String> {
    vec![
        "lock".into(),
        "-b".into(),
        device_path.to_string(),
        "--no-user-interaction".into(),
    ]
}

/// An explicit selection may need the system's polkit agent even after Gust
/// has proved this internal partition is separate from system storage.
pub fn mount_internal(
    device: &str,
    cancel: &crate::lister::CancelToken,
    deadline: std::time::Instant,
) -> Result<PathBuf, DeviceError> {
    let output = run_internal(
        Command::new("udisksctl"),
        mount_args(device),
        &[],
        cancel,
        deadline,
    )?;
    let path = output
        .strip_suffix('\n')
        .unwrap_or(&output)
        .strip_prefix("Mounted ")
        .and_then(|line| line.split_once(" at "))
        .map(|(_, path)| PathBuf::from(path))
        .filter(|path| {
            path.is_absolute()
                && !path
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
        });
    path.ok_or_else(|| {
        DeviceError::Refused(
            "The drive was mounted, but UDisks did not return a usable folder.".into(),
        )
    })
}

/// The passphrase goes only to udisksctl's stdin. The polkit agent, if needed,
/// collects its own system authentication separately.
pub fn unlock_internal(
    device: &str,
    secret: &[u8],
    cancel: &crate::lister::CancelToken,
    deadline: std::time::Instant,
) -> Result<String, DeviceError> {
    let output = run_internal(
        Command::new("udisksctl"),
        unlock_args(device),
        secret,
        cancel,
        deadline,
    )?;
    unlocked_as(&output).ok_or_else(|| {
        DeviceError::Refused(
            "The drive was unlocked, but UDisks did not return usable contents.".into(),
        )
    })
}

fn run_internal(
    mut command: Command,
    args: Vec<String>,
    secret: &[u8],
    cancel: &crate::lister::CancelToken,
    deadline: std::time::Instant,
) -> Result<String, DeviceError> {
    use std::{
        io::{self, Read, Write},
        os::{fd::AsFd, unix::process::CommandExt},
        process::Stdio,
        time::{Duration, Instant},
    };
    const LIMIT: usize = 64 * 1024;
    fn drain(pipe: &mut (impl Read + AsFd), output: &mut Vec<u8>) -> io::Result<()> {
        let flags = rustix::fs::fcntl_getfl(&*pipe)?;
        rustix::fs::fcntl_setfl(&*pipe, flags | rustix::fs::OFlags::NONBLOCK)?;
        match pipe
            .take((LIMIT - output.len() + 1) as u64)
            .read_to_end(output)
        {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error),
        }
        if output.len() > LIMIT {
            return Err(io::Error::other("UDisks reply is too large"));
        }
        Ok(())
    }

    let reply_error = || {
        DeviceError::Refused(
            "Could not read the UDisks result. Check the drive before retrying.".into(),
        )
    };
    let stopped = || {
        DeviceError::Refused("The UDisks request stopped. Check the drive before retrying.".into())
    };
    if secret.len() > 4096 {
        return Err(DeviceError::Refused(
            "The drive passphrase is too long.".into(),
        ));
    }
    if cancel.is_cancelled() || Instant::now() >= deadline {
        return Err(stopped());
    }
    let mut child = command
        .args(
            args.iter()
                .filter(|arg| arg.as_str() != "--no-user-interaction"),
        )
        .env("LC_ALL", "C.UTF-8")
        .env("G_FILENAME_ENCODING", "UTF-8")
        .env_remove("G_BROKEN_FILENAMES")
        .process_group(0)
        .stdin(if secret.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| DeviceError::NoUdisks)?;
    let result = (|| {
        if let Some(mut pipe) = child.stdin.take() {
            pipe.write_all(secret).map_err(|_| reply_error())?;
        }
        let mut stdout = child.stdout.take().expect("piped UDisks stdout");
        let mut stderr = child.stderr.take().expect("piped UDisks stderr");
        let mut output = Vec::new();
        let mut diagnostic = Vec::new();
        loop {
            if cancel.is_cancelled() || Instant::now() >= deadline {
                return Err(stopped());
            }
            let status = child.try_wait().map_err(|_| reply_error())?;
            drain(&mut stdout, &mut output).map_err(|_| reply_error())?;
            drain(&mut stderr, &mut diagnostic).map_err(|_| reply_error())?;
            if let Some(status) = status {
                if status.success() {
                    return String::from_utf8(output).map_err(|_| reply_error());
                }
                let stderr = String::from_utf8_lossy(&diagnostic);
                let message = if !secret.is_empty()
                    && unlock_failure(&stderr).starts_with("That passphrase")
                {
                    "That passphrase did not unlock the drive."
                } else if stderr.contains("NotAuthorized") || stderr.contains("Authentication") {
                    "The system did not authorize this device operation."
                } else {
                    "The device operation failed. Check the drive before retrying."
                };
                return Err(DeviceError::Refused(message.into()));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    })();
    if result.is_err() && child.try_wait().ok().flatten().is_none() {
        if let Some(group) = rustix::process::Pid::from_raw(child.id() as i32) {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
        let _ = child.wait();
    }
    result
}

/// udisksctl's last error line, in words a person can act on.
pub fn unlock_failure(stderr: &str) -> String {
    let last = stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty() && !l.contains("controlling terminal"))
        .unwrap_or("")
        .trim();
    if last.contains("Incorrect passphrase") || last.contains("No key available") {
        "That passphrase did not unlock the drive. Nothing was changed.".into()
    } else if last.contains("NotAuthorized") {
        "This account is not allowed to unlock drives (polkit said no).".into()
    } else if last.contains("AlreadyUnlocked") || last.contains("already unlocked") {
        "That drive is already unlocked.".into()
    } else if last.is_empty() {
        "Could not unlock the drive; udisks did not say why.".into()
    } else {
        format!("Could not unlock the drive: {last}")
    }
}

/// udisksctl's mount error, in words a person can act on.
pub fn mount_failure(stderr: &str) -> String {
    let last = stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty() && !l.contains("controlling terminal"))
        .unwrap_or("")
        .trim();
    if last.contains("not a mountable filesystem") {
        "There is no filesystem on it that Linux can open. If it is encrypted, it is \
         unlocked now; eject it to lock it again."
            .into()
    } else if last.contains("NotAuthorized") {
        "This account is not allowed to mount drives (polkit said no).".into()
    } else if last.is_empty() {
        "Could not mount that device; udisks did not say why.".into()
    } else {
        format!("Could not mount that device: {last}")
    }
}

/// Where udisksctl said it unlocked to: "Unlocked /dev/sda as /dev/dm-0."
pub fn unlocked_as(stdout: &str) -> Option<String> {
    let (_, after) = stdout.rsplit_once(" as ")?;
    let dev = after.trim().trim_end_matches('.');
    dev.starts_with("/dev/").then(|| dev.to_string())
}

#[cfg(test)]
mod tests {
    fn observed_sidebar(
        disks: serde_json::Value,
        fstab: &[u8],
        mounts: &[u8],
        partition_inode: u64,
    ) -> Vec<DeviceObservation> {
        let json = serde_json::json!({"blockdevices": disks}).to_string();
        let fstab = parse_fstab(fstab).unwrap();
        let mounts = crate::mount_table::MountInfo::parse(mounts).unwrap();
        evidence::sidebar_observations(
            &json,
            |id| {
                Some((
                    std::num::NonZeroU64::new(1).unwrap(),
                    (7, partition_inode + u64::from(id.minor)),
                ))
            },
            |id| {
                (id == (DeviceNumber {
                    major: 253,
                    minor: 2,
                }))
                .then(|| "/dev/dm-2".into())
            },
            |rows| {
                sidebar_offers(
                    rows,
                    Some(&mounts),
                    Some(&fstab),
                    |source| {
                        (source == "/dev/disk/by-id/nvme-system-config").then_some(DeviceNumber {
                            major: 259,
                            minor: 7,
                        })
                    },
                    |path| path == std::path::Path::new("/run/media/alex/systemd"),
                )
            },
        )
        .unwrap()
    }

    #[test]
    fn internal_udisks_allows_polkit_and_keeps_passphrase_on_stdin() {
        let mut tool = Command::new("sh");
        tool.args([
            "-c",
            r#"
          [ "$#" -eq 5 ] && [ "$1" = unlock ] && [ "$2" = -b ] &&
          [ "$3" = /dev/nvme1n1p1 ] && [ "$4" = --key-file ] && [ "$5" = /dev/stdin ] || exit 1
          IFS= read -r secret || [ -n "$secret" ]
          [ "${#secret}" -eq 16 ] || exit 1
          printf 'Unlocked /dev/nvme1n1p1 as /dev/dm-2.\n'
        "#,
            "fixture",
        ]);
        let stdout = run_internal(
            tool,
            unlock_args("/dev/nvme1n1p1"),
            b"synthetic secret",
            &crate::lister::CancelToken::new(),
            std::time::Instant::now() + std::time::Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(unlocked_as(&stdout).as_deref(), Some("/dev/dm-2"));
    }

    fn partition(name: &str, minor: u32, kind: &str, uuid: &str) -> serde_json::Value {
        serde_json::json!({
            "name": name, "kname": name, "path": format!("/dev/{name}"), "type": "part",
            "fstype": kind, "uuid": uuid, "mountpoints": [null], "parttype": "0x83",
            "maj:min": format!("259:{minor}"), "disk-seq": 1,
        })
    }

    fn disk(name: &str, children: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "name": name, "kname": name, "path": format!("/dev/{name}"), "type": "disk",
            "children": children,
        })
    }

    #[test]
    fn sidebar_offers_only_non_system_data_partitions() {
        let mut root = partition("nvme0n1p2", 2, "btrfs", "system");
        root["mountpoints"] = serde_json::json!(["/home", "/"]);
        let sibling = partition("nvme0n1p3", 3, "ext4", "root-sibling");
        let mut esp = partition("nvme1n1p2", 5, "vfat", "esp");
        esp["parttype"] = serde_json::json!("c12a7328-f81f-11d2-ba4b-00a0c93ec93b");
        let data = partition("nvme1n1p1", 4, "ext4", "data");
        let peer = partition("nvme2n1p1", 6, "btrfs", "system");
        let peer_sibling = partition("nvme2n1p2", 10, "ext4", "peer-sibling");
        let alias = partition("nvme1n1p4", 7, "ext4", "alias");
        let mut systemd = partition("nvme1n1p5", 8, "ext4", "systemd");
        systemd["mountpoints"] =
            serde_json::json!(["/run/media/alex/data", "/run/media/alex/systemd"]);
        let mut fstab_mounted = partition("nvme1n1p6", 9, "ext4", "manual");
        fstab_mounted["mountpoints"] = serde_json::json!(["/run/media/alex/manual"]);
        let rows = observed_sidebar(
            serde_json::json!([
                disk("nvme0n1", serde_json::json!([root, sibling])),
                disk("nvme1n1", serde_json::json!([data, esp, alias, systemd, fstab_mounted])),
                disk("nvme2n1", serde_json::json!([peer, peer_sibling])),
            ]),
            b"UUID=system / btrfs defaults 0 0\n/dev/disk/by-id/nvme-system-config /srv/config ext4 defaults 0 0\nUUID=manual /run/media/alex/manual ext4 noauto 0 0\n",
            b"1 0 0:1 / / rw - btrfs /dev/nvme0n1p2 rw\n2 1 259:9 / /run/media/alex/manual rw - ext4 /dev/nvme1n1p6 rw\n",
            10,
        );
        assert_eq!(
            rows.iter()
                .map(|row| row.device().name.as_str())
                .collect::<Vec<_>>(),
            ["nvme1n1p1"]
        );
        assert!(matches!(rows[0].evidence(), DeviceEvidence::Available(_)));
    }

    #[test]
    fn removable_mounts_stay_visible_outside_run_media_without_offering_system_storage() {
        use serde_json::json;
        let mut root = partition("sda1", 1, "ext4", "root");
        root["hotplug"] = json!(true);
        root["mountpoints"] = json!(["/"]);
        let mut sibling = partition("sda2", 2, "ext4", "root-sibling");
        sibling["hotplug"] = json!(true);
        let mut root_disk = disk("sda", json!([root, sibling]));
        root_disk["hotplug"] = json!(true);

        let mut media = partition("sdb1", 3, "vfat", "media-usb");
        media["rm"] = json!(true);
        media["mountpoint"] = json!("/media/u/X");
        media["mountpoints"] = json!(["/media/u/X"]);
        let mut manual = partition("sdc1", 4, "ext4", "manual-usb");
        manual["hotplug"] = json!(true);
        manual["mountpoint"] = json!("/mnt/usb");
        manual["mountpoints"] = json!(["/mnt/usb", "/home/u/usb"]);
        let mut boot = partition("sdd1", 5, "ext4", "boot");
        boot["rm"] = json!(true);
        let mut internal_media = partition("nvme0n1p2", 7, "ext4", "internal-media");
        internal_media["mountpoint"] = json!("/media/u/data");
        internal_media["mountpoints"] = json!(["/media/u/data"]);

        let rows = observed_sidebar(
            json!([
                root_disk,
                disk("sdb", json!([media])),
                disk("sdc", json!([manual])),
                disk("sdd", json!([boot])),
                disk("nvme0n1", json!([
                    partition("nvme0n1p1", 6, "ext4", "internal-manual"),
                    internal_media,
                ])),
            ]),
            b"",
            b"1 0 259:1 / / rw - ext4 /dev/sda1 rw\n2 1 259:3 / /media/u/X rw - vfat /dev/sdb1 rw\n3 1 259:4 / /mnt/usb rw - ext4 /dev/sdc1 rw\n4 1 259:5 / /boot rw - ext4 /dev/sdd1 rw\n5 1 259:6 / /mnt/data rw - ext4 /dev/nvme0n1p1 rw\n6 1 259:7 / /media/u/data rw - ext4 /dev/nvme0n1p2 rw\n",
            10,
        );
        assert_eq!(
            rows.iter()
                .map(|row| row
                    .device()
                    .mount_point
                    .as_deref()
                    .unwrap()
                    .to_str()
                    .unwrap())
                .collect::<Vec<_>>(),
            ["/media/u/X", "/mnt/usb", "/media/u/data"]
        );
    }

    #[test]
    fn noauto_fstab_entries_keep_removable_and_optical_rows_visible() {
        use serde_json::json;
        let mut usb = partition("sda1", 1, "ext4", "usb");
        usb["hotplug"] = json!(true);
        let disc = json!({
            "name": "sr0", "kname": "sr0", "path": "/dev/sr0", "type": "rom",
            "fstype": "iso9660", "mountpoints": [null], "maj:min": "11:0",
        });
        let rows = observed_sidebar(
            json!([disk("sda", json!([usb])), disc]),
            b"UUID=usb /mnt/usb ext4 noauto,nofail,user 0 0\n/dev/sr0 /media/cdrom0 udf,iso9660 user,noauto 0 0\n",
            b"1 0 0:1 / / rw - overlay overlay rw\n",
            10,
        );
        assert_eq!(
            rows.iter()
                .map(|row| row.device().name.as_str())
                .collect::<Vec<_>>(),
            ["sda1", "sr0"]
        );
    }

    #[test]
    fn fstab_root_and_home_stay_hidden_even_on_removable_drives() {
        use serde_json::json;
        let mut root = partition("sda1", 1, "btrfs", "root");
        root["hotplug"] = json!(true);
        let mut root_sibling = partition("sda2", 2, "ext4", "root-sibling");
        root_sibling["hotplug"] = json!(true);
        let mut home = partition("sdb1", 3, "btrfs", "home");
        home["rm"] = json!(true);
        let mut other = partition("sdc1", 4, "ext4", "other");
        other["rm"] = json!(true);
        let rows = observed_sidebar(
            json!([
                disk("sda", json!([root, root_sibling])),
                disk("sdb", json!([home])),
                disk("sdc", json!([other])),
            ]),
            b"UUID=root / btrfs defaults 0 0\nUUID=home /home btrfs defaults 0 0\n",
            b"1 0 0:1 / / rw - btrfs /dev/sda1 rw\n2 1 0:2 / /home rw - btrfs /dev/sdb1 rw\n",
            10,
        );
        assert_eq!(
            rows.iter()
                .map(|row| row.device().name.as_str())
                .collect::<Vec<_>>(),
            ["sdc1"]
        );
    }

    #[test]
    fn internal_noauto_fstab_partition_stays_hidden_before_and_after_mounting() {
        use serde_json::json;
        let mut root = partition("nvme0n1p1", 1, "ext4", "root");
        root["mountpoints"] = json!(["/"]);
        let mut data = partition("nvme1n1p1", 2, "ext4", "data");
        let mut mounts = b"1 0 259:1 / / rw - ext4 /dev/nvme0n1p1 rw\n".to_vec();
        for mounted in [false, true] {
            if mounted {
                data["mountpoint"] = json!("/media/u/data");
                data["mountpoints"] = json!(["/media/u/data"]);
                mounts
                    .extend_from_slice(b"2 1 259:2 / /media/u/data rw - ext4 /dev/nvme1n1p1 rw\n");
            }
            let disks = json!([
                disk("nvme0n1", json!([root])),
                disk("nvme1n1", json!([data])),
            ]);
            let unmanaged = observed_sidebar(disks.clone(), b"", &mounts, 10);
            assert_eq!(unmanaged.len(), 1);
            assert_eq!(unmanaged[0].device().name, "nvme1n1p1");
            let managed = observed_sidebar(
                disks,
                b"UUID=data /media/u/data ext4 noauto 0 0\n",
                &mounts,
                10,
            );
            assert!(
                managed.is_empty(),
                "fstab owns the partition when mounted={mounted}"
            );
        }
    }

    #[test]
    fn internal_luks_data_is_one_locked_row_and_root_luks_is_hidden() {
        use serde_json::json;
        let mut root = partition("nvme0n1p1", 1, "crypto_LUKS", "root-luks");
        root["children"] = json!([{
            "name": "root-crypt", "kname": "dm-0", "type": "crypt", "path": "/dev/dm-0",
            "pkname": "nvme0n1p1", "fstype": "LVM2_member", "mountpoints": [null],
            "children": [{"name": "root-lv", "kname": "dm-1", "pkname": "dm-0", "path": "/dev/dm-1",
                "type": "lvm", "fstype": "ext4", "maj:min": "253:1", "mountpoints": ["/"]}],
        }]);
        let mut data = partition("nvme1n1p1", 2, "crypto_LUKS", "data-luks");
        let inventory = |data: &serde_json::Value| {
            json!([
                disk("nvme0n1", json!([root])),
                disk("nvme1n1", json!([data])),
            ])
        };
        let mounts = b"1 0 253:1 / / rw - ext4 /dev/dm-1 rw\n";
        let locked = observed_sidebar(inventory(&data), b"", mounts, 20);
        assert_eq!(locked.len(), 1);
        assert_eq!(locked[0].device().state_text(), "locked");
        let replaced = observed_sidebar(inventory(&data), b"", mounts, 30);
        assert_eq!(
            revalidate_device(&locked[0], &replaced),
            DeviceRevalidation::Changed
        );
        data["children"] = json!([{"name":"data-crypt", "kname":"dm-2", "path":"/dev/mapper/data-crypt",
            "type":"crypt", "pkname":"nvme1n1p1", "fstype":"ext4", "mountpoints":[null],
            "maj:min":"253:2", "disk-seq":11}]);
        let unlocked = observed_sidebar(inventory(&data), b"", mounts, 20);
        assert_eq!(unlocked.len(), 1);
        assert!(
            matches!(bind_cleartext_after_unlock(&locked[0], &unlocked, "/dev/dm-2"),
            DeviceRevalidation::Same(fresh) if fresh.device().mount_target() == "/dev/mapper/data-crypt")
        );
    }

    use super::*;

    /// Captured from a real machine with a USB stick attached, so the parser
    /// is tested against the shape it will actually meet.
    const REAL_LSBLK: &str = r#"{
   "blockdevices": [
      {"name":"sda","path":"/dev/sda","size":"14.4G","rm":true,"hotplug":true,
       "type":"disk","fstype":null,"label":null,"mountpoint":null,
       "children": [
          {"name":"sda1","path":"/dev/sda1","size":"14.4G","rm":true,"hotplug":true,
           "type":"part","fstype":"vfat","label":"KINGSTON","mountpoint":"/run/media/alex/KINGSTON"}
       ]
      },
      {"name":"nvme0n1","path":"/dev/nvme0n1","size":"476.9G","rm":false,"hotplug":false,
       "type":"disk","fstype":null,"label":null,"mountpoint":null,
       "children": [
          {"name":"nvme0n1p1","path":"/dev/nvme0n1p1","size":"1G","rm":false,"hotplug":false,
           "type":"part","fstype":"vfat","label":"BOOT","mountpoint":"/boot"},
          {"name":"nvme0n1p2","path":"/dev/nvme0n1p2","size":"475.9G","rm":false,"hotplug":false,
           "type":"part","fstype":"ext4","label":null,"mountpoint":"/"}
       ]
      },
      {"name":"sr0","path":"/dev/sr0","size":"1024M","rm":true,"hotplug":false,
       "type":"rom","fstype":null,"label":null,"mountpoint":null},
      {"name":"zram0","path":"/dev/zram0","size":"2.8G","rm":false,"hotplug":false,
       "type":"disk","fstype":"swap","label":null,"mountpoint":"[SWAP]"}
   ]
}"#;

    fn parsed() -> Vec<RawBlock> {
        parse_lsblk(REAL_LSBLK)
    }

    #[test]
    fn nested_partitions_are_found() {
        let all = parsed();
        assert!(
            all.iter().any(|b| b.name == "sda1"),
            "a partition nested under its disk must still be seen"
        );
    }

    #[test]
    fn the_usb_partition_is_offered() {
        let all = parsed();
        let sda1 = all.iter().find(|b| b.name == "sda1").unwrap();
        assert!(is_offerable(sda1));
        let d = to_device(sda1);
        assert_eq!(d.display(), "KINGSTON");
        assert_eq!(d.state_text(), "connected");
        assert!(d.is_mounted());
    }

    #[test]
    fn the_system_disk_is_never_offered() {
        // The single most important exclusion: offering "eject" on the root
        // filesystem is how somebody unmounts their own machine.
        let all = parsed();
        for name in ["nvme0n1", "nvme0n1p1", "nvme0n1p2"] {
            let b = all.iter().find(|b| b.name == name).unwrap();
            assert!(!is_offerable(b), "{name} must not be offered as a device");
        }
    }

    #[test]
    fn swap_and_zram_are_not_places() {
        let all = parsed();
        let z = all.iter().find(|b| b.name == "zram0").unwrap();
        assert!(!is_offerable(z));
    }

    #[test]
    fn an_empty_optical_drive_is_listed_and_described() {
        let all = parsed();
        let sr0 = all.iter().find(|b| b.name == "sr0").unwrap();
        assert!(is_offerable(sr0), "an empty drive is a fact worth showing");
        let d = to_device(sr0);
        assert_eq!(d.kind, DeviceKind::Disc);
        assert!(d.is_empty_drive());
        assert_eq!(d.state_text(), "nothing in the drive");
        assert_eq!(d.display(), "Disc");
    }

    #[test]
    fn a_stick_with_no_filesystem_is_not_called_empty() {
        // A removable disk the kernel sees but whose filesystem it cannot
        // name (blank, or wiped) has something in the drive; saying
        // "nothing in the drive" is false. Found with a real hot-plugged
        // SCSI disk in the VM.
        let json = r#"{"blockdevices":[
            {"name":"sda","path":"/dev/sda","size":"64M","rm":true,
             "hotplug":false,"type":"disk","fstype":null,"label":null,
             "mountpoint":null}]}"#;
        let b = &parse_lsblk(json)[0];
        assert!(is_offerable(b));
        let d = to_device(b);
        assert!(!d.can_mount(), "nothing to mount");
        assert_eq!(d.state_text(), "no readable filesystem");
    }

    #[test]
    fn a_loop_device_is_not_a_device() {
        // An image file mounted through a loop device is a file, not
        // something the user can eject.
        let json = r#"{"blockdevices":[
            {"name":"loop0","path":"/dev/loop0","size":"32M","rm":false,
             "hotplug":false,"type":"loop","fstype":null,"label":null,
             "mountpoint":null}]}"#;
        let all = parse_lsblk(json);
        assert_eq!(all.len(), 1);
        assert!(!is_offerable(&all[0]));
    }

    #[test]
    fn device_mapper_internals_are_hidden() {
        let json = r#"{"blockdevices":[
            {"name":"dm-0","path":"/dev/dm-0","size":"100G","rm":false,
             "hotplug":false,"type":"lvm","fstype":"ext4","label":null,
             "mountpoint":"/home"}]}"#;
        let all = parse_lsblk(json);
        assert!(!is_offerable(&all[0]));
    }

    #[test]
    fn an_unlabelled_stick_still_has_a_readable_name() {
        let json = r#"{"blockdevices":[
            {"name":"sdb1","path":"/dev/sdb1","size":"7.5G","rm":true,
             "hotplug":true,"type":"part","fstype":"vfat","label":null,
             "mountpoint":null}]}"#;
        let d = to_device(&parse_lsblk(json)[0]);
        assert_eq!(d.display(), "7.5G drive");
        assert!(!d.display().contains("/dev/"), "never show a bare node");
        assert_eq!(d.state_text(), "not connected");
    }

    #[test]
    fn nulls_are_absences_not_the_string_null() {
        let json = r#"{"blockdevices":[
            {"name":"sdc1","path":"/dev/sdc1","size":"1G","rm":true,
             "hotplug":true,"type":"part","fstype":null,"label":null,
             "mountpoint":null}]}"#;
        let b = &parse_lsblk(json)[0];
        assert_eq!(b.fstype, None);
        assert_eq!(b.label, None);
        assert_eq!(b.mount_point, None);
    }

    #[test]
    fn no_shell_is_involved_in_mounting() {
        // A device node is passed as its own argument, so a name containing
        // shell metacharacters cannot become a command.
        let args = mount_args("/dev/sdb1; rm -rf ~");
        assert!(args.contains(&"/dev/sdb1; rm -rf ~".to_string()));
        assert!(args.iter().any(|a| a == "--no-user-interaction"));
        // And nothing is ever joined into one string.
        assert_eq!(args.len(), 4);
    }

    #[test]
    fn unmount_is_the_mirror_of_mount() {
        assert_eq!(mount_args("/dev/x")[0], "mount");
        assert_eq!(unmount_args("/dev/x")[0], "unmount");
        assert_eq!(mount_args("/dev/x")[2], unmount_args("/dev/x")[2]);
    }

    #[test]
    fn errors_explain_themselves() {
        assert!(DeviceError::NoUdisks.message().contains("udisks2"));
        let busy = DeviceError::Busy("A copy to KINGSTON".into()).message();
        assert!(busy.contains("KINGSTON"));
        assert!(busy.contains("interrupt"));
    }

    #[test]
    fn listing_devices_never_panics_on_this_machine() {
        // Whatever this machine has, enumeration must be safe and bounded.
        let found = list_devices();
        for d in &found {
            assert!(!d.display().is_empty());
            assert!(!d.state_text().is_empty());
        }
    }

    /// Captured in the VM: a USB drive formatted as LUKS, unlocked by
    /// udisksctl. The volume is a child of type "crypt".
    const LUKS_UNLOCKED: &str = r#"{"blockdevices":[{"name":"sda","path":"/dev/sda","pkname":null,"size":"64M","rm":true,"hotplug":false,"type":"disk","fstype":"crypto_LUKS","label":"SECRETS","mountpoint":null,"children":[{"name":"SECRETS","path":"/dev/mapper/SECRETS","pkname":"sda","size":"48M","rm":false,"hotplug":false,"type":"crypt","fstype":"ext4","label":"inner","mountpoint":"/run/media/alex/inner"}]}]}"#;
    const LUKS_LOCKED: &str = r#"{"blockdevices":[{"name":"sda","path":"/dev/sda","pkname":null,"size":"64M","rm":true,"hotplug":false,"type":"disk","fstype":"crypto_LUKS","label":"SECRETS","mountpoint":null}]}"#;

    #[test]
    fn a_locked_drive_is_one_row_that_says_locked() {
        let devs = offerable_devices(&parse_lsblk(LUKS_LOCKED));
        assert_eq!(devs.len(), 1);
        let d = &devs[0];
        assert!(d.encrypted && d.is_locked());
        assert_eq!(d.state_text(), "locked");
        assert_eq!(d.display(), "SECRETS");
        // Something to do with it: it is not an empty drive.
        assert!(!d.is_empty_drive() && d.can_mount());
        assert_eq!(sidebar_devices(devs).len(), 1);
    }

    #[test]
    fn an_unlocked_drive_is_still_one_row_and_mounts_its_volume() {
        let devs = offerable_devices(&parse_lsblk(LUKS_UNLOCKED));
        // The crypt volume is never a second row.
        assert_eq!(devs.len(), 1, "{devs:?}");
        let d = &devs[0];
        assert!(!d.is_locked());
        assert_eq!(d.cleartext.as_deref(), Some("/dev/mapper/SECRETS"));
        assert_eq!(d.mount_target(), "/dev/mapper/SECRETS");
        assert_eq!(
            d.mount_point.as_deref(),
            Some(std::path::Path::new("/run/media/alex/inner"))
        );
        assert_eq!(d.state_text(), "connected");
        // Unlocked but not mounted says so.
        let mut u = d.clone();
        u.mount_point = None;
        assert_eq!(u.state_text(), "unlocked");
    }

    #[test]
    fn a_plain_drive_mounts_itself() {
        let devs = offerable_devices(&parse_lsblk(REAL_LSBLK));
        let usb = devs.iter().find(|d| d.name == "sda1").unwrap();
        assert!(!usb.encrypted && !usb.is_locked());
        assert_eq!(usb.mount_target(), "/dev/sda1");
    }

    #[test]
    fn the_passphrase_is_never_an_argument() {
        let a = unlock_args("/dev/sda");
        assert_eq!(a[0], "unlock");
        assert!(a.iter().any(|x| x == "--no-user-interaction"));
        // The key comes from stdin; nothing else in argv could carry it.
        let i = a.iter().position(|x| x == "--key-file").unwrap();
        assert_eq!(a[i + 1], "/dev/stdin");
        assert_eq!(a.len(), 6);
        assert_eq!(lock_args("/dev/sda")[0], "lock");
        assert_eq!(lock_args("/dev/sda")[2], "/dev/sda");
    }

    #[test]
    fn unlock_failures_are_in_plain_words() {
        // Real udisksctl stderr from the VM.
        let wrong = "Error unlocking /dev/sda: GDBus.Error:org.freedesktop.UDisks2.Error.Failed: Error unlocking /dev/sda: Failed to activate device: Incorrect passphrase.";
        assert!(unlock_failure(wrong).contains("did not unlock"));
        let noauth = "** (udisksctl unlock:1): WARNING **: Error opening current controlling terminal /dev/tty\nError unlocking /dev/sda: GDBus.Error:org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain: Not authorized to perform operation";
        assert!(unlock_failure(noauth).contains("not allowed"));
        assert!(unlock_failure("").contains("did not say"));
        assert_eq!(
            unlocked_as("Unlocked /dev/sda as /dev/dm-0.\n").as_deref(),
            Some("/dev/dm-0")
        );
        assert_eq!(unlocked_as("something else"), None);
    }

    #[test]
    fn mount_failures_are_in_plain_words() {
        // Real stderr from the VM: an unlocked LUKS drive with nothing inside.
        let raw = "Error mounting /dev/dm-0: GDBus.Error:org.freedesktop.UDisks2.Error.Failed: Object /org/freedesktop/UDisks2/block_devices/dm_2d0 is not a mountable filesystem.";
        let m = mount_failure(raw);
        assert!(m.contains("no filesystem") && !m.contains("GDBus"), "{m}");
        assert!(mount_failure("").contains("did not say"));
    }

    #[test]
    fn a_drive_with_nothing_to_open_gets_no_sidebar_row() {
        let mk = |name: &str, fstype: Option<&str>, mp: Option<&str>, kind| Device {
            name: name.into(),
            path: format!("/dev/{name}"),
            kind,
            label: None,
            size: "8G".into(),
            fstype: fstype.map(str::to_string),
            mount_point: mp.map(PathBuf::from),
            encrypted: false,
            cleartext: None,
        };
        let shown = sidebar_devices(vec![
            mk("sr0", None, None, DeviceKind::Disc),
            mk("sdb", None, None, DeviceKind::Removable),
            mk("sdc1", Some("vfat"), None, DeviceKind::Removable),
            mk(
                "sdd1",
                Some("exfat"),
                Some("/run/media/u/X"),
                DeviceKind::Removable,
            ),
        ]);
        let names: Vec<&str> = shown.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["sdc1", "sdd1"]);
    }
}
