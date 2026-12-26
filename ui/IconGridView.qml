import QtQuick
import com.gust.app

// Grid — big folders, then files as tiles, or a mosaic in a folder of
// pictures (DESIGN §6.29). Adjustable tile size, two-dimensional movement.
//
// GridView can only repeat one cell, so the places come from TileLayout and
// the delegates from a ListView one pixel tall per row: it creates, recycles
// and updates exactly the rows it is moved over, and each row's tile is drawn
// on the scrolling surface instead of inside it.
FocusScope {
    id: root
    required property var model
    property int tileSize: Math.round(96 * Tokens.spacingScale)
    signal activated(int row)
    signal emptyAction(string action)
    function emptyActionPoint() { return emptyState.actionPoint() }
    signal selectionTouched()
    // Declared so every view exposes the same drag contract, even where the
    // gesture is not wired yet: a handler assigned to a missing signal stops
    // the whole app from starting.
    signal dragStarted(int row)
    signal dropMovedOver(int row)
    signal dragMovedTo(real x, real y)
    function rowAt(x, y) {
        const p = mapToItem(grid.contentItem, x, y)
        return grid.indexAt(p.x, p.y)
    }
    signal dropReleased(int row)
    /// A plain click selects the row as well as moving the cursor. A folder
    /// dialog answers with the selection, so there a click has to be a choice.
    property bool clickSelects: false
    property bool dragActive: false
    /// A selection band is held down on empty space (press to release).
    readonly property bool bandActive: gridBand.pressed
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
    readonly property int dragThreshold: 8
    signal contextRequested(int row, real x, real y)
    /// Middle-click on a row: open it in a new tab (Main decides).
    signal middleClicked(int row)

    function cursorAnchor() {
        const it = grid.itemAtIndex(root.model ? root.model.cursor : -1)
        if (it) return it.mapToItem(null, it.width / 2, it.height)
        return grid.mapToItem(null, 0, 0)
    }

    /// How far the list is scrolled, in pixels (qa).
    function scrollTop() { return Math.round(grid.contentY - grid.originY) }
    /// What each of the first rows shows for an icon (qa).
    /// Centre of each visible tile by name, in window coordinates (qa).
    function rowPoints() {
        const out = {}
        if (!root.model) return out
        for (let i = 0; i < Math.min(grid.count, 80); i++) {
            const it = grid.itemAtIndex(i)
            if (!it) continue
            const p = it.mapToItem(null, it.width / 2, it.height / 2)
            if (p.y > 0) out[root.model.entry_name(i)] = [Math.round(p.x), Math.round(p.y)]
        }
        return out
    }

    function iconInfo() {
        const out = []
        if (!root.model) return out
        for (let i = 0; i < Math.min(grid.count, 40); i++) {
            const it = grid.itemAtIndex(i)
            const k = root.model.entry_icon_key(i)
            out.push({ name: root.model.entry_name(i), key: k,
                       emblems: root.model.entry_emblems(i),
                       look: Tokens.iconLook(k),
                       shown: it ? it.iconShown : null })
        }
        return out
    }

    function zoomIn() { tileSize = Math.min(tileSize + 16, 240) }
    function zoomOut() { tileSize = Math.max(tileSize - 16, 48) }
    function zoomReset() { tileSize = Math.round(96 * Tokens.spacingScale) }
    /// File tiles per line, or folders where there are only folders.
    function columns() {
        const s = places.sections
        return s.length > 0 ? s[s.length - 1].cols : 1
    }
    /// The row Up (-1) or Down (1) leads to, or a page of them.
    function neighbour(row, direction, page) {
        return page ? places.page(row, direction, grid.height) : places.step(row, direction)
    }
    function pageDistance() {
        return Math.max(1, Math.floor(grid.height / grid.cellHeight) - 1) * root.columns()
    }

    // Rows on screen, so details are read for what is visible (RowsView).
    function reportRows() {
        if (!root.visible || !root.model || grid.count === 0) return
        const [first, last] = places.range(grid.contentY, grid.contentY + grid.height)
        if (first >= 0) root.model.want_rows(first, last - first + 1)
    }
    Timer { id: gridReport; interval: 40; onTriggered: root.reportRows() }
    onVisibleChanged: if (visible) gridReport.restart()

    FileNameTip { id: nameTip }
    onDragActiveChanged: if (dragActive) nameTip.dismiss()
    // Keep the viewport on the same files after a sort, filter or live update.
    ViewportAnchor { view: grid }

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

        TileLayout {
            id: places
            readonly property real tile: Math.max(1, Math.min(root.tileSize, width - Tokens.spaceXl))
            count: rows.count
            leadDirs: root.model && root.model.lead_dirs || 0
            pictures: !!root.model && root.model.all_pictures === true
            // Pictures reach the edge, so the scrollbar gets room beside them.
            width: Math.max(0, grid.width - (pictures ? Tokens.spaceLg : 0))
            // The folder's drawing, its name, its size and the room around.
            folderWidth: Math.min(width, tile * 1.7)
            folderHeight: Math.ceil(tile * 0.9 + nameMetrics.height + captionMetrics.height + Tokens.spaceXl * 3)
            tileWidth: tile + Tokens.spaceXl
            tileHeight: Math.ceil(tile * 0.84 + labelMetrics.height * 2 + Tokens.spaceXl * 2)
            photoWidth: tile * 1.9
            headingHeight: Math.ceil(Tokens.fontHeading * 2.4)
            sectionGap: Tokens.spaceXxl
        }
        FontMetrics { id: nameMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontSubtitle }
        FontMetrics { id: labelMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontSmall }
        FontMetrics { id: captionMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontCaption }

        Flickable {
            id: grid
            objectName: "iconGrid"
            anchors.fill: parent
            anchors.margins: Tokens.spaceLg
            property var model: root.visible ? root.model : null
            readonly property int count: rows.count
            readonly property real cellWidth: places.sections.length > 0 ? places.sections[places.sections.length - 1].w : 1
            readonly property real cellHeight: places.sections.length > 0 ? places.sections[places.sections.length - 1].h : 1
            clip: true
            focus: true
            contentWidth: width
            contentHeight: places.height
            boundsBehavior: Flickable.StopAtBounds
            property int currentIndex: model ? root.model.cursor : -1
            property Item currentItem: null
            WheelScroll { view: grid }
            onContentYChanged: { grid.realise(); nameTip.dismiss(); gridReport.restart() }
            onHeightChanged: { grid.realise(); gridReport.restart() }
            onWidthChanged: { grid.realise(); gridReport.restart() }
            onCountChanged: gridReport.restart()
            onCurrentIndexChanged: {
                positionViewAtIndex(currentIndex, ListView.Contain)
                currentItem = tileOf(currentIndex)
                gridReport.restart()
            }
            Connections {
                target: places
                function onSectionsChanged() { grid.realise(); gridReport.restart() }
            }

            // The parts of GridView's interface the rest of Gust relies on.
            function indexAt(x, y) { return places.indexAt(x, y) }
            function itemAtIndex(i) {
                if (i < 0 || i >= count) return null
                // A model that has just arrived is laid out a moment later.
                const [first, last] = made()
                if (i >= first && i <= last && rows.itemAtIndex(i) === null) realise()
                return tileOf(i)
            }
            function tileOf(i) {
                const slot = i >= 0 ? rows.itemAtIndex(i) : null
                return slot ? slot.tile : null
            }
            /// The rows that should have a tile now.
            function made() {
                const spare = cellHeight * 2
                return places.range(contentY - spare, contentY + height + spare)
            }
            /// The first row at least partly in view, though a heading may
            /// be what is at the very top.
            function firstRow() { return places.range(contentY, contentY + 1)[0] }
            function positionViewAtBeginning() { contentY = 0; realise() }
            function positionViewAtIndex(i, mode) {
                if (i < 0 || i >= count) return
                const place = places.rect(i)
                const s = places.sectionOf(i)
                // The first line brings its heading along.
                const top = place.y === s.top && s.head >= 0 ? s.head : place.y
                const bottom = place.y + place.height
                let y = contentY
                if (mode === ListView.Beginning) y = top
                else if (mode === ListView.End) y = bottom - height
                else if (mode === ListView.Center) y = (top + bottom - height) / 2
                else if (top < y || bottom - top > height) y = top
                else if (bottom > y + height) y = bottom - height
                contentY = Math.max(0, Math.min(y, contentHeight - height))
                realise()
            }
            /// Have tiles for what is in view, and two lines either side.
            function realise() {
                const [first, last] = made()
                if (first < 0 || height <= 0) return
                if (rows.contentY !== rows.originY + first) rows.contentY = rows.originY + first
                rows.height = last - first + 1
                rows.forceLayout()
                // A new height alone waits for the next frame, and a caller
                // may want the tile now; moving creates rows at once. Half a
                // row changes nothing about which ones are in view.
                if (rows.itemAtIndex(first) === null || rows.itemAtIndex(last) === null) {
                    const y = rows.contentY
                    rows.contentY = y - 0.5
                    rows.contentY = y
                }
                currentItem = tileOf(currentIndex)
            }

            // Headings name the two kinds when a folder holds both.
            Repeater {
                model: { return places.sections.filter(s => s.head >= 0) }
                delegate: Item {
                    id: heading
                    required property var modelData
                    y: modelData.head
                    width: grid.width
                    height: places.headingHeight
                    Rectangle {
                        visible: heading.modelData.head > 0
                        width: parent.width
                        height: Tokens.borderWidth
                        color: Tokens.line
                    }
                    Row {
                        x: Tokens.spaceLg
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: Tokens.spaceLg
                        Text {
                            objectName: "gridHeading"
                            textFormat: Text.PlainText
                            text: heading.modelData.kind === "folder" ? qsTr("Folders")
                                : heading.modelData.kind === "photo" ? qsTr("Pictures") : qsTr("Files")
                            color: Tokens.foreground
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontHeading
                            font.weight: Font.DemiBold
                        }
                        Text {
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            text: heading.modelData.to - heading.modelData.from
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                    }
                    Accessible.role: Accessible.Heading
                    Accessible.name: (kind === "folder" ? qsTr("Folders") : qsTr("Files")) + " " + (modelData.to - modelData.from)
                    readonly property string kind: modelData.kind
                }
            }
        }

        ListView {
            id: rows
            width: 1
            interactive: false
            model: grid.model
            // Recycle delegates so a huge folder cannot create one
            // QQuickItem per entry (see RowsView).
            reuseItems: true
            cacheBuffer: 0
            // Grid moves it; a new cursor row must not.
            currentIndex: -1
            highlightFollowsCurrentItem: false
            onCountChanged: grid.realise()
            delegate: Item {
                id: slot
                width: 1
                height: 1
                readonly property Item tile: cell
                ListView.onPooled: cell.visible = false
                ListView.onReused: cell.visible = true

            Item {
                id: cell
                parent: grid.contentItem
                property bool iconShown: tileIcon.visible || thumb.status === Image.Ready
                readonly property bool isCurrent: index === grid.currentIndex
                readonly property string kind: { return places.kindOf(index) }
                readonly property bool photo: kind === "photo"
                readonly property bool big: kind === "folder"
                readonly property rect place: { return places.rect(index) }
                x: place.x
                y: place.y
                width: place.width
                height: place.height

                Rectangle {
                    anchors.fill: parent
                    anchors.margins: Tokens.spaceXs
                    color: isSelected
                           ? Tokens.withAlpha(Tokens.accent, 0.22)
                           : (cell.isCurrent
                              ? Tokens.withAlpha(Tokens.selectedBackground, Math.max(Tokens.selectedAlpha, 0.14))
                              : (hover.hovered ? Tokens.withAlpha(Tokens.foreground, 0.05) : "transparent"))
                    radius: Tokens.radius

                    HoverHandler {
                        id: hover
                        onHoveredChanged: nameTip.hover(fileName, hovered && !root.dragActive)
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

                    // Real thumbnails arrive through the sandboxed
                    // thumbnailer, never decoded in this process.
                    Item {
                        id: preview
                        width: cell.photo ? parent.width : Math.max(0, Math.min(parent.width - Tokens.spaceLg, places.tile * 1.2))
                        height: cell.photo ? parent.height : Math.round(places.tile * (cell.big ? 0.9 : 0.84))
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: cell.photo ? 0 : cell.big ? Tokens.spaceXl : Tokens.spaceLg
                        clip: cell.photo

                        // The drawn icon (DESIGN §6.21) is what a tile shows
                        // until a thumbnail exists, and what it keeps forever
                        // for anything we will not preview.
                        FileIcon {
                            id: tileIcon
                            anchors.horizontalCenter: parent.horizontalCenter
                            anchors.bottom: cell.photo ? undefined : parent.bottom
                            anchors.verticalCenter: cell.photo ? parent.verticalCenter : undefined
                            size: Math.round(Math.min(parent.width, places.tile * (cell.big ? 1.12 : 0.76)))
                            visible: thumb.status !== Image.Ready
                            look: Tokens.iconLook(iconKey)
                            open: hover.hovered || isSelected || cell.isCurrent
                            opacity: clipMark === "cut" || isHidden ? 0.55 : 1
                        }

                        // The thumbnail itself. `thumbUrl` is empty until a
                        // SANDBOXED helper has produced and validated a PNG;
                        // this process never decodes the original file.
                        //
                        // asynchronous: true keeps even the cached PNG's
                        // decode off the UI thread, so scrolling a folder of
                        // large images cannot stutter the window.
                        GridThumbnail {
                            id: thumb
                            anchors.centerIn: parent
                            cover: cell.photo
                            source: thumbUrl
                            opacity: clipMark === "cut" || isHidden ? 0.55 : 1
                        }

                        // Read-only, no access, mount point, link: square
                        // badges on the icon's bottom-right corner.
                        Row {
                            anchors.bottom: tileIcon.visible ? tileIcon.bottom : parent.bottom
                            anchors.right: tileIcon.visible ? tileIcon.right : parent.right
                            anchors.rightMargin: tileIcon.visible ? -Tokens.spaceSm : 0
                            spacing: Tokens.spaceXs
                            visible: emblems !== ""
                            Repeater {
                                model: emblems === "" ? [] : emblems.split(",")
                                delegate: Emblem {
                                    required property string modelData
                                    kind: modelData
                                    size: Math.round(places.tile * 0.24)
                                }
                            }
                        }
                    }

                    // Thousands of plain file tiles pass through here, so what
                    // only a picture or a folder needs is made only for them.
                    Loader {
                        id: photoParts
                        anchors.fill: parent
                        active: cell.photo
                        sourceComponent: Item {
                            // How wide the name's label is. Measured apart: a
                            // Text whose width follows its own implicit width
                            // goes round in circles once it elides.
                            readonly property real nameWidth: Math.ceil(measure.advanceWidth)
                            TextMetrics {
                                id: measure
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontSmall
                                text: name
                            }
                            // A picture still being read holds its place.
                            Rectangle {
                                anchors.fill: parent
                                visible: thumb.status !== Image.Ready
                                color: Tokens.withAlpha(Tokens.foreground, 0.05)
                            }
                            // It fills its tile, so what is chosen is framed
                            // and named on top of it.
                            Rectangle {
                                anchors.fill: parent
                                visible: isSelected || cell.isCurrent
                                color: isSelected ? Tokens.withAlpha(Tokens.accent, 0.22) : "transparent"
                                border.width: Tokens.borderWidth * (isSelected ? 4 : 2)
                                border.color: isSelected ? Tokens.accent : Tokens.foreground
                                radius: Tokens.radius
                            }
                            Rectangle {
                                visible: fileName.visible
                                x: fileName.x
                                y: fileName.y
                                width: fileName.width
                                height: fileName.height
                                color: Tokens.background
                            }
                        }
                    }

                    // Where the cursor is, without a box around it.
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: Tokens.borderWidth * 3
                        visible: !cell.photo && (isSelected || cell.isCurrent)
                        color: Tokens.accent
                    }

                    // Colour tags on the icon's top-left corner (§6.25).
                    TagDots {
                        anchors.top: preview.top
                        anchors.left: preview.left
                        anchors.margins: Tokens.spaceXs
                        dot: Math.max(Math.round(Tokens.fontBody * 0.6), Math.round(places.tile * 0.09))
                        keys: tagKeys
                        z: 2
                    }

                    Text {
                        textFormat: Text.PlainText
                        id: fileName
                        objectName: "fileName"
                        z: 2
                        visible: !cell.photo || hover.hovered || isSelected || cell.isCurrent
                        x: cell.photo ? Tokens.borderWidth * 4 : Tokens.spaceSm
                        y: cell.photo ? parent.height - height - x : preview.y + preview.height + Tokens.spaceMd
                        width: cell.photo ? Math.min((photoParts.item ? photoParts.item.nameWidth : 0) + padding * 2 + 1, parent.width - x * 2)
                                          : parent.width - x * 2
                        // Two lines for a file; a folder has room beside it
                        // for one, and its size below.
                        height: cell.photo ? Math.ceil(labelMetrics.height) + Tokens.spaceSm * 2
                              : cell.big ? Math.ceil(nameMetrics.height) : Math.ceil(labelMetrics.height) * 2
                        padding: cell.photo ? Tokens.spaceSm : 0
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignTop
                        // Break long names after _ . - rather than mid-word.
                        text: Tokens.wrapName(name)
                        color: isHidden ? Tokens.foregroundDim
                                        : (isDir ? Tokens.foregroundBright : Tokens.foreground)
                        font.family: Tokens.fontFamily
                        font.pixelSize: cell.big ? Tokens.fontSubtitle : Tokens.fontSmall
                        // Qt supports multi-line elision only at the end.
                        elide: Text.ElideRight
                        maximumLineCount: cell.big || cell.photo ? 1 : 2
                        wrapMode: cell.big || cell.photo ? Text.NoWrap : Text.Wrap
                    }
                    Loader {
                        active: cell.big
                        x: fileName.x
                        y: fileName.y + fileName.height
                        width: fileName.width
                        sourceComponent: Text {
                            textFormat: Text.PlainText
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                            text: sizeText
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontCaption
                        }
                    }

                    // Copied / cut, on the tile's corner (Flea #169).
                    Text {
                        textFormat: Text.PlainText
                        visible: clipMark !== ""
                        anchors.top: parent.top
                        anchors.right: parent.right
                        anchors.topMargin: Tokens.spaceXs
                        anchors.rightMargin: Tokens.spaceSm
                        z: 2
                        text: clipMark === "cut" ? qsTr("cut") : qsTr("copied")
                        color: clipMark === "cut" ? Tokens.warn : Tokens.accent
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontCaption
                    }

                    MouseArea {
                        anchors.fill: parent
                        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
                        // Same drag gesture as Rows: nothing happens until the
                        // pointer has really moved, so a click stays a click.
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
                                if (dx * dx + dy * dy < root.dragThreshold * root.dragThreshold)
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
                            const gp = mapToItem(grid.contentItem, mouse.x, mouse.y)
                            root.dropRow = grid.indexAt(gp.x, gp.y)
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
                            else if (root.clickSelects) {
                                root.model.sel_only(index)
                            } else {
                                root.model.sel_clear()
                                root.model.focus_row(index)
                            }
                            root.selectionTouched()
                        }
                        onDoubleClicked: root.activated(index)
                    }
                }

                Accessible.role: Accessible.ListItem
                Accessible.name: name + (isDir ? ", folder" : ", file")
                Accessible.selected: isSelected || cell.isCurrent
            }
            }
        }

        // Sibling of the Flickable so it does not scroll with the content.
        ScrollIndicator { target: grid }

        RubberBand {
            id: gridBand
            anchors.fill: grid
            view: grid
            model: root.model
            leadingGutter: Tokens.spaceXs
            // A click or drag on empty space hands the keyboard back to the
            // window (arrow keys were dead after one before).
            onBandChanged: root.selectionTouched()
            cellWidth: grid.cellWidth
            cellHeight: grid.cellHeight
            columns: root.columns()
            rangesIn: places.uniform ? null : places.rangesIn
        }
        EmptyState {
            id: emptyState
            anchors.fill: grid
            z: 2
            visible: grid.count === 0
            model: root.model
            onRequested: (action) => root.emptyAction(action)
        }
    }

    Accessible.role: Accessible.List
    Accessible.name: "File list, grid view"
}
