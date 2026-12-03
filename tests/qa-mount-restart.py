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
    tools = ("systemd-run", "systemctl", "rclone", "sshfs", "fusermount3", "labwc", "grim",
             "dbus-daemon", "wlr-randr", "wayland-scanner", "cc")
    sftp = next((path for path in ("/usr/lib/ssh/sftp-server", "/usr/lib/openssh/sftp-server",
                                   "/usr/libexec/sftp-server") if os.access(path, os.X_OK)), None)
    manager = Path(os.environ.get("XDG_RUNTIME_DIR", "/nonexistent")) / "systemd/private"
    if (any(not shutil.which(tool) for tool in tools) or not sftp or not manager.is_socket()
            or not os.access("/dev/fuse", os.R_OK | os.W_OK)):
        print("SKIP: requires a user manager, FUSE, SSHFS, sftp-server, rclone and the private labwc test tools")
        return 77
    client = args.systemd_run.resolve(strict=True) if args.systemd_run else shutil.which("systemd-run")
    lab = Path(tempfile.mkdtemp(prefix="gust-mount-restart-", dir="/tmp"))
    print(f"Native test output: {lab}", flush=True)
    home, runtime, app_runtime = lab / "home", lab / "r", lab / 'run-${HOME}'
    config, stubs, backend = lab / "compositor", lab / "bin", lab / "backend"
    ssh_backend = lab / "sftp"
    for path in (ssh_backend, home / ".ssh", home / ".config/rclone", home / "Documents", runtime, app_runtime / "systemd",
                 config / "labwc", stubs, backend):
        path.mkdir(mode=0o700, parents=True)
    private = app_runtime / "systemd/private"
    private.symlink_to(manager)
    # Group only this fixture's transient helper scopes so failure cleanup
    # can stop their backends without looking up processes by executable name.
    # Hyphens in slice names create extra parent slices in the user manager.
    backend_slice = lab.name.replace("-", "") + ".slice"
    launcher = stubs / "systemd-run"
    launcher.write_text("#!/bin/sh\nexec " + shlex.join([str(client), "--slice=" + backend_slice]) + ' "$@"\n')
    launcher.chmod(0o700)
    for name in ("lsblk", "tailscale", "systemctl"):
        stub = stubs / name
        stub.write_text("#!/bin/sh\nexit 1\n")
        stub.chmod(0o700)
    # SSHFS speaks SFTP to this local read-only server over its ordinary
    # transport pipes. No network connection or SSH identity is needed.
    ssh = stubs / "ssh"
    launches = lab / "ssh-launches"
    ssh.write_text('#!/bin/sh\necho start >> "$GUST_OPTIMIZATION_LAB/ssh-launches" || exit 1\nexec '
                   + shlex.join([sftp, "-R", "-d", str(ssh_backend)]) + "\n")
    ssh.chmod(0o700)
    (home / ".ssh/config").write_text("Host studio\n HostName studio.invalid\n")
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
    mounts = {"cloud:archive": app_runtime / "gust/cloud/archive", "ssh:studio": app_runtime / "gust/places/studio"}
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

    def place_action(route, disconnect=False):
        # Discovery can finish before the maximized window or the closing
        # Connect overlay has presented its final sidebar coordinates.
        time.sleep(0.8)
        if not state()["connectOpen"]:
            click("placePoints", "connect")
        click("connectPoints", route + ":off" if disconnect else route)
        name = route.split(":")[1]
        wait(lambda: (name in state()["connectedPlaces"]) == (not disconnect), f"sidebar state for {name}")

    def click(section, name):
        wait(lambda: name in state().get(section, {}), f"visible {name}")
        x, y = state()[section][name]
        run([lab / "pointer", str(x), str(y), "1280", "900"], env=env)

    def mount_id(mount):
        # The generated fixture paths contain no mountinfo escape characters.
        path = os.fsencode(mount)
        with open("/proc/self/mountinfo", "rb") as table:
            for line in table:
                fields = line.split()
                if fields[4] == path:
                    return int(fields[0])
        return None

    def stop_window():
        run(["systemctl", "--user", "stop", unit])

    with ExitStack() as reap, ExitStack() as cleanup:
        def mount_command(argv, *, check=True):
            # A FUSE request can remain in the kernel after SIGKILL. Unwind
            # through both fixture unmounts before waiting for a stuck child.
            proc = subprocess.Popen(argv, stdout=subprocess.PIPE)
            try:
                output, _ = proc.communicate(timeout=15)
            except BaseException:
                reap.callback(proc.wait, timeout=2)
                proc.kill()
                raise
            finally:
                proc.stdout.close()
            if check and proc.returncode:
                raise subprocess.CalledProcessError(proc.returncode, argv, output)
            return output

        def read_mount_file(path):
            return mount_command(["cat", "--", path])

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

        def stop_backends(*options):
            result = subprocess.run(["systemctl", "--user", *options, "stop", backend_slice], timeout=15)
            if result.returncode != 5:  # systemctl reports an absent unit as EXIT_NOTINSTALLED.
                result.check_returncode()

        # ExitStack runs this after all mount cleanup, including on success.
        cleanup.callback(stop_backends)

        def unmount_fixture(mount):
            original = mount_id(mount)
            if original is None:
                return
            try:
                mount_command(["fusermount3", "-u", mount])
            except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
                if mount_id(mount) == original:
                    # Only disposable fixture mounts reach this path. Stopping
                    # their scopes releases pending FUSE requests. A test-held
                    # file descriptor can still require a lazy detach.
                    try:
                        stop_backends("--no-block")
                    finally:
                        if mount_id(mount) == original:
                            # The exiting backend may finish unmounting first.
                            # The mount table below decides whether it worked.
                            mount_command(["fusermount3", "-uz", mount], check=False)
            assert mount_id(mount) is None, f"fixture mount still registered at {mount}"

        for mount in mounts.values():
            cleanup.callback(unmount_fixture, mount)

        def stop_fixture():
            if subprocess.run(["systemctl", "--user", "is-active", "--quiet", unit], timeout=15).returncode == 0:
                stop_window()
        cleanup.callback(stop_fixture)

        open_window()
        for route in mounts:
            place_action(route)
        original_ids = {route: mount_id(mount) for route, mount in mounts.items()}
        assert None not in original_ids.values()
        launches_before_stop = launches.read_bytes()
        assert launches_before_stop, "SFTP transport never started"
        stop_window()
        # Fresh bytes prove the SSHFS transport still answers after shutdown.
        (ssh_backend / "after-close").write_bytes(b"sftp fixture\n")
        for route, mount in mounts.items():
            assert mount_id(mount) == original_ids[route]
        assert read_mount_file(mounts["ssh:studio"] / "after-close") == b"sftp fixture\n"
        assert launches.read_bytes() == launches_before_stop, "SSHFS restarted its SFTP transport"
        assert read_mount_file(mounts["cloud:archive"] / "sample") == b"fixture bytes\n"
        open_window()
        wait(lambda: set(state().get("connectedPlaces", [])) == {"archive", "studio"}, "both rows after restart")
        run(["grim", lab / "reopened.png"], env=env)
        for route, mount in mounts.items():
            place_action(route, disconnect=True)
            assert mount_id(mount) is None
        stop_window()

        # The app can still mount directly when its session manager is unreachable.
        private.unlink()
        open_window()
        place_action("cloud:archive")
        assert read_mount_file(mounts["cloud:archive"] / "sample") == b"fixture bytes\n"
        place_action("cloud:archive", disconnect=True)
        assert mount_id(mounts["cloud:archive"]) is None
    print("PASS: SSHFS and rclone survived service exit, remained readable and disconnected on reopen")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
