//! Surviving a mount that has stopped answering (plan §3 rule 3).
//!
//! A cancellation token cannot interrupt a syscall stuck in the kernel. A
//! `readdir` on a FUSE mount whose server has stopped responding blocks in
//! uninterruptible sleep: the thread cannot be woken, `SIGTERM` is ignored,
//! and even `timeout(1)` cannot end it. This was measured, not assumed — a
//! listing of an sshfs mount with a frozen sshd took 280 seconds to return
//! and only did so when the server was resumed.
//!
//! So a directory that *might* stall is not listed in Gust's own process.
//! It is listed by a short-lived child that Gust can kill, which is the only
//! thing that reliably ends a stuck FUSE wait. The child holds the stuck
//! syscall; the window keeps running.

use crate::lister::CancelToken;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long a probe waits before declaring a location unresponsive.
pub const DEFAULT_PROBE_MS: u64 = 4000;

/// What happened when we asked whether a location is answering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reachability {
    /// It answered in time. Listing it directly is safe.
    Responsive,
    /// It did not answer within the bound. The helper was killed; the
    /// location must NOT be listed on a thread Gust needs back.
    Stalled { waited_ms: u64 },
    /// It answered, with an error (permission denied, gone, and so on).
    Failed { error: String },
    /// The caller no longer needs this location. Do not publish a failure.
    Cancelled,
}

impl Reachability {
    pub fn is_responsive(&self) -> bool {
        matches!(self, Reachability::Responsive)
    }

    /// What the user is told. Never "error": a sentence that says what is
    /// happening and what Gust did about it.
    pub fn message(&self, place: &str) -> String {
        match self {
            Reachability::Responsive | Reachability::Cancelled => String::new(),
            Reachability::Stalled { waited_ms } => format!(
                "{place} stopped responding after {:.0} seconds. \
                 Browsing is still available everywhere else; reconnect to try again.",
                *waited_ms as f64 / 1000.0
            ),
            Reachability::Failed { error } => format!("{place} could not be read: {error}"),
        }
    }
}

/// Is this path on a filesystem that can stall?
///
/// Local disks do not stall in this way; network filesystems do. Gust probes
/// only what is worth probing, so ordinary browsing pays nothing.
pub fn can_stall(fstype: &str) -> bool {
    matches!(
        fstype,
        "fuse.sshfs"
            | "fuse.rclone"
            | "fuse"
            | "fuseblk"
            | "autofs"
            | "nfs"
            | "nfs4"
            | "cifs"
            | "smb3"
            | "afs"
            | "ceph"
            | "glusterfs"
            | "davfs"
            | "fuse.gvfsd-fuse"
    )
}

/// The visible filesystem type, from bounded /proc/self/mountinfo topology.
///
/// Reading /proc is a local operation and cannot itself stall on a hung
/// remote: the kernel answers from its own tables.
pub fn fstype_for(path: &Path) -> Option<String> {
    let mounts = current_mounts()?;
    Some(mounts.resolve(path).ok()?.fs_type.clone())
}

pub(crate) fn current_mounts() -> Option<crate::mount_table::MountInfo> {
    let file = std::fs::File::open("/proc/self/mountinfo").ok()?;
    let mut bytes = Vec::new();
    file.take(crate::mount_table::MAX_MOUNTINFO_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    crate::mount_table::MountInfo::parse(&bytes).ok()
}

/// Pure visible-mount lookup; never opens, stats or canonicalizes `path`.
pub fn fstype_from_mountinfo(path: &Path, mountinfo: &[u8]) -> Option<String> {
    let mounts = crate::mount_table::MountInfo::parse(mountinfo).ok()?;
    Some(mounts.resolve(path).ok()?.fs_type.clone())
}

/// Conservative compatibility lookup: a flat table cannot establish visibility.
pub fn fstype_from_mounts(path: &Path, mounts: &[u8]) -> Option<String> {
    if mounts.len() > crate::mount_table::MAX_MOUNTINFO_BYTES {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut common: Option<&[u8]> = None;
    for line in mounts.split_inclusive(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        let mut parts = crate::mount_table::fields(line);
        let _dev = parts.next()?;
        let mount_point = parts.next()?;
        let fstype = parts.next()?;
        let mount_point = PathBuf::from(crate::mount_table::decode_field(mount_point));
        if path.starts_with(&mount_point) {
            if !seen.insert(mount_point) || common.is_some_and(|fs| fs != fstype) {
                return None;
            }
            common = Some(fstype);
        }
    }
    std::str::from_utf8(common?).ok().map(str::to_owned)
}

/// Should this path be probed before being listed?
pub fn needs_probe(path: &Path) -> bool {
    fstype_for(path).map(|f| can_stall(&f)).unwrap_or(true)
}

/// Ask a short-lived child process whether a directory answers.
///
/// The child does the one thing that can hang. If it does not finish within
/// `timeout`, it is killed and the location is reported as stalled. Gust's
/// own threads never touch the path until this has returned Responsive.
///
/// The child is `ls -AU --` with the path as a separate argument: no shell,
/// so a directory called `; rm -rf ~` is a directory name and nothing else.
pub fn probe(path: &Path, timeout: Duration) -> Reachability {
    probe_cancellable(path, timeout, &CancelToken::new())
}

/// Let a superseding navigation release the worker before the timeout.
pub fn probe_cancellable(path: &Path, timeout: Duration, cancel: &CancelToken) -> Reachability {
    if cancel.is_cancelled() {
        return Reachability::Cancelled;
    }
    let started = Instant::now();
    let child = Command::new("ls")
        .arg("-AU")
        .arg("--")
        .arg(path)
        // The app recognizes the same failure reasons as io::Error.
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        // We only need the exit status. An unread pipe can fill and block
        // a perfectly healthy directory listing until the deadline.
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();

    let child = match child {
        Ok(c) => c,
        Err(e) => {
            return Reachability::Failed {
                error: e.to_string(),
            }
        }
    };

    wait_for_probe(child, started, timeout, cancel)
}

fn wait_for_probe(
    mut child: std::process::Child,
    started: Instant,
    timeout: Duration,
    cancel: &CancelToken,
) -> Reachability {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Reachability::Responsive;
                }
                let mut err = String::new();
                if let Some(mut s) = child.stderr.take() {
                    let _ = s.read_to_string(&mut err);
                }
                let err = err
                    .lines()
                    .last()
                    .unwrap_or("could not be read")
                    .trim()
                    .to_string();
                // `ls: cannot open directory 'x': Permission denied` — keep
                // the reason, drop the tool's name for it.
                let err = err
                    .rsplit_once(": ")
                    .map(|(_, r)| r.to_string())
                    .unwrap_or(err);
                return Reachability::Failed { error: err };
            }
            Ok(None) => {
                let cancelled = cancel.is_cancelled();
                if cancelled || started.elapsed() >= timeout {
                    // SIGKILL, not SIGTERM: a process in uninterruptible
                    // sleep ignores catchable signals, and even this only
                    // takes effect when the wait finally ends. What matters
                    // is that GUST is not the one waiting.
                    let _ = child.kill();
                    // Not wait()ed HERE: reaping would block for exactly as
                    // long as the stall we are escaping. A detached thread
                    // reaps it whenever the kernel lets it die, so it never
                    // lingers as a zombie of the Gust process.
                    reap_in_background(child);
                    if cancelled {
                        return Reachability::Cancelled;
                    }
                    return Reachability::Stalled {
                        waited_ms: started.elapsed().as_millis() as u64,
                    };
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                reap_in_background(child);
                return Reachability::Failed {
                    error: e.to_string(),
                };
            }
        }
    }
}

/// Probe only if the location is the kind that can stall.
///
/// Ordinary local browsing pays nothing: no child process is spawned for a
/// path on a local disk.
pub fn probe_if_risky(path: &Path, timeout: Duration) -> Reachability {
    if needs_probe(path) {
        probe(path, timeout)
    } else {
        Reachability::Responsive
    }
}

/// Mount points Gust itself created, for reporting which place stalled.
pub fn place_name_for(path: &Path) -> String {
    if let Some((_, label)) = crate::location::place_root(path) {
        return label;
    }
    // .../gust/places/<alias> or .../gust/cloud/<name>
    let mut parts = path.components().rev();
    let mut last = None;
    for c in parts.by_ref() {
        let s = c.as_os_str().to_string_lossy().to_string();
        if s == "places" || s == "cloud" {
            return last.unwrap_or_else(|| "That place".into());
        }
        last = Some(s);
    }
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "That folder".into())
}

/// Reap a child that has been killed, without blocking the caller.
///
/// A killed child stays a zombie until its parent waits on it. Waiting
/// inline can block (a process in uninterruptible sleep dies only when its
/// I/O returns), so the wait happens on a small detached thread instead.
pub fn reap_in_background(mut child: std::process::Child) {
    let _ = std::thread::Builder::new()
        .name("gust-reap".into())
        .spawn(move || {
            let _ = child.wait();
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_filesystems_are_not_probed() {
        for fs in ["ext4", "btrfs", "xfs", "tmpfs", "overlay", "zfs"] {
            assert!(!can_stall(fs), "{fs} should not be treated as stallable");
        }
    }

    #[test]
    fn network_filesystems_are_probed() {
        for fs in [
            "fuse.sshfs",
            "fuse.rclone",
            "nfs4",
            "cifs",
            "davfs",
            "autofs",
        ] {
            assert!(can_stall(fs), "{fs} should be treated as stallable");
        }
    }

    #[test]
    fn a_responsive_directory_answers_immediately() {
        let d = std::env::temp_dir().join("gust-probe-ok");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "x").unwrap();
        let r = probe(&d, Duration::from_millis(4000));
        assert_eq!(r, Reachability::Responsive);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_listing_larger_than_a_pipe_is_responsive() {
        let d = tempfile::tempdir().unwrap();
        let prefix = "a".repeat(220);
        for i in 0..1024 {
            std::fs::File::create(d.path().join(format!("{prefix}-{i}"))).unwrap();
        }
        assert_eq!(
            probe(d.path(), Duration::from_secs(2)),
            Reachability::Responsive
        );
    }

    #[test]
    fn a_missing_directory_fails_rather_than_stalling() {
        let r = probe(
            Path::new("/tmp/gust-probe-does-not-exist-at-all"),
            Duration::from_millis(4000),
        );
        match r {
            Reachability::Failed { .. } => {}
            other => panic!("expected Failed, got {other:?}"),
        }
    }

    // Keep the write end of stdin open so the helper blocks on a read.
    fn held_read() -> std::process::Child {
        Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn a_stall_reports_how_long_it_waited() {
        let started = Instant::now();
        let result = wait_for_probe(
            held_read(),
            started,
            Duration::from_millis(600),
            &CancelToken::new(),
        );
        assert!(matches!(result, Reachability::Stalled { waited_ms: 600.. }));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn cancellation_releases_a_held_probe_before_its_deadline() {
        let token = CancelToken::new();
        let stop = token.clone();
        let child = held_read();
        let started = Instant::now();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            stop.cancel();
        });
        let result = wait_for_probe(child, started, Duration::from_secs(4), &token);
        thread.join().unwrap();
        assert_eq!(result, Reachability::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(
            probe_cancellable(Path::new("/usr"), Duration::from_secs(4), &token),
            Reachability::Cancelled
        );
    }

    #[test]
    fn the_message_names_the_place_and_says_what_happened() {
        let m = Reachability::Stalled { waited_ms: 4000 }.message("studio");
        assert!(m.contains("studio"));
        assert!(m.contains("stopped responding"));
        assert!(
            m.contains("everywhere else"),
            "the user must be told the rest of Gust still works"
        );
        assert!(!m.to_lowercase().contains("error"));
    }

    #[test]
    fn a_failure_keeps_the_reason() {
        let m = Reachability::Failed {
            error: "Permission denied".into(),
        }
        .message("backups");
        assert!(m.contains("Permission denied"));
        assert!(m.contains("backups"));
    }

    #[test]
    fn a_place_is_named_by_its_mount_directory() {
        assert_eq!(
            place_name_for(Path::new("/run/user/1000/gust/places/studio/sub")),
            "studio"
        );
        assert_eq!(
            place_name_for(Path::new("/run/user/1000/gust/cloud/gustcloud")),
            "gustcloud"
        );
        // Not one of ours: fall back to the folder's own name.
        assert_eq!(place_name_for(Path::new("/mnt/nas/photos")), "photos");
    }

    #[test]
    fn fstype_resolves_the_longest_matching_mount() {
        // / is always present, so any absolute path resolves to something.
        let f = fstype_for(Path::new("/tmp"));
        assert!(f.is_some(), "every path lives on some filesystem");
    }

    #[test]
    fn a_local_path_needs_no_probe() {
        // The repo itself is on a local disk in every environment this runs.
        assert!(!needs_probe(Path::new("/usr")));
    }

    #[test]
    fn probe_if_risky_skips_local_paths_entirely() {
        let started = Instant::now();
        let r = probe_if_risky(Path::new("/usr"), Duration::from_secs(30));
        assert_eq!(r, Reachability::Responsive);
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "a local path must not pay for the remote case"
        );
    }
}
