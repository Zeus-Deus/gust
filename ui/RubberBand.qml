import QtQuick
import com.gust.app

// Rubber-band select over a list or grid. Sits ABOVE the view but claims a
// press only on empty space: a press on an item is refused and falls through
// to the item (click, double-click, drag-to-move stay exactly as they were).
// Wheel and hover are never taken, so scrolling and hover highlights work.
MouseArea {
    id: band
    acceptedButtons: Qt.LeftButton
    preventStealing: true
    clip: dragging

    /// The Flickable (ListView or GridView) being banded.
    property var view: null
    property var model: null
    /// Item size in content coordinates, and items per row (1 for a list).
    property real cellWidth: 1
    property real cellHeight: 1
    property int columns: 1
    property real leadingGutter: 0
    /// How far the view starts to the right of this area.
    property real inset: 0
    /// For items of different sizes: (x1, y1, x2, y2) in content coordinates
    /// to the rows touched, as [from, to, …]. Null when all are one size.
    property var rangesIn: null

    readonly property bool active: dragging
    property bool dragging: false
    property point startContent: Qt.point(0, 0)
    property point nowView: Qt.point(0, 0)
    signal bandChanged()
    /// A plain click on empty space: nothing is chosen any more.
    signal emptied()

    function toContent(x, y) {
        return Qt.point(x - inset + view.contentX - view.originX, y + view.contentY - view.originY)
    }

    onPressed: (mouse) => {
        // A press on an item belongs to the item (click, drag-to-move).
        if (!view || !model || (mouse.x >= leadingGutter + inset && mouse.x < inset + view.width
                && view.indexAt(mouse.x - inset + view.contentX, mouse.y + view.contentY) >= 0)) {
            mouse.accepted = false; return
        }
        // No forceActiveFocus() here: the window's key handler owns the
        // keyboard, and a view that took focus swallowed every arrow key
        // until something else gave it back. Views report the band through
        // bandChanged, and the window refocuses its key handler on that.
        view.cancelFlick()
        startContent = toContent(mouse.x, mouse.y)
        nowView = Qt.point(mouse.x, mouse.y)
        dragging = false
        model.band_begin((mouse.modifiers & Qt.ControlModifier) !== 0)
    }
    onPositionChanged: (mouse) => {
        if (!pressed || !view || !model) return
        nowView = Qt.point(mouse.x, mouse.y)
        const now = toContent(mouse.x, mouse.y)
        if (!dragging && Math.abs(now.x - startContent.x) + Math.abs(now.y - startContent.y) < 6) return
        dragging = true
        updateSelection(now)
    }

    function updateSelection(now) {
        if (rangesIn) {
            model.band_rows(rangesIn(Math.min(startContent.x, now.x), Math.min(startContent.y, now.y),
                                     Math.max(startContent.x, now.x), Math.max(startContent.y, now.y)))
            band.bandChanged()
            return
        }
        const r1 = Math.floor(Math.min(startContent.y, now.y) / cellHeight)
        const r2 = Math.floor(Math.max(startContent.y, now.y) / cellHeight)
        // One column is the whole line, also from the room beside it.
        const c1 = columns === 1 ? 0 : Math.floor(Math.min(startContent.x, now.x) / cellWidth)
        const c2 = columns === 1 ? 0 : Math.floor(Math.max(startContent.x, now.x) / cellWidth)
        model.band_update(r1, r2, c1, c2, columns)
        band.bandChanged()
    }

    // Measure edge proximity in viewport coordinates. The anchor stays in
    // content coordinates even as the held pointer uncovers more rows.
    readonly property real edgeStep: {
        if (!dragging || !pressed || !visible || !model || !view) return 0
        const edge = Math.min(height / 3, Tokens.rowHeight)
        const y = Math.max(0, Math.min(height, nowView.y))
        if (y < edge && !view.atYBeginning) return (y - edge) / 2
        if (y > height - edge && !view.atYEnd) return (y - height + edge) / 2
        return 0
    }
    Timer {
        interval: 32
        repeat: true
        running: band.edgeStep !== 0
        onTriggered: {
            const v = band.view
            const top = v.originY
            const bottom = top + Math.max(0, v.contentHeight - v.height)
            v.contentY = Math.max(top, Math.min(bottom, v.contentY + band.edgeStep))
            band.updateSelection(band.toContent(band.nowView.x, band.nowView.y))
        }
    }

    onCanceled: dragging = false
    onReleased: {
        // A plain click on empty space clears the selection, as everywhere.
        if (!dragging && model) { model.sel_clear(); band.emptied() }
        dragging = false
        band.bandChanged()
    }

    // The band itself: accent outline, faint fill.
    Rectangle {
        visible: band.dragging
        readonly property point s: Qt.point(band.startContent.x + band.inset - band.view.contentX + band.view.originX,
                                            band.startContent.y - band.view.contentY + band.view.originY)
        x: Math.min(s.x, band.nowView.x)
        y: Math.min(s.y, band.nowView.y)
        width: Math.abs(band.nowView.x - s.x)
        height: Math.abs(band.nowView.y - s.y)
        color: Tokens.withAlpha(Tokens.accent, 0.12)
        border.width: Tokens.borderWidth
        border.color: Tokens.accent
    }
}
