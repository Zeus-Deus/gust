import QtQuick
import com.gust.app

// The seven colours a file can be tagged with, to click on and off.
Row {
    id: root
    /// The colours it has: "red,blue".
    property string keys: ""
    /// Which one the keyboard is on, or -1.
    property int current: -1
    /// 1 to 7, as the Alt keys count them.
    signal toggled(int number)

    readonly property var names: ["red", "orange", "yellow", "green", "blue", "purple", "gray"]
    readonly property var words: [qsTr("Red"), qsTr("Orange"), qsTr("Yellow"), qsTr("Green"), qsTr("Blue"), qsTr("Purple"), qsTr("Gray")]
    readonly property var has: { return root.keys === "" ? [] : root.keys.split(",") }
    spacing: Tokens.px(6)
    /// Centre of every colour in window coordinates, by its word (qa).
    function points() {
        const out = {}
        for (let i = 0; i < names.length; i++) {
            const p = swatches.itemAt(i).mapToItem(null, Tokens.px(12), Tokens.px(12))
            out[words[i]] = [Math.round(p.x), Math.round(p.y)]
        }
        return out
    }

    Repeater {
        id: swatches
        model: root.names
        delegate: Item {
            id: swatch
            required property int index
            required property string modelData
            readonly property bool on: root.has.indexOf(modelData) >= 0
            objectName: "tag-" + modelData
            width: Tokens.px(24)
            height: Tokens.px(24)
            Rectangle {
                anchors.fill: parent
                radius: Tokens.radius
                color: tagMouse.containsMouse || root.current === swatch.index ? Tokens.hover : "transparent"
            }
            Rectangle {
                anchors.centerIn: parent
                visible: swatch.on
                width: Tokens.px(22)
                height: width
                radius: width / 2
                color: "transparent"
                border.width: Tokens.borderWidth * 2
                border.color: Tokens.foreground
            }
            Rectangle {
                anchors.centerIn: parent
                width: Tokens.px(14)
                height: width
                radius: width / 2
                color: swatch.modelData === "red" ? Tokens.danger : swatch.modelData === "orange" ? Tokens.orange
                     : swatch.modelData === "yellow" ? Tokens.warn : swatch.modelData === "green" ? Tokens.ok
                     : swatch.modelData === "blue" ? Tokens.blue : swatch.modelData === "purple" ? Tokens.magenta
                     : Tokens.muted
            }
            MouseArea {
                id: tagMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: root.toggled(swatch.index + 1)
            }
            Accessible.role: Accessible.CheckBox
            Accessible.name: qsTr("%1 tag").arg(root.words[index])
            Accessible.checked: on
            Accessible.onPressAction: root.toggled(index + 1)
        }
    }
}
