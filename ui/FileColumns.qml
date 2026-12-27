import QtQuick
import com.gust.app

// The names of a list's columns, which sort by them. Sits over lines that
// end in FileFacts, and follows the same widths.
Item {
    id: root
    property var model: null
    /// Name the first column too: a heading may already stand there.
    property bool named: true
    property real inset: Tokens.px(14)
    readonly property string field: root.model ? root.model.sort_field || "name" : "name"
    readonly property bool ascending: !root.model || root.model.sort_ascending !== false
    readonly property var room: { return measure.widths(root.width) }
    FileFacts { id: measure; active: false }

    /// Centre of a column's name in window coordinates (qa).
    function point(field) {
        const c = field === "name" ? nameHead : factHeads.itemAt(["kind", "size", "modified"].indexOf(field))
        return c ? c.mapToItem(null, Math.min(c.width / 2, Tokens.px(20)), c.height / 2) : null
    }
    /// The names as drawn, with the sorted one's direction (qa).
    function texts() {
        return ["name", "kind", "size", "modified"].map(f => root.words(f)
            + (root.field === f ? (root.ascending ? " ▲" : " ▼") : ""))
    }
    function words(f) {
        return f === "name" ? qsTr("Name") : f === "kind" ? qsTr("Kind") : f === "size" ? qsTr("Size") : qsTr("Modified")
    }

    component Head: Item {
        id: head
        property string field: ""
        readonly property bool current: root.field === field
        height: root.height
        Row {
            anchors.verticalCenter: parent.verticalCenter
            spacing: Tokens.px(5)
            Text {
                textFormat: Text.PlainText
                text: { return root.words(head.field) }
                color: headMouse.containsMouse ? Tokens.foreground : Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
            }
            // Which way, on the sorted one, unless that is by name upwards.
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                visible: head.current && !(head.field === "name" && root.ascending)
                name: root.ascending ? "up" : "down-arrow"
                size: Tokens.px(12)
                color: Tokens.hot
            }
        }
        MouseArea {
            id: headMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.model.set_sort(head.field)
        }
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("Sort by %1").arg(root.words(field).toLowerCase())
        Accessible.onPressAction: root.model.set_sort(field)
    }
    Head {
        id: nameHead
        field: "name"
        visible: root.named
        x: root.inset
        width: Math.max(0, facts.x - x)
    }
    Row {
        id: facts
        anchors.right: parent.right
        Repeater {
            id: factHeads
            model: ["kind", "size", "modified"]
            delegate: Head {
                required property int index
                required property string modelData
                field: modelData
                width: root.room[index]
                visible: width > 0
            }
        }
    }
}
