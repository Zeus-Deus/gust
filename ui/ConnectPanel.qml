import QtQuick
import com.gust.app

// Connect to another computer or to cloud storage (DESIGN §6.4.1).
//
// One list of everything Gust knows how to reach: Tailscale devices, the
// computers in ~/.ssh/config, and rclone's cloud remotes, plus "add a
// shared folder" and "add cloud storage". Opening this panel connects to
// nothing; each row's Connect is the first moment a device is contacted.
Item {
    id: root
    anchors.fill: parent
    visible: open
    z: 60

    property bool open: false
    property bool picker: false
    /// The parsed places_json from the model.
    property var places: ({})
    property var operation: null
    property var shareChoices: null
    property bool sshCheck: false
    property bool sshRetry: false
    readonly property bool canCancelConnect: root.busy && (root.sshCheck || root.operation.op === "share-browse")
    readonly property bool busy: root.operation !== null
    property string feedbackTitle: ""
    property string feedbackBody: ""
    property bool feedbackFailed: false
    readonly property bool needsSshfs: root.places.sshfs === false && (root.places.computers || []).length > 0
    property string supportKey: ""
    readonly property var requirement: {
        const key = root.supportKey || (root.needsSshfs ? "ssh" : "")
        return (root.places.setup || []).find(r => r.key === key)
            || (key === "ssh" && root.needsSshfs ? {key: "ssh", packages: ["sshfs"], installable: false} : null)
    }
    readonly property bool missingSupport: root.requirement !== null && root.requirement.packages.length > 0
    readonly property bool canInstallSupport: !root.picker && !root.busy && root.missingSupport && root.requirement.installable
    readonly property bool checkingSupport: root.supportKey !== "" && root.requirement === null
    readonly property bool supportReady: root.supportKey !== "" && root.requirement !== null && !root.missingSupport
    readonly property string supportTitle: {
        const key = root.requirement ? root.requirement.key : ""
        const titles = {ssh: qsTr("Set up computer connections"), cloud: qsTr("Set up cloud storage"),
            apple: qsTr("Set up Apple devices"), android: qsTr("Set up Android devices"),
            camera: qsTr("Set up cameras"), smb: qsTr("Set up Windows shares"), nfs: qsTr("Set up NFS shares")}
        return titles[key] || qsTr("Set up connection support")
    }
    readonly property string statusTitle: root.feedbackTitle || (root.checkingSupport ? qsTr("Checking connection support…")
        : root.missingSupport ? root.supportTitle : root.supportReady ? qsTr("Connection support is installed") : "")
    readonly property string statusBody: root.feedbackTitle ? root.feedbackBody : root.checkingSupport
        ? "" : root.missingSupport
        ? (root.requirement.installable
           ? qsTr("Needs %1.").arg(root.requirement.packages.join(", "))
           : qsTr("Needs %1. Install it with your package manager, then check again.").arg(root.requirement.packages.join(", ")))
        : root.supportReady ? qsTr("Choose what to connect to.") : ""
    function showSupport(key) {
        root.show()
        if (!root.busy) {
            root.supportKey = key
            root.feedbackTitle = ""; root.feedbackBody = ""; root.feedbackFailed = false
            if (root.checkingSupport) root.refreshRequested()
        }
    }
    function installSupport() {
        if (!root.canInstallSupport) return
        root.actionRequested("setup-install:" + root.requirement.key)
    }
    signal refreshRequested()
    property int current: 0
    property string selectionKey: ""
    /// One member's stable route key identifies the selected computer even
    /// when discovery refreshes its objects or changes its display label.
    property string routeKey: ""
    readonly property var selectedComputer: {
        for (const c of (root.places.computers || []))
            if (c.routes.some(r => r.kind + ":" + r.name === root.routeKey)) return c
        return null
    }

    /// kind is "tailnet", "ssh" or "cloud".
    signal connectRequested(string kind, string name, string target, string user, string label)
    signal openRequested(string path)
    signal disconnectRequested(string kind, string name)
    signal actionRequested(string action)
    signal closed()
    signal openSshCheckRequested()
    signal cancelConnectRequested()
    signal retrySshRequested()

    function show() {
        if (!root.busy) root.supportKey = ""
        root.routeKey = ""
        root.selectionKey = ""
        root.current = 0
        root.open = true
        Qt.callLater(() => {
            if (root.selectionKey === "" && !root.actionable(root.current)) root.step(1)
            keys.forceActiveFocus()
        })
    }
    function showRoutes(key) {
        root.routeKey = key
        root.selectionKey = ""
        root.current = 0
        root.open = true
        Qt.callLater(() => {
            const usable = root.rows.findIndex(r => r.type === "place" && !r.lost
                && (r.kind === "ssh" || r.available !== false) && r.online !== false)
            if (usable >= 0) root.select(usable)
            else root.step(1)
            keys.forceActiveFocus()
        })
    }
    function showShares(server, choices) {
        root.shareChoices = {server: server, items: choices}
        root.selectionKey = ""
        root.current = choices.length > 0 ? 1 : 0
        root.select(root.current)
        root.refocus()
    }
    function back() {
        if (root.shareChoices !== null) {
            root.shareChoices = null
            root.show()
        } else if (root.routeKey !== "") {
            root.routeKey = ""
            root.selectionKey = ""
            root.current = 0
            Qt.callLater(() => root.step(1))
        } else root.hide()
    }
    function beginFeedback(op, name, title) {
        if (root.busy) return false
        root.operation = {op: op, name: name}
        root.shareChoices = null
        root.sshCheck = false
        root.sshRetry = false
        root.feedbackTitle = title
        root.feedbackBody = ""
        root.feedbackFailed = false
        root.open = true
        Qt.callLater(() => { if (root.open) keys.forceActiveFocus() })
        return true
    }
    function completeFeedback(op, name, message) {
        const pending = root.operation
        // Share labels are canonicalised by the worker; an empty pending
        // name matches that one operation. Empty failure names are worker-start failures.
        if (!pending || pending.op !== op || (pending.name !== "" && name !== "" && pending.name !== name)) return false
        root.operation = null
        root.sshRetry = root.sshCheck && message !== ""
        root.sshCheck = false
        if (root.open && root.sshRetry) Qt.callLater(root.refocus)
        root.feedbackFailed = message !== ""
        root.feedbackTitle = message !== "" ? qsTr("Connection problem") : ""
        root.feedbackBody = message
        if (message === "" && root.open && (op.endsWith("-connect") || op === "share" || op === "phone-open")) root.hide()
        return true
    }
    function showFeedback(title, body, failed) {
        if (!root.busy) {
            root.feedbackTitle = title
            root.feedbackBody = body
            root.feedbackFailed = failed
        }
        root.open = true
        Qt.callLater(() => { if (root.open) keys.forceActiveFocus() })
    }
    function checkAgain() {
        if (root.busy) return
        root.feedbackTitle = ""; root.feedbackBody = ""; root.feedbackFailed = false
        root.sshRetry = false
        root.refreshRequested()
    }
    onStatusTitleChanged: noticeView.contentY = 0
    function hide() { root.open = false; root.closed() }
    /// Take the keyboard back (after a prompt on top of the panel closed).
    function refocus() { if (root.open) keys.forceActiveFocus() }

    function independentAlternate(lost, candidate) {
        if (candidate.kind + ":" + candidate.name === lost.kind + ":" + lost.name
            || candidate.lost || candidate.available === false || candidate.online === false) return false
        if (lost.requires_tailnet && candidate.requires_tailnet) return false
        const endpoints = lost.endpoint_ids || []
        if ((candidate.endpoint_ids || []).some(x => endpoints.indexOf(x) >= 0)) return false
        return true
    }

    /// A recovery suggestion never starts a connection or changes a mount.
    /// Only the currently browsed place may interrupt with a new suggestion.
    function recoveryCandidate(alreadyLost, location) {
        for (const c of (root.places.computers || [])) {
            for (const r of c.routes) {
                const key = r.kind + ":" + r.name
                if (!r.connected || !r.lost || alreadyLost.indexOf(key) >= 0 || !r.path) continue
                if (location !== r.path && !location.startsWith(r.path + "/")) continue
                if (c.routes.some(x => root.independentAlternate(r, x))) return key
            }
        }
        return ""
    }

    /// The rows on screen: section headings, places, notes and actions.
    readonly property var rows: {
        const p = root.places || {}
        const out = []
        const note = (t) => out.push({ type: "note", text: t })
        if (root.shareChoices !== null) {
            out.push({ type: "action", action: "back", text: qsTr("Back to connections") })
            for (const share of root.shareChoices.items)
                out.push({ type: "action", action: "share-choice:" + share.uri, text: share.name })
            if (root.shareChoices.items.length === 0) note(qsTr("No shared folders found"))
            return out
        }
        if (root.selectedComputer) {
            out.push({ type: "action", action: "back", text: qsTr("Back to computers") })
            note(qsTr("Interrupted file operations are not retried."))
            if (p.tailnetError) note(p.tailnetError)
            for (const r of root.selectedComputer.routes) {
                const via = r.kind === "tailnet" ? qsTr("Tailscale") : qsTr("SSH config")
                out.push(Object.assign({}, r, { type: "place", label: r.name + " · " + via,
                    extra: r.available === false ? qsTr("unavailable")
                           : r.kind === "tailnet" && !r.online ? qsTr("offline") : "" }))
            }
            return out
        }
        out.push({ type: "head", text: qsTr("Computers") })
        if (p.tailnetError) note(p.tailnetError)
        const computers = p.computers || []
        if (computers.length === 0) note(qsTr("None in Tailscale or SSH config"))
        for (const c of computers) {
            const routes = c.routes || []
            if (routes.length === 0) continue
            const active = routes.find(r => r.connected && !r.lost)
            const r = active || routes[0]
            const vias = []
            if (routes.some(x => x.kind === "tailnet")) vias.push(qsTr("Tailscale"))
            if (routes.some(x => x.kind === "ssh")) vias.push(qsTr("SSH config"))
            const description = vias.join(" · ")
            out.push(Object.assign({}, r, { type: "place", label: c.name, computer: c,
                detail: description, extra: active ? qsTr("via %1").arg(active.name) : "",
                lost: !active && routes.some(x => x.lost) }))
        }

        const mobile = p.mobile || []
        if (!root.picker && mobile.length > 0) {
            out.push({ type: "head", text: qsTr("Phones and tablets") })
            for (const device of mobile)
                out.push(Object.assign({}, device, { type: "place", kind: "mobile", label: device.name,
                    detail: qsTr("Send and get files"), connected: false, lost: false,
                    extra: device.online ? "" : qsTr("offline") }))
        }

        out.push({ type: "head", text: qsTr("Cloud storage (rclone)") })
        const cl = p.cloud || []
        if (p.cloudError) note(p.cloudError)
        else if (cl.length === 0) note(qsTr("None set up yet"))
        for (const c of cl)
            out.push({ type: "place", kind: "cloud", name: c.name, detail: c.detail, extra: "",
                       online: true, connected: c.connected, lost: c.lost, path: c.path, user: "" })

        out.push({ type: "head", text: qsTr("Add") })
        if (!root.picker)
            out.push({ type: "action", action: "cloud-setup", text: qsTr("Add cloud storage…") })
        out.push({ type: "action", action: "share-add", text: qsTr("Add a Windows or NFS share…") })
        if (!root.picker)
            out.push({ type: "action", action: "device-sharing", text: qsTr("Send or get files…") })
        return out
    }
    /// The height of the rows, summed by type, BEFORE any delegate exists
    /// (a note's text is assumed to fit on two lines at most).
    readonly property real rowsHeight: {
        let h = 0
        for (const r of root.rows)
            h += r.type === "head" ? Tokens.px(48)
               : r.type === "note" ? Math.max(Tokens.px(38), Tokens.fontSmall * 2.8 + Tokens.spaceSm)
               : r.type === "place" ? Tokens.px(63) : Tokens.px(50)
        return h
    }
    /// Rows that Enter can act on.
    function actionable(i) { return i >= 0 && i < rows.length && (rows[i].type === "place" || rows[i].type === "action") }
    function select(i) {
        root.current = i
        const r = root.rows[i]
        root.selectionKey = !r ? "" : r.type === "action" ? "action:" + r.action : r.kind + ":" + r.name
    }
    function step(d) {
        let i = root.current
        for (let n = 0; n < rows.length; n++) {
            i = Math.max(0, Math.min(rows.length - 1, i + d))
            if (actionable(i)) { root.select(i); list.positionViewAtIndex(i, ListView.Contain); return }
        }
    }
    onRowsChanged: {
        if (root.selectionKey === "") {
            if (!actionable(root.current)) Qt.callLater(() => { if (root.selectionKey === "") root.step(1) })
        } else {
            root.current = root.rows.findIndex(r =>
                r.type === "action" ? "action:" + r.action === root.selectionKey
                : r.type === "place" && (r.kind + ":" + r.name === root.selectionKey
                    || (r.computer && r.computer.routes.some(x => x.kind + ":" + x.name === root.selectionKey))))
        }
    }

    function activate(i) {
        if (root.busy) return
        const r = rows[i]
        if (!r) return
        if (r.type === "action") {
            if (r.action === "back") root.back()
            else root.actionRequested(r.action)
            return
        }
        if (r.type !== "place") return
        if (r.kind === "mobile") { root.actionRequested("device-share:" + r.name); return }
        if (r.connected && !r.lost) { root.openRequested(r.path); return }
        if (r.computer && r.computer.routes.length > 1) {
            root.showRoutes(r.kind + ":" + r.name)
            return
        }
        if (r.lost || (r.kind !== "ssh" && r.available === false)) return
        const connection = r.computer ? r.computer.routes[0] : r
        root.connectRequested(connection.kind, connection.name, connection.target || connection.detail,
                              connection.user || root.places.localUser || "", r.label)
    }

    /// Window points of each row's buttons, "kind:name" for the main one and
    /// "kind:name:off" for Disconnect (qa).
    function buttonPoints() {
        const out = {}
        for (let i = 0; i < list.count; i++) {
            const it = list.itemAtIndex(i)
            if (!it || !it.mainButton) continue
            const r = rows[i]
            const key = r.type === "action" ? "action:" + r.action : r.kind + ":" + r.name
            const b = it.mainButton
            if (b.visible) {
                const p = b.mapToItem(null, b.width / 2, b.height / 2)
                out[key] = [Math.round(p.x), Math.round(p.y)]
            }
            const o = it.offButton
            if (o && o.visible) {
                const q = o.mapToItem(null, o.width / 2, o.height / 2)
                out[key + ":off"] = [Math.round(q.x), Math.round(q.y)]
            }
        }
        if (root.open && installButton.visible && root.requirement) {
            const p = installButton.mapToItem(null, installButton.width / 2, installButton.height / 2)
            out["setup-install:" + root.requirement.key] = [Math.round(p.x), Math.round(p.y)]
        }
        return out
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
            if (event.key === Qt.Key_Escape || event.key === Qt.Key_Left) { root.back(); event.accepted = true }
            else if (event.key === Qt.Key_Right) {
                const r = root.rows[root.current]
                if (r && r.computer && r.computer.routes.length > 1) root.showRoutes(r.kind + ":" + r.name)
                event.accepted = true
            }
            else if (event.key === Qt.Key_Tab && root.canCancelConnect) {
                if (loginButton.visible) loginButton.forceActiveFocus()
                else cancelButton.forceActiveFocus()
                event.accepted = true
            }
            else if (event.key === Qt.Key_R) {
                if (root.sshRetry) root.retrySshRequested()
                else root.checkAgain()
                event.accepted = true
            }
            else if (event.key === Qt.Key_Down) { root.step(1); event.accepted = true }
            else if (event.key === Qt.Key_Up) { root.step(-1); event.accepted = true }
            else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                root.activate(root.current); event.accepted = true
            }
        }
    }

    Sheet {
        id: card
        objectName: "connectPanel"
        anchors.centerIn: parent
        width: Math.min(parent.width * 0.94, Tokens.px(760))
        // Sized from what it lists, so a short list is a short card. A long
        // list scrolls.
        height: Math.min(parent.height * 0.92, Math.round(headHeight + head.implicitHeight + Tokens.px(17) * 2
                                                          + root.rowsHeight + Tokens.px(16)))
        title: root.shareChoices !== null ? qsTr("Shares on %1").arg(root.shareChoices.server)
               : root.selectedComputer ? qsTr("Connections to %1").arg(root.selectedComputer.name) : qsTr("Connect to a device")
        closeName: "connectClose"
        onDismissed: root.hide()

        Column {
            id: head
            x: Tokens.px(21)
            y: Tokens.px(17)
            width: parent.width - x * 2
            spacing: Tokens.px(12)
            Text {
                textFormat: Text.PlainText
                width: parent.width
                visible: root.shareChoices === null
                text: qsTr("Other computers and cloud storage, as folders.")
                color: Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
                wrapMode: Text.Wrap
            }
            Rectangle {
                id: notice
                objectName: "connectionNotice"
                visible: root.statusTitle !== "" && root.shareChoices === null
                width: parent.width
                height: visible ? Math.min(noticeContents.implicitHeight + noticeActions.height + Tokens.spaceSm + Tokens.px(14) * 2,
                                           Math.max(Tokens.controlHeight * 2, root.height * 0.30)) : 0
                color: Tokens.mix(root.feedbackFailed ? Tokens.danger : Tokens.accent, 0.1, Tokens.background)
                radius: Tokens.radius
                Rectangle {
                    width: Tokens.borderWidth * 3
                    height: parent.height
                    color: root.feedbackFailed ? Tokens.danger : Tokens.accent
                }
                Flickable {
                    id: noticeView
                    anchors.top: parent.top
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: noticeActions.top
                    anchors.margins: Tokens.px(14)
                    anchors.leftMargin: Tokens.px(17)
                    anchors.bottomMargin: Tokens.spaceSm
                    contentHeight: noticeContents.implicitHeight
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    WheelScroll { view: noticeView }
                    Column {
                        id: noticeContents
                        width: parent.width
                        spacing: Tokens.spaceSm
                        Text {
                            objectName: "connectionNoticeTitle"
                            width: parent.width
                            text: root.statusTitle
                            textFormat: Text.PlainText
                            color: Tokens.foreground
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontBody
                            font.weight: Font.DemiBold
                            wrapMode: Text.Wrap
                        }
                        Text {
                            width: parent.width
                            text: root.statusBody
                            textFormat: Text.PlainText
                            color: Tokens.foreground
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                            wrapMode: Text.Wrap
                        }
                    }
                }
                Row {
                    id: noticeActions
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.margins: Tokens.px(14)
                    anchors.leftMargin: Tokens.px(17)
                    spacing: Tokens.px(8)
                    height: root.busy && !root.canCancelConnect ? 0 : Tokens.controlHeight
                    SharingButton {
                        id: loginButton
                        visible: root.sshCheck
                        text: qsTr("Open login page")
                        onClicked: root.openSshCheckRequested()
                        onFocusStep: (direction) => direction > 0 ? cancelButton.forceActiveFocus() : keys.forceActiveFocus()
                    }
                    SharingButton {
                        id: cancelButton
                        visible: root.canCancelConnect
                        text: qsTr("Cancel")
                        onClicked: root.cancelConnectRequested()
                        onFocusStep: (direction) => direction < 0 && loginButton.visible
                            ? loginButton.forceActiveFocus() : keys.forceActiveFocus()
                    }
                    SharingButton {
                        visible: root.sshRetry
                        text: qsTr("Retry")
                        onClicked: root.retrySshRequested()
                        onFocusStep: keys.forceActiveFocus()
                    }
                    PushButton {
                        id: installButton
                        objectName: "connectionInstallSupport"
                        visible: root.canInstallSupport
                        raised: true
                        label: qsTr("Install support")
                        activeFocusOnTab: true
                        onClicked: root.installSupport()
                        Keys.onReturnPressed: root.installSupport()
                        Keys.onEnterPressed: root.installSupport()
                        Keys.onSpacePressed: root.installSupport()
                        Accessible.name: qsTr("Install missing connection support")
                    }
                    PushButton {
                        objectName: "connectionCheckAgain"
                        visible: !root.busy && !root.sshRetry && root.shareChoices === null
                        icon: "refresh"
                        label: qsTr("Check again")
                        onClicked: root.checkAgain()
                        Accessible.name: qsTr("Check connection requirements again")
                    }
                }
            }
        }

        ListView {
            id: list
            WheelScroll { view: list }
            objectName: "connectList"
            anchors.top: head.bottom
            anchors.topMargin: Tokens.px(8)
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.leftMargin: Tokens.borderWidth
            anchors.rightMargin: Tokens.borderWidth
            anchors.bottomMargin: Tokens.px(8)
            highlightMoveDuration: 0
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            // Discovery continues while closed. Only build the buttons
            // and labels for a snapshot when someone can see them.
            model: root.open ? root.rows : []
            currentIndex: root.current
            delegate: Item {
                id: row
                required property var modelData
                required property int index
                readonly property bool isPlace: modelData.type === "place"
                readonly property bool isAction: modelData.type === "action"
                property alias mainButton: mainBtn
                property alias offButton: offBtn
                width: list.width
                height: modelData.type === "head" ? Tokens.px(48)
                      : modelData.type === "note" ? Math.max(Tokens.px(38), noteText.implicitHeight + Tokens.spaceSm)
                      : isPlace ? Tokens.px(63) : Tokens.px(50)

                // Section heading.
                Text {
                    textFormat: Text.PlainText
                    visible: row.modelData.type === "head"
                    x: Tokens.px(20)
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: Tokens.px(8)
                    text: row.modelData.text || ""
                    color: Tokens.foregroundDim
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                    font.weight: Font.DemiBold
                }
                // Why a section is empty, in words.
                Text {
                    id: noteText
                    visible: row.modelData.type === "note"
                    x: Tokens.px(20)
                    width: parent.width - x * 2
                    anchors.verticalCenter: parent.verticalCenter
                    text: row.modelData.text || ""
                    color: Tokens.foregroundDim
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontSmall
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                }

                SheetRow {
                    anchors.fill: parent
                    visible: row.isPlace || row.isAction
                    current: row.index === root.current
                    faded: row.isPlace && !row.modelData.online
                    icon: row.isAction ? ({ back: "back", "cloud-setup": "cloud", "share-add": "network", "device-sharing": "share" })[row.modelData.action] || "plus"
                        : row.modelData.kind === "mobile" ? "phone" : row.modelData.kind === "cloud" ? "cloud"
                        : row.modelData.kind === "share" ? "network" : "server"
                    title: (row.isAction ? row.modelData.text : row.modelData.label || row.modelData.name) || ""
                    // State in words, never colour alone.
                    detail: !row.isPlace ? ""
                          : [row.modelData.computer ? row.modelData.detail
                             : (row.modelData.user ? row.modelData.user + "@" : "") + row.modelData.detail
                               + (row.modelData.port ? ":" + row.modelData.port : ""),
                             row.modelData.computer || row.modelData.kind === "mobile" ? "" : row.modelData.remote_path || qsTr("login folder"),
                             row.modelData.extra,
                             row.modelData.lost ? qsTr("connection lost")
                             : row.modelData.connected ? qsTr("connected") : ""]
                            .filter(x => x).join("  ·  ")
                    detailInk: row.isPlace && row.modelData.lost ? Tokens.danger
                             : row.isPlace && row.modelData.connected ? Tokens.hot
                             : current ? Tokens.foreground : Tokens.foregroundDim
                    onChosen: root.select(row.index)
                    onActivated: root.activate(row.index)

                    PushButton {
                        visible: row.isPlace && !!row.modelData.computer
                                 && row.modelData.computer.routes.length > 1
                                 && row.modelData.connected && !row.modelData.lost
                        label: qsTr("Connections…")
                        onClicked: root.showRoutes(row.modelData.kind + ":" + row.modelData.name)
                        Accessible.name: qsTr("Connections to %1").arg(row.modelData.label || "")
                    }
                    PushButton {
                        id: offBtn
                        objectName: "connectOff"
                        visible: row.isPlace && row.modelData.connected
                        available: !root.busy
                        label: qsTr("Disconnect")
                        onClicked: { root.select(row.index); root.disconnectRequested(row.modelData.kind, row.modelData.name) }
                        Accessible.name: qsTr("Disconnect %1").arg(row.modelData.name || "")
                    }
                    PushButton {
                        id: mainBtn
                        objectName: "connectMain"
                        visible: row.isPlace || row.isAction
                        // The one that is chosen is the one to press.
                        raised: row.index === root.current
                        focused: false
                        opacity: row.isPlace && row.modelData.available === false
                                 && !(row.modelData.computer && row.modelData.computer.routes.length > 1) ? 0.5 : 1
                        label: root.busy ? qsTr("Please wait")
                             : row.isAction && row.modelData.action === "back" ? qsTr("Back")
                             : row.isAction ? (root.shareChoices !== null ? qsTr("Connect") : qsTr("Set up"))
                             : row.modelData.kind === "mobile" ? qsTr("Share…")
                             : row.modelData.connected && !row.modelData.lost ? qsTr("Open")
                             : row.modelData.computer && row.modelData.computer.routes.length > 1 ? qsTr("Connections…")
                             : row.modelData.lost ? qsTr("Disconnect first")
                             : row.modelData.kind !== "ssh" && row.modelData.available === false ? qsTr("Unavailable") : qsTr("Connect")
                        onClicked: { root.select(row.index); root.activate(row.index) }
                        Accessible.name: label + " " + (row.modelData.name || row.modelData.text || "")
                    }
                }
            }
        }
        ScrollIndicator { target: list }
    }

    Accessible.role: Accessible.Dialog
    Accessible.name: qsTr("Connect")
}
