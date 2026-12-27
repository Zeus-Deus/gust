import QtQuick
import com.gust.app

// The `:` palette. Filters its actions correctly and shows the scope of a
// search, so a find never quietly widens beyond the current folder.
Rectangle {
    id: root
    property var model
    property bool picker: false
    property bool canUseTemplates: false
    onCanUseTemplatesChanged: if (visible) rebuildAndAnnounce(input.text)
    signal navigateRequested(string path)
    signal actionRequested(string action)
    /// Emitted whenever the palette stops being visible, so the window can put
    /// keyboard focus back on the file list. Without this the focus stays in
    /// the hidden TextInput and every later key press is swallowed.
    signal closed()

    anchors.fill: parent
    color: "transparent"
    visible: false
    z: 90

    /// True when opened with Ctrl+L: where to go, not what to do.
    property bool jumpFirst: false
    /// Offered before anything is typed there: [{label, path, hint}].
    property var places: []

    function open() {
        jumpFirst = false
        visible = true
        input.text = ""
        input.forceActiveFocus()
        if (root.model) root.model.jump_prepare()
        rebuildAndAnnounce("")
    }
    /// Ctrl+L: jump to a folder by a few letters, or type a path (Tab
    /// completes it).
    function openJump() {
        open()
        jumpFirst = true
        rebuildAndAnnounce("")
    }

    Connections {
        target: root.model
        function onJump_revChanged() { if (root.visible) root.rebuildAndAnnounce(input.text) }
        function onJump_completionChanged() {
            const s = root.model.jump_completion
            const nl = s.indexOf("\n")
            if (nl < 0) return
            // Only if the box still holds what was asked about.
            if (s.substring(0, nl) === input.text && s.length > nl + 1) {
                input.text = s.substring(nl + 1)
                input.cursorPosition = input.text.length
            }
        }
    }

    /// Folders matching `t`, best first, as palette rows.
    function jumpRows(t, limit) {
        if (!root.model || t.length === 0) return []
        let hits = []
        try { hits = JSON.parse(root.model.jump_query(t, limit)) } catch (e) { hits = [] }
        return hits.map(h => ({ kind: "path", label: root.jumpFirst ? h.shown : "Go to " + h.shown, payload: h.path,
                                hint: h.source }))
    }
    /// Open with a query already typed, for a key that means one section of
    /// the palette — "o" for open-with, say.
    function openWith(query) {
        visible = true
        input.text = query
        input.forceActiveFocus()
        input.cursorPosition = query.length
        rebuildAndAnnounce(query)
    }
    function close() {
        if (root.model) root.model.jump_stop()
        visible = false
        input.text = ""
        // Give focus back before anyone can type again.
        closed()
    }

    readonly property var allActions: [
        { id: "new-tab",      label: "New tab",               hint: "Ctrl+T" },
        { id: "close-tab",    label: "Close tab",             hint: "Ctrl+W" },
        { id: "split",        label: "Split: two panes",      hint: "" },
        { id: "unsplit",      label: "Split: one pane",       hint: "" },
        { id: "new-folder",   label: "New folder",            hint: "Ctrl+N", picker: true },
        { id: "new-file",     label: "New file",              hint: "Ctrl+Shift+N" },
        { id: "connect",      label: "Connect to a computer or cloud…", hint: "" },
        { id: "search",       label: "Search everywhere",     hint: "Ctrl+F" },
        { id: "search-here",  label: "Search here and below", hint: "Ctrl+Shift+F", picker: true },
        { id: "keys",         label: "Show all keys",         hint: "?" },
        { id: "settings",     label: "Settings",              hint: "Ctrl+," },
        { id: "view-grid",    label: "View: Grid",            hint: "", picker: true },
        { id: "view-mixed",   label: "View: Folders, then a list", hint: "", picker: true },
        { id: "view-rows",    label: "View: List",            hint: "", picker: true },
        { id: "view-columns", label: "View: Browse",          hint: "F4", picker: true },
        { id: "sort-name",    label: "Sort by name",          hint: "", picker: true },
        { id: "sort-kind",    label: "Sort by kind",          hint: "", picker: true },
        { id: "sort-size",    label: "Sort by size",          hint: "", picker: true },
        { id: "sort-modified",label: "Sort by date",          hint: "", picker: true },
        { id: "toggle-hidden",label: "Toggle hidden files",   hint: "Ctrl+H", picker: true },
        { id: "toggle-sidebar", label: "Collapse or expand the sidebar", hint: "F8", picker: true },
        { id: "pin-here",     label: "Pin this folder to the sidebar", hint: "Ctrl+B" },
        { id: "recent",       label: "Recent files",          hint: "" },
        { id: "trash-view",   label: "Open the Trash",        hint: "" },
        { id: "up",           label: "Go up one folder",      hint: "", picker: true },
        { id: "reload",       label: "Reload this folder",    hint: "Ctrl+R", picker: true },
        { id: "bulk",         label: "Rename selection (edit the names)", hint: "F2" },
        { id: "bulk-pattern", label: "Rename selection by pattern",       hint: "" },
        { id: "compress",     label: "Compress to .tar.zst",  hint: "" },
        { id: "extract",      label: "Extract here",          hint: "" },
        { id: "send-copy",    label: "Copy to other pane",    hint: "F5" },
        { id: "send-move",    label: "Move to other pane",    hint: "F6" },
        { id: "device-send",  label: "Send a copy to a device…", hint: "" },
        { id: "device-sharing", label: "Share with iPhone, iPad or another device…", hint: "" },
        { id: "device-share-here", label: "Let devices open this folder…", hint: "" },
        { id: "template-menu", label: qsTr("New from template"), hint: "▸" },
        { id: "make-link",    label: "Make link",             hint: "" },
        { id: "run",          label: "Run program…",          hint: "" },
        { id: "permissions",  label: "Permissions…",          hint: "" },
        { id: "owner",        label: "Owner…",                hint: "" },
        { id: "paste-image",  label: "Paste image as file",   hint: "" },
        { id: "open-admin",   label: "Open as administrator", hint: "" },
        { id: "invert-selection", label: "Invert selection",  hint: "Ctrl+I", picker: true },
        { id: "deselect-all", label: "Select nothing",        hint: "Ctrl+Shift+A", picker: true },
        { id: "rename",       label: "Rename",                hint: "F2" },
        { id: "duplicate",    label: "Duplicate",             hint: "Ctrl+D" },
        { id: "copy",         label: "Copy",                  hint: "Ctrl+C" },
        { id: "cut",          label: "Cut",                   hint: "Ctrl+X" },
        { id: "paste",        label: "Paste here",            hint: "Ctrl+V" },
        { id: "terminal",     label: "Open terminal here",    hint: "" },
        { id: "trash",        label: "Move to Trash",         hint: "Delete" },
        { id: "tag-1",        label: "Tag red",                hint: "Alt+1" },
        { id: "tag-2",        label: "Tag orange",             hint: "Alt+2" },
        { id: "tag-3",        label: "Tag yellow",             hint: "Alt+3" },
        { id: "tag-4",        label: "Tag green",              hint: "Alt+4" },
        { id: "tag-5",        label: "Tag blue",               hint: "Alt+5" },
        { id: "tag-6",        label: "Tag purple",             hint: "Alt+6" },
        { id: "tag-7",        label: "Tag gray",               hint: "Alt+7" },
        { id: "tag-clear",    label: "Remove colour tags",     hint: "Alt+0" }
    ]

    ListModel { id: results }

    /// Emitted whenever the offered list changes, so the window can dump QA
    /// state at the moment the user would be reading it.
    signal resultsChanged()

    /// What the palette is offering, for tests and for the QA state dump.
    /// Reading the app's own answer beats reading pixels: the row below is
    /// low-contrast by design and OCR misses it.
    function inputText() { return input.text }
    function resultLabels() {
        const out = []
        for (let i = 0; i < results.count; i++) out.push(results.get(i).label)
        return out
    }

    /// Rebuild the offered list, then announce it. `rebuild` has an early
    /// return per branch, so the signal is emitted here rather than at the
    /// end of a function that usually does not reach its end.
    function rebuildAndAnnounce(text) {
        rebuild(text)
        root.resultsChanged()
    }

    function appendBrowserSuggestions(t) {
        // Remote places the user's config mentions. Listing them opens no
        // connection — "connect" is always a separate, deliberate choice.
        if (t.toLowerCase().startsWith("connect") || t.toLowerCase().startsWith("remote")) {
            let hosts = []
            try { hosts = JSON.parse(root.model.remote_suggestions()) } catch (e) { hosts = [] }
            for (let i = 0; i < hosts.length; i++) {
                const h = hosts[i]
                results.append({ kind: "action",
                                 label: (h.connected ? "Disconnect from " : "Connect to ")
                                        + h.alias + "  (" + h.host + ")"
                                        + (h.proxy ? " · via a jump host" : "")
                                        + (h.lost ? " · connection lost" : ""),
                                 payload: (h.connected ? "remote-off:" : "remote-on:") + h.alias })
            }
            // The full list: Tailscale devices, computers and cloud storage.
            results.append({ kind: "action",
                             label: "Connect… (computers, Tailscale devices, cloud storage)",
                             payload: "connect" })
            return true
        }

        // Cloud remotes the INSTALLED rclone has configured. Reading its
        // config opens no socket, exactly as SSH discovery does not.
        if (t.toLowerCase().startsWith("cloud")) {
            let remotes = []
            try { remotes = JSON.parse(root.model.cloud_suggestions()) } catch (e) { remotes = [] }
            // rclone missing or locked: say why, and do not pretend the
            // user simply has no cloud storage.
            if (remotes.length === 1 && remotes[0].unavailable) {
                results.append({ kind: "action", label: remotes[0].why, payload: "noop" })
                return true
            }
            if (remotes.length === 0) {
                results.append({ kind: "action",
                                 label: "No cloud storage configured — set one up with rclone",
                                 payload: "cloud-setup" })
                return true
            }
            for (let i = 0; i < remotes.length; i++) {
                const c = remotes[i]
                results.append({ kind: "action",
                                 label: (c.connected ? "Disconnect from " : "Connect to ")
                                        + c.name + "  (" + c.backend + ")",
                                 payload: (c.connected ? "cloud-off:" : "cloud-on:") + c.name })
            }
            results.append({ kind: "action",
                             label: "Add cloud storage (opens rclone config)",
                             payload: "cloud-setup" })
            return true
        }

        // "Open with" lists what the SYSTEM says can open this file. Not a
        // command line: Gust never runs something the user typed.
        if (t.toLowerCase().startsWith("open with") || t.toLowerCase() === "open") {
            let apps = []
            try { apps = JSON.parse(root.model.open_with_list(root.model.cursor)) }
            catch (e) { apps = [] }
            if (apps.length === 0) {
                results.append({ kind: "action",
                                 label: "No application is registered for this file",
                                 payload: "noop" })
                return true
            }
            for (let i = 0; i < apps.length; i++) {
                const a = apps[i]
                results.append({ kind: "action",
                                 label: "Open with " + a.name
                                        + (a.default ? "  (default)" : ""),
                                 payload: "openwith:" + a.id })
            }
            return true
        }

        // A shared folder is asked for, never guessed: discovery can be
        // unavailable or incomplete (plan §3).
        if (t.toLowerCase().startsWith("share") || t.toLowerCase().startsWith("nas")
            || t.toLowerCase().startsWith("smb")) {
            if (t.toLowerCase().startsWith("share")) {
                // "Share folder" is how people ask for folder access, even
                // though the action itself is named for what devices can do.
                for (const entry of [
                    { kind: "action", label: "Share with iPhone, iPad or another device…", payload: "device-sharing",
                      keys: ["share with iphone, ipad or another device"] },
                    { kind: "action", label: "Let devices open this folder…", payload: "device-share-here",
                      keys: ["share this folder", "share folder"] }
                ]) {
                    if (entry.keys.some(k => k.startsWith(t.toLowerCase())))
                        results.append({ kind: entry.kind, label: entry.label, payload: entry.payload })
                }
            }
            results.append({ kind: "action",
                             label: "Add a shared folder (SMB)",
                             payload: "share-add" })
            return true
        }

        // Devices the kernel reports. Listing them mounts nothing.
        if (t.toLowerCase().startsWith("device") || t.toLowerCase().startsWith("eject")) {
            let devs = []
            try { devs = JSON.parse(root.model.devices_json()) } catch (e) { devs = [] }
            if (devs.length === 0) {
                results.append({ kind: "action",
                                 label: "No removable devices attached",
                                 payload: "noop" })
                return true
            }
            for (let i = 0; i < devs.length; i++) {
                const dv = devs[i]
                if (dv.empty) {
                    results.append({ kind: "action",
                                     label: dv.label + " — " + dv.state,
                                     payload: "noop" })
                } else if (dv.mounted) {
                    results.append({ kind: "action",
                                     label: "Eject " + dv.label,
                                     payload: "device-eject:" + dv.path })
                } else {
                    results.append({ kind: "action",
                                     label: "Mount " + dv.label,
                                     payload: "device-mount:" + dv.path })
                }
            }
            return true
        }

        return false
    }

    function filterRow(t) {
        return { kind: "action", label: "Filter this folder for \"" + t + "\"", payload: "filter:" + t,
                 hint: "current folder only" }
    }

    function rebuild(text) {
        results.clear()
        const t = text.trim()

        if (!root.picker && appendBrowserSuggestions(t)) return

        // "find NAME" searches this folder AND BELOW — a different, explicit
        // scope from the filter, which only ever touches the current folder.
        if (t.toLowerCase().startsWith("find ")) {
            const needle = t.substring(5).trim()
            if (needle.length > 0) {
                results.append({ kind: "action",
                                 label: "Find \"" + needle + "\" in this folder and below",
                                 payload: "find:" + needle })
                return
            }
        }

        // "grep NEEDLE" searches what is INSIDE files, not their names.
        // Explicitly scoped and cancellable, like find (DESIGN §6.10).
        if (t.toLowerCase().startsWith("grep ")) {
            const inside = t.substring(5).trim()
            if (inside.length > 0) {
                results.append({ kind: "action",
                                 label: "Search inside files for \"" + inside
                                        + "\" in this folder and below",
                                 payload: "grep:" + inside })
                return
            }
        }

        // A leading / or ~ is a path, not an action.
        if (t.startsWith("/") || t.startsWith("~")) {
            results.append({ kind: "path", label: "Go to " + t, payload: t,
                             hint: "Enter" })
            return
        }
        const lower = t.toLowerCase()
        const folders = jumpRows(t, root.jumpFirst ? 6 : 3)
        if (root.jumpFirst) {
            // The places in the sidebar by name, then folders used before.
            const own = root.places.filter(p => p.label.toLowerCase().indexOf(lower) !== -1)
            for (const p of own) results.append({ kind: "path", label: p.label, payload: p.path, hint: p.hint })
            for (const f of folders)
                if (!own.some(p => p.path === f.payload)) results.append(f)
            if (t !== "" && !root.picker)
                results.append({ kind: "action", label: qsTr("Search everywhere for \"%1\"").arg(t), payload: "search:" + t, hint: "Ctrl+F" })
            else if (t !== "") results.append(filterRow(t))
            return
        }
        // As typed first, then any that has all the words: "open trash"
        // is how one asks for "Open the Trash".
        const words = lower.split(/\s+/)
        const spread = []
        for (var i = 0; i < allActions.length; i++) {
            const a = allActions[i]
            if (root.picker && !a.picker) continue
            if (a.id === "template-menu" && !root.canUseTemplates) continue
            const label = a.label.toLowerCase()
            const row = { kind: "action", label: a.label, payload: a.id, hint: a.hint }
            if (label.indexOf(lower) !== -1) results.append(row)
            else if (words.length > 1 && words.every(w => label.indexOf(w) !== -1)) spread.push(row)
        }
        for (const row of spread) results.append(row)
        // The user's own actions that fit the selection.
        if (!root.picker) {
            let custom = []
            try { custom = JSON.parse(root.model.custom_actions_json()).actions } catch (e) { custom = [] }
            for (const c of custom)
                if (lower === "" || c.name.toLowerCase().indexOf(lower) !== -1)
                    results.append({ kind: "action", label: c.name, payload: "custom:" + c.id, hint: "action" })
        }
        for (const f of folders) results.append(f)
        // Scope is stated explicitly — never an implicit recursive crawl.
        if (t.length > 0) {
            results.append(filterRow(t))
        }
    }

    /// An icon for a command; places have the folder's own.
    readonly property var icons: ({
        "new-tab": "plus", "close-tab": "close", split: "split", unsplit: "split", "new-folder": "new-folder",
        "new-file": "documents", connect: "drive", keys: "keys", settings: "settings", undo: "undo",
        "toggle-hidden": "preview", reload: "refresh", search: "search", "search-here": "search", grep: "search",
        trash: "trash", "trash-view": "trash", "empty-trash": "trash", rename: "edit", bulk: "edit", copy: "copy",
        cut: "cut", paste: "paste", duplicate: "copy", compress: "archive", extract: "archive", permissions: "lock",
        owner: "user", terminal: "terminal", "open-admin": "shield", quicklook: "expand", recent: "recent",
        "view-grid": "grid", "view-rows": "rows", "view-mixed": "folder", "toggle-browse": "browse",
        "pin-here": "pin", "pin-row": "pin", "select-all": "check", "open-with": "open", run: "play",
        "template-menu": "templates", "make-link": "link", "copy-path": "link"
    })
    function iconOf(kind, payload) {
        if (icons[payload]) return icons[payload]
        if (payload.startsWith("filter:")) return "filter"
        if (payload.startsWith("search:")) return "search"
        if (payload.startsWith("sort")) return "sort"
        if (payload.startsWith("tag")) return "tag"
        if (payload.startsWith("device-")) return "share"
        if (payload.startsWith("openwith:")) return "open"
        return "next"
    }

    Rectangle {
        anchors.fill: parent
        color: Tokens.scrim
        MouseArea { anchors.fill: parent; onClicked: root.close(); onWheel: (wheel) => { wheel.accepted = true } }
    }

    Sheet {
        id: card
        anchors.horizontalCenter: parent.horizontalCenter
        // Its top stays put while the list under it changes length.
        y: Math.round(Math.max(parent.height * 0.05, (parent.height - tallest) / 2))
        readonly property real tallest: Math.min(parent.height * 0.9, headHeight + caption.height + list.rowSize * 8)
        width: Math.min(parent.width * 0.92, Tokens.px(710))
        height: Math.min(tallest, headHeight + caption.height + results.count * list.rowSize + Tokens.borderWidth)
        lit: input.activeFocus
        icon: root.jumpFirst ? "folder" : "menu"
        onDismissed: root.close()

        heading: TextInput {
            id: input
            objectName: "paletteInput"
            anchors.fill: parent
            verticalAlignment: TextInput.AlignVCenter
            clip: true
            color: Tokens.foreground
            font.family: Tokens.fontFamily
            font.pixelSize: Math.round((Tokens.fontTitle + Tokens.fontHeading) / 2)
            selectionColor: Tokens.accent
            selectedTextColor: Tokens.background
            selectByMouse: true
            // A text field owns its keys: file shortcuts must not fire
            // while typing here (plan §8).
            onTextChanged: {
                if (root.model) root.model.jump_stop()
                root.rebuildAndAnnounce(text)
            }
            Keys.onEscapePressed: root.close()
            Keys.onPressed: (event) => {
                if (root.jumpFirst && event.key === Qt.Key_L
                        && event.modifiers === Qt.ControlModifier && !input.inputMethodComposing) {
                    input.selectAll()
                    event.accepted = true
                }
            }
            // Tab: complete a typed path like a shell; on a folder
            // row, put its path in the box to keep going deeper.
            Keys.onTabPressed: (event) => {
                event.accepted = true
                const t = input.text
                if (t.startsWith("/") || t.startsWith("~")) {
                    root.model.jump_complete(t)
                    return
                }
                if (results.count > 0) {
                    const it = results.get(Math.max(0, list.currentIndex))
                    if (it.kind === "path") {
                        input.text = it.payload + "/"
                        input.cursorPosition = input.text.length
                    }
                }
            }
            Keys.onReturnPressed: root.accept()
            Keys.onEnterPressed: root.accept()
            Keys.onDownPressed: list.currentIndex = Math.min(list.currentIndex + 1, results.count - 1)
            Keys.onUpPressed: list.currentIndex = Math.max(list.currentIndex - 1, 0)

            Accessible.role: Accessible.EditableText
            Accessible.name: "Command and path input"
            Text {
                textFormat: Text.PlainText
                anchors.fill: parent
                verticalAlignment: Text.AlignVCenter
                visible: input.text === "" && !input.inputMethodComposing
                text: root.jumpFirst ? qsTr("Go to a folder or path") : qsTr("Find a command")
                color: Tokens.foregroundDim
                font: input.font
                elide: Text.ElideRight
            }
        }

        Text {
            id: caption
            textFormat: Text.PlainText
            x: Tokens.px(20)
            height: Tokens.px(45)
            verticalAlignment: Text.AlignVCenter
            text: root.jumpFirst ? qsTr("Locations") : qsTr("Commands")
            color: Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
        }
        ListView {
            id: list
            readonly property real rowSize: Tokens.px(root.jumpFirst ? 57 : 50)
            WheelScroll { view: list }
            x: Tokens.borderWidth
            y: caption.height
            width: parent.width - x * 2
            height: Math.max(0, parent.height - y)
            model: results
            clip: true
            currentIndex: 0
            highlightMoveDuration: 0
            boundsBehavior: Flickable.StopAtBounds

            delegate: Rectangle {
                id: hit
                readonly property bool lit: index === list.currentIndex
                readonly property bool place: model.kind === "path"
                width: list.width
                height: list.rowSize
                color: lit ? Tokens.pick : hitMouse.containsMouse ? Tokens.hover : "transparent"
                Rectangle {
                    visible: hit.lit
                    width: Tokens.borderWidth * 3
                    height: parent.height
                    color: Tokens.accent
                }
                Item {
                    id: hitArt
                    x: Tokens.px(19)
                    width: Tokens.px(40)
                    height: parent.height
                    FileIcon {
                        visible: hit.place
                        anchors.centerIn: parent
                        size: Tokens.px(36)
                        look: hit.place ? Tokens.iconLook("d:" + model.payload) || "folder" : ""
                        open: hit.lit
                    }
                    Glyph {
                        visible: !hit.place
                        anchors.centerIn: parent
                        name: hit.place ? "" : root.iconOf(model.kind, model.payload)
                        color: hit.lit ? Tokens.foreground : Tokens.foregroundDim
                    }
                }
                Text {
                    textFormat: Text.PlainText
                    anchors.verticalCenter: parent.verticalCenter
                    x: hitArt.x + hitArt.width + Tokens.px(14)
                    width: Math.max(0, hintText.x - x - Tokens.spaceXl)
                    text: model.label
                    color: Tokens.foreground
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontBody
                    font.weight: Font.Medium
                    elide: hit.place ? Text.ElideMiddle : Text.ElideRight
                }
                Text {
                    textFormat: Text.PlainText
                    id: hintText
                    anchors.right: parent.right
                    anchors.rightMargin: Tokens.px(20)
                    anchors.verticalCenter: parent.verticalCenter
                    text: model.hint
                    color: hit.lit ? Tokens.foreground : Tokens.foregroundDim
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontCaption
                    font.weight: Font.Medium
                }
                MouseArea {
                    id: hitMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: { list.currentIndex = index; root.accept() }
                }

                Accessible.role: Accessible.ListItem
                Accessible.name: model.label + " " + model.hint
            }
        }
        ScrollIndicator { target: list }
    }

    function accept() {
        if (results.count === 0) return
        const item = results.get(Math.max(0, list.currentIndex))
        if (item.kind === "path") root.navigateRequested(item.payload)
        else root.actionRequested(item.payload)
        root.close()
    }

    Accessible.role: Accessible.Dialog
    Accessible.name: "Command palette"
}
