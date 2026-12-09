#!/usr/bin/env python3
"""Exercise list navigation and input in an owned headless Wayland session."""
import argparse
from datetime import datetime, timedelta, timezone
import json
import os
from pathlib import Path
import shlex
import shutil
import signal
import subprocess
import tempfile
import time

TOOLS = ("labwc", "dbus-daemon", "wlr-randr", "wtype", "grim", "wayland-scanner", "cc", "pkg-config")
WIDTH, HEIGHT = 1280, 900


def wait(check, description, timeout=5):
    until = time.monotonic() + timeout
    while time.monotonic() < until:
        result = check()
        if result:
            return result
        time.sleep(0.02)
    raise AssertionError(description)


def stop(process):
    if process and process.poll() is None:
        os.killpg(process.pid, signal.SIGTERM)
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait(timeout=3)


class Lab:
    def __init__(self, path, output, binary):
        self.path, self.output, self.binary = path, output, binary
        self.runtime, self.config, self.home = (path / n for n in ("r", "config", "home"))
        self.state_path = path / "state.json"
        self.app = None
        self.children = []
        self.logs = []
        stubs = path / "stubs"
        for directory in (self.runtime, self.config / "labwc", self.home, stubs, self.config / "gust"):
            directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        for command in ("xdg-open", "xdg-terminal-exec", "systemctl", "udisksctl", "pkexec", "rclone",
                        "ssh", "sshfs", "sudo", "tailscale", "zoxide", "gio"):
            stub = stubs / command
            stub.write_text("#!/bin/sh\nexit 1\n")
            stub.chmod(0o700)
        lsblk = stubs / "lsblk"
        lsblk.write_text('#!/bin/sh\necho \'{"blockdevices":[]}\'\n')
        lsblk.chmod(0o700)
        self.env = {
            "PATH": f"{stubs}:/usr/bin:/bin",
            "HOME": str(self.home),
            "LANG": "C.UTF-8",
            "TZ": "UTC",
            "XDG_RUNTIME_DIR": str(self.runtime),
            "XDG_CONFIG_HOME": str(self.config),
            "XDG_DATA_HOME": str(path / "data"),
            "XDG_STATE_HOME": str(path / "state"),
            "XDG_CACHE_HOME": str(path / "cache"),
            "GUST_OMARCHY_STATE": str(path / "theme"),
            "GUST_QA_STATE": str(self.state_path),
            "GUST_OPTIMIZATION_LAB": str(path),
            "QT_QPA_PLATFORM": "wayland",
            "QT_QUICK_BACKEND": "software",
            "WLR_BACKENDS": "headless",
            "WLR_RENDERER": "pixman",
            "WLR_LIBINPUT_NO_DEVICES": "1",
            "WLR_HEADLESS_OUTPUTS": "1",
            "GIO_USE_VFS": "local",
            "GVFS_DISABLE_FUSE": "1",
        }
        (self.config / "labwc" / "rc.xml").write_text(
            '<labwc_config><theme><maximizedDecoration>none</maximizedDecoration><keepBorder>no</keepBorder></theme>'
            '<windowRules><windowRule identifier="*"><action name="Maximize"/></windowRule></windowRules>'
            '</labwc_config>'
        )
        self.pointer_exe = path / "pointer"
        self.fixture = self.home / "fixtures"
        self.fixture.mkdir()
        self.launches = 0

    def run(self, *args):
        return subprocess.run(args, env=self.env, check=True, capture_output=True, text=True, timeout=12)

    def spawn(self, args, log_name, env=None):
        log = (self.output / log_name).open("w")
        self.logs.append(log)
        process = subprocess.Popen(args, env=env or self.env, stdout=log, stderr=log, start_new_session=True)
        self.children.append(process)
        return process

    def start(self):
        tests_dir = Path(__file__).resolve().parent
        protocol = tests_dir / "protocols/wlr-virtual-pointer-unstable-v1.xml"
        header = self.path / "wlr-virtual-pointer-unstable-v1-client-protocol.h"
        code = self.path / "protocol.c"
        self.run("wayland-scanner", "client-header", protocol, header)
        self.run("wayland-scanner", "private-code", protocol, code)
        flags = shlex.split(self.run("pkg-config", "--cflags", "--libs", "wayland-client").stdout)
        self.run("cc", "-std=c11", "-Wall", "-Wextra", "-Werror", tests_dir / "wayland-pointer.c",
                 code, "-I", self.path, *flags, "-o", self.pointer_exe)
        address = f"unix:path={self.runtime / 'bus'}"
        self.env["DBUS_SESSION_BUS_ADDRESS"] = address
        self.spawn(["dbus-daemon", "--session", "--nofork", "--address", address], "dbus.log")
        wait(lambda: (self.runtime / "bus").is_socket(), "private bus socket")
        self.spawn(["labwc"], "labwc.log")
        socket = wait(lambda: next((p for p in self.runtime.glob("wayland-*") if p.is_socket()), None),
                      "private Wayland socket")
        self.env["WAYLAND_DISPLAY"] = str(socket)
        self.resize(HEIGHT)

    def close(self):
        for process in reversed(self.children):
            stop(process)
        for log in self.logs:
            log.close()

    def resize(self, height):
        output = self.run("wlr-randr").stdout.splitlines()[0].split()[0]
        self.run("wlr-randr", "--output", output, "--custom-mode", f"{WIDTH}x{height}@60Hz")
        self.height = height

    def state(self):
        try:
            return json.loads(self.state_path.read_text())
        except (OSError, ValueError):
            return {}

    def model(self):
        return self.state().get("model", {})

    def ready(self, path, count=None):
        def settled():
            model = self.model()
            return (model.get("location") == str(path) and model.get("settled")
                    and not self.state().get("sortPending") and
                    (count is None or model.get("count") == count))
        wait(settled, f"settled listing for {path.name}")
        wait(lambda: self.state().get("windowWidth") == WIDTH and self.state().get("windowHeight") == self.height,
             "window exactly fills private output")

    def launch(self, path, **extra):
        stop(self.app)
        self.state_path.unlink(missing_ok=True)
        self.launches += 1
        self.app = self.spawn([self.binary, path], f"gust-{self.launches}.log", self.env | extra)
        self.ready(path)
        wait(lambda: self.state().get("prefsReady"), "preferences ready")

    def reset_preferences(self):
        stop(self.app)
        for name in ("settings.toml", "sorts.toml", "views.toml"):
            (self.config / "gust" / name).unlink(missing_ok=True)

    def key(self, key, modifier=None):
        if modifier:
            self.run("wtype", "-s", "55", "-M", modifier, "-k", key, "-m", modifier)
        else:
            self.run("wtype", "-s", "55", "-k", key)

    def type(self, text):
        self.run("wtype", "-s", "55", text)

    def click(self, point, action="left", *stops, modifier=None, during=None):
        assert self.state().get("windowWidth") == WIDTH and self.state().get("windowHeight") == self.height
        held = None
        if modifier:
            held = self.spawn(["wtype", "-s", "55", "-M", modifier, "-s", "900", "-m", modifier], "modifier.log")
            time.sleep(0.18)
        try:
            args = [self.pointer_exe, str(int(point[0])), str(int(point[1])), str(WIDTH), str(self.height), action]
            args.extend(str(int(value)) for stop_at in stops for value in stop_at)
            if during:
                pointer = self.spawn(args, "pointer.log")
                try:
                    wait(during, "pressed row starts a normal drag")
                finally:
                    assert pointer.wait(timeout=3) == 0, "pointer completed the drag"
            else:
                self.run(*args)
        finally:
            if held:
                held.wait(timeout=3)

    def menu(self, point=None):
        if point is None:
            point = [730, self.height - 96]
        self.click(point, "right")
        wait(lambda: self.state().get("menuOpen"), "background context menu")

    def pick(self, label):
        def find_item():
            state = self.state()
            if state.get("tag") != "settle":
                return None
            point = state.get("menuPoints", {}).get(label)
            return (point, state["menuItems"]) if point else None
        point, previous = wait(find_item, f"menu contains {label}")
        self.click(point)
        wait(lambda: self.state().get("menuItems") != previous, f"menu activates {label}")

    def palette(self, query, action=None):
        self.key("colon")
        wait(lambda: self.state().get("paletteOpen"), "palette opens")
        self.type(query)
        if action:
            wait(lambda: action in self.state().get("paletteResults", []), f"palette offers {action}")
            self.key("Return")

    def view(self, label):
        self.palette(f"view: {label.lower()}", f"View: {label}")
        wait(lambda: self.state().get("view") == label.lower(), f"{label} view shown")

    def jump(self, path):
        self.key("l", "ctrl")
        wait(lambda: self.state().get("paletteOpen"), "folder jump opens")
        self.type(str(path))
        self.key("Return")
        self.ready(path)

    def shot(self, name):
        time.sleep(0.2)
        self.run("grim", self.output / f"{name}.png")


def files(folder, count, prefix="file"):
    folder.mkdir(parents=True, exist_ok=True)
    for index in range(count):
        (folder / f"{prefix}-{index:03d}.txt").write_text("fixture\n")


def up_history(lab):
    parent = lab.fixture / "many"
    child = parent / "zz-folder"
    files(child, 3)
    for index in range(300):
        (parent / f"dir-{index:03d}").mkdir()
    lab.launch(child)
    lab.key("End")
    wait(lambda: lab.model().get("cursor_name") == "file-002.txt", "departure cursor")
    lab.key("BackSpace")
    lab.ready(parent, 301)
    wait(lambda: lab.model().get("cursor_name") == "zz-folder" and lab.state().get("listScroll", 0) > 0,
         "Backspace reveals the departed child beyond row 256")
    lab.click(lab.state()["toolbarPoints"]["back"])
    lab.ready(child)
    assert lab.model()["cursor_name"] == "file-002.txt", "Back restores the cursor from the child visit"
    lab.click(lab.state()["toolbarPoints"]["forward"])
    lab.ready(parent)
    assert lab.model()["cursor_name"] == "zz-folder", "Forward restores the cursor from the parent visit"
    lab.jump(child)
    lab.click(lab.state()["toolbarPoints"]["up"])
    lab.ready(parent)
    assert lab.model()["cursor_name"] == "zz-folder", "toolbar Up reveals the child"

    hidden = parent / ".hidden"
    hidden.mkdir()
    lab.jump(hidden)
    lab.key("BackSpace")
    lab.ready(parent)
    assert not lab.model()["show_hidden"] and lab.model()["cursor_name"] == "dir-000", "hidden target falls back"
    lab.jump(child)
    lab.key("slash")
    lab.type("dir-000")
    lab.key("Return")
    wait(lambda: lab.model().get("filter") == "dir-000", "filter submitted")
    lab.key("BackSpace")
    lab.ready(parent, 1)
    assert lab.model()["filter"] == "dir-000" and lab.model()["cursor_name"] == "dir-000", "filter survives Up"


def background_sort(lab):
    folder, other = (lab.fixture / name for name in ("pictures", "other"))
    folder.mkdir()
    other.mkdir()
    for name in ("a.txt", "b.png", "z.png"):
        (folder / name).touch()
    lab.launch(folder)
    lab.menu()
    lab.pick("Sort")
    labels = ["Name", "Kind", "Size", "Date modified", "-", "Ascending", "Descending"]
    wait(lambda: lab.state().get("menuItems") == labels, "complete Sort submenu")
    lab.key("Left")
    wait(lambda: "Sort" in lab.state().get("menuItems", []), "Left returns to background menu")
    lab.key("Right")
    wait(lambda: lab.state().get("menuItems") == labels, "Right opens the highlighted submenu")
    lab.pick("Kind")
    lab.ready(folder)
    lab.menu()
    lab.pick("Sort")
    lab.pick("Descending")
    lab.ready(folder)
    wait(lambda: lab.model().get("visible") == ["a.txt", "z.png", "b.png"], "background sort changes row order")
    lab.jump(other)
    assert lab.model()["sort_field"] == "name" and lab.model()["sort_ascending"]
    lab.jump(folder)
    assert lab.model()["sort_field"] == "kind" and not lab.model()["sort_ascending"], "folder sort was remembered"


def locale_dates(lab):
    folder = lab.fixture / "locale"
    folder.mkdir()
    today = datetime.now(timezone.utc).replace(hour=16, minute=49, second=0, microsecond=0)
    older = today - timedelta(days=3)
    for name, date in (("today", today), ("older", older)):
        path = folder / name
        path.touch()
        os.utime(path, (date.timestamp(), date.timestamp()))
    german = older.strftime("%d.%m.%y")
    american = f"{older.month}/{older.day}/{older:%y}"
    for locale, time_text, date_text in (
        ({"LC_TIME": "de_DE.UTF-8", "LANG": "en_US.UTF-8"}, "16:49", german),
        ({"LC_ALL": "en_US.UTF-8", "LC_TIME": "de_DE.UTF-8"}, "4:49 PM", american),
        ({"LANG": "de_DE.UTF-8"}, "16:49", german),
    ):
        lab.launch(folder, **locale)
        lab.shot(f"locale-{lab.launches}")
        def labels_match():
            labels = lab.state().get("modifiedLabels", {})
            return labels.get("today", "").replace("\u202f", " ") == time_text and labels.get("older") == date_text
        wait(labels_match, f"localized time and date: {locale}")


def folders_first(lab):
    folder = lab.fixture / "sort"
    folder.mkdir()
    (folder / "a.txt").write_bytes(b"a")
    (folder / "b.gif").mkdir()
    (folder / "c.svg").write_bytes(b"c" * 32768)
    (folder / "d.txt").mkdir()
    keys = ("Name", "Kind", "Size", "Date modified")
    for index, name in enumerate(("b.gif", "a.txt", "d.txt", "c.svg")):
        os.utime(folder / name, (1700000000 + index * 10,) * 2)
    entries = list(folder.iterdir())
    rules = (lambda p: p.name, lambda p: (p.suffix, p.name),
             lambda p: (p.stat().st_size, p.name), lambda p: (p.stat().st_mtime, p.name))

    def sort(label):
        lab.click(lab.state()["sortButtonPoint"])
        lab.pick(label)
        lab.ready(folder)

    lab.launch(folder)
    assert lab.model()["visible"][:2] == ["b.gif", "d.txt"], "default folders first"
    lab.click(lab.state()["toolbarPoints"]["settings"])
    wait(lambda: lab.state().get("settingsOpen"), "settings opens")
    assert lab.state()["settings"].get("folders_first") is True, "Folders first is offered and defaults on"
    for _ in range(3):
        lab.key("Down")
    lab.click(wait(lambda: lab.state().get("settingsOptionPoints", {}).get("false"), "Folders first Off"))
    wait(lambda: lab.state().get("settings", {}).get("folders_first") is False
         and lab.state().get("prefsStatus") == "saved", "Folders first setting was saved")
    lab.key("Escape")
    lab.ready(folder)
    for label, rule in zip(keys, rules):
        sort(label)
        for direction in ("Ascending", "Descending"):
            sort(direction)
            expected = [p.name for p in sorted(entries, key=rule, reverse=direction == "Descending")]
            wait(lambda: lab.model().get("visible") == expected, f"{label}, {direction}: folders mix with files")
    lab.launch(folder)
    expected = [p.name for p in sorted(entries, key=rules[-1], reverse=True)]
    assert lab.model()["visible"] == expected, "restart retains both grouping and per-folder sort"


def scroll_track(lab):
    parent = lab.fixture / "family"
    folder = parent / "current"
    parent.mkdir()
    for n in range(75):
        (parent / f"member-{n:03d}").mkdir()
    files(folder, 220)
    files(folder / "aa-preview", 55)
    lab.launch(folder)
    metrics = lab.state().get("scrollbar", {}).get("current")
    if not metrics:
        lab.click([WIDTH - 2, HEIGHT - 100])
        wait(lambda: lab.state().get("listScroll", 0) > 0, "empty scrollbar track pages the listing")
        raise AssertionError("current scrollbar geometry unavailable")
    lab.click([metrics["x"], metrics["y"] + metrics["height"] - 24])
    wait(lambda: lab.state().get("listScroll", 0) >= metrics["height"] - 2, "track pages down")
    lab.click([metrics["x"], metrics["y"] + 2])
    wait(lambda: lab.state().get("listScroll") == 0, "track pages back up")
    thumb = [metrics["x"], metrics["y"] + metrics["thumbHeight"] / 2]
    lab.click(thumb, "left", [thumb[0], thumb[1] + metrics["height"] / 2])
    wait(lambda: lab.state().get("listScroll", 0) > metrics["range"] / 3, "thumb drags in Rows")
    offset = lab.state()["listScroll"]
    lab.click([760, 420], "wheel-down")
    wait(lambda: lab.state().get("listScroll", 0) > offset, "wheel moves content after release")
    time.sleep(0.35)
    after = lab.state()["scrollbar"]["current"]
    expected = (after["height"] - after["thumbHeight"]) * after["offset"] / after["range"]
    assert abs(after["thumbY"] - expected) < 1 and after["thumbY"] > metrics["thumbY"], "thumb follows content"
    lab.key("Home")
    lab.view("Columns")
    for name in ("current", "parent", "preview"):
        bar = wait(lambda: lab.state().get("scrollbar", {}).get(name), f"{name} column has scroll indicator")
        before = bar["offset"]
        page_y = bar["height"] - 8 if before < bar["range"] / 2 else 4
        lab.click([bar["x"], bar["y"] + page_y])
        wait(lambda: abs(lab.state()["scrollbar"][name]["offset"] - before) > 1, f"{name} column pages")


def modal_wheel(lab):
    folder = lab.fixture / "modal"
    files(folder, 120)
    lab.resize(580)
    lab.launch(folder)
    scrim = [WIDTH - 34, 235]
    lab.click(scrim, "wheel-down")
    # Opening and closing the key map takes a fresh snapshot in all builds.
    lab.key("F1")
    wait(lambda: lab.state().get("keyMapOpen"), "key map opens after scrolling")
    wait(lambda: lab.state().get("listScroll", 0) > 0, "wheel works before opening a modal")
    lab.key("Escape")
    wait(lambda: not lab.state().get("keyMapOpen"), "key map closes")
    wait(lambda: lab.state().get("focusOwner") == "listFocus", "folder has focus again")
    lab.key("Down")
    lab.key("Home")
    wait(lambda: lab.state().get("listScroll", 0) == 0, "listing scrolled back")
    for field, open_overlay in (
        ("keyMapOpen", lambda: lab.key("F1")),
        ("promptOpen", lambda: lab.run("wtype", "-s", "55", "-M", "ctrl", "-M", "shift", "-k", "n")),
        ("renameCardOpen", lambda: (lab.key("a", "ctrl"), wait(lambda: lab.state().get("selCount") == 120,
                                                               "selected for bulk rename"), lab.key("F2"))),
        ("confirmOpen", lambda: lab.key("Delete")),
        ("permissionsOpen", lambda: lab.palette("permissions", "Permissions…")),
    ):
        open_overlay()
        wait(lambda: lab.state().get(field), f"{field} opened")
        lab.click(scrim, "wheel-down")
        time.sleep(0.4)
        lab.key("Escape")
        wait(lambda: not lab.state().get(field), f"{field} closed")
        wait(lambda: lab.state().get("focusOwner") == "listFocus", "folder has focus again")
        assert lab.state().get("listScroll") == 0, f"{field} leaked wheel to the folder"
    lab.resize(420)
    lab.launch(folder)
    lab.click(lab.state()["toolbarPoints"]["settings"])
    wait(lambda: lab.state().get("settingsOpen"), "scrollable settings opened")
    current = lab.state()["settingsScrollY"]
    lab.click([WIDTH / 2, lab.height / 2], "wheel-down")
    wait(lambda: lab.state().get("settingsScrollY", 0) > current, "wheel scrolls modal content")
    assert lab.state()["listScroll"] == 0, "folder behind scrollable overlay is stationary"
    lab.resize(HEIGHT)


def columns_selection(lab):
    folder = lab.fixture / "columns"
    files(folder, 12)
    lab.launch(folder)
    lab.view("Columns")
    wait(lambda: len(lab.state().get("rowPoints", {})) >= 8, "current column rows")
    lab.shot("columns")
    points = lab.state()["rowPoints"]
    def at(index):
        return points[f"file-{index:03d}.txt"]
    def selected(count, label):
        wait(lambda: lab.state().get("selCount") == count and not lab.state().get("selectionPending"), label)

    lab.click(at(1), modifier="ctrl")
    selected(1, "Ctrl-click selects a column row")
    lab.click(at(4), modifier="ctrl")
    selected(2, "Ctrl-click adds a second column row")
    lab.click(at(4), modifier="ctrl")
    selected(1, "Ctrl-click toggles the row off")
    lab.click(at(3))
    selected(0, "plain row click clears the selection")
    lab.click(at(6), modifier="shift")
    selected(4, "Shift-click selects the inclusive column range")

    gutter = lab.state()["columnsGutterX"]
    lab.click([gutter, at(1)[1]], "left", at(6), at(3))
    selected(3, "shrinking a band drops rows outside its current bounds")
    lab.click([gutter, at(6)[1]], "left", at(8), modifier="ctrl")
    selected(6, "Ctrl-band adds to the prior selection")
    lab.shot("columns-selection")
    lab.click([gutter, at(2)[1]])
    selected(0, "empty gutter click clears selection")
    lab.click(at(1), "left", at(4), during=lambda: lab.state().get("dragging")
              and lab.state().get("dragGhost") == "file-001.txt")
    assert len(list(folder.iterdir())) == 12, "drag within the same folder preserves its files"


def columns_arrows(lab):
    folder = lab.fixture / "arrows"
    folder.mkdir()
    (folder / "aa-folder").mkdir()
    leaf = folder / "zz-folder"
    files(leaf, 2)
    (folder / "unopened.txt").touch()
    lab.launch(folder)
    lab.view("Columns")
    lab.key("Down")
    wait(lambda: lab.model().get("cursor_name") == "zz-folder", "cursor on second folder")
    lab.key("Right")
    lab.ready(leaf, 2)
    assert lab.state()["view"] == "columns", "new child inherits Columns view"
    lab.key("Left")
    lab.ready(folder)
    assert lab.model()["cursor_name"] == "zz-folder", "Left returns to the departed child"
    lab.key("End")
    lab.key("Right")
    assert lab.model()["location"] == str(folder) and lab.model()["cursor_name"] == "unopened.txt"
    lab.view("Grid")
    lab.key("Home")
    lab.key("Right")
    wait(lambda: lab.model().get("cursor_name") == "zz-folder", "Grid Right still moves one tile")


def new_template(lab):
    folder = lab.fixture / "dest"
    folder.mkdir()
    templates = lab.home / "Paper designs"
    templates.mkdir()
    (lab.config / "user-dirs.dirs").write_text('XDG_TEMPLATES_DIR="$HOME/Paper designs"\n')
    body = b"template bytes\0\xff"
    (templates / "Letter.txt").write_bytes(body)
    (templates / "link.txt").symlink_to("Letter.txt")
    os.mkfifo(templates / "pipe.txt")
    lab.launch(folder)
    lab.menu()
    lab.pick("New from template")
    assert lab.state()["menuItems"] == ["Letter.txt"], "only eligible templates listed"
    lab.pick("Letter.txt")
    wait(lambda: lab.state().get("promptMode") == "template", "template name prompt")

    def create(name):
        lab.key("a", "ctrl")
        lab.type(name)
        lab.key("Return")

    create("from-menu.txt")
    lab.ready(folder, 1)
    assert (folder / "from-menu.txt").read_bytes() == body, "menu copy matches source bytes"
    wait(lambda: not lab.state().get("promptOpen"), "successful name prompt closed")
    lab.palette("new from template", "New from template")
    lab.pick("Letter.txt")
    create("from-menu.txt")
    wait(lambda: "already exists" in lab.state().get("promptError", ""), "exclusive destination refused")
    assert (folder / "from-menu.txt").read_bytes() == body
    create("from-palette.txt")
    lab.ready(folder, 2)
    assert (folder / "from-palette.txt").read_bytes() == body, "palette copy matches source bytes"
    wait(lambda: not lab.state().get("promptOpen"), "palette creation prompt closed")

    lab.menu()
    lab.pick("New from template")
    lab.pick("Letter.txt")
    (templates / "Letter.txt").rename(templates / "saved")
    (templates / "Letter.txt").symlink_to("saved")
    create("refused.txt")
    wait(lambda: "ordinary file" in lab.state().get("promptError", ""), "symlink swap refused at creation")
    assert not (folder / "refused.txt").exists()
    (templates / "saved").unlink()
    lab.key("Escape")
    wait(lambda: not lab.state().get("promptOpen"), "error prompt dismissed")
    lab.menu()
    wait(lambda: "New from template" not in lab.state().get("menuItems", []), "empty template submenu disappears")
    lab.key("Escape")
    lab.palette("new from template")
    wait(lambda: lab.state().get("paletteText") == "new from template", "template query submitted")
    assert "New from template" not in lab.state()["paletteResults"], "no template command when none qualify"
    override = lab.home / "other-templates"
    files(override, 1, prefix="override")
    lab.launch(folder, XDG_TEMPLATES_DIR=str(override))
    lab.menu()
    lab.pick("New from template")
    assert lab.state()["menuItems"] == ["override-000.txt"], "XDG_TEMPLATES_DIR overrides the config"


def empty_file_creation(lab):
    folder = lab.fixture / "empty-file"
    folder.mkdir()
    lab.launch(folder)

    def submit(name):
        lab.run("wtype", "-s", "55", "-M", "ctrl", "-M", "shift", "-k", "n")
        wait(lambda: lab.state().get("promptOpen") and lab.state().get("promptMode") == "newfile",
             "New file prompt opens")
        lab.key("a", "ctrl")
        lab.type(name)
        lab.key("Return")

    submit("blank.txt")
    lab.ready(folder, 1)
    wait(lambda: not lab.state().get("promptOpen"), "successful creation closes the prompt")
    assert (folder / "blank.txt").read_bytes() == b"", "empty file was created"
    assert lab.model()["cursor_name"] == "blank.txt", "cursor follows the new file"
    lab.shot("empty-file")
    submit("blank.txt")
    wait(lambda: "a file with that name already exists" == lab.state().get("promptError"),
         "existing-name error reaches the open prompt")
    lab.key("Escape")
    assert (folder / "blank.txt").read_bytes() == b""


def transfer_conflict_display(lab):
    source = lab.fixture / "conflict-source"
    dest = lab.fixture / "conflict-dest"
    source.mkdir()
    dest.mkdir()
    for name in ("first.txt", "second.txt"):
        (source / name).write_bytes(b"incoming")
        (dest / name).write_bytes(b"old")
    lab.launch(source)
    lab.key("F3")
    wait(lambda: lab.state().get("paneCount") == 2 and lab.state().get("activePane") == 1,
         "destination pane opens")
    lab.jump(dest)
    wait(lambda: lab.state().get("focusOwner") == "listFocus", "destination pane has focus")
    lab.key("Tab")
    wait(lambda: lab.state().get("activePane") == 0, "source pane is active")
    lab.key("a", "ctrl")
    wait(lambda: lab.state().get("selCount") == 2, "both conflict sources selected")
    lab.key("F5")
    wait(lambda: lab.state().get("tag") == "settle" and lab.state().get("conflictName") == "first.txt",
         "first conflict details arrive")
    lab.key("k")
    wait(lambda: lab.state().get("tag") == "settle" and lab.state().get("conflictName") == "second.txt",
         "second conflict details arrive")
    lab.shot("transfer-conflict")
    lab.key("Escape")
    wait(lambda: not lab.state().get("conflictOpen"), "the second conflict can cancel")
    assert sorted(p.name for p in dest.iterdir()) == ["first.txt", "second.txt"]
    assert all(p.read_bytes() == b"old" for p in dest.iterdir()), "no writes before all answers"


CASES = {case.__name__: case for case in (
    up_history, background_sort, locale_dates, folders_first, scroll_track,
    modal_wheel, columns_selection, columns_arrows, new_template,
    empty_file_creation, transfer_conflict_display,
)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--case", action="append", choices=CASES)
    args = parser.parse_args()
    missing = [tool for tool in TOOLS if not shutil.which(tool, path="/usr/bin:/bin")]
    if missing:
        print("SKIP: missing " + ", ".join(missing))
        return 77
    binary = args.binary.resolve(strict=True)
    output = args.output.resolve()
    output.mkdir(mode=0o700)
    passed = failed = 0
    with tempfile.TemporaryDirectory(prefix="gust-lists-", dir="/tmp") as directory:
        lab = Lab(Path(directory), output, binary)
        try:
            lab.start()
            for name in args.case or CASES:
                lab.reset_preferences()
                try:
                    CASES[name](lab)
                    passed += 1
                    print(f"PASS {name}", flush=True)
                except (AssertionError, KeyError, subprocess.SubprocessError) as error:
                    failed += 1
                    print(f"FAIL {name}: {error}", flush=True)
                    (output / f"{name}-state.json").write_text(json.dumps(lab.state(), indent=2))
                    try:
                        lab.shot(f"{name}-failure")
                    except subprocess.SubprocessError:
                        pass
                finally:
                    if lab.height != HEIGHT:
                        lab.resize(HEIGHT)
        finally:
            lab.close()
    print(f"{passed} passed, {failed} failed, 0 skipped")
    return int(failed != 0)


if __name__ == "__main__":
    raise SystemExit(main())
