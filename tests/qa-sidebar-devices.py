#!/usr/bin/env python3
"""Exercise the sidebar and Trash in a private headless Wayland session."""
import argparse
import fcntl
import json
import mmap
import os
from pathlib import Path
import shlex
import signal
import stat
import subprocess
import tempfile
import time
from urllib.parse import quote

REPO = Path(__file__).resolve().parent.parent
WIDTH, HEIGHT = 1280, 1000


def seed_trash(home):
    roots = (home / ".local/share/Trash", home / f"volume/.Trash-{os.geteuid()}")
    items = []
    for root, name, original in zip(
        roots, ("from-home", "from-volume"), (str(home / "Documents/from-home"), "from-volume")
    ):
        (root / "files").mkdir(mode=0o700, parents=True)
        root.chmod(0o700)
        (root / "info").mkdir(mode=0o700)
        data, info = root / "files" / name, root / "info" / (name + ".trashinfo")
        data.write_text(f"synthetic {name}\n")
        info.write_text("[Trash Info]\nPath=" + quote(original) + "\nDeletionDate=2026-01-01T12:00:00\n")
        info.chmod(0o600)
        items.extend((data, info))
    return roots, items


def verify_fixture(run, home, roots):
    if run.parent != Path("/tmp") or not run.name.startswith("gust-sidebar-qa-"):
        raise ValueError("the QA run must own a private /tmp fixture")
    for path in (run, home, *roots, *(p / d for p in roots for d in ("files", "info"))):
        identity = path.lstat()
        if path.resolve(strict=True) != path or identity.st_uid != os.geteuid():
            raise ValueError("the Trash fixture has an unexpected path or owner")
        if not stat.S_ISDIR(identity.st_mode) or identity.st_mode & 0o077:
            raise ValueError("the Trash fixture must contain only private directories")
    if any(not root.is_relative_to(home) for root in roots):
        raise ValueError("Trash would escape the synthetic HOME")


def exercise(binary, out):
    home, runtime, config, stubs = (out / n for n in ("home", "r", "compositor", "stubs"))
    for directory in (home, home / "Documents", home / ".cache", home / ".local/state",
                      home / ".config/gtk-3.0", runtime, config / "labwc", stubs):
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    (home / "Documents/local.txt").write_text("private fixture\n")
    (home / ".config/gtk-3.0/bookmarks").write_text(
        f"{(home / 'Documents').as_uri()} Local folder\n"
        "file:///run/user/1000/gvfs/smb-share%3Aserver%3Dnas%2Cshare%3Dphotos\n"
        "sftp://reader@sftp.invalid:2222/Quarter%20One SSH folder\n"
        "ssh://second.invalid/exports SSH alias\n"
        "smb://nas.invalid/photos SMB folder\n"
        "ftp://files.invalid/pub Unsupported folder\n"
    )
    roots, items = seed_trash(home)
    verify_fixture(out, home, roots)
    restore_vault = roots[0] / "info" / ".gust-restore-5301-fixture"
    restore_vault.mkdir(mode=0o700)
    restore_intent = restore_vault / "intent.json"
    restore_intent.write_text('{"version":1,"data_identity":{"dev":56}}\n')
    before = {item: item.read_bytes() for item in items}
    (config / "labwc/rc.xml").write_text(
        '<labwc_config><theme><maximizedDecoration>none</maximizedDecoration>'
        '<keepBorder>no</keepBorder></theme><windowRules><windowRule identifier="*">'
        '<action name="Maximize"/></windowRule></windowRules></labwc_config>'
    )
    (config / "labwc/autostart").write_text(
        f'printf "%s/%s" "$XDG_RUNTIME_DIR" "$WAYLAND_DISPLAY" > {shlex.quote(str(out / "display"))}\n'
    )
    stub_commands = {
        "lsblk": """printf '%s\n' '{"blockdevices":[]}'""",
        "tailscale": """printf '%s\n' '{"BackendState":"Stopped"}'""",
        "sshfs": """if [ "$1" = "--version" ] || [ "$1" = "-V" ] || [ "$1" = "--help" ]; then exit 0; fi
printf '%s\n' "$@" >> "$GUST_SIDEBAR_CALLS/sshfs"
sleep 25
exit 1""",
        "gio": """if [ "$1" = "--help" ]; then exit 0; fi
printf '%s\n' "$@" >> "$GUST_SIDEBAR_CALLS/gio"
exit 1""",
    }
    for name in ("ssh", "ssh-keyscan", "rclone", "udisksctl", "fusermount3", "sudo",
                 "pkexec", "systemctl", "xdg-open", "xdg-terminal-exec", "zoxide"):
        stub_commands[name] = "exit 1"
    for name, script in stub_commands.items():
        tool = stubs / name
        tool.write_text(f"#!/bin/sh\n{script}\n")
        tool.chmod(0o700)
    calls = out / "calls"
    calls.mkdir(mode=0o700)
    env = {
        "PATH": f"{stubs}:/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(home),
        "XDG_RUNTIME_DIR": str(runtime), "XDG_CONFIG_HOME": str(config),
        "XDG_DATA_HOME": str(home / ".local/share"), "XDG_STATE_HOME": str(home / ".local/state"),
        "XDG_CACHE_HOME": str(home / ".cache"), "WLR_BACKENDS": "headless",
        "WLR_LIBINPUT_NO_DEVICES": "1", "WLR_HEADLESS_OUTPUTS": "1",
        "QT_QPA_PLATFORM": "wayland", "QT_QUICK_BACKEND": "software",
        "GIO_USE_VFS": "local", "GVFS_DISABLE_FUSE": "1",
        "GUST_QA_STATE": str(out / "state.json"), "GUST_OMARCHY_STATE": str(out / "theme"),
        "GUST_QA_TRASH_FIXTURE": str(home), "GUST_OPTIMIZATION_LAB": str(out),
        "GUST_SIDEBAR_CALLS": str(calls),
    }
    processes = []

    def run(argv):
        return subprocess.run(argv, env=env, check=True, capture_output=True, text=True, timeout=20)

    def spawn(argv, name):
        with (out / name).open("w") as log:
            child = subprocess.Popen(argv, env=env, stdout=log, stderr=subprocess.STDOUT,
                                     start_new_session=True)
        processes.append(child)
        return child

    def state():
        try:
            return json.loads((out / "state.json").read_text())
        except (OSError, ValueError):
            return {}

    def wait(predicate, label, timeout=15):
        until = time.monotonic() + timeout
        while time.monotonic() < until:
            value = predicate()
            if value:
                return value
            time.sleep(0.06)
        raise AssertionError(label)

    def key(name):
        run(["wtype", "-s", "150", "-k", name, "-s", "100"])

    def click(point, button="left"):
        assert runtime in Path(env["WAYLAND_DISPLAY"]).parents
        run([str(pointer), *map(str, (*point, WIDTH, HEIGHT)), button])

    def place(label):
        return wait(lambda: state().get("placePoints", {}).get(label), f"{label} visible")

    def book(label):
        click(place("bookmark:" + label))

    def shot(name):
        time.sleep(0.15)
        run(["grim", str(out / f"{name}.png")])

    def confirm(body):
        wait(lambda: state().get("confirmOpen") and state().get("confirmButtons"), "Empty Trash confirmation")
        snapshot = state()
        assert snapshot["confirmBody"] == body, snapshot["confirmBody"]
        assert snapshot["confirmTitle"] == "Empty Trash permanently?"
        assert snapshot["trashOpen"]
        assert snapshot["trashStatus"] != "Checking Trash…"
        assert snapshot["trashEmptyPoint"] is None
        return snapshot["confirmButtons"]

    try:
        protocol = REPO / "tests/protocols/wlr-virtual-pointer-unstable-v1.xml"
        header = out / "wlr-virtual-pointer-unstable-v1-client-protocol.h"
        code = out / "pointer-protocol.c"
        pointer = out / "pointer"
        run(["wayland-scanner", "client-header", str(protocol), str(header)])
        run(["wayland-scanner", "private-code", str(protocol), str(code)])
        flags = shlex.split(run(["pkg-config", "--cflags", "--libs", "wayland-client"]).stdout)
        run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(REPO / "tests/wayland-pointer.c"),
             str(code), "-I" + str(out), *flags, "-o", str(pointer)])

        bus = spawn(["dbus-daemon", "--session", "--nofork", "--print-address=1", "--nopidfile"], "dbus.log")
        address = wait(lambda: (out / "dbus.log").read_text().splitlines(), "private D-Bus")
        assert bus.poll() is None and address[0].startswith("unix:")
        env["DBUS_SESSION_BUS_ADDRESS"] = address[0]
        spawn(["labwc"], "labwc.log")
        display = Path(wait(lambda: (out / "display").read_text() if (out / "display").exists() else "", "private labwc"))
        assert display.parent == runtime and stat.S_ISSOCK(display.lstat().st_mode)
        env["WAYLAND_DISPLAY"] = str(display)
        run(["wlr-randr", "--output", "HEADLESS-1", "--custom-mode", f"{WIDTH}x{HEIGHT}"])
        env["XDG_CONFIG_HOME"] = str(home / ".config")
        spawn([str(binary), str(home / "Documents")], "gust.log")
        wait(lambda: state().get("model", {}).get("settled"), "Gust listings settled", 30)

        wait(lambda: state().get("bookmarkAvailability", [None])[0] is True, "worker confirmed local bookmark")
        print("PASS bookmark_availability_is_async_and_skips_autofs (native publication)", flush=True)
        place("bookmark:photos on nas")
        assert any(row.startswith("photos on nas=") for row in state()["bookmarks"])
        shot("bookmarks")
        print("PASS smb_root_bookmarks_use_the_path_bar_label", flush=True)

        assert not list(calls.iterdir()), "a provider ran before an explicit click"
        book("Unsupported folder")
        wait(lambda: "cannot open this kind of bookmark" in state().get("alertText", ""), "unsupported scheme feedback")
        assert not list(calls.iterdir())
        book("SSH folder")
        ssh_calls = calls / "sshfs"
        wait(lambda: ssh_calls.exists() and "reader@sftp.invalid:/Quarter One" in ssh_calls.read_text(), "SFTP route")
        assert "StrictHostKeyChecking=yes" in ssh_calls.read_text()
        assert "port=2222" in ssh_calls.read_text()
        click((40, 80))
        wait(lambda: not state().get("connectBusy"), "SSHFS cancellation acknowledged", 8)
        book("SSH alias")
        wait(lambda: "second.invalid:/exports" in ssh_calls.read_text(), "SSH URL route")
        click((40, 80))
        wait(lambda: not state().get("connectBusy"), "SSH URL cancellation acknowledged", 8)
        book("SMB folder")
        wait(lambda: state().get("promptOpen") and state().get("promptMode") == "share-user", "SMB uses the Connect credential step")
        key("Return")
        smb_calls = calls / "gio"
        wait(lambda: smb_calls.exists() and "smb://nas.invalid/photos" in smb_calls.read_text(), "SMB route")
        wait(lambda: not state().get("connectBusy"), "SMB result")
        if state().get("connectOpen"):
            click((40, 80))
            wait(lambda: not state().get("connectOpen"), "Connect closed")
        print("PASS network_bookmarks_connect_only_on_click", flush=True)

        click(place("Trash"), "right")
        entry = wait(lambda: state().get("menuPoints", {}).get("Empty Trash…"), "sidebar Empty Trash action")
        click(entry)
        body = "Permanently delete 2 items from Trash? This cannot be undone."
        confirm(body)
        shot("empty-trash-confirmation")
        key("Return")
        wait(lambda: not state().get("confirmOpen") and state().get("emptyTrashState") == "", "default Cancel dismissed")
        assert all(item.read_bytes() == contents for item, contents in before.items())
        assert all(not list(root.glob(".gust-empty-*")) for root in roots)
        empty_button = wait(lambda: state().get("trashStatus") == "2 items"
                            and state().get("trashEmptyPoint"), "Trash refreshed after Cancel")
        unpaired = roots[0] / "files" / "unpaired"
        unpaired.write_text("retained fixture\n")
        unchecked = roots[0] / "files" / "unchecked"
        unchecked.write_text("unchecked fixture\n")
        unchecked_info = roots[0] / "info" / "unchecked.trashinfo"
        unchecked_info.write_text("invalid Trash information\n")
        click(empty_button)
        buttons = confirm(body + "\n\n1 item could not be checked and will be kept.")
        click(buttons["confirm"])
        wait(lambda: state().get("emptyTrashState") == "" and "Emptied 2 items" in state().get("emptyTrashResult", ""),
             "confirmed Empty Trash completes")
        assert all(not path.exists() for path in items)
        assert unpaired.read_text() == "retained fixture\n"
        assert unchecked.read_text() == "unchecked fixture\n"
        assert unchecked_info.read_text() == "invalid Trash information\n"
        assert state()["emptyTrashResult"] == "Emptied 2 items. 1 item could not be checked and was kept."
        assert restore_intent.read_text() == '{"version":1,"data_identity":{"dev":56}}\n'
        wait(lambda: state().get("trashItems") == [] and state().get("trashStatus") == "",
             "empty list refresh shows the result without an empty status")
        shot("empty-trash-done")
        print("PASS empty_trash_confirmation_and_cancel", flush=True)
    finally:
        for child in reversed(processes):
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
                try:
                    child.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=REPO / "target/debug/gust")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if not binary.is_relative_to(REPO / "target"):
        parser.error("the binary must come from the worktree's debug build")
    with binary.open("rb") as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as contents:
        if contents.find(b"GUST_QA_TRASH_FIXTURE") < 0:
            parser.error("the binary lacks the synthetic Trash discovery gate")
    with open("/tmp/gust-qa.lock", "a") as lease:
        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
        out = Path(tempfile.mkdtemp(prefix="gust-sidebar-qa-", dir="/tmp"))
        print(f"Private QA evidence in {out}", flush=True)
        exercise(binary, out)


if __name__ == "__main__":
    main()
