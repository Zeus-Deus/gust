import QtQuick
import com.gust.app

// The name over a section of tiles, with how many it holds (DESIGN §6.29).
// Over files shown as lines it also names their columns, which sort.
Item {
    id: heading
    /// A section of TileLayout.
    required property var section
    /// Folders and files in one order.
    property bool mixed: false
    /// False where only the first of them are shown.
    property bool counted: true
    readonly property bool divided: section.divided === true
    readonly property string words: section.kind === "folder" ? qsTr("Folders")
                                  : section.kind === "photo" ? qsTr("Images")
                                  : mixed ? qsTr("Items") : qsTr("Files")
    property real size: Tokens.fontTitle
    /// The words' share of the heading: the rest is the room under them.
    property real under: Tokens.px(8)
    /// The line the words stand on.
    readonly property real band: Tokens.px(45)

    Rectangle {
        visible: heading.divided
        width: parent.width
        height: Tokens.borderWidth
        color: Tokens.line
    }
    Row {
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.bottomMargin: heading.under
        height: heading.band
        spacing: Tokens.px(12)
        Text {
            objectName: "gridHeading"
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: heading.words
            color: Tokens.foreground
            font.family: Tokens.fontFamily
            font.pixelSize: heading.size
            font.weight: Font.DemiBold
            font.letterSpacing: -0.35
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            visible: heading.counted
            textFormat: Text.PlainText
            text: heading.section.to - heading.section.from
            color: Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
            font.weight: Font.Medium
        }
    }
    Accessible.role: Accessible.Heading
    Accessible.name: heading.words + (heading.counted ? " " + (heading.section.to - heading.section.from) : "")
}
