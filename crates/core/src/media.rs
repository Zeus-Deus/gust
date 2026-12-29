//! One viewer for the visible images, audio and video (DESIGN §6.18.1).

use crate::entry::{Entry, EntryKind};
use crate::mime::{category_for_name, Category};
use std::ffi::OsStr;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// The viewer's Wayland app id: its own, so floating it leaves an `mpv` the
/// user starts themselves alone.
const APP_ID: &str = "gust-media";

/// Floats the viewer over the tiled windows. A rule and not a dispatch, so the
/// window never appears tiled first. The global keeps one rule however many
/// times this runs; a config reload drops both, and the next launch adds them.
const FLOAT_RULE: &str = "if not gust_media_rule then gust_media_rule = hl.window_rule({ \
    match = { class = \"^gust-media$\" }, float = true, center = true }) end";

/// Without Hyprland, or with one that has no Lua rules, the viewer opens as
/// any other window does.
fn float_viewer() {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return;
    }
    let _ = Command::new("hyprctl")
        .args(["eval", FLOAT_RULE])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// A snapshot of the displayed media order, independent of later model changes.
#[derive(Debug, PartialEq, Eq)]
pub struct Playlist {
    paths: Vec<PathBuf>,
    start: usize,
}

impl Playlist {
    /// Uses cached names/types only; no directory reads or metadata requests.
    pub fn from_entries<'a>(
        directory: &Path,
        entries: impl IntoIterator<Item = &'a Entry>,
        selected: &OsStr,
    ) -> Option<Self> {
        if !directory.is_absolute() {
            return None;
        }
        let mut paths = Vec::new();
        let mut start = None;
        for entry in entries {
            if entry.kind != EntryKind::File
                || !matches!(
                    category_for_name(&entry.name),
                    Category::Image | Category::Audio | Category::Video
                )
            {
                continue;
            }
            if entry.name == selected {
                start = Some(paths.len());
            }
            paths.push(directory.join(&entry.name));
        }
        Some(Self {
            paths,
            start: start?,
        })
    }

    /// Files chosen by name rather than from a listing: a search result, a
    /// recent file, a selection. `None` unless every one is a media file, so
    /// a mixed choice keeps its own applications.
    pub fn from_paths(paths: &[PathBuf]) -> Option<Self> {
        let media = |path: &PathBuf| {
            path.is_absolute()
                && matches!(
                    category_for_name(path.file_name().unwrap_or_default()),
                    Category::Image | Category::Audio | Category::Video
                )
                && path.is_file()
        };
        (!paths.is_empty() && paths.iter().all(media)).then(|| Self {
            paths: paths.to_vec(),
            start: 0,
        })
    }

    fn command(&self, player: &Path) -> Command {
        let mut command = Command::new(player);
        crate::childenv::for_user_app(&mut command);
        command.args([
            "--no-terminal",
            "--force-window=yes",
            // mpv would pick Vulkan first. On NVIDIA cards that can run out of
            // the card memory the CPU reaches directly (often 256 MB, shared
            // by every app), and the window then stays empty.
            "--gpu-api=opengl,vulkan",
            // As large as the picture, within what suits a floating window.
            "--autofit-larger=80%x80%",
            "--autofit-smaller=40%x40%",
            "--image-display-duration=inf",
            "--keep-open=always",
            // EOF must not carry an automatic pause into neighbouring media.
            "--keep-open-pause=no",
            "--loop-playlist=no",
            "--shuffle=no",
            "--autocreate-playlist=no",
            "--input-terminal=no",
            "--title=${filename} — Gust · ${playlist-pos-1}/${playlist-count}",
            "--osd-playing-msg=${filename} (${playlist-pos-1}/${playlist-count})",
            "--input-commands-append=keybind LEFT 'playlist-prev weak'",
            "--input-commands-append=keybind RIGHT 'playlist-next weak'",
            "--input-commands-append=keybind UP 'add video-zoom 0.1'",
            "--input-commands-append=keybind DOWN 'add video-zoom -0.1'",
            "--input-commands-append=keybind Shift+LEFT 'seek -5'",
            "--input-commands-append=keybind Shift+RIGHT 'seek 5'",
            "--input-commands-append=keybind ESC quit",
            "--playlist=-",
        ]);
        command.arg(format!("--wayland-app-id={APP_ID}"));
        command.arg(format!("--playlist-start={}", self.start));
        command
    }

    /// Spawn and feed the player on a worker. The caller reaps the child.
    pub fn launch(&self, player: &Path) -> io::Result<Child> {
        float_viewer();
        let mut child = self
            .command(player)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        // URI encoding keeps a newline, '#', '%' or non-UTF-8 byte inside
        // one filename, rather than creating another playlist entry.
        let result = self.write_m3u(child.stdin.take().expect("piped stdin"));
        if let Err(error) = result {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok(child)
    }

    fn write_m3u(&self, mut writer: impl Write) -> io::Result<()> {
        writer.write_all(b"#EXTM3U\n")?;
        for path in &self.paths {
            writeln!(writer, "{}", crate::clipboard::path_to_uri(path))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn mixed_media_keeps_display_order_and_selected_position() {
        let entries = [
            Entry::new("z.MP4".into(), EntryKind::File),
            Entry::new("skip.txt".into(), EntryKind::File),
            Entry::new("folder.png".into(), EntryKind::Dir),
            Entry::new("song.m4a".into(), EntryKind::File),
            Entry::new("app.AppImage".into(), EntryKind::File),
            Entry::new("photo.HEIC".into(), EntryKind::File),
            Entry::new("link.jpg".into(), EntryKind::Symlink),
            Entry::new("pipe.wav".into(), EntryKind::Special),
        ];
        let playlist =
            Playlist::from_entries(Path::new("/media"), &entries, OsStr::new("song.m4a")).unwrap();
        assert_eq!(playlist.start, 1);
        assert_eq!(
            playlist.paths,
            ["/media/z.MP4", "/media/song.m4a", "/media/photo.HEIC"].map(PathBuf::from)
        );
        assert!(
            Playlist::from_entries(Path::new("/media"), &entries, OsStr::new("skip.txt")).is_none()
        );
        assert!(
            Playlist::from_entries(Path::new("/media"), &entries, OsStr::new("absent.png"))
                .is_none()
        );
        assert!(
            Playlist::from_entries(Path::new("relative"), &entries, OsStr::new("z.MP4")).is_none()
        );
    }

    #[test]
    fn chosen_paths_play_only_when_every_one_is_a_media_file() {
        let dir = std::env::temp_dir().join(format!("gust-media-paths-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder.png")).unwrap();
        let [photo, clip, notes] = ["b.png", "a.mp4", "notes.txt"].map(|name| dir.join(name));
        for path in [&photo, &clip, &notes] {
            std::fs::write(path, b"x").unwrap();
        }
        let chosen = Playlist::from_paths(&[photo.clone(), clip.clone()]).unwrap();
        assert_eq!(chosen.start, 0);
        assert_eq!(chosen.paths, [photo.clone(), clip]);
        for refused in [
            vec![],
            vec![photo.clone(), notes],
            vec![photo, dir.join("gone.png")],
            vec![dir.join("folder.png")],
            vec![PathBuf::from("relative.png")],
        ] {
            assert_eq!(Playlist::from_paths(&refused), None, "{refused:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn playlist_round_trips_hostile_and_raw_names_without_extra_entries() {
        let entries = [
            Entry::new("- image #1\n; $(touch nope) %.png".into(), EntryKind::File),
            Entry::new(
                OsString::from_vec(b"raw-\xff.jpg".to_vec()),
                EntryKind::File,
            ),
        ];
        let playlist =
            Playlist::from_entries(Path::new("/media"), &entries, &entries[1].name).unwrap();
        let mut bytes = Vec::new();
        playlist.write_m3u(&mut bytes).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(text.lines().count(), 3);
        let decoded: Vec<_> = text
            .lines()
            .skip(1)
            .map(|line| crate::clipboard::uri_to_path(line).unwrap())
            .collect();
        assert_eq!(decoded, playlist.paths);
        let command = playlist.command(Path::new("mpv"));
        let args: Vec<_> = command.get_args().map(|a| a.to_str().unwrap()).collect();
        assert!(args.contains(&"--playlist-start=1"));
        // The rule floats the window by this name; the two must agree.
        assert!(args.contains(&"--wayland-app-id=gust-media"));
        assert!(FLOAT_RULE.contains(&format!("^{APP_ID}$")));
        // Vulkan is only the fallback: NVIDIA cards can run out of the memory
        // it needs, and mpv then shows an empty window instead of failing.
        assert!(args.contains(&"--gpu-api=opengl,vulkan"));
        assert!(args.contains(&"--input-commands-append=keybind LEFT 'playlist-prev weak'"));
        assert!(args.contains(&"--input-commands-append=keybind RIGHT 'playlist-next weak'"));
        assert!(args.contains(&"--input-commands-append=keybind UP 'add video-zoom 0.1'"));
        assert!(args.contains(&"--input-commands-append=keybind DOWN 'add video-zoom -0.1'"));
        assert!(!args.iter().any(|a| a.contains("touch nope")));
    }
}
