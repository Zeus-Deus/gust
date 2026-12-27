import QtQuick
import com.gust.app

// The frame every dialog stands in: a heading with a way out, a line under
// it, and the dialog's own content below (DESIGN §6.32). It draws only
// itself; what is behind it, and the keyboard, are the dialog's.
Rectangle {
    id: root
    property string title: ""
    /// A Glyph name before the title ("" for none).
    property string icon: ""
    property color ink: Tokens.foreground
    /// The line under the heading is lit while its field has the keyboard.
    property bool lit: false
    property bool closable: true
    property string closeKeys: "Esc"
    /// What the close button is called in tests.
    property string closeName: "sheetClose"
    signal dismissed()

    /// Content goes here, under the heading.
    default property alias content: body.data
    /// In the heading instead of the title: a field, or buttons at its end.
    property alias heading: headSlot.data
    readonly property Item closeButton: close
    /// A window too low for the design's own room: large text, or tiled small.
    readonly property real room: parent ? parent.height : 0
    readonly property bool tight: room > 0 && room < Tokens.px(420)
    readonly property real headHeight: tight ? Math.max(Math.round(Tokens.fontTitle * 1.3), Math.min(Tokens.px(70), Math.round(room * 0.17)))
                                             : Tokens.px(70)
    /// `n` pixels of the design between parts, less where there is no room.
    function pad(n) { return tight ? Math.min(Tokens.px(n), Math.round(room * 0.03)) : Tokens.px(n) }
    readonly property real bodyHeight: Math.max(0, height - headHeight - Tokens.borderWidth)
    /// Room beside the content of an ordinary dialog.
    readonly property real gutter: tight ? Math.min(Tokens.px(22), Math.round(width * 0.04)) : Tokens.px(22)

    color: Tokens.background
    border.width: Tokens.borderWidth
    border.color: Tokens.line
    radius: Tokens.radius
    clip: true

    // A click in the frame is not a click behind it.
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: (wheel) => { wheel.accepted = true } }

    Item {
        id: head
        width: parent.width
        height: root.headHeight
        Glyph {
            id: mark
            visible: drawn
            x: Tokens.px(21)
            anchors.verticalCenter: parent.verticalCenter
            name: root.icon
            size: Tokens.px(22)
            color: root.ink
        }
        Text {
            id: titleText
            objectName: "sheetTitle"
            textFormat: Text.PlainText
            x: mark.visible ? mark.x + mark.width + Tokens.px(14) : Tokens.px(21)
            anchors.verticalCenter: parent.verticalCenter
            width: Math.max(0, (root.closable ? close.x : parent.width) - x - Tokens.spaceXl)
            text: root.title
            color: root.ink
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontTitle
            font.weight: Font.DemiBold
            elide: Text.ElideMiddle
        }
        Item {
            id: headSlot
            x: titleText.x
            width: titleText.width
            height: parent.height
        }
        BarButton {
            id: close
            objectName: root.closeName
            visible: root.closable
            anchors.right: parent.right
            anchors.rightMargin: Tokens.px(16)
            anchors.verticalCenter: parent.verticalCenter
            height: Math.min(implicitHeight, root.headHeight - Tokens.borderWidth * 4)
            icon: "close"
            label: qsTr("Close")
            keys: root.closeKeys
            onClicked: root.dismissed()
        }
        Rectangle {
            anchors.bottom: parent.bottom
            x: Tokens.borderWidth
            width: parent.width - x * 2
            height: Tokens.borderWidth * (root.lit ? 2 : 1)
            color: root.lit ? Tokens.accent : Tokens.line
        }
    }
    Item {
        id: body
        y: root.headHeight
        width: parent.width
        height: root.bodyHeight
    }
}
