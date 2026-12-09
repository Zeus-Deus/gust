//! Who owns a staging file.
//!
//! A staging filename is not an ownership record. The sweep that cleans up
//! crash debris used to decide by NAME SHAPE plus "is that PID alive?", which
//! deletes a user's file called `.gust-staging-999999-report.txt` the moment
//! no process 999999 exists. PIDs are also recycled, and a remote filesystem's
//! PIDs mean nothing locally.
//!
//! Ownership is reserved before creating the stage. The private claim store
//! survives reboot, and recovery verifies the recorded object before removing
//! a stage.

use crate::fs_identity::FilesystemIdentity;
use rustix::fd::BorrowedFd;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn encode_path(path: &Path) -> String {
    gust_core::hash::hex(path.as_os_str().as_encoded_bytes())
}

fn decode_path(hex: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let bytes = hex.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let decoded: Option<Vec<u8>> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let pair = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(pair, 16).ok()
        })
        .collect();
    Some(std::ffi::OsString::from_vec(decoded?).into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecoveryIdentity {
    filesystem: FilesystemIdentity,
    birth: Option<(i64, u32)>,
    size: u64,
    complete_size: Option<u64>,
}

impl RecoveryIdentity {
    fn read(fd: BorrowedFd<'_>, st: &rustix::fs::Stat, complete_size: Option<u64>) -> Option<Self> {
        Some(Self {
            filesystem: FilesystemIdentity::read(fd).ok()??,
            birth: stage_birth(fd),
            size: u64::try_from(st.st_size).ok()?,
            complete_size,
        })
    }

    fn matches(self, fd: BorrowedFd<'_>, st: &rustix::fs::Stat) -> bool {
        let size = u64::try_from(st.st_size).ok();
        (size == Some(self.size)
            || self
                .complete_size
                .is_some_and(|expected| size == Some(expected)))
            && self
                .birth
                .is_some_and(|birth| stage_birth(fd) == Some(birth))
            && FilesystemIdentity::read(fd).ok().flatten() == Some(self.filesystem)
    }
}

fn stage_birth(fd: BorrowedFd<'_>) -> Option<(i64, u32)> {
    use rustix::fs::{statx, AtFlags, StatxFlags};
    let st = statx(
        fd,
        "",
        AtFlags::EMPTY_PATH | AtFlags::STATX_DONT_SYNC,
        StatxFlags::BTIME,
    )
    .ok()?;
    (st.stx_mask & StatxFlags::BTIME.bits() != 0)
        .then_some((st.stx_btime.tv_sec, st.stx_btime.tv_nsec))
}

/// One staging file this process created and has not yet committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagingClaim {
    /// Absolute path of the staging file.
    pub path: PathBuf,
    /// Device and inode of the staging file as we created it.
    pub dev: u64,
    pub ino: u64,
    /// The boot this claim belongs to. A claim from an earlier boot can never
    /// match a live PID, and its files are genuinely abandoned.
    pub boot_id: String,
    pub pid: u32,
    /// The claim file this was read from, so a sweep that removes the
    /// staging file can drop the record with it.
    pub claim_file: PathBuf,
    /// Staging file's mtime when the claim was confirmed.
    pub since: i64,
    /// Created on a network filesystem, where inode numbers are per mount.
    pub net: bool,
    /// Bytes written before alias cleanup failed; diagnostic, not ownership proof.
    pub written: u64,
    recovery: Option<RecoveryIdentity>,
}

/// Where claims live: private, per-user, and outside any directory Gust
/// browses, so a claim file can never itself be mistaken for user data.
pub fn claims_dir() -> PathBuf {
    // Tests run in parallel threads and several point XDG_STATE_HOME at a
    // folder they later delete; each test thread gets its own store instead.
    #[cfg(test)]
    {
        if let Some(d) = fault::DIR.with(|d| d.borrow().clone()) {
            return d.join("gust/staging-claims");
        }
        return std::env::temp_dir().join(format!("gust-test-claims-{}", std::process::id()));
    }
    #[allow(unreachable_code)]
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("gust/staging-claims")
}

/// This boot's identifier. Ties a claim to a kernel lifetime so a recycled PID
/// from a later boot cannot inherit an old claim's authority.
pub fn boot_id() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown-boot".to_string())
}

fn claim_file_for(dir: &Path, path: &Path) -> PathBuf {
    // Hash the path so the claim filename cannot collide or leak a long name.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in path.as_os_str().as_encoded_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    dir.join(format!("{}-{h:016x}.claim", std::process::id()))
}

fn open_claims() -> std::io::Result<(PathBuf, fs::File)> {
    use std::os::unix::fs::PermissionsExt;
    let dir = claims_dir();
    fs::create_dir_all(&dir)?;
    let fd = fs::File::open(&dir)?;
    let _ = fd.set_permissions(fs::Permissions::from_mode(0o700));
    Ok((dir, fd))
}

/// Record ownership of a staging file BEFORE creating it.
pub fn claim(path: &Path) -> std::io::Result<PathBuf> {
    let (dir, fd) = open_claims()?;
    let claim = write_initial(path, &dir, boot_id(), true)?;
    fd.sync_all()?;
    Ok(claim)
}

fn write_initial(path: &Path, dir: &Path, boot: String, sync: bool) -> std::io::Result<PathBuf> {
    #[cfg(test)]
    if fault::CLAIM.with(|c| c.get()) {
        return Err(std::io::Error::from_raw_os_error(28));
    }
    let cf = claim_file_for(dir, path);
    let c = StagingClaim {
        path: path.to_path_buf(),
        dev: 0,
        ino: 0,
        boot_id: boot,
        pid: std::process::id(),
        claim_file: cf.clone(),
        since: 0,
        net: true,
        written: 0,
        recovery: None,
    };
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&cf)?;
    let result = write_record(&mut f, &c).and_then(|()| if sync { f.sync_all() } else { Ok(()) });
    if result.is_err() {
        let _ = fs::remove_file(&cf);
    }
    result.map(|()| cf)
}

pub(crate) struct ClaimUpdate {
    claim: PathBuf,
    temporary: Option<PathBuf>,
    before: fs::Metadata,
}

impl ClaimUpdate {
    fn prepare(c: &StagingClaim, sync: bool) -> std::io::Result<Self> {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        // A separate synced record keeps the previous complete record on failure.
        let mut previous = fs::OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(&c.claim_file)?;
        let before = previous.metadata()?;
        let mut old = String::new();
        previous.read_to_string(&mut old)?;
        let prior = decode_claim(&old, c.claim_file.clone());
        if !before.is_file()
            || !prior.is_some_and(|p| p.path == c.path && p.pid == c.pid && p.boot_id == c.boot_id)
        {
            return Err(std::io::Error::other(
                "staging claim changed; record retained",
            ));
        }

        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temporary = c
            .claim_file
            .with_extension(format!("{}-{sequence}.tmp", std::process::id()));
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temporary)?;
        let update = Self {
            claim: c.claim_file.clone(),
            temporary: Some(temporary),
            before,
        };
        write_record(&mut f, c)?;
        if sync {
            f.sync_all()?;
        }
        Ok(update)
    }

    pub(crate) fn publish(mut self) -> std::io::Result<()> {
        #[cfg(test)]
        if fault::UPDATE.with(|v| v.get()) {
            return Err(std::io::Error::other("interrupted claim update"));
        }
        use std::os::unix::fs::MetadataExt;
        let current = fs::symlink_metadata(&self.claim)?;
        if !current.is_file()
            || self.before.dev() != current.dev()
            || self.before.ino() != current.ino()
            || self.before.mtime() != current.mtime()
            || self.before.mtime_nsec() != current.mtime_nsec()
            || self.before.len() != current.len()
        {
            return Err(std::io::Error::other(
                "staging claim changed; record retained",
            ));
        }
        fs::rename(self.temporary.as_ref().unwrap(), &self.claim)?;
        self.temporary = None;
        #[cfg(test)]
        if fault::UPDATE_AFTER.with(|v| v.get()) {
            return Err(std::io::Error::other("interrupted after claim update"));
        }
        Ok(())
    }
}

impl Drop for ClaimUpdate {
    fn drop(&mut self) {
        if let Some(temporary) = &self.temporary {
            let _ = fs::remove_file(temporary);
        }
    }
}

fn write_claim(c: &StagingClaim) -> std::io::Result<()> {
    ClaimUpdate::prepare(c, true)?.publish()?;
    fs::File::open(c.claim_file.parent().unwrap())?.sync_all()
}

/// All record writes use the same held directory that the batch syncs.
pub(crate) struct ClaimBatch {
    dir: fs::File,
    path: PathBuf,
    anchored: PathBuf,
    boot: String,
}

impl ClaimBatch {
    pub(crate) fn open() -> std::io::Result<Self> {
        use std::os::fd::AsRawFd;
        let (path, dir) = open_claims()?;
        let anchored = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
        Ok(Self {
            dir,
            path,
            anchored,
            boot: boot_id(),
        })
    }

    pub(crate) fn claim(&self, stage: &Path) -> std::io::Result<PathBuf> {
        let anchored = write_initial(stage, &self.anchored, self.boot.clone(), false)?;
        Ok(self.path.join(anchored.file_name().unwrap()))
    }

    pub(crate) fn is_local(&self) -> bool {
        crate::source_read::local_filesystem(crate::anchor::fstype_for_fd(&self.dir).as_deref())
    }

    pub(crate) fn prepare_confirmation(
        &self,
        claim: &Path,
        stage: &Path,
        fd: BorrowedFd<'_>,
        st: &rustix::fs::Stat,
        complete_size: u64,
    ) -> std::io::Result<ClaimUpdate> {
        check_confirmation_fault()?;
        ClaimUpdate::prepare(
            &StagingClaim {
                path: stage.to_path_buf(),
                dev: st.st_dev,
                ino: st.st_ino,
                boot_id: self.boot.clone(),
                pid: std::process::id(),
                claim_file: self.anchored.join(claim.file_name().unwrap()),
                since: st.st_mtime,
                net: false,
                written: 0,
                recovery: RecoveryIdentity::read(fd, st, Some(complete_size)),
            },
            false,
        )
    }

    pub(crate) fn sync_records(&self) -> std::io::Result<()> {
        #[cfg(test)]
        fault::batch_barrier()?;
        rustix::fs::syncfs(&self.dir)?;
        Ok(())
    }

    pub(crate) fn sync_names(&self) -> std::io::Result<()> {
        #[cfg(test)]
        fault::batch_barrier()?;
        self.dir.sync_all()
    }
}

fn write_record(f: &mut fs::File, c: &StagingClaim) -> std::io::Result<()> {
    let version = if c.recovery.is_some() { 3 } else { 2 };
    writeln!(
        f,
        "version={version}\npath_hex={}\nboot={}\npid={}\ndev={}\nino={}\nsince={}\nnet={}\nwritten={}",
        encode_path(&c.path),
        c.boot_id,
        c.pid,
        c.dev,
        c.ino,
        c.since,
        u8::from(c.net),
        c.written
    )?;
    if let Some(recovery) = c.recovery {
        writeln!(f, "recovery={}", serde_json::to_string(&recovery)?)?;
    }
    Ok(())
}

/// Complete a claim with the identity of the file actually created.
pub fn confirm(claim_path: &Path, staged: &Path) -> std::io::Result<()> {
    let (dir, name) = crate::anchor::resolve_parent(staged)?;
    confirm_at(claim_path, staged, &dir, &name)
}

pub(crate) fn confirm_at(
    claim_path: &Path,
    staged: &Path,
    dir: &crate::anchor::DirHandle,
    name: &std::ffi::OsStr,
) -> std::io::Result<()> {
    let fd = rustix::fs::openat(
        dir.as_fd(),
        name,
        rustix::fs::OFlags::PATH | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )?;
    confirm_file(claim_path, staged, &fd, None)
}

pub(crate) fn confirm_file(
    claim_path: &Path,
    staged: &Path,
    fd: impl rustix::fd::AsFd,
    complete_size: Option<u64>,
) -> std::io::Result<()> {
    check_confirmation_fault()?;
    let st = rustix::fs::fstat(&fd)?;
    let kind = crate::anchor::fstype_for_fd(&fd);
    let net = kind.as_deref().is_none_or(gust_core::stall::can_stall);
    let recovery = crate::source_read::local_filesystem(kind.as_deref())
        .then(|| RecoveryIdentity::read(fd.as_fd(), &st, complete_size))
        .flatten();
    write_claim(&StagingClaim {
        path: staged.to_path_buf(),
        dev: st.st_dev,
        ino: st.st_ino,
        boot_id: boot_id(),
        pid: std::process::id(),
        claim_file: claim_path.to_path_buf(),
        since: st.st_mtime,
        net,
        written: 0,
        recovery,
    })
}

fn check_confirmation_fault() -> std::io::Result<()> {
    #[cfg(test)]
    if fault::CONFIRM.with(|c| c.get()) {
        return Err(std::io::Error::from_raw_os_error(28));
    }
    Ok(())
}

/// Keep the amount written as diagnostic evidence, never as ownership proof.
pub fn mark_unremoved(claim_path: &Path, written: u64) {
    let Ok(text) = fs::read_to_string(claim_path) else {
        return;
    };
    let Some(mut c) = decode_claim(&text, claim_path.to_path_buf()) else {
        return;
    };
    c.written = written;
    let _ = write_claim(&c);
}

/// Is `md` the object a recovery sweep can prove this claim owns?
/// Network inode numbers can change or be reused after reconnection. Neither
/// a matching synthetic inode nor path/size/time proves remote ownership.
/// Retain these claims and their debris rather than deleting a replacement.
pub fn describes(c: &StagingClaim, md: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    !c.net && c.dev != 0 && c.ino != 0 && md.dev() == c.dev && md.ino() == c.ino
}

impl StagingClaim {
    pub(crate) fn previous_boot(&self, boot: &str) -> bool {
        self.boot_id != boot && self.boot_id != "unknown-boot" && boot != "unknown-boot"
    }

    pub(crate) fn owns_stage(&self, boot: &str, fd: BorrowedFd<'_>, st: &rustix::fs::Stat) -> bool {
        if self.net || self.dev == 0 || self.ino == 0 || self.ino != st.st_ino {
            return false;
        }
        if self.boot_id == boot && boot != "unknown-boot" {
            return self.dev == st.st_dev;
        }
        self.previous_boot(boot) && self.recovery.is_some_and(|id| id.matches(fd, st))
    }

    pub(crate) fn missing_on(
        &self,
        boot: &str,
        dir: &crate::anchor::DirHandle,
        store: Option<FilesystemIdentity>,
    ) -> bool {
        let initial = self.dev == 0 && self.ino == 0 && self.net;
        let confirmed = self.dev != 0 && self.ino != 0 && !self.net;
        if self.boot_id == boot && boot != "unknown-boot" {
            return confirmed && dir.stat_self().is_ok_and(|st| st.st_dev == self.dev);
        }
        if !self.previous_boot(boot) || !(initial || confirmed) {
            return false;
        }
        // Older local records can be forgotten when absent on the state
        // volume. Another mounted volume may just cover an offline place.
        let expected = self.recovery.map(|id| id.filesystem).or(store);
        expected.is_some() && FilesystemIdentity::read(dir.as_fd()).ok().flatten() == expected
    }
}

/// Drop a claim once the staging file has been committed or removed.
pub fn release(claim_path: &Path) {
    let _ = fs::remove_file(claim_path);
}

/// Decode only complete supported records. Legacy or uncertain records stay
/// on disk, but confer no deletion authority. No field is defaulted, repeated,
/// or silently ignored; a torn write cannot turn into a different claim.
fn decode_claim(text: &str, claim_file: PathBuf) -> Option<StagingClaim> {
    const KEYS: [&str; 9] = [
        "version", "path_hex", "boot", "pid", "dev", "ino", "since", "net", "written",
    ];
    if !text.ends_with('\n') {
        return None;
    }
    let mut fields = std::collections::BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        if (!KEYS.contains(&key) && key != "recovery") || fields.insert(key, value).is_some() {
            return None;
        }
    }
    if !KEYS.iter().all(|key| fields.contains_key(key)) {
        return None;
    }
    let recovery = match (fields["version"], fields.get("recovery")) {
        ("2", None) => None,
        ("3", Some(encoded)) => {
            let identity: RecoveryIdentity = serde_json::from_str(encoded).ok()?;
            if serde_json::to_string(&identity).ok()?.as_str() != *encoded {
                return None;
            }
            Some(identity)
        }
        _ => return None,
    };
    let path = decode_path(fields["path_hex"])?;
    if !path.is_absolute()
        || encode_path(&path) != fields["path_hex"]
        || path.as_os_str().as_encoded_bytes().contains(&0)
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    let net = match fields["net"] {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let pid = fields["pid"].parse().ok()?;
    if pid == 0 || fields["boot"].is_empty() {
        return None;
    }
    Some(StagingClaim {
        path,
        dev: fields["dev"].parse().ok()?,
        ino: fields["ino"].parse().ok()?,
        boot_id: fields["boot"].to_owned(),
        pid,
        claim_file,
        since: fields["since"].parse().ok()?,
        net,
        written: fields["written"].parse().ok()?,
        recovery,
    })
}

/// Read validated claims only; uncertain records are retained without action.
pub fn load_all() -> Vec<StagingClaim> {
    use std::io::Read;
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(claims_dir()) else {
        return out;
    };
    for e in rd.flatten() {
        if e.path().extension().and_then(|s| s.to_str()) != Some("claim") {
            continue;
        }
        let Ok(fd) = rustix::fs::open(
            e.path(),
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        ) else {
            continue;
        };
        let mut file = fs::File::from(fd);
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_err() {
            continue;
        }
        if let Some(c) = decode_claim(&text, e.path()) {
            out.push(c);
        }
    }
    out
}

fn claim_update_pid(name: &std::ffi::OsStr) -> Option<rustix::process::Pid> {
    let (stem, update) = name.to_str()?.strip_suffix(".tmp")?.split_once('.')?;
    let (owner, hash) = stem.split_once('-')?;
    let (pid, sequence) = update.split_once('-')?;
    if owner != pid
        || hash.len() != 16
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        || sequence.parse::<u64>().is_err()
    {
        return None;
    }
    let pid: i32 = pid.parse().ok()?;
    (pid > 0)
        .then(|| rustix::process::Pid::from_raw(pid))
        .flatten()
}

/// Updates are unpublished scratch files. The corresponding .claim remains
/// the recovery record, even when the update was still being written.
pub(crate) fn prune_claim_updates(boot: &str) -> usize {
    use rustix::fs::{FlockOperation, Mode, OFlags};
    use std::os::unix::fs::MetadataExt;

    let Ok(entries) = fs::read_dir(claims_dir()) else {
        return 0;
    };
    let mut pruned = 0;
    for entry in entries.flatten() {
        let Some(pid) = claim_update_pid(&entry.file_name()) else {
            continue;
        };
        let path = entry.path();
        let Ok(fd) = rustix::fs::open(
            &path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        ) else {
            continue;
        };
        let file = fs::File::from(fd);
        let Ok(before) = file.metadata() else {
            continue;
        };
        if !before.is_file() {
            continue;
        }
        let dead = rustix::process::test_kill_process(pid) == Err(rustix::io::Errno::SRCH);
        let previous_boot = !dead
            && crate::anchor::read_bounded(&file, 64 * 1024)
                .and_then(|bytes| decode_claim(std::str::from_utf8(&bytes).ok()?, path.clone()))
                .is_some_and(|c| c.pid == pid.as_raw_pid() as u32 && c.previous_boot(boot));
        if !dead && !previous_boot {
            continue;
        }
        // Serialize concurrent startup prunes of this inode. Once another
        // sweep has removed it, the same name could belong to a live writer.
        if rustix::fs::flock(&file, FlockOperation::NonBlockingLockExclusive).is_ok()
            && fs::symlink_metadata(&path).is_ok_and(|now| {
                now.is_file() && now.dev() == before.dev() && now.ino() == before.ino()
            })
            && fs::remove_file(&path).is_ok()
        {
            pruned += 1;
        }
    }
    pruned
}

/// Staging files this process is writing right now. A claim owned by this
/// process whose path is NOT here belongs to a copy that already failed —
/// typically one whose cleanup could not reach a remote that had gone —
/// and is debris even though its owner (us) is alive.
static ACTIVE: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
    std::sync::LazyLock::new(Default::default);

/// Mark a staging path as being written by this process.
pub fn begin(path: &Path) {
    if let Ok(mut a) = ACTIVE.lock() {
        a.insert(path.to_path_buf());
    }
}

/// The copy writing `path` has finished, one way or another.
pub fn end(path: &Path) {
    if let Ok(mut a) = ACTIVE.lock() {
        a.remove(path);
    }
}

/// May a sweep remove this claim's file? Never while any process —
/// including this one — is still writing it.
pub fn is_abandoned(c: &StagingClaim) -> bool {
    if c.boot_id == boot_id() && c.pid == std::process::id() {
        return !ACTIVE.lock().map(|a| a.contains(&c.path)).unwrap_or(true);
    }
    !owner_is_live(c)
}

/// Is this claim's owning process still running in this same boot?
pub fn owner_is_live(c: &StagingClaim) -> bool {
    if c.boot_id != boot_id() {
        // A different kernel lifetime: that PID cannot be the same process.
        return false;
    }
    if c.pid == 0 {
        return true; // unknown: conservative, never reclaim
    }
    Path::new(&format!("/proc/{}", c.pid)).exists()
}

/// Per-thread failure injection, so a test can make the claim store fail
/// without pointing the process-wide XDG_STATE_HOME at something broken
/// under every other test running in parallel.
#[cfg(test)]
pub(crate) mod fault {
    use std::cell::Cell;
    thread_local! {
        pub(crate) static CLAIM: Cell<bool> = const { Cell::new(false) };
        pub(crate) static CONFIRM: Cell<bool> = const { Cell::new(false) };
        pub(crate) static UPDATE: Cell<bool> = const { Cell::new(false) };
        pub(crate) static UPDATE_AFTER: Cell<bool> = const { Cell::new(false) };
        pub(crate) static BATCH_BARRIERS: Cell<usize> = const { Cell::new(0) };
        pub(crate) static FAIL_BATCH_BARRIER: Cell<Option<usize>> = const { Cell::new(None) };
        pub(crate) static DIR: std::cell::RefCell<Option<std::path::PathBuf>> =
            const { std::cell::RefCell::new(None) };
    }

    pub(super) fn batch_barrier() -> std::io::Result<()> {
        let count = BATCH_BARRIERS.with(|n| {
            n.set(n.get() + 1);
            n.get()
        });
        if FAIL_BATCH_BARRIER.with(|n| n.get()) == Some(count) {
            return Err(std::io::Error::other("claim batch flush failed"));
        }
        Ok(())
    }

    /// This test thread's claim store lives under `state` (as
    /// XDG_STATE_HOME would put it).
    pub(crate) fn state_home(state: &std::path::Path) {
        DIR.with(|d| *d.borrow_mut() = Some(state.to_path_buf()));
    }

    pub(crate) fn rewrite_claim(
        path: &std::path::Path,
        edit: impl FnOnce(&mut super::StagingClaim),
    ) {
        let text = std::fs::read_to_string(path).unwrap();
        let mut claim = super::decode_claim(&text, path.to_path_buf()).unwrap();
        edit(&mut claim);
        let mut f = std::fs::File::create(path).unwrap();
        super::write_record(&mut f, &claim).unwrap();
        f.sync_all().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isolated(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "gust-claims-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fault::state_home(&d);
        d
    }

    #[test]
    fn a_claim_records_the_exact_object_it_owns() {
        let _g = crate::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let d = isolated("exact");
        let staged = d.join(".gust-staging-1-x");
        let cf = claim(&staged).unwrap();
        fs::write(&staged, b"partial").unwrap();
        confirm(&cf, &staged).unwrap();

        let all = load_all();
        let mine: Vec<_> = all.iter().filter(|c| c.path == staged).collect();
        assert_eq!(mine.len(), 1, "exactly one claim for the staged file");
        assert!(mine[0].dev != 0 && mine[0].ino != 0, "identity recorded");
        assert_eq!(mine[0].boot_id, boot_id());
        release(&cf);
        assert!(
            !load_all().iter().any(|c| c.path == staged),
            "released claim is gone"
        );
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_claim_from_another_boot_is_never_treated_as_live() {
        let _g = crate::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let d = isolated("boot");
        let c = StagingClaim {
            path: d.join("x"),
            dev: 1,
            ino: 2,
            boot_id: "a-different-boot-entirely".into(),
            pid: std::process::id(),
            claim_file: PathBuf::new(),
            since: 0,
            net: false,
            written: 0,
            recovery: None,
        };
        assert!(
            !owner_is_live(&c),
            "a live PID from another boot must not confer ownership"
        );
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn our_own_live_process_is_recognised_as_the_owner() {
        let _g = crate::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let d = isolated("live");
        let c = StagingClaim {
            path: d.join("x"),
            dev: 1,
            ino: 2,
            boot_id: boot_id(),
            pid: std::process::id(),
            claim_file: PathBuf::new(),
            since: 0,
            net: false,
            written: 0,
            recovery: None,
        };
        assert!(owner_is_live(&c));
        fs::remove_dir_all(&d).ok();
    }
}

#[cfg(test)]
mod previous_boot_tests {
    use super::*;
    use crate::engine::{prune_dead_claims, sweep_stale_staging};

    const EARLIER_BOOT: &str = "550fbfa5-9a5c-4c30-a573-25695e70e7c2";

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "gust-prior-boot-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn earlier(root: &Path) -> (PathBuf, PathBuf) {
        fault::state_home(&root.join("state"));
        let stage = root.join("destination/.gust-staging-5301-576");
        fs::create_dir(stage.parent().unwrap()).unwrap();
        let cf = claim(&stage).unwrap();
        let payload = b"complete";
        let mut file = fs::File::create(&stage).unwrap();
        confirm_file(&cf, &stage, &file, Some(payload.len() as u64)).unwrap();
        file.write_all(payload).unwrap();
        fault::rewrite_claim(&cf, |claim| {
            claim.boot_id = EARLIER_BOOT.into();
            claim.dev ^= 1 << 20;
        });
        (stage, cf)
    }

    #[test]
    fn previous_boot_v2_claims_are_pruned_when_the_destination_was_removed() {
        let root = Fixture::new();
        let (stage, cf) = earlier(root.path());
        fault::rewrite_claim(&cf, |claim| claim.recovery = None);
        let unconfirmed = claim(&stage.with_extension("other")).unwrap();
        fault::rewrite_claim(&unconfirmed, |claim| claim.boot_id = EARLIER_BOOT.into());
        fs::remove_dir_all(stage.parent().unwrap()).unwrap();

        assert_eq!(prune_dead_claims(), 2);
        assert!(!cf.exists());
        assert!(!unconfirmed.exists());
    }

    #[test]
    fn startup_prunes_dead_and_previous_boot_claim_updates_only() {
        let root = Fixture::new();
        fault::state_home(&root.path().join("state"));
        let stage = root.path().join(".gust-staging-example");
        let claim = claim(&stage).unwrap();
        let text = fs::read_to_string(&claim).unwrap();
        let record = decode_claim(&text, claim.clone()).unwrap();
        let pid = std::process::id();
        let live = claim.with_extension(format!("{pid}-0.tmp"));
        let old = claim.with_extension(format!("{pid}-1.tmp"));
        let torn_live = claim.with_extension(format!("{pid}-2.tmp"));
        let dead_pid = i32::MAX;
        let torn_dead = claims_dir().join(format!("{dead_pid}-0000000000000000.{dead_pid}-0.tmp"));
        let unrelated = claims_dir().join(format!("unrelated.{dead_pid}-0.tmp"));

        fs::write(&live, &text).unwrap();
        write_record(
            &mut fs::File::create(&old).unwrap(),
            &StagingClaim {
                boot_id: EARLIER_BOOT.into(),
                ..record
            },
        )
        .unwrap();
        for path in [&torn_live, &torn_dead, &unrelated] {
            fs::write(path, "version=2\n").unwrap();
        }

        assert_eq!(prune_dead_claims(), 2);
        assert!(!old.exists() && !torn_dead.exists());
        for kept in [&claim, &live, &torn_live, &unrelated] {
            assert!(kept.exists(), "{kept:?}");
        }
        assert_eq!(fs::read_to_string(claim).unwrap(), text);
    }

    #[test]
    fn renumbered_device_on_the_same_filesystem_is_swept() {
        let root = Fixture::new();
        let (stage, cf) = earlier(root.path());
        let record = load_all().pop().unwrap();
        assert!(record.recovery.unwrap().birth.is_some());
        assert_ne!(
            record.dev,
            crate::anchor::FileIdentity::of_path(&stage).unwrap().dev
        );
        assert_eq!(sweep_stale_staging(stage.parent().unwrap()), 1);
        assert!(!stage.exists());
        assert!(!cf.exists());
    }

    #[test]
    fn a_different_filesystem_keeps_both_the_stage_and_claim() {
        let root = Fixture::new();
        let (stage, cf) = earlier(root.path());
        fault::rewrite_claim(&cf, |claim| {
            let recovery = claim.recovery.as_mut().unwrap();
            let mut other = serde_json::to_value(recovery.filesystem).unwrap();
            let id = other["id"][0].as_i64().unwrap() as i32;
            other["id"][0] = serde_json::Value::from(id ^ 1);
            recovery.filesystem = serde_json::from_value(other).unwrap();
        });

        assert_eq!(sweep_stale_staging(stage.parent().unwrap()), 0);
        assert_eq!(fs::read(&stage).unwrap(), b"complete");
        assert!(cf.exists());
        fs::remove_file(stage).unwrap();
        assert_eq!(prune_dead_claims(), 0);
        assert!(cf.exists());
    }

    #[test]
    fn a_present_v2_stage_or_changed_size_is_kept_across_boots() {
        let root = Fixture::new();
        let (stage, cf) = earlier(root.path());
        fs::write(&stage, b"changed size").unwrap();
        assert_eq!(sweep_stale_staging(stage.parent().unwrap()), 0);
        fs::write(&stage, b"complete").unwrap();
        fault::rewrite_claim(&cf, |claim| claim.recovery = None);
        assert_eq!(sweep_stale_staging(stage.parent().unwrap()), 0);
        assert!(stage.exists() && cf.exists());
    }
}

#[cfg(test)]
mod byte_path_tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn claims_round_trip_non_utf8_and_newline_paths_without_field_injection() {
        let root = std::env::temp_dir().join(format!("gust-byte-claims-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fault::state_home(&root.join("state"));
        let path = root.join(std::ffi::OsString::from_vec(
            b"stage-\xff\nnet=1\npid=0".to_vec(),
        ));
        let claim = claim(&path).unwrap();
        fs::write(&path, b"complete").unwrap();
        confirm(&claim, &path).unwrap();
        let records = load_all();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].path, path);
        assert_eq!(records[0].pid, std::process::id());
        assert!(!records[0].net);
        assert!(describes(&records[0], &path.symlink_metadata().unwrap()));
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod record_validation_tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    fn root(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gust-claim-validation-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&p).unwrap();
        fault::state_home(&p.join("state"));
        p
    }

    #[test]
    fn legacy_malformed_duplicate_and_torn_records_never_authorize_cleanup() {
        let root = root("invalid");
        let path = root.join("stage");
        let other = root.join("bystander");
        fs::write(&path, b"owned bytes").unwrap();
        fs::write(&other, b"BYSTANDER").unwrap();
        let cf = claim(&path).unwrap();
        confirm(&cf, &path).unwrap();
        let valid = fs::read_to_string(&cf).unwrap();
        let encoded = encode_path(&path);
        let version = valid.lines().next().unwrap();
        let legacy = valid.replacen(&format!("{version}\n"), "", 1).replace(
            &format!("path_hex={encoded}"),
            &format!("path={}", path.display()),
        );
        let cases = [
            legacy,
            valid.replacen(version, "version=1", 1),
            valid.replace(&format!("path_hex={encoded}"), "path_hex=zz"),
            valid.replace(&format!("path_hex={encoded}"), "path_hex=2"),
            valid.trim_end().to_owned(),
            format!("{valid}net=0\n"),
            format!("{valid}path_hex={}\n", encode_path(&other)),
            format!("{valid}path={}\n", other.display()),
            format!("{valid}extra=unrecognized\n"),
            valid.replace("net=0", "net=unknown"),
            valid.replace("written=0\n", ""),
            valid.replace("written=0", "written=invalid"),
        ];
        for text in cases {
            fs::write(&cf, &text).unwrap();
            assert!(load_all().is_empty());
            assert_eq!(crate::engine::sweep_stale_staging(&root), 0);
            assert_eq!(crate::engine::prune_dead_claims(), 0);
            mark_unremoved(&cf, 8);
            assert_eq!(
                fs::read_to_string(&cf).unwrap(),
                text,
                "an invalid claim must not be repaired into authority"
            );
            assert_eq!(fs::read(&path).unwrap(), b"owned bytes");
            assert_eq!(fs::read(&other).unwrap(), b"BYSTANDER");
        }
        // An exact complete current record retains ordinary local cleanup.
        fs::write(&cf, valid).unwrap();
        assert_eq!(crate::engine::sweep_stale_staging(&root), 1);
        assert!(!cf.exists());
        assert_eq!(fs::read(other).unwrap(), b"BYSTANDER");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn equal_lossy_path_labels_cannot_redirect_a_claim_to_another_file() {
        let root = root("collision");
        let path = root.join(std::ffi::OsString::from_vec(b"stage-\xff".to_vec()));
        let other = root.join(std::ffi::OsString::from_vec(b"stage-\xfe".to_vec()));
        assert_eq!(path.to_string_lossy(), other.to_string_lossy());
        assert_ne!(path, other);
        fs::write(&path, b"owned bytes").unwrap();
        fs::write(&other, b"BYSTANDER").unwrap();
        let cf = claim(&path).unwrap();
        confirm(&cf, &path).unwrap();
        assert_eq!(load_all()[0].path, path);
        assert_eq!(crate::engine::sweep_stale_staging(&root), 1);
        assert!(!path.exists());
        assert_eq!(fs::read(other).unwrap(), b"BYSTANDER");
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod exclusive_update_tests {
    use super::*;

    fn root(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gust-claim-update-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&p).unwrap();
        fault::state_home(&p.join("state"));
        fs::create_dir_all(claims_dir()).unwrap();
        p
    }

    #[test]
    fn initial_claim_never_replaces_an_existing_record_or_symlink() {
        let root = root("exclusive");
        let path = root.join("stage");
        let cf = claim_file_for(&claims_dir(), &path);
        fs::write(&cf, b"existing unresolved record").unwrap();
        assert!(claim(&path).is_err());
        assert_eq!(fs::read(&cf).unwrap(), b"existing unresolved record");
        fs::remove_file(&cf).unwrap();
        let other = root.join("bystander");
        fs::write(&other, b"BYSTANDER").unwrap();
        std::os::unix::fs::symlink(&other, &cf).unwrap();
        assert!(claim(&path).is_err());
        fs::write(&path, b"complete").unwrap();
        assert!(confirm(&cf, &path).is_err());
        assert_eq!(fs::read_link(cf).unwrap(), other);
        assert_eq!(fs::read(other).unwrap(), b"BYSTANDER");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn interrupted_updates_leave_complete_prior_or_new_record() {
        let root = root("interrupt");
        let path = root.join("stage");
        let cf = claim(&path).unwrap();
        let before = fs::read(&cf).unwrap();
        fs::write(&path, b"complete").unwrap();
        fault::UPDATE.with(|v| v.set(true));
        let interrupted = confirm(&cf, &path);
        fault::UPDATE.with(|v| v.set(false));
        assert!(interrupted.is_err());
        assert_eq!(fs::read(&cf).unwrap(), before);
        assert_eq!(load_all()[0].dev, 0);
        assert_eq!(crate::engine::sweep_stale_staging(&root), 0);
        fault::UPDATE_AFTER.with(|v| v.set(true));
        let interrupted = confirm(&cf, &path);
        fault::UPDATE_AFTER.with(|v| v.set(false));
        assert!(interrupted.is_err());
        let after = fs::read(&cf).unwrap();
        assert_ne!(before, after);
        assert!(describes(&load_all()[0], &path.symlink_metadata().unwrap()));
        assert_eq!(fs::read(&path).unwrap(), b"complete");
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod symlink_record_tests {
    use super::*;

    #[test]
    fn a_symlink_to_a_valid_claim_confers_no_cleanup_authority() {
        let root = std::env::temp_dir().join(format!("gust-linked-claim-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fault::state_home(&root.join("state"));
        let stage = root.join("stage");
        fs::write(&stage, b"complete").unwrap();
        let cf = claim(&stage).unwrap();
        confirm(&cf, &stage).unwrap();
        let saved = root.join("saved-record");
        fs::rename(&cf, &saved).unwrap();
        std::os::unix::fs::symlink(&saved, &cf).unwrap();
        assert!(load_all().is_empty());
        assert_eq!(crate::engine::sweep_stale_staging(&root), 0);
        assert_eq!(crate::engine::prune_dead_claims(), 0);
        assert_eq!(fs::read(&stage).unwrap(), b"complete");
        assert_eq!(fs::read_link(cf).unwrap(), saved);
        fs::remove_dir_all(root).unwrap();
    }
}
