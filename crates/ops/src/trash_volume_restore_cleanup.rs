//! Retirement of completed restore metadata. Never replay a restore.
use super::*;
use serde::{Deserialize, Serialize};

const PREFIX: &str = ".gust-restore-";
const RETIRING: &str = ".gust-restore-clean-";
const INTENT: &str = "intent.json";
const INFO: &str = "info";
const HISTORY: &str = "history";
const SCAN_LIMIT: usize = 200_000;
const CHECK_LIMIT: usize = 4096;

#[derive(Serialize, Deserialize)]
pub(super) struct RestoreIntent {
    version: u8,
    original: Vec<u8>,
    data: Vec<u8>,
    info: Vec<u8>,
    data_identity: NativeIdentity,
    info_identity: NativeIdentity,
}

impl RestoreIntent {
    pub(super) fn new(
        original: &Path,
        data: &Path,
        info: &Path,
        receipt: &TrashReceipt,
        filesystem: Option<FilesystemIdentity>,
    ) -> Self {
        let identity = |file: FileIdentity| NativeIdentity {
            file: file.into(),
            filesystem,
            mode: Some(file.mode),
        };
        Self {
            version: 2,
            original: original.as_os_str().as_bytes().to_vec(),
            data: data.as_os_str().as_bytes().to_vec(),
            info: info.as_os_str().as_bytes().to_vec(),
            data_identity: identity(receipt.data),
            info_identity: identity(receipt.info),
        }
    }
}

/// A restore vault locked by its writer, its live receipt or its cleaner.
///
/// Like History's owner lock, dropping it unlocks explicitly: a child another
/// thread is spawning shares the lock until exec, so closing alone can leave a
/// finished record looking busy.
#[derive(Debug)]
pub(super) struct VaultLock(DirHandle);
impl VaultLock {
    pub(super) fn acquire(vault: DirHandle) -> io::Result<Self> {
        rustix::fs::flock(
            vault.as_fd(),
            rustix::fs::FlockOperation::NonBlockingLockExclusive,
        )?;
        Ok(Self(vault))
    }
}
impl std::ops::Deref for VaultLock {
    type Target = DirHandle;
    fn deref(&self) -> &DirHandle {
        &self.0
    }
}
impl Drop for VaultLock {
    fn drop(&mut self) {
        let _ = rustix::fs::flock(self.0.as_fd(), rustix::fs::FlockOperation::Unlock);
    }
}

pub(super) fn retain_for_history(vault: &DirHandle) -> io::Result<()> {
    // The receipt keeps the vault lock through History admission. The marker
    // protects the retained inode after the last in-memory receipt is dropped.
    match rustix::fs::openat(
        vault.as_fd(),
        HISTORY,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_bits_truncate(0o600),
    ) {
        Ok(fd) => rustix::fs::fsync(&fd)?,
        Err(rustix::io::Errno::EXIST) => {
            let (file, _, _) = open_info(vault, OsStr::new(HISTORY))?;
            file.sync_all()?;
        }
        Err(error) => return Err(error.into()),
    }
    rustix::fs::fsync(vault.as_fd())?;
    Ok(())
}

fn record_suffix(name: &OsStr) -> Option<(&str, bool)> {
    let name = name.to_str()?;
    let (suffix, retiring) = match name.strip_prefix(RETIRING) {
        Some(suffix) => (suffix, true),
        None => (name.strip_prefix(PREFIX)?, false),
    };
    let (pid, rest) = suffix.split_once('-')?;
    let (stamp, sequence) = rest.split_once('-')?;
    [pid, stamp, sequence]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some((suffix, retiring))
}

fn read_restore_filesystem(dir: &DirHandle) -> io::Result<Option<FilesystemIdentity>> {
    #[cfg(test)]
    if tests::ZERO_FSID.get() {
        return Ok(None);
    }
    FilesystemIdentity::read(dir.as_fd())
}

impl TrashLocation {
    pub(super) fn clean_completed_restores(
        &self,
        files: &DirHandle,
        info: &DirHandle,
        cancel: &CancelToken,
    ) {
        let Ok(entries) = rustix::fs::Dir::read_from(info.as_fd()) else {
            return;
        };
        let mut topology = None;
        let mut checked = 0;
        for entry in entries.take(SCAN_LIMIT) {
            if cancel.is_cancelled() || checked >= CHECK_LIMIT {
                break;
            }
            let Ok(entry) = entry else { break };
            let name = OsStr::from_bytes(entry.file_name().to_bytes());
            let Some((suffix, retiring)) = record_suffix(name) else {
                continue;
            };
            checked += 1;
            let Ok(mounts) = topology.get_or_insert_with(mounts) else {
                break;
            };
            let _ =
                self.clean_completed_restore(files, info, name, suffix, retiring, mounts, cancel);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn clean_completed_restore(
        &self,
        files: &DirHandle,
        info: &DirHandle,
        name: &OsStr,
        suffix: &str,
        retiring: bool,
        mounts: &MountInfo,
        cancel: &CancelToken,
    ) -> io::Result<()> {
        let mount = crate::permanent::mount_id(info, OsStr::new("")).map_err(inventory_error)?;
        check_mount_at(info, name, Some(mount))?;
        let vault = info.open_child_dir(name)?;
        check_mount_at(&vault, OsStr::new(""), Some(mount))?;
        private(&vault)?;
        // A writer locks the new directory before retaining Info there.
        check_mount_at(&vault, OsStr::new(INFO), Some(mount))?;
        let vault = VaultLock::acquire(vault)?;
        ensure_absent(&vault, OsStr::new(HISTORY))?;
        let (_, intent_id, bytes) = open_info_with_mount(&vault, OsStr::new(INTENT), Some(mount))?;
        let intent: RestoreIntent = serde_json::from_slice(&bytes)?;
        if !matches!(intent.version, 1 | 2) {
            return Ok(());
        }
        let (_, info_id, bytes) = open_info_with_mount(&vault, OsStr::new(INFO), Some(mount))?;
        let (original, _, _) = parse_info(&bytes, self)?;
        let original_from_intent = Path::new(OsStr::from_bytes(&intent.original));
        let data = Path::new(OsStr::from_bytes(&intent.data));
        let info_path = Path::new(OsStr::from_bytes(&intent.info));
        let slot_name = data
            .file_name()
            .ok_or_else(|| invalid("Missing restore slot"))?;
        let info_name = info_name(slot_name)?;
        if original != original_from_intent
            || original.starts_with(self.trash.root())
            || self.trash.root().starts_with(&original)
            || data != files.path().join(slot_name)
            || info_path != info.path().join(&info_name)
            || !intent.info_identity.matches(&vault, info_id)?
        {
            return Ok(());
        }
        let verify_completion = || -> io::Result<()> {
            ensure_absent(files, slot_name)?;
            ensure_absent(info, &info_name)?;
            local_path(&original, mounts)?;
            let target_mount = mounts.resolve(&original).map_err(mount_error)?.id;
            let (target, target_name) = anchor::resolve_parent(&original)?;
            check_mount_at(&target, &target_name, Some(target_mount))?;
            let actual = FileIdentity::from_stat(&target.stat_child(&target_name)?);
            if actual.dev != files.stat_self()?.st_dev {
                return Err(invalid("Restored data is on a different filesystem"));
            }
            if intent.data_identity.file.dev != actual.dev {
                let filesystem = read_restore_filesystem(files)?;
                if filesystem.is_none() || filesystem != read_restore_filesystem(&target)? {
                    return Err(invalid("Restore filesystem could not be verified"));
                }
            }
            if !intent.data_identity.matches_at(
                &target,
                &target_name,
                actual,
                Some(target_mount),
            )? {
                return Err(invalid("Restore completion could not be verified"));
            }
            Ok(())
        };
        verify_completion()?;
        let id = FileIdentity::from_stat(&vault.stat_self()?);
        let path = info.path().join(name);
        let tree = BTreeMap::from([
            (path.clone(), id),
            (path.join(INTENT), intent_id),
            (path.join(INFO), info_id),
        ]);
        // The exact inventory rejects extra files, including History's marker.
        // Move only the verified record to a private name before any unlink.
        let claimed = if retiring {
            name.to_os_string()
        } else {
            OsString::from(format!("{RETIRING}{suffix}"))
        };
        let claimed_path = info.path().join(&claimed);
        if retiring {
            verify_at_with_mount(info, name, &path, &tree, cancel, Some(mount))?;
        } else {
            move_checked_on_mount(
                info,
                name,
                &path,
                info,
                &claimed,
                &claimed_path,
                &tree,
                cancel,
                Some(mount),
            )?;
        }
        if let Err(error) = verify_completion() {
            if !retiring
                && verify_at_with_mount(
                    info,
                    &claimed,
                    &claimed_path,
                    &remap(&tree, &path, &claimed_path)?,
                    &CancelToken::new(),
                    Some(mount),
                )
                .is_ok()
            {
                anchor::rename_noreplace(info, &claimed, info, name)?;
                rustix::fs::fsync(info.as_fd())?;
            }
            return Err(error);
        }
        let verify_claim = || -> io::Result<()> {
            check_mount_at(info, &claimed, Some(mount))?;
            inode_dir(&info.open_child_dir(&claimed)?, id)
        };
        verify_claim()?;
        for (file, expected) in [(INFO, info_id), (INTENT, intent_id)] {
            let file = OsStr::new(file);
            check_mount_at(&vault, file, Some(mount))?;
            if FileIdentity::from_stat(&vault.stat_child(file)?) != expected {
                return Err(invalid("Restore metadata changed before retirement"));
            }
            rustix::fs::unlinkat(vault.as_fd(), file, AtFlags::empty())?;
        }
        rustix::fs::fsync(vault.as_fd())?;
        verify_claim()?;
        rustix::fs::unlinkat(info.as_fd(), &claimed, AtFlags::REMOVEDIR)?;
        rustix::fs::fsync(info.as_fd())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs};

    thread_local! {
        pub(super) static ZERO_FSID: Cell<bool> = const { Cell::new(false) };
    }

    #[test]
    fn zero_fsid_restore_retires_only_when_device_is_unchanged() {
        let (root, location, original) = super::super::tests::fixture();
        let cancel = CancelToken::new();
        let trashed = location.trash_path(&original, &cancel).unwrap();
        let restored = location.restore(&trashed, &cancel).unwrap();
        let vault = restored.info_path().parent().unwrap().to_path_buf();
        drop(restored);
        let intent_path = vault.join(INTENT);
        let mut intent: RestoreIntent =
            serde_json::from_slice(&fs::read(&intent_path).unwrap()).unwrap();
        intent.data_identity.filesystem = None;
        intent.info_identity.filesystem = None;
        intent.data_identity.file.dev ^= 1;
        fs::write(&intent_path, serde_json::to_vec(&intent).unwrap()).unwrap();
        ZERO_FSID.set(true);

        assert!(location.list().unwrap().is_empty());
        assert!(
            vault.exists(),
            "a different device needs a stable filesystem ID"
        );

        intent.data_identity.file.dev = trashed.data.dev;
        fs::write(&intent_path, serde_json::to_vec(&intent).unwrap()).unwrap();
        assert!(location.list().unwrap().is_empty());
        assert!(
            !vault.exists(),
            "the same device can prove completion without an FSID"
        );
        assert_eq!(FileIdentity::of_path(&original).unwrap(), trashed.data);
        ZERO_FSID.set(false);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn completed_legacy_restore_with_raw_path_retires_after_receipt_is_dropped() {
        let (root, location, original) = super::super::tests::fixture();
        let raw = original.with_file_name(OsStr::from_bytes(b"bad-\xff\xfe-name.txt"));
        fs::rename(original, &raw).unwrap();
        let cancel = CancelToken::new();
        let trashed = location.trash_path(&raw, &cancel).unwrap();
        let restored = location.restore(&trashed, &cancel).unwrap();
        let vault = restored.info_path().parent().unwrap().to_path_buf();
        assert!(location.list().unwrap().is_empty());
        assert!(
            vault.exists(),
            "a live receipt may still be admitted to History"
        );
        drop(restored);

        let intent_path = vault.join(INTENT);
        let mut intent: RestoreIntent =
            serde_json::from_slice(&fs::read(&intent_path).unwrap()).unwrap();
        intent.version = 1;
        for identity in [&mut intent.data_identity, &mut intent.info_identity] {
            identity.filesystem = None;
            identity.mode = None;
        }
        fs::write(intent_path, serde_json::to_vec(&intent).unwrap()).unwrap();

        assert!(location.list().unwrap().is_empty());
        assert!(!vault.exists());
        assert_eq!(FileIdentity::of_path(&raw).unwrap(), trashed.data);
        assert_eq!(fs::read(raw).unwrap(), b"original");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dropped_receipt_releases_the_lock_a_spawning_child_still_shares() {
        let (root, location, original) = super::super::tests::fixture();
        let cancel = CancelToken::new();
        let trashed = location.trash_path(&original, &cancel).unwrap();
        let restored = location.restore(&trashed, &cancel).unwrap();
        let vault = restored.info_path().parent().unwrap().to_path_buf();
        // A child between fork and exec holds this same open file description.
        let child_copy = rustix::io::fcntl_dupfd_cloexec(restored.vault.as_fd(), 0).unwrap();
        let second = restored.clone();
        drop(restored);
        assert!(location.list().unwrap().is_empty());
        assert!(vault.exists(), "another copy of the receipt is still live");
        drop(second);
        assert!(location.list().unwrap().is_empty());
        assert!(!vault.exists());
        drop(child_copy);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn interrupted_restore_with_data_still_in_trash_keeps_its_record() {
        let (root, location, original) = super::super::tests::fixture();
        let cancel = CancelToken::new();
        let trashed = location.trash_path(&original, &cancel).unwrap();
        let restored = location.restore(&trashed, &cancel).unwrap();
        let vault = restored.info_path().parent().unwrap().to_path_buf();
        drop(restored);
        let data = trashed.data_path();
        fs::rename(&original, &data).unwrap();

        assert!(location.list().unwrap().is_empty());
        assert!(vault.join(INTENT).exists());
        assert_eq!(fs::read(vault.join(INFO)).unwrap(), trashed.info_bytes);
        assert_eq!(FileIdentity::of_path(&data).unwrap(), trashed.data);
        assert!(!original.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn original_replaced_with_different_inode_keeps_its_restore_record() {
        let (root, location, original) = super::super::tests::fixture();
        let cancel = CancelToken::new();
        let trashed = location.trash_path(&original, &cancel).unwrap();
        let restored = location.restore(&trashed, &cancel).unwrap();
        let vault = restored.info_path().parent().unwrap().to_path_buf();
        drop(restored);
        let moved = root.join("held-original");
        fs::rename(&original, &moved).unwrap();
        fs::copy(&moved, &original).unwrap();
        File::options()
            .write(true)
            .open(&original)
            .unwrap()
            .set_modified(fs::metadata(&moved).unwrap().modified().unwrap())
            .unwrap();
        let replacement = FileIdentity::of_path(&original).unwrap();
        assert_ne!(replacement.ino, trashed.data.ino);
        assert_eq!(
            FileIdentity {
                ino: trashed.data.ino,
                ..replacement
            },
            trashed.data
        );

        assert!(location.list().unwrap().is_empty());
        assert!(vault.join(INTENT).exists());
        assert_eq!(fs::read(vault.join(INFO)).unwrap(), trashed.info_bytes);
        assert_eq!(FileIdentity::of_path(&original).unwrap(), replacement);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn completed_restore_with_renumbered_device_and_stable_fsid_retires() {
        let (root, location, original) = super::super::tests::fixture();
        let cancel = CancelToken::new();
        let trashed = location.trash_path(&original, &cancel).unwrap();
        let restored = location.restore(&trashed, &cancel).unwrap();
        let vault = restored.info_path().parent().unwrap().to_path_buf();
        drop(restored);
        let intent_path = vault.join(INTENT);
        let mut intent: RestoreIntent =
            serde_json::from_slice(&fs::read(&intent_path).unwrap()).unwrap();
        // Model a Btrfs remount on a portable fixture: the recorded device
        // numbers change, while the filesystem IDs and inode fields agree.
        for identity in [&mut intent.data_identity, &mut intent.info_identity] {
            assert!(identity.filesystem.is_some());
            identity.file.dev ^= 1;
        }
        let filesystem = intent.data_identity.filesystem;
        intent.data_identity.filesystem = Some(
            serde_json::from_value(serde_json::json!({"kind":0x9123_683e_u64,"id":[1,2]})).unwrap(),
        );
        fs::write(&intent_path, serde_json::to_vec(&intent).unwrap()).unwrap();
        assert!(location.list().unwrap().is_empty());
        assert!(
            vault.exists(),
            "a different filesystem cannot prove completion"
        );

        intent.data_identity.filesystem = filesystem;
        fs::write(intent_path, serde_json::to_vec(&intent).unwrap()).unwrap();

        assert!(location.list().unwrap().is_empty());
        assert!(!vault.exists());
        assert_eq!(FileIdentity::of_path(&original).unwrap(), trashed.data);
        fs::remove_dir_all(root).unwrap();
    }
}
