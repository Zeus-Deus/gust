import QtQuick
import com.gust.app

// The Trash: what was deleted, from where, when — and a way back. Reads the
// freedesktop Trash, so items other file managers deleted are here too.
// Restore never overwrites: if the original path is taken, it says so.
Item {
    id: root
    anchors.fill: parent
    visible: open
    z: 60

    property bool open: false
    property bool loading: false
    property bool restoring: false
    property bool emptying: false
    property bool hideEmptyAction: false
    readonly property alias statusText: statusLine.text
    property string emptyProgress: ""
    property string operationResult: ""
    property var items: []
    property string error: ""
    property int current: 0

    signal restoreRequested(string name)
    signal showFolder(string path)
    signal closed()
    signal emptyRequested()
    signal cancelEmptyRequested()

    function refocus() { keys.forceActiveFocus() }
    function emptyPoint() {
        if (!emptyButton.visible) return null
        const point = emptyButton.mapToItem(null, emptyButton.width / 2, emptyButton.height / 2)
        return [Math.round(point.x), Math.round(point.y)]
    }

    function applyList(json, message) {
        try { root.items = JSON.parse(json) } catch (e) { root.items = [] }
        root.current = Math.max(0, Math.min(root.current, root.items.length - 1))
        root.error = message
        root.loading = false
    }
    function show() {
        root.items = []
        root.error = ""
        root.operationResult = ""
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
            else if (event.key === Qt.Key_Down) { root.current = Math.max(0, Math.min(root.items.length - 1, root.current + 1)); event.accepted = true }
            else if (event.key === Qt.Key_Up) { root.current = Math.max(0, root.current - 1); event.accepted = true }
            else if (event.key === Qt.Key_Tab && emptyButton.enabled) { emptyButton.forceActiveFocus(); event.accepted = true }
            else if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && !root.loading && !root.restoring && !root.emptying && root.items.length > 0) {
                root.restoreRequested(root.items[root.current].token); event.accepted = true
            }
        }
    }

    Sheet {
        id: sheet
        anchors.centerIn: parent
        width: Math.min(parent.width * 0.94, Tokens.px(860))
        height: Math.min(parent.height * 0.9, headHeight + summary.height
                         + Math.max(Tokens.px(260), root.items.length * list.rowSize) + Tokens.borderWidth)
        title: qsTr("Trash")
        closeName: "trashClose"
        onDismissed: root.hide()

        Item {
            id: summary
            width: parent.width
            height: Math.max(Tokens.px(56), head.implicitHeight + Tokens.px(24))
            Column {
                id: head
                x: Tokens.px(21)
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(0, (emptyButton.visible ? emptyButton.x : parent.width) - x - Tokens.spaceXl)
                spacing: Tokens.spaceSm
                Text {
                    id: statusLine
                    textFormat: Text.PlainText
                    width: parent.width
                    visible: text !== ""
                    text: root.emptyProgress !== "" ? root.emptyProgress
                          : root.loading ? qsTr("Loading Trash…")
                          : root.restoring ? qsTr("Restoring…")
                          : root.items.length === 0 && root.error === ""
                            ? (root.operationResult === "" ? qsTr("The Trash is empty") : "")
                          : root.items.length === 1 ? qsTr("1 item") : qsTr("%1 items").arg(root.items.length)
                    color: Tokens.foregroundDim
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                    elide: Text.ElideRight
                }
                Text {
                    textFormat: Text.PlainText
                    visible: root.error !== "" || root.operationResult !== ""
                    width: parent.width
                    text: root.error || root.operationResult
                    color: root.error ? Tokens.danger : Tokens.foreground
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                    wrapMode: Text.Wrap
                }
            }
            PushButton {
                id: emptyButton
                objectName: "trashEmptyButton"
                anchors.right: parent.right
                anchors.rightMargin: Tokens.px(16)
                anchors.verticalCenter: parent.verticalCenter
                visible: !root.hideEmptyAction && (root.items.length > 0 || root.emptying || root.loading)
                enabled: visible && (root.emptying || (!root.loading && !root.restoring))
                available: enabled
                danger: !root.emptying
                icon: root.emptying ? "close" : "trash"
                label: root.emptying ? qsTr("Cancel Empty Trash") : qsTr("Empty Trash…")
                function activate() {
                    if (root.emptying) root.cancelEmptyRequested()
                    else root.emptyRequested()
                }
                onClicked: activate()
                Keys.onReturnPressed: (event) => { if (!event.isAutoRepeat) emptyButton.activate() }
                Keys.onEnterPressed: (event) => { if (!event.isAutoRepeat) emptyButton.activate() }
                Keys.onSpacePressed: (event) => { if (!event.isAutoRepeat) emptyButton.activate() }
                Keys.onEscapePressed: root.hide()
                Keys.onTabPressed: root.refocus()
                Keys.onBacktabPressed: root.refocus()
            }
        }

        ListView {
            id: list
            readonly property real rowSize: Tokens.px(63)
            WheelScroll { view: list }
            objectName: "trashList"
            x: Tokens.borderWidth
            y: summary.height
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
                look: modelData.look || "f:" + modelData.shown.toLowerCase()
                title: modelData.shown
                detail: qsTr("from %1 · %2").arg(modelData.from).arg(modelData.when)
                readonly property bool free: !root.loading && !root.restoring && !root.emptying
                onChosen: root.current = index
                BarButton {
                    showLabel: true
                    icon: "undo"
                    iconSize: Tokens.px(16)
                    label: qsTr("Restore")
                    keys: "Enter"
                    available: row.free
                    onClicked: { root.current = row.index; root.restoreRequested(row.modelData.token) }
                    Accessible.name: label + " " + row.modelData.shown
                }
                BarButton {
                    showLabel: list.width > Tokens.px(640)
                    icon: "open"
                    iconSize: Tokens.px(15)
                    label: qsTr("Show folder")
                    available: row.free && !!row.modelData.folder
                    onClicked: { root.current = row.index; root.showFolder(row.modelData.folder) }
                    Accessible.name: label + " " + row.modelData.shown
                }
            }
        }
        ScrollIndicator { target: list }
        Column {
            visible: root.items.length === 0 && !root.loading && root.error === ""
            anchors.centerIn: list
            spacing: Tokens.px(14)
            Glyph { anchors.horizontalCenter: parent.horizontalCenter; name: "trash"; size: Tokens.px(42); color: Tokens.foregroundDim }
            Text {
                textFormat: Text.PlainText
                text: qsTr("Trash is empty")
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontTitle
                font.weight: Font.DemiBold
            }
        }
    }

    Accessible.role: Accessible.Dialog
    Accessible.name: qsTr("Trash")
}
