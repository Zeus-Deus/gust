// One pane: the three views over a single tab's model.
//
// Extracted so a second pane is a second instance rather than a second copy
// of ninety lines. The pane knows nothing about tabs, panes or the window —
// it shows a model in a view mode and reports what the user did. Everything
// that needs window state (status text, alerts, QA dumps) leaves as a signal.

import QtQuick
import com.gust.app

Item {
    id: pane

    /// The model this pane is currently showing. May be null for the frames
    /// between tab rebuilds; every binding below tolerates that.
    property var model: null
    /// "rows" | "grid" | "columns" (Browse) — what this pane shows.
    property string viewMode: "rows"
    /// A plain click selects as well as moving the cursor (folder dialogs).
    property bool clickSelects: false
    /// Whether a drop should move rather than copy (the window decides).
    property bool dropAsMove: false

    signal activated(int row)
    signal emptyAction(string action)
    signal selectionTouched()
    signal emptied()
    signal scrollObserved()
    /// Nothing has been chosen here yet, so no view marks the cursor.
    property bool quiet: false
    /// The drive this folder is the top of, or null.
    property var drive: null
    property var pinnedPaths: []
    signal tagToggled(int number)
    signal pinToggled()
    signal dragBegan()
    signal dropPreview(string text)
    signal dropFailed(var owner, string message)
    signal dropDone(var owner)
    /// Right-click or Menu key: row -1 means the folder itself. x/y are in
    /// window coordinates.
    signal contextRequested(int row, real x, real y)
    signal openInNewTab(int row)
    /// A right-button drag was released: offer Copy, Move or Link here.
    signal dropMenu(int row, real x, real y)
    /// A single folder was dropped on the right-edge strip: show it in a
    /// second pane (DESIGN §6.7). `target` is "token:" + its raw path token.
    signal openInSplit(string target, string label)

    /// Whether the right-edge strip is offered. The window allows it only
    /// while there is one pane, so a drop on the other pane always stays a
    /// copy or move.
    property bool canEdgeSplit: false
    /// The folder being dragged, when the drag is exactly one folder, as
    /// "token:" + its raw path token (never its display path).
    property string dragFolder: ""
    property string dragFolderName: ""
    /// The pointer is over the strip right now.
    property bool overEdge: false
    /// A drag from this pane is in flight, inside the window or handed to
    /// another application. Rows must not move under it (Main's live hold).
    readonly property bool dragActive: rowsView.dragActive || gridView.dragActive
                                       || columnsView.dragActive || outward.Drag.active
    /// A selection band is being drawn: its rectangle maps to rows by
    /// position, so they must not move until the button is let go.
    readonly property bool bandActive: rowsView.bandActive || gridView.bandActive || columnsView.bandActive
    readonly property real edgeWidth: Math.round(Math.max(Tokens.rowHeight * 4, pane.width * 0.12))

    /// The view the user is looking at, for focus and page-step maths.
    function currentView() {
        return viewMode === "grid" ? gridView
             : viewMode === "columns" ? columnsView
             : rowsView
    }
    /// How many items a Down key should skip in grid mode; 1 elsewhere.
    function pageStep() {
        return viewMode === "grid" ? gridView.columns() : 1
    }
    function focusList() { currentView().forceActiveFocus() }
    /// What the drag preview shows while it is up, else "" (qa).
    function ghostName() { return ghost.visible ? ghost.name : "" }
    function cursorAnchor() { return currentView().cursorAnchor() }
    function nameHeaderPoint() {
        const v = currentView()
        return v.nameHeaderPoint ? v.nameHeaderPoint() : null
    }
    function headerTexts() {
        const v = currentView()
        return v.headerTexts ? v.headerTexts() : []
    }

    RowsView {
        id: rowsView
        quiet: pane.quiet
        clickSelects: pane.clickSelects
        anchors.fill: parent
        visible: pane.viewMode === "rows"
        model: pane.model
        onActivated: (r) => pane.activated(r)
        onEmptyAction: (action) => pane.emptyAction(action)
        onSelectionTouched: pane.selectionTouched()
        onEmptied: pane.emptied()
        onScrollObserved: pane.scrollObserved()
        onDragStarted: (r) => pane.startDrag(rowsView, r)
        // Say what a drop would do BEFORE the button is released, so the
        // operation and destination are never a surprise.
        onDropMovedOver: (r) => {
            if (!pane.model) return
            const t = rowsView.dragRight ? qsTr("Release for Copy, Move or Link")
                                    : pane.model.drag_preview(r, pane.dragMode(rowsView))
            ghost.action = t
            pane.dropPreview(t)
        }
        onDropReleased: (r) => pane.finishDrop(r)
        onDropMenuRequested: (r, x, y) => pane.requestDropMenu(r, x, y)
        onDragMovedTo: (x, y) => { ghost.follow(rowsView, x, y); pane.trackEdge(rowsView, x, y); pane.maybeHandOff(rowsView, x, y) }
        onContextRequested: (r, x, y) => pane.contextRequested(r, x, y)
        onMiddleClicked: (r) => pane.openInNewTab(r)
    }

    IconGridView {
        id: gridView
        quiet: pane.quiet
        listed: pane.look === "mixed"
        drive: pane.drive
        clickSelects: pane.clickSelects
        anchors.fill: parent
        visible: pane.viewMode === "grid"
        model: pane.model
        onActivated: (r) => pane.activated(r)
        onEmptyAction: (action) => pane.emptyAction(action)
        onSelectionTouched: pane.selectionTouched()
        onEmptied: pane.emptied()
        onDragStarted: (r) => pane.startDrag(gridView, r)
        onDropMovedOver: (r) => {
            if (!pane.model) return
            const t = gridView.dragRight ? qsTr("Release for Copy, Move or Link")
                                    : pane.model.drag_preview(r, pane.dragMode(gridView))
            ghost.action = t
            pane.dropPreview(t)
        }
        onDropReleased: (r) => pane.finishDrop(r)
        onDropMenuRequested: (r, x, y) => pane.requestDropMenu(r, x, y)
        onDragMovedTo: (x, y) => { ghost.follow(gridView, x, y); pane.trackEdge(gridView, x, y); pane.maybeHandOff(gridView, x, y) }
        onContextRequested: (r, x, y) => pane.contextRequested(r, x, y)
        onMiddleClicked: (r) => pane.openInNewTab(r)
    }

    /// Browse: how a previewed folder is drawn, and the list's width.
    property string look: "grid"
    property real browseWidth: 0
    signal browseDragged(real width, bool done)
    signal browseReset()
    ColumnsView {
        id: columnsView
        tiles: pane.look !== "rows"
        listed: pane.look === "mixed"
        drive: pane.drive
        pinnedPaths: pane.pinnedPaths
        onTagToggled: (number) => pane.tagToggled(number)
        onPinToggled: pane.pinToggled()
        columnWidth: pane.browseWidth
        onColumnDragged: (width, done) => pane.browseDragged(width, done)
        onColumnReset: pane.browseReset()
        clickSelects: pane.clickSelects
        anchors.fill: parent
        visible: pane.viewMode === "columns"
        model: pane.model
        onActivated: (r) => pane.activated(r)
        onEmptyAction: (action) => pane.emptyAction(action)
        onSelectionTouched: pane.selectionTouched()
        onEmptied: pane.emptied()
        onScrollObserved: pane.scrollObserved()
        onDragStarted: (r) => pane.startDrag(columnsView, r)
        onDropMovedOver: (r) => {
            if (!pane.model) return
            const t = columnsView.dragRight ? qsTr("Release for Copy, Move or Link")
                                    : pane.model.drag_preview(r, pane.dragMode(columnsView))
            ghost.action = t
            pane.dropPreview(t)
        }
        onDropReleased: (r) => pane.finishDrop(r)
        onDropMenuRequested: (r, x, y) => pane.requestDropMenu(r, x, y)
        onDragMovedTo: (x, y) => { ghost.follow(columnsView, x, y); pane.trackEdge(columnsView, x, y); pane.maybeHandOff(columnsView, x, y) }
        onContextRequested: (r, x, y) => pane.contextRequested(r, x, y)
        onMiddleClicked: (r) => pane.openInNewTab(r)
    }

    /// Admit a drag the view has detected. While a selection the user just
    /// made is still being applied the drag would carry the previous one, so
    /// it does not start at all: no drag state, no ghost, nothing handed to
    /// the model, and the same refusal Gust gives elsewhere (DESIGN §2.2.1).
    function startDrag(view, row) {
        if (!pane.model) return
        if (pane.model.selection_pending) {
            pane.dropFailed(pane.model, qsTr("Selection is still being applied; wait and try again."))
            return
        }
        view.dragActive = true
        pane.model.drag_begin(row)
        pane.beginEdge(row)
        outward.handedOff = false
        ghost.begin(row)
        pane.dragBegan()
    }

    /// A drop is an ordinary copy or move through the same engine as any
    /// other (DESIGN §6.1). A refusal is reported, never swallowed.
    function requestDropMenu(row, x, y) {
        if (outward.handedOff) { outward.handedOff = false; return }
        if (pane.takeEdgeDrop()) return
        pane.dropMenu(row, x, y)
    }

    // --- a folder dropped on the right edge opens beside -----------------
    //
    // While there is one pane, dragging exactly one folder shows a strip on
    // the right edge; releasing there opens that folder in a second pane
    // instead of moving it anywhere. Narrow on purpose: the rest of the view
    // keeps meaning "drop into this folder".
    function beginEdge(row) {
        pane.overEdge = false
        const one = !!pane.model && pane.model.drag_count() === 1 && pane.model.is_dir(row)
        const token = one ? pane.model.entry_token(row) : ""
        pane.dragFolder = token !== "" ? "token:" + token : ""
        pane.dragFolderName = one ? pane.model.entry_name(row) : ""
    }
    function trackEdge(view, x, y) {
        if (!pane.canEdgeSplit || pane.dragFolder === "") return
        const p = view.mapToItem(pane, x, y)
        const over = p.x >= pane.width - pane.edgeWidth && p.x < pane.width
                     && p.y >= 0 && p.y < pane.height
        if (over) {
            // Over the strip no folder in the view takes the drop.
            view.dropRow = -1
            const t = qsTr("Release to open %1 in a new pane").arg(pane.dragFolderName)
            ghost.action = t
            pane.dropPreview(t)
        }
        // Off the strip, the view's own move has already said what a drop does.
        pane.overEdge = over
    }
    /// A release over the strip: open the folder beside, move nothing.
    function takeEdgeDrop() {
        const target = pane.overEdge ? pane.dragFolder : ""
        pane.overEdge = false
        pane.dragFolder = ""
        if (target === "") return false
        if (pane.model) pane.model.drag_end()
        pane.dropPreview("")
        pane.openInSplit(target, pane.dragFolderName)
        return true
    }
    function rowPoints() {
        const v = currentView()
        return v.rowPoints ? v.rowPoints() : ({})
    }
    /// Columns view only (qa): its parsed side response, and click points for
    /// the parent/preview entries by token. Null in Rows and Grid.
    function columnsSide() { return viewMode === "columns" ? columnsView.side : null }
    function columnsPreviewPoints() {
        return viewMode === "columns" ? columnsView.columnsPreviewPoints() : null
    }
    /// How far the list is scrolled, in pixels (qa).
    function scrollTop() {
        const v = currentView()
        return v.scrollTop ? v.scrollTop() : -1
    }
    /// Per visible row: name, icon key, emblems, resolved URL and whether
    /// the delegate is drawing the icon (qa).
    function iconInfo() {
        const v = currentView()
        return v.iconInfo ? v.iconInfo() : []
    }

    /// What a release does (DESIGN §6.1): 0 = what suits where it lands
    /// (Move on the same drive, Copy onto another), 1 = Copy (Ctrl),
    /// 2 = Move (Shift).
    function dragMode(view) {
        if (view.dragMods & Qt.ShiftModifier) return 2
        if (view.dragMods & Qt.ControlModifier) return 1
        return pane.dropAsMove ? 2 : 0
    }
    function finishDrop(row) {
        if (!pane.model) return
        if (outward.handedOff) { outward.handedOff = false; return }
        if (pane.takeEdgeDrop()) return
        pane.dragFolder = ""
        const err = pane.model.drag_drop_on_row(row, pane.dragMode(pane.currentView()))
        pane.model.drag_end()
        if (err !== "") pane.dropFailed(pane.model, err)
        else pane.dropDone(pane.model)
    }

    // --- what is being dragged, under the pointer --------------------------
    //
    // A held file follows the pointer: its icon, its name and how many
    // items travel with it, so a drag is unmistakable before anything is
    // dropped. Drawn above the views; it never takes the mouse.
    // Where to let go: a line on the right edge while a folder is held.
    // Only a line, not a box — the area that lights up on hover is the
    // pane itself (Main's snap preview), and a second rectangle of another
    // size would contradict it.
    Rectangle {
        id: edgeLine
        z: 50
        enabled: false
        visible: pane.canEdgeSplit && pane.dragFolder !== ""
                 && pane.currentView().dragActive && !outward.handedOff && !pane.overEdge
        anchors.right: parent.right
        width: Math.max(2, Tokens.borderWidth * 2)
        height: pane.height
        color: Tokens.accent
    }

    MouseArea {
        // Keep the last frame in place during a search, but don't allow a
        // mouse gesture to open, move or select a row from the old query.
        anchors.fill: parent
        visible: !!pane.model && !!pane.model.find_pending
        acceptedButtons: Qt.AllButtons
        cursorShape: Qt.BusyCursor
    }

    // The header and filter show the request before the rows catch up
    // (DESIGN §2.2.1). Only show a progress label after a short delay.
    Rectangle {
        id: pendingMark
        objectName: "pendingMark"
        readonly property string words: {
            const m = pane.model
            if (!m) return ""
            const parts = []
            if (m.sort_pending) parts.push(qsTr("Sorting…"))
            if (m.filter_pending) parts.push(qsTr("Filtering…"))
            if (m.selection_pending) parts.push(qsTr("Updating selection…"))
            return parts.join("  ·  ")
        }
        property bool due: false
        onWordsChanged: {
            if (words === "") {
                pendingDelay.stop()
                due = false
            } else if (!due && !pendingDelay.running) {
                pendingDelay.start()
            }
        }
        Timer {
            id: pendingDelay
            interval: Tokens.animFast
            onTriggered: pendingMark.due = pendingMark.words !== ""
        }
        z: 40
        enabled: false
        visible: due && words !== ""
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: Tokens.spaceLg
        width: pendingText.implicitWidth + Tokens.spaceLg * 2
        height: pendingText.implicitHeight + Tokens.spaceSm * 2
        radius: Tokens.radius
        color: Tokens.background
        border.width: Tokens.borderWidth
        border.color: Tokens.line
        Text {
            id: pendingText
            anchors.centerIn: parent
            text: pendingMark.words
            color: Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontCaption
            textFormat: Text.PlainText
        }
        Accessible.role: Accessible.StatusBar
        Accessible.name: pendingMark.words
        Accessible.ignored: !pendingMark.visible
    }

    Rectangle {
        id: ghost
        objectName: "dragGhost"
        z: 100
        // Over the edge strip the window's snap preview names the folder.
        visible: pane.currentView().dragActive && !outward.handedOff && !pane.overEdge
        enabled: false
        property string name: ""
        property string look: ""
        property int count: 0
        /// What releasing here would do: "Move 1 item to inbox".
        property string action: ""
        function begin(row) {
            ghost.action = ""
            if (!pane.model) return
            ghost.name = pane.model.entry_name(row)
            ghost.look = Tokens.iconLook(pane.model.entry_icon_key(row))
            ghost.count = pane.model.drag_count()
        }
        function follow(view, x, y) {
            const p = view.mapToItem(pane, x, y)
            // Below-right of the pointer, so the drop target stays visible.
            ghost.x = Math.min(p.x + Tokens.spaceLg, pane.width - ghost.width)
            ghost.y = Math.min(p.y + Tokens.spaceLg, pane.height - ghost.height)
        }
        width: ghostRow.implicitWidth + Tokens.spaceLg * 2
        height: ghostRow.implicitHeight + Tokens.spaceSm * 2
        radius: Tokens.radius
        color: Tokens.withAlpha(Tokens.backgroundDark, 0.92)
        border.width: Math.max(1, Tokens.borderWidth)
        border.color: Tokens.accent
        Row {
            id: ghostRow
            anchors.centerIn: parent
            spacing: Tokens.spaceSm
            FileIcon {
                size: Tokens.rowHeight * 0.8
                look: ghost.look
                anchors.verticalCenter: parent.verticalCenter
            }
            Column {
                anchors.verticalCenter: parent.verticalCenter
                Text {
                    text: ghost.count > 1 ? qsTr("%1 items").arg(ghost.count) : ghost.name
                    color: Tokens.foregroundBright
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    width: Math.min(implicitWidth, Tokens.rowHeight * 10)
                }
                // Move or Copy, and where: known before the button is let go.
                Text {
                    visible: ghost.action !== ""
                    text: ghost.action
                    color: ghost.action.indexOf("Move") === 0 ? Tokens.accent : Tokens.foregroundDim
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontCaption
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    width: Math.min(implicitWidth, Tokens.rowHeight * 10)
                }
            }
        }
    }

    // --- dragging OUT to other applications ------------------------------
    //
    // Inside Gust a drag is Gust's own gesture (it previews what a drop
    // will do). When the pointer leaves the pane while dragging, the same
    // payload is handed to the compositor as a real drag with the standard
    // text/uri-list and GNOME types, so a browser upload box, a chat app, an
    // editor or another file manager can take it. The receiving app decides
    // what to do; Gust never deletes a source because of an outside drop.
    signal handedOff()
    function maybeHandOff(viewItem, x, y) {
        if (outward.handedOff || !pane.model) return
        const p = viewItem.mapToItem(pane, x, y)
        if (p.x >= 0 && p.y >= 0 && p.x < pane.width && p.y < pane.height) return
        let m = null
        try { m = JSON.parse(pane.model.drag_mime_json()) } catch (e) { m = null }
        if (!m || m.uris === "") return
        // Ctrl or Shift held as the drag leaves decides what another Gust
        // window does with it, as it would here (D60).
        const mode = pane.dragMode(viewItem)
        outward.transferMode = mode
        outward.handedOff = true
        pane.overEdge = false
        pane.dragFolder = ""
        rowsView.dragActive = false
        gridView.dragActive = false
        columnsView.dragActive = false
        outward.Drag.mimeData = {
            "text/uri-list": m.uris,
            "text/plain": m.text,
            "x-special/gnome-copied-files": m.gnome,
            // Marks the drag as Gust's own for another Gust window:
            // "gust\n<mode>\n<uris>". Other applications ignore the type.
            // It carries the files itself: Qt fetches a uri list through the
            // desktop's documents portal, and gets none where that is off.
            "application/x-gust-drag": "gust\n" + mode + "\n" + m.uris
        }
        // Offer Move only when the user asked for it (Shift); otherwise a
        // drop in another application is a copy and the original stays.
        outward.Drag.proposedAction = mode === 2 ? Qt.MoveAction : Qt.CopyAction
        outward.Drag.active = true
        pane.handedOff()
    }
    Item {
        id: outward
        // The sidebar and the path bar take Gust's own drag by this name;
        // a drop from another application never carries it.
        objectName: "gustDragProxy"
        property bool handedOff: false
        /// The model the drag came from, for drop targets outside the view.
        readonly property var paneModel: pane.model
        /// The modifier choice captured when the drag leaves its view.
        property int transferMode: 0
        width: 1; height: 1
        Drag.dragType: Drag.Automatic
        Drag.supportedActions: Qt.CopyAction | Qt.MoveAction
        Drag.proposedAction: Qt.CopyAction
        Drag.onDragFinished: (action) => {
            outward.Drag.active = false
            outward.handedOff = false
            if (pane.model) pane.model.drag_end()
        }
    }

    /// The model a drag came from when it is Gust's own, else null.
    function gustSource(d) {
        return d && d.source && d.source.objectName === "gustDragProxy" ? d.source.paneModel : null
    }
    function gustMode(d) {
        return pane.gustSource(d) ? d.source.transferMode : 0
    }
    /// The folder a drop on `row` lands in, that folder or this one, as its
    /// raw path token: for Gust's own drags arriving from the other pane.
    function folderTokenAt(row) {
        if (!pane.model) return ""
        return row >= 0 && pane.model.is_dir(row) ? pane.model.entry_token(row) : pane.model.location_token()
    }

    // --- dropping IN from other windows and applications ----------------
    //
    // Files dragged from another Gust window, a browser download bar,
    // another file manager or a chat app land here as text/uri-list and go
    // through the same planner and engine as Gust's own drops. Another Gust
    // window's drag follows the same rule as a drop inside one (D60: Move on
    // one drive, Copy across; Ctrl copies, Shift moves). Anything else
    // copies. The folder under the pointer is ringed, and the hint strip
    // says what releasing will do, before anything happens.
    /// The view whose folder ring a platform drag is lighting.
    function setDropRing(row) {
        for (const v of [rowsView, gridView, columnsView]) {
            v.platformDrop = row >= -1 && v === pane.currentView()
            v.dropRow = v === pane.currentView() ? row : -1
        }
    }
    function clearDropRing() {
        for (const v of [rowsView, gridView, columnsView]) { v.platformDrop = false; v.dropRow = -1 }
    }
    DropArea {
        id: inbound
        anchors.fill: parent
        keys: ["text/uri-list"]
        /// The drag in flight, read once when it enters (qa reads them too).
        property string uris: ""
        property bool fromGust: false
        property int mode: 0
        function read(d) {
            inbound.uris = d.urls.length > 0 ? d.urls.map(u => u.toString()).join("\r\n") + "\r\n"
                                             : (d.getDataAsString("text/uri-list") || "")
            const mark = d.formats.indexOf("application/x-gust-drag") >= 0
                         ? (d.getDataAsString("application/x-gust-drag") || "") : ""
            inbound.fromGust = mark.indexOf("gust\n") === 0
            const lines = mark.split("\n")
            inbound.mode = inbound.fromGust ? (parseInt(lines[1]) || 0) : 0
            if (inbound.fromGust && lines.length > 2) inbound.uris = lines.slice(2).join("\n")
        }
        onEntered: (drag) => {
            drag.accept(Qt.CopyAction)
            if (!pane.model || pane.gustSource(drag)) return
            pane.model.drop_enter()
            inbound.read(drag)
        }
        onExited: {
            pane.clearDropRing()
            pane.dropPreview("")
        }
        onPositionChanged: (drag) => {
            if (!pane.model) return
            const row = pane.currentView().rowAt ? pane.currentView().rowAt(drag.x, drag.y) : -1
            const src = pane.gustSource(drag)
            if (src) {
                pane.dropPreview(src === pane.model ? pane.model.drag_preview(row, pane.gustMode(drag))
                                 : src.drag_preview_into_token(pane.folderTokenAt(row), pane.gustMode(drag)))
                return
            }
            // Ring the folder that would receive the drop.
            pane.setDropRing(row >= 0 && pane.model.is_dir(row) ? row : -1)
            const t = pane.model.uri_preview(row, "", inbound.uris, inbound.mode, inbound.fromGust)
            pane.dropPreview(t)
        }
        onDropped: (drop) => {
            pane.clearDropRing()
            if (!pane.model) return
            // Gust's own drag that left the view and came back, or came
            // from the other pane: the same planner as a drop in the list
            // (Move on one drive, Copy across), not an outside paste.
            const src = pane.gustSource(drop)
            if (src) {
                const row = pane.currentView().rowAt ? pane.currentView().rowAt(drop.x, drop.y) : -1
                drop.accept(Qt.CopyAction)
                const e = src === pane.model ? pane.model.drag_drop_on_row(row, pane.gustMode(drop))
                                             : src.drag_drop_into_token(pane.folderTokenAt(row), pane.gustMode(drop))
                if (e !== "") pane.dropFailed(src, e)
                else pane.dropDone(src)
                return
            }
            inbound.read(drop)
            const row = pane.currentView().rowAt ? pane.currentView().rowAt(drop.x, drop.y) : -1
            // The receiver does the move itself (journaled, undoable); the
            // source never deletes anything because of a drop.
            drop.accept(Qt.CopyAction)
            // Another Qt or GTK app may offer its files only through the
            // documents portal, which Omarchy keeps off: nothing arrives.
            const err = inbound.uris.trim() === "" ? qsTr("The other app's files did not arrive. Copy and paste them instead.")
                      : pane.model.uri_drop(row, "", inbound.uris, inbound.mode, inbound.fromGust)
            if (err !== "") pane.dropFailed(pane.model, err)
            else pane.dropDone(pane.model)
        }
    }
}
