import QtQuick
import com.gust.app

// Right-click menu.
//
// One page at a time; a submenu keeps the same anchor and focus.
//
// Opened by a right-click (on a row, or on empty space), by the Menu key, or
// by Shift+F10. Up/Down/Enter/Escape work while it is open, and a click
// anywhere else closes it without acting.
Item {
    id: root
    anchors.fill: parent
    visible: false
    z: 95

    /// [{label, hint, action, danger, enabled, children}] or {separator: true}
    property var items: []
    property var parentPage: null
    property int current: -1
    readonly property bool open: visible

    signal chosen(string action)
    /// Once per menu, after it is over: the action picked, after chosen()
    /// has run it, or "" when the menu was dismissed. closed() comes BEFORE
    /// chosen() (so an action may reopen the menu as a submenu); cleanup that
    /// must follow the action, such as releasing a right-drag, belongs here.
    signal finished(string action)
    signal highlightMoved()
    signal pageChanged()
    onCurrentChanged: {
        if (!visible) return
        reveal(current)
        highlightMoved()
    }

    /// Keep the scroll offset in range and the current entry inside the frame.
    function reveal(i) {
        let y = scroller.contentY
        if (i >= 0 && i < items.length) {
            let top = 0
            for (let k = 0; k < i; k++) top += items[k].separator ? sepH : rowH
            const bottom = top + rowH + 2 * padY
            if (top < y) y = top
            else if (bottom > y + menu.height) y = bottom - menu.height
        }
        scroller.contentY = Math.max(0, Math.min(y, menu.fullHeight - menu.height))
    }
    signal closed()

    readonly property real rowH: Tokens.rowHeight
    readonly property real sepH: Tokens.spaceSm * 2 + 1
    readonly property real padY: Tokens.spaceSm

    TextMetrics { id: labelMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontBody }
    TextMetrics { id: hintMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontSmall }

    function isPickable(i) {
        return i >= 0 && i < items.length && !items[i].separator && items[i].enabled !== false
    }
    function step(from, dir) {
        for (let n = 0, i = from; n < items.length; n++) {
            i = (i + dir + items.length) % items.length
            if (isPickable(i)) return i
        }
        return -1
    }

    /// Show `list` with its top-left corner at (px, py) in window
    /// coordinates, flipped or nudged so it always fits on screen.
    /// Where the last menu was opened (window coordinates), so a follow-on
    /// menu (Tag ▸ colours) opens in the same place.
    property point lastAt: Qt.point(0, 0)

    function popup(px, py, list) {
        lastAt = Qt.point(px, py)
        parentPage = null
        showPage(list, -1)
        visible = true
        keys.forceActiveFocus()
    }

    function hintFor(item) { return item.children ? "▸" : (item.hint || "") }

    function showPage(list, selected) {
        items = list
        let wl = 0, wh = 0, h = padY * 2
        for (let i = 0; i < list.length; i++) {
            if (list[i].separator) { h += sepH; continue }
            h += rowH
            labelMetrics.text = list[i].label
            wl = Math.max(wl, labelMetrics.advanceWidth)
            hintMetrics.text = hintFor(list[i])
            wh = Math.max(wh, hintMetrics.advanceWidth)
        }
        menu.preferredWidth = Math.ceil(Tokens.rowPaddingX * 2 + wl + (wh > 0 ? Tokens.spaceXxl * 2 + wh : 0))
        menu.fullHeight = Math.ceil(h)
        scroller.contentY = 0
        current = selected
        reveal(selected)
        hover.seen = false
        pageChanged()
    }

    function enterSubmenu(i) {
        if (!isPickable(i) || !items[i].children) return
        const children = items[i].children
        parentPage = { items: items, current: i }
        showPage(children, -1)
        current = step(-1, 1)
    }

    function leaveSubmenu() {
        if (!parentPage) return
        const saved = parentPage
        parentPage = null
        showPage(saved.items, saved.current)
    }

    function refreshRoot(list) {
        const page = parentPage || { items: items, current: current }
        const picked = page.items[page.current]
        const index = picked ? list.findIndex(item => item.action === picked.action) : -1
        if (parentPage) parentPage = { items: list, current: index }
        else showPage(list, index)
    }

    function horizontalEdges() { return [menu.x, menu.x + menu.width] }

    /// Centre of each entry by label, in window coordinates (qa).
    function itemPoints() {
        const out = {}
        for (let i = 0; i < menuRepeater.count; i++) {
            const it = menuRepeater.itemAt(i)
            if (!it || items[i].separator) continue
            const p = it.mapToItem(null, it.width / 2, it.height / 2)
            out[items[i].label] = [Math.round(p.x), Math.round(p.y)]
        }
        return out
    }

    property bool picking: false
    /// True while a picked entry is being carried out: from before the menu
    /// closes until its action and finished() have run. The window keeps rows
    /// still through it, so the action resolves the rows the menu was opened
    /// on, not a re-sort or re-filter that was waiting for the menu to go.
    property bool dispatching: false
    function close() {
        if (!visible) return
        visible = false
        items = []
        parentPage = null
        closed()
        if (!picking) finished("")
    }

    function pick(i) {
        if (!isPickable(i)) return
        if (items[i].children) { enterSubmenu(i); return }
        const a = items[i].action
        dispatching = true
        picking = true
        close()
        picking = false
        chosen(a)
        finished(a)
        dispatching = false
    }

    // Anything outside the menu dismisses it and does nothing else: a click
    // meant to close a menu must never also select or open a file.
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        onPressed: root.close()
        onWheel: (wheel) => {
            wheel.accepted = true
            root.close()
        }
    }

    // Track motion in window coordinates. A row moving under a parked
    // pointer during scrolling or resizing must preserve keyboard selection.
    HoverHandler {
        id: hover
        property bool seen: false
        property point lastPosition
        onPointChanged: {
            const p = point.position
            if (seen && Math.abs(p.x - lastPosition.x) + Math.abs(p.y - lastPosition.y) < 3) return
            lastPosition = p
            if (!seen) { seen = true; return }
            const local = entries.mapFromItem(root, p)
            const entry = scroller.contains(scroller.mapFromItem(root, p)) ? entries.childAt(local.x, local.y) : null
            root.current = entry && root.isPickable(entry.index) ? entry.index : -1
        }
    }

    Item {
        id: keys
        focus: true
        Keys.onPressed: (event) => {
            if (event.key === Qt.Key_Down) { root.current = root.step(root.current, 1) }
            else if (event.key === Qt.Key_Up) {
                root.current = root.step(root.current < 0 ? 0 : root.current, -1)
            }
            else if (event.key === Qt.Key_Home) { root.current = root.step(-1, 1) }
            else if (event.key === Qt.Key_End) { root.current = root.step(0, -1) }
            else if (event.key === Qt.Key_Right) { root.enterSubmenu(root.current) }
            else if (event.key === Qt.Key_Left) { root.leaveSubmenu() }
            else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter
                     || event.key === Qt.Key_Space) { root.pick(root.current) }
            else if (event.key === Qt.Key_Escape || event.key === Qt.Key_Menu
                     || (event.key === Qt.Key_F10 && (event.modifiers & Qt.ShiftModifier))) {
                root.close()
            }
            event.accepted = true
        }
    }

    Rectangle {
        id: menu
        objectName: "contextMenu"
        property real preferredWidth: 0
        width: Math.min(preferredWidth, Math.max(0, root.width - 2 * Tokens.spaceSm))
        x: Math.max(Tokens.spaceSm, Math.min(root.lastAt.x, root.width - width - Tokens.spaceSm))
        color: Tokens.menuBackground
        border.width: Math.max(1, Tokens.borderWidth)
        border.color: Tokens.border
        radius: Tokens.radius
        /// The height every entry needs; `height` is capped to the window.
        property real fullHeight: 0
        height: Math.min(fullHeight, Math.max(0, root.height - 2 * Tokens.spaceSm))
        // Prefer to open below the anchor. A resize can put even the anchor
        // outside the window, so clamp the flipped position at both edges.
        readonly property real maxY: root.height - height - Tokens.spaceSm
        y: Math.max(Tokens.spaceSm, root.lastAt.y <= maxY ? root.lastAt.y
                                                          : Math.min(root.lastAt.y - height, maxY))
        readonly property bool scrolls: fullHeight > height

        // Clicks inside the frame but between rows must not fall through
        // to the dismiss area.
        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.AllButtons
            // At a scroll limit the Flickable passes on further wheel ticks.
            onWheel: (wheel) => { wheel.accepted = true }
        }

        Flickable {
            id: scroller
            objectName: "contextMenuScroller"
            anchors.fill: parent
            anchors.topMargin: Math.max(1, Tokens.borderWidth)
            anchors.bottomMargin: Math.max(1, Tokens.borderWidth)
            contentWidth: width
            contentHeight: menu.fullHeight - Math.max(1, Tokens.borderWidth) * 2
            interactive: menu.scrolls
            boundsBehavior: Flickable.StopAtBounds
            clip: menu.scrolls
            onHeightChanged: if (root.visible) root.reveal(root.current)

        Column {
            id: entries
            y: root.padY - Math.max(1, Tokens.borderWidth)
            width: parent.width

            Repeater {
                id: menuRepeater
                model: root.items
                delegate: Item {
                    id: entry
                    required property var modelData
                    required property int index
                    width: menu.width
                    height: modelData.separator ? root.sepH : root.rowH
                    readonly property real textBudget: Math.max(0, width - 2 * Tokens.rowPaddingX
                                                                - (shortcut.text ? Tokens.spaceSm : 0))

                    Rectangle {
                        visible: modelData.separator === true
                        anchors.verticalCenter: parent.verticalCenter
                        x: Tokens.spaceSm
                        width: parent.width - Tokens.spaceSm * 2
                        height: 1
                        color: Tokens.withAlpha(Tokens.border, 0.6)
                    }

                    Rectangle {
                        visible: !modelData.separator
                        anchors.fill: parent
                        anchors.leftMargin: Math.max(1, Tokens.borderWidth)
                        anchors.rightMargin: Math.max(1, Tokens.borderWidth)
                        color: index === root.current && root.isPickable(index)
                               ? Tokens.withAlpha(Tokens.selectedBackground, Math.max(Tokens.selectedAlpha, 0.16))
                               : "transparent"
                        // The current entry also gets the list's accent bar:
                        // a pale fill alone vanished on light themes.
                        Rectangle {
                            visible: index === root.current && root.isPickable(index)
                            width: Math.max(2, Tokens.borderWidth * 2)
                            height: parent.height
                            color: Tokens.accent
                        }
                    }

                    Text {
                        id: entryLabel
                        objectName: "menuLabel"
                        textFormat: Text.PlainText
                        visible: !modelData.separator
                        anchors.verticalCenter: parent.verticalCenter
                        x: Tokens.rowPaddingX
                        width: entry.textBudget - shortcut.width
                        elide: Text.ElideRight
                        text: modelData.label || ""
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontBody
                        color: modelData.enabled === false ? Tokens.foregroundDim
                             : modelData.danger ? Tokens.danger
                             : index === root.current ? Tokens.foregroundBright
                             : Tokens.foreground
                    }
                    Text {
                        id: shortcut
                        objectName: "menuShortcut"
                        textFormat: Text.PlainText
                        visible: !modelData.separator && text !== ""
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: parent.right
                        anchors.rightMargin: Tokens.rowPaddingX
                        // Share a crowded row. A short action or shortcut leaves
                        // its unused space to the other column.
                        width: Math.min(implicitWidth, Math.max(entry.textBudget / 2,
                                                               entry.textBudget - entryLabel.implicitWidth))
                        horizontalAlignment: Text.AlignRight
                        elide: Text.ElideRight
                        text: modelData.children ? "▸" : (modelData.hint || "")
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                        color: Tokens.foregroundDim
                    }

                    MouseArea {
                        visible: !modelData.separator
                        anchors.fill: parent
                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                        onClicked: root.pick(index)
                    }

                    Accessible.role: modelData.separator ? Accessible.Separator : Accessible.MenuItem
                    Accessible.name: modelData.label || ""
                }
            }
        }
        }

        // More above or below: a thin bar at the edge that has it.
        Rectangle {
            visible: menu.scrolls && !scroller.atYBeginning
            anchors.top: parent.top
            x: Tokens.spaceSm
            width: parent.width - Tokens.spaceSm * 2
            height: Math.max(2, Tokens.borderWidth * 2)
            color: Tokens.accent
        }
        Rectangle {
            visible: menu.scrolls && !scroller.atYEnd
            anchors.bottom: parent.bottom
            x: Tokens.spaceSm
            width: parent.width - Tokens.spaceSm * 2
            height: Math.max(2, Tokens.borderWidth * 2)
            color: Tokens.accent
        }
    }
}
