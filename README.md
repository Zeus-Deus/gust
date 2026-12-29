# Gust

A fast, calm file manager for [Omarchy](https://omarchy.org). It opens your own files, USB drives, phones, other computers and cloud storage in one window, and follows your Omarchy theme.

![Gust showing a home folder: large coloured folders above the files](docs/screens/readme/home.webp)

| | |
|:-:|:-:|
| ![A folder of photos as a mosaic](docs/screens/readme/pictures.webp)<br>Photos as a mosaic | ![Browse, with a folder's pictures beside the file list](docs/screens/readme/browse.webp)<br>Browse: look inside before you open |
| ![Search finding notes for the mistyped word notse](docs/screens/readme/search.webp)<br>Search every name, typing mistakes included | ![Gust in the Catppuccin Latte theme](docs/screens/readme/catppuccin-latte.webp)<br>Follows your Omarchy theme, light or dark |

## Install

On Omarchy, this installs Gust and makes it your default file manager:

```sh
yay -S gust-fm && gust --default on && gust --bind-keys on && gust --file-dialogs on
```

This brings your old file manager back and removes Gust:

```sh
gust --default off && gust --bind-keys off && gust --file-dialogs off && yay -R gust-fm
```

Run that line before removing Gust any other way, otherwise your settings keep pointing at an app that is gone. To go back but keep Gust installed, leave off the last part.

If you only want to try it, run `yay -S gust-fm` and start `gust`. Your current file manager stays in charge until you turn these on, here or in Settings (`Ctrl+,`):

| Command | What it changes |
|---|---|
| `gust --default on` | Folders you open from other apps, and "Show in folder" |
| `gust --bind-keys on` | `Super+Shift+F` on Omarchy, and `Super+Alt+Shift+F`, which opens the terminal's folder |
| `gust --file-dialogs on` | The Open and Save windows of other apps |

`yay` compiles Gust on your computer, so the first install takes a few minutes. The package is called `gust-fm` because `gust` on the AUR is a weather app.

Keep Folio, Omarchy's own file manager, installed. Omarchy still uses it for zip files and a few of its own shortcuts.

## What it does

- Shows folders as a grid, a list, or folders above a list. Browse (`F4`) puts a live preview beside your files.
- Finds any file name in your home folder and on plugged-in drives as you type. You can also search inside files, one folder at a time.
- Previews text, images, PDFs, audio, video and archives when you press `Space`.
- Undoes copies, moves, renames and trashing with `Ctrl+Z`. If a file changed in the meantime, Gust leaves it alone and tells you.
- Opens tabs and two panes side by side, renames many files at once, and adds colour tags.
- Makes and extracts archives.

## Useful keys

| Key | Action |
|---|---|
| `Ctrl+F` | Search everywhere |
| `Ctrl+Shift+F` | Search this folder and below |
| `Space` | Quick Look |
| `F4` | Browse |
| `F3` | Two panes |
| `Ctrl+L` | Go to a folder or path |
| `:` | All commands |
| `F1` | All keys |

These are the standard keys. Settings also has Vim, Mac and Windows sets.

## Phones, other computers and the cloud

Plugged-in drives and phones appear in the sidebar. For anything else, choose **Connect…**. It lists the computers in your SSH config and on Tailscale, and it can add Windows or NFS shares and cloud storage (through rclone). Gust connects only when you ask it to.

You can also swap files with your phone, tablet or other computers over Tailscale. Choose **Connect…**, then **Send or get files…**:

- **To the device:** select your files first, then pick the device. Right-clicking the files and choosing **More**, then **Send a copy to a device…** does the same.
- **From the device:** share to your computer with the Tailscale app. In Gust, choose **Check for files**. They land in `~/Gust Inbox`.
- **Let your devices open a folder:** choose **Turn On…**. Anyone your Tailscale network's rules allow can then open, change and delete files in that folder, including other people. This needs Taildrive, which is still in alpha, enabled on your network.

## Before you rely on it

Gust is at version 0.1, so keep backups of anything you can't lose. Deleting permanently always asks first and can't be undone.

Local files have had the most testing. Phones, USB drives and cloud accounts have had less, and I'd like to hear how they work for you. Report problems in [Issues](https://github.com/Zeus-Deus/gust/issues).

Gust is made for Omarchy. It needs Qt 6.11.2 or newer and has a fallback colour theme for other desktops, but those are not tested.

## For AI agents

`gust --mcp` lets an AI agent send files to a phone or USB drive plugged into your computer, or to your devices on Tailscale. It can only copy: it never replaces or deletes anything on the device, and it never sends hidden files. To add it to Claude Code:

```sh
claude mcp add --scope user gust -- gust --mcp
```

## Build from source

You need Rust 1.90 or newer, Qt 6.11.2 or newer, a C++ compiler, pkg-config, and the development files for D-Bus, GLib and libarchive. The [PKGBUILD](PKGBUILD) lists the tools Gust uses while running.

```sh
git clone https://github.com/Zeus-Deus/gust.git
cd gust
cargo build --release --locked -p gust-app
cargo build --release --locked -p gust-ops --bin gust-archive-helper
./target/release/gust
```

Use the package if you want Gust to handle Open and Save windows. A source build does not register them.

`just test` runs the library tests and `just lint` the source checks. More for contributors:

- [Testing](docs/TESTING.md)
- [Design](docs/DESIGN.md)
- [Omarchy integration](docs/omarchy.md)
- [What has been tested, and how](docs/STATUS.md)

## License

[MIT](LICENSE)
