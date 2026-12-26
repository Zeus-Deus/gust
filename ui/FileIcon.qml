import QtQuick
import QtQuick.Shapes
import com.gust.app

// One entry's icon, drawn rather than loaded (DESIGN §6.21): a solid folder
// with a sheet of paper in it, or a page with a folded corner and its kind's
// symbol. Theme colours only, so a theme switch restyles every icon with the
// rest of the window.
//
// `look` is `Tokens.iconLook(iconKey)`: shape, family, label, glyph.
Item {
    id: root
    property string look: ""
    /// Height of the box the icon fits in; the width is the same.
    property real size: 32
    /// Pointed at or chosen: a folder's paper rises a little out of it.
    property bool open: false
    width: size
    height: size

    readonly property bool softwareRenderer: GraphicsInfo.api === GraphicsInfo.Software

    readonly property var parts: { return root.look.split("\t") }
    readonly property string shape: parts[0] || "page"
    readonly property string family: parts.length > 1 ? parts[1] : ""
    readonly property string label: parts.length > 2 ? parts[2] : ""
    readonly property string glyph: parts.length > 3 ? parts[3] : ""
    readonly property bool isFolder: shape === "folder"
    /// Small icons (Rows, Columns) drop the paper and the symbol: below this
    /// they turn into smudges.
    readonly property bool detailed: size >= 28
    readonly property bool sheet: ["xls", "xlsx", "ods", "csv", "tsv"].indexOf(label) >= 0

    // A family's colour. One per family, from the theme palette. A broken
    // link is drawn neutral: its red badge carries the error.
    readonly property color hue: {
        if (isFolder) return folderHue
        if (shape === "broken") return Tokens.foregroundDim
        if (shape === "special") return Tokens.foregroundDim
        if (label === "pdf") return Tokens.danger
        if (sheet) return Tokens.cyan
        switch (family) {
        case "code": return Tokens.ok
        case "data": return Tokens.cyan
        case "text": return Tokens.blue
        case "doc": return Tokens.blue
        case "image": return Tokens.magenta
        case "video": return Tokens.magenta
        case "audio": return Tokens.orange
        case "archive": return Tokens.warn
        case "app": return Tokens.danger
        default: return Tokens.foregroundDim
        }
    }
    // The folders everyone has keep a colour of their own, so they are found
    // without reading. Every other folder is the accent, never a colour picked
    // from its name: a folder must not change colour when it is renamed.
    readonly property color folderHue: {
        switch (glyph) {
        case "desktop": return Tokens.blue
        case "documents": return Tokens.warn
        case "downloads": return Tokens.cyan
        case "music": return Tokens.magenta
        case "videos": return Tokens.magenta
        case "templates": return Tokens.blue
        case "public": return Tokens.cyan
        default: return Tokens.accent
        }
    }

    /// `a` of colour `c` over `under`, opaque.
    function mix(c, a, under) {
        return Qt.rgba(c.r * a + under.r * (1 - a), c.g * a + under.g * (1 - a),
                       c.b * a + under.b * (1 - a), 1)
    }
    function luma(c) { return 0.299 * c.r + 0.587 * c.g + 0.114 * c.b }

    // Light themes' pastel accents (pink, peach) wash out on a white page:
    // draw them darker there.
    readonly property color tint: Tokens.isLight ? Qt.darker(hue, 1.45) : hue
    // The body: a folder's front, or a page's sheet.
    readonly property color front: isFolder
        ? (Tokens.isLight ? mix(hue, 0.78, Tokens.background) : hue)
        : mix(hue, Tokens.isLight ? 0.17 : 0.35, Tokens.background)
    // What stands behind it: a folder's back and tab, or a page's corner.
    readonly property color back: !isFolder ? tint
        : Tokens.isLight ? mix(hue, 0.78, Tokens.foreground) : mix(hue, 0.57, Tokens.background)
    readonly property color paper: Tokens.isLight ? mix(hue, 0.25, Tokens.background)
                                                  : mix(hue, 0.29, Tokens.foreground)
    // The symbol on a folder takes whichever theme ink is further from it.
    readonly property color ink: !isFolder ? tint
        : Math.abs(luma(Tokens.background) - luma(front)) >= Math.abs(luma(Tokens.foreground) - luma(front))
          ? Tokens.background : Tokens.foreground

    // Nerd Font glyphs (Omarchy's own icon font).
    readonly property var folderGlyphs: ({
        documents: 0xF09EE, downloads: 0xF01DA, music: 0xF0387,
        pictures: 0xF0976, videos: 0xF0BDC, home: 0xF06A1,
        desktop: 0xF0379, templates: 0xF1517, "public": 0xF000E
    })
    readonly property var pageGlyphs: ({
        code: 0xF0174, data: 0xF01BC, text: 0xF09AA, doc: 0xF09AA,
        image: 0xF0976, video: 0xF0BDC, audio: 0xF0387, archive: 0xF120E,
        app: 0xF08C6, font: 0xF06D6
    })
    readonly property int symbol: {
        if (!detailed || !Tokens.nerdGlyphs) return 0
        if (isFolder) return folderGlyphs[glyph] || 0
        if (shape !== "page" || glyph === "empty") return 0
        if (label === "pdf") return 0xF0226
        return sheet ? 0xF04EB : pageGlyphs[family] || 0
    }

    // 0 at rest, 1 with the paper raised.
    property real lift: open && isFolder && detailed ? 1 : 0
    Behavior on lift { NumberAnimation { duration: Tokens.animFast; easing.type: Easing.OutQuad } }

    // A folder is 50 x 39 units and a page 40 x 50. Bottom-aligned with each
    // other in Grid; centred on the text line in Rows and Columns.
    Item {
        id: art
        readonly property real unitsX: root.isFolder ? 50 : 40
        readonly property real unitsY: root.isFolder ? 39 : 50
        width: root.isFolder ? root.size : Math.round(root.size * 0.8)
        height: root.isFolder ? Math.round(root.size * 0.78) : root.size
        x: Math.round((root.size - width) / 2)
        y: root.isFolder && !root.detailed ? Math.round((root.size - height) / 2) : root.size - height
        readonly property size k: Qt.size(width / unitsX, height / unitsY)

        readonly property var folderBack: [[1.5,2.7],[19.4,2.7],[23.6,6.7],[48.5,6.7],[48.5,39],[1.5,39]]
        readonly property var folderFront: [[0,11.3],[50,11.3],[48,39],[2,39]]
        readonly property var pageBody: [[0,0],[27,0],[40,13],[40,50],[0,50]]
        readonly property var pageCorner: [[27,0],[40,13],[27,13]]

        // Software Shape nodes ignore empty clips; software layers also lose
        // their contents at HiDPI. A Canvas image uses normal item clipping
        // and opacity. Canvas supplies the backing image's DPR; do not scale
        // twice.
        Canvas {
            id: raster
            anchors.fill: parent
            visible: root.softwareRenderer
            renderTarget: Canvas.Image
            // Everything the drawing depends on, so one handler repaints it.
            readonly property var inputs: [root.isFolder, root.detailed, root.front, root.back,
                                           root.paper, root.lift, width, height]
            onInputsChanged: if (visible) requestPaint()
            onVisibleChanged: if (visible) requestPaint()
            onPaint: {
                const ctx = getContext("2d")
                ctx.reset()
                ctx.scale(art.k.width, art.k.height)
                function fill(points, color) {
                    ctx.beginPath()
                    ctx.moveTo(points[0][0], points[0][1])
                    for (let i = 1; i < points.length; ++i) ctx.lineTo(points[i][0], points[i][1])
                    ctx.closePath()
                    ctx.fillStyle = color
                    ctx.fill()
                }
                if (!root.isFolder) {
                    fill(art.pageBody, root.front)
                    fill(art.pageCorner, root.back)
                    return
                }
                fill(art.folderBack, root.back)
                if (root.detailed) {
                    ctx.save()
                    ctx.translate(25, 19 - 2.7 * root.lift)
                    ctx.rotate(-5 * Math.PI / 180)
                    fill([[-18.5,-13],[18.5,-13],[18.5,13],[-18.5,13]], root.paper)
                    ctx.restore()
                }
                fill(art.folderFront, root.front)
            }
        }

        component Fill: ShapePath {
            required property var points
            scale: art.k
            strokeColor: "transparent"
            strokeWidth: -1
            PathPolyline { path: points.concat([points[0]]).map(p => Qt.point(p[0], p[1])) }
        }
        Loader {
            anchors.fill: parent
            active: root.GraphicsInfo.api !== GraphicsInfo.Unknown && !root.softwareRenderer
            sourceComponent: Item {
                Shape {
                    preferredRendererType: Shape.CurveRenderer
                    Fill {
                        points: root.isFolder ? art.folderBack : art.pageBody
                        fillColor: root.isFolder ? root.back : root.front
                    }
                    // Without paper between them, both layers share one node.
                    // With it, the front is drawn again above the paper.
                    Fill {
                        points: root.isFolder ? art.folderFront : art.pageCorner
                        fillColor: !root.isFolder ? root.back : root.detailed ? "transparent" : root.front
                    }
                }
                Loader {
                    active: root.isFolder && root.detailed
                    sourceComponent: Item {
                        Rectangle {
                            width: 37 * art.k.width
                            height: 26 * art.k.height
                            x: 6.5 * art.k.width
                            y: (6 - 2.7 * root.lift) * art.k.height
                            rotation: -5
                            antialiasing: true
                            color: root.paper
                        }
                        Shape {
                            preferredRendererType: Shape.CurveRenderer
                            Fill { points: art.folderFront; fillColor: root.front }
                        }
                    }
                }
            }
        }

        Text {
            textFormat: Text.PlainText
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.round(parent.height * (root.isFolder ? 0.645 : 0.6) - height / 2)
            visible: root.symbol !== 0
            text: visible ? String.fromCodePoint(root.symbol) : ""
            color: root.ink
            font.family: Tokens.monoFamily
            font.pixelSize: Math.max(1, Math.round(root.size * (root.isFolder ? 0.36 : 0.42)))
        }
        // A kind with no symbol of its own says its extension instead.
        Text {
            textFormat: Text.PlainText
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.round(parent.height * 0.62 - height / 2)
            visible: root.detailed && !root.isFolder && root.symbol === 0 && root.label !== ""
            text: visible ? root.label.toUpperCase() : ""
            color: root.tint
            font.family: Tokens.fontFamily
            font.bold: true
            // One size for every label up to four letters (JSON, TOML);
            // only a five-letter one (WOFF2) steps down.
            font.pixelSize: Math.max(1, Math.round(root.size * (root.label.length > 4 ? 0.18 : 0.22)))
        }
    }
}
