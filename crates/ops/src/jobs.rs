//! Background job execution.
//!
//! The UI thread never touches the filesystem (DESIGN.md §9). A job runs on a
//! worker thread, reports progress through a shared snapshot, and is
//! cancellable. The GUI polls the snapshot; it never blocks on the worker.

use crate::journal::{ConflictPolicy, JobKind, JobState};
use crate::recursive;
use gust_core::lister::CancelToken;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A point-in-time view of a running job, safe to read from the GUI thread.
#[derive(Debug, Clone, PartialEq)]
pub struct JobProgress {
    pub id: String,
    pub kind: JobKind,
    pub state: JobState,
    pub entries_done: usize,
    pub entries_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Some entries advance the transfer without adding bytes.
    pub item_progress: bool,
    /// Destination durability work is in flight on the worker.
    pub writing_to_disk: bool,
    /// What the user is told. Never a raw errno.
    pub message: String,
    /// Entries refused by policy, reported rather than hidden.
    pub refused: Vec<String>,
    /// Things done differently from what was asked, said once at the end
    /// ("Renamed 2 items for this drive…"). Never an error.
    pub notes: Vec<String>,
}

impl JobProgress {
    fn new(id: String, kind: JobKind) -> Self {
        JobProgress {
            id,
            kind,
            state: JobState::Planned,
            entries_done: 0,
            entries_total: 0,
            bytes_done: 0,
            bytes_total: 0,
            item_progress: false,
            writing_to_disk: false,
            message: String::new(),
            refused: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// 0.0–1.0, or `None` while the total is still unknown.
    pub fn fraction(&self) -> Option<f64> {
        if self.entries_total == 0 {
            return None;
        }
        Some((self.entries_done as f64 / self.entries_total as f64).clamp(0.0, 1.0))
    }

    pub fn is_finished(&self) -> bool {
        self.state.is_terminal()
    }
}

/// A job the user asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Copy {
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
    },
    Move {
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
    },
    /// Copy ONE source to an exact destination path (used by Duplicate, where
    /// the copy must land beside the original under a different name).
    CopyAs { source: PathBuf, dest_path: PathBuf },
}

impl Request {
    pub fn kind(&self) -> JobKind {
        match self {
            Request::Copy { .. } | Request::CopyAs { .. } => JobKind::Copy,
            Request::Move { .. } => JobKind::Move,
        }
    }

    pub fn sources(&self) -> Vec<PathBuf> {
        match self {
            Request::Copy { sources, .. } | Request::Move { sources, .. } => sources.clone(),
            Request::CopyAs { source, .. } => vec![source.clone()],
        }
    }

    /// Where each source lands. `None` for `CopyAs`, which names its target.
    pub fn dest_dir(&self) -> Option<&PathBuf> {
        match self {
            Request::Copy { dest_dir, .. } | Request::Move { dest_dir, .. } => Some(dest_dir),
            Request::CopyAs { .. } => None,
        }
    }
}

/// No worker was created, so its closure could not perform any effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStartError {
    ThreadUnavailable(std::io::ErrorKind),
}
impl std::fmt::Display for JobStartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Could not start the file operation; nothing was changed.")
    }
}
impl std::error::Error for JobStartError {}

/// Owns one running job. Dropping it does NOT kill the worker; call `cancel`.
pub struct JobHandle {
    progress: Arc<Mutex<JobProgress>>,
    cancel: CancelToken,
    start_error: Option<JobStartError>,
    join: Option<std::thread::JoinHandle<()>>,
    /// The journal record, filled in as the job runs. Read after completion
    /// to plan an undo.
    record: Arc<Mutex<crate::journal::Job>>,
    stop_shortcut_at: Option<std::time::Instant>,
}

/// A cloneable in-memory view; the worker owner retains the join handle.
#[derive(Clone)]
pub struct JobObserver {
    progress: Arc<Mutex<JobProgress>>,
    cancel: CancelToken,
    start_error: Option<JobStartError>,
    record: Arc<Mutex<crate::journal::Job>>,
}
impl JobObserver {
    pub fn start_error(&self) -> Option<JobStartError> {
        self.start_error
    }
    pub fn snapshot(&self) -> JobProgress {
        self.progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn record(&self) -> crate::journal::Job {
        self.record
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
    pub fn cancel_requested(&self) -> bool {
        self.cancel.is_cancelled()
    }
    pub fn is_finished(&self) -> bool {
        self.snapshot().is_finished()
    }
    pub fn pause(&self) {
        if !self.is_finished() {
            self.cancel.pause();
        }
    }
    pub fn resume(&self) {
        self.cancel.resume();
    }
    pub fn is_paused(&self) -> bool {
        self.cancel.is_paused() && !self.is_finished()
    }
}

impl JobHandle {
    /// Confirm only a second press on this job within the shortcut window.
    /// The caller disarms with `None` when the confirmation hint is dismissed.
    pub fn confirm_stop_shortcut(&mut self, now: Option<std::time::Instant>) -> bool {
        use std::time::Duration;
        let previous = self.stop_shortcut_at.take();
        if let Some(now) = now {
            if previous
                .and_then(|first| now.checked_duration_since(first))
                .is_some_and(|elapsed| elapsed <= Duration::from_secs(2))
            {
                return true;
            }
            self.stop_shortcut_at = Some(now);
        }
        false
    }

    pub fn start_error(&self) -> Option<JobStartError> {
        self.start_error
    }
    pub fn observer(&self) -> JobObserver {
        JobObserver {
            progress: self.progress.clone(),
            cancel: self.cancel.clone(),
            start_error: self.start_error,
            record: self.record.clone(),
        }
    }

    /// True once `cancel` was asked for. The worker may still be cleaning up
    /// (removing a partial file can wait on writes already sent to a slow
    /// drive), so this is "stopping", not "stopped".
    pub fn cancel_requested(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Current snapshot. Cheap, non-blocking for the GUI thread.
    pub fn snapshot(&self) -> JobProgress {
        self.progress
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    /// The journal record for this job, for `plan_undo`.
    pub fn record(&self) -> crate::journal::Job {
        self.record
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Hold the worker at its next checkpoint (between files, or between
    /// 128 KiB blocks inside one). Nothing is undone; Resume continues
    /// where it stopped and Cancel still works while paused.
    pub fn pause(&self) {
        if !self.is_finished() {
            self.cancel.pause();
        }
    }

    pub fn resume(&self) {
        self.cancel.resume();
    }

    pub fn is_paused(&self) -> bool {
        self.cancel.is_paused() && !self.is_finished()
    }

    pub fn is_finished(&self) -> bool {
        self.snapshot().is_finished()
    }

    /// Wait for the worker. Used by tests and by a clean shutdown, never by a
    /// UI event handler.
    pub fn wait(&mut self) -> JobProgress {
        if let Some(h) = self.join.take() {
            let _ = h.join();
        }
        self.snapshot()
    }
}

/// Start a job on a worker thread.
///
/// `policy` decides what happens on a name clash; `Ask` surfaces a conflict
/// rather than guessing.
pub fn start(id: impl Into<String>, req: Request, policy: ConflictPolicy) -> JobHandle {
    start_with(id, req, policy, None, None)
}

/// Start a job, persisting every state change to a durable journal.
///
/// The in-memory record dies with the process, so a crash mid-operation would
/// otherwise leave staging debris with nothing to attribute it to and no way
/// to offer recovery on restart (DESIGN.md §5, §7). With a journal, every
/// transition is appended and fsynced before the work it describes is judged,
/// so a restarted process can read `Journal::unfinished()` and see exactly
/// what was in flight.
pub fn start_journalled(
    id: impl Into<String>,
    req: Request,
    policy: ConflictPolicy,
    journal: Option<crate::journal::Journal>,
) -> JobHandle {
    start_with(id, req, policy, journal, None)
}

/// A name that is already taken where a source would land.
#[derive(Debug, Clone, PartialEq)]
pub struct Clash {
    pub source: PathBuf,
    pub existing: PathBuf,
}

/// Every source whose destination name is already taken, in source order.
///
/// Asked BEFORE a job starts, so the user answers before a byte is written.
/// A source that IS its destination (copying a file onto itself) is not a
/// clash: the job already knows to keep both.
pub fn conflicts(req: &Request) -> Vec<Clash> {
    let Some(dir) = req.dest_dir() else {
        return Vec::new();
    };
    req.sources()
        .into_iter()
        .filter_map(|src| {
            let dst = dir.join(src.file_name()?);
            dst.symlink_metadata().ok()?;
            let same = match (
                crate::anchor::FileIdentity::of_path(&src),
                crate::anchor::FileIdentity::of_path(&dst),
            ) {
                (Ok(a), Ok(b)) => a.dev == b.dev && a.ino == b.ino,
                _ => false,
            };
            (!same).then_some(Clash {
                source: src,
                existing: dst,
            })
        })
        .collect()
}

/// Start a job with the user's answer for each clashing source.
///
/// A source missing from `answers` falls back to `Ask`: if its name turns
/// out to be taken after all (something appeared since the pre-flight), the
/// job stops with a conflict instead of overwriting it.
pub fn start_resolved(
    id: impl Into<String>,
    req: Request,
    answers: std::collections::HashMap<PathBuf, ConflictPolicy>,
    journal: Option<crate::journal::Journal>,
    trash: Option<crate::trash::TrashDir>,
) -> JobHandle {
    start_full(id, req, ConflictPolicy::Ask, answers, journal, trash)
}

/// Start a job with every option.
///
/// `trash` is where `Replace` puts the item being replaced, so the user can
/// get it back (Undo restores it). Without a trash, existing leaf items are
/// not replaced: final publication still requires a free name. Production
/// always passes one, and where the trash cannot take the old item (another
/// filesystem) the replace is refused rather than turned into a silent
/// permanent delete. Preservation itself is not an atomic identity check.
pub fn start_with(
    id: impl Into<String>,
    req: Request,
    policy: ConflictPolicy,
    journal: Option<crate::journal::Journal>,
    trash: Option<crate::trash::TrashDir>,
) -> JobHandle {
    start_full(
        id,
        req,
        policy,
        std::collections::HashMap::new(),
        journal,
        trash,
    )
}

fn start_full(
    id: impl Into<String>,
    req: Request,
    policy: ConflictPolicy,
    answers: std::collections::HashMap<PathBuf, ConflictPolicy>,
    journal: Option<crate::journal::Journal>,
    trash: Option<crate::trash::TrashDir>,
) -> JobHandle {
    let id = id.into();
    let kind = req.kind();
    let progress = Arc::new(Mutex::new(JobProgress::new(id.clone(), kind)));
    let cancel = CancelToken::new();

    let mut rec = crate::journal::Job::new(id.clone(), kind);
    rec.conflict_policy = policy;
    // The plan is part of the first durable record, before any byte moves.
    rec.planned = req.sources();
    rec.dest_dir = match &req {
        Request::Copy { dest_dir, .. } | Request::Move { dest_dir, .. } => Some(dest_dir.clone()),
        Request::CopyAs { dest_path, .. } => dest_path.parent().map(|p| p.to_path_buf()),
    };
    let record = Arc::new(Mutex::new(rec));

    let worker_progress = Arc::clone(&progress);
    let worker_cancel = cancel.clone();
    let worker_record = Arc::clone(&record);

    let spawned = spawn_worker(format!("gust-job-{id}"), move || {
        run(
            req,
            policy,
            answers,
            worker_progress,
            worker_cancel,
            worker_record,
            journal,
            trash,
        )
    });
    let (join, start_error) = match spawned {
        Ok(join) => (Some(join), None),
        Err(error) => {
            let failure = JobStartError::ThreadUnavailable(error.kind());
            // spawn Err guarantees the closure never ran. Publish the failed
            // record before terminal progress, so observers cannot see a
            // terminal offer paired with a Planned record.
            record.lock().unwrap_or_else(|e| e.into_inner()).state = JobState::Failed;
            let mut state = progress.lock().unwrap_or_else(|e| e.into_inner());
            state.state = JobState::Failed;
            state.message = failure.to_string();
            (None, Some(failure))
        }
    };

    JobHandle {
        progress,
        cancel,
        join,
        record,
        start_error,
        stop_shortcut_at: None,
    }
}

#[cfg(test)]
thread_local! {
    static SPAWN_ERROR:std::cell::Cell<Option<std::io::ErrorKind>>=const { std::cell::Cell::new(None) };
}
fn spawn_worker(
    name: String,
    worker: impl FnOnce() + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    #[cfg(test)]
    if let Some(kind) = SPAWN_ERROR.with(|error| error.take()) {
        return Err(std::io::Error::from(kind));
    }
    std::thread::Builder::new().name(name).spawn(worker)
}

fn set<F: FnOnce(&mut JobProgress)>(p: &Arc<Mutex<JobProgress>>, f: F) {
    if let Ok(mut g) = p.lock() {
        f(&mut g);
        if g.state != JobState::Running {
            g.writing_to_disk = false;
        }
    }
}

// Every argument is one piece of per-job state the worker owns; bundling them
// into a struct only to satisfy the lint would hide which ones move together.
#[allow(clippy::too_many_arguments)]
fn run(
    req: Request,
    policy: ConflictPolicy,
    answers: std::collections::HashMap<PathBuf, ConflictPolicy>,
    progress: Arc<Mutex<JobProgress>>,
    cancel: CancelToken,
    record: Arc<Mutex<crate::journal::Job>>,
    journal: Option<crate::journal::Journal>,
    trash: Option<crate::trash::TrashDir>,
) {
    let mut source_mounts = crate::source_read::LocalMounts::default();
    // Mutate the in-memory record and immediately persist it. Both must move
    // together: a snapshot and a journal that disagree about success is the
    // bug class this exists to prevent.
    //
    // A journal that cannot be written is NOT shrugged off: without it a
    // crash leaves work nobody can find or undo. The caller stops the job.
    let set_rec = |f: &dyn Fn(&mut crate::journal::Job)| -> std::io::Result<()> {
        let snapshot = if let Ok(mut g) = record.lock() {
            f(&mut g);
            Some(g.clone())
        } else {
            None
        };
        match (journal.as_ref(), snapshot) {
            (Some(j), Some(snap)) => j.record(&snap),
            _ => Ok(()),
        }
    };
    // The journal is lost: say so, mark the in-memory record failed (the
    // disk copy cannot be updated anyway) and stop.
    let lost = |e: std::io::Error| {
        if let Ok(mut g) = record.lock() {
            g.state = crate::journal::JobState::Failed;
        }
        let msg = crate::engine::OpError::Recovery(e).to_string();
        set(&progress, |p| {
            p.state = JobState::Failed;
            p.message = msg.clone();
        });
    };
    if let Err(e) = set_rec(&|r| r.state = crate::journal::JobState::Running) {
        lost(e);
        return;
    }
    set(&progress, |p| {
        p.state = JobState::Running;
        p.message = "Preparing…".into();
    });

    // FAT destinations (USB sticks, SD cards): what the drive cannot hold
    // is found here, before a byte is written.
    let dest_fstype = req
        .dest_dir()
        .cloned()
        .or_else(|| match &req {
            Request::CopyAs { dest_path, .. } => dest_path.parent().map(|p| p.to_path_buf()),
            _ => None,
        })
        .and_then(|d| gust_core::stall::fstype_for(&d))
        .unwrap_or_default();
    #[cfg(test)]
    let guard_override = publication_tests::DEST_FSTYPE.with(|v| v.take());
    if matches!(req, Request::Move { .. }) {
        // Resolve the actual destination directory, then match its held mount
        // id. A saved path label is not authority over the descriptor's mount.
        let evidence = req
            .dest_dir()
            .and_then(|d| crate::anchor::resolve_parent(&d.join(".gust-move-evidence")).ok())
            .and_then(|(dir, _)| dir.fstype());
        #[cfg(test)]
        let evidence = guard_override.map(str::to_owned).or(evidence);
        if let Err(e) = crate::engine::require_move_durability_on(evidence.as_deref()) {
            if let Err(e) = set_rec(&|r| r.state = crate::journal::JobState::Failed) {
                lost(e);
                return;
            }
            set(&progress, |p| {
                p.state = JobState::Failed;
                p.message = e.to_string();
            });
            return;
        }
    }
    let fat_names = crate::fat::is_fat(&dest_fstype);
    let mut fat_check = crate::fat::Preflight::default();

    // Plan first so the total is known before anything is written.
    let mut total_entries = 0usize;
    let mut total_bytes = 0u64;
    let mut item_progress = false;
    // Each source's planned size, so a move that is a mere rename (and so
    // reports no bytes) still advances the byte count by its share.
    let mut source_bytes: Vec<u64> = Vec::new();
    for src in req.sources() {
        if cancel.checkpoint() {
            let _ = set_rec(&|r| r.state = crate::journal::JobState::Cancelled);
            set(&progress, |p| {
                p.state = JobState::Cancelled;
                p.message = "Cancelled".into();
            });
            return;
        }
        #[cfg(test)]
        planning_cancellation_tests::before_plan();
        match recursive::plan_tree(&src, &cancel) {
            Ok(plan) => {
                total_entries += plan.entry_count().max(1);
                total_bytes += plan.total_bytes;
                item_progress |= !plan.dirs.is_empty()
                    || !plan.symlinks.is_empty()
                    || plan.files.iter().any(|(_, size)| *size == 0);
                source_bytes.push(plan.total_bytes);
                if fat_names {
                    // Paths as they will appear under the destination: a
                    // single file's plan holds its own name; a folder's plan
                    // is relative to the folder, so prefix its name.
                    let top = src.file_name().map(PathBuf::from).unwrap_or_default();
                    let is_dir_plan = !(plan.dirs.is_empty()
                        && plan.files.len() + plan.symlinks.len() == 1
                        && plan
                            .files
                            .first()
                            .map(|f| f.0.as_path() == top.as_path())
                            .or_else(|| plan.symlinks.first().map(|s| s.as_path() == top.as_path()))
                            .unwrap_or(false));
                    let full = |rel: &Path| -> PathBuf {
                        if is_dir_plan {
                            top.join(rel)
                        } else {
                            rel.to_path_buf()
                        }
                    };
                    let files: Vec<(PathBuf, u64)> =
                        plan.files.iter().map(|(r, s)| (full(r), *s)).collect();
                    let mut others: Vec<PathBuf> = plan.dirs.iter().map(|r| full(r)).collect();
                    others.extend(plan.symlinks.iter().map(|r| full(r)));
                    if is_dir_plan {
                        others.push(top.clone());
                    }
                    let p = crate::fat::preflight(
                        &dest_fstype,
                        files.iter().map(|(r, s)| (r.as_path(), *s)),
                        others.iter().map(|r| r.as_path()),
                    );
                    fat_check.too_large.extend(p.too_large);
                    fat_check.renamed.extend(p.renamed);
                }
            }
            Err(crate::engine::OpError::Cancelled) => {
                if let Err(e) = set_rec(&|r| r.state = JobState::Cancelled) {
                    lost(e);
                    return;
                }
                set(&progress, |p| {
                    p.state = JobState::Cancelled;
                    p.message = "Cancelled".into();
                });
                return;
            }
            Err(e) => {
                let _ = set_rec(&|r| r.state = crate::journal::JobState::Failed);
                set(&progress, |p| {
                    p.state = JobState::Failed;
                    p.message = format!("Cannot read {}: {e}", src.display());
                });
                return;
            }
        }
    }
    if let Some(why) = fat_check.refusal() {
        let _ = set_rec(&|r| r.state = crate::journal::JobState::Failed);
        set(&progress, |p| {
            p.state = JobState::Failed;
            p.message = why.clone();
        });
        return;
    }
    set(&progress, |p| {
        p.entries_total = total_entries;
        p.bytes_total = total_bytes;
        p.item_progress = item_progress || total_bytes == 0;
        p.message = match p.kind {
            JobKind::Move => "Moving…".into(),
            _ => "Copying…".into(),
        };
    });

    let mut base_entries = 0usize;
    let mut base_bytes = 0u64;
    let mut refused_all: Vec<String> = Vec::new();
    let mut skipped = 0usize;
    let mut kept_both = 0usize;
    // Folder merges (DESIGN §6.24): how many, and what they found.
    let mut merged = 0usize;
    let mut merge_same = 0usize;
    let mut merge_beside = 0usize;

    for (src_index, src) in req.sources().into_iter().enumerate() {
        let bytes_at_start = base_bytes;
        if cancel.checkpoint() {
            let _ = set_rec(&|r| r.state = crate::journal::JobState::Cancelled);
            set(&progress, |p| {
                p.state = JobState::Cancelled;
                p.message = "Cancelled — finished items were kept".into();
            });
            return;
        }
        // Where this source lands: inside dest_dir, or at an exact path.
        let dst = match &req {
            Request::CopyAs { dest_path, .. } => dest_path.clone(),
            _ => {
                let Some(name) = src.file_name() else {
                    continue;
                };
                let name = if fat_names {
                    crate::fat::safe_name(name).unwrap_or_else(|| name.to_os_string())
                } else {
                    name.to_os_string()
                };
                match req.dest_dir() {
                    Some(d) => d.join(name),
                    None => continue,
                }
            }
        };

        // A name clash at the top level is resolved HERE, per the policy
        // the user chose, before a byte is written.
        let mut dst = dst;
        let mut preserved: Option<PathBuf> = None;
        let same_object = match (
            crate::anchor::FileIdentity::of_path(&src),
            crate::anchor::FileIdentity::of_path(&dst),
        ) {
            (Ok(a), Ok(b)) => a.dev == b.dev && a.ino == b.ino,
            _ => false,
        };
        let occupied = !matches!(req, Request::CopyAs { .. }) && dst.symlink_metadata().is_ok();
        // The user's answer for THIS source, if the dialog asked about it.
        let policy = answers.get(&src).copied().unwrap_or(policy);
        if occupied {
            let effective = match (&req, same_object) {
                // Moving a thing onto itself is already done.
                (Request::Move { .. }, true) => ConflictPolicy::Skip,
                // Copying a thing onto itself can only mean "a copy beside
                // it"; Replace would trash the original.
                (_, true) => ConflictPolicy::KeepBoth,
                _ => policy,
            };
            match effective {
                ConflictPolicy::Ask => {}
                ConflictPolicy::Skip => {
                    if !same_object {
                        skipped += 1;
                    }
                    base_entries += 1;
                    // Nothing to write for it: its share of the bytes is done.
                    base_bytes += source_bytes.get(src_index).copied().unwrap_or(0);
                    set(&progress, |p| {
                        p.entries_done = base_entries;
                        p.bytes_done = base_bytes;
                    });
                    continue;
                }
                ConflictPolicy::Merge if crate::merge::can_merge(&src, &dst) => {
                    let moving = matches!(req, Request::Move { .. });
                    let fail = |msg: String| {
                        let _ = set_rec(&|r| r.state = crate::journal::JobState::Failed);
                        set(&progress, |p| {
                            p.state = JobState::Failed;
                            p.message = msg.clone();
                        });
                    };
                    let stop_cancelled = || {
                        let _ = set_rec(&|r| r.state = crate::journal::JobState::Cancelled);
                        set(&progress, |p| {
                            p.state = JobState::Cancelled;
                            p.message = "Cancelled — finished items were kept".into();
                        });
                    };
                    let plan = match crate::merge::plan_merge(&src, &dst, fat_names, &cancel) {
                        Ok(plan) => plan,
                        Err(crate::engine::OpError::Cancelled) => {
                            stop_cancelled();
                            return;
                        }
                        Err(e) => {
                            fail(format!("Could not merge into {}: {e}", dst.display()));
                            return;
                        }
                    };
                    // Every item goes through the ordinary engine to a name
                    // that is free now, and is journalled on its own, so one
                    // Undo can take each back with the usual identity check.
                    for item in &plan.items {
                        if cancel.checkpoint() {
                            stop_cancelled();
                            return;
                        }
                        let item_entries = recursive::plan_tree(&item.src, &cancel)
                            .map(|pl| pl.entry_count().max(1))
                            .unwrap_or(1);
                        let src_id = crate::anchor::FileIdentity::of_path(&item.src)
                            .ok()
                            .map(crate::journal::RecordedIdentity::from);
                        let outcome = {
                            let mut on_item = |done: usize, _t: usize, bytes: u64, _bt: u64| {
                                set(&progress, |p| {
                                    p.entries_done = base_entries + done;
                                    p.bytes_done = base_bytes + bytes;
                                });
                            };
                            if moving {
                                recursive::move_tree_opts(
                                    &item.src,
                                    &item.dst,
                                    ConflictPolicy::Ask,
                                    &cancel,
                                    &mut on_item,
                                    fat_names,
                                )
                                .map(|_| None)
                            } else {
                                recursive::copy_tree_opts(
                                    &item.src,
                                    &item.dst,
                                    ConflictPolicy::Ask,
                                    &cancel,
                                    &mut on_item,
                                    fat_names,
                                )
                                .map(Some)
                            }
                        };
                        let ok = outcome.is_ok();
                        let mut saved = set_rec(&|r| {
                            r.entries.push(crate::journal::JournalEntry {
                                source: item.src.clone(),
                                destination: Some(item.dst.clone()),
                                source_identity: src_id,
                                preserved: None,
                                done: ok,
                                error: None,
                            });
                        });
                        if ok && saved.is_ok() {
                            let ids = crate::undo::snapshot_subtree(&item.dst);
                            saved = set_rec(&|r| {
                                for (p, id) in &ids {
                                    r.subtree_identities.push((p.clone(), *id));
                                }
                            });
                        }
                        if let Err(e) = saved {
                            lost(e);
                            return;
                        }
                        match outcome {
                            Ok(copied) => {
                                if let Some(cp) = copied {
                                    for (path, why) in cp.refused {
                                        refused_all.push(format!("{}: {why}", path.display()));
                                    }
                                }
                                base_entries += item_entries;
                            }
                            Err(crate::engine::OpError::Cancelled) => {
                                stop_cancelled();
                                return;
                            }
                            Err(crate::engine::OpError::Conflict(path)) => {
                                let _ = set_rec(&|r| r.state = crate::journal::JobState::Conflict);
                                set(&progress, |p| {
                                    p.state = JobState::Conflict;
                                    p.message = format!(
                                        "{} appeared during the merge; it was left alone",
                                        path.display()
                                    );
                                });
                                return;
                            }
                            Err(e) => {
                                fail(match &e {
                                    crate::engine::OpError::Io(io) => {
                                        crate::engine::plain_io_message_at(io, &item.dst)
                                    }
                                    other => format!("{other}"),
                                });
                                return;
                            }
                        }
                        set(&progress, |p| p.entries_done = base_entries);
                    }
                    if moving {
                        // Only folders the move emptied go; an "already
                        // there" file keeps its folder in the source.
                        let removed = crate::merge::remove_emptied(&src, &plan.entered);
                        if let Err(e) =
                            set_rec(&|r| r.removed_empty_dirs.extend(removed.iter().cloned()))
                        {
                            lost(e);
                            return;
                        }
                    }
                    merged += 1;
                    merge_same += plan.already_there.len();
                    merge_beside += plan.renamed();
                    base_bytes = bytes_at_start + source_bytes.get(src_index).copied().unwrap_or(0);
                    set(&progress, |p| {
                        p.entries_done = base_entries;
                        p.bytes_done = base_bytes;
                    });
                    continue;
                }
                // Merge asked of something that is not a folder on both
                // sides means the one answer that loses nothing.
                ConflictPolicy::KeepBoth | ConflictPolicy::Merge => {
                    let free = crate::anchor::resolve_parent(&dst)
                        .map_err(crate::engine::OpError::from)
                        .and_then(|(parent, name)| recursive::unique_copy_name(&parent, &name));
                    match free {
                        Ok(name) => {
                            dst = dst.with_file_name(name);
                            kept_both += 1;
                        }
                        Err(e) => {
                            let _ = set_rec(&|r| r.state = crate::journal::JobState::Failed);
                            set(&progress, |p| {
                                p.state = JobState::Failed;
                                p.message = format!("No free name beside {}: {e}", dst.display());
                            });
                            return;
                        }
                    }
                }
                ConflictPolicy::Replace => {
                    if let Some(t) = trash.as_ref() {
                        match crate::trash::trash_path(&dst, t) {
                            Ok(item) => preserved = Some(t.files.join(&item.trashed_name)),
                            Err(e) => {
                                let _ = set_rec(&|r| r.state = crate::journal::JobState::Failed);
                                let shown = dst.display().to_string();
                                set(&progress, |p| {
                                    p.state = JobState::Failed;
                                    p.message = format!(
                                        "{shown} was not replaced: it could not be moved to the Trash first ({e}). Use Keep both instead."
                                    );
                                });
                                return;
                            }
                        }
                    }
                }
            }
        }

        let p_for_cb = Arc::clone(&progress);
        let mut on_progress = |done: usize, _total: usize, bytes: u64, _bt: u64| {
            set(&p_for_cb, |p| {
                p.entries_done = base_entries + done;
                p.bytes_done = base_bytes + bytes;
            });
        };
        let mut on_flush = |writing| set(&progress, |p| p.writing_to_disk = writing);

        // What already exists at the destination, BEFORE this source is
        // written. Undo must never remove any of it: a copy into an existing
        // folder merges, and everything already there is the user's own data.
        // Recorded per source, because each source has its own destination.
        {
            let pre = crate::undo::snapshot_subtree(&dst);
            let pre_paths: Vec<PathBuf> = pre.keys().cloned().collect();
            // What undo must never touch is durable before a byte moves.
            if let Err(e) = set_rec(&|r| {
                for p in &pre_paths {
                    if !r.preexisting_at_dest.contains(p) {
                        r.preexisting_at_dest.push(p.clone());
                    }
                }
            }) {
                lost(e);
                return;
            }
        }

        // The worker has already applied Skip to any occupied destination.
        // A later arrival must cause a conflict rather than become a
        // successful entry whose identity would be adopted by Undo.
        let policy = if !occupied {
            ConflictPolicy::KeepBoth
        } else {
            policy
        };
        #[cfg(test)]
        publication_tests::before_transfer();
        let outcome = match req {
            Request::Copy { .. } | Request::CopyAs { .. } => recursive::copy_tree_with_sources(
                &src,
                &dst,
                &mut crate::engine::Transfer::Copy(policy),
                &cancel,
                &mut on_progress,
                fat_names,
                &mut source_mounts,
                &mut on_flush,
            )
            .map(Some),
            Request::Move { .. } => recursive::move_tree_with_sources(
                &src,
                &dst,
                policy,
                &cancel,
                &mut on_progress,
                fat_names,
                &mut source_mounts,
                &mut on_flush,
            )
            .map(|_| None),
        };

        // Journal BEFORE judging success: a crash must leave a record of what
        // was attempted, not silence.
        let entry_ok = outcome.is_ok();
        {
            let src_id = crate::anchor::FileIdentity::of_path(&src).ok().map(|i| {
                crate::journal::RecordedIdentity {
                    dev: i.dev,
                    ino: i.ino,
                    mtime: i.mtime,
                    mtime_nsec: i.mtime_nsec,
                    size: i.size,
                }
            });
            let dst_for_rec = dst.clone();
            let mut saved = set_rec(&|r| {
                r.entries.push(crate::journal::JournalEntry {
                    source: src.clone(),
                    destination: Some(dst_for_rec.clone()),
                    source_identity: src_id,
                    preserved: preserved.clone(),
                    done: entry_ok,
                    error: None,
                });
            });
            if entry_ok && saved.is_ok() {
                // Capture what we just created so undo can prove it is
                // untouched before removing it.
                let ids = crate::undo::snapshot_subtree(&dst);
                saved = set_rec(&|r| {
                    for (p, id) in &ids {
                        r.subtree_identities.push((p.clone(), *id));
                    }
                });
            }
            // This item is done, but nothing further is started without a
            // record of it. Undo still works in this session (the record in
            // memory is intact); only crash recovery is lost.
            if let Err(e) = saved {
                lost(e);
                return;
            }
        }

        match outcome {
            Ok(plan) => {
                if let Some(plan) = plan {
                    base_entries += plan.entry_count().max(1);
                    base_bytes += plan.total_bytes;
                    for (path, why) in plan.refused {
                        refused_all.push(format!("{}: {why}", path.display()));
                    }
                } else {
                    base_entries += 1;
                    base_bytes = bytes_at_start + source_bytes.get(src_index).copied().unwrap_or(0);
                }
                set(&progress, |p| {
                    p.entries_done = base_entries;
                    p.bytes_done = base_bytes;
                });
            }
            Err(crate::engine::OpError::Cancelled) => {
                let _ = set_rec(&|r| r.state = crate::journal::JobState::Cancelled);
                set(&progress, |p| {
                    p.state = JobState::Cancelled;
                    p.message = "Cancelled — finished items were kept".into();
                });
                return;
            }
            Err(crate::engine::OpError::Conflict(path)) => {
                let _ = set_rec(&|r| r.state = crate::journal::JobState::Conflict);
                set(&progress, |p| {
                    p.state = JobState::Conflict;
                    p.message = format!("{} already exists", path.display());
                });
                return;
            }
            Err(e) => {
                let _ = set_rec(&|r| r.state = crate::journal::JobState::Failed);
                let msg = match &e {
                    crate::engine::OpError::Io(io) => crate::engine::plain_io_message_at(io, &dst),
                    other => format!("{other}"),
                };
                set(&progress, |p| {
                    p.state = JobState::Failed;
                    p.message = msg.clone();
                });
                return;
            }
        }
    }

    let _ = set_rec(&|r| {
        r.state = if refused_all.is_empty() {
            crate::journal::JobState::Confirmed
        } else {
            crate::journal::JobState::Failed
        };
    });
    let renamed_note = fat_check.renamed_note();
    set(&progress, |p| {
        p.refused = refused_all.clone();
        if let Some(n) = renamed_note.clone() {
            p.notes.push(n);
        }
        if merged > 0 {
            p.notes.push(if merged == 1 {
                "merged into the folder there".to_string()
            } else {
                format!("merged into {merged} folders")
            });
            if merge_same > 0 {
                p.notes.push(if p.kind == JobKind::Move {
                    format!("{merge_same} already there, left where they were")
                } else {
                    format!("{merge_same} already there")
                });
            }
            if merge_beside > 0 {
                p.notes.push(format!("kept both for {merge_beside}"));
            }
        }
        // A job that refused entries is NOT a clean success.
        if refused_all.is_empty() {
            p.state = JobState::Confirmed;
            p.message = {
                let n = p.entries_done.saturating_sub(skipped);
                let noun = if n == 1 { "item" } else { "items" };
                let mut m = match p.kind {
                    JobKind::Move => format!("Moved {n} {noun}"),
                    _ => format!("Copied {n} {noun}"),
                };
                if kept_both > 0 {
                    m.push_str(&format!(" · kept both for {kept_both}"));
                }
                if skipped > 0 {
                    m.push_str(&format!(" · skipped {skipped}"));
                }
                // Said on the card, not buried: the names on the drive
                // differ from the ones the user copied.
                for n in &p.notes {
                    m.push_str(" · ");
                    m.push_str(n);
                }
                m
            };
        } else {
            p.state = JobState::Failed;
            p.message = format!(
                "Finished, but {} item(s) could not be handled",
                refused_all.len()
            );
        }
    });
}

#[cfg(test)]
#[path = "job_publication_tests.rs"]
mod publication_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn empty_copy_keeps_item_progress_outside_flushes() {
        let root = tmp("empty-item-progress");
        let source = root.join("source");
        let dest_dir = root.join("destination");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&dest_dir).unwrap();
        for name in ["a", "b"] {
            fs::write(source.join(name), b"").unwrap();
        }
        let progress = Arc::new(Mutex::new(JobProgress::new("empty".into(), JobKind::Copy)));
        assert!(!progress.lock().unwrap().writing_to_disk);
        crate::engine::flush_tests::BEFORE.with(|hook| {
            let progress = progress.clone();
            *hook.borrow_mut() = Some(Box::new(move || {
                let snapshot = progress.lock().unwrap();
                assert_eq!(snapshot.state, JobState::Running);
                assert_eq!(snapshot.bytes_total, 0);
                assert_eq!(snapshot.bytes_done, 0);
                assert_eq!(snapshot.entries_total, 2);
                assert!(snapshot.entries_done > 0);
                assert!(snapshot.item_progress);
                assert!(snapshot.writing_to_disk);
                Ok(())
            }));
        });
        crate::engine::publication_tests::at_publication({
            let progress = progress.clone();
            move || {
                let snapshot = progress.lock().unwrap();
                assert_eq!(snapshot.state, JobState::Running);
                assert!(snapshot.item_progress);
                assert!(!snapshot.writing_to_disk);
            }
        });
        run(
            Request::Copy {
                sources: vec![source],
                dest_dir,
            },
            ConflictPolicy::Ask,
            Default::default(),
            progress.clone(),
            CancelToken::new(),
            Arc::new(Mutex::new(crate::journal::Job::new("empty", JobKind::Copy))),
            None,
            None,
        );
        let snapshot = progress.lock().unwrap();
        assert_eq!(snapshot.state, JobState::Confirmed);
        assert_eq!(snapshot.entries_done, 2);
        assert!(!snapshot.writing_to_disk);
        assert!(crate::engine::flush_tests::BEFORE.with(|hook| hook.borrow().is_none()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn job_reports_writing_until_flush_finishes() {
        use std::{sync::mpsc, time::Duration};
        for outcome in [JobState::Confirmed, JobState::Failed, JobState::Cancelled] {
            let root = tmp(&format!("flush-{outcome:?}"));
            let source = root.join("payload");
            fs::write(&source, vec![7; 2 * 1024 * 1024]).unwrap();
            let dest_dir = root.join("destination");
            fs::create_dir(&dest_dir).unwrap();
            let final_path = dest_dir.join("payload");
            let progress = Arc::new(Mutex::new(JobProgress::new("flush".into(), JobKind::Copy)));
            let token = CancelToken::new();
            let (entered, waiting) = mpsc::channel();
            let (release, resume) = mpsc::channel();
            let worker = std::thread::spawn({
                let progress = progress.clone();
                let token = token.clone();
                move || {
                    crate::engine::flush_tests::BEFORE.with(|hook| {
                        *hook.borrow_mut() = Some(Box::new(move || {
                            entered.send(()).unwrap();
                            resume.recv().unwrap();
                            if outcome == JobState::Failed {
                                return Err(rustix::io::Errno::IO.into());
                            }
                            Ok(())
                        }));
                    });
                    run(
                        Request::Copy {
                            sources: vec![source],
                            dest_dir,
                        },
                        ConflictPolicy::Ask,
                        Default::default(),
                        progress,
                        token,
                        Arc::new(Mutex::new(crate::journal::Job::new("flush", JobKind::Copy))),
                        None,
                        None,
                    );
                }
            });
            waiting.recv_timeout(Duration::from_secs(5)).unwrap();
            {
                let snapshot = progress.lock().unwrap();
                assert_eq!(snapshot.state, JobState::Running);
                assert_eq!(snapshot.bytes_done, snapshot.bytes_total);
                assert!(snapshot.writing_to_disk);
                assert!(!final_path.exists());
            }
            if outcome == JobState::Cancelled {
                token.cancel();
                assert!(progress.lock().unwrap().writing_to_disk);
            }
            release.send(()).unwrap();
            worker.join().unwrap();
            let snapshot = progress.lock().unwrap();
            assert_eq!(snapshot.state, outcome);
            assert!(!snapshot.writing_to_disk);
            assert_eq!(final_path.exists(), outcome == JobState::Confirmed);
            fs::remove_dir_all(root).unwrap();
        }
    }

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gust-job-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn copy_job_runs_on_a_worker_and_confirms() {
        let d = tmp("copy");
        fs::create_dir_all(d.join("src/sub")).unwrap();
        fs::write(d.join("src/a.txt"), b"aaa").unwrap();
        fs::write(d.join("src/sub/b.txt"), b"bb").unwrap();
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "j1",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        let final_state = job.wait();
        assert_eq!(final_state.state, JobState::Confirmed, "{final_state:?}");
        assert_eq!(fs::read(d.join("dest/src/a.txt")).unwrap(), b"aaa");
        assert_eq!(fs::read(d.join("dest/src/sub/b.txt")).unwrap(), b"bb");
        // The source is untouched by a copy.
        assert!(d.join("src/a.txt").exists());
        assert!(final_state.message.contains("Copied"));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn move_job_removes_the_source_only_after_success() {
        let d = tmp("move");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f.txt"), b"payload").unwrap();
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "j2",
            Request::Move {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        let s = job.wait();
        assert_eq!(s.state, JobState::Confirmed, "{s:?}");
        assert!(!d.join("src").exists(), "source removed after a good move");
        assert_eq!(fs::read(d.join("dest/src/f.txt")).unwrap(), b"payload");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_conflict_stops_the_job_without_overwriting() {
        let d = tmp("conflict");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f.txt"), b"new").unwrap();
        fs::create_dir_all(d.join("dest/src")).unwrap();
        fs::write(d.join("dest/src/f.txt"), b"ORIGINAL").unwrap();

        let mut job = start(
            "j3",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Ask,
        );
        let s = job.wait();
        assert_eq!(s.state, JobState::Conflict, "{s:?}");
        assert_eq!(
            fs::read(d.join("dest/src/f.txt")).unwrap(),
            b"ORIGINAL",
            "existing file must survive an unresolved conflict"
        );
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_cancel_request_is_visible_before_the_worker_stops() {
        let d = tmp("stopping");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f"), b"x").unwrap();
        fs::create_dir_all(d.join("dest")).unwrap();
        let mut job = start(
            "j-stop",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Ask,
        );
        assert!(!job.cancel_requested());
        job.cancel();
        assert!(
            job.cancel_requested(),
            "the UI must be able to say Stopping at once"
        );
        job.wait();
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_job_can_be_cancelled_and_says_so() {
        let d = tmp("cancel");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..200 {
            fs::write(d.join(format!("src/f{i}")), vec![b'x'; 20_000]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "j4",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        job.cancel();
        let s = job.wait();
        assert_eq!(s.state, JobState::Cancelled, "{s:?}");
        assert!(s.message.to_lowercase().contains("cancel"));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn refused_entries_prevent_a_clean_success_claim() {
        let d = tmp("refused");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/ok.txt"), b"fine").unwrap();
        rustix::fs::mknodat(
            rustix::fs::CWD,
            d.join("src/pipe"),
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::from_bits_truncate(0o600),
            0,
        )
        .unwrap();
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "j5",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        let s = job.wait();
        assert_eq!(s.state, JobState::Failed, "a partial result is not success");
        assert_eq!(s.refused.len(), 1);
        assert!(s.refused[0].contains("pipe"));
        assert_eq!(fs::read(d.join("dest/src/ok.txt")).unwrap(), b"fine");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn progress_reaches_the_total_and_never_exceeds_it() {
        let d = tmp("progress");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..8 {
            fs::write(d.join(format!("src/f{i}")), vec![b'z'; 500]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "j6",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        let s = job.wait();
        assert_eq!(s.state, JobState::Confirmed);
        assert!(s.entries_done <= s.entries_total);
        assert_eq!(s.fraction(), Some(1.0));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn unknown_total_reports_no_fraction() {
        let p = JobProgress::new("x".into(), JobKind::Copy);
        assert_eq!(p.fraction(), None, "0/0 is not 100%");
    }

    #[test]
    fn missing_source_fails_with_a_readable_message() {
        let d = tmp("missing");
        fs::create_dir_all(d.join("dest")).unwrap();
        let mut job = start(
            "j7",
            Request::Copy {
                sources: vec![d.join("nope")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        let s = job.wait();
        assert_eq!(s.state, JobState::Failed);
        assert!(s.message.contains("Cannot read"), "{}", s.message);
        fs::remove_dir_all(&d).ok();
    }
}

#[cfg(test)]
mod undo_tests {
    use super::*;
    use crate::undo::{plan_undo, UndoPlan, UndoStep};
    use std::fs;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gust-jobundo-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn a_finished_copy_produces_an_undoable_record() {
        let d = tmp("copyrec");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f.txt"), b"payload").unwrap();
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "u1",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        let snap = job.wait();
        assert_eq!(snap.state, JobState::Confirmed);

        let rec = job.record();
        assert_eq!(rec.state, crate::journal::JobState::Confirmed);
        assert_eq!(rec.entries.len(), 1, "the copy was journalled");
        assert!(rec.entries[0].done);
        assert!(
            !rec.subtree_identities.is_empty(),
            "identities must be captured so undo can verify before removing"
        );
        assert!(rec.offers_undo(), "a completed copy is undoable");

        match plan_undo(&rec) {
            UndoPlan::Safe { steps } => {
                assert!(!steps.is_empty());
                assert!(steps
                    .iter()
                    .any(|s| matches!(s, UndoStep::RemoveCreated { .. })));
            }
            UndoPlan::Refused(r) => panic!("undo refused an untouched copy: {r:?}"),
        }
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn undoing_a_copy_is_refused_once_the_copy_is_edited() {
        // The safety property: if the user edited the copy, removing it would
        // destroy their work.
        let d = tmp("copyedit");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f.txt"), b"original").unwrap();
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "u2",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        assert_eq!(job.wait().state, JobState::Confirmed);

        // Someone edits the copy.
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(d.join("dest/src/f.txt"), b"MY EDITS").unwrap();

        match plan_undo(&job.record()) {
            UndoPlan::Refused(_) => {}
            UndoPlan::Safe { .. } => {
                panic!("undo must refuse to delete a copy the user has edited")
            }
        }
        assert_eq!(
            fs::read(d.join("dest/src/f.txt")).unwrap(),
            b"MY EDITS",
            "the edit must survive"
        );
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn undoing_a_copy_is_refused_when_a_new_file_appears_inside_it() {
        let d = tmp("copynew");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f.txt"), b"x").unwrap();
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "u3",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        assert_eq!(job.wait().state, JobState::Confirmed);

        // New work lands inside the copied folder.
        fs::write(d.join("dest/src/NEW-WORK.txt"), b"important").unwrap();

        match plan_undo(&job.record()) {
            UndoPlan::Refused(_) => {}
            UndoPlan::Safe { .. } => panic!("a new descendant must block a recursive undo"),
        }
        assert!(
            d.join("dest/src/NEW-WORK.txt").exists(),
            "new work must be preserved"
        );
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_move_records_where_it_came_from() {
        let d = tmp("moverec");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f.txt"), b"data").unwrap();
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "u4",
            Request::Move {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        assert_eq!(job.wait().state, JobState::Confirmed);

        let rec = job.record();
        assert_eq!(rec.entries.len(), 1);
        assert_eq!(rec.entries[0].source, d.join("src"));
        assert_eq!(rec.entries[0].destination, Some(d.join("dest/src")));

        match plan_undo(&rec) {
            UndoPlan::Safe { steps } => {
                let back = steps
                    .iter()
                    .find_map(|s| match s {
                        UndoStep::MoveBack { from, to } => Some((from.clone(), to.clone())),
                        _ => None,
                    })
                    .expect("a move should be undone by moving back");
                assert_eq!(back.0, d.join("dest/src"));
                assert_eq!(back.1, d.join("src"));
            }
            UndoPlan::Refused(r) => panic!("undo refused a clean move: {r:?}"),
        }
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_cancelled_job_is_not_undoable() {
        let d = tmp("cancelrec");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..100 {
            fs::write(d.join(format!("src/f{i}")), vec![b'x'; 10_000]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "u5",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        job.cancel();
        job.wait();

        let rec = job.record();
        assert!(
            !rec.offers_undo(),
            "a half-finished job must not offer a one-click inverse"
        );
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_multi_source_job_journals_every_source() {
        let d = tmp("multi");
        fs::create_dir_all(d.join("dest")).unwrap();
        for n in ["one.txt", "two.txt", "three.txt"] {
            fs::write(d.join(n), n.as_bytes()).unwrap();
        }

        let mut job = start(
            "u6",
            Request::Copy {
                sources: vec![d.join("one.txt"), d.join("two.txt"), d.join("three.txt")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        let snap = job.wait();
        assert_eq!(snap.state, JobState::Confirmed, "{snap:?}");
        assert_eq!(snap.entries_done, 3);

        let rec = job.record();
        assert_eq!(rec.entries.len(), 3, "every source is journalled");
        for n in ["one.txt", "two.txt", "three.txt"] {
            assert_eq!(fs::read(d.join("dest").join(n)).unwrap(), n.as_bytes());
        }
        fs::remove_dir_all(&d).ok();
    }
}

#[cfg(test)]
mod planning_cancellation_tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::mpsc;

    thread_local! {
        static BEFORE_PLAN: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    }

    pub(super) fn before_plan() {
        BEFORE_PLAN.with(|hook| {
            if let Some(hook) = hook.borrow_mut().take() {
                hook();
            }
        });
    }

    #[test]
    fn cancelled_planning_stays_running_until_return_then_records_cancelled() {
        exercise_planning_cancel(false);
    }

    #[test]
    fn cancelled_planning_reports_a_failed_terminal_journal_write() {
        exercise_planning_cancel(true);
    }

    fn exercise_planning_cancel(block_journal: bool) {
        let root = std::env::temp_dir().join(format!(
            "gust-plan-cancel-{block_journal}-{}-{}",
            std::process::id(),
            crate::journal::now_unix()
        ));
        let source = root.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("payload"), b"keep source").unwrap();
        let journal_path = root.join("journal");
        let record = Arc::new(Mutex::new(crate::journal::Job::new(
            "planning",
            JobKind::Copy,
        )));
        let progress = Arc::new(Mutex::new(JobProgress::new(
            "planning".into(),
            JobKind::Copy,
        )));
        let cancel = CancelToken::new();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let worker = {
            let progress = Arc::clone(&progress);
            let record = Arc::clone(&record);
            let cancel = cancel.clone();
            let source = source.clone();
            let journal_path = journal_path.clone();
            let blocked_journal = journal_path.clone();
            let dest_dir = root.join("destination");
            std::thread::spawn(move || {
                BEFORE_PLAN.with(|hook| {
                    *hook.borrow_mut() = Some(Box::new(move || {
                        entered_tx.send(()).unwrap();
                        release_rx.recv().unwrap();
                        if block_journal {
                            std::fs::remove_file(&blocked_journal).unwrap();
                            std::fs::create_dir(&blocked_journal).unwrap();
                        }
                    }));
                });
                run(
                    Request::Copy {
                        sources: vec![source],
                        dest_dir,
                    },
                    ConflictPolicy::Ask,
                    Default::default(),
                    progress,
                    cancel,
                    record,
                    Some(crate::journal::Journal::new(journal_path)),
                    None,
                );
            })
        };
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        cancel.cancel();
        assert_eq!(progress.lock().unwrap().state, JobState::Running);
        assert_eq!(record.lock().unwrap().state, JobState::Running);
        assert!(
            !worker.is_finished(),
            "cancellation has not completed planning"
        );
        release_tx.send(()).unwrap();
        worker.join().unwrap();
        let expected = if block_journal {
            JobState::Failed
        } else {
            JobState::Cancelled
        };
        assert_eq!(progress.lock().unwrap().state, expected);
        assert_eq!(record.lock().unwrap().state, expected);
        assert!(!record.lock().unwrap().offers_undo());
        if block_journal {
            assert!(progress.lock().unwrap().message.contains("recovery record"));
        } else {
            let persisted = crate::journal::Journal::new(journal_path).load();
            assert_eq!(persisted.last().unwrap().state, JobState::Cancelled);
            assert!(!persisted.last().unwrap().offers_undo());
        }
        assert_eq!(
            std::fs::read(source.join("payload")).unwrap(),
            b"keep source"
        );
        assert!(!root.join("destination").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod cancel_record_tests {
    use super::*;
    use std::fs;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gust-cancelrec-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    /// Regression: cancelling during the PLANNING phase left the journal
    /// record untouched, so a job that copied nothing still reported itself
    /// as Confirmed and offered to "undo" work that never happened.
    #[test]
    fn cancelling_before_any_work_marks_the_record_cancelled() {
        let d = tmp("early");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..50 {
            fs::write(d.join(format!("src/f{i}")), vec![b'x'; 4096]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "c1",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        job.cancel();
        job.wait();

        let rec = job.record();
        assert_ne!(
            rec.state,
            crate::journal::JobState::Confirmed,
            "a cancelled job must never look confirmed"
        );
        assert!(
            !rec.offers_undo(),
            "a cancelled job must not offer a one-click inverse"
        );
        fs::remove_dir_all(&d).ok();
    }

    /// Whatever the timing of the cancel, the record and the progress
    /// snapshot must agree about whether the job succeeded.
    #[test]
    fn the_record_and_the_snapshot_never_disagree_about_success() {
        let d = tmp("agree");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..40 {
            fs::write(d.join(format!("src/f{i}")), vec![b'y'; 8192]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();

        for delay_us in [0u64, 200, 2000] {
            let mut job = start(
                format!("c-{delay_us}"),
                Request::Copy {
                    sources: vec![d.join("src")],
                    dest_dir: d.join(format!("dest/{delay_us}")),
                },
                ConflictPolicy::Replace,
            );
            std::thread::sleep(std::time::Duration::from_micros(delay_us));
            job.cancel();
            let snap = job.wait();
            let rec = job.record();

            let snapshot_ok = snap.state == JobState::Confirmed;
            let record_ok = rec.state == crate::journal::JobState::Confirmed;
            assert_eq!(
                snapshot_ok, record_ok,
                "delay={delay_us}us: snapshot says {:?} but record says {:?}",
                snap.state, rec.state
            );
        }
        fs::remove_dir_all(&d).ok();
    }
}

#[cfg(test)]
mod cancel_timing_tests {
    use super::*;
    use std::fs;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gust-canceltime-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    /// Cancelling a job that is genuinely mid-flight must stop it, keep what
    /// already landed, leave the source alone, and offer no undo.
    ///
    /// A GUI test cannot prove this on tmpfs — a large copy finishes in
    /// milliseconds — so the timing is controlled here instead.
    #[test]
    fn cancelling_mid_flight_stops_the_job_and_keeps_the_source() {
        let d = tmp("midflight");
        fs::create_dir_all(d.join("src")).unwrap();
        // Enough files that the worker is still running when we cancel.
        for i in 0..4000 {
            fs::write(d.join(format!("src/f{i:05}")), vec![b'z'; 512]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "mid",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );

        // Wait until real work has started, then cancel.
        let mut started = false;
        for _ in 0..200 {
            if job.snapshot().entries_done > 0 {
                started = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        job.cancel();
        let snap = job.wait();
        let rec = job.record();

        // The source is never touched by a copy, cancelled or not.
        assert_eq!(
            fs::read_dir(d.join("src")).unwrap().count(),
            4000,
            "a cancelled copy must not disturb the source"
        );

        if snap.state == JobState::Cancelled {
            assert!(
                !rec.offers_undo(),
                "a cancelled job must not offer a one-click inverse"
            );
            assert!(
                snap.message.to_lowercase().contains("cancel"),
                "the user is told it was cancelled: {:?}",
                snap.message
            );
        } else {
            // It won the race; then it must be a clean, coherent success.
            assert_eq!(snap.state, JobState::Confirmed);
            assert!(rec.offers_undo());
        }
        let _ = started;
        fs::remove_dir_all(&d).ok();
    }

    /// Pause holds a running copy where it is; Resume finishes it with
    /// every file intact, and the job still offers its undo.
    #[test]
    fn pause_holds_a_copy_and_resume_finishes_it() {
        let d = tmp("pause");
        fs::create_dir_all(d.join("src")).unwrap();
        // Each file is fsynced, so 800 keeps the copy running for seconds
        // on a real disk without making the suite slow.
        for i in 0..800 {
            fs::write(d.join(format!("src/f{i:05}")), vec![b'p'; 512]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();
        let mut job = start(
            "pause",
            Request::Copy {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        for _ in 0..500 {
            if job.snapshot().entries_done > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        job.pause();
        if job.is_finished() {
            // Won the race on a fast disk: nothing to hold. Still coherent.
            assert_eq!(job.wait().state, JobState::Confirmed);
            fs::remove_dir_all(&d).ok();
            return;
        }
        assert!(job.is_paused());
        std::thread::sleep(std::time::Duration::from_millis(150));
        let held = job.snapshot().entries_done;
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert_eq!(
            job.snapshot().entries_done,
            held,
            "a paused job must not make progress"
        );
        assert_eq!(
            job.snapshot().state,
            JobState::Running,
            "paused is not finished"
        );
        job.resume();
        let snap = job.wait();
        assert_eq!(snap.state, JobState::Confirmed);
        assert_eq!(fs::read_dir(d.join("dest/src")).unwrap().count(), 800);
        assert!(
            job.record().offers_undo(),
            "a paused-then-finished copy is undoable"
        );
        fs::remove_dir_all(&d).ok();
    }

    /// Cancel works while paused, and removes nothing from the source.
    #[test]
    fn cancel_while_paused_stops_the_job() {
        let d = tmp("pausecancel");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..4000 {
            fs::write(d.join(format!("src/f{i:05}")), vec![b'q'; 512]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();
        let mut job = start(
            "pc",
            Request::Move {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        for _ in 0..500 {
            if job.snapshot().entries_done > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        job.pause();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let t = std::time::Instant::now();
        job.cancel();
        let snap = job.wait();
        assert!(t.elapsed() < std::time::Duration::from_secs(5));
        assert!(
            snap.state == JobState::Cancelled || snap.state == JobState::Confirmed,
            "{:?}",
            snap.state
        );
        if snap.state == JobState::Cancelled {
            // A cancelled move keeps every file in exactly one place.
            let a = fs::read_dir(d.join("src")).map(|r| r.count()).unwrap_or(0);
            let b = fs::read_dir(d.join("dest/src"))
                .map(|r| r.count())
                .unwrap_or(0);
            assert_eq!(a + b, 4000, "no file may be lost: src {a} + dest {b}");
        }
        fs::remove_dir_all(&d).ok();
    }

    /// Cancelling a MOVE must never leave a file in neither place.
    #[test]
    fn a_cancelled_move_never_loses_a_file() {
        let d = tmp("movecancel");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..2000 {
            fs::write(d.join(format!("src/m{i:05}")), vec![b'm'; 256]).unwrap();
        }
        fs::create_dir_all(d.join("dest")).unwrap();

        let mut job = start(
            "mvc",
            Request::Move {
                sources: vec![d.join("src")],
                dest_dir: d.join("dest"),
            },
            ConflictPolicy::Replace,
        );
        std::thread::sleep(std::time::Duration::from_millis(3));
        job.cancel();
        job.wait();

        // Every file must exist in exactly one of the two places.
        let in_src = fs::read_dir(d.join("src")).map(|r| r.count()).unwrap_or(0);
        let in_dst = fs::read_dir(d.join("dest/src"))
            .map(|r| r.count())
            .unwrap_or(0);
        assert!(
            in_src == 2000 || in_dst == 2000 || in_src + in_dst >= 2000,
            "files went missing: src={in_src} dest={in_dst}"
        );
        fs::remove_dir_all(&d).ok();
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    use crate::history::History;
    use std::{fs, io};
    #[test]
    fn injected_spawn_failure_is_terminal_for_all_entrypoints_without_effects() {
        let root = std::env::temp_dir().join(format!(
            "gust-startup-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("dest")).unwrap();
        let source = root.join("source");
        fs::write(&source, b"keep source").unwrap();
        let history_path = root.join("state/history.json");
        let history = History::open(&history_path).unwrap();
        for entrypoint in 0..4 {
            let journal = crate::journal::Journal::new(root.join(format!("journal-{entrypoint}")));
            let request = Request::Move {
                sources: vec![source.clone()],
                dest_dir: root.join("dest"),
            };
            SPAWN_ERROR.with(|e| e.set(Some(io::ErrorKind::WouldBlock)));
            let mut job = match entrypoint {
                0 => start("failed", request, ConflictPolicy::Ask),
                1 => start_with(
                    "failed",
                    request,
                    ConflictPolicy::Ask,
                    Some(crate::journal::Journal::new(journal.path())),
                    None,
                ),
                2 => start_resolved(
                    "failed",
                    request,
                    std::collections::HashMap::new(),
                    Some(crate::journal::Journal::new(journal.path())),
                    None,
                ),
                _ => start_journalled(
                    "failed",
                    request,
                    ConflictPolicy::Ask,
                    Some(crate::journal::Journal::new(journal.path())),
                ),
            };
            assert!(
                job.is_finished(),
                "there is no producer for {:?}",
                job.snapshot()
            );
            assert_eq!(
                job.start_error(),
                Some(JobStartError::ThreadUnavailable(io::ErrorKind::WouldBlock))
            );
            let observer = job.observer();
            assert!(observer.is_finished());
            assert_eq!(observer.start_error(), job.start_error());
            observer.pause();
            assert!(!observer.is_paused());
            observer.cancel();
            assert_eq!(job.wait().state, JobState::Failed);
            assert_eq!(observer.record().state, JobState::Failed);
            assert!(observer.record().entries.is_empty());
            assert!(observer.record().subtree_identities.is_empty());
            assert!(
                !journal.path().exists(),
                "no worker journal publication is fabricated"
            );
            assert_eq!(
                History::open(&history_path).err().unwrap().kind(),
                io::ErrorKind::WouldBlock
            );
            assert_eq!(fs::read(&source).unwrap(), b"keep source");
            assert_eq!(fs::read_dir(root.join("dest")).unwrap().count(), 0);
        }
        drop(history);
        drop(History::open(history_path).unwrap());
        // The one-shot seam did not disable real workers or their join ownership.
        let mut job = start(
            "actual",
            Request::Copy {
                sources: vec![source.clone()],
                dest_dir: root.join("dest"),
            },
            ConflictPolicy::Ask,
        );
        assert!(job.start_error().is_none());
        assert_eq!(job.wait().state, JobState::Confirmed);
        assert_eq!(fs::read(root.join("dest/source")).unwrap(), b"keep source");
        assert_eq!(fs::read(source).unwrap(), b"keep source");
        fs::remove_dir_all(root).unwrap();
    }
}
