//! Recursive copy and move, anchored to held directory descriptors.
//!
//! Every level of the walk is entered with `openat(..., O_NOFOLLOW)` from its
//! parent's descriptor, so a directory swapped mid-operation cannot redirect
//! the traversal (DESIGN.md §6). Nothing here resolves a path string twice.

use crate::anchor::{mount_id, resolve_parent, CopyMount, DirHandle, FileIdentity};
use crate::engine::{
    classify, copy_symlink_with_policy, during_flush, flush, open_regular_source, stage_open_file,
    stage_regular_file_cached, BatchCopy, FileClass, OpError, OpResult, Staged, Transfer,
};
use crate::journal::ConflictPolicy;
use gust_core::lister::CancelToken;
use rustix::fs::Mode;
use std::collections::{BTreeMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Depth limit for a recursive operation. Deep enough for any real tree,
/// shallow enough that a pathological one cannot exhaust descriptors.
pub const MAX_DEPTH: usize = 64;

/// What a recursive walk found, before anything is written.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Plan {
    /// Directories to create, parents first.
    pub dirs: Vec<PathBuf>,
    /// Regular files to copy, with their sizes.
    pub files: Vec<(PathBuf, u64)>,
    /// Symlinks to recreate.
    pub symlinks: Vec<PathBuf>,
    /// Entries refused by policy, with the reason. Always shown, never hidden.
    pub refused: Vec<(PathBuf, String)>,
    pub total_bytes: u64,
}

impl Plan {
    pub fn entry_count(&self) -> usize {
        self.dirs.len() + self.files.len() + self.symlinks.len()
    }
}

/// Walk a source tree and decide what would be done — without writing.
///
/// Paths in the returned plan are RELATIVE to the source root, so the caller
/// can join them onto a destination without re-resolving the source.
pub fn plan_tree(src_root: &Path, cancel: &CancelToken) -> OpResult<Plan> {
    let mut plan = Plan::default();
    let (parent, name) = resolve_parent(src_root)?;
    let st = parent.stat_child(&name)?;

    match classify(&st) {
        FileClass::Regular => {
            plan.files.push((PathBuf::from(&name), st.st_size as u64));
            plan.total_bytes += st.st_size as u64;
            return Ok(plan);
        }
        FileClass::Symlink => {
            plan.symlinks.push(PathBuf::from(&name));
            return Ok(plan);
        }
        FileClass::Special => {
            return Err(OpError::Refused(
                "special file (FIFO/socket/device) is not copied".into(),
            ))
        }
        FileClass::Directory => {}
    }

    let root = parent.open_child_dir(&name)?;
    walk(&root, PathBuf::new(), 0, &mut plan, cancel)?;
    Ok(plan)
}

fn walk(
    dir: &DirHandle,
    rel: PathBuf,
    depth: usize,
    plan: &mut Plan,
    cancel: &CancelToken,
) -> OpResult<()> {
    if cancel.checkpoint() {
        return Err(OpError::Cancelled);
    }
    if depth >= MAX_DEPTH {
        plan.refused
            .push((rel, format!("deeper than {MAX_DEPTH} levels")));
        return Ok(());
    }

    for (name, st) in read_dir_at(dir)? {
        if cancel.checkpoint() {
            return Err(OpError::Cancelled);
        }
        let child_rel = rel.join(&name);
        match classify(&st) {
            FileClass::Directory => {
                plan.dirs.push(child_rel.clone());
                // NOFOLLOW at every level: this is the anchoring guarantee.
                match dir.open_child_dir(&name) {
                    Ok(sub) => walk(&sub, child_rel, depth + 1, plan, cancel)?,
                    Err(e) => plan.refused.push((child_rel, format!("{e}"))),
                }
            }
            FileClass::Regular => {
                let size = st.st_size as u64;
                plan.files.push((child_rel, size));
                plan.total_bytes = plan.total_bytes.saturating_add(size);
            }
            FileClass::Symlink => plan.symlinks.push(child_rel),
            FileClass::Special => plan.refused.push((
                child_rel,
                "special file (FIFO/socket/device) is not copied".into(),
            )),
        }
    }
    Ok(())
}

/// List a directory through its descriptor, without re-resolving its path.
fn read_dir_at(dir: &DirHandle) -> OpResult<Vec<(OsString, rustix::fs::Stat)>> {
    // Duplicate the fd: reading the directory consumes its offset, and the
    // handle is reused afterwards for openat.
    let dup = rustix::io::dup(dir.as_fd())?;
    let mut out = Vec::new();
    let iter = rustix::fs::Dir::read_from(&dup)?;
    for entry in iter {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_bytes() == b"." || name.to_bytes() == b".." {
            continue;
        }
        let name =
            OsString::from(std::os::unix::ffi::OsStrExt::from_bytes(name.to_bytes()) as &OsStr);
        match dir.stat_child(&name) {
            Ok(st) => out.push((name, st)),
            Err(_) => continue, // vanished mid-walk; skip rather than fail all
        }
    }
    Ok(out)
}

/// Progress callback: (entries done, entries total, bytes done, bytes total).
pub type ProgressFn<'a> = &'a mut dyn FnMut(usize, usize, u64, u64);

/// Copy a whole tree. Directories are created before their contents, and a
/// per-entry failure is recorded without aborting unrelated work.
pub fn copy_tree(
    src_root: &Path,
    dst_root: &Path,
    policy: ConflictPolicy,
    cancel: &CancelToken,
    progress: ProgressFn<'_>,
) -> OpResult<Plan> {
    copy_tree_opts(src_root, dst_root, policy, cancel, progress, false)
}

/// [`copy_tree`], optionally writing every name inside the tree under its
/// FAT-safe spelling (`fat::safe_rel`), for a FAT destination.
pub fn copy_tree_opts(
    src_root: &Path,
    dst_root: &Path,
    policy: ConflictPolicy,
    cancel: &CancelToken,
    progress: ProgressFn<'_>,
    fat_names: bool,
) -> OpResult<Plan> {
    copy_tree_with_sources(
        src_root,
        dst_root,
        &mut Transfer::Copy(policy),
        cancel,
        progress,
        fat_names,
        &mut crate::source_read::LocalMounts::default(),
        &mut |_| {},
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_tree_with_sources(
    src_root: &Path,
    dst_root: &Path,
    transfer: &mut Transfer,
    cancel: &CancelToken,
    progress: ProgressFn<'_>,
    fat_names: bool,
    sources: &mut crate::source_read::LocalMounts,
    on_flush: &mut dyn FnMut(bool),
) -> OpResult<Plan> {
    let plan = plan_tree(src_root, cancel)?;
    let out = |rel: &Path| -> PathBuf {
        if fat_names {
            dst_root.join(crate::fat::safe_rel(rel))
        } else {
            dst_root.join(rel)
        }
    };

    let src_is_dir = {
        let (p, n) = resolve_parent(src_root)?;
        classify(&p.stat_child(&n)?) == FileClass::Directory
    };

    // KeepBoth means "never onto an existing name". The job picks a free
    // name before calling; an occupied root here is somebody else's.
    if transfer.policy() == ConflictPolicy::KeepBoth {
        let (p, n) = resolve_parent(dst_root)?;
        if p.stat_child(&n).is_ok() {
            return Err(OpError::Conflict(dst_root.to_path_buf()));
        }
    }

    let total = plan.entry_count();
    let mut done = 0usize;
    let mut bytes_done = 0u64;
    progress(done, total, bytes_done, plan.total_bytes);

    if src_is_dir {
        // Create the destination root itself, then mirror the tree.
        create_dir_anchored(dst_root, transfer)?;
        for rel in &plan.dirs {
            if cancel.checkpoint() {
                return Err(OpError::Cancelled);
            }
            create_dir_anchored(&out(rel), transfer)?;
            done += 1;
            progress(done, total, bytes_done, plan.total_bytes);
        }
        let mut counters = TreeTransfer {
            transfer,
            done,
            bytes_done,
            total,
            total_bytes: plan.total_bytes,
            progress,
            on_flush,
        };
        let reserved = plan
            .files
            .iter()
            .map(|(rel, _)| rel)
            .chain(&plan.symlinks)
            .filter_map(|rel| rel.file_name())
            .filter(|name| {
                name.as_encoded_bytes()
                    .get(..14)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b".gust-staging-"))
            })
            .filter_map(|name| out(Path::new(name)).file_name().map(OsStr::to_os_string))
            .map(|mut name| {
                if fat_names {
                    name.make_ascii_lowercase();
                }
                name
            })
            .collect::<HashSet<_>>();
        copy_tree_files(
            src_root,
            &out,
            &plan.files,
            cancel,
            sources,
            &mut counters,
            &reserved,
        )?;
        done = counters.done;
        bytes_done = counters.bytes_done;
        for rel in &plan.symlinks {
            if cancel.checkpoint() {
                return Err(OpError::Cancelled);
            }
            let (sd, sn) = resolve_parent(&src_root.join(rel))?;
            let (dd, dn) = resolve_parent(&out(rel))?;
            copy_symlink_with_policy(&sd, &sn, &dd, &dn, transfer)?;
            done += 1;
            progress(done, total, bytes_done, plan.total_bytes);
        }
    } else {
        // Single file or symlink.
        let (sd, sn) = resolve_parent(src_root)?;
        let (dd, dn) = resolve_parent(dst_root)?;
        let st = sd.stat_child(&sn)?;
        match classify(&st) {
            FileClass::Symlink => copy_symlink_with_policy(&sd, &sn, &dd, &dn, transfer)?,
            _ => {
                if let Some(staged) = stage_regular_file_cached(
                    &sd,
                    &sn,
                    &dd,
                    &dn,
                    transfer,
                    cancel,
                    &mut |w| progress(0, total.max(1), w, plan.total_bytes),
                    true,
                    sources,
                    on_flush,
                )? {
                    transfer.remember(&dd, &dn, staged.identity);
                    staged.commit(&dd, &dn)?;
                }
                bytes_done = st.st_size as u64;
            }
        }
        done = 1;
        progress(done, total.max(1), bytes_done, plan.total_bytes);
    }

    Ok(plan)
}

/// Keep the work and open descriptors bounded even on a large local tree.
const BATCH_FILES: usize = 8192;
const BATCH_BYTES: u64 = 256 * 1024 * 1024;
const BATCH_TIME: Duration = Duration::from_secs(1);

#[cfg(test)]
thread_local! {
    static TEST_BATCH_LIMIT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

fn batch_file_limit() -> usize {
    #[cfg(test)]
    if let Some(limit) = TEST_BATCH_LIMIT.get() {
        return limit;
    }
    use rustix::process::{getrlimit, Resource};
    let limit = getrlimit(Resource::Nofile).current.unwrap_or(u64::MAX);
    // Each pending file holds a source, a destination directory and a stage.
    // Leave room for another transfer, the GUI and the remaining copy I/O.
    (limit.saturating_sub(64) / 6).clamp(1, BATCH_FILES as u64) as usize
}

fn batch_durability() -> bool {
    std::env::var_os("GUST_FSYNC_PER_FILE").is_none()
}

struct TreeTransfer<'a> {
    transfer: &'a mut Transfer,
    done: usize,
    bytes_done: u64,
    total: usize,
    total_bytes: u64,
    progress: ProgressFn<'a>,
    on_flush: &'a mut dyn FnMut(bool),
}

impl TreeTransfer<'_> {
    fn transferred(&mut self, size: u64) {
        self.done += 1;
        self.bytes_done = self.bytes_done.saturating_add(size);
        (self.progress)(self.done, self.total, self.bytes_done, self.total_bytes);
    }

    fn report_bytes(&mut self, written: u64) {
        (self.progress)(
            self.done,
            self.total,
            self.bytes_done.saturating_add(written),
            self.total_bytes,
        );
    }
}

#[derive(Default)]
struct CopyBatch {
    mount: Option<CopyMount>,
    queued: Vec<(BatchCopy, u64)>,
    queued_bytes: u64,
    queued_since: Option<Instant>,
    receipts: Vec<Staged>,
    published_parent: Option<Rc<DirHandle>>,
}

impl CopyBatch {
    fn push(&mut self, copy: BatchCopy, size: u64, planned_size: u64) {
        self.queued_since.get_or_insert_with(Instant::now);
        self.queued_bytes = self.queued_bytes.saturating_add(size);
        self.queued.push((copy, planned_size));
    }

    fn flush_names(&mut self, on_flush: &mut dyn FnMut(bool)) -> OpResult<()> {
        if !self.receipts.is_empty() {
            during_flush(on_flush, || {
                if let Some(parent) = &self.published_parent {
                    flush(|| rustix::fs::fsync(parent.as_fd()))
                } else {
                    flush(|| self.mount.as_ref().unwrap().sync())
                }
            })?;
            self.release_receipts();
        }
        Ok(())
    }

    fn release_receipts(&mut self) {
        self.published_parent = None;
        for receipt in self.receipts.drain(..) {
            receipt.release_published();
        }
    }

    fn copy(
        &mut self,
        claims: Option<&crate::staging::ClaimBatch>,
        cancel: &CancelToken,
        progress: &mut TreeTransfer<'_>,
    ) -> OpResult<()> {
        if self.queued.is_empty() {
            return Ok(());
        }
        let claims = claims.expect("only mount-verified copies use grouped claims");
        let mut files = std::mem::take(&mut self.queued);
        self.queued_bytes = 0;
        self.queued_since = None;
        let mount = self.mount.as_mut().unwrap();
        for (copy, _) in &mut files {
            if cancel.checkpoint() {
                return Err(OpError::Cancelled);
            }
            copy.reserve(claims)?;
        }
        during_flush(progress.on_flush, || {
            claims.sync_records().map_err(OpError::Recovery)
        })?;

        let mut confirmations = Vec::with_capacity(files.len());
        for (copy, _) in &mut files {
            if cancel.checkpoint() {
                return Err(OpError::Cancelled);
            }
            confirmations.push(copy.prepare(claims, mount, cancel)?);
        }
        during_flush(progress.on_flush, || {
            claims.sync_records().map_err(OpError::Recovery)
        })?;
        for confirmation in confirmations {
            confirmation.publish().map_err(OpError::Recovery)?;
        }
        during_flush(progress.on_flush, || {
            claims.sync_names().map_err(OpError::Recovery)
        })?;

        let mut first = 0;
        let mut bytes = 0u64;
        let mut since = Instant::now();
        for next in 0..files.len() {
            let (copy, size) = &mut files[next];
            let planned_size = *size;
            let written = copy.copy(cancel, &mut |written| progress.report_bytes(written));
            match written {
                Ok(written) => bytes = bytes.saturating_add(written),
                Err(error) => {
                    // Confirm the complete prefix before returning a failed
                    // entry. Cancellation still discards unpublished stages.
                    if !cancel.is_cancelled() {
                        self.publish(&mut files[first..next], progress.on_flush)?;
                    }
                    return Err(error);
                }
            }
            copy.remember(progress.transfer);
            progress.transferred(planned_size);
            if bytes >= BATCH_BYTES || since.elapsed() >= BATCH_TIME || next + 1 == files.len() {
                self.publish(&mut files[first..=next], progress.on_flush)?;
                first = next + 1;
                bytes = 0;
                since = Instant::now();
            }
        }
        Ok(())
    }

    fn publish(
        &mut self,
        files: &mut [(BatchCopy, u64)],
        on_flush: &mut dyn FnMut(bool),
    ) -> OpResult<()> {
        if files.is_empty() {
            return Ok(());
        }
        // This barrier covers the new bytes and any previous batch's
        // directory entries on the same held mount.
        during_flush(on_flush, || flush(|| self.mount.as_ref().unwrap().sync()))?;
        self.release_receipts();
        let parent = files[0].0.parent();
        if files
            .iter()
            .all(|(copy, _)| Rc::ptr_eq(copy.parent(), parent))
        {
            self.published_parent = Some(parent.clone());
        }
        for (copy, _) in files {
            copy.publish(&mut self.receipts)?;
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn copy_tree_files(
    src_root: &Path,
    out: &impl Fn(&Path) -> PathBuf,
    files: &[(PathBuf, u64)],
    cancel: &CancelToken,
    sources: &mut crate::source_read::LocalMounts,
    progress: &mut TreeTransfer<'_>,
    reserved: &HashSet<OsString>,
) -> OpResult<()> {
    let mut batch = CopyBatch::default();
    let mut claims = None;
    let mut can_batch = batch_durability();
    let limit = batch_file_limit();
    let (mut source_parent, mut dest_parent) = (None, None);
    let result = (|| {
        for (rel, size) in files {
            if cancel.checkpoint() {
                return Err(OpError::Cancelled);
            }
            let (sd, sn) = file_parent(&src_root.join(rel), &source_parent)?;
            let (dd, dn) = file_parent(&out(rel), &dest_parent)?;
            let Some(source) = open_regular_source(&sd, &sn, &dd, &dn, progress.transfer, None)?
            else {
                batch.copy(claims.as_ref(), cancel, progress)?;
                progress.transferred(*size);
                continue;
            };
            let same_mount = can_batch
                && batch
                    .mount
                    .as_mut()
                    .is_some_and(|mount| mount.verify(dd.as_fd()));
            if !same_mount {
                batch.copy(claims.as_ref(), cancel, progress)?;
                batch.flush_names(progress.on_flush)?;
                let id = can_batch.then(|| mount_id(dd.as_fd())).flatten();
                batch.mount = id.and_then(|id| CopyMount::read(dd.as_fd(), id));
            }
            if batch.mount.as_ref().is_some_and(CopyMount::is_local) && source.is_local(sources) {
                if claims.is_none() {
                    let store = crate::staging::ClaimBatch::open().map_err(OpError::Recovery)?;
                    if store.is_local() {
                        claims = Some(store);
                    } else {
                        can_batch = false;
                    }
                }
                if claims.is_some() {
                    source_parent = Some(sd);
                    dest_parent = Some(dd.clone());
                    let len = source.len();
                    if !batch.queued.is_empty()
                        && (batch.queued_bytes.saturating_add(len) > BATCH_BYTES
                            || batch
                                .queued_since
                                .is_some_and(|since| since.elapsed() >= BATCH_TIME))
                    {
                        batch.copy(claims.as_ref(), cancel, progress)?;
                    }
                    batch.push(
                        BatchCopy::new(source, dd, dn, |name| reserved.contains(name)),
                        len,
                        *size,
                    );
                    if batch.queued.len() >= limit || batch.queued_bytes >= BATCH_BYTES {
                        batch.copy(claims.as_ref(), cancel, progress)?;
                    }
                    continue;
                }
            }
            source_parent = None;
            dest_parent = None;
            batch.copy(claims.as_ref(), cancel, progress)?;
            batch.flush_names(progress.on_flush)?;
            let mut on_bytes = |written| {
                (progress.progress)(
                    progress.done,
                    progress.total,
                    progress.bytes_done.saturating_add(written),
                    progress.total_bytes,
                )
            };
            let staged = stage_open_file(
                source,
                &dd,
                &dn,
                cancel,
                &mut on_bytes,
                true,
                sources,
                None,
                progress.on_flush,
            )?;
            progress.transfer.remember(&dd, &dn, staged.identity);
            staged.commit(&dd, &dn)?;
            progress.transferred(*size);
        }
        batch.copy(claims.as_ref(), cancel, progress)
    })();

    if result.is_err() && !cancel.is_cancelled() {
        // A later source or conflict check may have failed while an earlier
        // group was still queued. Keep its verified, complete copies.
        let _ = batch.copy(claims.as_ref(), cancel, progress);
    }
    let names = batch.flush_names(progress.on_flush);
    result.and(names)
}

fn file_parent(path: &Path, cached: &Option<Rc<DirHandle>>) -> OpResult<(Rc<DirHandle>, OsString)> {
    // Consecutive siblings can share the same held directory. New parents
    // still go through the no-follow walk from the anchor.
    if let Some(dir) = cached {
        if path.parent() == Some(dir.path()) {
            return Ok((dir.clone(), path.file_name().unwrap().to_os_string()));
        }
    }
    let (dir, name) = resolve_parent(path)?;
    Ok((Rc::new(dir), name))
}

/// A copy can merge. A move requires fresh destination directories before
/// applying source timestamps and removing the original.
fn create_dir_anchored(path: &Path, transfer: &mut Transfer) -> OpResult<()> {
    let (parent, name) = resolve_parent(path)?;
    match rustix::fs::mkdirat(parent.as_fd(), &name, Mode::from_bits_truncate(0o700)) {
        Ok(()) => {
            if transfer.moving() {
                let id = FileIdentity::from_stat(&parent.stat_child(&name)?);
                transfer.remember(&parent, &name, id);
            }
            Ok(())
        }
        Err(rustix::io::Errno::EXIST)
            if transfer.moving() || transfer.policy() == ConflictPolicy::KeepBoth =>
        {
            Err(OpError::Conflict(path.to_owned()))
        }
        Err(rustix::io::Errno::EXIST) => {
            // Must be a real directory, not a symlink someone swapped in.
            let st = parent.stat_child(&name)?;
            if classify(&st) == FileClass::Directory {
                Ok(())
            } else {
                Err(OpError::Refused(format!(
                    "{} exists and is not a directory",
                    path.display()
                )))
            }
        }
        Err(e) => Err(e.into()),
    }
}

/// Move a tree. Tries an atomic rename first; falls back to copy-verify-remove
/// across filesystems, and keeps the source whenever the copy is not provably
/// complete (DESIGN.md §6).
pub fn move_tree(
    src_root: &Path,
    dst_root: &Path,
    policy: ConflictPolicy,
    cancel: &CancelToken,
    progress: ProgressFn<'_>,
) -> OpResult<()> {
    move_tree_opts(src_root, dst_root, policy, cancel, progress, false)
}

/// [`move_tree`] with FAT-safe names inside the copied tree.
pub fn move_tree_opts(
    src_root: &Path,
    dst_root: &Path,
    policy: ConflictPolicy,
    cancel: &CancelToken,
    progress: ProgressFn<'_>,
    fat_names: bool,
) -> OpResult<()> {
    move_tree_with_sources(
        src_root,
        dst_root,
        policy,
        cancel,
        progress,
        fat_names,
        &mut crate::source_read::LocalMounts::default(),
        &mut |_| {},
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn move_tree_with_sources(
    src_root: &Path,
    dst_root: &Path,
    policy: ConflictPolicy,
    cancel: &CancelToken,
    progress: ProgressFn<'_>,
    fat_names: bool,
    sources: &mut crate::source_read::LocalMounts,
    on_flush: &mut dyn FnMut(bool),
) -> OpResult<()> {
    let (sd, sn) = resolve_parent(src_root)?;
    let (dd, dn) = resolve_parent(dst_root)?;
    crate::engine::require_move_durability(&dd)?;

    // Refuse to move a directory into itself: the rename would succeed on some
    // filesystems and produce an unreachable subtree.
    if dst_root.starts_with(src_root) {
        return Err(OpError::Refused("cannot move a folder into itself".into()));
    }

    if dd.stat_child(&dn).is_ok() {
        match policy {
            ConflictPolicy::Skip => return Ok(()),
            ConflictPolicy::Ask | ConflictPolicy::KeepBoth | ConflictPolicy::Merge => {
                return Err(OpError::Conflict(dst_root.to_path_buf()))
            }
            ConflictPolicy::Replace => {}
        }
    }

    #[cfg(test)]
    crate::engine::publication_tests::before_publication();
    if cancel.checkpoint() {
        return Err(OpError::Cancelled);
    }
    match crate::engine::publish_noreplace(&sd, &sn, &dd, &dn) {
        Ok(()) => {
            progress(1, 1, 0, 0);
            return Ok(());
        }
        // Only EXDEV justifies the slow path; anything else is a real error.
        Err(OpError::Io(e)) if e.raw_os_error() == Some(rustix::io::Errno::XDEV.raw_os_error()) => {
        }
        Err(e) => return Err(e),
    }

    // Cross-device: record identity of the WHOLE subtree, copy, verify nothing
    // inside changed, and only then remove the source.
    //
    // The root's own identity is not a subtree fingerprint: editing a child
    // does not change the parent directory's mtime or inode, so a root-only
    // check happily deletes a source tree containing an edit made after that
    // child was copied. Every descendant must be proven unchanged.
    let source_stat = sd.stat_child(&sn)?;
    let before = FileIdentity::from_stat(&source_stat);
    let before_tree = match crate::history_tree::snapshot(src_root, cancel) {
        Err(_) if cancel.is_cancelled() => return Err(OpError::Cancelled),
        result => result?,
    };
    // Skip was handled before the rename. A later collision cannot count as
    // a completed copy: the source would be removed without being published.
    let mut transfer = Transfer::Move(ConflictPolicy::Ask, Default::default());
    let plan = copy_tree_with_sources(
        src_root,
        dst_root,
        &mut transfer,
        cancel,
        progress,
        fat_names,
        sources,
        on_flush,
    )?;

    if !plan.refused.is_empty() {
        return Err(OpError::Refused(format!(
            "{} entries could not be copied; source kept",
            plan.refused.len()
        )));
    }
    let Transfer::Move(_, receipts) = transfer else {
        unreachable!()
    };
    let destination_changed = || {
        OpError::Refused("The destination changed during the move. The original was kept.".into())
    };
    if receipts.len() != before_tree.len() {
        return Err(OpError::Refused(
            "The files copied do not match the original list. The source was kept.".into(),
        ));
    }
    // A folder's timestamps and size change as we populate it. Check its
    // device and inode before restoring the original time.
    let check_dir = |dir: &DirHandle| -> OpResult<()> {
        let expected = receipts.get(dir.path()).ok_or_else(destination_changed)?;
        let current = dir.stat_self()?;
        if expected.dev != current.st_dev || expected.ino != current.st_ino {
            return Err(destination_changed());
        }
        Ok(())
    };
    // The per-file path flushes bytes. A move also needs all directory
    // entries to survive before it can delete the source.
    for rel in plan.dirs.iter().rev() {
        if cancel.checkpoint() {
            return Err(OpError::Cancelled);
        }
        let original = before_tree
            .get(&src_root.join(rel))
            .ok_or_else(|| OpError::Refused("folder changed during move; source kept".into()))?;
        let rel = if fat_names {
            crate::fat::safe_rel(rel)
        } else {
            rel.clone()
        };
        let dir = destination_dir(&dst_root.join(rel))?;
        crate::engine::require_move_durability(&dir)?;
        check_dir(&dir)?;
        // Restore directory times only after creating the last child.
        let times = crate::engine::modified_time(original.mtime, original.mtime_nsec);
        crate::engine::set_move_time(rustix::fs::futimens(dir.as_fd(), &times))?;
        during_flush(on_flush, || flush(|| rustix::fs::fsync(dir.as_fd())))?;
    }
    if classify(&source_stat) == FileClass::Directory {
        let root = dd.open_child_dir(&dn)?;
        crate::engine::require_move_durability(&root)?;
        check_dir(&root)?;
        let times = crate::engine::modified_time(before.mtime, before.mtime_nsec);
        crate::engine::set_move_time(rustix::fs::futimens(root.as_fd(), &times))?;
        during_flush(on_flush, || flush(|| rustix::fs::fsync(root.as_fd())))?;
    }
    during_flush(on_flush, || flush(|| rustix::fs::fsync(dd.as_fd())))?;
    if cancel.checkpoint() {
        return Err(OpError::Cancelled);
    }
    for (path, expected) in &receipts {
        if cancel.checkpoint() {
            return Err(OpError::Cancelled);
        }
        let current = FileIdentity::of_path(path).map_err(|_| destination_changed())?;
        let same = if expected.mode & 0o170000 == 0o040000 {
            expected.dev == current.dev && expected.ino == current.ino
        } else {
            expected.matches(&current)
        };
        if !same {
            return Err(destination_changed());
        }
    }
    let after_tree = match crate::history_tree::snapshot(src_root, cancel) {
        Err(_) if cancel.is_cancelled() => return Err(OpError::Cancelled),
        result => result?,
    };
    if before_tree != after_tree || !before.matches(&FileIdentity::from_stat(&sd.stat_child(&sn)?))
    {
        return Err(OpError::Refused(
            "something inside changed during the move; the copy was kept and the source was NOT removed".into(),
        ));
    }
    remove_moved_sources(&before_tree, cancel)
}

/// Only the verified inventory may be removed. A fresh recursive walk here
/// would pick up unrelated files created after the last source check.
fn remove_moved_sources(
    sources: &BTreeMap<PathBuf, FileIdentity>,
    cancel: &CancelToken,
) -> OpResult<()> {
    // A path sorts before its descendants, so parents become empty last.
    for (path, expected) in sources.iter().rev() {
        if cancel.checkpoint() {
            return Err(OpError::Cancelled);
        }
        let (parent, name) = resolve_parent(path)?;
        let current = FileIdentity::from_stat(&parent.stat_child(&name)?);
        // Removing the children changes directory timestamps and sizes.
        let directory = expected.mode & 0o170000 == 0o040000;
        if expected.dev != current.dev
            || expected.ino != current.ino
            || (!directory && !expected.matches(&current))
        {
            return Err(OpError::Refused(
                "A source changed during cleanup. The changed item and the destination were kept."
                    .into(),
            ));
        }
        let flags = if directory {
            rustix::fs::AtFlags::REMOVEDIR
        } else {
            rustix::fs::AtFlags::empty()
        };
        rustix::fs::unlinkat(parent.as_fd(), &name, flags)?;
    }
    Ok(())
}

fn destination_dir(path: &Path) -> OpResult<DirHandle> {
    let (parent, name) = resolve_parent(path)?;
    Ok(parent.open_child_dir(&name)?)
}

/// Remove a tree, depth-first, through held descriptors.
pub fn remove_tree(root: &Path) -> OpResult<()> {
    let (parent, name) = resolve_parent(root)?;
    let st = parent.stat_child(&name)?;
    if classify(&st) != FileClass::Directory {
        rustix::fs::unlinkat(parent.as_fd(), &name, rustix::fs::AtFlags::empty())?;
        return Ok(());
    }
    let dir = parent.open_child_dir(&name)?;
    remove_contents(&dir, 0)?;
    rustix::fs::unlinkat(parent.as_fd(), &name, rustix::fs::AtFlags::REMOVEDIR)?;
    Ok(())
}

fn remove_contents(dir: &DirHandle, depth: usize) -> OpResult<()> {
    if depth >= MAX_DEPTH {
        return Err(OpError::Refused("tree too deep to remove".into()));
    }
    for (name, st) in read_dir_at(dir)? {
        if classify(&st) == FileClass::Directory {
            let sub = dir.open_child_dir(&name)?;
            remove_contents(&sub, depth + 1)?;
            rustix::fs::unlinkat(dir.as_fd(), &name, rustix::fs::AtFlags::REMOVEDIR)?;
        } else {
            rustix::fs::unlinkat(dir.as_fd(), &name, rustix::fs::AtFlags::empty())?;
        }
    }
    Ok(())
}

/// Rename within one directory. Atomic, and refuses to clobber by default.
pub fn rename_in_place(path: &Path, new_name: &OsStr, allow_replace: bool) -> OpResult<PathBuf> {
    validate_name(new_name)?;
    let (parent, old_name) = resolve_parent(path)?;
    if old_name == new_name {
        return Ok(path.to_path_buf());
    }
    if allow_replace {
        rustix::fs::renameat(parent.as_fd(), &old_name, parent.as_fd(), new_name)?;
    } else {
        crate::engine::publish_noreplace(&parent, &old_name, &parent, new_name)?;
    }
    Ok(path.with_file_name(new_name))
}

/// Reject names the filesystem or the UI cannot represent safely.
pub fn validate_name(name: &OsStr) -> OpResult<()> {
    use std::os::unix::ffi::OsStrExt;
    let b = name.as_bytes();
    if b.is_empty() {
        return Err(OpError::Refused("name cannot be empty".into()));
    }
    if b == b"." || b == b".." {
        return Err(OpError::Refused("name cannot be '.' or '..'".into()));
    }
    if b.contains(&b'/') {
        return Err(OpError::Refused("name cannot contain '/'".into()));
    }
    if b.contains(&0) {
        return Err(OpError::Refused("name cannot contain a null byte".into()));
    }
    if b.len() > 255 {
        return Err(OpError::Refused("name is longer than 255 bytes".into()));
    }
    Ok(())
}

/// Pick a free "copy" name in `dir`, e.g. `notes.txt` → `notes (copy).txt`.
pub fn unique_copy_name(dir: &DirHandle, base: &OsStr) -> OpResult<OsString> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let b = base.as_bytes();
    // Split on the last dot that is not a leading dot.
    let (stem, ext): (&[u8], &[u8]) = match b.iter().rposition(|c| *c == b'.') {
        Some(p) if p > 0 => (&b[..p], &b[p..]),
        _ => (b, b""),
    };
    for n in 1..10_000 {
        let mut cand = stem.to_vec();
        if n == 1 {
            cand.extend_from_slice(b" (copy)");
        } else {
            cand.extend_from_slice(format!(" (copy {n})").as_bytes());
        }
        cand.extend_from_slice(ext);
        let name = OsString::from_vec(cand);
        if dir.stat_child(&name).is_err() {
            return Ok(name);
        }
    }
    Err(OpError::Refused("cannot find a free name".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gust-rec-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn noop(_: usize, _: usize, _: u64, _: u64) {}

    #[test]
    fn local_copy_batches_claim_writes_before_publication() {
        use crate::staging::fault::{self, BATCH_BARRIERS, FAIL_BATCH_BARRIER};
        let root = tmp("claim-barriers");
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        fault::state_home(&root.join("state"));
        for n in 0..8 {
            fs::write(src.join(n.to_string()), b"complete").unwrap();
        }
        for failure in [Some(1), Some(2), Some(3), None] {
            let dst = root.join(format!("dst-{failure:?}"));
            BATCH_BARRIERS.set(0);
            FAIL_BATCH_BARRIER.set(failure);
            crate::engine::flush_tests::BEFORE.with(|hook| {
                let dst = dst.clone();
                *hook.borrow_mut() = Some(Box::new(move || {
                    assert_eq!(BATCH_BARRIERS.get(), 3);
                    let claims = crate::staging::load_all();
                    assert_eq!(claims.len(), 8);
                    for claim in claims {
                        assert!(crate::staging::describes(
                            &claim,
                            &fs::metadata(&claim.path).unwrap()
                        ));
                        assert_eq!(fs::read(claim.path).unwrap(), b"complete");
                    }
                    assert!(!dst.join("0").exists());
                    Err(rustix::io::Errno::IO.into())
                }));
            });
            let result = copy_tree(
                &src,
                &dst,
                ConflictPolicy::Ask,
                &CancelToken::new(),
                &mut noop,
            );
            let expected = failure.unwrap_or(3);
            assert_eq!(BATCH_BARRIERS.get(), expected);
            assert!(result.is_err());
            assert_eq!(fs::read_dir(dst).unwrap().count(), 0);
            assert!(crate::staging::load_all().is_empty());
        }
        FAIL_BATCH_BARRIER.set(None);
        crate::engine::flush_tests::BEFORE.with(|hook| {
            hook.borrow_mut().take();
        });
        let dst = root.join("success");
        copy_tree(
            &src,
            &dst,
            ConflictPolicy::Ask,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap();
        for n in 0..8 {
            assert_eq!(fs::read(dst.join(n.to_string())).unwrap(), b"complete");
        }
        let dst = root.join("name-flush-failed");
        crate::engine::flush_tests::BEFORE.with(|hook| {
            let dst = dst.clone();
            *hook.borrow_mut() = Some(Box::new(move || {
                assert!(!dst.join("0").exists());
                crate::engine::flush_tests::BEFORE.with(|hook| {
                    *hook.borrow_mut() = Some(Box::new(move || {
                        assert_eq!(fs::read(dst.join("0")).unwrap(), b"complete");
                        let claims = crate::staging::load_all();
                        assert_eq!(claims.len(), 8);
                        assert!(claims
                            .iter()
                            .all(|claim| !crate::staging::is_abandoned(claim)));
                        Err(rustix::io::Errno::IO.into())
                    }));
                });
                Ok(())
            }));
        });
        let result = copy_tree(
            &src,
            &dst,
            ConflictPolicy::Ask,
            &CancelToken::new(),
            &mut noop,
        );
        assert!(result.is_err());
        assert_eq!(crate::staging::load_all().len(), 8);
        assert_eq!(fs::read(src.join("0")).unwrap(), b"complete");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn interrupted_local_batch_leaves_claimed_stages_only() {
        const CHILD: &str = "GUST_TEST_INTERRUPTED_BATCH_ROOT";
        if let Some(root) = std::env::var_os(CHILD).map(PathBuf::from) {
            crate::staging::fault::state_home(&root.join("state"));
            crate::engine::flush_tests::BEFORE.with(|hook| {
                // Exit after copying the payload and before any data flush or
                // publication, without unwinding the active stages.
                *hook.borrow_mut() = Some(Box::new(|| std::process::exit(42)));
            });
            copy_tree(
                &root.join("src"),
                &root.join("dst"),
                ConflictPolicy::Ask,
                &CancelToken::new(),
                &mut noop,
            )
            .unwrap();
            panic!("the child did not reach the batch flush");
        }
        let root = tmp("interrupted-claims");
        let src = root.join("src");
        let dst = root.join("dst");
        fs::create_dir(&src).unwrap();
        for file in ["one", "two"] {
            fs::write(src.join(file), b"whole payload").unwrap();
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "recursive::tests::interrupted_local_batch_leaves_claimed_stages_only",
            ])
            .env(CHILD, &root)
            .status()
            .unwrap();
        assert_eq!(child.code(), Some(42));
        assert!(!dst.join("one").exists());
        assert!(!dst.join("two").exists());
        crate::staging::fault::state_home(&root.join("state"));
        assert_eq!(crate::engine::sweep_stale_staging(&dst), 2);
        assert!(crate::staging::load_all().is_empty());
        assert_eq!(fs::read_dir(&dst).unwrap().count(), 0);
        assert_eq!(fs::read(src.join("one")).unwrap(), b"whole payload");
        assert_eq!(fs::read(src.join("two")).unwrap(), b"whole payload");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn plans_a_tree_without_writing_anything() {
        let d = tmp("plan");
        fs::create_dir_all(d.join("src/a/b")).unwrap();
        fs::write(d.join("src/one.txt"), b"12345").unwrap();
        fs::write(d.join("src/a/two.txt"), b"67").unwrap();
        std::os::unix::fs::symlink("one.txt", d.join("src/link")).unwrap();

        let plan = plan_tree(&d.join("src"), &CancelToken::new()).unwrap();
        assert_eq!(plan.dirs.len(), 2, "a and a/b");
        assert_eq!(plan.files.len(), 2);
        assert_eq!(plan.symlinks.len(), 1);
        assert_eq!(plan.total_bytes, 7);
        assert!(plan.refused.is_empty());
        // Nothing was created.
        assert!(!d.join("dst").exists());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn copies_a_whole_tree_with_contents() {
        let d = tmp("copytree");
        fs::create_dir_all(d.join("src/a/b")).unwrap();
        fs::write(d.join("src/one.txt"), b"hello").unwrap();
        fs::write(d.join("src/a/b/deep.txt"), b"deep").unwrap();
        std::os::unix::fs::symlink("one.txt", d.join("src/link")).unwrap();

        copy_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Replace,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap();

        assert_eq!(fs::read(d.join("dst/one.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(d.join("dst/a/b/deep.txt")).unwrap(), b"deep");
        assert!(fs::symlink_metadata(d.join("dst/link"))
            .unwrap()
            .file_type()
            .is_symlink());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn copy_reports_progress_monotonically() {
        let d = tmp("progress");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..5 {
            fs::write(d.join(format!("src/f{i}")), vec![b'x'; 100]).unwrap();
        }
        let mut seen: Vec<(usize, usize)> = Vec::new();
        let mut cb = |done: usize, total: usize, _b: u64, _t: u64| seen.push((done, total));
        copy_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Replace,
            &CancelToken::new(),
            &mut cb,
        )
        .unwrap();
        assert!(seen.len() >= 5);
        assert!(
            seen.windows(2).all(|w| w[0].0 <= w[1].0),
            "progress must never go backwards: {seen:?}"
        );
        assert_eq!(seen.last().unwrap().0, 5);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn special_files_are_refused_not_copied() {
        let d = tmp("special");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/ok.txt"), b"fine").unwrap();
        rustix::fs::mknodat(
            rustix::fs::CWD,
            d.join("src/pipe"),
            rustix::fs::FileType::Fifo,
            Mode::from_bits_truncate(0o600),
            0,
        )
        .unwrap();

        let plan = copy_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Replace,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap();

        assert_eq!(plan.refused.len(), 1, "the FIFO is reported, not silent");
        assert!(plan.refused[0].0.to_string_lossy().contains("pipe"));
        // The good file still arrived; the FIFO did not.
        assert_eq!(fs::read(d.join("dst/ok.txt")).unwrap(), b"fine");
        assert!(!d.join("dst/pipe").exists());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn cancelled_copy_stops_and_reports() {
        let d = tmp("cancel");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..20 {
            fs::write(d.join(format!("src/f{i}")), vec![b'x'; 1000]).unwrap();
        }
        let tok = CancelToken::new();
        tok.cancel();
        let err = copy_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Replace,
            &tok,
            &mut noop,
        )
        .unwrap_err();
        assert!(matches!(err, OpError::Cancelled));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn mount_changes_elsewhere_do_not_stop_or_split_a_copy() {
        use crate::staging::fault::BATCH_BARRIERS;
        let root = tmp("mount-changes");
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        crate::staging::fault::state_home(&root.join("state"));
        for n in 0..8 {
            fs::write(src.join(n.to_string()), b"complete").unwrap();
        }
        BATCH_BARRIERS.set(0);
        let dst = root.join("dst");
        let mut flushes = 0;
        copy_tree_with_sources(
            &src,
            &dst,
            &mut Transfer::Copy(ConflictPolicy::Ask),
            &CancelToken::new(),
            &mut noop,
            false,
            &mut crate::source_read::LocalMounts::default(),
            // The first flush comes after all files are queued and before
            // their mount is checked again.
            &mut |started| {
                if started {
                    flushes += 1;
                    if flushes == 1 {
                        crate::anchor::MOUNT_CHANGES.set(3);
                    }
                }
            },
        )
        .unwrap();
        assert_eq!(crate::anchor::MOUNT_CHANGES.replace(0), 0);
        assert_eq!(BATCH_BARRIERS.get(), 3, "one batch");
        assert_eq!(fs::read_dir(&dst).unwrap().count(), 8);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_batched_copy_names_every_file_and_leaves_no_staging() {
        const LIMIT: usize = 16;
        TEST_BATCH_LIMIT.set(Some(LIMIT));
        let d = tmp("batch");
        fs::create_dir_all(d.join("src/sub")).unwrap();
        // More than one batch, and a file in a subfolder of each.
        for i in 0..(LIMIT * 2 + 7) {
            let dir = if i % 3 == 0 { "src/sub" } else { "src" };
            fs::write(d.join(format!("{dir}/f{i}")), format!("{i}")).unwrap();
        }
        assert!(batch_durability(), "a local disk batches");
        let plan = copy_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Replace,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap();
        assert_eq!(plan.files.len(), LIMIT * 2 + 7);
        for i in 0..(LIMIT * 2 + 7) {
            let dir = if i % 3 == 0 { "dst/sub" } else { "dst" };
            assert_eq!(
                fs::read_to_string(d.join(format!("{dir}/f{i}"))).unwrap(),
                format!("{i}")
            );
        }
        let debris = |p: &Path| {
            fs::read_dir(p)
                .unwrap()
                .flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with(".gust-staging-")
                })
                .count()
        };
        assert_eq!(debris(&d.join("dst")) + debris(&d.join("dst/sub")), 0);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_batch_that_fails_keeps_what_finished_and_names_nothing_partial() {
        const LIMIT: usize = 8;
        TEST_BATCH_LIMIT.set(Some(LIMIT));
        let d = tmp("batchfail");
        fs::create_dir_all(d.join("src")).unwrap();
        for i in 0..(LIMIT + 10) {
            fs::write(d.join(format!("src/f{i}")), b"x").unwrap();
        }
        // f5 is already taken at the destination: Ask stops the copy there.
        fs::create_dir_all(d.join("dst")).unwrap();
        fs::write(d.join("dst/f5"), b"theirs").unwrap();
        let err = copy_tree_opts(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Ask,
            &CancelToken::new(),
            &mut noop,
            false,
        );
        // The root exists, so Ask refuses up front; copy into it instead.
        assert!(err.is_err());
        fs::remove_dir_all(d.join("dst")).unwrap();
        let mut plan_files: Vec<_> = fs::read_dir(d.join("src"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        plan_files.sort();
        // Let one batch commit, then cancel while the next is still staged.
        let tok = CancelToken::new();
        let mut seen = 0usize;
        let mut cb = |done: usize, _t: usize, _b: u64, _tb: u64| {
            seen = done;
            if done >= LIMIT + 5 {
                tok.cancel();
            }
        };
        let err = copy_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Replace,
            &tok,
            &mut cb,
        )
        .unwrap_err();
        assert!(matches!(err, OpError::Cancelled));
        let names: Vec<String> = fs::read_dir(d.join("dst"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(
            names.iter().all(|n| !n.starts_with(".gust-staging-")),
            "{names:?}"
        );
        assert_eq!(
            names.len(),
            LIMIT,
            "only the confirmed batch was kept: {names:?}"
        );
        for n in &names {
            assert_eq!(
                fs::read(d.join("dst").join(n)).unwrap(),
                b"x",
                "{n} is whole"
            );
        }
        fs::remove_dir_all(&d).ok();
    }

    /// Field bench, run by hand on a real disk:
    /// `GUST_BENCH_DST=/mnt/usb cargo test -p gust-ops --lib -- --ignored copy_1000_small_files`
    /// (add `GUST_FSYNC_PER_FILE=1` for the old one-flush-per-file behaviour).
    #[test]
    #[ignore]
    fn copy_1000_small_files() {
        let Some(base) = std::env::var_os("GUST_BENCH_DST").map(PathBuf::from) else {
            return;
        };
        let empty = std::env::var_os("GUST_BENCH_EMPTY_30K").is_some();
        let (count, bytes) = if empty { (30_000, 0) } else { (1_000, 4096) };
        let d = tmp("bench-copy");
        let src = d.join("src");
        fs::create_dir(&src).unwrap();
        let payload = vec![b'x'; bytes];
        for i in 0..count {
            fs::write(src.join(format!("f{i:05}.txt")), &payload).unwrap();
        }
        let dst = base.join(format!("gust-bench-{}", std::process::id()));
        let t = std::time::Instant::now();
        copy_tree(
            &src,
            &dst,
            ConflictPolicy::Replace,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap();
        let elapsed = t.elapsed().as_millis();
        println!(
            "BENCH Gust {count} x {bytes} bytes: {elapsed} ms (batched={})",
            batch_durability()
        );
        assert_eq!(fs::read_dir(&dst).unwrap().count(), count);
        let cp_dst = base.join(format!("cp-bench-{}", std::process::id()));
        let t = std::time::Instant::now();
        assert!(std::process::Command::new("cp")
            .arg("-r")
            .arg(&src)
            .arg(&cp_dst)
            .status()
            .unwrap()
            .success());
        assert!(std::process::Command::new("sync")
            .arg("-f")
            .arg(&cp_dst)
            .status()
            .unwrap()
            .success());
        println!(
            "BENCH cp -r + sync -f {count} x {bytes} bytes: {} ms",
            t.elapsed().as_millis()
        );
        assert_eq!(fs::read_dir(&cp_dst).unwrap().count(), count);
        fs::remove_dir_all(&cp_dst).unwrap();
        fs::remove_dir_all(&dst).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn same_filesystem_move_is_a_rename() {
        let d = tmp("mvsame");
        fs::create_dir_all(d.join("src/sub")).unwrap();
        fs::write(d.join("src/sub/f.txt"), b"data").unwrap();
        move_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Replace,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap();
        assert!(!d.join("src").exists());
        assert_eq!(fs::read(d.join("dst/sub/f.txt")).unwrap(), b"data");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn move_refuses_to_put_a_folder_inside_itself() {
        let d = tmp("selfmove");
        fs::create_dir_all(d.join("src/sub")).unwrap();
        let err = move_tree(
            &d.join("src"),
            &d.join("src/sub/copy"),
            ConflictPolicy::Replace,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap_err();
        assert!(matches!(err, OpError::Refused(_)), "got {err:?}");
        assert!(d.join("src/sub").exists(), "nothing was moved");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn move_with_ask_policy_reports_conflict_and_changes_nothing() {
        let d = tmp("mvconflict");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f"), b"new").unwrap();
        fs::create_dir_all(d.join("dst")).unwrap();
        fs::write(d.join("dst/keep"), b"ORIGINAL").unwrap();

        let err = move_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Ask,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap_err();
        assert!(matches!(err, OpError::Conflict(_)));
        assert_eq!(fs::read(d.join("dst/keep")).unwrap(), b"ORIGINAL");
        assert!(d.join("src/f").exists(), "source untouched");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn rename_is_atomic_and_refuses_to_clobber() {
        let d = tmp("rename");
        fs::write(d.join("a.txt"), b"A").unwrap();
        fs::write(d.join("b.txt"), b"B").unwrap();

        let err = rename_in_place(&d.join("a.txt"), OsStr::new("b.txt"), false).unwrap_err();
        assert!(matches!(err, OpError::Conflict(_)));
        assert_eq!(fs::read(d.join("b.txt")).unwrap(), b"B", "not clobbered");

        let out = rename_in_place(&d.join("a.txt"), OsStr::new("c.txt"), false).unwrap();
        assert_eq!(out, d.join("c.txt"));
        assert_eq!(fs::read(d.join("c.txt")).unwrap(), b"A");
        assert!(!d.join("a.txt").exists());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn rename_without_replace_requires_atomic_no_clobber() {
        let d = tmp("rename-no-replace");
        fs::write(d.join("a"), b"original").unwrap();
        crate::anchor::UNSUPPORTED_ERRNO.with(|e| e.set(Some(rustix::io::Errno::OPNOTSUPP)));
        let result = rename_in_place(&d.join("a"), OsStr::new("b"), false);
        assert!(
            matches!(result, Err(OpError::Io(e)) if e.kind() == std::io::ErrorKind::Unsupported)
        );
        assert_eq!(fs::read(d.join("a")).unwrap(), b"original");
        assert!(d.join("b").symlink_metadata().is_err());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn rename_to_the_same_name_is_a_no_op() {
        let d = tmp("samename");
        fs::write(d.join("a.txt"), b"A").unwrap();
        let out = rename_in_place(&d.join("a.txt"), OsStr::new("a.txt"), false).unwrap();
        assert_eq!(out, d.join("a.txt"));
        assert_eq!(fs::read(d.join("a.txt")).unwrap(), b"A");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn invalid_names_are_rejected() {
        assert!(validate_name(OsStr::new("")).is_err());
        assert!(validate_name(OsStr::new(".")).is_err());
        assert!(validate_name(OsStr::new("..")).is_err());
        assert!(validate_name(OsStr::new("a/b")).is_err());
        assert!(validate_name(OsStr::new(&"x".repeat(256))).is_err());
        assert!(validate_name(OsStr::new("perfectly fine.txt")).is_ok());
        // A name that is only unusual must still be allowed.
        assert!(validate_name(OsStr::new("..hidden")).is_ok());
    }

    #[test]
    fn copy_name_avoids_collisions_and_keeps_the_extension() {
        let d = tmp("copyname");
        fs::write(d.join("notes.txt"), b"x").unwrap();
        let (dir, _) = resolve_parent(&d.join("anything")).unwrap();

        let first = unique_copy_name(&dir, OsStr::new("notes.txt")).unwrap();
        assert_eq!(first, OsStr::new("notes (copy).txt"));

        fs::write(d.join("notes (copy).txt"), b"x").unwrap();
        let second = unique_copy_name(&dir, OsStr::new("notes.txt")).unwrap();
        assert_eq!(second, OsStr::new("notes (copy 2).txt"));

        // A dotfile has no extension to preserve.
        let dotted = unique_copy_name(&dir, OsStr::new(".bashrc")).unwrap();
        assert_eq!(dotted, OsStr::new(".bashrc (copy)"));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn transfer_move_cleanup_never_removes_late_new_or_replaced_work() {
        let d = tmp("move-cleanup");
        let cancel = CancelToken::new();
        let source = d.join("source");
        fs::create_dir(&source).unwrap();
        let empty = crate::history_tree::snapshot(&source, &cancel).unwrap();
        fs::write(source.join("new"), b"new work").unwrap();
        assert!(remove_moved_sources(&empty, &cancel).is_err());
        assert_eq!(fs::read(source.join("new")).unwrap(), b"new work");
        let snapshot = crate::history_tree::snapshot(&source, &cancel).unwrap();
        fs::rename(source.join("new"), d.join("saved")).unwrap();
        fs::write(source.join("new"), b"replaced").unwrap();
        assert!(matches!(
            remove_moved_sources(&snapshot, &cancel),
            Err(OpError::Refused(_))
        ));
        assert_eq!(fs::read(source.join("new")).unwrap(), b"replaced");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn remove_tree_deletes_everything_it_owns() {
        let d = tmp("rm");
        fs::create_dir_all(d.join("t/a/b")).unwrap();
        fs::write(d.join("t/a/b/f"), b"x").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", d.join("t/a/link")).unwrap();
        remove_tree(&d.join("t")).unwrap();
        assert!(!d.join("t").exists());
        // The symlink target must be untouched.
        assert!(Path::new("/etc/passwd").exists());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn walk_does_not_follow_symlinked_directories() {
        // A symlink to a parent would loop forever if followed.
        let d = tmp("symloop");
        fs::create_dir_all(d.join("src/real")).unwrap();
        fs::write(d.join("src/real/f"), b"x").unwrap();
        std::os::unix::fs::symlink(d.join("src"), d.join("src/real/loop")).unwrap();

        let plan = plan_tree(&d.join("src"), &CancelToken::new()).unwrap();
        // "loop" is recorded as a symlink, never descended into.
        assert_eq!(plan.symlinks.len(), 1);
        assert_eq!(plan.files.len(), 1);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn copying_into_an_existing_non_directory_is_refused() {
        let d = tmp("notdir");
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src/f"), b"x").unwrap();
        // Destination path already exists as a FILE.
        fs::write(d.join("dst"), b"i am a file").unwrap();
        let err = copy_tree(
            &d.join("src"),
            &d.join("dst"),
            ConflictPolicy::Replace,
            &CancelToken::new(),
            &mut noop,
        )
        .unwrap_err();
        assert!(matches!(err, OpError::Refused(_)), "got {err:?}");
        assert_eq!(fs::read(d.join("dst")).unwrap(), b"i am a file");
        fs::remove_dir_all(&d).ok();
    }
}
