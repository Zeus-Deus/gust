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
    /// The drawing in a file's tile. The design's own size is 78.
    property int tileSize: ownSize
    readonly property int ownSize: Tokens.px(78)
    /// Files as lines with their details, under big folders.
    property bool listed: false
    /// Nothing is marked as chosen until the user chooses.
    property bool quiet: false
    /// The drive this folder is the top of: {label, icon, space}, or null.
    property var drive: null
    signal activated(int row)
    signal emptyAction(string action)
    function emptyActionPoint() { return emptyState.actionPoint() }
    signal selectionTouched()
    /// The click just reported was on empty space.
    signal emptied()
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

    /// What each of the first rows shows for an icon; null where it has no
    /// tile, being out of view (qa).
    function iconInfo() {
        const out = []
        if (!root.model) return out
        for (let i = 0; i < Math.min(grid.count, 40); i++) {
            const it = grid.itemAtIndex(i)
            const k = root.model.entry_icon_key(i)
            out.push({ name: root.model.entry_name(i), key: k,
                       emblems: root.model.entry_emblems(i),
                       look: Tokens.iconLook(k),
                       shown: it ? it.iconShown : null,
                       // The picture drawn, and the one this row has.
                       picture: it ? it.picture : null, wanted: it ? it.wanted : null,
                       // The row the tile itself believes it is showing.
                       tileName: it ? it.rowName : null })
        }
        return out
    }

    function zoomIn() { tileSize = Math.min(tileSize + Tokens.px(13), ownSize * 3) }
    function zoomOut() { tileSize = Math.max(tileSize - Tokens.px(13), Math.round(ownSize / 2)) }
    function zoomReset() { tileSize = Qt.binding(() => root.ownSize) }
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
            // The design's own steps: a narrower view gets smaller folders,
            // then fewer of them in a line.
            readonly property real k: root.tileSize / root.ownSize
            readonly property bool medium: grid.width <= Tokens.px(906)
            readonly property bool small: grid.width <= Tokens.px(697)
            readonly property real folderArt: Tokens.px(pictures && leadDirs > 0 ? (Tokens.lowWindow ? 79 : 92)
                                                        : medium || Tokens.lowWindow ? 88 : 110) * k
            readonly property real tileArt: Math.max(1, Math.min(root.tileSize, width - Tokens.spaceXl))
            /// Beside photos the folders give way, and say only their name.
            readonly property bool brief: pictures && leadDirs > 0 && leadDirs < count
            count: rows.count
            leadDirs: root.model && root.model.lead_dirs || 0
            pictures: !!root.model && root.model.all_pictures === true
            listed: root.listed
            width: Math.max(0, grid.width)
            folderColumns: {
                const most = small ? (grid.width <= Tokens.px(552) ? 3 : 4) : 6
                return Math.max(1, Math.min(most, Math.floor(width / (folderArt * 1.18 + folderGap.width))))
            }
            folderGap: medium ? Qt.size(Tokens.px(4), Tokens.px(4)) : Qt.size(Tokens.px(12), Tokens.px(7))
            /// Lines of text, at the design's own spacing.
            readonly property real nameLine: Math.max(Math.ceil(nameMetrics.height), Tokens.px(medium ? 19 : 22))
            readonly property real itemsLine: Math.max(Math.ceil(captionMetrics.height), Tokens.px(18))
            readonly property real labelLine: Math.max(Math.ceil(labelMetrics.height), Tokens.px(18))
            folderHeight: Math.ceil(folderArt * 0.78 + nameLine
                                    + (brief ? Tokens.px(8 + 24) : itemsLine + Tokens.px(3 + 12) + Tokens.px(medium ? 14 : 26)))
            tileWidth: Math.round(tileArt * 122 / 78)
            tileHeight: Math.ceil(tileArt + labelLine * 2 + Tokens.px(31))
            tileGap: Tokens.px(6)
            photoWidth: tileArt * 2.3
            photoGap: Tokens.px(7)
            lineHeight: Tokens.listRowHeight + 1
            headingHeight: Tokens.px(54)
            nextHeadingHeight: Tokens.px(69)
            sectionGap: Tokens.px(Tokens.lowWindow ? 12 : 23) - folderGap.height
            lead: Tokens.px(Tokens.lowWindow ? 12 : grid.width <= Tokens.px(906) ? 15 : 22)
            introHeight: intro.active ? Tokens.px(98) : 0
        }
        FontMetrics { id: nameMetrics; font.family: Tokens.fontFamily; font.pixelSize: places.medium ? Tokens.fontSmall : Tokens.fontSubtitle }
        FontMetrics { id: labelMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontSmall }
        FontMetrics { id: captionMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontCaption }

        Flickable {
            id: grid
            objectName: "iconGrid"
            anchors.fill: parent
            anchors.leftMargin: side
            anchors.rightMargin: side
            readonly property real side: Tokens.px(parent.width <= Tokens.px(735) ? 19 : parent.width <= Tokens.px(980) ? 20 : 32)
            readonly property real tail: Tokens.px(parent.width <= Tokens.px(980) ? 24 : 32)
            property var model: root.visible ? root.model : null
            // While rows arrive, the ListView may make a tile for one row and
            // hand it to another in the same call. Qt then leaves the tile's
            // bindings on the first row: the right name over another file's
            // picture. So tiles are recycled only once the rows are in.
            property bool recycle: true
            function attach() {
                recycle = false
                if (rows.model !== model) rows.model = model
                Qt.callLater(() => { grid.recycle = true })
            }
            onModelChanged: attach()
            Component.onCompleted: attach()
            Connections {
                target: grid.model
                ignoreUnknownSignals: true
                function onModelAboutToBeReset() { grid.attach() }
            }
            readonly property int count: rows.count
            readonly property real cellWidth: places.sections.length > 0 ? places.sections[places.sections.length - 1].w : 1
            readonly property real cellHeight: places.sections.length > 0 ? places.sections[places.sections.length - 1].h : 1
            clip: true
            focus: true
            contentWidth: width
            contentHeight: count > 0 ? places.height + tail : 0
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
                const top = place.y === s.top ? (s === places.sections[0] ? 0 : s.head) : place.y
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

            // The top of a drive says how full it is.
            Loader {
                id: intro
                active: root.drive !== null && !!root.drive.space
                y: places.lead
                width: grid.width
                sourceComponent: DriveCard { drive: root.drive }
            }
            Repeater {
                model: places.sections
                delegate: TileHeading {
                    required property var modelData
                    section: modelData
                    mixed: places.mixed
                    y: modelData.head
                    width: grid.width
                    height: modelData.tall
                    FileColumns {
                        visible: modelData.kind === "line"
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: parent.under
                        width: parent.width
                        height: parent.band
                        model: root.model
                        named: false
                    }
                }
            }
        }

        ListView {
            id: rows
            width: 1
            interactive: false
            // Its model is set by grid.attach().
            // Recycle delegates so a huge folder cannot create one
            // QQuickItem per entry (see RowsView).
            reuseItems: grid.recycle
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
                readonly property string picture: { return thumb.visible ? String(thumb.source) : tileIcon.cover }
                readonly property string wanted: (isDir ? coverUrl : thumbUrl) || ""
                readonly property string rowName: name || ""
                readonly property bool isCurrent: index === grid.currentIndex
                readonly property string kind: { return places.kindOf(index) }
                readonly property bool photo: kind === "photo"
                readonly property bool big: kind === "folder"
                readonly property bool line: kind === "line"
                readonly property bool chosen: isSelected || isCurrent && !root.quiet
                readonly property real faded: clipMark === "cut" || isHidden ? 0.55 : 1
                readonly property rect place: { return places.rect(index) }
                x: place.x
                y: place.y
                width: place.width
                height: place.height

                Rectangle {
                    anchors.fill: parent
                    color: cell.photo ? "transparent" : cell.chosen ? Tokens.pick
                         : hover.hovered ? Tokens.hover : "transparent"
                    radius: Tokens.radius

                    HoverHandler {
                        id: hover
                        onHoveredChanged: if (fileName) nameTip.hover(fileName, hovered && !root.dragActive)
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

                    // Real thumbnails arrive through the sandboxed
                    // thumbnailer, never decoded in this process.
                    Item {
                        id: preview
                        readonly property real art: cell.big ? Math.min(places.folderArt, parent.width * 0.88) : places.tileArt
                        width: cell.photo ? parent.width : cell.line ? Tokens.px(42)
                             : cell.big ? art : Math.min(parent.width - Tokens.px(16), Math.round(art * 116 / 78))
                        height: cell.photo || cell.line ? parent.height : cell.big ? Math.round(art * 0.78) : art
                        x: cell.line ? Tokens.px(14) : Math.round((parent.width - width) / 2)
                        y: cell.photo || cell.line ? 0
                         : cell.big ? Math.round((parent.height - height - places.nameLine
                                                  - (places.brief ? Tokens.px(8) : places.itemsLine + Tokens.px(15))) / 2)
                         : Tokens.px(12)

                        // The drawn icon (DESIGN §6.21) is what a tile shows
                        // until a thumbnail exists, and what it keeps forever
                        // for anything we will not preview.
                        FileIcon {
                            id: tileIcon
                            x: cell.line && !isDir ? Tokens.px(3) : Math.round((parent.width - width) / 2)
                            y: cell.big ? parent.height - height : Math.round((parent.height - height) / 2)
                            size: cell.big ? preview.art : cell.line ? Tokens.px(isDir ? 35 : 36)
                                : Math.round(places.tileArt * 72 / 78)
                            visible: thumb.status !== Image.Ready
                            look: Tokens.iconLook(iconKey)
                            cover: isDir ? coverUrl : ""
                            open: hover.hovered || cell.chosen
                            opacity: cell.faded
                        }

                        // The thumbnail itself. `thumbUrl` is empty until a
                        // SANDBOXED helper has produced and validated a PNG;
                        // this process never decodes the original file.
                        //
                        // asynchronous: true keeps even the cached PNG's
                        // decode off the UI thread, so scrolling a folder of
                        // large images cannot stutter the window.
                        Item {
                            anchors.centerIn: parent
                            width: cell.line ? Tokens.px(40) : parent.width
                            height: cell.line ? Tokens.px(32) : parent.height
                            clip: thumb.visible
                            GridThumbnail {
                                id: thumb
                                anchors.centerIn: parent
                                cover: true
                                decode: cell.photo ? 512 : 256
                                source: isDir ? "" : thumbUrl
                                opacity: cell.faded
                            }
                        }

                        // Read-only, no access, mount point, link: square
                        // badges on the icon's bottom-right corner.
                        Row {
                            anchors.bottom: tileIcon.visible ? tileIcon.bottom : parent.bottom
                            anchors.right: tileIcon.visible ? tileIcon.right : parent.right
                            anchors.rightMargin: tileIcon.visible && !cell.line ? -Tokens.spaceSm : 0
                            spacing: Tokens.spaceXs
                            visible: emblems !== ""
                            Repeater {
                                model: emblems === "" ? [] : emblems.split(",")
                                delegate: Emblem {
                                    required property string modelData
                                    kind: modelData
                                    size: cell.line ? Tokens.px(14) : Tokens.px(20)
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
                                font.weight: Font.Medium
                                text: name || ""
                            }
                            // A picture still being read holds its place.
                            Rectangle {
                                anchors.fill: parent
                                visible: thumb.status !== Image.Ready
                                color: Tokens.hover
                            }
                            Rectangle {
                                visible: fileName.visible
                                x: fileName.x
                                y: fileName.y
                                width: fileName.width
                                height: fileName.height
                                color: Tokens.background
                            }
                            // It fills its tile, so what is chosen is framed.
                            Rectangle {
                                anchors.fill: parent
                                visible: cell.chosen
                                color: "transparent"
                                border.width: Tokens.borderWidth * 4
                                border.color: Tokens.accent
                                radius: Tokens.radius
                            }
                        }
                    }

                    // Chosen: a line under a tile, or beside a line of a list.
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: cell.line ? Tokens.borderWidth * 3 : parent.width
                        height: cell.line ? parent.height : Tokens.borderWidth * 3
                        visible: !cell.photo && cell.chosen
                        color: Tokens.accent
                    }
                    // Where the keyboard is, among several chosen.
                    Rectangle {
                        anchors.fill: parent
                        visible: cell.isCurrent && !root.quiet && !!root.model && !!root.model.selection_text
                        color: "transparent"
                        border.width: Tokens.borderWidth * 2
                        border.color: Tokens.hot
                        radius: Tokens.radius
                    }

                    // Colour tags in the tile's top-right corner (§6.25).
                    TagDots {
                        anchors.top: parent.top
                        anchors.right: parent.right
                        anchors.margins: Tokens.px(cell.photo ? 7 : 5)
                        dot: Tokens.px(10)
                        keys: tagKeys
                        z: 3
                    }

                    Text {
                        textFormat: Text.PlainText
                        id: fileName
                        objectName: "fileName"
                        z: 2
                        visible: !cell.photo || hover.hovered || cell.chosen
                        x: cell.photo ? Tokens.px(5) : cell.line ? preview.x + preview.width + Tokens.px(12) : Tokens.px(cell.big ? 4 : 8)
                        y: cell.photo ? parent.height - height - x
                         : cell.line ? Math.round((parent.height - height) / 2)
                         : preview.y + preview.height + (cell.big ? Tokens.px(places.brief ? 8 : 12) : Tokens.px(9))
                        width: cell.photo ? Math.min((photoParts.item ? photoParts.item.nameWidth : 0) + leftPadding * 2 + 1, parent.width - x * 2)
                             : cell.line ? Math.max(0, details.x - x - Tokens.px(12))
                             : parent.width - x * 2
                        // Two lines for a file; a folder has room beside it
                        // for one, and how much it holds below.
                        height: cell.photo ? Math.ceil(labelMetrics.height) + Tokens.px(14)
                              : cell.line ? Tokens.px(22)
                              : cell.big ? places.nameLine : places.labelLine * 2
                        lineHeightMode: Text.FixedHeight
                        lineHeight: cell.big ? places.nameLine : cell.line ? Tokens.px(22) : places.labelLine
                        topPadding: cell.photo ? Tokens.px(7) : 0
                        leftPadding: cell.photo ? Tokens.px(10) : 0
                        rightPadding: leftPadding
                        horizontalAlignment: cell.line ? Text.AlignLeft : Text.AlignHCenter
                        verticalAlignment: Text.AlignTop
                        // Break long names after _ . - rather than mid-word.
                        text: cell.big || cell.photo || cell.line ? name || "" : Tokens.wrapName(name || "")
                        color: isHidden || clipMark === "cut" ? Tokens.foregroundDim : Tokens.foreground
                        font.family: Tokens.fontFamily
                        font.pixelSize: cell.big ? nameMetrics.font.pixelSize : cell.line ? Tokens.fontBody : Tokens.fontSmall
                        font.weight: Font.Medium
                        // Qt supports multi-line elision only at the end.
                        elide: cell.line ? Text.ElideMiddle : Text.ElideRight
                        maximumLineCount: cell.big || cell.photo || cell.line ? 1 : 2
                        wrapMode: cell.big || cell.photo || cell.line ? Text.NoWrap : Text.Wrap
                    }
                    Loader {
                        active: cell.big && !places.brief
                        x: fileName.x
                        y: fileName.y + fileName.height + Tokens.px(3)
                        width: fileName.width
                        sourceComponent: Text {
                            objectName: "folderItems"
                            textFormat: Text.PlainText
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                            text: itemsText || ""
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontCaption
                        }
                    }
                    Item {
                        id: details
                        anchors.right: parent.right
                        width: cell.line ? facts.width : 0
                        height: parent.height
                        FileFacts {
                            id: facts
                            anchors.right: parent.right
                            height: parent.height
                            active: cell.line
                            whole: cell.width
                            values: [typeText, isDir ? itemsText : sizeText, modifiedText]
                        }
                    }

                    // Copied / cut, in the tile's top-left corner (Flea #169).
                    Glyph {
                        visible: clipMark !== ""
                        x: Tokens.px(6)
                        y: Tokens.px(6)
                        z: 3
                        name: clipMark === "cut" ? "cut" : "copy"
                        size: Tokens.px(14)
                        color: clipMark === "cut" ? Tokens.warn : Tokens.hot
                        Accessible.role: Accessible.StaticText
                        Accessible.name: clipMark === "cut" ? qsTr("cut") : qsTr("copied")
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
                Accessible.selected: cell.chosen
            }
            }
        }

        // Sibling of the Flickable so it does not scroll with the content.
        ScrollIndicator { target: grid; beyond: grid.side }

        RubberBand {
            id: gridBand
            // The room beside the tiles is empty space too.
            anchors.fill: parent
            inset: grid.side
            view: grid
            model: root.model
            // A click or drag on empty space hands the keyboard back to the
            // window (arrow keys were dead after one before).
            onBandChanged: root.selectionTouched()
            onEmptied: root.emptied()
            rangesIn: places.rangesIn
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
