import QtQuick
import com.gust.app

// Browse — the folder you are in as a narrow list, and beside it what the
// chosen entry holds: a folder's contents, or a file's picture, text and
// facts (DESIGN §6.30). Choosing an entry PREVIEWS it; nothing is launched.
FocusScope {
    id: root
    required property var model
    readonly property bool bandActive: columnBand.pressed
    /// Width the list was dragged to; 0 is the theme's own width.
    property real columnWidth: 0
    signal columnDragged(real width, bool done)
    signal columnReset()
    /// A previewed folder is drawn as tiles or as rows, as it would open.
    property bool tiles: false
    property bool listed: false
    /// The drive this folder is the top of: {label, icon, space}, or null.
    property var drive: null
    /// A colour dot in the preview was clicked.
    signal tagToggled(int number)
    /// The pin beside a previewed folder's name.
    signal pinToggled()
    property var pinnedPaths: []
    readonly property real lineHeight: Tokens.nameRowHeight
    signal activated(int row)
    signal emptyAction(string action)
    function emptyActionPoint() { return emptyState.actionPoint() }
    signal selectionTouched()
    /// The click just reported was on empty space.
    signal emptied()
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
    /// Where to click each folder or file shown in the preview, keyed by its raw path token, in window coordinates, with the
    /// revision of the response that drew them (qa). Only delegates that
    /// exist and are on screen; null while this view is hidden.
    function columnsPreviewPoints() {
        const s = root.side
        if (!root.visible || !s) return null
        const out = { revision: s.revision || "", peek: {} }
        if (!folder.visible) return out
        for (const { entry, item } of folder.shown()) {
            const c = item.mapToItem(folder, item.width / 2, item.height / 2)
            if (c.y < 0 || c.y >= folder.height) continue
            const g = item.mapToItem(null, item.width / 2, item.height / 2)
            out.peek[entry.token] = [Math.round(g.x), Math.round(g.y)]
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

    function pageDistance() { return Math.max(1, Math.floor(list.height / root.lineHeight) - 1) }

    // Rows on screen, so details are read for what is visible (RowsView).
    function reportRows() {
        if (!root.visible || !root.model || list.count === 0) return
        // Arithmetic, not indexAt(): at the very bottom indexAt() can miss
        // and answer -1, which read as "row 0" and fetched nothing.
        const first = Math.max(0, Math.floor((list.contentY - list.originY) / root.lineHeight))
        root.model.want_rows(first, Math.ceil(list.height / root.lineHeight) + 1)
    }
    Timer { id: colsReport; interval: 40; onTriggered: root.reportRows() }

    FileNameTip { id: nameTip }
    onDragActiveChanged: if (dragActive) nameTip.dismiss()
    // Keep the viewport on the same files after a sort, filter or live update.
    ViewportAnchor { view: list }

    // What the preview shows, filled on a worker (see request_columns).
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
        return { current: currentScroll.geometry(),
                 preview: folder.visible ? folder.scrollGeometry() : textScroll.geometry() }
    }
    function bandGutterX() { return list.mapToItem(null, -Tokens.px(5), 0).x }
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

            // The folder you are in.
            Rectangle {
                id: currentCol
                readonly property real ownWidth: Tokens.px(parent.width > Tokens.px(960) ? 276 : 234)
                readonly property real most: parent.width * 0.43
                // Too narrow for both: the list, which is what opens things.
                width: parent.width < Tokens.px(400) ? parent.width
                       : Math.round(Math.max(Math.min(Tokens.px(195), most), Math.min(root.columnWidth || ownWidth, most)))
                height: parent.height
                color: Tokens.background

                // Names the list, so the preview beside it is never taken
                // for the place you are in.
                Item {
                    id: columnHead
                    width: parent.width
                    height: titleRow.height + (brief.active ? brief.height + Tokens.px(8) : 0)
                    Item {
                        id: titleRow
                        width: parent.width
                        height: Tokens.px(Tokens.lowWindow ? 50 : 61)
                        Text {
                            id: columnTitle
                            objectName: "browseTitle"
                            textFormat: Text.PlainText
                            anchors.left: parent.left
                            anchors.leftMargin: Tokens.px(23)
                            anchors.right: columnCount.left
                            anchors.rightMargin: Tokens.px(12)
                            anchors.verticalCenter: parent.verticalCenter
                            text: {
                                const m = root.model
                                if (!m) return ""
                                if (m.location === m.home_path) return qsTr("Home")
                                const shown = m.location_display || m.location || ""
                                return shown.slice(shown.lastIndexOf("/") + 1) || shown
                            }
                            color: Tokens.foreground
                            font.family: Tokens.fontFamily
                            font.pixelSize: Math.round((Tokens.fontSubtitle + Tokens.fontTitle) / 2)
                            font.weight: Font.DemiBold
                            elide: Text.ElideMiddle
                        }
                        Text {
                            id: columnCount
                            textFormat: Text.PlainText
                            anchors.right: parent.right
                            anchors.rightMargin: Tokens.px(23)
                            anchors.verticalCenter: parent.verticalCenter
                            text: list.count
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                    }
                    Loader {
                        id: brief
                        active: root.drive !== null && !!root.drive.space
                        x: Tokens.px(12)
                        y: titleRow.height
                        width: parent.width - x * 2
                        sourceComponent: DriveCard { drive: root.drive; brief: true }
                    }
                }

                ListView {
                    id: list
                    objectName: "columnsList"
                    anchors.fill: parent
                    anchors.topMargin: columnHead.height
                    anchors.leftMargin: Tokens.px(10)
                    anchors.rightMargin: Tokens.px(10)
                    footer: Item { width: 1; height: Tokens.px(24) }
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
                        property bool iconShown: colIcon.visible || colThumb.visible
                        /// What the preview shows until its own render is in.
                        readonly property string smallPicture: isDir ? "" : thumbUrl
                        readonly property string tagged: tagKeys
                        id: line
                        width: list.width
                        height: root.lineHeight
                        readonly property bool many: !!root.model && !!root.model.selection_text
                        // Several chosen: only those, and where the keyboard is.
                        readonly property bool chosen: isSelected || ListView.isCurrentItem && !many
                        color: chosen ? Tokens.pick : rowHover.hovered ? Tokens.hover : "transparent"

                        Rectangle {
                            width: Tokens.borderWidth * 3
                            height: parent.height
                            visible: line.chosen
                            color: Tokens.accent
                        }
                        Rectangle {
                            anchors.fill: parent
                            visible: line.many && line.ListView.isCurrentItem
                            color: "transparent"
                            border.width: Tokens.borderWidth * 2
                            border.color: Tokens.hot
                        }
                        // Between the folders and the files.
                        Rectangle {
                            visible: index > 0 && index === (root.model ? root.model.lead_dirs : -1)
                            x: Tokens.px(8)
                            width: parent.width - x * 2
                            height: Tokens.borderWidth
                            color: Tokens.line
                        }

                        // The folder a held drag would land in (DESIGN §6.1).
                        Rectangle {
                            anchors.fill: parent
                            color: "transparent"
                            radius: Tokens.radius
                            border.width: visible ? Tokens.borderWidth * 2 : 0
                            border.color: Tokens.accent
                            visible: root.dropRow === index && (root.dragActive || root.platformDrop) && isDir
                            z: 5
                        }

                        HoverHandler {
                            id: rowHover
                            onHoveredChanged: nameTip.hover(fileName, hovered && !root.dragActive)
                        }
                        // A picture is its own icon, once it is rendered.
                        Item {
                            id: colArt
                            x: Tokens.px(10)
                            anchors.verticalCenter: parent.verticalCenter
                            width: Tokens.px(34)
                            height: Tokens.px(30)
                            opacity: clipMark === "cut" || isHidden ? 0.55 : 1
                            FileIcon {
                                id: colIcon
                                anchors.centerIn: parent
                                size: Tokens.px(isDir ? 34 : 28)
                                visible: !colThumb.visible
                                look: Tokens.iconLook(iconKey)
                                cover: isDir ? coverUrl : ""
                                open: rowHover.hovered || line.chosen
                            }
                            Item {
                                anchors.centerIn: parent
                                width: Tokens.px(30)
                                height: Tokens.px(22)
                                clip: colThumb.visible
                                GridThumbnail {
                                    id: colThumb
                                    anchors.centerIn: parent
                                    cover: true
                                    decode: 128
                                    source: isDir ? "" : thumbUrl
                                }
                            }
                        }
                        Text {
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            id: fileName
                            objectName: "fileName"
                            x: colArt.x + colArt.width + Tokens.px(12)
                            width: Math.max(0, marks.x - x - Tokens.px(6))
                            text: name
                            color: clipMark === "cut" || isHidden ? Tokens.foregroundDim : Tokens.foreground
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontBody
                            font.weight: Font.Medium
                            elide: Text.ElideMiddle
                        }
                        Row {
                            id: marks
                            anchors.right: chevron.left
                            anchors.rightMargin: isDir ? 0 : Tokens.px(4)
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Tokens.px(5)
                            TagDots { keys: tagKeys; dot: Tokens.px(9); anchors.verticalCenter: parent.verticalCenter }
                            Glyph {
                                visible: clipMark !== ""
                                anchors.verticalCenter: parent.verticalCenter
                                name: clipMark === "cut" ? "cut" : "copy"
                                size: Tokens.px(14)
                                color: clipMark === "cut" ? Tokens.warn : Tokens.hot
                            }
                        }
                        Rectangle {
                            id: chevron
                            anchors.right: parent.right
                            anchors.rightMargin: Tokens.px(5)
                            anchors.verticalCenter: parent.verticalCenter
                            width: isDir ? Tokens.px(26) : 0
                            height: Tokens.px(33)
                            color: rowMouse.overChevron ? Tokens.line : "transparent"
                            Glyph {
                                anchors.centerIn: parent
                                visible: isDir
                                name: "next"
                                size: Tokens.px(16)
                                color: rowMouse.overChevron ? Tokens.foreground : line.chosen ? Tokens.hot : Tokens.foregroundDim
                            }
                        }

                        MouseArea {
                            id: rowMouse
                            anchors.fill: parent
                            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
                            preventStealing: true
                            hoverEnabled: true
                            /// Over a folder's arrow, which goes in at once.
                            readonly property bool overChevron: isDir && containsMouse
                                && mouseX >= chevron.x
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
                                else if (overChevron) {
                                    root.selectionTouched()
                                    root.activated(index)
                                    return
                                } else if (root.clickSelects)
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
                        Accessible.selected: line.chosen
                    }
                }

                Rectangle {
                    anchors.right: parent.right
                    width: Tokens.borderWidth
                    height: parent.height
                    color: Tokens.line
                }
                RubberBand {
                    id: columnBand
                    anchors.fill: parent
                    anchors.topMargin: columnHead.height
                    z: 1
                    view: list
                    model: root.model
                    inset: Tokens.px(10)
                    cellWidth: list.width
                    cellHeight: root.lineHeight
                    onBandChanged: root.selectionTouched()
                    onEmptied: root.emptied()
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
                    beyond: Tokens.px(10)
                    onOffsetChanged: root.scrollObserved()
                }
            }

            // The chosen entry, from bounded reads on a worker. Nothing is
            // decoded here and nothing is run.
            Rectangle {
                id: preview
                width: parent.width - currentCol.width
                visible: width > 0
                height: parent.height
                color: Tokens.aside
                readonly property var peek: root.side ? root.side.peek : null
                /// `peek` when it is a folder. One value, not a flag beside
                /// it: the two would change one after the other.
                readonly property var dir: peek && peek.kind === "dir" ? peek : null
                readonly property bool isFolder: dir !== null
                /// Several chosen: one entry's contents would be misleading.
                readonly property bool many: {
                    const words = root.model ? root.model.selection_text : ""
                    return !!words && root.model.sel_count() > 1
                }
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
                /// Likewise the folder's thumbnails, and what its folders hold.
                readonly property var extras: {
                    const none = { urls: {}, items: {} }
                    const json = root.model ? root.model.columns_thumbs || "" : ""
                    if (json === "" || !dir) return none
                    try {
                        const p = JSON.parse(json)
                        return p.token === dir.token ? { urls: p.urls, items: p.items || {} } : none
                    } catch (e) { return none }
                }
                readonly property real side: Tokens.px(width <= Tokens.px(590) ? 15 : width <= Tokens.px(735) ? 19 : 32)
                /// What several chosen entries have in common.
                readonly property var summary: {
                    if (!many) return null
                    try { return JSON.parse(root.model.selection_summary()) } catch (e) { return null }
                }
                function open() {
                    root.selectionTouched()
                    if (preview.isFolder) root.model.columns_navigate(peek.token, root.side.revision)
                    else if (root.model) root.activated(root.model.cursor)
                }

                Item {
                    id: prevHead
                    x: preview.side
                    y: Tokens.px(25)
                    width: Math.max(0, parent.width - x * 2)
                    height: eyebrow.height + Tokens.px(12) + named.height + Tokens.px(18)
                    // Says what this side is, beside a list that names
                    // where you are.
                    Row {
                        id: eyebrow
                        height: Tokens.px(19)
                        spacing: Tokens.px(9)
                        Glyph {
                            name: preview.many ? "check" : "preview"
                            size: Tokens.px(17)
                            color: Tokens.foregroundDim
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text {
                            objectName: "browseEyebrow"
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            text: preview.many ? qsTr("Selection") : qsTr("Preview")
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                            font.weight: Font.Medium
                        }
                    }
                    Item {
                        id: named
                        y: eyebrow.height + Tokens.px(12)
                        width: parent.width
                        height: Math.max(headWords.height, headButtons.visible ? headButtons.height : 0)
                        Column {
                            id: headWords
                            anchors.left: parent.left
                            anchors.right: headButtons.visible ? headButtons.left : parent.right
                            anchors.rightMargin: headButtons.visible ? Tokens.px(12) : 0
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Tokens.px(4)
                            Text {
                                objectName: "browseName"
                                textFormat: Text.PlainText
                                width: parent.width
                                text: preview.many ? qsTr("%1 selected").arg(root.model.sel_count())
                                    : preview.peek ? preview.peek.name : qsTr("Nothing selected")
                                color: Tokens.foreground
                                font.family: Tokens.fontFamily
                                font.pixelSize: preview.width <= Tokens.px(590) ? Tokens.fontHeading : Tokens.fontDisplay
                                // As heavy as the design's bold: Qt draws this
                                // face heavier than a browser does.
                                font.weight: Font.DemiBold
                                font.letterSpacing: -0.8
                                elide: Text.ElideMiddle
                            }
                            Text {
                                textFormat: Text.PlainText
                                width: parent.width
                                readonly property var p: preview.peek
                                readonly property int held: preview.dir ? preview.dir.names.length + preview.dir.more : 0
                                visible: text !== ""
                                text: preview.many ? root.model.selection_text
                                    : !p ? ""
                                    : p.kind !== "dir" ? p.sizeText
                                    : p.error !== "" ? p.error
                                    : held === 1 ? qsTr("1 item") : qsTr("%1 items").arg(held)
                                color: Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontSmall
                                wrapMode: Text.Wrap
                            }
                        }
                        Row {
                            id: headButtons
                            visible: !!preview.peek && !preview.many && parent.width > Tokens.px(240)
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Tokens.px(12)
                            BarButton {
                                objectName: "browsePin"
                                readonly property bool pinned: !!preview.peek && root.pinnedPaths.indexOf(preview.peek.path) >= 0
                                visible: preview.isFolder
                                icon: "pin"
                                iconSize: Tokens.px(18)
                                active: pinned
                                underlined: pinned
                                label: pinned ? qsTr("Unpin from sidebar") : qsTr("Pin to sidebar")
                                keys: "Ctrl+B"
                                onClicked: root.pinToggled()
                            }
                            PushButton {
                                objectName: "browseOpen"
                                raised: true
                                focused: false
                                label: qsTr("Open")
                                trailing: "forward"
                                onClicked: preview.open()
                                Accessible.name: preview.peek ? qsTr("Open %1").arg(preview.peek.name) : qsTr("Open")
                            }
                        }
                    }
                }

                // Folder: its entries. One click goes there.
                FolderPreview {
                    id: folder
                    visible: preview.isFolder && !preview.many && names.length > 0
                    anchors.top: prevHead.bottom
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    side: preview.side
                    names: preview.dir ? preview.dir.names : []
                    more: preview.dir ? preview.dir.more : 0
                    dirs: preview.dir ? preview.dir.dirs || 0 : 0
                    pictures: !!preview.dir && preview.dir.pictures === true
                    path: preview.dir ? preview.dir.path : ""
                    urls: preview.extras.urls
                    items: preview.extras.items
                    tiles: root.tiles
                    listed: root.listed
                    onScrollObserved: root.scrollObserved()
                    onChosen: (entry) => {
                        const side = root.side
                        root.selectionTouched()
                        if (!side || !side.peek) return
                        // The entry's own byte token, never its label joined
                        // to a path. The revision names the response that
                        // drew it, so a preview left over from another cursor
                        // row or folder is refused, not followed (§2.2.1).
                        if (entry.d) root.model.columns_navigate(entry.token, side.revision)
                        else root.model.columns_reveal(entry.token, side.revision)
                    }
                }
                Column {
                    objectName: "browseEmpty"
                    visible: preview.isFolder && !preview.many && preview.dir.error === ""
                             && preview.dir.names.length === 0 && preview.dir.more === 0
                    anchors.centerIn: parent
                    spacing: Tokens.px(14)
                    FileIcon {
                        anchors.horizontalCenter: parent.horizontalCenter
                        size: Tokens.px(90)
                        look: preview.dir ? Tokens.iconLook("d:" + preview.dir.path) : ""
                    }
                    Text {
                        textFormat: Text.PlainText
                        text: qsTr("This folder is empty")
                        color: Tokens.foreground
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontTitle
                        font.weight: Font.DemiBold
                    }
                }

                component FactRow: Item {
                    id: fact
                    property string label: ""
                    property string value: ""
                    /// Something other than words, in the value's place.
                    default property alias extra: slot.data
                    width: parent ? parent.width : 0
                    height: Math.max(Tokens.px(42), factValue.implicitHeight + Tokens.px(20))
                    Text {
                        textFormat: Text.PlainText
                        anchors.verticalCenter: parent.verticalCenter
                        width: slot.x - Tokens.spaceLg
                        text: fact.label
                        color: Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                        elide: Text.ElideRight
                    }
                    Text {
                        id: factValue
                        textFormat: Text.PlainText
                        anchors.verticalCenter: parent.verticalCenter
                        x: slot.x
                        width: Math.max(0, parent.width - x)
                        text: fact.value
                        color: Tokens.foreground
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                        font.weight: Font.Medium
                        wrapMode: Text.Wrap
                        maximumLineCount: 3
                        elide: Text.ElideRight
                    }
                    Item {
                        id: slot
                        x: Tokens.px(preview.width <= Tokens.px(590) ? 90 : 115)
                        width: Math.max(0, parent.width - x)
                        height: parent.height
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: Tokens.borderWidth
                        color: Tokens.line
                    }
                }

                // Several: a look at the first few, their kinds and colours.
                Column {
                    objectName: "browseSelection"
                    visible: preview.many && preview.summary !== null
                    anchors.top: prevHead.bottom
                    anchors.topMargin: Tokens.px(10)
                    x: preview.side
                    width: Math.min(Tokens.px(640), Math.max(0, parent.width - x * 2))
                    spacing: Tokens.px(28)
                    Flow {
                        width: parent.width
                        spacing: Tokens.px(12)
                        Repeater {
                            model: preview.summary ? preview.summary.first : []
                            delegate: Rectangle {
                                required property var modelData
                                width: Tokens.px(78)
                                height: Tokens.px(76)
                                color: Tokens.hover
                                clip: sampleThumb.visible
                                FileIcon {
                                    anchors.centerIn: parent
                                    visible: !sampleThumb.visible
                                    size: Tokens.px(modelData.d ? 60 : 44)
                                    look: Tokens.iconLook(modelData.look)
                                }
                                GridThumbnail {
                                    id: sampleThumb
                                    anchors.centerIn: parent
                                    cover: true
                                    decode: 256
                                    source: modelData.thumb
                                }
                            }
                        }
                    }
                    Column {
                        width: parent.width
                        Repeater {
                            model: preview.summary ? preview.summary.kinds : []
                            delegate: FactRow {
                                required property var modelData
                                label: modelData[0]
                                value: Number(modelData[1]).toLocaleString(Qt.locale(), "f", 0)
                            }
                        }
                        FactRow {
                            label: qsTr("Tags")
                            TagRow {
                                anchors.verticalCenter: parent.verticalCenter
                                keys: preview.summary ? preview.summary.tags : ""
                                onToggled: (number) => root.tagToggled(number)
                            }
                        }
                    }
                }

                // File: its picture or text, then what it says about itself.
                Flickable {
                    id: fileArea
                    objectName: "browseFile"
                    visible: !!preview.peek && preview.peek.kind === "file" && !preview.many
                    anchors.top: prevHead.bottom
                    anchors.bottom: parent.bottom
                    x: preview.side
                    width: Math.max(0, parent.width - x * 2)
                    clip: true
                    contentWidth: width
                    contentHeight: facts.y + facts.height + Tokens.px(32)
                    boundsBehavior: Flickable.StopAtBounds
                    WheelScroll { view: fileArea }
                    Connections {
                        target: preview
                        function onPeekChanged() { fileArea.contentY = 0 }
                    }
                    readonly property bool hasText: !!preview.peek && !!preview.peek.lines && preview.peek.lines.length > 0
                    readonly property bool pictured: peekImage.visible || standIn.visible
                    /// Pictures may use what the facts leave of the window.
                    readonly property real pictureRoom: Math.max(Tokens.px(200), Math.min(width * 0.75, height - facts.height - Tokens.px(52)))

                    // Its picture, PDF page or video frame, from the same
                    // sandboxed render Quick Look uses. Never enlarged.
                    Rectangle {
                        id: stage
                        visible: fileArea.pictured
                        width: parent.width
                        height: visible ? Math.max(peekImage.visible ? peekImage.height : 0, standIn.visible ? standIn.height : 0) : 0
                        color: Tokens.backgroundDark
                    }
                    Image {
                        id: peekImage
                        objectName: "columnsPeekImage"
                        visible: preview.picture !== null && fileArea.visible
                        anchors.horizontalCenter: parent.horizontalCenter
                        readonly property real fit: implicitWidth > 0 && implicitHeight > 0
                            ? Math.min(1, Math.max(1, fileArea.width) / implicitWidth,
                                       fileArea.pictureRoom / implicitHeight) : 0
                        width: implicitWidth * fit
                        height: implicitHeight * fit
                        source: preview.picture !== null ? "file://" + preview.picture.image : ""
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                        cache: false
                        smooth: true
                        mipmap: true
                        Accessible.role: Accessible.Graphic
                        Accessible.name: qsTr("Preview")
                    }
                    // A large render takes a moment the first time. The list
                    // already has this file's thumbnail: show that meanwhile,
                    // at the size the picture will have.
                    Image {
                        id: standIn
                        objectName: "browseStandIn"
                        visible: status === Image.Ready && peekImage.status !== Image.Ready
                        anchors.horizontalCenter: parent.horizontalCenter
                        readonly property real longest: Math.max(implicitWidth, implicitHeight)
                        // Smaller than the box it was rendered for, it is the
                        // whole picture and is not enlarged either.
                        readonly property real fit: longest <= 0 ? 0
                            : Math.min(longest === 128 || longest === 512 ? 1024 / longest : 1,
                                       Math.max(1, fileArea.width) / implicitWidth,
                                       fileArea.pictureRoom / implicitHeight)
                        width: implicitWidth * fit
                        height: implicitHeight * fit
                        source: fileArea.visible && !fileArea.hasText && list.currentItem
                                ? list.currentItem.smallPicture || "" : ""
                        asynchronous: true
                        sourceSize.width: 512
                        sourceSize.height: 512
                        smooth: true
                    }
                    // Its first lines on a sheet of paper, if it is text.
                    Rectangle {
                        id: paper
                        objectName: "browsePaper"
                        visible: fileArea.hasText && !fileArea.pictured
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: Math.min(parent.width, Tokens.px(640))
                        height: visible ? Math.min(peekText.implicitHeight + Tokens.px(48), Math.max(Tokens.px(220), fileArea.pictureRoom)) : 0
                        color: Tokens.background
                        border.width: Tokens.borderWidth
                        border.color: Tokens.line
                        clip: true
                        Text {
                            id: peekText
                            x: Tokens.px(24)
                            y: Tokens.px(24)
                            width: Math.max(0, parent.width - x * 2)
                            text: fileArea.hasText ? preview.peek.lines.join("\n") : ""
                            color: Tokens.foreground
                            font.family: Tokens.monoFamily
                            font.pixelSize: Tokens.fontCaption
                            lineHeight: 1.2
                            textFormat: Text.PlainText
                            wrapMode: Text.NoWrap
                            clip: true
                        }
                    }
                    // Otherwise its icon, and why there is no preview.
                    Column {
                        id: drawn
                        visible: !fileArea.hasText && !fileArea.pictured
                        y: Tokens.px(30)
                        width: parent.width
                        spacing: Tokens.px(20)
                        FileIcon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            size: Tokens.px(126)
                            look: preview.peek && preview.peek.kind === "file"
                                  ? Tokens.iconLook("f:" + preview.peek.name.toLowerCase()) : ""
                        }
                        Text {
                            textFormat: Text.PlainText
                            width: parent.width
                            visible: text !== ""
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.Wrap
                            text: preview.peek && preview.peek.noPreview || ""
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                    }

                    Column {
                        id: facts
                        objectName: "browseFacts"
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: (stage.visible ? stage.height : paper.visible ? paper.height : drawn.y + drawn.height + Tokens.px(10)) + Tokens.px(20)
                        width: Math.min(parent.width, Tokens.px(640))
                        readonly property var rows_: {
                            const p = preview.peek
                            if (!p || p.kind !== "file" || preview.many) return []
                            const folderPath = p.path.slice(0, p.path.lastIndexOf("/")) || "/"
                            const home = root.model ? root.model.home_path : ""
                            const inHome = home !== "" && (folderPath === home || folderPath.startsWith(home + "/"))
                            const shown = inHome ? [qsTr("Home"), ...folderPath.slice(home.length).split("/").filter(x => x)].join(" / ") : folderPath
                            return [[qsTr("Kind"), p.kindWords], [qsTr("Size"), p.sizeText],
                                    [qsTr("Modified"), p.modified > 0
                                     ? new Date(p.modified * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat) : ""],
                                    [qsTr("Location"), shown], [qsTr("Permissions"), p.mode]].filter(r => r[1])
                        }
                        visible: rows_.length > 0
                        Repeater {
                            model: facts.rows_
                            delegate: FactRow {
                                required property var modelData
                                label: modelData[0]
                                value: modelData[1]
                            }
                        }
                        FactRow {
                            label: qsTr("Tags")
                            TagRow {
                                anchors.verticalCenter: parent.verticalCenter
                                keys: list.currentItem && list.currentItem.tagged || ""
                                onToggled: (number) => root.tagToggled(number)
                            }
                        }
                    }
                }
                ScrollIndicator {
                    id: textScroll
                    target: fileArea
                    beyond: preview.side
                    onOffsetChanged: root.scrollObserved()
                }
            }
        }
        EdgeGrip {
            objectName: "browseGrip"
            visible: preview.visible
            column: currentCol
            // Over the column's edge, not in its Row, which would place it.
            anchors.right: undefined
            x: currentCol.width - width
            onDragged: (width, done) => root.columnDragged(width, done)
            onDoubleClicked: root.columnReset()
        }
    }

    Accessible.role: Accessible.List
    Accessible.name: "File list with preview"
}
