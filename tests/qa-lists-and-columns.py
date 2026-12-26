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

    def key(self, key, *modifiers):
        down = [part for m in modifiers for part in ("-M", m)]
        up = [part for m in modifiers for part in ("-m", m)]
        self.run("wtype", "-s", "55", *down, "-k", key, *up)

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
        # Rows and Grid are chosen beside Browse, which only F4 closes.
        shown = {"Columns": "Browse"}.get(label, label)
        if label != "Columns" and self.state().get("view") == "columns":
            self.key("F4")
            wait(lambda: self.state().get("view") != "columns", "Browse closes")
        self.palette(f"view: {shown.lower()}", f"View: {shown}")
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
            # A narrow no-break space (U+202F) is missing from most monospace
            # fonts and lifts the label off its row, so it must not come back.
            assert "\u202f" not in labels.get("today", "")
            return labels.get("today", "").replace("\u00a0", " ") == time_text and labels.get("older") == date_text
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

    def folders_first_off():
        # The state can still describe the row above, Hidden files, whose
        # "false" is its left button. Here it is the right one.
        points = lab.state().get("settingsOptionPoints", {})
        off, on = points.get("false"), points.get("true")
        return off if off and on and off[0] > on[0] else None

    lab.click(wait(folders_first_off, "Folders first Off"))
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


def search_and_empty_actions(lab):
    folder = lab.fixture / "query"
    folder.mkdir()
    files(folder, 3)
    (folder / ".draft").touch()
    nested = folder / "reports"
    nested.mkdir()
    (nested / "field.txt").write_text("snowmelt\n")
    (nested / "notes.txt").write_text("glacier\n")
    lab.launch(folder)
    lab.key("End")
    wait(lambda: lab.model().get("cursor_name") == "file-002.txt", "departure cursor")

    def click_control(key):
        # The first model notification can precede Qt Quick's layout pass.
        point = wait(lambda: lab.state().get("tag") == "settle" and lab.state().get(key), key)
        lab.click(point)

    def kept(text, count):
        wait(lambda: lab.state().get("queryEditPoint") and lab.state().get("findNeedle") == text
             and not lab.state().get("findPending") and lab.model().get("count") == count,
             "query stays visible over the finished search")
        assert lab.state()["focusOwner"] == "listFocus" and not lab.state()["searchBarActive"]

    def restored():
        lab.ready(folder, 4)
        wait(lambda: lab.model().get("cursor_name") == "file-002.txt" and not lab.state().get("queryVisible"),
             "leaving search restores the origin row and clears the query")

    def filter_total(total):
        lab.key("slash")
        lab.run("wtype", "-s", "55", "file", "-k", "Return")
        wait(lambda: lab.state().get("hintStatus") == f'3 of {total} match "file"'
             and lab.state().get("focusOwner") == "listFocus", "filter counts available items")
        lab.key("a", "ctrl")
        wait(lambda: lab.state().get("selCount") == 3, "all matching files selected")
        lab.key("Escape")
        wait(lambda: lab.state().get("selCount") == 0 and lab.model().get("count") == 3,
             "Escape clears the selection before changing the filtered list")
        lab.key("Escape")
        lab.ready(folder, total)

    filter_total(4)
    lab.key("h", "ctrl")
    lab.ready(folder, 5)
    filter_total(5)
    lab.key("h", "ctrl")
    lab.ready(folder, 4)
    lab.key("End")
    wait(lambda: lab.model().get("cursor_name") == "file-002.txt", "departure cursor after filtering")

    lab.key("f", "ctrl", "shift")
    lab.run("wtype", "-s", "55", "field", "-k", "Return")
    kept("field", 1)
    assert lab.state()["hintStatus"] == '1 result for "field"'
    assert lab.model()["cursor_name"] == "reports/field.txt"
    lab.key("slash")
    lab.type("absent")
    wait(lambda: lab.model().get("count") == 0 and lab.state().get("emptyActionPoint"),
         "ordinary filter narrows the search")
    wait(lambda: lab.state().get("hintStatus") == '0 of 1 match "absent"', "filtered search count")
    click_control("emptyActionPoint")
    kept("field", 1)
    click_control("queryEditPoint")
    wait(lambda: lab.state().get("focusOwner") == "searchInput", "clicking the query edits it")
    lab.run("wtype", "-s", "55", "missing", "-k", "Return")
    kept("missing", 0)
    assert lab.state()["emptyActionPoint"]
    lab.shot("missing-search")
    click_control("emptyActionPoint")
    restored()

    lab.click(lab.state()["toolbarPoints"]["more"])
    lab.pick("Search inside files…")
    wait(lambda: lab.state().get("focusOwner") == "searchInput" and lab.state().get("contentSubmitPoint"),
         "the menu opens a content field with a search button")
    assert not lab.state()["paletteOpen"] and lab.state()["searchText"] == ""
    lab.type("snowmelt")
    lab.shot("content-editor")
    assert not lab.state()["finding"], "a partial phrase does not start scanning files"
    click_control("contentSubmitPoint")
    kept("snowmelt", 1)
    assert lab.state()["findContent"] and lab.model()["cursor_name"] == "reports/field.txt"
    click_control("queryEditPoint")
    lab.run("wtype", "-s", "55", "glacier", "-k", "Return")
    kept("glacier", 1)
    assert lab.state()["findContent"] and lab.model()["cursor_name"] == "reports/notes.txt"
    click_control("queryClearPoint")
    restored()

    lab.palette("grep snowmelt", 'Search inside files for "snowmelt" in this folder and below')
    kept("snowmelt", 1)
    assert lab.state()["findContent"] and lab.model()["cursor_name"] == "reports/field.txt"
    lab.key("Escape")
    restored()

    lab.key("f", "ctrl", "shift")
    lab.type("reports")
    wait(lambda: lab.model().get("count") == 1 and lab.state().get("finding"), "directory result")
    lab.key("a", "ctrl")
    lab.run("wtype", "-s", "55", "-k", "BackSpace", "-k", "Return")
    restored()
    lab.key("f", "ctrl", "shift")
    lab.run("wtype", "-s", "55", "reports", "-k", "Return")
    kept("reports", 1)
    lab.key("Return")
    lab.ready(nested, 2)
    assert not lab.state()["finding"] and not lab.state()["queryVisible"]
    lab.key("Escape")
    assert lab.model()["location"] == str(nested)

    empty = folder / "empty"
    empty.mkdir()
    lab.jump(empty)
    wait(lambda: lab.state().get("emptyActionPoint"), "empty folder action")
    click_control("emptyActionPoint")
    wait(lambda: lab.state().get("promptOpen") and lab.state().get("promptMode") == "newfolder",
         "empty folder offers the standard New folder prompt")
    lab.key("Escape")
    wait(lambda: not lab.state().get("promptOpen") and lab.state().get("focusOwner") == "listFocus",
         "folder has focus after the prompt closes")
    assert not list(empty.iterdir()), "cancelling the prompt leaves the folder alone"
    hidden = folder / "hidden"
    hidden.mkdir()
    (hidden / ".private").touch()
    lab.jump(hidden)
    wait(lambda: lab.state().get("emptyScope") == "hidden" and lab.state().get("emptyActionPoint"),
         "hidden-only folder offers Show hidden files")
    click_control("emptyActionPoint")
    lab.ready(hidden, 1)
    assert lab.model()["cursor_name"] == ".private"
    lab.key("f", "ctrl", "shift")
    lab.run("wtype", "-s", "55", "private", "-k", "Return")
    kept("private", 1)
    assert lab.model()["cursor_name"] == ".private"
    lab.key("h", "ctrl")
    kept("private", 0)
    lab.key("Escape")
    lab.ready(hidden, 0)

    missing = folder / "unavailable"
    lab.jump(missing)
    wait(lambda: lab.state().get("hintStatus") == "This folder no longer exists"
         and lab.state().get("emptyActionPoint"), "missing folder offers Try again")
    missing.mkdir()
    (missing / "returned.txt").touch()
    click_control("emptyActionPoint")
    lab.ready(missing, 1)
    assert lab.model()["cursor_name"] == "returned.txt"


def partial_search_status(lab):
    folder = lab.fixture / "surveys"
    deep = folder / "archive/a/b/c/d/e/f/g/h"
    deep.mkdir(parents=True)
    for path in (folder / "field notes.txt", folder / "field budget.csv", deep / "field log.txt"):
        path.write_text("survey")
    lab.launch(folder)
    lab.key("f", "ctrl", "shift")
    lab.run("wtype", "-s", "55", "field", "-k", "Return")

    def check(count, prefix):
        def shown():
            state = lab.state()
            return (state.get("model", {}).get("count") == count and not state.get("findPending")
                    and state.get("hintShown") == f"{prefix} · Deeper folders were skipped")
        wait(shown, f"the displayed status explains the incomplete search with {count} visible hits")

    check(2, "2 results")
    lab.key("slash")
    lab.type("budget")
    check(1, "1 of 2")
    lab.shot("partial-search-filter")
    lab.key("a", "ctrl")
    lab.type("absent")
    check(0, "0 of 2")
    lab.key("Escape")
    check(2, "2 results")
    lab.key("Escape")
    lab.ready(folder, 3)
    assert not lab.state()["findNotice"] and "skipped" not in lab.state()["hintShown"]
    # A previous action's message must yield to a command-palette search too.
    lab.key("equal", "ctrl")
    wait(lambda: lab.state().get("hintShown", "").startswith("Zoom "), "zoom message")
    lab.palette("grep survey", 'Search inside files for "survey" in this folder and below')
    check(2, "2 results")
    assert lab.state()["findContent"]


def fast_enter(lab, *, local_filter):
    folder = lab.fixture / ("fast-filter" if local_filter else "fast-search")
    wrong = folder / "Aardvark"
    target = folder / "Zebra"
    wrong.mkdir(parents=True)
    target.mkdir()
    # Give the second Return a chance to arrive before the first result.
    total = 200000 if local_filter else 40000
    for i in range(total):
        (folder / f"sample-{i:05}.txt").touch()
    lab.launch(folder)
    lab.ready(folder, total + 2)
    assert lab.model()["cursor_name"] == wrong.name
    if local_filter:
        # A longer query can already have matching rows from its first letter.
        lab.key("slash")
        field, query = "filterInput", "z"
    else:
        lab.key("f", "ctrl", "shift")
        field, query = "searchInput", "zebra"
    wait(lambda: lab.state().get("focusOwner") == field, f"{field} has focus")
    lab.run("wtype", "-s", "55", query, "-k", "Return", "-k", "Return")

    def landed():
        state = lab.state()
        model = state.get("model", {})
        assert model.get("location") != str(wrong), f"Return opened a stale row after {field}"
        # A sufficiently quick query can finish between the two keystrokes.
        if model.get("location") == str(target):
            return True
        if model.get("count") != 1 or model.get("cursor_name") != target.name:
            return False
        if local_filter:
            return state.get("shownFilter") == query and not state.get("filterPending")
        return state.get("finding") and not state.get("findPending")

    wait(landed, "only the requested folder may be opened")
    if lab.model().get("location") != str(target):
        lab.key("Return")
    lab.ready(target, 0)
    assert not lab.state()["finding"] and not lab.state()["filterBarActive"]


def search_fast_enter(lab):
    fast_enter(lab, local_filter=False)


def filter_fast_enter(lab):
    fast_enter(lab, local_filter=True)


def keyboard_pages(lab):
    folder = lab.fixture / "paging"
    files(folder, 400)
    lab.launch(folder)
    for view in ("Rows", "Grid", "Columns"):
        if view != "Rows":
            lab.view(view)
        lab.key("Home")
        wait(lambda: lab.model().get("cursor") == 0 and lab.state().get("tag") == "settle", "at the top")
        distance = lab.state()["pageDistance"]
        assert distance > 1
        lab.key("Page_Down")
        wait(lambda: lab.model().get("cursor") == distance, f"{view} moves one visible page")
        lab.key("Page_Up", "shift")
        wait(lambda: lab.model().get("cursor") == 0 and lab.state().get("selCount") == distance + 1,
             f"{view} Shift+Page Up includes both endpoints")
        lab.key("Escape")
        wait(lambda: lab.state().get("selCount") == 0, "selection clears")
        if view == "Grid":
            lab.key("Right", "shift")
            wait(lambda: lab.model().get("cursor") == 1 and lab.state().get("selCount") == 2,
                 "Shift+Right extends the selection to the next tile")
            lab.key("Escape")
            lab.key("Home")
        lab.resize(500)
        lab.key("Right" if view == "Grid" else "Down")
        wait(lambda: lab.state().get("windowHeight") == 500 and lab.model().get("cursor") == 1,
             "smaller viewport is active")
        shorter = lab.state()["pageDistance"]
        assert 0 < shorter < distance
        lab.key("Page_Down", "shift")
        wait(lambda: lab.model().get("cursor") == 1 + shorter and lab.state().get("selCount") == shorter + 1,
             f"{view} Shift+Page Down adapts to a smaller window")
        lab.key("Escape")
        lab.resize(HEIGHT)
        lab.key("Home")
        lab.ready(folder, 400)


def trash_keeps_place(lab):
    folder = lab.fixture / "place"
    files(folder, 300)
    lab.launch(folder)
    name = lambda: lab.model().get("cursor_name")
    scroll = lambda: lab.state().get("listScroll", 0)

    def trash(count):
        lab.key("Delete")
        wait(lambda: lab.state().get("confirmOpen"), "Trash asks first")
        lab.key("Return")
        lab.ready(folder, count)

    lab.type("file-150")
    wait(lambda: name() == "file-150.txt" and scroll() > 0, "cursor deep in the folder")
    time.sleep(0.4)
    before = scroll()
    trash(299)
    wait(lambda: name() == "file-151.txt", "cursor moves to the next file, not the top")
    assert scroll() == before, "the view stays where it was"
    lab.key("z", "ctrl")
    lab.ready(folder, 300)
    wait(lambda: name() == "file-150.txt", "Undo puts the cursor on the restored file")
    for _ in range(3):
        lab.key("Down", "shift")
    wait(lambda: lab.state().get("selCount") == 4, "four files selected")
    trash(296)
    wait(lambda: name() == "file-154.txt", "a batch hands over to the file after it")
    lab.key("End")
    wait(lambda: name() == "file-299.txt", "last file")
    trash(295)
    wait(lambda: name() == "file-298.txt", "past the end falls back to the last file")
    lab.key("r", "ctrl")
    lab.ready(folder, 295)
    assert name() == "file-298.txt" and scroll() > 0, "Reload keeps the place"


def columns_picture(lab):
    folder = lab.fixture / "photos"
    folder.mkdir()
    for name, colour in (("a.png", "red"), ("b.png", "blue")):
        lab.run("/usr/bin/magick", "-size", "320x200", f"xc:{colour}", folder / name)
    (folder / "c.txt").write_text("words\n")
    lab.launch(folder)
    lab.view("Columns")
    first = wait(lambda: lab.state().get("columnsPicture"), "picture in the preview column", 10)
    lab.shot("columns-picture")
    lab.key("Down")
    wait(lambda: lab.state().get("columnsPicture") not in ("", first), "the next picture replaces it", 10)
    lab.key("Down")
    wait(lambda: lab.model().get("cursor_name") == "c.txt" and lab.state().get("columnsPicture") == "",
         "a text file shows no stale picture")


def finished_card_leaves(lab):
    folder = lab.fixture / "card"
    files(folder, 3)
    lab.launch(folder)
    lab.key("d", "ctrl")
    wait(lambda: lab.state().get("jobState") == "Confirmed", "copy finishes")
    lab.ready(folder, 4)
    wait(lambda: not lab.state().get("jobState"), "the finished card leaves by itself", 7)
    # A second copy that finishes while the first card is up gets its own time.
    lab.key("d", "ctrl")
    wait(lambda: lab.state().get("jobState") == "Confirmed", "second copy finishes")
    lab.ready(folder, 5)
    time.sleep(2.5)
    lab.key("d", "ctrl")
    lab.ready(folder, 6)
    time.sleep(2.5)
    assert lab.state().get("jobState") == "Confirmed", "the newer card keeps its full time"
    wait(lambda: not lab.state().get("jobState"), "the newer card leaves too", 7)


CASES = {case.__name__: case for case in (
    up_history, background_sort, locale_dates, folders_first, scroll_track,
    modal_wheel, columns_selection, columns_arrows, new_template,
    empty_file_creation, transfer_conflict_display, search_and_empty_actions, partial_search_status,
    search_fast_enter, filter_fast_enter, keyboard_pages,
    trash_keeps_place, columns_picture, finished_card_leaves,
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
