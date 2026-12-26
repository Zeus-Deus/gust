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

            // The folder you are in.
            Rectangle {
                id: currentCol
                readonly property real ownWidth: Math.round(240 * Tokens.spacingScale)
                readonly property real most: parent.width * 0.45
                // Too narrow for both: the list, which is what opens things.
                width: parent.width < Tokens.fontBody * 25 ? parent.width
                       : Math.round(Math.max(Math.min(ownWidth * 0.7, most), Math.min(root.columnWidth || ownWidth, most)))
                height: parent.height
                color: Tokens.withAlpha(Tokens.foreground, 0.02)

                // Names the list, so the preview beside it is never taken
                // for the place you are in.
                Item {
                    id: columnHead
                    width: parent.width
                    height: Math.round(Tokens.controlHeight * 1.3)
                    Text {
                        id: columnTitle
                        objectName: "browseTitle"
                        textFormat: Text.PlainText
                        anchors.left: parent.left
                        anchors.leftMargin: Tokens.rowPaddingX
                        anchors.right: columnCount.left
                        anchors.rightMargin: Tokens.spaceLg
                        anchors.verticalCenter: parent.verticalCenter
                        text: {
                            const m = root.model
                            if (!m) return ""
                            if (m.location === m.home_path) return qsTr("Home")
                            const shown = m.location_display || m.location || ""
                            return shown.slice(shown.lastIndexOf("/") + 1) || shown
                        }
                        color: Tokens.foregroundBright
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSubtitle
                        font.weight: Font.DemiBold
                        elide: Text.ElideMiddle
                    }
                    Text {
                        id: columnCount
                        textFormat: Text.PlainText
                        anchors.right: parent.right
                        anchors.rightMargin: Tokens.rowPaddingX
                        anchors.verticalCenter: parent.verticalCenter
                        text: list.count
                        color: Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                    }
                }

                ListView {
                    id: list
                    objectName: "columnsList"
                    anchors.fill: parent
                    anchors.topMargin: columnHead.height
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
                        x: Tokens.spaceXs
                        width: list.width - x
                        height: Tokens.rowHeight
                        color: isSelected ? Tokens.withAlpha(Tokens.accent, 0.22)
                               : ListView.isCurrentItem ? Tokens.withAlpha(Tokens.accent, 0.14)
                               : rowHover.hovered ? Tokens.withAlpha(Tokens.foreground, 0.05) : "transparent"

                        Rectangle {
                            width: Tokens.borderWidth * 3
                            height: parent.height
                            visible: parent.ListView.isCurrentItem
                            color: Tokens.accent
                        }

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
                            id: rowHover
                            onHoveredChanged: nameTip.hover(fileName, hovered && !root.dragActive)
                        }
                        Row {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.rowPaddingX
                            anchors.rightMargin: Tokens.spaceLg
                            spacing: Tokens.spaceLg

                            // A picture is its own icon, once it is rendered.
                            Item {
                                id: colArt
                                anchors.verticalCenter: parent.verticalCenter
                                width: Math.round(Tokens.rowHeight * 0.8)
                                height: Math.round(Tokens.rowHeight * 0.7)
                                clip: colThumb.visible
                                opacity: clipMark === "cut" || isHidden ? 0.55 : 1
                                FileIcon {
                                    id: colIcon
                                    anchors.centerIn: parent
                                    size: parent.height
                                    visible: !colThumb.visible
                                    look: Tokens.iconLook(iconKey)
                                }
                                GridThumbnail {
                                    id: colThumb
                                    anchors.centerIn: parent
                                    cover: true
                                    decode: 128
                                    source: isDir ? "" : thumbUrl
                                }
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
                                                - colArt.width - Tokens.spaceLg)
                            }
                            Text {
                                textFormat: Text.PlainText
                                id: chevron
                                anchors.verticalCenter: parent.verticalCenter
                                text: isDir ? "›" : ""
                                color: rowMouse.overChevron ? Tokens.accent : Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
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
                                && mouseX >= width - chevron.width - Tokens.spaceLg * 2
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
                        Accessible.selected: isSelected || ListView.isCurrentItem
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

            // The chosen entry, from bounded reads on a worker. Nothing is
            // decoded here and nothing is run.
            Rectangle {
                id: preview
                width: parent.width - currentCol.width
                visible: width > 0
                height: parent.height
                color: Tokens.backgroundDark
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
                /// Likewise the folder's thumbnails.
                readonly property var thumbs: {
                    const json = root.model ? root.model.columns_thumbs || "" : ""
                    if (json === "" || !dir) return ({})
                    try {
                        const p = JSON.parse(json)
                        return p.token === dir.token ? p.urls : ({})
                    } catch (e) { return ({}) }
                }
                function open() {
                    root.selectionTouched()
                    if (preview.isFolder) root.model.columns_navigate(peek.token, root.side.revision)
                    else if (root.model) root.activated(root.model.cursor)
                }

                Item {
                    id: prevHead
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Tokens.spaceXxl
                    height: headWords.height + Tokens.spaceXl
                    Column {
                        id: headWords
                        anchors.left: parent.left
                        anchors.right: openButton.visible ? openButton.left : parent.right
                        anchors.rightMargin: openButton.visible ? Tokens.spaceXl : 0
                        spacing: Tokens.spaceSm
                        // Says what this side is, beside a list that names
                        // where you are.
                        Row {
                            spacing: Tokens.spaceMd
                            Glyph {
                                visible: drawn
                                name: "preview"
                                size: Tokens.fontSubtitle
                                color: Tokens.foregroundDim
                                anchors.verticalCenter: parent.verticalCenter
                            }
                            Text {
                                objectName: "browseEyebrow"
                                textFormat: Text.PlainText
                                text: preview.many ? qsTr("Selection") : qsTr("Preview")
                                color: Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontSmall
                            }
                        }
                        Text {
                            objectName: "browseName"
                            textFormat: Text.PlainText
                            width: parent.width
                            text: preview.many ? root.model.selection_text
                                : preview.peek ? preview.peek.name : qsTr("Nothing selected")
                            color: Tokens.foregroundBright
                            font.family: Tokens.fontFamily
                            font.pixelSize: Math.round(Tokens.fontHeading * 1.25)
                            font.weight: Font.DemiBold
                            elide: Text.ElideMiddle
                            maximumLineCount: 2
                            wrapMode: Text.Wrap
                        }
                        Text {
                            textFormat: Text.PlainText
                            width: parent.width
                            readonly property var p: preview.peek
                            readonly property int held: preview.dir ? preview.dir.names.length + preview.dir.more : 0
                            visible: text !== ""
                            text: !p || preview.many ? ""
                                : p.kind !== "dir" ? [p.kindWords, p.sizeText].filter(x => x).join("  ·  ")
                                : p.error !== "" ? p.error
                                : held === 0 ? qsTr("Empty folder")
                                : held === 1 ? qsTr("1 item") : qsTr("%1 items").arg(held)
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                            wrapMode: Text.Wrap
                        }
                    }
                    Rectangle {
                        id: openButton
                        objectName: "browseOpen"
                        visible: !!preview.peek && !preview.many && parent.width > Tokens.fontBody * 16
                        anchors.right: parent.right
                        anchors.verticalCenter: headWords.verticalCenter
                        width: openWords.implicitWidth + Tokens.rowPaddingX * 2
                        height: Tokens.controlHeight
                        radius: Tokens.radius
                        color: openMouse.containsMouse ? Tokens.accent : Tokens.foreground
                        Text {
                            id: openWords
                            textFormat: Text.PlainText
                            anchors.centerIn: parent
                            text: qsTr("Open")
                            color: Tokens.background
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontBody
                            font.weight: Font.DemiBold
                        }
                        MouseArea {
                            id: openMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: preview.open()
                        }
                        Accessible.role: Accessible.Button
                        Accessible.name: preview.peek ? qsTr("Open %1").arg(preview.peek.name) : qsTr("Open")
                        Accessible.onPressAction: preview.open()
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: Tokens.borderWidth
                        color: Tokens.line
                    }
                }

                // Folder: its entries. One click goes there.
                FolderPreview {
                    id: folder
                    visible: preview.isFolder && !preview.many
                    anchors.top: prevHead.bottom
                    anchors.topMargin: Tokens.spaceLg
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.leftMargin: Tokens.spaceLg
                    names: preview.dir ? preview.dir.names : []
                    more: preview.dir ? preview.dir.more : 0
                    dirs: preview.dir ? preview.dir.dirs || 0 : 0
                    pictures: !!preview.dir && preview.dir.pictures === true
                    path: preview.dir ? preview.dir.path : ""
                    urls: preview.thumbs
                    tiles: root.tiles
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

                // File: what it says about itself, under its picture or text.
                Grid {
                    id: facts
                    objectName: "browseFacts"
                    readonly property var rows_: {
                        const p = preview.peek
                        if (!p || p.kind !== "file" || preview.many) return []
                        const folderPath = p.path.slice(0, p.path.lastIndexOf("/")) || "/"
                        return [[qsTr("Kind"), p.kindWords], [qsTr("Size"), p.sizeText],
                                [qsTr("Modified"), p.modified > 0
                                 ? new Date(p.modified * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat) : ""],
                                [qsTr("Permissions"), p.mode], [qsTr("Location"), folderPath]].filter(r => r[1])
                    }
                    // The picture comes first: short windows leave this out.
                    visible: rows_.length > 0 && preview.height > Tokens.rowHeight * 16
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.margins: Tokens.spaceXxl
                    columns: 2
                    columnSpacing: Tokens.spaceXl
                    rowSpacing: Tokens.spaceMd
                    readonly property real nameWidth: Math.round(Tokens.fontSmall * 8)
                    Repeater {
                        model: facts.rows_.length * 2
                        delegate: Text {
                            required property int index
                            readonly property var fact: facts.rows_[Math.floor(index / 2)] || ["", ""]
                            textFormat: Text.PlainText
                            width: index % 2 === 0 ? facts.nameWidth
                                                   : Math.max(0, facts.width - facts.nameWidth - facts.columnSpacing)
                            text: fact[index % 2]
                            color: index % 2 === 0 ? Tokens.foregroundDim : Tokens.foreground
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                            elide: Text.ElideMiddle
                        }
                    }
                }
                Item {
                    id: fileArea
                    visible: !!preview.peek && preview.peek.kind === "file" && !preview.many
                    anchors.top: prevHead.bottom
                    anchors.bottom: facts.visible ? facts.top : parent.bottom
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.margins: Tokens.spaceXxl

                    // Its picture, PDF page or video frame, from the same
                    // sandboxed render Quick Look uses. Never enlarged.
                    Image {
                        id: peekImage
                        objectName: "columnsPeekImage"
                        visible: preview.picture !== null && fileArea.visible
                        anchors.horizontalCenter: parent.horizontalCenter
                        readonly property real fit: implicitWidth > 0 && implicitHeight > 0
                            ? Math.min(1, Math.max(1, parent.width) / implicitWidth,
                                       Math.max(1, parent.height) / implicitHeight) : 0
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
                                       Math.max(1, parent.width) / implicitWidth,
                                       Math.max(1, parent.height) / implicitHeight)
                        width: implicitWidth * fit
                        height: implicitHeight * fit
                        source: fileArea.visible && !fileArea.hasText && list.currentItem
                                ? list.currentItem.smallPicture || "" : ""
                        asynchronous: true
                        sourceSize.width: 512
                        sourceSize.height: 512
                        smooth: true
                    }

                    readonly property bool hasText: !!preview.peek && !!preview.peek.lines && preview.peek.lines.length > 0
                    // Its first lines, if it is text.
                    Flickable {
                        id: peekTextScroll
                        visible: fileArea.hasText && !peekImage.visible
                        anchors.fill: parent
                        clip: true
                        contentHeight: peekText.implicitHeight
                        boundsBehavior: Flickable.StopAtBounds
                        Text {
                            id: peekText
                            width: parent.width
                            text: fileArea.hasText ? preview.peek.lines.join("\n") : ""
                            color: Tokens.foreground
                            font.family: Tokens.monoFamily
                            font.pixelSize: Tokens.fontSmall
                            textFormat: Text.PlainText
                            wrapMode: Text.NoWrap
                        }
                    }
                    ScrollIndicator {
                        id: textScroll
                        target: peekTextScroll
                        onOffsetChanged: root.scrollObserved()
                    }
                    // Otherwise its icon, and why there is no preview.
                    Column {
                        visible: !fileArea.hasText && !standIn.visible && peekImage.status !== Image.Ready
                        anchors.centerIn: parent
                        width: parent.width
                        spacing: Tokens.spaceXl
                        FileIcon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            size: Math.min(Math.round(Tokens.rowHeight * 4), fileArea.height * 0.6)
                            look: preview.peek && preview.peek.kind === "file"
                                  ? Tokens.iconLook("f:" + preview.peek.name.toLowerCase()) : ""
                        }
                        Text {
                            textFormat: Text.PlainText
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.Wrap
                            text: preview.peek && preview.peek.noPreview || ""
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                    }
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
