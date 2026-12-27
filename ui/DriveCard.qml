import QtQuick
import com.gust.app

// How full a drive is, at the top of its first folder.
Rectangle {
    id: root
    /// {label, icon, space: {used, text}}
    property var drive: null
    /// In the narrow list of Browse: the words and the bar only.
    property bool brief: false
    readonly property var space: root.drive ? root.drive.space : null
    implicitHeight: Tokens.px(brief ? 48 : 75)
    height: implicitHeight
    color: Tokens.hover
    radius: Tokens.radius

    Glyph {
        id: mark
        visible: !root.brief
        x: Tokens.px(19)
        anchors.verticalCenter: parent.verticalCenter
        name: root.drive ? root.drive.icon : ""
        size: Tokens.px(25)
        color: Tokens.foreground
    }
    Item {
        anchors.verticalCenter: parent.verticalCenter
        x: root.brief ? Tokens.px(12) : mark.x + mark.width + Tokens.px(14)
        width: Math.max(0, parent.width - x - Tokens.px(root.brief ? 12 : 19))
        height: words.height + Tokens.px(10) + bar.height
        Text {
            visible: !root.brief
            textFormat: Text.PlainText
            anchors.left: parent.left
            anchors.right: words.left
            anchors.rightMargin: Tokens.spaceXl
            anchors.verticalCenter: words.verticalCenter
            text: root.drive ? root.drive.label : ""
            color: Tokens.foreground
            elide: Text.ElideRight
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontBody
            font.weight: Font.Bold
        }
        Text {
            id: words
            objectName: "driveSpace"
            textFormat: Text.PlainText
            anchors.right: root.brief ? undefined : parent.right
            text: root.space ? root.space.text : ""
            color: Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: root.brief ? Tokens.fontTiny : Tokens.fontCaption
        }
        SpaceBar {
            id: bar
            anchors.bottom: parent.bottom
            width: parent.width
            height: Tokens.px(5)
            used: root.space ? root.space.used : 0
            ink: Tokens.accent
        }
    }
    Accessible.role: Accessible.StaticText
    Accessible.name: (root.drive ? root.drive.label + ", " : "") + words.text
}
