import QtQuick
import com.gust.app

// Rows — the everyday default. Names, dates, dense directories.
FocusScope {
    id: root
    required property var model
    signal activated(int row)
    signal emptyAction(string action)
    function emptyActionPoint() { return emptyState.actionPoint() }
    signal selectionTouched()
    signal scrollObserved()
    // Drag and drop. The view owns the gesture; Main.qml owns the policy.
    signal dragStarted(int row)
    signal dropMovedOver(int row)
    /// Pointer position during a drag, in this view's coordinates: lets the
    /// pane hand the drag to other apps once it leaves the window.
    signal dragMovedTo(real x, real y)
    /// Row under a point in this view's coordinates, or -1.
    function rowAt(x, y) {
        const p = mapToItem(list.contentItem, x, y)
        return list.indexAt(p.x, p.y)
    }
    signal dropReleased(int row)
    /// A plain click selects the row as well as moving the cursor. A folder
    /// dialog answers with the selection, so there a click has to be a choice.
    property bool clickSelects: false
    property bool dragActive: false
    /// A selection band is held down on empty space (press to release).
    readonly property bool bandActive: rowsBand.pressed
    /// Keyboard modifiers held during the drag: Ctrl copies, Shift moves.
    property int dragMods: 0
    property int dropRow: -1
    /// A drag from another window or application is over this view; the
    /// ring then shows on `dropRow` without an in-view drag (Pane sets it).
    property bool platformDrop: false
    /// A drag made with the right button ends in a Copy/Move/Link menu.
    property bool dragRight: false
    /// The click that ends a right-button drag must not also open the menu.
    property bool suppressClick: false
    signal dropMenuRequested(int row, real x, real y)
    // Pixels the pointer must travel before a click becomes a drag.
    readonly property int dragThreshold: 8
    signal contextRequested(int row, real x, real y)
    /// Middle-click on a row: open it in a new tab (Main decides).
    signal middleClicked(int row)

    readonly property int iconSize: Math.round(Tokens.rowHeight * 0.7)
    readonly property int emblemSize: Math.round(Tokens.rowHeight * 0.6)

    // Reserve room for a useful filename first. Each header and all its
    // cells share a single measurement, including in a split or zoomed pane.
    // TextMetrics emits advanceWidthChanged when the user changes zoom.
    TextMetrics { id: sizeSample; font: nameHeaderText.font; text: "≥ 999.9 MB" }
    TextMetrics { id: dateSample; font: nameHeaderText.font; text: "30/12/2026" }
    TextMetrics { id: kindSample; font: nameHeaderText.font; text: "document" }
    readonly property int sizeWidth: Math.ceil(sizeSample.advanceWidth) + Tokens.spaceLg * 2
    readonly property int dateWidth: Math.ceil(dateSample.advanceWidth) + Tokens.spaceXl * 2
    readonly property int kindWidth: Math.max(Math.ceil(kindSample.advanceWidth) + Tokens.spaceXl,
                                               Math.round(list.width * 0.12))
    readonly property real available: list.width - Tokens.rowPaddingX * 2
                                      - root.iconSize - Tokens.spaceLg * 2 - Tokens.fontBody * 15
    readonly property int nameWidth: Math.max(0, list.width - Tokens.rowPaddingX * 2
                                                 - kindCol.width - sizeCol.width - modCol.width)

    function pageDistance() { return Math.max(1, Math.floor(list.height / Tokens.rowHeight) - 1) }

    /// How far the list is scrolled, in pixels (qa).
    function scrollTop() { return Math.round(list.contentY - list.originY) }
    function scrollbarMetrics() { return { current: rowsScroll.geometry() } }
    function modifiedLabels() {
        const out = {}
        for (let i = 0; i < Math.min(list.count, 24); i++) {
            const row = list.itemAtIndex(i)
            if (row) out[root.model.entry_name(i)] = row.modifiedLabel
        }
        return out
    }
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

    function ensureCursorVisible() { list.positionViewAtIndex(model.cursor, ListView.Contain) }

    // Tell the model which rows are on screen, so details (size, date) are
    // read for what the user can see rather than for the whole folder.
    // Debounced: a fling reports once it slows, not on every frame.
    function reportRows() {
        if (!root.visible || !root.model || list.count === 0) return
        // Arithmetic, not indexAt(): at the very bottom indexAt() can miss
        // and answer -1, which read as "row 0" and fetched nothing.
        const first = Math.max(0, Math.floor((list.contentY - list.originY) / Tokens.rowHeight))
        root.model.want_rows(first, Math.ceil(list.height / Tokens.rowHeight) + 1)
    }
    Timer { id: rowsReport; interval: 40; onTriggered: root.reportRows() }
    onVisibleChanged: if (visible) rowsReport.restart()

    FileNameTip { id: nameTip }
    onDragActiveChanged: if (dragActive) nameTip.dismiss()
    // Keep the viewport on the same files after a sort, filter or live update.
    ViewportAnchor { view: list }

    /// Centre of the Name column header in window coordinates (qa clicks it).
    function nameHeaderPoint() {
        return header.mapToItem(null, Tokens.rowPaddingX * 3, header.height / 2)
    }
    /// The four header labels as drawn, for the qa probe (sort arrows).
    function headerTexts() {
        return [nameHeaderText.text, kindHeaderText.text, sizeHeaderText.text, modHeaderText.text]
    }

    /// Centre of each visible row by name, in window coordinates (qa).
    function rowPoints() {
        const out = {}
        if (!root.model) return out
        for (let i = 0; i < Math.min(list.count, 80); i++) {
            const it = list.itemAtIndex(i)
            if (!it) continue
            const p = it.mapToItem(null, Tokens.rowPaddingX * 4, it.height / 2)
            if (p.y > 0) out[root.model.entry_name(i)] = [Math.round(p.x), Math.round(p.y)]
        }
        return out
    }

    /// Where a keyboard-opened menu should appear, in window coordinates.
    function cursorAnchor() {
        const it = list.itemAtIndex(root.model ? root.model.cursor : -1)
        if (it) return it.mapToItem(null, Tokens.rowPaddingX * 3, it.height)
        return list.mapToItem(null, Tokens.rowPaddingX, 0)
    }

    Rectangle {
        anchors.fill: parent
        color: Tokens.background

        // Right-click on empty space: the folder's own menu. Declared first
        // so the rows, which sit above it, keep their clicks.
        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.RightButton
            onClicked: (mouse) => {
                const g = mapToItem(null, mouse.x, mouse.y)
                root.contextRequested(-1, g.x, g.y)
            }
        }

        Column {
            anchors.fill: parent

            // Column headers double as sort controls.
            Rectangle {
                id: header
                width: parent.width
                height: Tokens.controlHeight
                color: Tokens.backgroundDark

                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: Tokens.borderWidth
                    color: Tokens.withAlpha(Tokens.border, Tokens.borderAlpha)
                }

                Row {
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.rowPaddingX
                    anchors.rightMargin: Tokens.rowPaddingX

                    Item {
                        width: root.nameWidth
                        height: parent.height
                        Text {
                            textFormat: Text.PlainText
                            anchors.verticalCenter: parent.verticalCenter
                            id: nameHeaderText
                            width: parent.width
                            elide: Text.ElideRight
                            text: "Name" + ((root.model ? root.model.sort_field : "") === "name"
                                            ? ((root.model ? root.model.sort_ascending : true) ? " ▲" : " ▼") : "")
                            color: (root.model ? root.model.sort_field : "") === "name" ? Tokens.foregroundBright : Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                        MouseArea {
                            anchors.fill: parent
                            onClicked: root.model.set_sort("name")
                            cursorShape: Qt.PointingHandCursor
                        }
                        Accessible.role: Accessible.Button
                        Accessible.name: "Sort by name"
                        Accessible.onPressAction: root.model.set_sort("name")
                    }
                    Item {
                        id: kindCol
                        width: root.available >= root.sizeWidth + root.dateWidth + root.kindWidth ? root.kindWidth : 0
                        visible: width > 0
                        height: parent.height
                        Text {
                            textFormat: Text.PlainText
                            anchors.left: parent.left
                            anchors.verticalCenter: parent.verticalCenter
                            id: kindHeaderText
                            text: "Kind" + ((root.model ? root.model.sort_field : "") === "kind"
                                            ? ((root.model ? root.model.sort_ascending : true) ? " ▲" : " ▼") : "")
                            color: (root.model ? root.model.sort_field : "") === "kind" ? Tokens.foregroundBright : Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                        MouseArea {
                            anchors.fill: parent
                            onClicked: root.model.set_sort("kind")
                            cursorShape: Qt.PointingHandCursor
                        }
                        Accessible.role: Accessible.Button
                        Accessible.name: "Sort by kind"
                        Accessible.onPressAction: root.model.set_sort("kind")
                    }
                    Item {
                        id: sizeCol
                        width: root.available >= root.sizeWidth ? root.sizeWidth : 0
                        visible: width > 0
                        height: parent.height
                        Text {
                            textFormat: Text.PlainText
                            anchors.right: parent.right
                            anchors.rightMargin: modCol.visible ? Tokens.spaceLg : 0
                            anchors.verticalCenter: parent.verticalCenter
                            id: sizeHeaderText
                            text: "Size" + ((root.model ? root.model.sort_field : "") === "size"
                                            ? ((root.model ? root.model.sort_ascending : true) ? " ▲" : " ▼") : "")
                            color: (root.model ? root.model.sort_field : "") === "size" ? Tokens.foregroundBright : Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                        MouseArea {
                            anchors.fill: parent
                            onClicked: root.model.set_sort("size")
                            cursorShape: Qt.PointingHandCursor
                        }
                        Accessible.role: Accessible.Button
                        Accessible.name: "Sort by size"
                        Accessible.onPressAction: root.model.set_sort("size")
                    }
                    Item {
                        id: modCol
                        width: root.available >= root.sizeWidth + root.dateWidth ? root.dateWidth : 0
                        visible: width > 0
                        height: parent.height
                        Text {
                            textFormat: Text.PlainText
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            id: modHeaderText
                            text: "Modified" + ((root.model ? root.model.sort_field : "") === "modified"
                                            ? ((root.model ? root.model.sort_ascending : true) ? " ▲" : " ▼") : "")
                            color: (root.model ? root.model.sort_field : "") === "modified" ? Tokens.foregroundBright : Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                        MouseArea {
                            anchors.fill: parent
                            onClicked: root.model.set_sort("modified")
                            cursorShape: Qt.PointingHandCursor
                        }
                        Accessible.role: Accessible.Button
                        Accessible.name: "Sort by modified date"
                        Accessible.onPressAction: root.model.set_sort("modified")
                    }
                }
            }

            ListView {
                id: list
                width: parent.width
                height: parent.height - header.height
                model: root.visible ? root.model : null
                clip: true
                focus: true
                currentIndex: model ? root.model.cursor : -1
                // Keep the keyboard cursor visible without animating the view
                // under the user (reduced-motion friendly).
                highlightMoveDuration: 0
                // Recycle delegates: without this a six-figure directory
                // creates a QQuickItem per row and the GUI thread never
                // catches up with its own event queue.
                reuseItems: true
                // Only realise a screenful plus a little, never the whole
                // model, whatever its size.
                cacheBuffer: Math.round(Tokens.rowHeight * 12)
                boundsBehavior: Flickable.StopAtBounds
                // Keys belong to the window's handler; a view that took
                // focus must not quietly consume them (DESIGN §6.22).
                keyNavigationEnabled: false
                objectName: "rowsList"
                WheelScroll { view: list }
                onContentYChanged: { nameTip.dismiss(); rowsReport.restart() }
                onHeightChanged: rowsReport.restart()
                onCountChanged: rowsReport.restart()
                onCurrentIndexChanged: rowsReport.restart()

                delegate: Rectangle {
                    id: rowItem
                    property bool iconShown: rowIcon.visible
                    property alias modifiedLabel: modText.text
                    width: list.width
                    height: Tokens.rowHeight
                    readonly property color secondary: isSelected || rowItem.ListView.isCurrentItem
                                                       ? Tokens.foreground : Tokens.foregroundDim
                    // Three distinct states: selected (band), cursor (bar),
                    // hover. Selection and cursor are different things and
                    // must be separately visible.
                    color: isSelected
                           ? Tokens.withAlpha(Tokens.accent, 0.22)
                           : (rowItem.ListView.isCurrentItem
                              ? Tokens.withAlpha(Tokens.selectedBackground, Math.max(Tokens.selectedAlpha, 0.14))
                              : (hover.hovered ? Tokens.withAlpha(Tokens.foreground, 0.05) : "transparent"))

                    // Focus ring: visible keyboard focus, not colour alone.
                    Rectangle {
                        visible: rowItem.ListView.isCurrentItem
                        anchors.left: parent.left
                        width: Math.max(2, Tokens.borderWidth * 2)
                        height: parent.height
                        color: Tokens.accent
                    }

                    HoverHandler {
                        id: hover
                        onHoveredChanged: nameTip.hover(fileName, hovered && !root.dragActive)
                    }

                    Row {
                        anchors.fill: parent
                        anchors.leftMargin: Tokens.rowPaddingX
                        anchors.rightMargin: Tokens.rowPaddingX
                        spacing: 0

                        Item {
                            id: nameCell
                            objectName: "nameCell"
                            width: root.nameWidth
                            height: parent.height
                            readonly property real textSpace: Math.max(0, width - root.iconSize - Tokens.spaceLg * 2)
                            clip: width < root.iconSize
                            Row {
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: Tokens.spaceLg
                                // The drawn file icon (DESIGN §6.21).
                                FileIcon {
                                    id: rowIcon
                                    size: root.iconSize
                                    anchors.verticalCenter: parent.verticalCenter
                                    look: Tokens.iconLook(iconKey)
                                    opacity: clipMark === "cut" || isHidden ? 0.55 : 1
                                }
                                Text {
                                    textFormat: Text.PlainText
                                    id: fileName
                                    objectName: "fileName"
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: name
                                    // A cut row is dimmed: it is about to leave.
                                    color: clipMark === "cut" || isHidden ? Tokens.foregroundDim
                                                    : (isDir ? Tokens.foregroundBright : Tokens.foreground)
                                    font.family: Tokens.fontFamily
                                    font.pixelSize: Tokens.fontBody
                                    elide: Text.ElideMiddle
                                    maximumLineCount: 1
                                    width: Math.max(0, Math.min(implicitWidth, nameCell.textSpace
                                        - (badges.visible ? badges.width + Tokens.spaceLg : 0)))
                                }
                                Row {
                                    id: badges
                                    objectName: "nameBadges"
                                    anchors.verticalCenter: parent.verticalCenter
                                    spacing: Tokens.spaceMd
                                    // Even a heavily tagged link leaves a readable name.
                                    visible: width > 0 && width + Tokens.fontBody * 5 <= nameCell.textSpace
                                    // Colour tags (DESIGN §6.25).
                                    TagDots {
                                        anchors.verticalCenter: parent.verticalCenter
                                        keys: tagKeys
                                    }
                                    // Read-only, no access, mount point, link.
                                    Row {
                                        anchors.verticalCenter: parent.verticalCenter
                                        spacing: Tokens.spaceXs
                                        visible: emblems !== ""
                                        Repeater {
                                            model: emblems === "" ? [] : emblems.split(",")
                                            delegate: Emblem {
                                                required property string modelData
                                                kind: modelData
                                                size: root.emblemSize
                                                framed: false
                                            }
                                        }
                                    }
                                    // Copied / cut, after the name (Flea #169).
                                    Text {
                                        textFormat: Text.PlainText
                                        visible: clipMark !== ""
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: clipMark === "cut" ? qsTr("cut") : qsTr("copied")
                                        color: clipMark === "cut" ? Tokens.warn : Tokens.accent
                                        font.family: Tokens.fontFamily
                                        font.pixelSize: Tokens.fontCaption
                                    }
                                    Text {
                                        textFormat: Text.PlainText
                                        anchors.verticalCenter: parent.verticalCenter
                                        visible: isSymlink && !linkOk && nameCell.textSpace >= Tokens.fontBody * 18
                                        text: qsTr("(broken link)")
                                        color: Tokens.danger
                                        font.family: Tokens.fontFamily
                                        font.pixelSize: Tokens.fontCaption
                                    }
                                }
                            }
                        }
                        Text {
                            textFormat: Text.PlainText
                            id: kindText
                            objectName: "kindCell"
                            width: kindCol.width
                            visible: width > 0
                            anchors.verticalCenter: parent.verticalCenter
                            rightPadding: Tokens.spaceLg
                            text: typeText
                            color: rowItem.secondary
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                            elide: Text.ElideRight
                        }
                        Text {
                            textFormat: Text.PlainText
                            id: sizeText
                            objectName: "sizeCell"
                            width: sizeCol.width
                            visible: width > 0
                            horizontalAlignment: Text.AlignRight
                            rightPadding: modCol.visible ? Tokens.spaceLg : 0
                            anchors.verticalCenter: parent.verticalCenter
                            elide: Text.ElideRight
                            text: sizeText_
                            property string sizeText_: model.sizeText
                            color: rowItem.secondary
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                        Text {
                            textFormat: Text.PlainText
                            id: modText
                            objectName: "modCell"
                            width: modCol.width
                            visible: width > 0
                            horizontalAlignment: Text.AlignRight
                            anchors.verticalCenter: parent.verticalCenter
                            elide: Text.ElideRight
                            leftPadding: Tokens.spaceLg
                            text: modifiedText
                            color: rowItem.secondary
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                    }

                    // A drop target: any row can receive, but only a folder
                    // keeps the items — a drop onto a file goes to its
                    // containing folder (DESIGN.md §6.1), which the Rust
                    // planner decides, not this delegate.
                    Rectangle {
                        id: dropRing
                        anchors.fill: parent
                        color: "transparent"
                        border.width: visible ? Math.max(2, Tokens.borderWidth * 2) : 0
                        border.color: Tokens.accent
                        visible: root.dropRow === index && (root.dragActive || root.platformDrop)
                        z: 5
                    }

                    MouseArea {
                        id: rowMouse
                        anchors.fill: parent
                        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
                        // Without this, onPositionChanged does not fire while
                        // a button is held, so a drag is never detected.
                        preventStealing: true
                        // A drag starts only after the pointer has actually
                        // moved: a click must never become a file operation.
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
                            // Which row is under the pointer now?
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
                                // Right-clicking outside the selection acts on
                                // the clicked row instead of a stale set.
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

                    Accessible.role: Accessible.ListItem
                    Accessible.name: name + (isDir ? ", folder" : ", file")
                    Accessible.selectable: true
                    Accessible.selected: isSelected || rowItem.ListView.isCurrentItem
                }
            }
        }

        // Sibling of the ListView, not a child: a child would scroll with the
        // content and be clipped.
        ScrollIndicator {
            id: rowsScroll
            target: list
            onOffsetChanged: root.scrollObserved()
        }

        // Drag on empty space draws a selection band (Nautilus, Dolphin).
        RubberBand {
            id: rowsBand
            x: list.x; y: header.height
            width: list.width; height: list.height
            view: list
            model: root.model
            leadingGutter: Tokens.spaceXs
            cellWidth: list.width
            cellHeight: Tokens.rowHeight
            columns: 1
            onBandChanged: root.selectionTouched()
        }
        EmptyState {
            id: emptyState
            anchors.fill: rowsBand
            z: 2
            visible: list.count === 0
            model: root.model
            onRequested: (action) => root.emptyAction(action)
        }
    }

    Accessible.role: Accessible.List
    Accessible.name: "File list, rows view"
}
