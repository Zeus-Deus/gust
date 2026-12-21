import QtQuick
import com.gust.app

// Columns — parents stay visible, with a preview pane at the right.
// Selecting a file PREVIEWS it; it never launches automatically.
FocusScope {
    id: root
    required property var model
    readonly property bool bandActive: columnBand.pressed
    signal activated(int row)
    signal emptyAction(string action)
    function emptyActionPoint() { return emptyState.actionPoint() }
    signal selectionTouched()
    signal scrollObserved()
    // Declared so every view exposes the same drag contract, even where the
    // gesture is not wired yet: a handler assigned to a missing signal stops
    // the whole app from starting.
    signal dragStarted(int row)
    signal dropMovedOver(int row)
    signal dragMovedTo(real x, real y)
    function rowAt(x, y) {
        const p = mapToItem(list.contentItem, x, y)
        return list.indexAt(p.x, p.y)
    }
    signal dropReleased(int row)
    /// Centre of each visible row of the current column, by name (qa).
    function rowPoints() {
        const out = {}
        if (!root.model) return out
        for (let i = 0; i < Math.min(list.count, 80); i++) {
            const it = list.itemAtIndex(i)
            if (!it) continue
            const p = it.mapToItem(null, it.width / 3, it.height / 2)
            if (p.y > 0) out[root.model.entry_name(i)] = [Math.round(p.x), Math.round(p.y)]
        }
        return out
    }
    /// A plain click selects the row as well as moving the cursor. A folder
    /// dialog answers with the selection, so there a click has to be a choice.
    property bool clickSelects: false
    /// Where to click each folder or file shown in the parent and preview
    /// columns, keyed by its raw path token, in window coordinates, with the
    /// revision of the response that drew them (qa). Only delegates that
    /// exist and are on screen; null while this view is hidden.
    function columnsPreviewPoints() {
        const s = root.side
        if (!root.visible || !s) return null
        const out = { revision: s.revision || "", parent: {}, peek: {} }
        for (const [key, view, names] of [["parent", parentList, s.parent ? s.parent.names : []],
                                          ["peek", peekList, s.peek && s.peek.kind === "dir" ? s.peek.names : []]]) {
            if (!view.visible) continue
            for (let i = 0; i < Math.min(view.count, names.length); i++) {
                const it = view.itemAtIndex(i)
                if (!it || !it.modelData || !it.modelData.token) continue
                const c = it.mapToItem(view, it.width / 2, it.height / 2)
                if (c.y < 0 || c.y >= view.height) continue
                const g = it.mapToItem(null, it.width / 2, it.height / 2)
                out[key][it.modelData.token] = [Math.round(g.x), Math.round(g.y)]
            }
        }
        return out
    }
    property bool dragActive: false
    /// Keyboard modifiers held during the drag: Ctrl copies, Shift moves.
    property int dragMods: 0
    property int dropRow: -1
    /// A drag from another window or application is over this view.
    property bool platformDrop: false
    /// A drag made with the right button ends in a Copy/Move/Link menu.
    property bool dragRight: false
    /// The click that ends a right-button drag must not also open the menu.
    property bool suppressClick: false
    signal dropMenuRequested(int row, real x, real y)
    signal contextRequested(int row, real x, real y)
    /// Middle-click on a row: open it in a new tab (Main decides).
    signal middleClicked(int row)

    function pageDistance() { return Math.max(1, Math.floor(list.height / Tokens.rowHeight) - 1) }

    // Rows on screen, so details are read for what is visible (RowsView).
    function reportRows() {
        if (!root.visible || !root.model || list.count === 0) return
        // Arithmetic, not indexAt(): at the very bottom indexAt() can miss
        // and answer -1, which read as "row 0" and fetched nothing.
        const first = Math.max(0, Math.floor((list.contentY - list.originY) / Tokens.rowHeight))
        root.model.want_rows(first, Math.ceil(list.height / Tokens.rowHeight) + 1)
    }
    Timer { id: colsReport; interval: 40; onTriggered: root.reportRows() }

    FileNameTip { id: nameTip }
    onDragActiveChanged: if (dragActive) nameTip.dismiss()
    // Keep the viewport on the same files after a sort, filter or live update.
    ViewportAnchor { view: list }

    // Parent and preview columns, filled on a worker (see request_columns).
    readonly property var side: {
        const s = root.model ? root.model.columns_side : ""
        if (!s) return null
        try { return JSON.parse(s) } catch (e) { return null }
    }
    // Ask again when the cursor, the folder or visibility changes; a short
    // delay coalesces a held-down arrow key into one request.
    Timer {
        id: sideTimer
        interval: 60
        onTriggered: if (root.visible && root.model) root.model.request_columns()
    }
    Connections {
        target: root.model
        function onCursorChanged() { sideTimer.restart() }
        function onLocationChanged() { sideTimer.restart() }
        function onCountChanged() { sideTimer.restart() }
    }
    onVisibleChanged: if (visible) {
        sideTimer.restart()
        colsReport.restart()
    }
    onModelChanged: sideTimer.restart()

    /// How far the list is scrolled, in pixels (qa).
    function scrollTop() { return Math.round(list.contentY - list.originY) }
    function scrollbarMetrics() {
        return { current: currentScroll.geometry(), parent: parentScroll.geometry(),
                 preview: peekList.visible ? peekScroll.geometry() : textScroll.geometry() }
    }
    function bandGutterX() { return list.mapToItem(null, Tokens.spaceXs / 2, 0).x }
    /// What each of the first rows shows for an icon (qa).
    function iconInfo() {
        const out = []
        if (!root.model) return out
        for (let i = 0; i < Math.min(list.count, 40); i++) {
            const it = list.itemAtIndex(i)
            const k = root.model.entry_icon_key(i)
            out.push({ name: root.model.entry_name(i), key: k,
                       emblems: root.model.entry_emblems(i),
                       look: Tokens.iconLook(k),
                       shown: it ? it.iconShown : null })
        }
        return out
    }

    /// The preview picture on screen, or "" (qa).
    function pictureShown() {
        return peekImage.visible && peekImage.status === Image.Ready ? String(peekImage.source) : ""
    }

    function cursorAnchor() {
        const it = list.itemAtIndex(root.model ? root.model.cursor : -1)
        if (it) return it.mapToItem(null, Tokens.rowPaddingX * 3, it.height)
        return list.mapToItem(null, Tokens.rowPaddingX, 0)
    }

    Rectangle {
        anchors.fill: parent
        color: Tokens.background

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.RightButton
            onClicked: (mouse) => {
                const g = mapToItem(null, mouse.x, mouse.y)
                root.contextRequested(-1, g.x, g.y)
            }
        }

        Row {
            anchors.fill: parent

            // Parent column: where we came from, kept in view.
            Rectangle {
                id: parentCol
                // Keep the current folder usable in narrow tiled and split windows.
                width: parent.width >= Tokens.fontBody * 40 ? Math.round(parent.width * 0.26) : 0
                visible: width > 0
                height: parent.height
                color: Tokens.backgroundDark

                // The folder above, with this one marked. Click a sibling to
                // go there — the column is navigation, not a label.
                ListView {
                    id: parentList
                    WheelScroll { view: parentList }
                    objectName: "columnsParent"
                    anchors.fill: parent
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: root.side && root.side.parent ? root.side.parent.names : []
                    // The path bar already names this folder. A heading here
                    // would push every row out of line with the columns
                    // beside it, so there is one only when reading failed.
                    header: Text {
                        textFormat: Text.PlainText
                        readonly property string failure: root.side && root.side.parent
                                                          ? root.side.parent.error || "" : ""
                        width: parentList.width
                        height: failure === "" ? 0 : Tokens.controlHeight
                        visible: failure !== ""
                        verticalAlignment: Text.AlignVCenter
                        leftPadding: Tokens.rowPaddingX
                        rightPadding: Tokens.rowPaddingX
                        text: failure
                        color: Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontCaption
                        elide: Text.ElideRight
                    }
                    delegate: Rectangle {
                        required property var modelData
                        width: parentList.width
                        height: Tokens.rowHeight
                        color: modelData.cur
                               ? Tokens.withAlpha(Tokens.selectedBackground, Math.max(Tokens.selectedAlpha, 0.14))
                               : pMouse.containsMouse ? Tokens.withAlpha(Tokens.foreground, 0.06) : "transparent"
                        // Same drawn icons as the main list. These rows
                        // carry only a name and a folder bit, so the look
                        // comes from the name (no metadata, no emblems).
                        FileIcon {
                            id: pIcon
                            x: Tokens.rowPaddingX
                            anchors.verticalCenter: parent.verticalCenter
                            size: Math.round(Tokens.rowHeight * 0.6)
                            look: Tokens.iconLook(modelData.d ? "d:" + root.side.parent.path + "/" + modelData.n
                                                              : "f:" + modelData.n.toLowerCase())
                        }
                        Text {
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.left: pIcon.right
                            anchors.leftMargin: Tokens.spaceLg
                            anchors.right: pIconChevron.left
                            anchors.rightMargin: Tokens.spaceLg
                            text: modelData.n
                            color: modelData.cur ? Tokens.foregroundBright
                                   : modelData.d ? Tokens.foreground : Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                            elide: Text.ElideMiddle
                        }
                        Text {
                            id: pIconChevron
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.right: parent.right
                            anchors.rightMargin: Tokens.spaceLg
                            text: modelData.d ? "›" : ""
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontBody
                        }
                        MouseArea {
                            id: pMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: modelData.d ? Qt.PointingHandCursor : Qt.ArrowCursor
                            onClicked: {
                                const side = root.side
                                root.selectionTouched()
                                if (!modelData.d || modelData.cur || !side) return
                                // The folder's own byte token, never its label
                                // joined to a path. The revision names the
                                // response that drew this row, so a column
                                // left over from another cursor row or folder
                                // is refused rather than followed (§2.2.1).
                                root.model.columns_navigate(modelData.token, side.revision)
                            }
                        }
                    }
                    footer: Text {
                        textFormat: Text.PlainText
                        visible: root.side && root.side.parent && root.side.parent.more > 0
                        width: parentList.width
                        leftPadding: Tokens.rowPaddingX
                        text: root.side && root.side.parent ? qsTr("and %1 more").arg(root.side.parent.more) : ""
                        color: Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontCaption
                    }
                }

                Rectangle {
                    anchors.right: parent.right
                    width: Tokens.borderWidth
                    height: parent.height
                    color: Tokens.withAlpha(Tokens.border, Tokens.borderAlpha)
                }
                ScrollIndicator {
                    id: parentScroll
                    target: parentList
                    onOffsetChanged: root.scrollObserved()
                }
            }

            // Current column.
            Rectangle {
                id: currentCol
                width: parent.width < Tokens.fontBody * 25 ? parent.width
                       : Math.round((parent.width - parentCol.width) / 2)
                height: parent.height
                color: Tokens.background

                ListView {
                    id: list
                    objectName: "columnsList"
                    anchors.fill: parent
                    model: root.visible ? root.model : null
                    reuseItems: true
                    clip: true
                    focus: true
                    currentIndex: model ? root.model.cursor : -1
                    highlightMoveDuration: 0
                    boundsBehavior: Flickable.StopAtBounds
                    keyNavigationEnabled: false
                    WheelScroll { view: list }
                    onContentYChanged: { nameTip.dismiss(); colsReport.restart() }
                    onHeightChanged: colsReport.restart()
                    onCountChanged: colsReport.restart()
                    onCurrentIndexChanged: colsReport.restart()

                    delegate: Rectangle {
                        property bool iconShown: colIcon.visible
                        x: Tokens.spaceXs
                        width: list.width - x
                        height: Tokens.rowHeight
                        color: isSelected ? Tokens.withAlpha(Tokens.selectedBackground, Tokens.selectedAlpha)
                               : ListView.isCurrentItem
                               ? Tokens.withAlpha(Tokens.selectedBackground, Math.max(Tokens.selectedAlpha, 0.14))
                               : "transparent"

                        // The folder a held drag would land in (DESIGN §6.1).
                        Rectangle {
                            anchors.fill: parent
                            color: "transparent"
                            radius: Tokens.radius
                            border.width: visible ? Math.max(2, Tokens.borderWidth * 2) : 0
                            border.color: Tokens.accent
                            visible: root.dropRow === index && (root.dragActive || root.platformDrop) && isDir
                            z: 5
                        }

                        HoverHandler {
                            onHoveredChanged: nameTip.hover(fileName, hovered && !root.dragActive)
                        }
                        Row {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.rowPaddingX
                            anchors.rightMargin: Tokens.spaceLg
                            spacing: Tokens.spaceLg

                            FileIcon {
                                id: colIcon
                                anchors.verticalCenter: parent.verticalCenter
                                size: Math.round(Tokens.rowHeight * 0.7)
                                look: Tokens.iconLook(iconKey)
                                opacity: clipMark === "cut" || isHidden ? 0.55 : 1
                            }

                            Text {
                                textFormat: Text.PlainText
                                anchors.verticalCenter: parent.verticalCenter
                                id: fileName
                                objectName: "fileName"
                                text: name
                                // Hidden and cut files dimmed; copied ones in the accent.
                                color: clipMark === "copy" ? Tokens.accent
                                     : clipMark === "cut" || isHidden ? Tokens.foregroundDim
                                                : (isDir ? Tokens.foregroundBright : Tokens.foreground)
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                                elide: Text.ElideMiddle
                                width: Math.max(0, parent.width - chevron.width - Tokens.spaceLg
                                                - (colIcon.visible ? colIcon.width + Tokens.spaceLg : 0))
                            }
                            Text {
                                textFormat: Text.PlainText
                                id: chevron
                                anchors.verticalCenter: parent.verticalCenter
                                text: isDir ? "›" : ""
                                color: Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                            }
                        }

                        MouseArea {
                            anchors.fill: parent
                            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
                            preventStealing: true
                            property point pressPos: Qt.point(0, 0)
                            property bool armed: false
                            onPressed: (mouse) => {
                                pressPos = Qt.point(mouse.x, mouse.y)
                                armed = (mouse.button === Qt.LeftButton || mouse.button === Qt.RightButton)
                                root.dragRight = (mouse.button === Qt.RightButton)
                                root.suppressClick = false
                            }
                            onReleased: (mouse) => {
                                if (root.dragActive && root.dragRight) {
                                    const g = mapToItem(null, mouse.x, mouse.y)
                                    root.suppressClick = true
                                    root.dropMenuRequested(root.dropRow, g.x, g.y)
                                } else if (root.dragActive) {
                                    root.dragMods = mouse.modifiers
                                    root.dropReleased(root.dropRow)
                                }
                                armed = false
                                root.dragActive = false
                                root.dropRow = -1
                            }
                            onPositionChanged: (mouse) => {
                                if (!armed)
                                    return
                                if (!root.dragActive) {
                                    const dx = mouse.x - pressPos.x
                                    const dy = mouse.y - pressPos.y
                                    if (dx * dx + dy * dy < 64)
                                        return
                                    root.dragStarted(index)
                                    // The pane may refuse (a selection still being applied):
                                    // this press then ends here, and its release is no click.
                                    if (!root.dragActive) {
                                        armed = false
                                        root.suppressClick = true
                                        return
                                    }
                                }
                                const gp = mapToItem(list.contentItem, mouse.x, mouse.y)
                                root.dropRow = list.indexAt(gp.x, gp.y)
                                root.dragMods = mouse.modifiers
                            root.dropMovedOver(root.dropRow)
                                const vp = mapToItem(root, mouse.x, mouse.y)
                                root.dragMovedTo(vp.x, vp.y)
                            }
                            onClicked: (mouse) => {
                                if (root.suppressClick) { root.suppressClick = false; return }
                                if (mouse.button === Qt.MiddleButton) { root.middleClicked(index); return }
                                if (mouse.button === Qt.RightButton) {
                                    if (!root.model.sel_contains(index))
                                        root.model.sel_only(index)
                                    root.model.focus_row(index)
                                    const g = mapToItem(null, mouse.x, mouse.y)
                                    root.contextRequested(index, g.x, g.y)
                                    return
                                }
                                if (mouse.modifiers & Qt.ControlModifier)
                                    root.model.sel_toggle(index)
                                else if (mouse.modifiers & Qt.ShiftModifier)
                                    root.model.sel_range_to(index)
                                else if (root.clickSelects)
                                    root.model.sel_only(index)
                                else {
                                    root.model.sel_clear()
                                    root.model.focus_row(index)
                                }
                                root.selectionTouched()
                            }
                            onDoubleClicked: root.activated(index)
                        }

                        Accessible.role: Accessible.ListItem
                        Accessible.name: name + (isDir ? ", folder" : ", file")
                        Accessible.selectable: true
                        Accessible.selected: isSelected || ListView.isCurrentItem
                    }
                }

                Rectangle {
                    anchors.right: parent.right
                    width: Tokens.borderWidth
                    height: parent.height
                    color: Tokens.withAlpha(Tokens.border, Tokens.borderAlpha)
                }
                RubberBand {
                    id: columnBand
                    anchors.fill: list
                    z: 1
                    view: list
                    model: root.model
                    leadingGutter: Tokens.spaceXs
                    cellWidth: list.width
                    cellHeight: Tokens.rowHeight
                    onBandChanged: root.selectionTouched()
                }
                EmptyState {
                    id: emptyState
                    anchors.fill: list
                    z: 2
                    visible: list.count === 0
                    model: root.model
                    onRequested: (action) => root.emptyAction(action)
                }
                ScrollIndicator {
                    id: currentScroll
                    target: list
                    onOffsetChanged: root.scrollObserved()
                }
            }

            // Preview column: a folder's first entries, or a file's kind,
            // size and (for text) its first lines — from a bounded read on
            // a worker. Nothing is decoded here and nothing is run.
            Rectangle {
                width: parent.width - parentCol.width - currentCol.width
                visible: width > 0
                height: parent.height
                color: Tokens.backgroundDark
                readonly property var peek: root.side ? root.side.peek : null
                /// The picture for THIS file: one still on its way for the
                /// file before it carries another token and is not shown.
                readonly property var picture: {
                    const json = root.model ? root.model.columns_visual || "" : ""
                    if (json === "" || !peek || peek.kind !== "file") return null
                    try {
                        const p = JSON.parse(json)
                        return p.token === peek.token && p.image ? p : null
                    } catch (e) { return null }
                }

                Column {
                    id: prevHead
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Tokens.spaceXl
                    spacing: Tokens.spaceSm
                    Text {
                        textFormat: Text.PlainText
                        width: parent.width
                        text: parent.parent.peek ? parent.parent.peek.name : ""
                        color: Tokens.foregroundBright
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSubtitle
                        wrapMode: Text.Wrap
                    }
                    Text {
                        textFormat: Text.PlainText
                        width: parent.width
                        readonly property var p: parent.parent.peek
                        text: !p ? qsTr("Nothing selected")
                              : p.kind === "dir"
                                ? (p.error !== "" ? p.error
                                   : (p.names.length + p.more) === 0 ? qsTr("Empty folder")
                                   : (p.names.length + p.more === 1 ? qsTr("Folder · 1 item")
                                                      : qsTr("Folder · %1 items").arg(p.names.length + p.more)))
                              : [p.kindWords, p.sizeText, p.mode].filter(x => x).join("  ·  ")
                        color: Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                        wrapMode: Text.Wrap
                    }
                    Rectangle {
                        width: parent.width
                        height: Tokens.borderWidth
                        color: Tokens.withAlpha(Tokens.border, Tokens.borderAlpha)
                    }
                }

                // Folder: its entries (click one to go straight there).
                ListView {
                    id: peekList
                    WheelScroll { view: peekList }
                    objectName: "columnsPeek"
                    visible: parent.peek && parent.peek.kind === "dir"
                    anchors.top: prevHead.bottom
                    anchors.topMargin: Tokens.spaceSm
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: visible ? parent.peek.names : []
                    delegate: Rectangle {
                        required property var modelData
                        width: peekList.width
                        height: Tokens.rowHeight
                        color: kMouse.containsMouse ? Tokens.withAlpha(Tokens.foreground, 0.06) : "transparent"
                        FileIcon {
                            id: kIcon
                            x: Tokens.rowPaddingX
                            anchors.verticalCenter: parent.verticalCenter
                            size: Math.round(Tokens.rowHeight * 0.6)
                            look: Tokens.iconLook(modelData.d ? "d:" + root.side.peek.path + "/" + modelData.n
                                                              : "f:" + modelData.n.toLowerCase())
                        }
                        Text {
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.left: kIcon.right
                            anchors.leftMargin: Tokens.spaceLg
                            anchors.right: kIconChevron.left
                            anchors.rightMargin: Tokens.spaceLg
                            text: modelData.n
                            color: modelData.d ? Tokens.foreground : Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                            elide: Text.ElideMiddle
                        }
                        Text {
                            id: kIconChevron
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.right: parent.right
                            anchors.rightMargin: Tokens.spaceLg
                            text: modelData.d ? "›" : ""
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontBody
                        }
                        MouseArea {
                            id: kMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                const side = root.side
                                root.selectionTouched()
                                if (!side || !side.peek) return
                                // A folder opens; a file opens the folder that
                                // holds it. Tokens and revision as above.
                                root.model.columns_navigate(modelData.d ? modelData.token : side.peek.token,
                                                            side.revision)
                            }
                        }
                    }
                }
                ScrollIndicator {
                    id: peekScroll
                    target: peekList
                    onOffsetChanged: root.scrollObserved()
                }

                // File: its picture, PDF page or video frame, from the same
                // sandboxed render Quick Look uses. Never enlarged.
                Image {
                    id: peekImage
                    objectName: "columnsPeekImage"
                    visible: parent.picture !== null
                    anchors.top: prevHead.bottom
                    anchors.topMargin: Tokens.spaceXl
                    anchors.horizontalCenter: parent.horizontalCenter
                    readonly property real room: Math.max(1, parent.width - Tokens.spaceXl * 2)
                    readonly property real tall: Math.max(1, parent.height - y - Tokens.spaceXl)
                    readonly property real fit: implicitWidth > 0 && implicitHeight > 0
                        ? Math.min(1, room / implicitWidth, tall / implicitHeight) : 0
                    width: implicitWidth * fit
                    height: implicitHeight * fit
                    source: visible ? "file://" + parent.picture.image : ""
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    cache: false
                    smooth: true
                    mipmap: true
                    Accessible.role: Accessible.Graphic
                    Accessible.name: qsTr("Preview")
                }

                // File: first lines of text, or why there is no preview.
                Flickable {
                    id: peekTextScroll
                    visible: parent.peek && parent.peek.kind === "file" && !peekImage.visible
                    anchors.top: prevHead.bottom
                    anchors.topMargin: Tokens.spaceSm
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.leftMargin: Tokens.spaceXl
                    anchors.rightMargin: Tokens.spaceXl
                    clip: true
                    contentHeight: peekText.implicitHeight
                    boundsBehavior: Flickable.StopAtBounds
                    Text {
                        id: peekText
                        width: parent.width
                        readonly property var p: parent.parent.peek
                        text: !p || p.kind !== "file" ? ""
                              : p.lines && p.lines.length > 0 ? p.lines.join("\n")
                              : p.noPreview
                        color: p && p.lines && p.lines.length > 0 ? Tokens.foreground : Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontCaption
                        textFormat: Text.PlainText
                        wrapMode: p && p.lines && p.lines.length > 0 ? Text.NoWrap : Text.Wrap
                    }
                }
                ScrollIndicator {
                    id: textScroll
                    target: peekTextScroll
                    onOffsetChanged: root.scrollObserved()
                }
            }
        }
    }

    Accessible.role: Accessible.List
    Accessible.name: "File list, columns view with preview"
}
