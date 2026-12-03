#!/usr/bin/env python3
"""Exercise Gust's Connect and Disconnect across a systemd user service restart."""
import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile
import time


def wait(check, label):
    end = time.monotonic() + 20
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.1)
    raise AssertionError(label)


def run(argv, **kwargs):
    return subprocess.run(argv, check=True, timeout=15, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--systemd-run", type=Path, help="test a different systemd-run client")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    tools = ("systemd-run", "systemctl", "rclone", "fusermount3", "labwc", "grim",
             "dbus-daemon", "wlr-randr", "wayland-scanner", "cc")
    manager = Path(os.environ.get("XDG_RUNTIME_DIR", "/nonexistent")) / "systemd/private"
    if (any(not shutil.which(tool) for tool in tools) or not manager.is_socket()
            or not os.access("/dev/fuse", os.R_OK | os.W_OK)):
        print("SKIP: requires a user manager, FUSE, rclone and the private labwc test tools")
        return 77
    client = args.systemd_run.resolve(strict=True) if args.systemd_run else shutil.which("systemd-run")
    lab = Path(tempfile.mkdtemp(prefix="gust-mount-restart-", dir="/tmp"))
    print(f"Native test output: {lab}", flush=True)
    home, runtime, app_runtime = lab / "home", lab / "r", lab / 'run-${HOME}'
    config, stubs, backend = lab / "compositor", lab / "bin", lab / "backend"
    for path in (home / ".config/rclone", home / "Documents", runtime, app_runtime / "systemd",
                 config / "labwc", stubs, backend):
        path.mkdir(mode=0o700, parents=True)
    private = app_runtime / "systemd/private"
    private.symlink_to(manager)
    (stubs / "systemd-run").symlink_to(client)
    for name in ("lsblk", "tailscale", "systemctl"):
        stub = stubs / name
        stub.write_text("#!/bin/sh\nexit 1\n")
        stub.chmod(0o700)
    (backend / "sample").write_bytes(b"fixture bytes\n")
    (home / ".config/rclone/rclone.conf").write_text(f"[archive]\ntype = alias\nremote = {backend}\n")
    (config / "labwc/rc.xml").write_text(
        '<labwc_config><theme><maximizedDecoration>none</maximizedDecoration></theme>'
        '<windowRules><windowRule identifier="*"><action name="Maximize"/>'
        '</windowRule></windowRules></labwc_config>')
    (config / "labwc/autostart").write_text(
        'echo "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" > "$GUST_OPTIMIZATION_LAB/display"\n')

    tests = Path(__file__).resolve().parent
    protocol = tests / "protocols/wlr-virtual-pointer-unstable-v1.xml"
    run(["wayland-scanner", "client-header", protocol, lab / "wlr-virtual-pointer-unstable-v1-client-protocol.h"])
    run(["wayland-scanner", "private-code", protocol, lab / "protocol.c"])
    run(["cc", "-I", lab, tests / "wayland-pointer.c", lab / "protocol.c", "-lwayland-client", "-o", lab / "pointer"])

    env = dict(PATH=f"{stubs}:/usr/bin:/bin", LANG="C.UTF-8", HOME=str(home), XDG_RUNTIME_DIR=str(runtime),
               XDG_CONFIG_HOME=str(config), GUST_OPTIMIZATION_LAB=str(lab), GUST_OMARCHY_STATE=str(lab / "theme"),
               WLR_BACKENDS="headless", WLR_HEADLESS_OUTPUTS="1", WLR_LIBINPUT_NO_DEVICES="1",
               QT_QPA_PLATFORM="wayland", QT_QUICK_BACKEND="software", GIO_USE_VFS="local", GVFS_DISABLE_FUSE="1")
    receipt = lab / "state.json"
    mount = app_runtime / "gust/cloud/archive"
    unit = lab.name + ".service"

    def state():
        try:
            return json.loads(receipt.read_text())
        except FileNotFoundError:
            return {}

    def open_window():
        receipt.unlink(missing_ok=True)
        run([client, "--user", "--quiet", "--collect", "--unit", unit, "--", lab / "launch"])
        wait(lambda: state().get("places", {}).get("cloud"), "cloud discovery in new window")

    def cloud_action(disconnect=False):
        # Discovery can finish before the maximized window or the closing
        # Connect overlay has presented its final sidebar coordinates.
        time.sleep(0.8)
        if not state()["connectOpen"]:
            click("placePoints", "connect")
        click("connectPoints", "cloud:archive:off" if disconnect else "cloud:archive")
        wanted = [] if disconnect else ["archive"]
        wait(lambda: state().get("connectedPlaces") == wanted, "sidebar connection state")

    def click(section, name):
        wait(lambda: name in state().get(section, {}), f"visible {name}")
        x, y = state()[section][name]
        run([lab / "pointer", str(x), str(y), "1280", "900"], env=env)

    def stop_window():
        run(["systemctl", "--user", "stop", unit])

    with ExitStack() as cleanup:
        def spawn(argv, **kwargs):
            proc = subprocess.Popen(argv, env=env, **kwargs)
            cleanup.callback(proc.wait, timeout=10)
            cleanup.callback(proc.terminate)
            return proc

        bus = spawn(["dbus-daemon", "--session", "--nofork", "--nopidfile", "--print-address=1"],
                    stdout=subprocess.PIPE, text=True)
        env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
        spawn(["labwc"], stderr=cleanup.enter_context((lab / "labwc.log").open("w")))
        wait(lambda: (lab / "display").exists(), "private Wayland display")
        env["WAYLAND_DISPLAY"] = (lab / "display").read_text().strip()
        run(["wlr-randr", "--output", "HEADLESS-1", "--custom-mode", "1280x900"], env=env)
        app_env = dict(env, XDG_CONFIG_HOME=str(home / ".config"), XDG_RUNTIME_DIR=str(app_runtime),
                       GUST_QA_STATE=str(receipt))
        # Supply the fixture environment literally, including the dollar in the runtime path.
        launch = lab / "launch"
        launch.write_text("#!/bin/sh\nexec " + shlex.join([
            "/usr/bin/env", "-i", *(f"{k}={v}" for k, v in app_env.items()), str(binary),
            str(home / "Documents")]) + "\n")
        launch.chmod(0o700)

        def stop_fixture():
            if subprocess.run(["systemctl", "--user", "is-active", "--quiet", unit]).returncode == 0:
                stop_window()
            if mount.is_mount():
                run(["fusermount3", "-u", mount])
        cleanup.callback(stop_fixture)

        open_window()
        cloud_action()
        assert mount.is_mount()
        device = mount.stat().st_dev
        stop_window()
        assert mount.is_mount() and mount.stat().st_dev == device
        assert (mount / "sample").read_bytes() == b"fixture bytes\n"
        open_window()
        wait(lambda: state().get("connectedPlaces") == ["archive"], "connected row after restart")
        run(["grim", lab / "reopened.png"], env=env)
        cloud_action(disconnect=True)
        assert not mount.is_mount()
        stop_window()

        # The app can still mount directly when its session manager is unreachable.
        private.unlink()
        open_window()
        cloud_action()
        assert (mount / "sample").read_bytes() == b"fixture bytes\n"
        cloud_action(disconnect=True)
        assert not mount.is_mount()
    print("PASS: original mount survived service exit, reopened, disconnected and direct fallback worked")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
