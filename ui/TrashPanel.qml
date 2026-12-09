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
        color: Tokens.withAlpha(Tokens.background, 0.82)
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

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(parent.width - Tokens.spaceXl * 4, Math.round(Tokens.rowHeight * 30))
        height: Math.min(parent.height - Tokens.spaceXl * 4, Math.round(Tokens.rowHeight * 22))
        color: Tokens.backgroundDark
        border.width: Math.max(1, Tokens.borderWidth)
        border.color: Tokens.withAlpha(Tokens.border, Tokens.borderAlpha)
        MouseArea { anchors.fill: parent }

        // A visible way out: Escape and a click outside were the only ones.
        BarButton {
            objectName: "trashClose"
            anchors.top: parent.top
            anchors.right: parent.right
            anchors.margins: Tokens.spaceSm
            z: 1
            icon: "close"
            label: qsTr("Close")
            keys: "Esc"
            onClicked: root.hide()
        }

        Column {
            id: head
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Tokens.spaceXl
            spacing: Tokens.spaceSm
            Text {
                textFormat: Text.PlainText
                text: qsTr("Trash")
                color: Tokens.foregroundBright
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSubtitle
            }
            Text {
                id: statusLine
                textFormat: Text.PlainText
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

        ListView {
            id: list
            WheelScroll { view: list }
            objectName: "trashList"
            anchors.top: head.bottom
            anchors.topMargin: Tokens.spaceLg
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: foot.top
            anchors.margins: Tokens.spaceSm
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: root.items
            currentIndex: root.current
            delegate: Rectangle {
                id: row
                required property var modelData
                required property int index
                width: list.width
                height: Tokens.rowHeight * 1.7
                color: index === root.current
                       ? Tokens.withAlpha(Tokens.selectedBackground, Math.max(Tokens.selectedAlpha, 0.14))
                       : rowMouse.containsMouse ? Tokens.withAlpha(Tokens.foreground, 0.05) : "transparent"
                MouseArea {
                    id: rowMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: root.current = row.index
                }
                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: Tokens.rowPaddingX
                    anchors.right: buttons.left
                    anchors.rightMargin: Tokens.spaceLg
                    anchors.verticalCenter: parent.verticalCenter
                    Text {
                        textFormat: Text.PlainText
                        width: parent.width
                        text: row.modelData.shown
                        color: Tokens.foreground
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontBody
                        elide: Text.ElideMiddle
                    }
                    Text {
                        textFormat: Text.PlainText
                        width: parent.width
                        text: qsTr("from %1 · %2").arg(row.modelData.from).arg(row.modelData.when)
                        color: Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontCaption
                        elide: Text.ElideLeft
                    }
                }
                Row {
                    id: buttons
                    anchors.right: parent.right
                    anchors.rightMargin: Tokens.spaceLg
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Tokens.spaceSm
                    Repeater {
                        model: [["restore", qsTr("Restore")], ["show", qsTr("Show folder")]]
                        delegate: Rectangle {
                            required property var modelData
                            width: bl.implicitWidth + Tokens.spaceLg * 2
                            height: Tokens.controlHeight - Tokens.spaceSm
                            color: bm.containsMouse ? Tokens.withAlpha(Tokens.accent, 0.25) : "transparent"
                            border.color: modelData[0] === "restore" ? Tokens.accent : Tokens.withAlpha(Tokens.border, Tokens.borderAlpha)
                            border.width: Tokens.borderWidth
                            Text {
                                textFormat: Text.PlainText
                                id: bl
                                anchors.centerIn: parent
                                text: modelData[1]
                                color: Tokens.foreground
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontSmall
                            }
                            MouseArea {
                                id: bm
                                anchors.fill: parent
                                hoverEnabled: true
                                enabled: !root.loading && !root.restoring && !root.emptying && (modelData[0] === "restore" || !!row.modelData.folder)
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.current = row.index
                                    if (modelData[0] === "restore") root.restoreRequested(row.modelData.token)
                                    else root.showFolder(row.modelData.folder)
                                }
                            }
                            Accessible.role: Accessible.Button
                            Accessible.name: modelData[1] + " " + row.modelData.shown
                        }
                    }
                }
            }
        }

        Item {
            id: foot
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: Tokens.spaceXl
            height: Tokens.controlHeight
            Text {
                textFormat: Text.PlainText
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                text: qsTr("Enter restore · Esc close")
                color: Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontCaption
            }
            Rectangle {
                id: emptyButton
                objectName: "trashEmptyButton"
                anchors.left: parent.left
                height: parent.height
                width: emptyLabel.implicitWidth + Tokens.spaceLg * 2
                visible: !root.hideEmptyAction
                enabled: visible && (root.emptying || (!root.loading && !root.restoring))
                border.width: Tokens.borderWidth
                border.color: activeFocus || emptyMouse.containsMouse ? Tokens.accent : Tokens.border
                radius: Tokens.radius
                color: Tokens.menuBackground
                function activate() {
                    if (root.emptying) root.cancelEmptyRequested()
                    else root.emptyRequested()
                }
                Text {
                    id: emptyLabel
                    textFormat: Text.PlainText
                    anchors.centerIn: parent
                    text: root.emptying ? qsTr("Cancel Empty Trash") : qsTr("Empty Trash…")
                    color: !emptyButton.enabled ? Tokens.foregroundDim
                           : root.emptying ? Tokens.foreground : Tokens.danger
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                }
                MouseArea {
                    id: emptyMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: emptyButton.activate()
                }
                Keys.onReturnPressed: (event) => { if (!event.isAutoRepeat) emptyButton.activate() }
                Keys.onEnterPressed: (event) => { if (!event.isAutoRepeat) emptyButton.activate() }
                Keys.onSpacePressed: (event) => { if (!event.isAutoRepeat) emptyButton.activate() }
                Keys.onEscapePressed: root.hide()
                Keys.onTabPressed: root.refocus()
                Keys.onBacktabPressed: root.refocus()
                Accessible.role: Accessible.Button
                Accessible.name: emptyLabel.text
                Accessible.onPressAction: if (enabled) emptyButton.activate()
            }
        }
    }

    Accessible.role: Accessible.Dialog
    Accessible.name: qsTr("Trash")
}
