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
        color: Tokens.withAlpha(Tokens.backgroundDark, 0.68)
    }
    MouseArea {
        anchors.fill: parent
        enabled: root.opacity > 0
        onClicked: root.close()
    }

    Rectangle {
        id: card
        anchors.centerIn: parent
        width: Math.min(parent.width - Tokens.spaceXl * 2, Math.round(420 * Tokens.spacingScale))
        height: column.implicitHeight + Tokens.spaceXxl * 2
        color: Tokens.menuBackground
        border.color: root.errorText !== "" ? Tokens.danger : Tokens.border
        border.width: Tokens.borderWidth
        radius: Tokens.radius

        // Swallow clicks so the scrim does not close the prompt.
        MouseArea { anchors.fill: parent }

        Column {
            id: column
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.margins: Tokens.spaceXxl
            spacing: Tokens.spaceXl

            Text {
                textFormat: Text.PlainText
                text: root.title
                width: parent.width
                elide: Text.ElideRight
                color: Tokens.foregroundBright
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSubtitle
                font.bold: true
            }

            Rectangle {
                width: parent.width
                height: Tokens.controlHeight
                color: Tokens.backgroundDark
                border.color: field.activeFocus ? Tokens.accent : Tokens.border
                border.width: Tokens.borderWidth
                radius: Tokens.radius

                TextInput {
                    id: field
                    Accessible.role: Accessible.EditableText
                    Accessible.name: root.title
                    Accessible.description: root.errorText || root.hint
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.spaceMd
                    anchors.rightMargin: Tokens.spaceMd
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
                    font.pixelSize: Tokens.fontBody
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

            Text {
                textFormat: Text.PlainText
                width: parent.width
                text: root.errorText !== "" ? root.errorText : root.hint
                color: root.errorText !== "" ? Tokens.danger : Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
                wrapMode: Text.Wrap
                visible: text !== ""
            }

            Row {
                spacing: Tokens.spaceMd
                anchors.right: parent.right
                // A prompt can change its action in the same event that
                // opens the next step. Keep the right edge fixed before polish.
                width: cancelButton.width + spacing + acceptButton.width

                Rectangle {
                    id: cancelButton
                    width: cancelLabel.implicitWidth + Tokens.rowPaddingX * 2
                    height: Tokens.controlHeight
                    color: cancelArea.containsMouse ? Tokens.backgroundLighter : "transparent"
                    border.color: Tokens.border
                    border.width: Tokens.borderWidth
                    radius: Tokens.radius
                    Text {
                        textFormat: Text.PlainText
                        id: cancelLabel
                        anchors.centerIn: parent
                        text: qsTr("Cancel")
                        color: Tokens.foreground
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontBody
                    }
                    MouseArea {
                        id: cancelArea
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.close()
                    }
                    Accessible.role: Accessible.Button
                    Accessible.name: cancelLabel.text
                    Accessible.onPressAction: root.close()
                }

                Rectangle {
                    id: acceptButton
                    width: Math.min(okLabel.implicitWidth + Tokens.rowPaddingX * 2,
                                    Math.max(0, column.width - cancelButton.width - parent.spacing))
                    height: Tokens.controlHeight
                    enabled: root.canAccept
                    color: enabled ? Tokens.withAlpha(Tokens.accent, okArea.containsMouse ? 0.22 : 0.1)
                                   : "transparent"
                    border.color: enabled ? Tokens.accent : Tokens.border
                    border.width: Tokens.borderWidth
                    radius: Tokens.radius
                    Text {
                        textFormat: Text.PlainText
                        id: okLabel
                        anchors.centerIn: parent
                        width: Math.max(0, parent.width - Tokens.spaceMd * 2)
                        elide: Text.ElideRight
                        horizontalAlignment: Text.AlignHCenter
                        text: root.allowEmpty && root.emptyAcceptText !== "" && field.text.trim() === ""
                              ? root.emptyAcceptText : root.acceptText
                        color: root.canAccept ? Tokens.foregroundBright : Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontBody
                        font.bold: true
                    }
                    MouseArea {
                        id: okArea
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.accepted(field.text)
                    }
                    Accessible.role: Accessible.Button
                    Accessible.name: okLabel.text
                    Accessible.onPressAction: if (root.canAccept) root.accepted(field.text)
                }
            }
        }
    }
}
