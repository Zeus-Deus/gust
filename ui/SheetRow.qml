import QtQuick
import com.gust.app

// One entry in a dialog's list: its icon, its name over a quieter line, and
// what can be done with it at the end. As search shows its results.
Rectangle {
    id: root
    property bool current: false
    property bool faded: false
    /// How an entry looks (Tokens.iconLook's key), or a Glyph name instead.
    property string look: ""
    property string icon: ""
    property string title: ""
    property string detail: ""
    property color detailInk: root.current ? Tokens.foreground : Tokens.foregroundDim
    /// Buttons at the end of the row.
    default property alias actions: tools.data
    readonly property Item tools: tools
    signal chosen()
    signal activated()

    color: current ? Tokens.pick : rowMouse.containsMouse ? Tokens.hover : "transparent"
    Rectangle {
        visible: root.current
        width: Tokens.borderWidth * 3
        height: parent.height
        color: Tokens.accent
    }
    MouseArea {
        id: rowMouse
        anchors.fill: parent
        hoverEnabled: true
        onClicked: root.chosen()
        onDoubleClicked: root.activated()
    }
    Item {
        id: art
        x: Tokens.px(19)
        width: Tokens.px(44)
        height: parent.height
        opacity: root.faded ? 0.5 : 1
        FileIcon {
            anchors.centerIn: parent
            visible: root.look !== ""
            size: Tokens.px(36)
            look: Tokens.iconLook(root.look)
            open: root.current
        }
        Glyph {
            anchors.centerIn: parent
            name: root.look === "" ? root.icon : ""
            size: Tokens.px(21)
            color: root.current ? Tokens.foreground : Tokens.foregroundDim
        }
    }
    Column {
        x: art.x + art.width + Tokens.px(14)
        width: Math.max(0, tools.x - x - Tokens.spaceXl)
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.px(3)
        Text {
            textFormat: Text.PlainText
            width: parent.width
            text: root.title
            color: root.faded ? Tokens.foregroundDim : Tokens.foreground
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontBody
            font.weight: Font.Medium
            elide: Text.ElideMiddle
        }
        Text {
            textFormat: Text.PlainText
            width: parent.width
            visible: text !== ""
            text: root.detail
            color: root.detailInk
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontCaption
            elide: Text.ElideMiddle
        }
    }
    Row {
        id: tools
        anchors.right: parent.right
        anchors.rightMargin: Tokens.px(12)
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.px(4)
    }
    Accessible.role: Accessible.ListItem
    Accessible.name: root.title + (root.detail !== "" ? ", " + root.detail : "")
    Accessible.selected: root.current
}
