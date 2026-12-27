import QtQuick
import com.gust.app

// Destructive-action confirmation.
//
// Rules (DESIGN.md §8): Trash and permanent delete never share wording, and
// for an irreversible delete CANCEL is the focused default.
Rectangle {
    id: root
    property string title: ""
    property string body: ""
    property string confirmText: "Confirm"
    property bool dangerous: false
    /// Non-destructive questions may also need Cancel as the safe default.
    property bool preferCancel: false
    signal accepted()
    signal rejected()
    /// Emitted whenever the dialog stops being visible. The window uses it to
    /// restore keyboard focus to the file list — otherwise focus stays on a
    /// hidden button and the app appears frozen to the keyboard.
    signal closed()

    anchors.fill: parent
    color: Tokens.scrim
    visible: false
    z: 100

    /// Button centres in window coordinates, for the mouse QA harness:
    /// clicking a fixed offset from the window centre broke whenever the
    /// dialog's height changed (e.g. when the delete total line appears).
    function buttonCenters() {
        const c = cancelButton.mapToItem(null, cancelButton.width / 2, cancelButton.height / 2)
        const k = confirmButton.mapToItem(null, confirmButton.width / 2, confirmButton.height / 2)
        return { cancel: [Math.round(c.x), Math.round(c.y)], confirm: [Math.round(k.x), Math.round(k.y)] }
    }

    function open(t, b, c, danger) {
        title = t; body = b; confirmText = c; dangerous = danger
        visible = true
        // Cancel takes focus for a dangerous action.
        if (danger || root.preferCancel) cancelButton.forceActiveFocus()
        else confirmButton.forceActiveFocus()
    }
    function close() {
        visible = false
        closed()
    }

    MouseArea {
        anchors.fill: parent
        onClicked: { root.rejected(); root.close() }
    }

    Sheet {
        anchors.centerIn: parent
        width: Math.min(parent.width * 0.9, Tokens.px(560))
        height: Math.min(parent.height * 0.92, headHeight + content.implicitHeight + Tokens.px(20) + Tokens.px(22))
        title: root.title
        onDismissed: { root.rejected(); root.close() }

        Column {
            id: content
            x: Tokens.px(22)
            y: Tokens.px(20)
            width: parent.width - x * 2
            spacing: Tokens.px(22)

            // The whole question, where the heading had no room for it.
            Text {
                textFormat: Text.PlainText
                width: parent.width
                visible: titleMetrics.advanceWidth > parent.width - Tokens.px(60)
                text: root.title
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSubtitle
                font.weight: Font.DemiBold
                wrapMode: Text.Wrap
                objectName: "confirmTitle"
                TextMetrics {
                    id: titleMetrics
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontTitle
                    font.weight: Font.DemiBold
                    text: root.title
                }
            }
            Text {
                textFormat: Text.PlainText
                width: parent.width
                visible: text !== ""
                text: root.body
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontBody
                lineHeight: 1.15
                wrapMode: Text.Wrap
                objectName: "confirmBody"
            }

            Row {
                anchors.right: parent.right
                spacing: Tokens.px(10)

                PushButton {
                    id: cancelButton
                    objectName: "cancelButton"
                    label: "Cancel"
                    focus: root.dangerous || root.preferCancel
                    activeFocusOnTab: true
                    onClicked: { root.rejected(); root.close() }
                    Keys.onReturnPressed: (event) => { if (!event.isAutoRepeat) { root.rejected(); root.close() } }
                    Keys.onEnterPressed: (event) => { if (!event.isAutoRepeat) { root.rejected(); root.close() } }
                    Keys.onSpacePressed: (event) => { if (!event.isAutoRepeat) { root.rejected(); root.close() } }
                }
                PushButton {
                    id: confirmButton
                    objectName: "confirmButton"
                    raised: true
                    danger: root.dangerous
                    label: root.confirmText
                    activeFocusOnTab: true
                    onClicked: { root.accepted(); root.close() }
                    Keys.onReturnPressed: (event) => { if (!event.isAutoRepeat) { root.accepted(); root.close() } }
                    Keys.onEnterPressed: (event) => { if (!event.isAutoRepeat) { root.accepted(); root.close() } }
                    Keys.onSpacePressed: (event) => { if (!event.isAutoRepeat) { root.accepted(); root.close() } }
                }
            }
        }
    }

    Keys.onEscapePressed: (event) => { if (!event.isAutoRepeat) { root.rejected(); root.close() } }

    Accessible.role: Accessible.Dialog
    Accessible.name: root.title
}
