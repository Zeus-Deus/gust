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
    /// chooser_mode() when another app's dialog asks: nothing is opened from
    /// here, and Ctrl+Enter chooses instead of showing.
    property string picker: ""
    readonly property bool choosesFolders: picker === "open-folder" || picker === "save" || picker === "save-many"
    /// Enter goes to a row; this says whether the row can also be the answer.
    /// A link may be either kind: it is looked at when it is chosen.
    function choosable(row) {
        return picker === "" || picker === "open-folder" && (row.d || row.l)
            || (picker === "open" || picker === "open-many") && !row.d
    }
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
    readonly property string prompt: choosesFolders ? qsTr("Search all folders") : qsTr("Search everywhere")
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
        root.chosen = ""
        root.waiting = 0
        root.nowhere = false
        root.open = true
        input.text = text || ""
        root.model.everywhere_open()
        if (root.query !== "") root.model.everywhere_query(input.text)
        input.forceActiveFocus()
        input.selectAll()
    }
    /// Carry a word over from another box.
    function type(text) {
        input.text = text
        root.model.everywhere_query(text)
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
        // The first row is only the best so far, so a better one may replace
        // it. Not in a dialog: Ctrl+Enter must give the app the row it was
        // aimed at, and nothing at all once that row is gone.
        const same = a.query === root.answered
        const at = same && (root.current > 0 || root.picker !== "")
                 ? a.rows.findIndex(r => r.token === root.chosen) : 0
        root.answered = a.query
        const gone = same && root.picker !== "" && root.chosen !== "" && at < 0
        root.current = gone ? -1 : Math.max(0, at)
        // Kept while it is gone: it may come back.
        if (!gone) root.remember()
        if (root.current === 0) list.positionViewAtBeginning()
        else if (root.picker !== "" && !gone) list.positionViewAtIndex(root.current, ListView.Contain)
        if (root.waiting > 0 && a.query === root.query && (a.rows.length > 0 || !a.reading)) {
            const show = root.waiting === 2
            root.waiting = 0
            // An app is only given what was on screen when it was chosen.
            if (!show || root.picker === "") root.go(show)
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
        color: Tokens.scrim
        MouseArea { anchors.fill: parent; onClicked: root.hide(); onWheel: (wheel) => wheel.accepted = true }
    }

    Rectangle {
        id: card
        anchors.horizontalCenter: parent.horizontalCenter
        // Its top stays put while results come and go under it.
        y: Math.round(Math.max(parent.height * 0.05, (parent.height - tallest) / 2))
        readonly property real tallest: Math.min(parent.height * 0.9, head.height + title.height + Tokens.px(63) * 7 + Tokens.px(8))
        width: Math.min(parent.width * 0.92, Tokens.px(710))
        height: Math.min(tallest, head.height + title.height + body.wanted)
        color: Tokens.background
        radius: Tokens.radius
        border.width: Tokens.borderWidth
        border.color: Tokens.line
        clip: true
        MouseArea { anchors.fill: parent }

        Item {
            id: head
            width: parent.width
            height: Tokens.px(70)

            Glyph {
                id: lens
                x: Tokens.px(21)
                anchors.verticalCenter: parent.verticalCenter
                name: "search"
                size: Tokens.px(22)
            }
            TextInput {
                id: input
                objectName: "everywhereInput"
                anchors.left: lens.right
                anchors.leftMargin: Tokens.px(14)
                anchors.right: scope.left
                anchors.rightMargin: Tokens.spaceLg
                anchors.verticalCenter: parent.verticalCenter
                clip: true
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Math.round((Tokens.fontTitle + Tokens.fontHeading) / 2)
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
                Accessible.name: root.prompt

                Text {
                    textFormat: Text.PlainText
                    visible: input.text === "" && !input.inputMethodComposing
                    width: parent.width
                    elide: Text.ElideRight
                    text: root.prompt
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
                    objectName: "everywhereHere"
                    showLabel: card.width > Tokens.px(520)
                    icon: "folder"
                    iconSize: Tokens.px(17)
                    label: qsTr("Search only this folder")
                    caption: qsTr("This folder")
                    keys: "Ctrl+F"
                    ink: Tokens.foregroundDim
                    onClicked: root.searchHere()
                }
                BarButton {
                    objectName: "everywhereClose"
                    icon: "close"
                    label: qsTr("Close")
                    keys: "Esc"
                    onClicked: root.hide()
                }
            }
            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: Tokens.borderWidth * (input.activeFocus ? 2 : 1)
                color: input.activeFocus ? Tokens.accent : Tokens.line
            }
        }

        Item {
            id: title
            anchors.top: head.bottom
            width: parent.width
            height: Math.max(Tokens.px(45), status.implicitHeight + Tokens.px(26))
            Text {
                id: status
                objectName: "everywhereStatus"
                textFormat: Text.PlainText
                x: Tokens.px(20)
                width: parent.width - x * 2
                anchors.verticalCenter: parent.verticalCenter
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                readonly property int total: root.answer.total || 0
                text: {
                    if (root.error !== "") return root.error
                    if (root.nowhere) return ""
                    if (root.query === "") return root.rows.length === 0 ? ""
                        : root.choosesFolders ? qsTr("Suggested locations") : qsTr("Suggested locations and files")
                    if (root.answer.query === "") return qsTr("Searching…")
                    const n = Number(total).toLocaleString(Qt.locale(), "f", 0)
                    const found = total === 1 ? qsTr("1 match across all locations")
                                : total > root.rows.length ? qsTr("Best %1 of %2 matches across all locations").arg(root.rows.length).arg(n)
                                : qsTr("%1 matches across all locations").arg(n)
                    if (root.answer.reading) return qsTr("%1 · still looking…").arg(found)
                    if (root.answer.limited) return qsTr("%1 · too many files to search them all").arg(found)
                    return found
                }
                color: root.error !== "" ? Tokens.danger : Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
            }
        }

        Item {
            id: body
            anchors.top: title.bottom
            anchors.bottom: parent.bottom
            anchors.bottomMargin: Tokens.borderWidth
            width: parent.width
            readonly property real wanted: root.rows.length > 0 ? list.contentHeight + Tokens.borderWidth
                                                               : Tokens.px(240)

            ListView {
                id: list
                objectName: "everywhereList"
                anchors.fill: parent
                anchors.leftMargin: Tokens.borderWidth
                anchors.rightMargin: Tokens.borderWidth
                visible: root.rows.length > 0
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                currentIndex: root.current
                highlightMoveDuration: 0
                // Counted, not listed, so an answer of the same length reuses
                // the rows on screen instead of building them again.
                model: root.rows.length
                readonly property real rowSize: Tokens.px(63)
                readonly property int page: Math.max(1, Math.floor(height / rowSize) - 1)
                WheelScroll { view: list }

                delegate: Item {
                    id: row
                    required property int index
                    readonly property var hit: root.rows[index] || ({ name: "", where: "", look: "", token: "", d: false, l: false, group: "" })
                    readonly property bool isCurrent: index === root.current
                    width: list.width
                    height: list.rowSize

                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: list.rowSize
                        radius: Tokens.radius
                        color: row.isCurrent ? Tokens.pick : rowHover.hovered ? Tokens.hover : "transparent"

                        Rectangle {
                            visible: row.isCurrent
                            width: Tokens.borderWidth * 3
                            height: parent.height
                            color: Tokens.accent
                        }
                        HoverHandler { id: rowHover }
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: { root.current = row.index; root.go(false) }
                        }
                        Item {
                            id: art
                            x: Tokens.px(19)
                            anchors.verticalCenter: parent.verticalCenter
                            width: Tokens.px(44)
                            height: Tokens.px(36)
                            clip: thumb.visible
                            FileIcon {
                                anchors.centerIn: parent
                                size: Tokens.px(row.hit.d ? 39 : 34)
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
                            anchors.leftMargin: Tokens.px(14)
                            spacing: Tokens.px(3)
                            anchors.right: showButton.visible ? showButton.left : parent.right
                            anchors.rightMargin: Tokens.spaceLg
                            anchors.verticalCenter: parent.verticalCenter
                            Text {
                                objectName: "everywhereName"
                                textFormat: Text.PlainText
                                width: parent.width
                                text: row.hit.name
                                color: Tokens.foreground
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                                font.weight: Font.Medium
                                elide: Text.ElideMiddle
                            }
                            Text {
                                textFormat: Text.PlainText
                                width: parent.width
                                text: { return row.hit.where.split("/").join(" / ").replace(/^ . /, "/") }
                                color: row.isCurrent ? Tokens.foreground : Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontCaption
                                elide: Text.ElideMiddle
                            }
                        }
                        BarButton {
                            id: showButton
                            visible: list.width > Tokens.px(460) && root.choosable(row.hit)
                            anchors.right: parent.right
                            anchors.rightMargin: Tokens.px(9)
                            anchors.verticalCenter: parent.verticalCenter
                            showLabel: true
                            icon: root.picker === "" ? "open" : "check"
                            iconSize: Tokens.px(15)
                            label: root.picker === "" ? qsTr("Show in folder") : qsTr("Choose")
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
                spacing: Tokens.px(10)
                Glyph {
                    width: parent.width
                    name: "search"
                    size: Tokens.px(42)
                    color: Tokens.foregroundDim
                }
                Text {
                    objectName: "everywhereEmptyTitle"
                    textFormat: Text.PlainText
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: root.nowhere ? qsTr("Your Home folder is on another computer")
                        : root.query === "" ? qsTr("Type part of a name") : qsTr("No matches")
                    color: Tokens.foreground
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontTitle
                    font.weight: Font.DemiBold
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
    }

    /// What is on offer, for tests and the QA state dump.
    function resultNames() { return root.rows.map(r => r.where + "/" + r.name) }
    function statusText() { return status.text }

    Accessible.role: Accessible.Dialog
    Accessible.name: root.prompt
}
