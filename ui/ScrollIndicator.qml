import QtQuick
import com.gust.app

// Minimal scroll indicator in plain QtQuick.
//
// Deliberately NOT QtQuick.Controls.ScrollBar: Controls brings a style engine
// whose own colours would compete with Gust's theme tokens, and it is one more
// QML module on the eager startup path. Everything here is token-driven.
//
// Positioning is done with explicit geometry bindings rather than anchors:
// the indicator is a sibling of the view it tracks, and anchoring to a
// non-parent/non-sibling silently fails at runtime.
Item {
    id: root
    z: 1
    required property Flickable target
    property real thickness: Math.max(3, Math.round(4 * Tokens.spacingScale))

    /// How far past the view's own edge it stands (the room beside a list).
    property real beyond: 0

    // Keep the indicator slim while allowing a wider pointer target.
    width: Math.max(thickness, Tokens.spaceSm)
    height: target ? target.height : 0
    x: target ? target.x + target.width + beyond - width : 0
    y: target ? target.y : 0

    // Only meaningful when there is something to scroll.
    visible: target && target.visible && target.contentHeight > target.height
    readonly property real range: target ? Math.max(0, target.contentHeight - target.height) : 0
    readonly property real travel: Math.max(0, height - handle.height)
    readonly property real offset: target ? target.contentY - target.originY : 0

    function scrollTo(y) {
        const top = target.originY
        target.cancelFlick()
        target.contentY = Math.max(top, Math.min(top + range, y))
    }

    function geometry() {
        if (!visible) return null
        const point = mapToItem(null, width / 2, 0)
        return { x: point.x, y: point.y, height: height, thumbY: handle.y,
                 thumbHeight: handle.height, offset: offset, range: range }
    }

    Rectangle {
        id: track
        anchors.right: parent.right
        width: root.thickness
        height: parent.height
        color: "transparent"
    }

    Rectangle {
        id: handle
        anchors.right: parent.right
        width: root.thickness
        color: (pointer.containsMouse && pointer.mouseY >= y && pointer.mouseY < y + height)
               || pointer.dragging
               ? Tokens.accent : Tokens.withAlpha(Tokens.foreground, 0.2)

        height: {
            if (!root.target || root.target.contentHeight <= 0) return 0
            const ratio = root.target.height / root.target.contentHeight
            return Math.min(root.height, Math.max(Tokens.rowHeight, root.height * ratio))
        }
        y: {
            if (root.range <= 0) return 0
            const progress = root.offset / root.range
            return Math.max(0, Math.min(1, progress)) * root.travel
        }
    }

    MouseArea {
        id: pointer
        anchors.fill: parent
        hoverEnabled: true
        preventStealing: true
        property bool dragging: false
        property real grabOffset: 0
        onPressed: (mouse) => {
            dragging = mouse.y >= handle.y && mouse.y < handle.y + handle.height
            if (dragging) {
                grabOffset = mouse.y - handle.y
                root.target.cancelFlick()
            } else {
                const direction = mouse.y < handle.y ? -1 : 1
                root.scrollTo(root.target.contentY + direction * root.target.height)
            }
        }
        onPositionChanged: (mouse) => {
            if (!dragging || root.travel <= 0) return
            const progress = (mouse.y - grabOffset) / root.travel
            root.scrollTo(root.target.originY + progress * root.range)
        }
        onReleased: dragging = false
        onCanceled: dragging = false
    }

    Accessible.role: Accessible.ScrollBar
    Accessible.name: "Scroll position"
}
