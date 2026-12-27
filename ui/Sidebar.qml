import QtQuick
import com.gust.app

// Places, pinned folders and devices. Places never reorder themselves, so
// each one is found by where it is. Must work collapsed, with a visible
// restore control (never a hidden-only affordance).
Rectangle {
    id: root
    property var model
    property string activePanel: ""
    /// An Open or Save dialog: only places a file can be picked from.
    /// Recent and Trash are panels that open or restore, not folders.
    property bool picker: false
    /// Too narrow a window for names: icons only, each named by a tip.
    property bool compact: false
    /// What the icons-only rail needs (Main sizes the sidebar).
    readonly property real compactWidth: Tokens.px(62)
    readonly property real placeHeight: Tokens.placeHeight
    readonly property real captionedHeight: Tokens.px(Tokens.lowWindow ? 44 : 51)
    readonly property real spaceHeight: Tokens.px(Tokens.lowWindow ? 40 : 47)
    /// The button at the top, and F8: names or icons only.
    signal toggled()
    /// The × on a pinned folder.
    signal unpinned(string path)
    /// The edge was dragged to this width; `done` on release.
    signal widthDragged(real width, bool done)
    /// The edge was double-clicked: back to the theme's own width.
    signal widthReset()
    readonly property string currentKey: { return root.currentPlace() }
    /// The folder shown is that place itself, not one somewhere inside it.
    readonly property bool currentExact: {
        const at = root.model ? root.model.location : ""
        const [kind, i] = root.currentKey.split(":")
        const place = kind === "place" ? places.get(Number(i)) : kind === "bookmark" ? root.bookmarks[i]
                    : kind === "remote" ? root.remotePlaces[i] : null
        const path = kind === "device" && root.devices[i] ? root.devices[i].mountPoint : place ? place.path : at
        return path === at
    }

    // Follow the displayed model, including history and tab/pane changes.
    // Prefer the most specific containing folder and only mark one row when
    // a standard place is also bookmarked. Never inspect the filesystem here.
    function currentPlace() {
        if (activePanel !== "") return activePanel
        const location = root.model ? root.model.location : ""
        if (!location) return ""
        let key = ""
        let longest = -1
        function consider(path, candidate) {
            if (!path) return
            while (path.length > 1 && path.endsWith("/")) path = path.slice(0, -1)
            const prefix = path === "/" ? path : path + "/"
            if (path.length > longest && (location === path || location.startsWith(prefix))) {
                key = candidate
                longest = path.length
            }
        }
        for (let i = 0; i < places.count; i++) consider(places.get(i).path, "place:" + i)
        for (let i = 0; i < bookmarks.length; i++) consider(bookmarks[i].path, "bookmark:" + i)
        for (let i = 0; i < devices.length; i++) {
            if (devices[i].mounted) consider(devices[i].mountPoint, "device:" + i)
        }
        for (let i = 0; i < remotePlaces.length; i++) consider(remotePlaces[i].path, "remote:" + i)
        return key
    }

    component PlaceRow: Rectangle {
        id: placeRow
        property string placeKey
        property bool hovered: false
        /// A Glyph name, drawn before the label ("" for none).
        property string icon: ""
        property string label: ""
        /// A second, quieter line ("" for none).
        property string caption: ""
        /// How full it is, 0 to 1; -1 when that is not known.
        property real used: -1
        /// The place you are in is somewhere inside it.
        readonly property bool holds: current && root.currentExact === false
        /// A pinned folder: icons-only, a small mark says so.
        property bool pinnedMark: false
        property color labelColor: here ? Tokens.foreground : Tokens.foregroundDim
        property bool dimmed: false
        /// Where the row's text starts: after the icon when one is drawn.
        readonly property real textInset: rowIcon.drawn
            ? rowIcon.x + rowIcon.width + Tokens.px(14) : Tokens.px(12)
        readonly property bool current: root.currentKey === placeKey
        readonly property bool cutShort: root.compact || labelText.truncated
        objectName: "sidebar:" + placeKey
        width: column.width
        height: root.compact ? root.placeHeight : caption !== "" ? root.captionedHeight
              : used >= 0 ? root.spaceHeight : root.placeHeight
        readonly property bool here: current && !holds
        color: here ? Tokens.pick : hovered ? Tokens.hover : "transparent"
        radius: Tokens.radius
        Accessible.selected: current
        onHoveredChanged: rowTip.hover(placeRow, hovered)
        Component.onDestruction: rowTip.hover(placeRow, false)

        Rectangle {
            anchors.left: parent.left
            width: Tokens.borderWidth * 3
            height: parent.height
            color: Tokens.accent
            visible: parent.here
        }
        Glyph {
            id: rowIcon
            name: parent.icon
            visible: drawn
            x: root.compact ? Math.round((parent.width - width) / 2) : Tokens.px(12)
            anchors.verticalCenter: parent.verticalCenter
            width: Tokens.iconSize
            opacity: parent.dimmed ? 0.55 : 1
            color: parent.current ? Tokens.hot : Tokens.foregroundDim
        }
        Rectangle {
            visible: parent.pinnedMark && root.compact
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: Tokens.px(6)
            width: Tokens.px(5)
            height: width
            rotation: 45
            antialiasing: true
            color: Tokens.hot
        }
        Column {
            visible: !root.compact || !rowIcon.drawn
            anchors.verticalCenter: parent.verticalCenter
            x: parent.textInset
            width: Math.max(0, parent.width - x - Tokens.px(12))
            opacity: parent.dimmed ? 0.55 : 1
            Text {
                id: labelText
                objectName: "sidebarLabel"
                textFormat: Text.PlainText
                width: parent.width
                text: placeRow.label
                color: placeRow.labelColor
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontBody
                font.weight: placeRow.here ? Font.DemiBold : Font.Medium
                elide: Text.ElideRight
            }
            Text {
                textFormat: Text.PlainText
                visible: placeRow.caption !== ""
                width: parent.width
                text: placeRow.caption
                color: Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontTiny
                elide: Text.ElideRight
            }
            Item {
                visible: placeRow.used >= 0
                width: parent.width
                height: Tokens.px(8)
                SpaceBar { anchors.bottom: parent.bottom; width: parent.width; used: placeRow.used }
            }
        }
    }

    // A section's name; icons-only, a line in its place.
    component SectionHead: Item {
        property string text: ""
        width: column.width
        height: root.compact ? Tokens.px(28) : Tokens.px(Tokens.lowWindow ? 39 : 50)
        Rectangle {
            visible: root.compact
            y: Tokens.px(13)
            x: Tokens.px(4)
            width: parent.width - x * 2
            height: Tokens.borderWidth
            color: Tokens.line
        }
        Text {
            objectName: "sidebarHeading"
            visible: !root.compact
            textFormat: Text.PlainText
            anchors.bottom: parent.bottom
            height: Tokens.px(Tokens.lowWindow ? 33 : 44)
            verticalAlignment: Text.AlignVCenter
            leftPadding: Tokens.px(12)
            text: parent.text
            color: Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
            font.weight: Font.DemiBold
        }
    }

    /// The folder a pinned folder is in, when that is not Home itself: two
    /// pins called "Invoices" have to be told apart.
    function pinnedIn(path) {
        if (!path) return ""
        while (path.length > 1 && path.endsWith("/")) path = path.slice(0, -1)
        const up = path.slice(0, path.lastIndexOf("/"))
        if (up === "" || (root.model && up === root.model.home_path)) return ""
        return up.slice(up.lastIndexOf("/") + 1)
    }

    /// The symbol of a pinned folder where there is no room for its name.
    function symbolOf(path) {
        const symbol = Tokens.iconLook("d:" + path).split("\t")[3] || ""
        return Icons.character(symbol) !== "" ? symbol : "folder"
    }

    signal placeChosen(string path)
    /// A drag is over a place: what releasing would do ("" = left).
    signal dragHover(string text)
    /// Something was dropped on a place, through `model`.
    signal dragLanded(var model, string err)

    color: Tokens.backgroundDark

    // --- dragging a place onto the file area (DESIGN §6.7) ----------------
    //
    // A place or bookmark held and dragged over the file area opens in the
    // left or right pane; Main owns the zones. A few pixels before a press
    // becomes a drag, the same threshold the tabs use, so a click stays a
    // click.
    signal placeDragMoved(string path, string label, real x, real y)
    signal placeDragDropped(string path, real x, real y)
    signal placeDragEnded()
    property point placePressAt: Qt.point(0, 0)
    property bool placeDragging: false
    /// The release just ended a drag: the click that follows is not a click.
    property bool placeSwallowClick: false
    function placePressed(mouse) {
        root.placePressAt = Qt.point(mouse.x, mouse.y)
        root.placeDragging = false
        root.placeSwallowClick = false
    }
    function placeMoved(area, mouse, path, label) {
        if (!(mouse.buttons & Qt.LeftButton) || path === "") return
        const dx = mouse.x - root.placePressAt.x
        const dy = mouse.y - root.placePressAt.y
        if (!root.placeDragging && Math.abs(dx) + Math.abs(dy) < 8) return
        root.placeDragging = true
        const p = area.mapToItem(null, mouse.x, mouse.y)
        root.placeDragMoved(path, label, p.x, p.y)
    }
    function placeReleased(area, mouse, path) {
        if (!root.placeDragging) return
        root.placeDragging = false
        root.placeSwallowClick = true
        const p = area.mapToItem(null, mouse.x, mouse.y)
        root.placeDragDropped(path, p.x, p.y)
    }
    function placeCanceled() {
        if (!root.placeDragging) return
        root.placeDragging = false
        root.placeDragEnded()
    }

    Rectangle {
        anchors.right: parent.right
        width: Tokens.borderWidth
        height: parent.height
        color: Tokens.line
    }

    /// Connected places, each {kind, name, path, lost}. Kept in sync by
    /// Main from the model's places_json.
    property var remotePlaces: []
    /// Open the Connect panel.
    signal connectChosen()
    /// A connected place clicked: browse it.
    signal remoteChosen(string path)
    /// Right-click on a connected place: Main offers Open / Disconnect.
    signal remoteMenu(string kind, string name, real x, real y)

    /// Pinned folders, shared with every GTK file dialog on the desktop.
    property var bookmarks: []
    /// Right-click on a bookmark: Main shows its menu (Remove).
    signal bookmarkMenu(string path, real x, real y)
    signal networkBookmarkChosen(var bookmark)
    signal trashChosen()
    signal trashMenu(real x, real y)
    signal recentChosen()

    /// Removable devices the kernel reports. Refreshed by Main; never
    /// polled from here, because a rail that lies about what is attached is
    /// worse than one that says nothing.
    property var devices: []
    /// The user clicked a device row: mount it, or browse it if mounted.
    signal deviceChosen(string path, int revision)
    /// Right-click on a drive row: its menu (open, eject / lock).
    signal deviceMenu(string path, int revision, bool mounted, bool encrypted, bool locked, real x, real y)
    /// A phone row was clicked (DESIGN §6.13.1), or right-clicked for its menu.
    signal phoneChosen(string id, string stateKey)
    signal phoneMenu(string id, bool apps, bool open, real x, real y)

    /// Centre of each place row by label, in window coordinates (qa).
    function placePoints() {
        const out = {}
        if (trashPlace.visible) {
            const point = trashPlace.mapToItem(null, trashPlace.width / 2, trashPlace.height / 2)
            out["Trash"] = [Math.round(point.x), Math.round(point.y)]
        }
        for (let i = 0; i < placeRepeater.count; i++) {
            const it = placeRepeater.itemAt(i)
            if (!it) continue
            const p = it.mapToItem(null, it.width / 2, it.height / 2)
            out[places.get(i).label] = [Math.round(p.x), Math.round(p.y)]
        }
        for (let i = 0; i < bookmarkRepeater.count; i++) {
            const it = bookmarkRepeater.itemAt(i)
            if (!it) continue
            const p = it.mapToItem(null, it.width / 2, it.height / 2)
            out["bookmark:" + root.bookmarks[i].label] = [Math.round(p.x), Math.round(p.y)]
        }
        for (let i = 0; i < deviceRepeater.count; i++) {
            const it = deviceRepeater.itemAt(i)
            if (!it) continue
            const p = it.mapToItem(null, it.width / 2, it.height / 2)
            out["device:" + root.devices[i].name] = [Math.round(p.x), Math.round(p.y)]
        }
        for (let i = 0; i < remoteRepeater.count; i++) {
            const it = remoteRepeater.itemAt(i)
            if (!it) continue
            const p = it.mapToItem(null, it.width / 2, it.height / 2)
            out["remote:" + root.remotePlaces[i].name] = [Math.round(p.x), Math.round(p.y)]
        }
        const c = connectButton.mapToItem(null, connectButton.width / 2, connectButton.height / 2)
        out["connect"] = [Math.round(c.x), Math.round(c.y)]
        return out
    }

    ListModel {
        id: places
        // Defaults rooted in the person's configured HOME, not the listing.
    }

    Component.onCompleted: {
        const homeRoot = root.model ? root.model.home_path : ""
        if (homeRoot.length === 0) return
        const candidates = [
            { label: qsTr("Home"),        path: homeRoot,                     icon: "home" },
            { label: qsTr("Documents"),   path: homeRoot + "/Documents",      icon: "documents" },
            { label: qsTr("Downloads"),   path: homeRoot + "/Downloads",      icon: "downloads" },
            { label: qsTr("Pictures"),    path: homeRoot + "/Pictures",       icon: "pictures" },
            { label: qsTr("Videos"),      path: homeRoot + "/Videos",         icon: "videos" },
            { label: qsTr("Music"),       path: homeRoot + "/Music",          icon: "music" },
        ]
        for (var i = 0; i < candidates.length; i++)
            places.append(candidates[i])
    }

    // A Flickable, not a bare Column: at the minimum window size the places
    // list plus the Remote note is taller than the rail, and a plain Column
    // spills past the bottom edge where the parent clips it mid-sentence.
    // Scrolling keeps every place reachable in a small window, which §6 of
    // the plan requires ("narrow window/rail restore").
    Item {
        id: top
        width: parent.width
        height: Tokens.headerHeight
        BarButton {
            id: toggle
            objectName: "sidebarToggle"
            x: root.compact ? Math.round((parent.width - width) / 2) : Tokens.px(14)
            anchors.verticalCenter: parent.verticalCenter
            icon: "sidebar"
            label: root.compact ? qsTr("Expand sidebar") : qsTr("Collapse sidebar")
            keys: "F8"
            onClicked: root.toggled()
        }
        Text {
            visible: !root.compact
            textFormat: Text.PlainText
            anchors.left: toggle.right
            anchors.leftMargin: Tokens.px(10)
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            text: qsTr("Places")
            color: Tokens.foreground
            elide: Text.ElideRight
            font.family: Tokens.fontFamily
            font.pixelSize: Math.round((Tokens.fontTitle + Tokens.fontHeading) / 2)
            font.weight: Font.DemiBold
            font.letterSpacing: -0.4
        }
    }
    function togglePoint() {
        const p = toggle.mapToItem(null, toggle.width / 2, toggle.height / 2)
        return [Math.round(p.x), Math.round(p.y)]
    }

    Flickable {
        id: rail
        WheelScroll { view: rail; enabled: rail.interactive }
        anchors.fill: parent
        anchors.topMargin: top.height
        contentWidth: width
        contentHeight: column.implicitHeight + Tokens.px(18)
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        // Only interactive when there is something to scroll to, so a
        // roomy window does not drift under a stray gesture.
        interactive: contentHeight > height

    Column {
        id: column
        x: Tokens.px(root.compact ? 6 : 12)
        width: Math.max(0, rail.width - x * 2)
        spacing: Tokens.px(2)

        Repeater {
            id: placeRepeater
            model: places
            delegate: PlaceRow {
                placeKey: "place:" + index
                icon: model.icon
                label: model.label
                hovered: hover.hovered

                HoverHandler { id: hover }

                MouseArea {
                    id: placeMouse
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    preventStealing: true
                    onPressed: (mouse) => root.placePressed(mouse)
                    onPositionChanged: (mouse) => root.placeMoved(placeMouse, mouse, model.path, model.label)
                    onReleased: (mouse) => root.placeReleased(placeMouse, mouse, model.path)
                    onCanceled: root.placeCanceled()
                    onClicked: {
                        if (root.placeSwallowClick) { root.placeSwallowClick = false; return }
                        root.placeChosen(model.path)
                    }
                }
                DragTarget {
                    receiver: root.model
                    anchors.fill: parent
                    path: model.path
                    onHover: (t) => root.dragHover(t)
                    onLanded: (m, e) => root.dragLanded(m, e)
                }

                Accessible.role: Accessible.Button
                Accessible.name: "Go to " + model.label
            }
        }

        // Recent files, from the desktop's own list.
        PlaceRow {
            placeKey: "recent"
            visible: !root.picker
            icon: "recent"
            label: qsTr("Recent")
            hovered: recentHover.hovered
            HoverHandler { id: recentHover }
            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: root.recentChosen()
            }
            Accessible.role: Accessible.Button
            Accessible.name: qsTr("Recent files")
        }

        // Trash: what was deleted, and a way back.
        PlaceRow {
            id: trashPlace
            placeKey: "trash"
            visible: !root.picker
            icon: "trash"
            label: qsTr("Trash")
            hovered: trashHover.hovered
            HoverHandler { id: trashHover }
            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onClicked: (mouse) => {
                    if (mouse.button === Qt.RightButton) {
                        const point = mapToItem(null, mouse.x, mouse.y)
                        root.trashMenu(point.x, point.y)
                    } else root.trashChosen()
                }
            }
            Accessible.role: Accessible.Button
            Accessible.name: qsTr("Open the Trash")
        }

        // Pinned folders are the bookmarks Nautilus and the GTK Open/Save
        // dialogs use, so a folder pinned here is pinned everywhere.
        SectionHead {
            text: qsTr("Pinned")
            visible: root.bookmarks.length > 0
        }
        Repeater {
            id: bookmarkRepeater
            model: root.bookmarks
            delegate: PlaceRow {
                required property int index
                required property var modelData
                placeKey: "bookmark:" + index
                icon: modelData.scheme ? "server" : root.compact ? root.symbolOf(modelData.path) : "pin"
                pinnedMark: true
                label: modelData.label
                caption: modelData.scheme ? "" : root.pinnedIn(modelData.path)
                // A pinned folder that is gone (unplugged drive, deleted) is
                // dimmed rather than hidden: it may come back.
                dimmed: modelData.exists === false
                hovered: bmMouse.containsMouse || unpin.containsMouse
                DragTarget {
                    receiver: root.model
                    anchors.fill: parent
                    z: 1
                    path: modelData.exists === true ? modelData.path : ""
                    onHover: (t) => root.dragHover(t)
                    onLanded: (m, e) => root.dragLanded(m, e)
                }
                MouseArea {
                    id: bmMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    preventStealing: true
                    onPressed: (mouse) => root.placePressed(mouse)
                    onPositionChanged: (mouse) => root.placeMoved(bmMouse, mouse, modelData.exists === true ? modelData.path : "", modelData.label)
                    onReleased: (mouse) => root.placeReleased(bmMouse, mouse, modelData.path)
                    onCanceled: root.placeCanceled()
                    onClicked: (mouse) => {
                        if (root.placeSwallowClick) { root.placeSwallowClick = false; return }
                        if (mouse.button === Qt.RightButton) {
                            if (!modelData.scheme) {
                                const g = mapToItem(null, mouse.x, mouse.y)
                                root.bookmarkMenu(modelData.path, g.x, g.y)
                            }
                        } else if (modelData.scheme) {
                            root.networkBookmarkChosen(modelData)
                        } else {
                            root.placeChosen(modelData.path)
                        }
                    }
                }
                Rectangle {
                    visible: parent.hovered && !root.compact && !modelData.scheme
                    anchors.right: parent.right
                    anchors.rightMargin: Tokens.px(4)
                    anchors.verticalCenter: parent.verticalCenter
                    width: Tokens.px(26)
                    height: width
                    color: unpin.containsMouse ? Tokens.line : Tokens.hover
                    radius: Tokens.radius
                    Glyph { anchors.centerIn: parent; name: "close"; size: Tokens.px(15); color: Tokens.foregroundDim }
                    MouseArea {
                        id: unpin
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.unpinned(modelData.path)
                    }
                    Accessible.role: Accessible.Button
                    Accessible.name: qsTr("Unpin %1").arg(modelData.label)
                    Accessible.onPressAction: root.unpinned(modelData.path)
                }
                Accessible.role: Accessible.Button
                Accessible.name: qsTr("Go to pinned folder ") + modelData.label
            }
        }

        // Devices — USB sticks, cards, discs and phones, then the computers
        // and clouds connected through "+". The local list is the kernel's
        // own view, so it cannot hang; Gust never mounts anything on its own
        // (DESIGN §6.13).
        SectionHead {
            id: devicesHead
            text: qsTr("Devices")
            // Icons only, there is no line of text to stand beside.
            height: root.compact ? Tokens.px(28) + root.placeHeight : Tokens.px(Tokens.lowWindow ? 39 : 50)
            // One list of every computer, Tailscale device and cloud remote
            // Gust knows about.
            Rectangle {
                id: connectButton
                objectName: "sidebarConnect"
                width: root.compact ? parent.width : Tokens.px(37)
                height: root.compact ? root.placeHeight : Tokens.px(37)
                anchors.right: parent.right
                anchors.rightMargin: root.compact ? 0 : Tokens.px(4)
                anchors.bottom: parent.bottom
                anchors.bottomMargin: root.compact ? 0 : Tokens.px(Tokens.lowWindow ? -2 : 4)
                radius: Tokens.radius
                color: connectMouse.containsMouse ? Tokens.hover : "transparent"
                readonly property string label: qsTr("Connect…")
                readonly property bool cutShort: true
                Glyph {
                    anchors.centerIn: parent
                    name: "plus"
                    color: Tokens.foregroundDim
                }
                MouseArea {
                    id: connectMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onContainsMouseChanged: rowTip.hover(connectButton, containsMouse)
                    onClicked: root.connectChosen()
                }
                Accessible.role: Accessible.Button
                Accessible.name: qsTr("Connect to another computer or cloud storage")
                Accessible.onPressAction: root.connectChosen()
            }
        }

        // With nothing attached, the section says what it is for.
        PlaceRow {
            placeKey: "connect"
            visible: root.devices.length === 0 && root.remotePlaces.length === 0 && !root.compact
            icon: "drive"
            label: qsTr("Connect…")
            hovered: firstConnect.containsMouse
            MouseArea {
                id: firstConnect
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: root.connectChosen()
            }
            Accessible.role: Accessible.Button
            Accessible.name: qsTr("Nothing connected. Connect a phone, computer or cloud storage")
            Accessible.onPressAction: root.connectChosen()
        }

        Repeater {
            id: deviceRepeater
            model: root.devices
            delegate: PlaceRow {
                required property int index
                required property var modelData
                placeKey: "device:" + index
                icon: modelData.phone ? "phone" : "drive"
                label: modelData.label
                // State in WORDS as well as position: colour alone is not
                // enough to say connected (plan §2 mockup F).
                caption: modelData.space ? "" : modelData.state
                used: modelData.space ? modelData.space.used : -1
                hovered: deviceMouse.containsMouse

                DragTarget {

                    receiver: root.model
                    anchors.fill: parent
                    z: 1
                    path: modelData.mounted && !modelData.empty && !modelData.phone ? modelData.mountPoint : ""
                    onHover: (t) => root.dragHover(t)
                    onLanded: (m, e) => root.dragLanded(m, e)
                }
                MouseArea {
                    id: deviceMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    // An empty drive has nothing to open, and clicking it
                    // must not look like a broken button.
                    onClicked: (mouse) => {
                        if (modelData.phone) {
                            if (mouse.button === Qt.RightButton) {
                                const g = mapToItem(null, mouse.x, mouse.y)
                                root.phoneMenu(modelData.name, !!modelData.apps, !!modelData.mounted, g.x, g.y)
                            } else {
                                root.phoneChosen(modelData.name, modelData.stateKey)
                            }
                            return
                        }
                        if (modelData.empty) return
                        if (mouse.button === Qt.RightButton) {
                            const g = mapToItem(null, mouse.x, mouse.y)
                            root.deviceMenu(modelData.path, modelData.revision, !!modelData.mounted, !!modelData.encrypted,
                                            !!modelData.locked, g.x, g.y)
                            return
                        }
                        root.deviceChosen(modelData.path, modelData.revision)
                    }
                }

                Accessible.role: Accessible.Button
                Accessible.name: modelData.label + ", " + modelData.state
            }
        }

        // Connected places: click to browse, drop files on them, right-click
        // to disconnect. Kept in sync by Main after every connect and
        // disconnect rather than guessed.
        Repeater {
            id: remoteRepeater
            model: root.remotePlaces
            delegate: PlaceRow {
                required property int index
                required property var modelData
                placeKey: "remote:" + index
                icon: modelData.kind === "cloud" ? "cloud" : "server"
                label: (modelData.label || modelData.name) + (modelData.lost ? qsTr("  ·  lost") : "")
                // Colour alone never carries the state (plan §2 mockup F).
                labelColor: modelData.lost ? Tokens.danger : here ? Tokens.foreground : Tokens.foregroundDim
                hovered: remoteMouse.containsMouse
                DragTarget {
                    receiver: root.model
                    anchors.fill: parent
                    z: 1
                    path: modelData.lost ? "" : modelData.path
                    onHover: (t) => root.dragHover(t)
                    onLanded: (m, e) => root.dragLanded(m, e)
                }
                MouseArea {
                    id: remoteMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    onClicked: (mouse) => {
                        if (mouse.button === Qt.RightButton) {
                            const g = mapToItem(null, mouse.x, mouse.y)
                            root.remoteMenu(modelData.kind, modelData.name, g.x, g.y)
                        } else {
                            root.remoteChosen(modelData.path)
                        }
                    }
                }
                Accessible.role: Accessible.Button
                Accessible.name: qsTr("Go to %1").arg(modelData.name)
            }
        }

    }
    }

    // The name an icon or a cut-off label stands for. Drawn in the window:
    // the file area is painted after the sidebar and would cover it.
    Rectangle {
        id: rowTip
        objectName: "sidebarTip"
        property Item row: null
        property bool shown: false
        function hover(item, entered) {
            if (!entered && item !== row) return
            tipDelay.stop()
            shown = false
            row = entered && item.cutShort ? item : null
            if (row) tipDelay.start()
        }
        parent: root.Window.contentItem
        z: 200
        visible: shown && row !== null && root.visible
        width: tipText.implicitWidth + Tokens.spaceLg * 2
        height: tipText.implicitHeight + Tokens.spaceMd * 2
        color: Tokens.background
        border.width: Tokens.borderWidth
        border.color: Tokens.line
        radius: Tokens.radius
        Text {
            id: tipText
            textFormat: Text.PlainText
            anchors.centerIn: parent
            text: rowTip.row ? rowTip.row.label : ""
            color: Tokens.foreground
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontCaption
        }
        Timer {
            id: tipDelay
            interval: 600
            onTriggered: {
                if (!rowTip.row) return
                const p = rowTip.row.mapToItem(null, rowTip.row.width, rowTip.row.height / 2)
                rowTip.x = Math.round(p.x + Tokens.spaceLg)
                rowTip.y = Math.round(p.y - rowTip.height / 2)
                rowTip.shown = true
            }
        }
    }
    onCompactChanged: rowTip.hover(rowTip.row, false)

    // Drag the edge to make the sidebar wider or narrower.
    EdgeGrip {
        objectName: "sidebarGrip"
        column: root
        visible: !root.compact
        onDragged: (width, done) => root.widthDragged(width, done)
        onDoubleClicked: root.widthReset()
    }

    Accessible.role: Accessible.Pane
    Accessible.name: "Places sidebar"
}
