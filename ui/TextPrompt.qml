import QtQuick
import com.gust.app

// A single-line text prompt: rename, new folder, go-to-path.
//
// Rename selects the STEM, leaving the extension editable but not selected —
// the common case is changing the name, not the type.
FocusScope {
    id: root
    visible: opacity > 0
    opacity: 0
    z: 100

    property string title: ""
    property string hint: ""
    property string errorText: ""
    property bool allowEmpty: false
    property string acceptText: qsTr("OK")
    property string emptyAcceptText: ""
    readonly property bool canAccept: allowEmpty || field.text.length > 0
    // The row this prompt refers to; -1 when it is not about a row.
    property int targetRow: -1

    signal accepted(string text)
    signal closed()

    function openWith(titleText, initial, hintText, row) {
        root.claimingFocus = true
        root.title = titleText
        root.hint = hintText === undefined ? "" : hintText
        root.errorText = ""
        root.targetRow = row === undefined ? -1 : row
        field.text = initial === undefined ? "" : initial
        root.opacity = 1
        field.forceActiveFocus()
        // Select the stem so typing replaces the name but keeps ".txt".
        var dot = field.text.lastIndexOf(".")
        if (dot > 0)
            field.select(0, dot)
        else
            field.selectAll()
    }

    function showError(message) {
        root.errorText = message
        field.forceActiveFocus()
        field.selectAll()
    }

    /// True from the instant openWith() is called until close() finishes.
    /// `visible` cannot be used for this: it is `opacity > 0` and opacity is
    /// animated, so for the first frames after opening the prompt does not
    /// count as visible and anything calling focusList() steals the keyboard.
    property bool claimingFocus: false

    /// Mask what is typed. The caller sets this; the prompt never infers
    /// it, because inferring "this looks like a password" is how one gets
    /// shown in clear text.
    property bool secret: false

    function close() {
        // A secret does not outlive the prompt (DESIGN §6.13.2, §6.14).
        if (root.secret) field.text = ""
        root.claimingFocus = false
        root.opacity = 0
        root.errorText = ""
        // NOT closed() here: `visible` is `opacity > 0` and opacity is
        // animated, so the prompt is still "visible" for the whole fade.
        // Anything that refocuses the list checks that flag and would bail
        // out, leaving the window with no keyboard focus at all.
        closeWhenGone.start()
    }

    Timer {
        id: closeWhenGone
        interval: Tokens.animFast + 20
        repeat: false
        onTriggered: root.closed()
    }

    Behavior on opacity { NumberAnimation { duration: Tokens.animFast } }

    // Keep controls behind a modal prompt visually separate from its actions.
    Rectangle {
        anchors.fill: parent
        color: Tokens.scrim
    }
    MouseArea {
        anchors.fill: parent
        enabled: root.opacity > 0
        onClicked: root.close()
    }

    Sheet {
        id: card
        anchors.centerIn: parent
        width: Math.min(parent.width - Tokens.spaceXl * 2, Tokens.px(600))
        height: headHeight + column.implicitHeight + Tokens.px(18) + Tokens.px(22)
        title: root.title
        onDismissed: root.close()

        Column {
            id: column
            x: Tokens.px(22)
            y: Tokens.px(18)
            width: parent.width - x * 2
            spacing: Tokens.px(16)

            Text {
                textFormat: Text.PlainText
                width: parent.width
                text: root.hint
                color: Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
                wrapMode: Text.Wrap
                visible: text !== ""
            }

            Rectangle {
                width: parent.width
                height: Tokens.px(46)
                color: Tokens.hover
                radius: Tokens.radius
                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: Tokens.borderWidth * 2
                    color: root.errorText !== "" ? Tokens.danger : Tokens.accent
                    visible: field.activeFocus || root.errorText !== ""
                }

                TextInput {
                    id: field
                    Accessible.role: Accessible.EditableText
                    Accessible.name: root.title
                    Accessible.description: root.errorText || root.hint
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.px(10)
                    anchors.rightMargin: Tokens.px(10)
                    verticalAlignment: TextInput.AlignVCenter
                    // A secret must not be readable over a shoulder or in a
                    // screenshot. Set by the caller, never guessed from the
                    // field's contents.
                    echoMode: root.secret ? TextInput.Password : TextInput.Normal
                    // Nothing typed into a masked field may be remembered:
                    // a rename's undo buffer holding a password would be a
                    // second place it lives.
                    persistentSelection: !root.secret
                    color: Tokens.foreground
                    selectionColor: Tokens.accent
                    selectedTextColor: Tokens.background
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontTitle
                    clip: true
                    // IME composition must win over file shortcuts.
                    Keys.onPressed: function (event) {
                        if (event.key === Qt.Key_Escape) {
                            root.close()
                            event.accepted = true
                        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                            if (!event.isAutoRepeat && root.canAccept)
                                root.accepted(field.text)
                            event.accepted = true
                        }
                    }
                    onTextChanged: root.errorText = ""
                }
            }

            Item {
                width: parent.width
                height: Math.max(buttons.height, warning.implicitHeight)
                Text {
                    id: warning
                    textFormat: Text.PlainText
                    anchors.left: parent.left
                    anchors.right: buttons.left
                    anchors.rightMargin: Tokens.spaceXl
                    anchors.verticalCenter: parent.verticalCenter
                    text: root.errorText
                    color: Tokens.danger
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                    wrapMode: Text.Wrap
                }
                Row {
                    id: buttons
                    anchors.right: parent.right
                    spacing: Tokens.px(10)
                    // A prompt can change its action in the same event that
                    // opens the next step. Keep the right edge fixed before polish.
                    width: cancelButton.width + spacing + acceptButton.width

                    PushButton {
                        id: cancelButton
                        label: qsTr("Cancel")
                        focused: false
                        onClicked: root.close()
                    }
                    PushButton {
                        id: acceptButton
                        raised: true
                        focused: false
                        enabled: root.canAccept
                        available: root.canAccept
                        width: Math.min(implicitWidth, Math.max(0, column.width - cancelButton.width - parent.spacing))
                        label: root.allowEmpty && root.emptyAcceptText !== "" && field.text.trim() === ""
                               ? root.emptyAcceptText : root.acceptText
                        onClicked: root.accepted(field.text)
                    }
                }
            }
        }
    }
}
