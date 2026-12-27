import QtQuick
import com.gust.app

// Shown once after a crash: what was interrupted, where, how far it got.
// The durable journal knows this; without a surface the user would find a
// half-copied folder weeks later and not know why. It does NOT know whether
// leftovers were cleaned up: a remote place that could not be reached keeps
// its temporary files on purpose, and an item may have been completed just
// before the crash. So the notice says what may be there and sends the user
// to look ("Open destination") before running anything again; nothing is
// retried for them. Dismiss records that the user has seen it.
Rectangle {
    id: root

    // [{ id, text, dest }] from DirModel.interrupted_jobs().
    property var items: []
    /// What to do next. No claim about cleanup: the journal records what
    /// was attempted, not what is left at the destination.
    readonly property string guidance: qsTr("Some items may already be complete and temporary files may remain. Check the destination before running it again.")
    readonly property bool shown: items.length > 0

    signal openDestination(string path)
    signal dismiss()

    height: shown ? col.implicitHeight + Tokens.px(14) * 2 : 0
    visible: height > 0
    clip: true
    color: Tokens.backgroundDark
    Rectangle {
        width: parent.width
        height: Tokens.borderWidth * 2
        color: Tokens.warn
    }

    Column {
        id: col
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: Tokens.px(22)
        anchors.rightMargin: Tokens.px(22)
        spacing: Tokens.px(6)

        Text {
            textFormat: Text.PlainText
            text: root.items.length === 1
                  ? qsTr("Gust closed during an operation")
                  : qsTr("Gust closed during %1 operations").arg(root.items.length)
            color: Tokens.foreground
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSubtitle
            font.weight: Font.DemiBold
        }

        Repeater {
            model: root.items
            delegate: Item {
                required property var modelData
                width: col.width
                height: Tokens.controlHeight

                Text {
                    textFormat: Text.PlainText
                    anchors.left: parent.left
                    anchors.right: openBtn.left
                    anchors.rightMargin: Tokens.spaceLg
                    anchors.verticalCenter: parent.verticalCenter
                    text: modelData.text
                    elide: Text.ElideMiddle
                    color: Tokens.foreground
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                }

                // The primary action: checking what arrived is the one
                // thing to do next, so it is the one that stands out.
                PushButton {
                    id: openBtn
                    visible: modelData.dest !== ""
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    raised: true
                    label: qsTr("Open destination")
                    onClicked: root.openDestination(modelData.dest)
                }
            }
        }

        Item {
            width: col.width
            height: Math.max(Tokens.controlHeight, guidanceText.implicitHeight)
            Text {
                id: guidanceText
                objectName: "interruptedGuidance"
                textFormat: Text.PlainText
                anchors.left: parent.left
                anchors.right: dismissButton.left
                anchors.rightMargin: Tokens.spaceLg
                anchors.verticalCenter: parent.verticalCenter
                wrapMode: Text.Wrap
                text: root.guidance
                // The instruction is what the user acts on: primary text,
                // not secondary grey (4.5:1 on every theme, not 3:1).
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
            }
            PushButton {
                id: dismissButton
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                label: qsTr("Dismiss")
                onClicked: root.dismiss()
            }
        }
    }
}
