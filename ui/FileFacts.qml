import QtQuick
import com.gust.app

// Kind, size and date at the end of a file's line. Narrow lists drop the
// date, then the kind (DESIGN §6.32), and FileColumns names what is left.
Loader {
    id: root
    /// Width of the whole line: decides which columns there is room for.
    property real whole: 0
    /// [kind, size, modified]
    property var values: ["", "", ""]
    property color ink: Tokens.foregroundDim

    /// The widths of the three columns; 0 for one that is left out.
    function widths(whole) {
        if (whole > Tokens.px(980)) return [Tokens.px(132), Tokens.px(117), Tokens.px(106)]
        if (whole > Tokens.px(700)) return [Tokens.px(118), Tokens.px(88), Tokens.px(96)]
        if (whole > Tokens.px(590)) return [Tokens.px(125), Tokens.px(100), 0]
        return whole > Tokens.px(300) ? [0, Tokens.px(84), 0] : [0, 0, 0]
    }
    readonly property var room: { return root.widths(root.whole) }
    width: room[0] + room[1] + room[2]
    sourceComponent: Row {
        Repeater {
            model: 3
            delegate: Text {
                required property int index
                objectName: ["kindCell", "sizeCell", "modCell"][index]
                textFormat: Text.PlainText
                width: root.room[index]
                visible: width > 0
                height: root.height
                verticalAlignment: Text.AlignVCenter
                rightPadding: Tokens.px(10)
                elide: Text.ElideRight
                text: root.values[index]
                color: root.ink
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
            }
        }
    }
}
