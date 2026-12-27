import QtQuick
import com.gust.app

// One line icon, by name, from the font Gust carries (ui/icons).
Text {
    id: root
    /// A name in ui/icons/icons.json.
    property string name: ""
    property real size: Tokens.iconSize
    readonly property bool drawn: text !== ""

    textFormat: Text.PlainText
    text: Icons.character(name)
    color: Tokens.foreground
    font.family: Icons.family
    font.pixelSize: Math.max(1, Math.round(size))
    horizontalAlignment: Text.AlignHCenter
    verticalAlignment: Text.AlignVCenter
}
