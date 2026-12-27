#!/usr/bin/env python3
"""Exercise the actual sidebar with Qt; only model I/O and theme are fixtures."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
import qml_module  # noqa: E402


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    source = Path(__file__).resolve().parent.parent
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    module = output / "com/gust/app"
    module.mkdir(parents=True)
    qml_module.install(module, source)
    for name in ["Sidebar.qml"]:
        shutil.copyfile(source / "ui" / name, output / name)
    shutil.copyfile(source / "ui/tests/tst_sidebar.qml", output / "tst_sidebar.qml")
    (output / "home").mkdir()
    (output / "runtime").mkdir(mode=0o700)
    env = dict(os.environ, HOME=str(output / "home"),
               XDG_RUNTIME_DIR=str(output / "runtime"),
               QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software")
    result = subprocess.run(["/usr/lib/qt6/bin/qmltestrunner", "-import", str(output),
                             "-input", str(output)], env=env, capture_output=True, text=True, timeout=60)
    log = result.stdout + result.stderr
    (output / "run.log").write_text(log)
    print(log, end="")
    return result.returncode


if __name__ == "__main__":
    raise SystemExit(main())
