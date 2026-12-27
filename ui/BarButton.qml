import QtQuick
import com.gust.app

// A toolbar button: one icon, a name for screen readers, and that same name
// (with its key) shown beside the pointer after a short rest on it, so an
// icon never has to be guessed at.
Rectangle {
    id: root
    /// A Glyph name.
    property string icon: ""
    property real iconSize: Tokens.iconSize
    /// What the button does, in words: its accessible name and its tip.
    property string label: ""
    property bool showLabel: false
    /// Shorter words for the button itself, when its name says more.
    property string caption: label
    /// The key that does the same, shown in the tip ("" for none).
    property string keys: ""
    /// Chosen state (an open menu, a switch that is on).
    property bool active: false
    /// Mark the chosen state as a switch: a line under it, and a warm icon.
    property bool underlined: false
    property bool available: true
    property color ink: root.showLabel ? Tokens.foreground : Tokens.foregroundDim
    signal clicked()

    readonly property real edge: Tokens.px(10)
    implicitWidth: showLabel ? edge * 2 + glyph.width + Tokens.px(8) + (words.item ? words.item.implicitWidth : 0)
                             : Tokens.controlHeight
    width: implicitWidth
    implicitHeight: Tokens.controlHeight
    height: implicitHeight
    radius: Tokens.radius
    color: root.active ? Tokens.pick : hover.hovered && root.available ? Tokens.hover : "transparent"
    opacity: root.available ? press.pressed ? 0.77 : 1 : 0.33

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

    Rectangle {
        visible: root.active && root.underlined
        anchors.bottom: parent.bottom
        width: parent.width
        height: Tokens.borderWidth * 2
        color: Tokens.accent
    }

    Glyph {
        id: glyph
        x: root.showLabel ? root.edge : Math.round((parent.width - width) / 2)
        anchors.verticalCenter: parent.verticalCenter
        name: root.icon
        size: root.iconSize
        color: root.active && root.underlined ? Tokens.hot
             : root.active || hover.hovered && root.available ? Tokens.foreground : root.ink
    }

    // The toolbar uses this width to decide which actions fit. It must
    // stay stable even while the parent row is hidden.
    Loader {
        id: words
        active: root.showLabel
        x: glyph.x + glyph.width + Tokens.px(8)
        anchors.verticalCenter: parent.verticalCenter
        sourceComponent: Text {
            textFormat: Text.PlainText
            text: root.caption
            color: root.active ? Tokens.foreground : root.ink
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
            font.weight: Font.Medium
        }
    }

    MouseArea {
        id: press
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
            height: tipText.implicitHeight + Tokens.spaceMd * 2
            color: Tokens.background
            border.width: Tokens.borderWidth
            border.color: Tokens.line
            radius: Tokens.radius
            Text {
                id: tipText
                objectName: "buttonTipText"
                textFormat: Text.PlainText
                anchors.centerIn: parent
                text: root.keys !== "" ? root.label + "  " + root.keys : root.label
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontCaption
            }
        }
    }

    Accessible.role: Accessible.Button
    Accessible.name: root.label
    Accessible.description: root.keys
    Accessible.onPressAction: if (root.available) root.clicked()
}
