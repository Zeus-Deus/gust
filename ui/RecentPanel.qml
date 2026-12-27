import QtQuick
import com.gust.app

// Recent files: the desktop's own list (recently-used.xbel), which every GTK
// app and the file dialogs write. Open a file again, or show it in its folder.
Item {
    id: root
    anchors.fill: parent
    visible: open
    z: 60

    property bool open: false
    property var items: []
    property string error: ""
    property int current: 0

    signal openRequested(string path)
    signal revealRequested(string path)
    signal closed()

    function show(json) {
        try { root.items = JSON.parse(json) } catch (e) { root.items = [] }
        root.error = ""
        root.current = 0
        root.open = true
        Qt.callLater(() => keys.forceActiveFocus())
    }
    function hide() { root.open = false; root.closed() }

    Rectangle {
        anchors.fill: parent
        color: Tokens.scrim
        MouseArea { anchors.fill: parent; onClicked: root.hide() }
    }

    Item {
        id: keys
        focus: root.open
        Keys.onPressed: (event) => {
            if (event.key === Qt.Key_Escape) { root.hide(); event.accepted = true }
            else if (event.key === Qt.Key_Down) { root.current = Math.min(root.items.length - 1, root.current + 1); event.accepted = true }
            else if (event.key === Qt.Key_Up) { root.current = Math.max(0, root.current - 1); event.accepted = true }
            else if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && root.items.length > 0) {
                root.openRequested(root.items[root.current].path); event.accepted = true
            }
        }
    }

    Sheet {
        anchors.centerIn: parent
        width: Math.min(parent.width * 0.94, Tokens.px(860))
        height: Math.min(parent.height * 0.9, headHeight + head.height
                         + Math.max(Tokens.px(260), root.items.length * list.rowSize) + Tokens.borderWidth)
        title: qsTr("Recent files")
        closeName: "recentClose"
        onDismissed: root.hide()

        Text {
            id: head
            textFormat: Text.PlainText
            x: Tokens.px(20)
            width: parent.width - x * 2
            height: Math.max(Tokens.px(45), implicitHeight)
            topPadding: root.error !== "" ? Tokens.px(8) : 0
            verticalAlignment: Text.AlignVCenter
            text: root.error !== "" ? root.error
                  : root.items.length === 0 ? "" : root.items.length === 1 ? qsTr("1 item") : qsTr("%1 items").arg(root.items.length)
            color: root.error !== "" ? Tokens.danger : Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
            wrapMode: Text.Wrap
        }

        ListView {
            id: list
            readonly property real rowSize: Tokens.px(63)
            WheelScroll { view: list }
            objectName: "recentList"
            x: Tokens.borderWidth
            y: head.height
            width: parent.width - x * 2
            height: Math.max(0, parent.height - y)
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: root.items
            currentIndex: root.current
            highlightMoveDuration: 0
            delegate: SheetRow {
                id: row
                required property var modelData
                required property int index
                width: list.width
                height: list.rowSize
                current: index === root.current
                faded: !modelData.exists
                look: "f:" + modelData.name.toLowerCase()
                title: modelData.name
                detail: (modelData.exists ? "" : qsTr("gone · ")) + qsTr("%1 · %2").arg(modelData.folder).arg(modelData.when)
                onChosen: root.current = index
                onActivated: if (modelData.exists) root.openRequested(modelData.path)
                BarButton {
                    visible: row.modelData.exists
                    showLabel: list.width > Tokens.px(460)
                    icon: "open"
                    iconSize: Tokens.px(15)
                    label: qsTr("Show in folder")
                    onClicked: { root.current = row.index; root.revealRequested(row.modelData.path) }
                    Accessible.name: label + " " + row.modelData.name
                }
            }
        }
        ScrollIndicator { target: list }
        Column {
            visible: root.items.length === 0
            anchors.centerIn: list
            spacing: Tokens.px(14)
            Glyph { anchors.horizontalCenter: parent.horizontalCenter; name: "recent"; size: Tokens.px(42); color: Tokens.foregroundDim }
            Text {
                textFormat: Text.PlainText
                text: qsTr("No recent files yet")
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontTitle
                font.weight: Font.DemiBold
            }
        }
    }

    Accessible.role: Accessible.Dialog
    Accessible.name: qsTr("Recent files")
}
