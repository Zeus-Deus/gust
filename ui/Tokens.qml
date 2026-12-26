pragma Singleton
import QtQuick
import com.gust.app

// Single source of theme truth for every QML file.
// No colour/font/radius/spacing literal may appear anywhere else in ui/.
QtObject {
    id: root

    // Watches Omarchy's theme folder: switching themes repaints Gust live.
    property ThemeTokens tokens: ThemeTokens {
        Component.onCompleted: watch_theme()
    }

    // Every token goes through these so it depends on `revision`: `color()`
    // is a call, and QML only re-evaluates a binding for PROPERTIES it read.
    function col(k) { return tokens.revision >= 0 ? tokens.color(k) : "" }
    function met(k) { return tokens.revision >= 0 ? tokens.metric(k) : 0 }

    readonly property string themeName: tokens.name
    readonly property bool isLight: tokens.is_light

    // --- colour tokens -----------------------------------------------------
    readonly property color background: root.col("background")
    readonly property color backgroundDark: root.col("dark_background")
    readonly property color backgroundLighter: root.col("lighter_background")
    readonly property color foreground: root.col("foreground")
    readonly property color foregroundDim: root.col("dark_foreground")
    readonly property color foregroundBright: root.col("bright_foreground")
    readonly property color accent: root.col("accent")
    readonly property color selection: root.col("selection")
    readonly property color muted: root.col("muted")
    /// The desktop's own window border: menus, dialogs and other popups wear
    /// it, as Omarchy's do. Inside the window it would draw a box around
    /// everything, so there `line` separates and `outline` frames a control.
    readonly property color border: root.col("border")
    readonly property color line: withAlpha(foreground, 0.14)
    readonly property color outline: withAlpha(foreground, borderAlpha)
    readonly property color danger: root.col("red")
    readonly property color ok: root.col("green")
    readonly property color warn: root.col("yellow")
    // File families (DESIGN §6.21): code ok, data cyan, documents blue,
    // media magenta, audio orange, archives warn, programs danger.
    readonly property color blue: root.col("blue")
    readonly property color cyan: root.col("cyan")
    readonly property color magenta: root.col("magenta")
    readonly property color orange: root.col("orange")
    readonly property color barBackground: root.col("bar_background")
    readonly property color menuBackground: root.col("menu_background")
    readonly property color selectedBackground: root.col("selected_background")
    readonly property color selectedText: root.col("selected_text")

    // --- metrics -----------------------------------------------------------
    // Ctrl+= / Ctrl+- (Omarchy's zoom keys) scale type, and rows with it.
    property real zoom: 1.0
    // Omarchy's base size is set for JetBrains Mono, whose letters are much
    // wider. One step up gives the proportional face the same line length.
    readonly property real typeScale: fontFamily === "monospace" ? 1 : 7 / 6
    readonly property real fontBase: root.met("font_base") * zoom * typeScale
    // Density from Settings multiplies the theme's own spacing.
    property real density: 1.0
    readonly property real spacingScale: root.met("spacing_scale") * density
    readonly property real selectedAlpha: root.met("selected_background_alpha")
    readonly property real borderAlpha: root.met("normal_border_alpha")
    readonly property real borderWidth: Math.max(1, root.met("border_width"))

    // Derived type scale, in shell.toml's own ratios.
    readonly property real fontCaption: Math.round(fontBase * 0.84)
    readonly property real fontSmall: Math.round(fontBase * 0.92)
    readonly property real fontBody: Math.round(fontBase)
    readonly property real fontSubtitle: Math.round(fontBase * 1.083)
    readonly property real fontTitle: Math.round(fontBase * 1.167)
    readonly property real fontHeading: Math.round(fontBase * 1.333)

    // Derived spacing scale.
    readonly property real spaceXs: Math.round(3 * spacingScale)
    readonly property real spaceSm: Math.round(4 * spacingScale)
    readonly property real spaceMd: Math.round(6 * spacingScale)
    readonly property real spaceLg: Math.round(8 * spacingScale)
    readonly property real spaceXl: Math.round(10 * spacingScale)
    readonly property real spaceXxl: Math.round(14 * spacingScale)
    readonly property real rowHeight: Math.round(26 * spacingScale * (fontBase / 12))
    readonly property real rowPaddingX: Math.round(12 * spacingScale)
    readonly property real controlHeight: Math.round(28 * spacingScale * (fontBase / 12))

    // Names, labels and buttons are set in a proportional face, so Gust reads
    // as an app and not as a terminal. Adwaita Sans comes with every Omarchy.
    readonly property string fontFamily: Qt.fontFamilies().indexOf("Adwaita Sans") >= 0
                                         ? "Adwaita Sans" : "monospace"
    /// The desktop's own fixed-width font: file contents, hashes, and the
    /// Nerd Font icons it carries.
    readonly property string monoFamily: "monospace"

    // Motion. Short enough to feel instant, long enough to read as motion.
    readonly property int animFast: 120

    // Quattro surfaces use sharp borders; radius is a token, not a constant.
    readonly property real radius: 0

    /// How an entry is drawn (`iconKey` role → "shape\tfamily\tlabel\tglyph",
    /// for FileIcon). Reads `icons_rev` so a binding that calls it
    /// re-resolves once the MIME database has loaded.
    function iconLook(k) {
        return tokens.icons_rev >= 0 && k !== "" ? tokens.icon_look(k) : ""
    }

    /// Whether the UI font carries Nerd Font icons (Omarchy ships
    /// JetBrainsMono Nerd Font). Without them, special folders lose their
    /// glyph and emblems fall back to plain characters.
    readonly property bool nerdGlyphs: Qt.fontFamilies().some(f => f.indexOf("Nerd Font") >= 0)

    /// A file name with break points after `_`, `.` and `-`, so a wrapped
    /// label breaks at a word boundary rather than mid-word.
    function wrapName(s) {
        return s.replace(/([_.\-])/g, "$1\u200b")
    }

    function withAlpha(c, a) {
        return Qt.rgba(c.r, c.g, c.b, a)
    }

    function reload() {
        tokens.reload()
    }
}
