import QtQuick
import com.gust.app

// A button that says what it does. `raised` is the one a dialog is for;
// `danger` cannot be taken back.
Rectangle {
    id: root
    property string label: ""
    /// Glyph names, before and after the words ("" for none).
    property string icon: ""
    property string trailing: ""
    property bool raised: false
    property bool danger: false
    property bool available: true
    /// The keyboard is on it (dialogs move this themselves).
    property bool focused: activeFocus
    property string hint: ""
    signal clicked()

    readonly property bool hovered: press.containsMouse && root.available
    readonly property color ink: root.raised ? Tokens.background
                               : root.danger ? Tokens.danger : Tokens.foreground
    implicitWidth: row.implicitWidth + Tokens.px(root.raised ? 16 : 12) * 2
    implicitHeight: Tokens.controlHeight
    radius: Tokens.radius
    color: root.raised ? (root.danger ? Tokens.danger : Tokens.foreground)
         : hovered ? Tokens.hover : "transparent"
    opacity: !root.available ? 0.33 : press.pressed ? 0.77 : root.raised && hovered ? 0.85 : 1

    Rectangle {
        anchors.fill: parent
        anchors.margins: root.raised ? -Tokens.borderWidth * 3 : 0
        visible: root.focused
        color: "transparent"
        border.width: Tokens.borderWidth * 2
        border.color: Tokens.hot
        radius: Tokens.radius
    }
    Row {
        id: row
        anchors.centerIn: parent
        spacing: Tokens.px(8)
        Glyph {
            visible: drawn
            name: root.icon
            size: Tokens.px(17)
            color: root.ink
            anchors.verticalCenter: parent.verticalCenter
        }
        Text {
            textFormat: Text.PlainText
            anchors.verticalCenter: parent.verticalCenter
            text: root.label
            color: root.ink
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
            font.weight: root.raised ? Font.DemiBold : Font.Medium
        }
        Glyph {
            visible: drawn
            name: root.trailing
            size: Tokens.px(16)
            color: root.ink
            anchors.verticalCenter: parent.verticalCenter
        }
    }
    MouseArea {
        id: press
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.available ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: if (root.available) root.clicked()
    }
    Accessible.role: Accessible.Button
    Accessible.name: root.label
    Accessible.description: root.hint
    Accessible.onPressAction: if (root.available) root.clicked()
}
