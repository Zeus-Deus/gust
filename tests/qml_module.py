"""The module com.gust.app for tests: every shipped QML file, with the real
Tokens.qml and Icons.qml. Only the Rust object that reads the desktop's theme
is a stand-in, so a token a component starts using is there for its test too.
"""
import os
import re
import shutil
import subprocess
from pathlib import Path

# What the stand-in says. Whole numbers, so a test can count pixels.
COLORS = {
    "background": "#202020", "dark_background": "#151515", "darker_background": "#0b0b0b",
    "lighter_background": "#303030", "bar_background": "#151515", "menu_background": "#303030",
    "foreground": "#eeeeee", "dark_foreground": "#999999", "bright_foreground": "#ffffff",
    "accent": "#ffaa00", "selection": "#444444", "selected_background": "#444444",
    "selected_text": "#ffffff", "muted": "#888888", "border": "#666666", "red": "#ff6666",
    "green": "#66cc66", "yellow": "#ddcc44", "orange": "#ff9955", "blue": "#6699ff",
    "cyan": "#66cccc", "magenta": "#ee77aa",
}
METRICS = {"border_width": 1, "normal_border_alpha": 0.4,
           "selected_background_alpha": 0.2, "selection_fill_alpha": 0.35}


def theme(colors=None, light=False):
    pairs = lambda d: ", ".join(f'"{k}": {v!r}'.replace("'", '"') for k, v in d.items())
    return f"""    property QtObject tokens: QtObject {{
        property int revision: 0
        property int icons_rev: 0
        property string name: "fixture"
        property bool is_light: {str(light).lower()}
        property var colors: ({{ {pairs(COLORS | (colors or {}))} }})
        // The two a test changes, as zoom and Settings do.
        property real fontBase: 12
        property real spacingScale: 1
        property var metrics: ({{ {pairs(METRICS)} }})
        function color(k) {{ return colors[k] || "#ff00ff" }}
        function metric(k) {{ return k === "font_base" ? fontBase : k === "spacing_scale" ? spacingScale : metrics[k] || 0 }}
        function icon_look(k) {{ return k.indexOf("\\t") >= 0 ? k : k.startsWith("d:") || k === "folder" ? "folder" : "page\\tcode\\t\\t" }}
        function watch_theme() {{}}
        function reload() {{}}
    }}"""


def qt_version():
    """The Qt these tests run on, as (6, 4); (99, 0) when nothing says."""
    for tool in (os.environ.get("QMAKE"), "qmake6", "qmake"):
        try:
            said = subprocess.run([tool, "-query", "QT_VERSION"], capture_output=True, text=True, check=True)
            return tuple(int(n) for n in said.stdout.split(".")[:2])
        except (TypeError, OSError, ValueError, subprocess.CalledProcessError):
            continue
    return (99, 0)


def for_qt(text, version):
    """Gust needs Qt 6.11, but CI runs these tests on Ubuntu's 6.4 as well,
    which cannot say how a Shape smooths its edges."""
    return text if version >= (6, 6) else re.sub(r"\n *preferredRendererType: [^\n]*", "", text)


def install(module, source, colors=None, light=False, leave_out=("Main.qml",)):
    """Write the module into `module` from the checkout at `source`."""
    module, ui = Path(module), Path(source) / "ui"
    module.mkdir(parents=True, exist_ok=True)
    version = qt_version()
    tokens = (ui / "Tokens.qml").read_text().replace("import com.gust.app\n", "")
    start = tokens.index("    property ThemeTokens tokens: ThemeTokens {")
    end = tokens.index("\n    }", start) + len("\n    }")
    (module / "Tokens.qml").write_text(tokens[:start] + theme(colors, light) + tokens[end:])
    types = ["module com.gust.app"]
    for path in sorted(ui.glob("*.qml")):
        if path.name in leave_out:
            continue
        if path.name != "Tokens.qml":
            (module / path.name).write_text(for_qt(path.read_text(), version))
        single = re.match(r"\s*pragma Singleton", path.read_text())
        types.append(f"{'singleton ' if single else ''}{path.stem} 1.0 {path.name}")
    (module / "icons").mkdir(exist_ok=True)
    shutil.copyfile(ui / "icons/gust-icons.ttf", module / "icons/gust-icons.ttf")
    (module / "qmldir").write_text("\n".join(types) + "\n")
    return module
