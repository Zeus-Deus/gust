import QtQuick
import com.gust.app

// Settings — one row of clickable options per preference.
// Everything shown here is honoured: nothing is listed that Gust ignores.
// A choice shows as soon as it is accepted; the preferences worker saves it
// to ~/.config/gust/settings.toml, and the status line says "Saved" only
// once that save is acknowledged (DESIGN §2.1).
Item {
    id: root
    anchors.fill: parent
    visible: open
    z: 60

    property bool open: false
    readonly property Item closeButton: panel.closeButton
    readonly property alias scrollY: body.contentY
    // Parsed DirModel.settings_json(), bound by the window (never assigned
    // here, so every published snapshot arrives).
    property var s: ({})
    // "loading", "saving", "saved", "unsaved" or "problem", and the reason.
    property string status: "loading"
    property string error: ""
    // An integration row whose new state the worker is still re-reading.
    property string busyKey: ""
    // Row the keyboard is on.
    property int current: 0

    readonly property bool ready: root.status !== "loading"
    readonly property bool failed: root.status === "unsaved" || root.status === "problem"
    readonly property string statusText: root.status === "unsaved" ? qsTr("Not saved: ") + root.error
                                         : root.status === "problem" ? qsTr("Problem: ") + root.error
                                         : root.status === "saving" ? qsTr("Saving…")
                                         : root.status === "saved" ? qsTr("Saved")
                                         : qsTr("Loading settings…")

    signal changed(string key, string value)
    signal retryRequested()
    signal defaultRequested(bool on)
    signal keysRequested(bool on)
    signal dialogsRequested(bool on)
    signal closed()

    // Titles and choices in everyday words: the title says what the row
    // is about, the choices read as its answer, the note adds one fact.
    readonly property var rows: [
        { key: "key_preset", title: qsTr("Shortcuts"),
          options: [["standard", qsTr("Standard")], ["vim", qsTr("Vim")],
                    ["mac", qsTr("Mac")], ["windows", qsTr("Windows")]],
          note: qsTr("F1 shows them all") },
        { key: "density", title: qsTr("Row spacing"),
          options: [["compact", qsTr("Compact")], ["normal", qsTr("Normal")], ["roomy", qsTr("Roomy")]],
          note: "" },
        { key: "show_hidden", title: qsTr("Hidden files"),
          options: [["false", qsTr("Hide")], ["true", qsTr("Show")]],
          note: qsTr("Ctrl+H switches it for one tab") },
        { key: "folders_first", title: qsTr("Folders first"),
          options: [["true", qsTr("On")], ["false", qsTr("Off")]],
          note: "" },
        { key: "view", title: qsTr("Folders open as"),
          options: [["grid", qsTr("Grid")], ["mixed", qsTr("Folders, then a list")], ["rows", qsTr("List")]],
          note: qsTr("A folder you switch keeps its own view") },
        { key: "sidebar", title: qsTr("Sidebar"),
          options: [["true", qsTr("Names")], ["false", qsTr("Icons only")]],
          note: "" },
        { key: "restore_tabs", title: qsTr("When Gust opens"),
          options: [["false", qsTr("One new tab")], ["true", qsTr("Last time's tabs")]],
          note: "" },
        { key: "renderer", title: qsTr("Graphics"),
          options: [["auto", qsTr("Automatic")], ["software", qsTr("Software")], ["gpu", qsTr("Graphics card")]],
          note: "", live: "renderer" },
        { key: "default", title: qsTr("Default file manager"),
          options: [["true", qsTr("Gust")], ["false", qsTr("Previous app")]],
          note: qsTr("Opens folders from other apps") },
        { key: "file_dialogs", title: qsTr("File pickers"),
          options: [["true", qsTr("Gust")], ["false", qsTr("Previous")]],
          note: qsTr("The Open and Save windows of other apps") },
        { key: "omarchy_keys", title: qsTr("Super+Shift+F opens"),
          options: [["true", qsTr("Gust")], ["false", qsTr("Omarchy default")]],
          note: "", live: "omarchy" }
    ]

    function show() {
        root.current = 0
        root.open = true
        body.contentY = 0
        keys.forceActiveFocus()
        // A click that opened the panel is still being delivered; take the
        // keyboard again once it has finished, or Escape goes to the list.
        Qt.callLater(() => keys.forceActiveFocus())
    }
    function hide() { root.open = false; root.closed() }
    // The desktop probe clicks only options wholly inside the clipped viewport.
    function visibleOptionPoints() {
        const points = {}
        const row = rowRepeater.itemAt(current)
        if (!row) return points
        for (let i = 0; i < row.buttons.count; ++i) {
            const button = row.buttons.itemAt(i)
            if (!button) continue
            const p = button.mapToItem(body, 0, 0)
            // Heights are not whole pixels here: half of one is not a cut.
            if (p.x < -0.5 || p.x + button.width > body.width + 0.5 ||
                p.y < -0.5 || p.y + button.height > body.height + 0.5) continue
            const center = button.mapToItem(null, button.width / 2, button.height / 2)
            points[button.modelData[0]] = [Math.round(center.x), Math.round(center.y)]
        }
        return points
    }
    /// Take the keyboard back after something shown over the panel (a
    /// confirmation) goes, on the row the user was on.
    function refocus() { if (root.open) keys.forceActiveFocus() }
    function valueOf(key) {
        if (key === "default") return root.s.is_default ? "true" : "false"
        if (key === "omarchy_keys") return root.s.omarchy_keys ? "true" : "false"
        if (key === "file_dialogs") return root.s.file_dialogs ? "true" : "false"
        const v = root.s[key]
        return v === undefined ? "" : String(v)
    }
    function choose(rowIndex, value) {
        const r = root.rows[rowIndex]
        // Nothing is accepted before the first load, and an integration
        // change runs once: no second request while its answer is pending.
        const integration = r.key === "default" || r.key === "file_dialogs" || r.key === "omarchy_keys"
        if (!root.ready || (integration && root.busyKey !== "")) return
        if (r.key === "default") root.defaultRequested(value === "true")
        else if (r.key === "omarchy_keys") root.keysRequested(value === "true")
        else if (r.key === "file_dialogs") root.dialogsRequested(value === "true")
        else root.changed(r.key, value)
    }
    function revealSelection() {
        const row = rowRepeater.itemAt(current)
        if (!row) return
        // Show the title and note too when the row fits. In a taller row,
        // only the selected button needs to follow the keyboard.
        let target = row
        if (row.height > body.height) {
            const value = valueOf(row.modelData.key)
            const index = row.modelData.options.findIndex(option => option[0] === value)
            target = row.buttons.itemAt(Math.max(0, index))
            if (!target) return
        }
        const y = target.mapToItem(body.contentItem, 0, 0).y
        if (y < body.contentY) body.contentY = y
        else if (y + target.height > body.contentY + body.height)
            body.contentY = y + target.height - body.height
    }
    function moveRow(dir) {
        root.current = Math.max(0, Math.min(root.rows.length - 1, root.current + dir))
        revealSelection()
    }
    function revealAfterLayout(key) {
        const row = rowRepeater.itemAt(root.current)
        if (row && row.modelData.key === key) Qt.callLater(row.revealIfCurrent)
    }
    function step(dir) {
        const r = root.rows[root.current]
        const cur = valueOf(r.key)
        let i = r.options.findIndex(o => o[0] === cur)
        i = Math.max(0, Math.min(r.options.length - 1, i + dir))
        if (r.options[i][0] !== cur) choose(root.current, r.options[i][0])
        // Applying a preference can change the layout (for example, density).
        revealAfterLayout(r.key)
    }

    Rectangle {
        anchors.fill: parent
        color: Tokens.scrim
        MouseArea { anchors.fill: parent; onClicked: root.hide() }
    }

    Item {
        id: keys
        focus: root.open
        Keys.onPressed: (event) => {
            if (event.key === Qt.Key_Escape) { root.hide(); event.accepted = true }
            else if (event.key === Qt.Key_Down || event.key === Qt.Key_J) { root.moveRow(1); event.accepted = true }
            else if (event.key === Qt.Key_Up || event.key === Qt.Key_K) { root.moveRow(-1); event.accepted = true }
            else if (event.key === Qt.Key_Right || event.key === Qt.Key_L) { root.step(1); event.accepted = true }
            else if (event.key === Qt.Key_Left || event.key === Qt.Key_H) { root.step(-1); event.accepted = true }
            else if (event.key === Qt.Key_R && root.failed) { root.retryRequested(); event.accepted = true }
        }
    }

    Sheet {
        id: panel
        anchors.centerIn: parent
        width: Math.min(parent.width * 0.94, Tokens.px(780))
        height: Math.min(root.height * 0.94, headHeight + col.implicitHeight + pad(8) * 2 + foot.height)
        title: qsTr("Settings")
        closeName: "settingsClose"
        onDismissed: root.hide()

        Flickable {
            id: body
            objectName: "settingsBody"
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: foot.top
            anchors.leftMargin: panel.gutter
            anchors.rightMargin: panel.gutter
            anchors.topMargin: panel.pad(8)
            contentWidth: width
            contentHeight: col.implicitHeight
            flickableDirection: Flickable.VerticalFlick
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            WheelScroll { view: body }

            Column {
                id: col
                width: body.width

                Repeater {
                    id: rowRepeater
                    model: root.open ? root.rows : []
                    delegate: Rectangle {
                        id: rowItem
                        required property var modelData
                        required property int index
                        function revealIfCurrent() {
                            if (!root.open || root.current !== index) return
                            // The bold choice and the restored note can both reflow.
                            options.forceLayout()
                            col.forceLayout()
                            root.revealSelection()
                        }
                        width: col.width
                        readonly property alias buttons: optionRepeater
                        readonly property real edge: { return panel.pad(12) }
                        readonly property real pad: Tokens.px(11)
                        readonly property real availableWidth: width - edge * 2
                        readonly property bool stacked: title.implicitWidth + Tokens.spaceXl
                                                         + options.preferredWidth > availableWidth
                        // A row marked `live` takes its note from the snapshot.
                        readonly property string note: root.busyKey === modelData.key ? qsTr("Checking…")
                            : modelData.live === "renderer"
                              ? qsTr("Applies the next time Gust starts. Now: ")
                                + (root.s.renderer_now === "software" ? qsTr("software") : qsTr("graphics card"))
                            : modelData.live === "omarchy" ? (root.s.is_omarchy ? qsTr("You can switch back any time")
                                                                                : qsTr("Needs Omarchy"))
                            : modelData.note
                        readonly property real words: title.height + (noteText.visible ? noteText.height + Tokens.px(3) : 0)
                        height: stacked ? (noteText.visible ? noteText.y + noteText.height : options.y + options.height) + pad
                                        : Math.max(words, options.height) + pad * 2
                        color: root.current === index ? Tokens.pick : "transparent"
                        Rectangle {
                            visible: root.current === rowItem.index
                            width: Tokens.borderWidth * 3
                            height: parent.height
                            color: Tokens.accent
                        }
                        Rectangle {
                            anchors.bottom: parent.bottom
                            width: parent.width
                            height: Tokens.borderWidth
                            color: Tokens.line
                        }

                        Text {
                            textFormat: Text.PlainText
                            id: title
                            x: rowItem.edge
                            y: rowItem.stacked ? rowItem.pad : Math.round((rowItem.height - rowItem.words) / 2)
                            width: Math.min(implicitWidth, rowItem.availableWidth)
                            wrapMode: Text.Wrap
                            text: modelData.title
                            color: Tokens.foreground
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontBody
                            font.weight: Font.Medium
                        }
                        Text {
                            id: noteText
                            textFormat: Text.PlainText
                            x: rowItem.edge
                            y: rowItem.stacked ? options.y + options.height + Tokens.px(6) : title.y + title.height + Tokens.px(3)
                            width: rowItem.stacked ? rowItem.availableWidth : Math.max(title.width, options.x - x - Tokens.spaceXl)
                            wrapMode: Text.Wrap
                            objectName: "settingsNote-" + rowItem.modelData.key
                            visible: rowItem.note !== ""
                            text: rowItem.note
                            color: Tokens.foregroundDim
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontCaption
                        }
                        Flow {
                            id: options
                            readonly property real preferredWidth: {
                                let total = Math.max(0, optionRepeater.count - 1) * spacing
                                for (let i = 0; i < optionRepeater.count; ++i) {
                                    const button = optionRepeater.itemAt(i)
                                    if (button) total += button.implicitWidth
                                }
                                return total
                            }
                            width: Math.min(preferredWidth, rowItem.availableWidth)
                            x: rowItem.stacked ? rowItem.edge : rowItem.width - rowItem.edge - width
                            y: rowItem.stacked ? title.y + title.height + Tokens.px(8)
                                               : Math.round((rowItem.height - height) / 2)
                            spacing: Tokens.px(2)
                            Repeater {
                                id: optionRepeater
                                model: rowItem.modelData.options
                                delegate: Rectangle {
                                    required property var modelData
                                    readonly property bool chosen: root.valueOf(rowItem.modelData.key) === modelData[0]
                                    implicitWidth: optLabel.implicitWidth + panel.pad(13) * 2
                                    width: Math.min(implicitWidth, rowItem.availableWidth)
                                    height: rowItem.stacked ? optLabel.height + Math.min(Tokens.px(17), Tokens.fontBody) : Tokens.px(34)
                                    // As a tab is: the chosen one is filled
                                    // and has a line under it.
                                    color: chosen ? Tokens.mix(Tokens.accent, Tokens.isLight ? 0.16 : 0.2, Tokens.background)
                                           : optMouse.containsMouse ? Tokens.line : Tokens.hover
                                    Rectangle {
                                        visible: parent.chosen
                                        anchors.bottom: parent.bottom
                                        width: parent.width
                                        height: Tokens.borderWidth * 2
                                        color: Tokens.accent
                                    }
                                    Text {
                                        textFormat: Text.PlainText
                                        id: optLabel
                                        anchors.centerIn: parent
                                        width: parent.width - panel.pad(13) * 2
                                        wrapMode: Text.Wrap
                                        horizontalAlignment: Text.AlignHCenter
                                        text: modelData[1]
                                        color: chosen ? Tokens.foreground : Tokens.foregroundDim
                                        font.weight: Font.Medium
                                        font.family: Tokens.fontFamily
                                        font.pixelSize: Tokens.fontSmall
                                    }
                                    MouseArea {
                                        id: optMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: { root.current = rowItem.index; root.choose(rowItem.index, modelData[0]) }
                                    }
                                    Accessible.role: Accessible.RadioButton
                                    Accessible.checked: chosen
                                    Accessible.name: rowItem.modelData.title + ": " + modelData[1]
                                }
                            }
                        }
                    }
                }
            }
        }
        // Persistent, and never scrolled away: an error stays until a save succeeds.
        Item {
            id: foot
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.leftMargin: panel.gutter
            anchors.rightMargin: panel.gutter
            height: Math.max(panel.pad(50), settingsStatus.implicitHeight + panel.pad(18), retry.visible ? retry.height + panel.pad(12) : 0)
            Text {
                id: settingsStatus
                objectName: "settingsStatus"
                textFormat: Text.PlainText
                anchors.left: parent.left
                anchors.leftMargin: panel.pad(12)
                anchors.right: retry.visible ? retry.left : parent.right
                anchors.verticalCenter: parent.verticalCenter
                wrapMode: Text.Wrap
                text: root.statusText
                color: root.failed ? Tokens.danger : Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontCaption
                Accessible.role: Accessible.StaticText
                Accessible.name: root.statusText
            }
            PushButton {
                id: retry
                objectName: "settingsRetry"
                visible: root.failed
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                icon: "refresh"
                label: qsTr("Retry")
                hint: "R"
                onClicked: root.retryRequested()
            }
        }
        ScrollIndicator { target: body; beyond: panel.gutter }
    }

    Accessible.role: Accessible.Dialog
    Accessible.name: qsTr("Settings")
}
