import QtQuick
import com.gust.app

// Shared by all three views. Bind to the published filter so a pending
// keystroke cannot describe a different set of rows. A populated pane only
// needs the loader, and the message never scrolls with the file delegates.
Loader {
    id: root
    required property var model
    signal requested(string action)
    active: visible && !!model
    clip: true

    function actionPoint() {
        if (!item || !item.button.visible) return null
        const b = item.button
        const p = b.mapToItem(null, b.width / 2, b.height / 2)
        return [Math.round(p.x), Math.round(p.y)]
    }

    sourceComponent: Item {
        id: state
        property alias button: actionButton
        readonly property string kind: {
            const m = root.model
            if (!m || m.settled === false) return "loading"
            if (m.find_pending) return "searching"
            if (m.empty_reason) return m.finding ? "search" : "error"
            if (m.shown_filter) return "filtered"
            if (m.empty_scope === "file-type") return "file-type"
            if (m.finding) return "search"
            if (m.empty_scope === "hidden") return "hidden"
            return "empty"
        }
        readonly property string action: {
            switch (kind) {
            case "error": return "reload"
            case "search": return root.model.empty_reason ? "retry-search" : "close-search"
            case "filtered": return "clear-filter"
            case "hidden": return "toggle-hidden"
            case "empty": return "new-folder"
            default: return ""
            }
        }

        Column {
            anchors.centerIn: parent
            width: Math.max(0, parent.width - Tokens.spaceLg * 2)
            spacing: Tokens.spaceXxl

            Item {
                visible: state.action !== "" && state.height > Tokens.rowHeight * 6
                         && width >= height
                width: parent.width
                height: Tokens.rowHeight * 1.5
                readonly property bool search: state.kind === "filtered" || state.kind === "search"
                FileIcon {
                    visible: !parent.search
                    anchors.centerIn: parent
                    size: parent.height
                    look: "folder"
                }
                Glyph {
                    visible: parent.search
                    anchors.centerIn: parent
                    name: "search"
                    size: parent.height
                    color: Tokens.accent
                }
            }

            Text {
                objectName: "emptyMessage"
                textFormat: Text.PlainText
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: {
                    const m = root.model
                    switch (state.kind) {
                    case "loading": return qsTr("Loading…")
                    case "searching": return qsTr("Searching…")
                    case "error": return m.empty_reason
                    case "filtered": return qsTr('No match for "%1"').arg(m.shown_filter)
                    case "file-type": return qsTr("No files match this file type")
                    case "search": return m.find_notice || qsTr('No matches for "%1"').arg(m.findNeedle)
                    case "hidden": return qsTr("This folder contains only hidden items")
                    default: return qsTr("This folder is empty")
                    }
                }
                color: Tokens.foregroundBright
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontBody
                maximumLineCount: state.height > Tokens.rowHeight * 4 ? 2 : 1
                elide: Text.ElideRight
                wrapMode: Text.Wrap
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }

            Rectangle {
                id: actionButton
                objectName: "emptyAction"
                visible: state.action !== "" && state.height >= Tokens.rowHeight * 3
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(parent.width, label.implicitWidth + Tokens.rowPaddingX * 2)
                height: Tokens.controlHeight
                color: Tokens.withAlpha(Tokens.accent, hover.hovered ? 0.2 : 0.08)
                radius: Tokens.radius
                border.width: Tokens.borderWidth
                border.color: Tokens.accent
                Text {
                    id: label
                    textFormat: Text.PlainText
                    anchors.centerIn: parent
                    width: Math.max(0, parent.width - Tokens.spaceMd * 2)
                    horizontalAlignment: Text.AlignHCenter
                    elide: Text.ElideRight
                    text: {
                        switch (state.action) {
                        case "retry-search":
                        case "reload": return qsTr("Try again")
                        case "close-search": return qsTr("Clear search")
                        case "clear-filter": return qsTr("Clear filter")
                        case "toggle-hidden": return qsTr("Show hidden files")
                        case "new-folder": return qsTr("New folder")
                        default: return ""
                        }
                    }
                    color: Tokens.foregroundBright
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontBody
                }
                HoverHandler { id: hover }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.requested(state.action)
                }
                Accessible.role: Accessible.Button
                Accessible.name: label.text
                Accessible.onPressAction: root.requested(state.action)
            }
        }
    }
}
