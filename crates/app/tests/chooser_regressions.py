#!/usr/bin/env python3
"""Run the exact Main.qml Open/Save dialog flow in Qt against a stand-in model.

Exercises the production chooser controls, More menu, palette and dispatcher
with a synthetic model, theme and counted Qt.quit(). Covers confirmation,
stale answers, keyboard acceptance, picker suggestions and launch refusal.
Rust tests in crates/core/tests/chooser.rs cover worker and result-file I/O.
"""
from pathlib import Path
import argparse
import hashlib
import json
import shutil
import subprocess
import sys

from tab_model_regressions import block, replace_once


TOKENS = """pragma Singleton
import QtQuick
QtObject {
    readonly property color background: "#101010"
    readonly property color backgroundDark: "#0a0a0a"
    readonly property color barBackground: "#0c0c0c"
    readonly property color menuBackground: "#111111"
    readonly property color foreground: "#eeeeee"
    readonly property color foregroundDim: "#999999"
    readonly property color foregroundBright: "#ffffff"
    readonly property color border: "#666666"
    readonly property color accent: "#ccaa55"
    readonly property color danger: "#ff6666"
    readonly property real borderAlpha: 1
    readonly property int borderWidth: 1
    readonly property int radius: 0
    readonly property real spacingScale: 1
    readonly property int fontCaption: 10
    readonly property int fontSmall: 11
    readonly property int fontBody: 12
    readonly property int fontSubtitle: 13
    readonly property string fontFamily: "monospace"
    readonly property string monoFamily: "monospace"
    readonly property color line: "#404040"
    readonly property color outline: "#606060"
    readonly property int spaceXs: 3
    readonly property int spaceSm: 4
    readonly property int spaceMd: 6
    readonly property int spaceLg: 8
    readonly property int spaceXl: 10
    readonly property int spaceXxl: 14
    readonly property bool nerdGlyphs: false
    readonly property int fontHeading: 16
    readonly property int rowHeight: 24
    readonly property int animFast: 80
    readonly property real selectedAlpha: 0.4
    readonly property color selectedBackground: "#444444"
    readonly property color selectedText: "#ffffff"
    readonly property int rowPaddingX: 12
    readonly property int controlHeight: 28
    function withAlpha(c, a) { return Qt.rgba(c.r, c.g, c.b, a) }
}
"""

FUNCTIONS = ["selectionSettling", "refreshChooserTarget", "chooserAccept", "chooserChecked", "chooserForgetCheck",
             "chooserAskReplace", "chooserReplaceConfirmed", "chooserAnswer", "chooserCancel",
             "chooserActivate", "chooserReturn", "chooserFits", "chooserMenu", "chooserFilterPage",
             "openMoreMenu", "runAction", "runKeyAction", "shareDialogClosed",
             "openSearch", "applySearch", "closeSearch", "clearFilter", "keepFilter"]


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
    copies = ["ui/ChooserBar.qml", "ui/ChooserFooter.qml", "ui/ConfirmDialog.qml", "ui/HintStrip.qml",
              "ui/BarButton.qml", "ui/Glyph.qml", "ui/ContextMenu.qml", "ui/CommandPalette.qml", "ui/WheelScroll.qml"]
    names = ["ui/Main.qml", "ui/tests/tst_chooser_bar.qml.in",
             "crates/app/tests/chooser_regressions.py",
             "crates/app/tests/tab_model_regressions.py"] + copies
    hashes = {n: hashlib.sha256((source / n).read_bytes()).hexdigest() for n in names}

    text = (source / "ui/Main.qml").read_text()
    state = text[text.index("    property string chooserMode:"):text.index("    // --- tabs ------")]
    hints = block(text, "readonly property var chooserHints:")
    refused = text[text.index("    readonly property var chooserRefused:"):]
    refused = refused[:refused.index("]\n") + 2]
    wiring = [block(text, "Shortcut {\n        sequences"),
              block(text, "Connections {\n        target: win.chooserMode")]
    bars = [block(text, "ChooserBar {\n            id: chooserBar"),
            block(text, "Rectangle {\n            id: filterBar"),
            block(text, "ChooserFooter {\n            id: chooserFooter")]
    confirm = text[text.index("        id: confirm\n"):]
    fixture = (source / "ui/tests/tst_chooser_bar.qml.in").read_text()
    fixture = replace_once(fixture, "id: fake", '''id: fake
        readonly property string template_items: "[]"
        readonly property bool finding: false
        function refresh_templates() {}''')
    template_list = block(text, "readonly property var templateList:")
    template_owner = next(line for line in text.splitlines()
                          if line.strip().startswith("property var templateMenuModel:"))
    fixture = replace_once(fixture, "@STATE@", "\n".join([
        state, hints, refused, "readonly property bool adminMode: false", template_list, template_owner,
    ]))
    fixture = replace_once(fixture, "@FUNCTIONS@",
                           "\n".join(block(text, "function " + n + "(") for n in FUNCTIONS))
    fixture = replace_once(fixture, "@WIRING@", "\n".join(wiring))
    fixture = replace_once(fixture, "@MORE_BUTTON@", block(text, "BarButton {\n                    id: moreButton"))
    menus = [block(text, "ContextMenu {\n        id: contextMenu"),
             block(text, "CommandPalette {\n        id: palette")]
    fixture = replace_once(fixture, "@MENUS@", "\n".join(menus))
    fixture = replace_once(fixture, "@BARS@", "\n".join(bars))
    fixture = replace_once(fixture, "@CONFIRM_CLOSED@", block(confirm, "onClosed:"))
    accepted = block(confirm, "onAccepted:")
    rejected = block(confirm, "onRejected:")
    guard = 'if (confirm.purpose === "chooser-replace") {'
    fixture = replace_once(fixture, "@CONFIRM_ACCEPTED@", block(accepted, guard))
    fixture = replace_once(fixture, "@CONFIRM_REJECTED@", block(rejected, guard))
    if "Qt.quit()" not in fixture:
        raise ValueError("Expected the production quit call in the extracted flow")
    fixture = fixture.replace("Qt.quit()", "win.quitCalls += 1")
    (output / "tst_chooser_bar.qml").write_text(fixture)
    module = output / "com/gust/app"
    module.mkdir(parents=True)
    types = ["module com.gust.app", "singleton Tokens 1.0 Tokens.qml"]
    for name in copies:
        component = source / name
        shutil.copyfile(component, module / component.name)
        types.append(f"{component.stem} 1.0 {component.name}")
    (module / "qmldir").write_text("\n".join(types) + "\n")
    (module / "Tokens.qml").write_text(TOKENS)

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
            "-input", str(output / "tst_chooser_bar.qml")]
    p = subprocess.run(argv, env=env, capture_output=True, text=True, timeout=120)
    log = p.stdout + p.stderr
    (output / "run.log").write_text(log)
    unchanged = all(hashlib.sha256((source / n).read_bytes()).hexdigest() == h
                    for n, h in hashes.items())
    receipt = {"argv": argv, "exit": p.returncode, "source_hashes": hashes,
               "source_unchanged": unchanged,
               "scope": "exact Main.qml dialog flow and actual ChooserBar/ChooserFooter/ConfirmDialog/"
                        "HintStrip/More menu/CommandPalette; model and theme synthetic, Qt.quit counted"}
    (output / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print(log, end="")
    return p.returncode if unchanged else 1


if __name__ == "__main__":
    sys.exit(main())
