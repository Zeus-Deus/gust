import QtQuick
import com.gust.app

// What is chosen, and what can be done with it, along the bottom of the files.
Rectangle {
    id: root
    /// One entry's name, or how many are chosen.
    property string label: ""
    property int count: 0
    property bool folder: false
    property bool pinned: false
    signal pinToggled()
    signal details()
    signal copied()
    signal menuRequested(real x, real y)
    signal cleared()

    readonly property bool roomy: width > Tokens.px(420)
    height: visible ? Tokens.px(52) : 0
    color: Tokens.backgroundDark

    Rectangle {
        width: parent.width
        height: Tokens.borderWidth
        color: Tokens.line
    }
    Text {
        id: words
        objectName: "selectionText"
        textFormat: Text.PlainText
        x: Tokens.px(22)
        anchors.verticalCenter: parent.verticalCenter
        width: Math.max(0, tools.x - x - Tokens.spaceXl)
        text: root.label
        color: Tokens.foreground
        font.family: Tokens.fontFamily
        font.pixelSize: Tokens.fontSmall
        font.weight: Font.DemiBold
        elide: Text.ElideMiddle
    }
    Row {
        id: tools
        anchors.right: parent.right
        anchors.rightMargin: Tokens.px(16)
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.px(6)
        BarButton {
            objectName: "selectionPin"
            visible: root.folder && root.count === 1
            icon: "pin"
            iconSize: Tokens.px(18)
            active: root.pinned
            underlined: root.pinned
            label: root.pinned ? qsTr("Unpin from sidebar") : qsTr("Pin to sidebar")
            keys: "Ctrl+B"
            onClicked: root.pinToggled()
        }
        BarButton {
            objectName: "selectionDetails"
            showLabel: root.roomy
            icon: "info"
            iconSize: Tokens.px(17)
            label: qsTr("Details")
            keys: "Space"
            onClicked: root.details()
        }
        BarButton {
            objectName: "selectionCopy"
            showLabel: root.roomy
            icon: "copy"
            iconSize: Tokens.px(17)
            label: qsTr("Copy")
            keys: "Ctrl+C"
            onClicked: root.copied()
        }
        BarButton {
            id: more
            objectName: "selectionMenu"
            icon: "more"
            label: qsTr("More for the selection")
            onClicked: {
                const p = more.mapToItem(null, 0, 0)
                root.menuRequested(p.x, p.y)
            }
        }
        BarButton {
            objectName: "selectionClear"
            icon: "close"
            label: qsTr("Clear selection")
            keys: "Esc"
            onClicked: root.cleared()
        }
    }
    /// Button centres, in window coordinates (qa).
    function points() {
        if (!visible) return null
        const out = {}
        for (const b of tools.children) {
            if (!b.objectName || !b.visible) continue
            const p = b.mapToItem(null, b.width / 2, b.height / 2)
            out[b.objectName.slice(9).toLowerCase()] = [Math.round(p.x), Math.round(p.y)]
        }
        return out
    }
    Accessible.role: Accessible.ToolBar
    Accessible.name: root.label
}
