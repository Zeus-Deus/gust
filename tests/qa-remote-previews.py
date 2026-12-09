#!/usr/bin/env python3
"""Exercise previews and synthetic connections on a private headless desktop."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import signal
import struct
import subprocess
import time
import zlib


def make_preview_fixtures(documents):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    width, height = 192, 120
    rgb = bytes((43, 111, 192))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    pixels = zlib.compress((b"\0" + rgb * width) * height)
    (documents / "doc").write_bytes(
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", pixels) + chunk(b"IEND", b"")
    )

    drawing = b"0.17 0.44 0.75 rg 0 0 192 120 re f\n"
    objects = (
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 192 120] /Resources << >> /Contents 4 0 R >>",
        f"<< /Length {len(drawing)} >>\nstream\n".encode() + drawing + b"endstream",
    )
    pdf = b"%PDF-1.4\n"
    offsets = []
    for index, content in enumerate(objects, 1):
        offsets.append(len(pdf))
        pdf += f"{index} 0 obj\n".encode() + content + b"\nendobj\n"
    xref = len(pdf)
    pdf += b"xref\n0 5\n0000000000 65535 f \n"
    pdf += b"".join(f"{offset:010d} 00000 n \n".encode() for offset in offsets)
    pdf += f"trailer << /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    (documents / "paper").write_bytes(pdf)
    (documents / "notes.txt").write_text("first line\nsecond line")


def exercise(binary, out):
    out.mkdir(mode=0o700)
    home, run_dir, stubs, documents = (out / n for n in ("home", "run", "stubs", "files"))
    for directory in (home / ".config/labwc", home / ".config/gust", home / ".ssh",
                      home / ".cache", home / ".local/share", home / ".local/state",
                      run_dir, stubs, documents):
        directory.mkdir(parents=True, mode=0o700)
    (home / ".config/labwc/autostart").write_text(
        'printf "%s" "$WAYLAND_DISPLAY" > "$GUST_QA_DIR/display"\n'
    )
    (home / ".config/labwc/rc.xml").write_text(
        '<labwc_config><windowRules><windowRule identifier="*">'
        '<action name="Maximize"/></windowRule></windowRules></labwc_config>'
    )
    (home / ".config/gust/views.toml").write_text(
        f'local:{os.fsencode(documents).hex()} = "grid"\n'
    )
    (home / ".ssh/config").write_text("Host workshop\n  HostName synthetic.invalid\n  User fixture\n")
    make_preview_fixtures(documents)
    scripts = {
        "gio": r'''
case "$*" in
    --help) exit 0 ;;
    'mount --anonymous smb://nas/') exit 0 ;;
    'list -u -l smb://nas/') printf 'smb://nas/Release%%20Notes\t0\t(mountable)\n' ;;
    'mount --anonymous smb://nas/Release%20Notes')
        touch "$GUST_QA_DIR/share-selected"; exit 1 ;;
    *) exit 1 ;;
esac
''',
        "sshfs": r'''
printf '%s\n' "$$" >> "$GUST_QA_DIR/ssh-attempts"
printf '%s\n' '# Tailscale SSH requires an additional check.' \
    '# To authenticate, visit: https://login.tailscale.com/a/ExampleToken' >&2
exec sleep 90
''',
        "tailscale": """echo '{"BackendState":"Stopped"}'""",
        "lsblk": """echo '{"blockdevices":[]}'""",
    }
    for name, body in scripts.items():
        path = stubs / name
        path.write_text("#!/bin/sh\n" + body)
        path.chmod(0o700)

    env = dict(HOME=str(home), PATH=f"{stubs}:/usr/bin:/bin", LANG="C.UTF-8",
               XDG_RUNTIME_DIR=str(run_dir), XDG_CONFIG_HOME=str(home / ".config"),
               XDG_CACHE_HOME=str(home / ".cache"), XDG_DATA_HOME=str(home / ".local/share"),
               XDG_STATE_HOME=str(home / ".local/state"),
               WLR_BACKENDS="headless", WLR_LIBINPUT_NO_DEVICES="1", WLR_HEADLESS_OUTPUTS="1",
               QT_QPA_PLATFORM="wayland", QT_QUICK_BACKEND="software", GIO_USE_VFS="local",
               GUST_QA_DIR=str(out), GUST_QA_STATE=str(out / "state.json"),
               GUST_OMARCHY_STATE=str(out / "theme-state"))
    # No service activation on this bus. OpenURI can be observed without
    # starting a real portal or launching a browser.
    bus_config = out / "bus.conf"
    bus_config.write_text(
        f'<busconfig><type>session</type><listen>unix:path={run_dir}/bus</listen>'
        '<policy context="default"><allow own="*"/><allow send_destination="*"/>'
        '<allow receive_sender="*"/></policy></busconfig>'
    )
    processes = []

    def spawn(args, output):
        child = subprocess.Popen(args, env=env, stdout=output, stderr=subprocess.STDOUT,
                                 start_new_session=True)
        processes.append(child)
        return child

    def press(*keys):
        subprocess.run(["wtype", *keys], env=env, check=True, timeout=5)

    def state():
        try:
            return json.loads((out / "state.json").read_text())
        except (OSError, ValueError):
            return {}

    def wait(predicate, label):
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            if predicate():
                print(f"PASS {label}", flush=True)
                return
            time.sleep(.04)
        raise AssertionError(label)

    def shot(name):
        # The state signal can arrive one frame before the visual update.
        time.sleep(.25)
        subprocess.run(["grim", str(out / name)], env=env, check=True, timeout=5)

    def choose(key):
        for _ in range(len(state()["connectRows"]) + 1):
            if state().get("connectSelection") == key:
                press("-k", "Return")
                return
            press("-k", "Down")
            time.sleep(.08)
        raise AssertionError(f"Connect row {key} was not selectable")

    try:
        bus = spawn(["dbus-daemon", f"--config-file={bus_config}", "--nofork", "--nopidfile",
                     "--print-address=1"], subprocess.PIPE)
        env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().decode().strip()
        assert env["DBUS_SESSION_BUS_ADDRESS"].startswith("unix:")
        with (out / "labwc.log").open("w") as log:
            spawn(["labwc"], log)
        wait(lambda: (out / "display").exists(), "private compositor")
        env["WAYLAND_DISPLAY"] = str(run_dir / (out / "display").read_text())
        with (out / "gust.log").open("w") as log:
            spawn([str(binary), str(documents)], log)
        wait(lambda: state().get("model", {}).get("count") == 3, "fixture folder")
        wait(lambda: set(state()["model"].get("visible_thumbnails", ())) == {"doc", "paper"},
             "extensionless PNG and PDF have Grid thumbnails")
        for key, name in (("Home", "doc"), ("End", "paper")):
            press("-k", key, "-k", "space")
            wait(lambda: state().get("quickLookName") == name and state().get("quickLookVisual") == "image",
                 f"extensionless {name} has a Quick Look image")
            shot(f"quick-look-{name}.png")
            press("-k", "Escape")
        press("-k", "Home")
        wait(lambda: state().get("model", {}).get("cursor") == 0, "focus first Grid item")
        press("-k", "Right")
        wait(lambda: state().get("model", {}).get("cursor") == 1, "focus text file")
        press("-k", "space")
        wait(lambda: state().get("quickLookName") == "notes.txt"
             and state().get("quickLookKind") == "Plain text"
             and state().get("quickLookLines") == 2 and state().get("quickLookFacts"),
             "Quick Look publishes text and metadata together")
        shot("quick-look-text.png")
        press("-k", "Escape")
        press(":")
        wait(lambda: state().get("paletteOpen"), "palette")
        press("connect")
        # The first palette match is the fixture SSH alias. The next one
        # opens Connect without starting a connection.
        press("-k", "Down", "-k", "Return")
        wait(lambda: state().get("connectOpen"), "Connect panel")
        choose("action:share-add")
        wait(lambda: state().get("promptOpen") and state().get("promptMode") == "share-address", "share address")
        press("smb://nas/")
        press("-k", "Return")
        wait(lambda: any(r.get("text") == "Release Notes" for r in state().get("connectRows", [])),
             "SMB server lists shares from the GIO fixture")
        shot("share-list.png")
        choose("action:share-choice:smb://nas/Release%20Notes")
        wait(lambda: state().get("promptOpen") and state().get("promptMode") == "share-user", "share login")
        press("-k", "Return")
        wait(lambda: (out / "share-selected").exists() and not state().get("connectBusy"),
             "selection enters the ordinary mount path with the encoded URI")
        title = "Tailscale needs you to confirm this login to workshop"
        choose("ssh:workshop")
        wait(lambda: state().get("connectFeedbackTitle") == title and state().get("connectBusy"),
             "SSH check notice names the connecting computer while the attempt is alive")
        shot("ssh-check.png")
        with (out / "portal.log").open("w") as log:
            spawn(["dbus-monitor", "--session",
                   "type='method_call',interface='org.freedesktop.portal.OpenURI',member='OpenURI'"], log)
        wait(lambda: "NameAcquired" in (out / "portal.log").read_text(), "private D-Bus monitor")
        press("-k", "Tab", "-k", "Return")
        wait(lambda: "https://login.tailscale.com/a/ExampleToken" in (out / "portal.log").read_text(),
             "login button requests OpenURI on the private bus")
        press("-k", "Tab", "-k", "Return")
        wait(lambda: not state().get("connectBusy"), "Cancel ends the challenged attempt")
        press("-k", "r")
        wait(lambda: len((out / "ssh-attempts").read_text().splitlines()) == 2
             and state().get("connectFeedbackTitle") == title, "Retry starts the same SSH route")
        press("-k", "Tab", "-k", "Tab", "-k", "Return")
        wait(lambda: not state().get("connectBusy"), "retried attempt can also be cancelled")
        assert "ExampleToken" not in (out / "state.json").read_text()
        assert not re.search(r"ReferenceError|TypeError|Binding loop|Cannot assign|QML creation FAILED",
                             (out / "gust.log").read_text())
        print("PASS no challenge URL in QA state and no QML runtime errors", flush=True)
    finally:
        attempts = out / "ssh-attempts"
        if attempts.exists():
            for pid in map(int, attempts.read_text().splitlines()):
                try:
                    if Path(f"/proc/{pid}/cmdline").read_bytes() == b"sleep\x0090\x00":
                        os.kill(pid, signal.SIGTERM)
                except (FileNotFoundError, ProcessLookupError):
                    pass
        for child in reversed(processes):
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
        for child in reversed(processes):
            try:
                child.wait(timeout=3)
            except subprocess.TimeoutExpired:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    binary, output = args.binary.resolve(), args.output.resolve()
    if not output.is_relative_to(Path("/tmp")) or output.exists():
        parser.error("--output must be a fresh directory beneath /tmp")
    if not binary.is_file() or any(not shutil.which(tool, path="/usr/bin:/bin")
                                   for tool in ("wtype", "grim", "labwc", "dbus-daemon", "dbus-monitor")):
        print("SKIP native fixture tools or Gust build missing")
        raise SystemExit(77)
    exercise(binary, output)
