#!/usr/bin/env python3
"""Run the actual PermissionsDialog in Qt against a recording stand-in model.

Proves the card's own logic: real bits shown, mixed bits kept, only changed
bits asked for, Cancel/Escape/unchanged never apply, refusals stay visible,
keyboard stays inside, and nothing is lost or out of reach in the smallest
window at the largest zoom and density. The worker, set_modes and undo are
proven by the Rust tests in gust-ops attrs and gust-app permissions_json_tests. Theme tokens and
FileIcon are stubs; ScrollIndicator is the real one.
"""
from pathlib import Path
import argparse
import hashlib
import json
import shutil
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tests"))
import qml_module  # noqa: E402

FILE_ICON = """import QtQuick
Item { property string look: ""; property real size: 32; width: size; height: size }
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    source = args.source.resolve()
    output = args.output.resolve()
    if output.exists():
        raise RuntimeError("Use a new evidence directory for every run")
    output.mkdir(parents=True, mode=0o700)
    names = ["ui/PermissionsDialog.qml", "ui/ScrollIndicator.qml",
             "ui/tests/tst_permissions_dialog.qml",
             "crates/app/tests/permissions_dialog_regressions.py"]
    hashes = {n: hashlib.sha256((source / n).read_bytes()).hexdigest() for n in names}
    for name in names[:3]:
        shutil.copyfile(source / name, output / Path(name).name)
    (output / "FileIcon.qml").write_text(FILE_ICON)
    module = output / "com/gust/app"
    module.mkdir(parents=True)
    qml_module.install(module, source)

    for directory in ["home", "runtime", "tmp"]:
        (output / directory).mkdir(mode=0o700)
    env = {
        "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8",
        "HOME": str(output / "home"), "TMPDIR": str(output / "tmp"),
        "XDG_RUNTIME_DIR": str(output / "runtime"),
        "QT_QPA_PLATFORM": "offscreen", "QT_QUICK_BACKEND": "software",
        "QT_FORCE_STDERR_LOGGING": "1", "QT_ASSUME_STDERR_HAS_CONSOLE": "1",
    }
    argv = ["/usr/lib/qt6/bin/qmltestrunner", "-import", str(output),
            "-input", str(output / "tst_permissions_dialog.qml")]
    p = subprocess.run(argv, env=env, capture_output=True, text=True, timeout=60)
    log = p.stdout + p.stderr
    (output / "run.log").write_text(log)
    unchanged = all(hashlib.sha256((source / n).read_bytes()).hexdigest() == h
                    for n, h in hashes.items())
    receipt = {"argv": argv, "exit": p.returncode, "source_hashes": hashes,
               "source_unchanged": unchanged,
               "scope": "actual PermissionsDialog logic and keyboard; model, theme and FileIcon synthetic"}
    (output / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print(log, end="")
    return p.returncode if unchanged else 1


if __name__ == "__main__":
    sys.exit(main())
