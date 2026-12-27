import QtQuick
import com.gust.app

// A box that is ticked, not ticked, or partly so (some of several).
Rectangle {
    id: root
    property bool on: false
    property bool some: false
    /// Under the pointer.
    property bool lit: false
    width: Tokens.px(20)
    height: width
    radius: Tokens.radius
    color: on ? Tokens.accent : "transparent"
    border.width: on ? 0 : Tokens.borderWidth * 2
    border.color: lit || some ? Tokens.accent : Tokens.foregroundDim
    Glyph {
        visible: root.on
        anchors.centerIn: parent
        name: "check"
        size: root.width * 0.8
        color: Tokens.background
    }
    Rectangle {
        visible: root.some && !root.on
        anchors.centerIn: parent
        width: Math.round(parent.width * 0.5)
        height: Tokens.borderWidth * 3
        color: Tokens.accent
    }
}
