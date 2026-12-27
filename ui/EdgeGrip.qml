import QtQuick
import com.gust.app

// The draggable right edge of a side column: the sidebar's, Browse's. It only
// reports; the window decides the width and remembers it.
MouseArea {
    id: grip
    /// The column whose right edge this is (its parent).
    required property Item column
    /// The edge was dragged to this width; `done` on release.
    signal dragged(real width, bool done)

    anchors.right: parent.right
    width: Tokens.spaceLg
    height: parent.height
    z: 3
    hoverEnabled: true
    preventStealing: true
    cursorShape: Qt.SplitHCursor
    property real grabbed: 0
    property bool moved: false
    // Measured from the column: this strip moves along with the edge.
    function at(mouse) { return mapToItem(column, mouse.x, 0).x }
    onPressed: (mouse) => { grabbed = column.width - at(mouse); moved = false }
    onPositionChanged: (mouse) => {
        if (!pressed) return
        moved = true
        grip.dragged(at(mouse) + grabbed, false)
    }
    onReleased: if (moved) grip.dragged(column.width, true)

    Rectangle {
        anchors.right: parent.right
        width: Tokens.borderWidth * 3
        height: parent.height
        color: Tokens.accent
        visible: grip.pressed || grip.containsMouse
    }
}
