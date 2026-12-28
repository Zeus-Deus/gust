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
    readonly property color foreground: root.col("foreground")
    /// Text beside the main text: counts, dates, a place you are not in.
    /// Mixed, not the theme's own dark_foreground, which several themes set
    /// too dark to read at this size.
    readonly property color foregroundDim: mix(foreground, isLight ? 0.96 : 0.82, background)
    readonly property color foregroundBright: root.col("bright_foreground")
    readonly property color accent: root.col("accent")
    readonly property color selection: root.col("selection")
    readonly property color muted: root.col("muted")
    /// The desktop's own window border: menus, dialogs and other popups wear
    /// it, as Omarchy's do. Inside the window it would draw a box around
    /// everything, so there `line` separates and `outline` frames a control.
    readonly property color border: root.col("border")
    readonly property color line: mix(foreground, 0.13, background)
    /// Under the pointer, and the fill of a field.
    readonly property color hover: mix(foreground, isLight ? 0.05 : 0.07, background)
    /// What is chosen, and the place you are in.
    readonly property color pick: mix(accent, isLight ? 0.09 : 0.11, background)
    /// The accent for thin marks, kept clear of the background.
    readonly property color hot: mix(accent, isLight ? 0.3 : 0.75, foreground)
    /// The side that shows, beside the side that lists.
    readonly property color aside: mix(backgroundDark, 0.72, background)
    /// Over the window, behind a dialog.
    readonly property color scrim: withAlpha(root.col("darker_background") || backgroundDark, 0.7)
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

    // --- metrics -----------------------------------------------------------
    // Ctrl+= / Ctrl+- (Omarchy's zoom keys) scale type, and rows with it.
    property real zoom: 1.0
    /// Set by the window: the height of the screen it is on, in the pixels
    /// the desktop's own scale leaves. 0 until that is known.
    property real screenHeight: 0
    readonly property bool smallScreen: screenHeight > 0 && screenHeight < 1000
    // Omarchy's base size is set for JetBrains Mono, whose letters are much
    // wider: the proportional face reads the same a step or two up. A laptop's
    // screen gets the smaller step, for it has less room and is read closer.
    readonly property real typeScale: fontFamily === "monospace" ? 1 : (smallScreen ? 13 : 14) / 12
    readonly property real fontBase: root.met("font_base") * zoom * typeScale
    // Density from Settings multiplies the theme's own spacing.
    property real density: 1.0
    readonly property real spacingScale: root.met("spacing_scale") * density
    readonly property real borderAlpha: root.met("normal_border_alpha")
    readonly property real borderWidth: Math.max(1, root.met("border_width"))

    // The design (DESIGN §6.32) is drawn at 15 px text. One of its pixels
    // here follows the theme's text size and spacing, and Settings.
    readonly property real unit: fontBase / 15 * spacing
    /// Set by the window: its size. In one too small for the text and spacing
    /// asked for, what is around the text gives way, and the text stays.
    property size windowSize: Qt.size(0, 0)
    readonly property real spacing: windowSize.width <= 0 ? spacingScale
        : Math.min(spacingScale, Math.max(0.55, Math.min(windowSize.width / 420, windowSize.height / 260) * 15 / fontBase))
    /// `n` pixels of the design.
    function px(n) { return Math.round(n * unit) }

    // Type scale.
    readonly property real fontTiny: Math.round(fontBase * 12 / 15)
    readonly property real fontCaption: Math.round(fontBase * 13 / 15)
    readonly property real fontSmall: Math.round(fontBase * 14 / 15)
    readonly property real fontBody: Math.round(fontBase)
    readonly property real fontSubtitle: Math.round(fontBase * 16 / 15)
    readonly property real fontTitle: Math.round(fontBase * 18 / 15)
    readonly property real fontHeading: Math.round(fontBase * 20 / 15)
    readonly property real fontDisplay: Math.round(fontBase * 27 / 15)

    // Spacing scale.
    readonly property real spaceXs: Math.round(3 * spacing)
    readonly property real spaceSm: Math.round(4 * spacing)
    readonly property real spaceMd: Math.round(6 * spacing)
    readonly property real spaceLg: Math.round(9 * spacing)
    readonly property real spaceXl: Math.round(12 * spacing)
    readonly property real spaceXxl: Math.round(22 * spacing)
    readonly property real rowPaddingX: Math.round(14 * spacing)

    /// Set by the window: too low for the design's own heights.
    property bool lowWindow: false
    readonly property real controlHeight: px(37)
    readonly property real rowHeight: px(38)
    readonly property real headerHeight: px(lowWindow ? 59 : 74)
    readonly property real placeHeight: px(lowWindow ? 34 : 39)
    readonly property real listRowHeight: px(lowWindow ? 44 : 53)
    readonly property real nameRowHeight: px(lowWindow ? 38 : 42)
    readonly property real iconSize: px(19)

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

    /// A file name with break points after `_` and `-` and before its
    /// extension, so a wrapped label breaks between words, not inside one.
    function wrapName(s) {
        return s.replace(/([_\-])/g, "$1\u200b").replace(/\.(?=[^.]+$)/, "\u200b.")
    }

    function withAlpha(c, a) {
        return Qt.rgba(c.r, c.g, c.b, a)
    }
    /// `a` of colour `c` over `under`, opaque.
    function mix(c, a, under) {
        return Qt.rgba(c.r * a + under.r * (1 - a), c.g * a + under.g * (1 - a),
                       c.b * a + under.b * (1 - a), 1)
    }

    function reload() {
        tokens.reload()
    }
}
