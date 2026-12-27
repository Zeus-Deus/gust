import QtQuick
import com.gust.app

// What an action just did, over the files for a moment. A problem stays until
// it is closed or the next action replaces it (HintStrip decides which).
Rectangle {
    id: root
    property string text: ""
    property bool problem: false
    /// A word for the button of a problem ("Dismiss", "Next"), or "".
    property string action: ""
    /// The room it may take.
    property real most: Tokens.px(720)
    signal actionChosen()

    /// Centre of its button in window coordinates, null without one (qa).
    function actionPoint() {
        if (!up || !button.visible) return null
        const p = button.mapToItem(null, button.width / 2, button.height / 2)
        return [Math.round(p.x), Math.round(p.y)]
    }

    /// Shown text stays while it fades, so it never empties on the way out.
    property string shown: ""
    property bool up: false
    readonly property bool open: up
    onTextChanged: show()
    onProblemChanged: show()
    function show() {
        if (text === "") { up = false; return }
        shown = text
        up = true
        if (problem) away.stop()
        else away.restart()
    }
    Timer { id: away; interval: Math.max(2300, Math.min(7000, root.shown.length * 70)); onTriggered: root.up = false }

    objectName: "toast"
    visible: opacity > 0
    opacity: up ? 1 : 0
    Behavior on opacity { NumberAnimation { duration: Tokens.animFast } }
    width: Math.min(most, words.implicitWidth + (button.visible ? button.width + Tokens.px(14) : 0) + Tokens.px(20) * 2)
    height: words.height + Tokens.px(12) * 2
    radius: Tokens.radius
    color: problem ? Tokens.danger : Tokens.foreground

    Text {
        id: words
        objectName: "toastText"
        textFormat: Text.PlainText
        x: Tokens.px(20)
        anchors.verticalCenter: parent.verticalCenter
        width: Math.max(0, root.width - x * 2 - (button.visible ? button.width + Tokens.px(14) : 0))
        text: root.shown
        color: Tokens.background
        font.family: Tokens.fontFamily
        font.pixelSize: Tokens.fontSmall
        font.weight: Font.Medium
        wrapMode: Text.Wrap
        maximumLineCount: 4
        elide: Text.ElideRight
    }
    MouseArea {
        anchors.fill: parent
        onClicked: if (root.action === "") root.up = false
    }
    Text {
        id: button
        objectName: "toastAction"
        textFormat: Text.PlainText
        visible: root.problem && root.action !== ""
        anchors.right: parent.right
        anchors.rightMargin: Tokens.px(20)
        anchors.verticalCenter: parent.verticalCenter
        text: root.action
        color: Tokens.background
        font.family: Tokens.fontFamily
        font.pixelSize: Tokens.fontSmall
        font.weight: Font.Bold
        font.underline: true
        MouseArea {
            anchors.fill: parent
            anchors.margins: -Tokens.px(10)
            cursorShape: Qt.PointingHandCursor
            onClicked: root.actionChosen()
        }
        Accessible.role: Accessible.Button
        Accessible.name: text
        Accessible.onPressAction: root.actionChosen()
    }
    Accessible.role: root.problem ? Accessible.AlertMessage : Accessible.StaticText
    Accessible.name: root.shown
    Accessible.ignored: !root.up
}
