import QtQuick
import com.gust.app

// A toolbar button: one icon, a name for screen readers, and that same name
// (with its key) shown beside the pointer after a short rest on it, so an
// icon never has to be guessed at.
Rectangle {
    id: root
    /// A Glyph name.
    property string icon: ""
    /// What the button does, in words: its accessible name and its tip.
    property string label: ""
    property bool showLabel: false
    /// The key that does the same, shown in the tip ("" for none).
    property string keys: ""
    /// Chosen state (the current view, an open search).
    property bool active: false
    property bool available: true
    signal clicked()

    width: Tokens.controlHeight + (showLabel ? caption.implicitWidth + Tokens.spaceLg : 0)
    height: Tokens.controlHeight
    radius: Tokens.radius
    color: root.active ? Tokens.withAlpha(Tokens.accent, 0.22)
         : hover.hovered && root.available ? Tokens.withAlpha(Tokens.foreground, 0.1)
         : "transparent"
    border.width: root.active ? Math.max(1, Tokens.borderWidth) : 0
    border.color: Tokens.accent

    function dismissTip() {
        tipDelay.stop()
        tip.active = false
    }
    // The tip lives outside the toolbar, so hiding its owner must also
    // dismiss it when a resize moves the action into the More menu.
    onVisibleChanged: if (!visible) dismissTip()
    HoverHandler {
        id: hover
        onHoveredChanged: {
            if (hovered && root.label !== "") tipDelay.restart()
            else root.dismissTip()
        }
    }

    Glyph {
        id: glyph
        width: root.showLabel ? Tokens.controlHeight : parent.width
        anchors.verticalCenter: parent.verticalCenter
        name: root.icon
        color: !root.available ? Tokens.withAlpha(Tokens.foreground, 0.3)
             : root.active ? Tokens.foregroundBright : Tokens.foreground
    }

    // The toolbar uses this width to decide which actions fit. It must
    // stay stable even while the parent row is hidden.
    Loader {
        id: caption
        active: root.showLabel
        anchors.left: glyph.right
        anchors.verticalCenter: parent.verticalCenter
        sourceComponent: Text {
            textFormat: Text.PlainText
            text: root.label
            color: glyph.color
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
        }
    }

    MouseArea {
        anchors.fill: parent
        cursorShape: root.available ? Qt.PointingHandCursor : Qt.ArrowCursor
        onPressed: root.dismissTip()
        onClicked: if (root.available) root.clicked()
    }

    Timer {
        id: tipDelay
        interval: 600
        onTriggered: if (root.visible && hover.hovered) tip.active = true
    }

    // Drawn in the window, not in the toolbar: the file area is painted
    // after the toolbar and would cover a tip that hangs below it.
    Loader {
        id: tip
        active: false
        visible: active
        parent: root.Window.contentItem
        z: 200

        // Under the button, pulled in from the window's edge.
        onLoaded: {
            if (!parent) return
            const p = root.mapToItem(parent, root.width / 2, root.height)
            x = Math.max(Tokens.spaceSm,
                         Math.min(Math.round(p.x - width / 2), parent.width - width - Tokens.spaceSm))
            y = Math.round(p.y + Tokens.spaceSm)
        }

        sourceComponent: Rectangle {
            width: tipText.implicitWidth + Tokens.spaceLg * 2
            height: tipText.implicitHeight + Tokens.spaceSm * 2
            color: Tokens.menuBackground
            border.width: Math.max(1, Tokens.borderWidth)
            border.color: Tokens.withAlpha(Tokens.border, Tokens.borderAlpha)
            radius: Tokens.radius
            Text {
                id: tipText
                objectName: "buttonTipText"
                textFormat: Text.PlainText
                anchors.centerIn: parent
                text: root.keys !== "" ? root.label + "  " + root.keys : root.label
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
            }
        }
    }

    Accessible.role: Accessible.Button
    Accessible.name: root.label
    Accessible.description: root.keys
    Accessible.onPressAction: if (root.available) root.clicked()
}
