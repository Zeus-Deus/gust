import QtQuick
import com.gust.app

// The key map (? or F1). Built from the same table the key handler reads
// (gust-core keymap.rs), so what it lists is exactly what the keys do.
// Grouped, in columns that fit the window; Escape or any click closes it.
Item {
    id: root
    anchors.fill: parent
    visible: open
    z: 60

    property bool open: false
    property string preset: "standard"
    property var rows: []
    signal closed()

    // Two columns, each group in the shorter one so far.
    readonly property var columns: {
        // Help is this panel itself.
        const order = ["Go", "Files", "Select", "View", "Find"]
        const n = panel.width > Tokens.px(560) ? 2 : 1
        const cols = Array.from({ length: n }, () => []), h = Array(n).fill(0)
        for (const g of order) {
            const items = root.rows.filter(r => r.group === g)
            if (items.length === 0) continue
            let k = 0
            for (let i = 1; i < n; i++) if (h[i] < h[k]) k = i
            cols[k].push({ name: g, items: items })
            h[k] += items.length + 1.6
        }
        return cols
    }

    function show(json, presetName) {
        try { root.rows = JSON.parse(json) } catch (e) { root.rows = [] }
        root.preset = presetName
        root.open = true
        Qt.callLater(() => keys.forceActiveFocus())
    }
    function hide() { root.open = false; root.closed() }

    Rectangle {
        anchors.fill: parent
        color: Tokens.scrim
        MouseArea { anchors.fill: parent; onClicked: root.hide() }
    }

    Item {
        id: keys
        focus: root.open
        Keys.onPressed: (event) => {
            const down = event.key === Qt.Key_Down || event.key === Qt.Key_PageDown
            if ((down || event.key === Qt.Key_Up || event.key === Qt.Key_PageUp) && scroller.contentHeight > scroller.height)
                scroller.contentY = Math.max(0, Math.min(scroller.contentHeight - scroller.height,
                                                         scroller.contentY + (down ? 1 : -1) * Tokens.px(120)))
            else root.hide()
            event.accepted = true
        }
    }

    Sheet {
        id: panel
        objectName: "keyMapPanel"
        anchors.centerIn: parent
        width: Math.min(parent.width * 0.92, Tokens.px(860))
        height: Math.min(parent.height * 0.92, headHeight + flow.implicitHeight + Tokens.px(12) + Tokens.px(26))
        closeName: "keyMapClose"
        title: root.preset === "standard" ? qsTr("Keyboard shortcuts") : qsTr("Keyboard shortcuts · %1").arg(root.preset)
        onDismissed: root.hide()

        Flickable {
            id: scroller
            anchors.fill: parent
            contentWidth: width
            contentHeight: flow.implicitHeight + Tokens.px(12) + Tokens.px(26)
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            WheelScroll { view: scroller }
            Row {
                id: flow
                x: Tokens.px(22)
                y: Tokens.px(12)
                width: parent.width - x * 2
                spacing: Tokens.px(34)
                Repeater {
                    model: root.open ? root.columns : []
                    delegate: Column {
                        id: column
                        required property var modelData
                        width: Math.floor((flow.width - flow.spacing * (root.columns.length - 1)) / root.columns.length)
                        Repeater {
                            model: column.modelData
                            delegate: Column {
                                required property var modelData
                                width: column.width
                                Text {
                                    textFormat: Text.PlainText
                                    height: Tokens.px(48)
                                    verticalAlignment: Text.AlignBottom
                                    bottomPadding: Tokens.px(9)
                                    text: modelData.name
                                    color: Tokens.foreground
                                    font.family: Tokens.fontFamily
                                    font.pixelSize: Tokens.fontSubtitle
                                    font.weight: Font.DemiBold
                                }
                                Repeater {
                                    model: modelData.items
                                    delegate: Item {
                                        required property var modelData
                                        width: column.width
                                        height: Math.max(Tokens.px(38), does.implicitHeight + Tokens.px(14))
                                        Text {
                                            id: does
                                            textFormat: Text.PlainText
                                            anchors.left: parent.left
                                            anchors.right: key.left
                                            anchors.rightMargin: Tokens.px(15)
                                            anchors.verticalCenter: parent.verticalCenter
                                            text: modelData.does
                                            color: Tokens.foreground
                                            font.family: Tokens.fontFamily
                                            font.pixelSize: Tokens.fontSmall
                                            wrapMode: Text.WordWrap
                                        }
                                        Text {
                                            id: key
                                            textFormat: Text.PlainText
                                            anchors.right: parent.right
                                            anchors.verticalCenter: parent.verticalCenter
                                            width: Math.min(implicitWidth, parent.width * 0.55)
                                            horizontalAlignment: Text.AlignRight
                                            text: modelData.keys
                                            color: Tokens.foregroundDim
                                            font.family: Tokens.fontFamily
                                            font.pixelSize: Tokens.fontCaption
                                            font.weight: Font.Medium
                                            wrapMode: Text.WordWrap
                                        }
                                        Rectangle {
                                            anchors.bottom: parent.bottom
                                            width: parent.width
                                            height: Tokens.borderWidth
                                            color: Tokens.line
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        ScrollIndicator { target: scroller }
    }
}
