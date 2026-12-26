import QtQuick
import com.gust.app

// The name over a section of tiles, with how many it holds (DESIGN §6.29).
Item {
    id: heading
    /// A section of TileLayout.
    required property var section
    /// Leading to the section above by a line.
    readonly property bool divided: section.head > 0
    readonly property string words: section.kind === "folder" ? qsTr("Folders")
                                  : section.kind === "photo" ? qsTr("Pictures") : qsTr("Files")
    property real size: Tokens.fontHeading

    Rectangle {
        visible: heading.divided
        width: parent.width
        height: Tokens.borderWidth
        color: Tokens.line
    }
    Row {
        x: Tokens.spaceLg
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.spaceLg
        Text {
            objectName: "gridHeading"
            textFormat: Text.PlainText
            text: heading.words
            color: Tokens.foreground
            font.family: Tokens.fontFamily
            font.pixelSize: heading.size
            font.weight: Font.DemiBold
        }
        Text {
            textFormat: Text.PlainText
            anchors.verticalCenter: parent.verticalCenter
            text: heading.section.to - heading.section.from
            color: Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
        }
    }
    Accessible.role: Accessible.Heading
    Accessible.name: heading.words + " " + (heading.section.to - heading.section.from)
}
