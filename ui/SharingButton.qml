import QtQuick
import com.gust.app

Rectangle {
    id: root
    property string text: ""
    signal clicked()
    signal focusStep(int direction)
    width: Math.min(implicitWidth, parent ? parent.width : implicitWidth)
    /// The one the row is for.
    property bool raised: false
    implicitWidth: label.implicitWidth + Tokens.px(14) * 2
    height: Tokens.controlHeight
    radius: Tokens.radius
    color: raised ? Tokens.foreground : enabled && pointer.containsMouse ? Tokens.line : Tokens.hover
    border.color: Tokens.hot
    border.width: activeFocus ? Tokens.borderWidth * 2 : 0
    opacity: !enabled ? 0.33 : raised && pointer.containsMouse ? 0.85 : 1
    activeFocusOnTab: true
    Keys.onReturnPressed: if (enabled) root.clicked()
    Keys.onEnterPressed: if (enabled) root.clicked()
    Keys.onSpacePressed: if (enabled) root.clicked()
    Keys.onTabPressed: root.focusStep(1)
    Keys.onBacktabPressed: root.focusStep(-1)
    Text {
        id: label
        anchors.centerIn: parent
        width: Math.min(implicitWidth, root.width - Tokens.spaceLg)
        text: root.text
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: root.raised ? Tokens.background : Tokens.foreground
        font.family: Tokens.fontFamily
        font.pixelSize: Tokens.fontSmall
        font.weight: root.raised ? Font.DemiBold : Font.Medium
    }
    MouseArea {
        id: pointer
        anchors.fill: parent
        enabled: root.enabled
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
    }
    Accessible.role: Accessible.Button
    Accessible.name: root.text
    Accessible.onPressAction: if (root.enabled) root.clicked()
}
