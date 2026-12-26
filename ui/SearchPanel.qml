import QtQuick
import com.gust.app

// Search everywhere (DESIGN §6.31): one box over the window, results while
// typing, from every folder in Home and on plugged-in drives. Matching and
// reading happen on workers; this only draws what they answer.
Item {
    id: root
    anchors.fill: parent
    visible: open
    z: 60

    property var model
    property bool open: false
    property int current: 0
    property string error: ""
    /// Home is on a server, which is never crawled.
    property bool nowhere: false
    /// Enter came before the answer to the last letters did: 1 opens the
    /// best result once it is there, 2 shows it in its folder.
    property int waiting: 0

    signal hereRequested(string text)
    signal closed()

    readonly property string text: input.text
    readonly property string query: { return input.text.trim() }
    /// The last answer, kept on screen until the next one is in.
    readonly property var answer: {
        const json = root.model ? root.model.everywhere : ""
        if (!json) return ({ query: "", rows: [], total: 0 })
        try { return JSON.parse(json) } catch (e) { return ({ query: "", rows: [], total: 0 }) }
    }
    readonly property var rows: answer.rows
    /// The rows are for what is typed now, not for the letters before.
    readonly property bool settled: answer.query === query
    readonly property var thumbs: {
        const json = root.model ? root.model.everywhere_thumbs : ""
        if (!json) return ({})
        try { return JSON.parse(json) } catch (e) { return ({}) }
    }

    function show(text) {
        root.error = ""
        root.current = 0
        root.waiting = 0
        root.nowhere = false
        root.open = true
        input.text = text || ""
        root.model.everywhere_open()
        if (root.query !== "") root.model.everywhere_query(input.text)
        input.forceActiveFocus()
        input.selectAll()
    }
    function hide() {
        if (!root.open) return
        root.open = false
        root.model.everywhere_close()
        root.closed()
    }
    /// Only this folder and below: the window's own search takes over.
    function searchHere() {
        const typed = input.text
        root.hide()
        root.hereRequested(typed)
    }
    function go(show) {
        root.error = ""
        // From the answer itself: what is bound to it may be a step behind.
        const a = root.answer
        if (a.query !== root.query || (a.rows.length === 0 && a.reading)) {
            root.waiting = show ? 2 : 1
            return
        }
        const row = a.rows[root.current]
        if (row) root.model.everywhere_go(row.token, show)
    }
    function move(by) {
        root.waiting = 0
        root.current = Math.max(0, Math.min(root.rows.length - 1, root.current + by))
        root.remember()
        list.positionViewAtIndex(root.current, ListView.Contain)
    }

    // The same rows can come back with more among them, while names are still
    // being read: stay on the chosen one.
    property string chosen: ""
    function remember() {
        const row = root.answer.rows[root.current]
        root.chosen = row ? row.token : ""
    }
    property string answered: ""
    onAnswerChanged: {
        if (!root.open) return
        const a = root.answer
        if (a.nowhere) root.nowhere = true
        const at = a.query === root.answered && root.current > 0
                 ? a.rows.findIndex(r => r.token === root.chosen) : 0
        root.answered = a.query
        root.current = Math.max(0, at)
        root.remember()
        if (root.current === 0) list.positionViewAtBeginning()
        if (root.waiting > 0 && a.query === root.query && (a.rows.length > 0 || !a.reading)) {
            const show = root.waiting === 2
            root.waiting = 0
            root.go(show)
        }
    }

    Connections {
        target: root.open ? root.model : null
        function onEverywhere_done(error) {
            if (error === "") root.hide()
            else root.error = error
        }
    }

    Rectangle {
        anchors.fill: parent
        color: Tokens.withAlpha(Tokens.background, 0.72)
        MouseArea { anchors.fill: parent; onClicked: root.hide(); onWheel: (wheel) => wheel.accepted = true }
    }

    Rectangle {
        id: card
        readonly property real sideRoom: Math.min(Tokens.spaceXl * 4, parent.width * 0.06)
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.round(parent.height * 0.08)
        width: Math.min(parent.width - sideRoom, Math.round(740 * Tokens.spacingScale))
        height: Math.min(parent.height - y * 2, head.height + body.wanted + foot.height)
        color: Tokens.backgroundDark
        radius: Tokens.radius
        border.width: Math.max(1, Tokens.borderWidth)
        border.color: Tokens.outline
        clip: true
        MouseArea { anchors.fill: parent }

        Item {
            id: head
            width: parent.width
            height: Math.round(Tokens.controlHeight * 1.9)

            Glyph {
                id: lens
                x: Tokens.spaceXl
                anchors.verticalCenter: parent.verticalCenter
                visible: drawn
                name: "search"
                size: Tokens.fontHeading
                color: Tokens.accent
            }
            TextInput {
                id: input
                objectName: "everywhereInput"
                anchors.left: lens.right
                anchors.leftMargin: Tokens.spaceLg
                anchors.right: scope.left
                anchors.rightMargin: Tokens.spaceLg
                anchors.verticalCenter: parent.verticalCenter
                clip: true
                color: Tokens.foregroundBright
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontHeading
                selectByMouse: true
                selectionColor: Tokens.accent
                selectedTextColor: Tokens.background
                onTextEdited: {
                    root.waiting = 0
                    root.error = ""
                    root.model.everywhere_query(text)
                }
                Keys.onPressed: (event) => {
                    const ctrl = event.modifiers & Qt.ControlModifier
                    event.accepted = true
                    if (event.key === Qt.Key_Escape) root.hide()
                    else if (event.key === Qt.Key_Down) root.move(1)
                    else if (event.key === Qt.Key_Up) root.move(-1)
                    else if (event.key === Qt.Key_PageDown) root.move(list.page)
                    else if (event.key === Qt.Key_PageUp) root.move(-list.page)
                    else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) root.go(!!ctrl)
                    else if (ctrl && event.key === Qt.Key_F) root.searchHere()
                    else event.accepted = false
                }
                Accessible.role: Accessible.EditableText
                Accessible.name: qsTr("Search everywhere")

                Text {
                    textFormat: Text.PlainText
                    visible: input.text === "" && !input.inputMethodComposing
                    width: parent.width
                    elide: Text.ElideRight
                    text: qsTr("Search everywhere")
                    color: Tokens.foregroundDim
                    font: input.font
                }
            }
            Row {
                id: scope
                objectName: "everywhereScope"
                anchors.right: parent.right
                anchors.rightMargin: Tokens.spaceLg
                anchors.verticalCenter: parent.verticalCenter
                spacing: Tokens.spaceXs
                BarButton {
                    showLabel: card.width > Tokens.fontBody * 38
                    visible: showLabel
                    icon: "search"
                    label: qsTr("Everywhere")
                    active: true
                    onClicked: input.forceActiveFocus()
                }
                BarButton {
                    objectName: "everywhereHere"
                    showLabel: card.width > Tokens.fontBody * 26
                    icon: "folder"
                    label: qsTr("This folder")
                    keys: "Ctrl+F"
                    onClicked: root.searchHere()
                }
            }
            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: Tokens.borderWidth
                color: Tokens.line
            }
        }

        Item {
            id: body
            anchors.top: head.bottom
            anchors.bottom: foot.top
            width: parent.width
            readonly property real wanted: root.rows.length > 0 ? list.contentHeight + Tokens.spaceSm * 2
                                                               : Math.round(Tokens.rowHeight * 6)

            ListView {
                id: list
                objectName: "everywhereList"
                anchors.fill: parent
                anchors.margins: Tokens.spaceSm
                visible: root.rows.length > 0
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                currentIndex: root.current
                highlightMoveDuration: 0
                // Counted, not listed, so an answer of the same length reuses
                // the rows on screen instead of building them again.
                model: root.rows.length
                readonly property real rowSize: Math.round(Tokens.rowHeight * 1.6)
                readonly property int page: Math.max(1, Math.floor(height / rowSize) - 1)
                WheelScroll { view: list }

                delegate: Item {
                    id: row
                    required property int index
                    readonly property var hit: root.rows[index] || ({ name: "", where: "", look: "", token: "", d: false, group: "" })
                    readonly property bool isCurrent: index === root.current
                    /// The first of its kind, before anything is typed.
                    readonly property string heading: {
                        const before = root.rows[index - 1]
                        if (!hit.group || (before && before.group === hit.group)) return ""
                        return hit.group === "pinned" ? qsTr("Pinned folders") : qsTr("Recent files")
                    }
                    width: list.width
                    height: list.rowSize + (heading !== "" ? headingText.height : 0)

                    Text {
                        id: headingText
                        textFormat: Text.PlainText
                        visible: row.heading !== ""
                        height: Math.round(Tokens.rowHeight * 1.1)
                        x: Tokens.rowPaddingX
                        verticalAlignment: Text.AlignVCenter
                        text: row.heading
                        color: Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                        font.weight: Font.DemiBold
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: list.rowSize
                        radius: Tokens.radius
                        color: row.isCurrent ? Tokens.withAlpha(Tokens.accent, 0.16)
                             : rowHover.hovered ? Tokens.withAlpha(Tokens.foreground, 0.05) : "transparent"

                        HoverHandler { id: rowHover }
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: { root.current = row.index; root.go(false) }
                        }
                        Item {
                            id: art
                            x: Tokens.rowPaddingX
                            anchors.verticalCenter: parent.verticalCenter
                            width: Math.round(Tokens.rowHeight * 1.2)
                            height: Math.round(Tokens.rowHeight * 1.1)
                            clip: thumb.visible
                            FileIcon {
                                anchors.centerIn: parent
                                size: parent.height
                                visible: !thumb.visible
                                look: Tokens.iconLook(row.hit.look)
                                open: row.isCurrent
                            }
                            GridThumbnail {
                                id: thumb
                                anchors.centerIn: parent
                                cover: true
                                decode: 128
                                source: root.thumbs[row.hit.token] || ""
                            }
                        }
                        Column {
                            anchors.left: art.right
                            anchors.leftMargin: Tokens.spaceLg
                            anchors.right: showButton.visible ? showButton.left : parent.right
                            anchors.rightMargin: Tokens.spaceLg
                            anchors.verticalCenter: parent.verticalCenter
                            Text {
                                objectName: "everywhereName"
                                textFormat: Text.PlainText
                                width: parent.width
                                text: row.hit.name
                                color: Tokens.foregroundBright
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                                elide: Text.ElideMiddle
                            }
                            Text {
                                textFormat: Text.PlainText
                                width: parent.width
                                text: row.hit.where
                                color: Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontSmall
                                elide: Text.ElideMiddle
                            }
                        }
                        BarButton {
                            id: showButton
                            visible: (row.isCurrent || rowHover.hovered) && list.width > Tokens.fontBody * 30
                            anchors.right: parent.right
                            anchors.rightMargin: Tokens.spaceSm
                            anchors.verticalCenter: parent.verticalCenter
                            showLabel: true
                            icon: "folder"
                            label: qsTr("Show in folder")
                            keys: "Ctrl+Enter"
                            onClicked: { root.current = row.index; root.go(true) }
                        }
                    }
                    Accessible.role: Accessible.ListItem
                    Accessible.name: qsTr("%1, in %2").arg(row.hit.name).arg(row.hit.where)
                    Accessible.selected: row.isCurrent
                    Accessible.onPressAction: { root.current = row.index; root.go(false) }
                }
            }
            ScrollIndicator { target: list }

            Column {
                objectName: "everywhereEmpty"
                // Not while the answer is still on its way.
                visible: root.rows.length === 0 && (root.nowhere || (root.settled && !root.answer.reading))
                anchors.centerIn: parent
                width: parent.width - Tokens.spaceXl * 2
                spacing: Tokens.spaceMd
                Text {
                    objectName: "everywhereEmptyTitle"
                    textFormat: Text.PlainText
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: root.nowhere ? qsTr("Your Home folder is on another computer")
                        : root.query === "" ? qsTr("Type part of a name") : qsTr("No matches")
                    color: Tokens.foregroundBright
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSubtitle
                }
                Text {
                    textFormat: Text.PlainText
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    text: root.nowhere ? qsTr("Searching all of it would be slow. Use This folder instead.")
                        : root.query === "" ? qsTr("Small typing mistakes are fine.")
                        : qsTr("Try a shorter name or another spelling.")
                    color: Tokens.foregroundDim
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                }
            }
        }

        Item {
            id: foot
            anchors.bottom: parent.bottom
            width: parent.width
            height: Math.max(Tokens.controlHeight, status.implicitHeight + Tokens.spaceLg)
            Rectangle { width: parent.width; height: Tokens.borderWidth; color: Tokens.line }
            Text {
                id: status
                objectName: "everywhereStatus"
                textFormat: Text.PlainText
                anchors.left: parent.left
                anchors.leftMargin: Tokens.rowPaddingX
                anchors.right: keys.visible ? keys.left : parent.right
                anchors.rightMargin: Tokens.spaceLg
                anchors.verticalCenter: parent.verticalCenter
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                readonly property int total: root.answer.total || 0
                text: {
                    if (root.error !== "") return root.error
                    if (root.nowhere || root.query === "") return ""
                    if (root.answer.query === "") return qsTr("Searching…")
                    const n = Number(total).toLocaleString(Qt.locale(), "f", 0)
                    const found = total === 1 ? qsTr("1 match")
                                : total > root.rows.length ? qsTr("Best %1 of %2 matches").arg(root.rows.length).arg(n)
                                : qsTr("%1 matches").arg(n)
                    if (root.answer.reading) return qsTr("%1 · still looking…").arg(found)
                    if (root.answer.limited) return qsTr("%1 · too many files to search them all").arg(found)
                    return found
                }
                color: root.error !== "" ? Tokens.danger : Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
            }
            Text {
                id: keys
                textFormat: Text.PlainText
                visible: card.width > Tokens.fontBody * 38
                anchors.right: parent.right
                anchors.rightMargin: Tokens.rowPaddingX
                anchors.verticalCenter: parent.verticalCenter
                text: qsTr("Enter opens · Ctrl+Enter shows it in its folder · Esc closes")
                color: Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
            }
        }
    }

    /// What is on offer, for tests and the QA state dump.
    function resultNames() { return root.rows.map(r => r.where + "/" + r.name) }
    function statusText() { return status.text }

    Accessible.role: Accessible.Dialog
    Accessible.name: qsTr("Search everywhere")
}
