import QtQuick
import com.gust.app

// A small square badge for one emblem: read-only, no access, mount point,
// link, broken link (DESIGN §6.21). Square, like every Quattro surface.
Rectangle {
    id: root
    /// `readonly`, `unreadable`, `mount`, `link` or `broken-link`.
    property string kind: ""
    property real size: 16
    /// Grid draws a framed badge over the icon; Rows draws the bare glyph.
    property bool framed: true
    width: size
    height: size
    radius: Tokens.radius
    color: framed ? Tokens.background : "transparent"
    border.width: framed ? Tokens.borderWidth : 0
    border.color: Tokens.line

    readonly property var glyphs: ({
        readonly: "lock", unreadable: "stop", mount: "drive", link: "link", "broken-link": "warning"
    })

    Glyph {
        anchors.centerIn: parent
        name: root.glyphs[root.kind] || ""
        color: root.kind === "readonly" ? Tokens.warn
             : (root.kind === "unreadable" || root.kind === "broken-link") ? Tokens.danger
             : root.kind === "mount" ? Tokens.cyan : Tokens.hot
        // Bare icons fill their box; framed ones leave a margin.
        size: Math.max(1, root.size * (root.framed ? 0.76 : 1))
    }
}
