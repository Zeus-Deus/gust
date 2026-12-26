#!/usr/bin/env python3
"""Check where the Grid view places, finds and selects its tiles.

Requires Qt6 Quick Test. TileLayout.qml is pure arithmetic: no theme, model or
window is involved.
"""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runner", help="qmltestrunner from the selected Qt SDK")
    args = parser.parse_args()
    repo = Path(__file__).resolve().parent.parent
    runner = args.runner or shutil.which("qmltestrunner6") or "/usr/lib/qt6/bin/qmltestrunner"
    if not Path(runner).is_file():
        raise SystemExit("Qt6 qmltestrunner is required")
    with tempfile.TemporaryDirectory(prefix="gust-tile-layout-") as temp:
        root = Path(temp)
        # On its own: beside the other views it would need the app's module.
        (root / "ui").mkdir()
        shutil.copy2(repo / "ui/TileLayout.qml", root / "ui")
        test = (repo / "tests/qml/tst_tile_layout.qml").read_text()
        (root / "tst_tile_layout.qml").write_text(test.replace("@UI_URL@", (root / "ui").as_uri()))
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   QT_FORCE_STDERR_LOGGING="1", HOME=str(root / "home"))
        raise SystemExit(subprocess.run([runner, "-input", str(root / "tst_tile_layout.qml")],
                                        env=env, check=False, timeout=110).returncode)


if __name__ == "__main__":
    main()
