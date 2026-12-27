//! What the window shows of a search everywhere (DESIGN §6.31).

use gust_core::everywhere::{Favour, Found, Index, Root, Snapshot};
use gust_core::location::{escape_for_display, LocationKey};
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// One for the process: all its windows and tabs search the same names.
pub static INDEX: LazyLock<Index> = LazyLock::new(Index::default);
/// More than this is not read by anyone; another letter narrows it.
pub const ROWS: usize = 100;
/// Rows whose pictures are worth rendering: about two screens.
const PICTURES: usize = 24;

/// Let go of every name, and hand the memory back. They were many small
/// blocks, most of which the allocator would otherwise keep for itself.
pub fn forget() {
    INDEX.clear();
    #[cfg(target_env = "gnu")]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: glibc's own function; it takes no pointer, may be called
        // from any thread, and only returns memory that is already free.
        unsafe { malloc_trim(0) };
    }
}

/// Rows as the search box draws them, and what they stand for.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    pub json: String,
    /// By the token in the row. Nothing else can be opened from the box.
    pub paths: HashMap<String, PathBuf>,
    pub pictures: Vec<(OsString, &'static str)>,
}

impl Shown {
    fn row(
        &mut self,
        path: &Path,
        is_dir: bool,
        group: &str,
        roots: &[&Root],
    ) -> serde_json::Value {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let token = LocationKey::local(path).to_token();
        if !is_dir && self.pictures.len() < PICTURES {
            if let Some(mime) = gust_core::mime::thumbnail_mime(name) {
                self.pictures.push((path.as_os_str().to_owned(), mime));
            }
        }
        self.paths.insert(token.clone(), path.to_path_buf());
        let kind = if is_dir {
            gust_core::EntryKind::Dir
        } else {
            gust_core::EntryKind::File
        };
        serde_json::json!({
            "token": token,
            "name": escape_for_display(name),
            "where": path.parent().map(|p| place(p, roots)).unwrap_or_default(),
            "d": is_dir,
            "look": gust_core::icons::key_for(name, kind, None, path),
            "group": group,
        })
    }
}

/// A folder as a person would say it: "Home/Pictures", "Stick/Photos".
fn place(folder: &Path, roots: &[&Root]) -> String {
    let inside = roots
        .iter()
        .find_map(|r| Some((r, folder.strip_prefix(&r.path).ok()?)));
    let Some((root, rest)) = inside else {
        return escape_for_display(folder.as_os_str());
    };
    let top = if root.label.is_empty() {
        "Home"
    } else {
        &root.label
    };
    let mut out = escape_for_display(OsStr::new(top));
    for part in rest {
        out.push('/');
        out.push_str(&escape_for_display(part));
    }
    out
}

pub fn results(query: &str, found: &Found, names: &Snapshot) -> Shown {
    let roots: Vec<&Root> = names.roots().collect();
    let mut shown = Shown::default();
    let rows: Vec<_> = found
        .hits
        .iter()
        .map(|hit| shown.row(&hit.path, hit.is_dir, "", &roots))
        .collect();
    shown.json = serde_json::json!({
        "query": query, "rows": rows, "total": found.total,
        "reading": names.reading, "known": names.items(), "limited": names.limited,
    })
    .to_string();
    shown
}

/// Before anything is typed: recent files and pinned folders that are still
/// there. Looks at the disk, so: on a worker, and only at searched places.
pub fn suggestions(favour: &Favour, roots: &[Root]) -> Shown {
    let near: Vec<&Root> = roots.iter().collect();
    let at_hand = |p: &&PathBuf| {
        near.iter()
            .any(|r| p.starts_with(&r.path) && !r.closed.iter().any(|c| p.starts_with(c)))
    };
    let mut shown = Shown::default();
    let mut rows = Vec::new();
    for (paths, group, most) in [
        (&favour.recent, "recent", 8),
        (&favour.folders, "pinned", 6),
    ] {
        let there = paths.iter().filter(at_hand).filter_map(|p| {
            let md = std::fs::symlink_metadata(p).ok()?;
            (md.is_dir() == (group == "pinned")).then_some(p)
        });
        for path in there.take(most) {
            rows.push(shown.row(path, group == "pinned", group, &near));
        }
    }
    shown.json = serde_json::json!({
        "query": "", "rows": rows, "total": rows.len(),
        // Home on a server is not crawled; the box says what to do instead.
        "nowhere": roots.is_empty(),
    })
    .to_string();
    shown
}

/// What the user already goes to. Reads two small files, so: on a worker.
pub fn favour() -> Favour {
    let pins = gust_core::bookmarks::default_path()
        .map(|p| gust_core::bookmarks::load(&p))
        .unwrap_or_default();
    Favour {
        recent: gust_core::recent::load(200)
            .into_iter()
            .map(|r| r.path)
            .collect(),
        folders: pins
            .into_iter()
            .filter(|b| b.uri.is_none())
            .map(|b| b.path)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gust_core::everywhere::Query;
    use gust_core::CancelToken;
    use std::os::unix::ffi::OsStrExt;

    fn home() -> (tempfile::TempDir, Root) {
        let dir = tempfile::tempdir().unwrap();
        let root = Root {
            path: dir.path().into(),
            label: String::new(),
            trust_times: true,
            closed: vec![dir.path().join("NAS")],
        };
        for p in ["Pictures/a.jpg", "Docs/a.txt", "NAS/a.txt"] {
            let p = dir.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"").unwrap();
        }
        (dir, root)
    }

    #[test]
    fn a_row_says_where_it_is_and_opens_exactly_that_file() {
        let (dir, root) = home();
        let odd = dir.path().join(OsStr::from_bytes(b"a\xff\n.txt"));
        std::fs::write(&odd, b"").unwrap();
        let index = Index::default();
        let cancel = CancelToken::new();
        index.refresh(&[root], false, &Favour::default(), &cancel, |_| {});
        let names = index.snapshot();
        let found = names
            .search(&Query::new("a"), false, ROWS, &cancel)
            .unwrap();
        let shown = results("a", &found, &names);
        let v: serde_json::Value = serde_json::from_str(&shown.json).unwrap();
        let rows = v["rows"].as_array().unwrap();
        assert_eq!(v["reading"], false);
        let row = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
        assert_eq!(row("a.jpg")["where"], "Home/Pictures");
        assert_eq!(shown.pictures.len(), 1);
        let odd_row = rows
            .iter()
            .find(|r| r["where"] == "Home" && r["d"] == false)
            .unwrap();
        let name = odd_row["name"].as_str().unwrap();
        assert!(!name.contains('\n'), "shown safely: {name:?}");
        let token = odd_row["token"].as_str().unwrap();
        assert_eq!(shown.paths[token], odd, "opened by its real bytes");
    }

    #[test]
    fn suggestions_are_there_and_never_on_the_network() {
        let (dir, root) = home();
        let at = |p: &str| dir.path().join(p);
        let favour = Favour {
            recent: vec![
                at("NAS/a.txt"),
                at("gone.txt"),
                at("Docs/a.txt"),
                "/etc/fstab".into(),
            ],
            folders: vec![at("Pictures"), at("NAS"), at("Docs/a.txt")],
        };
        let shown = suggestions(&favour, &[root]);
        let v: serde_json::Value = serde_json::from_str(&shown.json).unwrap();
        let got: Vec<_> = v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["name"].as_str().unwrap(), r["group"].as_str().unwrap()))
            .collect();
        assert_eq!(got, [("a.txt", "recent"), ("Pictures", "pinned")]);
        assert_eq!(v["nowhere"], false);
        let none = suggestions(&favour, &[]);
        assert!(none.paths.is_empty() && none.json.contains("\"nowhere\":true"));
    }
}
