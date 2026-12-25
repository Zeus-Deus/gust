use gust_core::lister::CancelToken;
use gust_core::location::{escape_for_display, PathToken};
use gust_ops::trash::{
    self, DeletePlan, PlannedTrash, TrashDir, TrashEntry, TrashLocation, TrashReceipt,
};
use gust_ops::FileIdentity;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) struct DeleteRequest {
    pub folder: PathBuf,
    pub paths: Vec<PathBuf>,
    pub plan: DeletePlan,
}

pub(crate) type UndoBatch = Vec<(Arc<TrashReceipt>, String)>;

pub(crate) fn label(path: &Path) -> String {
    escape_for_display(path.file_name().unwrap_or(path.as_os_str()))
}

pub(crate) fn execute(request: DeleteRequest) -> (UndoBatch, Result<String, String>) {
    let mut receipts = Vec::new();
    let message = match request.plan {
        DeletePlan::Trash(items) => {
            let cancel = CancelToken::new();
            let mut result = Ok(String::new());
            let mut remaining = PlannedTrash::MAX_BATCH_ENTRIES;
            for item in items {
                let name = label(item.path());
                match item.execute(remaining, &cancel) {
                    Ok(receipt) => {
                        remaining -= receipt.inventory_len();
                        receipts.push((Arc::new(receipt), name));
                    }
                    Err(error) => {
                        let error = trash::io_words(&error);
                        result = Err(if receipts.is_empty() {
                            format!("{name}: {error}")
                        } else {
                            format!("Moved {}, then stopped — {name}: {error}", receipts.len())
                        });
                        break;
                    }
                }
            }
            result
        }
        DeletePlan::Permanent(expected) => permanent(&request.folder, &request.paths, expected),
        DeletePlan::Refused(why) => Err(why),
    };
    (receipts, message)
}

fn permanent(
    folder: &Path,
    paths: &[PathBuf],
    expected: Vec<FileIdentity>,
) -> Result<String, String> {
    match trash::plan_delete(paths, folder, TrashDir::home().as_ref()) {
        DeletePlan::Trash(_) => return Err("Trash is available here — nothing was deleted.".into()),
        DeletePlan::Refused(why) => return Err(why),
        DeletePlan::Permanent(current) if current == expected => {}
        DeletePlan::Permanent(_) => {
            return Err("The selected items changed; nothing was deleted.".into())
        }
    }
    let mut total = gust_ops::permanent::Removed::default();
    for (path, expected) in paths.iter().zip(expected) {
        if !FileIdentity::of_path(path).is_ok_and(|current| expected.matches(&current)) {
            let message = format!("{} changed after Delete was requested.", label(path));
            return Err(if total.total() == 0 {
                message
            } else {
                format!("{} {message}", total.summary())
            });
        }
        // Mountinfo alone does not expose a nested Btrfs subvolume. Its
        // permanent-delete worker checks every descendant's device before acting.
        let removed = if gust_core::stall::fstype_for(path).as_deref() == Some("btrfs") {
            gust_ops::permanent::delete_permanently_with_progress(
                folder,
                path,
                Some(gust_ops::journal::RecordedIdentity::from(expected)),
                &CancelToken::new(),
                |_| {},
            )
            .map_err(|error| error.to_string())
        } else {
            gust_ops::permanent::delete_permanently(folder, path).map_err(|error| error.message())
        };
        match removed {
            Ok(removed) => {
                total.files += removed.files;
                total.dirs += removed.dirs;
            }
            Err(error) if total.total() == 0 => return Err(error),
            Err(error) => return Err(format!("{} {error}", total.summary())),
        }
    }
    Ok(total.summary())
}

pub(crate) fn undo(batch: UndoBatch) -> (UndoBatch, String) {
    let cancel = CancelToken::new();
    let mut restored = 0;
    let mut failed = Vec::new();
    let mut keep = Vec::new();
    for (receipt, name) in batch {
        match receipt.location.restore(&receipt, &cancel) {
            Ok(_) => restored += 1,
            Err(error) => {
                failed.push(format!("{name}: {}", trash::io_words(&error)));
                keep.push((receipt, name));
            }
        }
    }
    let message = if restored == 0 || failed.is_empty() {
        failed.join("; ")
    } else {
        format!(
            "Restored {restored}; {} could not be undone: {}",
            failed.len(),
            failed.join("; ")
        )
    };
    (keep, message)
}

#[derive(Clone)]
pub(crate) struct ListedTrash {
    pub location: TrashLocation,
    pub entry: TrashEntry,
}

impl ListedTrash {
    pub fn json(&self, token: String) -> serde_json::Value {
        let parent = self.entry.original.parent().unwrap_or(Path::new("/"));
        let when = self.entry.deleted.replace('T', " ");
        serde_json::json!({"token":token,"shown":label(&self.entry.original),
            "from":escape_for_display(parent.as_os_str()),
            "folder":PathToken::from_path(parent).map(|p| p.to_token()),
            "when":when.get(..16).unwrap_or(&when)})
    }
}

pub(crate) fn list() -> (Vec<ListedTrash>, String) {
    let locations = match trash::existing_locations(TrashDir::home().as_ref()) {
        Ok(locations) => locations,
        Err(error) => return (Vec::new(), error.to_string()),
    };
    let mut rows = Vec::new();
    let mut issue = String::new();
    for location in locations {
        match location.list() {
            Ok(entries) => {
                rows.extend(entries.into_iter().take(2000).map(|entry| ListedTrash {
                    location: location.clone(),
                    entry,
                }));
                rows.sort_by(|a, b| b.entry.deleted.cmp(&a.entry.deleted));
                rows.truncate(2000);
            }
            Err(error) if issue.is_empty() => {
                issue = format!(
                    "Could not read Trash at {}: {error}",
                    location.trash.root().display()
                );
            }
            Err(_) => {}
        }
    }
    (rows, issue)
}
