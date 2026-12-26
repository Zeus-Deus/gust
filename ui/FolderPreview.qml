import QtQuick
import com.gust.app

// What is in the folder under Browse's cursor: its first entries, as tiles or
// as rows, whichever the folder itself would open with. One click goes there.
// Names and thumbnails come from a worker; nothing is read or decoded here.
Item {
    id: root
    /// Entries: {n: label, d: is a folder, token: its raw path}.
    property var names: []
    property int more: 0
    property int dirs: 0
    property bool pictures: false
    /// The folder's own path, for the icons of special folders in it.
    property string path: ""
    /// Rendered thumbnails by token.
    property var urls: ({})
    property bool tiles: true
    signal chosen(var entry)
    signal scrollObserved()

    readonly property Flickable view: tiles ? surface : list
    /// The entries on screen, as {entry, item} (qa).
    function shown() {
        const out = []
        for (let i = 0; i < names.length; i++) {
            const item = tiles ? tileRepeater.itemAt(i) : list.itemAtIndex(i)
            if (item && item.visible) out.push({ entry: names[i], item: item })
        }
        return out
    }
    function scrollGeometry() { return scroll.geometry() }
    function lookOf(entry) {
        return Tokens.iconLook(entry.d ? "d:" + root.path + "/" + entry.n : "f:" + entry.n.toLowerCase())
    }
    onPathChanged: { surface.contentY = 0; list.positionViewAtBeginning() }

    component More: Text {
        textFormat: Text.PlainText
        visible: root.more > 0
        text: qsTr("and %1 more").arg(root.more)
        color: Tokens.foregroundDim
        font.family: Tokens.fontFamily
        font.pixelSize: Tokens.fontSmall
    }

    // --- as tiles ---------------------------------------------------------
    TileLayout {
        id: places
        readonly property real tile: Math.min(Math.round(80 * Tokens.spacingScale), Math.max(1, width - Tokens.spaceXl))
        count: root.tiles ? root.names.length : 0
        leadDirs: root.dirs
        pictures: root.pictures
        width: Math.max(0, surface.width - (root.pictures ? Tokens.spaceLg : 0))
        folderWidth: Math.min(width, tile * 1.7)
        folderHeight: Math.ceil(tile * 0.9 + labelMetrics.height + Tokens.spaceXl * 3)
        tileWidth: tile + Tokens.spaceXl
        tileHeight: Math.ceil(tile * 0.84 + labelMetrics.height * 2 + Tokens.spaceXl * 2)
        photoWidth: tile * 1.6
        headingHeight: Math.ceil(Tokens.fontSubtitle * 2.6)
        sectionGap: Tokens.spaceXl
    }
    FontMetrics { id: labelMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontSmall }

    Flickable {
        id: surface
        objectName: "browseTiles"
        anchors.fill: parent
        visible: root.tiles
        clip: true
        contentWidth: width
        contentHeight: places.height + (root.more > 0 ? moreTiles.height + Tokens.spaceXl * 2 : 0)
        boundsBehavior: Flickable.StopAtBounds
        WheelScroll { view: surface }

        Repeater {
            model: { return places.sections.filter(s => s.head >= 0) }
            delegate: TileHeading {
                required property var modelData
                section: modelData
                size: Tokens.fontSubtitle
                y: modelData.head
                width: surface.width
                height: places.headingHeight
            }
        }
        // A bounded handful, so all of them exist. Counted, not listed: the
        // next folder's entries reuse this one's tiles.
        Repeater {
            id: tileRepeater
            model: places.count
            delegate: Item {
                id: cell
                required property int index
                readonly property var modelData: root.names[index] || { n: "", d: false, token: "" }
                readonly property string kind: { return places.kindOf(index) }
                readonly property bool photo: kind === "photo"
                readonly property rect place: { return places.rect(index) }
                x: place.x
                y: place.y
                width: place.width
                height: place.height

                Rectangle {
                    anchors.fill: parent
                    anchors.margins: Tokens.spaceXs
                    radius: Tokens.radius
                    color: tileMouse.containsMouse && !cell.photo ? Tokens.withAlpha(Tokens.foreground, 0.07)
                         : cell.photo && thumb.status !== Image.Ready ? Tokens.withAlpha(Tokens.foreground, 0.05)
                         : "transparent"
                    clip: cell.photo

                    Item {
                        id: art
                        width: cell.photo ? parent.width : Math.min(parent.width - Tokens.spaceLg, places.tile * 1.2)
                        height: cell.photo ? parent.height : Math.round(places.tile * (cell.kind === "folder" ? 0.9 : 0.84))
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: cell.photo ? 0 : Tokens.spaceLg
                        FileIcon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            anchors.bottom: cell.photo ? undefined : parent.bottom
                            anchors.verticalCenter: cell.photo ? parent.verticalCenter : undefined
                            size: Math.round(Math.min(parent.width, places.tile * (cell.kind === "folder" ? 1.1 : 0.76)))
                            visible: thumb.status !== Image.Ready
                            look: { return root.lookOf(cell.modelData) }
                            open: tileMouse.containsMouse
                        }
                        GridThumbnail {
                            id: thumb
                            anchors.centerIn: parent
                            cover: cell.photo
                            source: root.urls[cell.modelData.token] || ""
                        }
                    }
                    Rectangle {
                        visible: cell.photo && tileMouse.containsMouse
                        anchors.fill: label
                        color: Tokens.background
                    }
                    TextMetrics {
                        id: measure
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                        text: cell.photo ? cell.modelData.n : ""
                    }
                    Text {
                        id: label
                        textFormat: Text.PlainText
                        visible: !cell.photo || tileMouse.containsMouse
                        x: cell.photo ? Tokens.spaceXs : Tokens.spaceSm
                        y: cell.photo ? parent.height - height - x : art.y + art.height + Tokens.spaceMd
                        width: cell.photo ? Math.min(Math.ceil(measure.advanceWidth) + padding * 2 + 1, parent.width - x * 2)
                                          : parent.width - x * 2
                        padding: cell.photo ? Tokens.spaceSm : 0
                        height: cell.photo ? Math.ceil(labelMetrics.height) + padding * 2
                                           : Math.ceil(labelMetrics.height) * (cell.kind === "folder" ? 1 : 2)
                        horizontalAlignment: Text.AlignHCenter
                        text: Tokens.wrapName(cell.modelData.n)
                        color: Tokens.foreground
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                        elide: Text.ElideRight
                        maximumLineCount: cell.kind === "tile" ? 2 : 1
                        wrapMode: cell.kind === "tile" ? Text.Wrap : Text.NoWrap
                    }
                }
                MouseArea {
                    id: tileMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.chosen(cell.modelData)
                }
                Accessible.role: Accessible.Button
                Accessible.name: cell.modelData.d ? qsTr("Open %1").arg(cell.modelData.n)
                                                  : qsTr("Show %1 in its folder").arg(cell.modelData.n)
                Accessible.onPressAction: root.chosen(cell.modelData)
            }
        }
        More {
            id: moreTiles
            x: Tokens.spaceLg
            y: places.height + Tokens.spaceXl
        }
    }

    // --- as rows ----------------------------------------------------------
    ListView {
        id: list
        objectName: "columnsPeek"
        anchors.fill: parent
        visible: !root.tiles
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        model: visible ? root.names : []
        WheelScroll { view: list }
        delegate: Rectangle {
            id: row
            required property var modelData
            width: list.width
            height: Tokens.rowHeight
            color: rowMouse.containsMouse ? Tokens.withAlpha(Tokens.foreground, 0.06) : "transparent"
            FileIcon {
                id: rowIcon
                x: Tokens.rowPaddingX
                anchors.verticalCenter: parent.verticalCenter
                size: Math.round(Tokens.rowHeight * 0.7)
                look: { return root.lookOf(row.modelData) }
            }
            Text {
                textFormat: Text.PlainText
                anchors.verticalCenter: parent.verticalCenter
                anchors.left: rowIcon.right
                anchors.leftMargin: Tokens.spaceLg
                anchors.right: parent.right
                anchors.rightMargin: Tokens.spaceLg
                text: row.modelData.n
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontBody
                elide: Text.ElideMiddle
            }
            MouseArea {
                id: rowMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: root.chosen(row.modelData)
            }
            Accessible.role: Accessible.Button
            Accessible.name: row.modelData.d ? qsTr("Open %1").arg(row.modelData.n)
                                             : qsTr("Show %1 in its folder").arg(row.modelData.n)
            Accessible.onPressAction: root.chosen(row.modelData)
        }
        footer: More { leftPadding: Tokens.rowPaddingX; topPadding: Tokens.spaceLg }
    }

    ScrollIndicator {
        id: scroll
        target: root.view
        onOffsetChanged: root.scrollObserved()
    }
}
