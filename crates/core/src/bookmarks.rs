//! Bookmarks in the GTK format (`~/.config/gtk-3.0/bookmarks`).
//!
//! One entry per line: a URI, then optionally a space and a label. The file
//! is shared with Nautilus, Thunar and every GTK file dialog, so Gust keeps
//! every line it does not understand (sftp://, smb://, …) exactly as it was,
//! and writes atomically so a crash cannot leave the desktop's bookmarks
//! half-written.

use crate::clipboard::{path_to_uri, uri_to_path};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    /// Local folder, for `file://` entries.
    pub path: PathBuf,
    pub label: Option<String>,
    /// The original line for non-local entries, kept verbatim.
    pub uri: Option<String>,
}

impl Bookmark {
    /// What the sidebar shows.
    pub fn display(&self) -> String {
        if let Some(l) = &self.label {
            return l.clone();
        }
        if let Some((root, label)) = crate::location::place_root(&self.path) {
            if root == self.path
                && self
                    .path
                    .file_name()
                    .is_some_and(|name| name.as_encoded_bytes().starts_with(b"smb-share:"))
            {
                return label;
            }
        }
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned())
    }
    /// The URI and optional label without rewriting the GTK record.
    pub fn remote(&self) -> Option<(&str, Option<&str>)> {
        let line = self.uri.as_deref()?;
        let (uri, label) = line.split_once(' ').unwrap_or((line, ""));
        let (scheme, _) = uri.split_once(':')?;
        if scheme.is_empty()
            || !scheme.as_bytes()[0].is_ascii_alphabetic()
            || !scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
            || scheme.eq_ignore_ascii_case("file")
        {
            return None;
        }
        Some((uri, Some(label).filter(|label| !label.is_empty())))
    }
}

/// The default location, following `XDG_CONFIG_HOME`.
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("gtk-3.0/bookmarks"))
}

pub fn parse(text: &str) -> Vec<Bookmark> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let (uri, label) = match line.split_once(' ') {
                Some((u, l)) if !l.is_empty() => (u, Some(l.to_string())),
                _ => (line, None),
            };
            match uri_to_path(uri) {
                Some(path) => Bookmark {
                    path,
                    label,
                    uri: None,
                },
                None => Bookmark {
                    path: PathBuf::new(),
                    label: None,
                    uri: Some(line.to_string()),
                },
            }
        })
        .collect()
}

pub fn render(list: &[Bookmark]) -> String {
    let mut out = String::new();
    for b in list {
        match &b.uri {
            Some(raw) => out.push_str(raw),
            None => {
                out.push_str(&path_to_uri(&b.path));
                if let Some(l) = &b.label {
                    out.push(' ');
                    out.push_str(l);
                }
            }
        }
        out.push('\n');
    }
    out
}

pub fn add(list: &mut Vec<Bookmark>, path: PathBuf) {
    if list.iter().any(|b| b.uri.is_none() && b.path == path) {
        return;
    }
    list.push(Bookmark {
        path,
        label: None,
        uri: None,
    });
}

pub fn remove(list: &mut Vec<Bookmark>, path: &Path) {
    list.retain(|b| !(b.uri.is_none() && b.path == path));
}

pub fn load(file: &Path) -> Vec<Bookmark> {
    std::fs::read_to_string(file)
        .map(|t| parse(&t))
        .unwrap_or_default()
}

/// Write via a temporary file in the same folder and rename it into place.
pub fn save(file: &Path, list: &[Bookmark]) -> std::io::Result<()> {
    let dir = file
        .parent()
        .ok_or_else(|| std::io::Error::other("no parent folder"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".bookmarks.gust-{}", std::process::id()));
    std::fs::write(&tmp, render(list))?;
    std::fs::rename(&tmp, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Caller supplies the worker's mount snapshot. An unknown mount, symlink, or
/// automount component stays unknown, including when it precedes the leaf.
pub fn directory_available(path: &Path, mounts: &crate::mount_table::MountInfo) -> Option<bool> {
    use rustix::fs::{
        open, openat, statx, AtFlags, FileType, Mode, OFlags, StatxAttributes, StatxFlags,
    };
    use std::path::Component;

    if !path.is_absolute() {
        return None;
    }
    let mut prefix = PathBuf::from("/");
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut dir = open("/", flags, Mode::empty()).ok()?;
    for component in path.components() {
        let name = match component {
            Component::RootDir => continue,
            Component::Normal(name) => name,
            _ => return None,
        };
        prefix.push(name);
        let fs = &mounts.resolve(&prefix).ok()?.fs_type;
        if crate::stall::can_stall(fs) || fs.starts_with("fuse.") {
            return None;
        }
        // O_PATH can hold an untriggered automount. Keep the parent held
        // while walking so a replaced ancestor cannot become a followed link.
        let child = match openat(&dir, name, flags, Mode::empty()) {
            Ok(child) => child,
            Err(rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR) => return Some(false),
            Err(_) => return None,
        };
        let stat = statx(
            &child,
            "",
            AtFlags::EMPTY_PATH | AtFlags::NO_AUTOMOUNT | AtFlags::SYMLINK_NOFOLLOW,
            StatxFlags::TYPE | StatxFlags::INO,
        )
        .ok()?;
        if stat.stx_attributes.contains(StatxAttributes::AUTOMOUNT) {
            return None;
        }
        match FileType::from_raw_mode(stat.stx_mode.into()) {
            FileType::Directory => dir = child,
            FileType::Symlink => return None,
            _ => return Some(false),
        }
    }
    Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mount_table::MountInfo;

    #[test]
    fn smb_root_bookmarks_use_the_path_bar_label() {
        let pins = parse(concat!(
            "file:///run/user/1000/gvfs/smb-share%3Aserver%3Dnas%2Cshare%3Dphotos\n",
            "file:///run/user/1000/gvfs/smb-share%3Aserver%3Dnas%2Cshare%3Dphotos/2024\n",
            "file:///run/user/1000/gvfs/smb-share%3Aserver%3Dnas%2Cshare%3Dphotos Family\n",
        ));
        assert_eq!(
            pins.iter().map(Bookmark::display).collect::<Vec<_>>(),
            ["photos on nas", "2024", "Family"]
        );
    }

    #[test]
    fn bookmark_availability_is_async_and_skips_autofs() {
        let table = MountInfo::parse(
            b"1 0 0:1 / / rw - ext4 /dev/a rw\n2 1 0:2 / /tmp rw - autofs systemd rw\n",
        )
        .unwrap();
        assert_eq!(directory_available(Path::new("/tmp"), &table), None);
        assert_eq!(directory_available(Path::new("/tmp/missing"), &table), None);
        let source = include_str!("../../app/src/bridge.rs");
        let entry = source
            .split("fn request_bookmarks(self: Pin<&mut Self>")
            .nth(1)
            .unwrap();
        let entry = entry.split("fn bookmark_add").next().unwrap();
        assert!(entry.find(".spawn(move ||").unwrap() < entry.find("directory_available").unwrap());
        assert!(include_str!("bookmarks.rs")
            .contains("AtFlags::NO_AUTOMOUNT | AtFlags::SYMLINK_NOFOLLOW"));
    }
}
