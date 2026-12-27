import QtQuick
import com.gust.app

// How much of a drive is used, 0 to 1.
Rectangle {
    id: root
    property real used: 0
    property color ink: Tokens.foregroundDim
    height: Tokens.px(3)
    color: Tokens.line
    Rectangle {
        width: Math.round(parent.width * Math.max(0, Math.min(1, root.used)))
        height: parent.height
        color: root.ink
    }
}
