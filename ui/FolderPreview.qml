import QtQuick
import com.gust.app

// What is in the folder under Browse's cursor: its first entries, as tiles or
// as lines, whichever the folder itself would open with. One click goes there.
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
    /// Rendered thumbnails, and how much each folder holds, by token.
    property var urls: ({})
    property var items: ({})
    property bool tiles: true
    property bool listed: false
    /// Room beside the content, inside this item.
    property real side: 0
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

    // One entry as a line: in a list, and under folders shown as tiles.
    component Line: Rectangle {
        id: line
        property var entry: ({ n: "", d: false, token: "" })
        color: lineMouse.containsMouse ? Tokens.hover : "transparent"
        FileIcon {
            id: lineIcon
            x: Tokens.px(line.entry.d ? 14 : 17)
            anchors.verticalCenter: parent.verticalCenter
            size: Tokens.px(34)
            look: { return root.lookOf(line.entry) }
            cover: line.entry.d ? root.urls[line.entry.token] || "" : ""
            open: lineMouse.containsMouse
            visible: lineThumb.status !== Image.Ready
        }
        Item {
            x: Tokens.px(14)
            width: Tokens.px(40)
            height: Tokens.px(31)
            anchors.verticalCenter: parent.verticalCenter
            clip: lineThumb.visible
            GridThumbnail {
                id: lineThumb
                anchors.centerIn: parent
                cover: true
                decode: 128
                source: line.entry.d ? "" : root.urls[line.entry.token] || ""
            }
        }
        Text {
            textFormat: Text.PlainText
            anchors.verticalCenter: parent.verticalCenter
            x: Tokens.px(68)
            width: Math.max(0, count.x - x - Tokens.spaceXl)
            text: line.entry.n
            color: Tokens.foreground
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontBody
            font.weight: Font.Medium
            elide: Text.ElideMiddle
        }
        Text {
            id: count
            textFormat: Text.PlainText
            anchors.verticalCenter: parent.verticalCenter
            x: parent.width - Tokens.px(100)
            text: root.items[line.entry.token] || ""
            color: Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
        }
        MouseArea {
            id: lineMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.chosen(line.entry)
        }
        Accessible.role: Accessible.Button
        Accessible.name: entry.d ? qsTr("Open %1").arg(entry.n) : qsTr("Show %1 in its folder").arg(entry.n)
        Accessible.onPressAction: root.chosen(entry)
    }

    // --- as tiles ---------------------------------------------------------
    TileLayout {
        id: places
        readonly property bool small: root.width <= Tokens.px(590)
        readonly property bool brief: pictures && leadDirs > 0 && leadDirs < count
        readonly property real folderArt: Tokens.px(small ? 60 : root.width <= Tokens.px(735) ? 66 : Tokens.lowWindow ? 70 : 80)
        readonly property real tileArt: Tokens.px(78)
        count: root.tiles ? root.names.length : 0
        leadDirs: root.dirs
        pictures: root.pictures
        listed: root.listed
        width: Math.max(0, surface.width)
        folderColumns: Math.max(1, Math.min(small ? 3 : 4, Math.floor(width / (folderArt * 1.18))))
        folderGap: Qt.size(Tokens.px(5), Tokens.px(5))
        folderHeight: Math.ceil(folderArt * 0.78 + Tokens.px(25) + labelMetrics.height
                                + (brief ? 0 : captionMetrics.height + Tokens.px(8)))
        tileWidth: Tokens.px(122)
        tileHeight: Math.ceil(tileArt + labelMetrics.height * 2 + Tokens.px(31))
        tileGap: Tokens.px(6)
        photoWidth: Tokens.px(small ? 118 : 150)
        photoGap: Tokens.px(7)
        lineHeight: Tokens.px(48)
        headingHeight: Tokens.px(41)
        nextHeadingHeight: Tokens.px(60)
        sectionGap: Tokens.px(Tokens.lowWindow ? 11 : 18)
    }
    FontMetrics { id: labelMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontSmall }
    FontMetrics { id: captionMetrics; font.family: Tokens.fontFamily; font.pixelSize: Tokens.fontCaption }

    Flickable {
        id: surface
        objectName: "browseTiles"
        anchors.fill: parent
        anchors.leftMargin: root.side
        anchors.rightMargin: root.side
        visible: root.tiles
        clip: true
        contentWidth: width
        contentHeight: places.height + (root.more > 0 ? moreTiles.height + Tokens.spaceXl : 0) + Tokens.px(32)
        boundsBehavior: Flickable.StopAtBounds
        WheelScroll { view: surface }

        Repeater {
            model: places.sections
            delegate: TileHeading {
                required property var modelData
                section: modelData
                counted: root.more === 0
                size: Tokens.fontSubtitle
                under: Tokens.px(6)
                y: modelData.head
                width: surface.width
                height: modelData.tall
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
                readonly property var entry: root.names[index] || { n: "", d: false, token: "" }
                readonly property string kind: { return places.kindOf(index) }
                readonly property bool photo: kind === "photo"
                readonly property bool folder: kind === "folder"
                readonly property rect place: { return places.rect(index) }
                x: place.x
                y: place.y
                width: place.width
                height: place.height

                Loader {
                    anchors.fill: parent
                    active: cell.kind === "line"
                    sourceComponent: Line { entry: cell.entry }
                }
                Rectangle {
                    anchors.fill: parent
                    visible: cell.kind !== "line"
                    radius: Tokens.radius
                    color: tileMouse.containsMouse && !cell.photo || cell.photo && thumb.status !== Image.Ready
                         ? Tokens.hover : "transparent"
                    clip: cell.photo

                    Item {
                        id: art
                        readonly property real size: cell.folder ? Math.min(places.folderArt, parent.width * 0.88) : places.tileArt
                        width: cell.photo ? parent.width : cell.folder ? size
                             : Math.min(parent.width - Tokens.px(16), Math.round(size * 116 / 78))
                        height: cell.photo ? parent.height : cell.folder ? Math.round(size * 0.78) : size
                        x: Math.round((parent.width - width) / 2)
                        y: cell.photo ? 0 : cell.folder ? Tokens.px(10) : Tokens.px(12)
                        FileIcon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            y: cell.folder ? parent.height - height : Math.round((parent.height - height) / 2)
                            size: cell.folder ? art.size : Math.round(places.tileArt * 72 / 78)
                            visible: thumb.status !== Image.Ready
                            look: { return root.lookOf(cell.entry) }
                            cover: cell.entry.d ? root.urls[cell.entry.token] || "" : ""
                            open: tileMouse.containsMouse
                        }
                        Item {
                            anchors.fill: parent
                            clip: thumb.visible
                            GridThumbnail {
                                id: thumb
                                anchors.centerIn: parent
                                cover: true
                                decode: cell.photo ? 512 : 256
                                source: cell.entry.d ? "" : root.urls[cell.entry.token] || ""
                            }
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
                        font.weight: Font.Medium
                        text: cell.photo ? cell.entry.n : ""
                    }
                    Text {
                        id: label
                        textFormat: Text.PlainText
                        visible: !cell.photo || tileMouse.containsMouse
                        x: cell.photo ? Tokens.px(5) : Tokens.px(cell.folder ? 4 : 8)
                        y: cell.photo ? parent.height - height - x : art.y + art.height + Tokens.px(9)
                        width: cell.photo ? Math.min(Math.ceil(measure.advanceWidth) + leftPadding * 2 + 1, parent.width - x * 2)
                                          : parent.width - x * 2
                        topPadding: cell.photo ? Tokens.px(7) : 0
                        leftPadding: cell.photo ? Tokens.px(10) : 0
                        rightPadding: leftPadding
                        height: cell.photo ? Math.ceil(labelMetrics.height) + topPadding * 2
                                           : Math.ceil(labelMetrics.height) * (cell.folder ? 1 : 2)
                        horizontalAlignment: Text.AlignHCenter
                        text: cell.kind === "tile" ? Tokens.wrapName(cell.entry.n) : cell.entry.n
                        color: Tokens.foreground
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontSmall
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                        maximumLineCount: cell.kind === "tile" ? 2 : 1
                        wrapMode: cell.kind === "tile" ? Text.Wrap : Text.NoWrap
                    }
                    Text {
                        textFormat: Text.PlainText
                        visible: cell.folder && !places.brief
                        x: label.x
                        y: label.y + label.height + Tokens.px(3)
                        width: label.width
                        horizontalAlignment: Text.AlignHCenter
                        text: root.items[cell.entry.token] || ""
                        color: Tokens.foregroundDim
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontCaption
                        elide: Text.ElideRight
                    }
                }
                MouseArea {
                    id: tileMouse
                    anchors.fill: parent
                    enabled: cell.kind !== "line"
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.chosen(cell.entry)
                }
                Accessible.role: Accessible.Button
                Accessible.name: cell.entry.d ? qsTr("Open %1").arg(cell.entry.n)
                                              : qsTr("Show %1 in its folder").arg(cell.entry.n)
                Accessible.onPressAction: root.chosen(cell.entry)
            }
        }
        More {
            id: moreTiles
            y: places.height + Tokens.spaceXl
        }
    }

    // --- as lines ---------------------------------------------------------
    ListView {
        id: list
        objectName: "columnsPeek"
        anchors.fill: parent
        anchors.leftMargin: root.side
        anchors.rightMargin: root.side
        visible: !root.tiles
        clip: true
        spacing: Tokens.borderWidth
        boundsBehavior: Flickable.StopAtBounds
        model: visible ? root.names : []
        WheelScroll { view: list }
        delegate: Line {
            required property var modelData
            entry: modelData
            width: list.width
            height: Tokens.px(47)
        }
        footer: More { leftPadding: Tokens.px(14); topPadding: Tokens.spaceXl; bottomPadding: Tokens.px(24) }
    }

    ScrollIndicator {
        id: scroll
        target: root.view
        beyond: root.side
        onOffsetChanged: root.scrollObserved()
    }
}
