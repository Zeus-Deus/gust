import QtQml
import QtQuick
import QtQuick.Window
import com.gust.app

Window {
    id: win

    ListModel {
        id: tabList
        ListElement { startPath: ""; label: "…"; fullPath: ""; pane: 0 }
    }

    // Instantiator, not Repeater: a Repeater needs a visual parent and
    // creates its items asynchronously, so every binding on `dirModel`
    // evaluated against null before the first tab existed and the whole
    // window came up empty.
    Instantiator {
        id: tabs
        model: tabList
        active: true
        asynchronous: false
        // The delegate IS the model. Wrapping it in a QtObject and exposing
        // the child through an alias left the alias unresolved at the moment
        // the window's bindings first ran, so `dirModel` was null and every
        // view came up empty.
        delegate: DirModel {
            id: tabModel
            required property string startPath
            // A background tab has not listed anything yet. Opening five
            // tabs must not start five listings (DESIGN §6.6).
            property bool everActivated: false
            // The tab's visible name, as a BINDING on this model. Computing
            // it in a handler read location_display before the model had
            // published the new value, so labels stayed at the old folder.
            readonly property string tabLabel: {
                const p = location_display
                if (p === "") return "…"
                const cut = p.lastIndexOf("/")
                return (cut >= 0 && cut < p.length - 1) ? p.substring(cut + 1) : p
            }
            readonly property string tabPath: {
                if (everActivated || startPath === "") return tab_disclosure_path
                const token = startPath.startsWith("token:") ? startPath.substring(6) : token_for(startPath)
                return tab_path_for_token(token)
            }
            onTabPathChanged: win.refreshTabLabels()
            onTabLabelChanged: win.refreshTabLabels()
            onLocationChanged: {
                cancel_bookmark_connect()
                if (clipboard_busy()) {
                    cancel_clip_paste()
                    hints.message = qsTr("Paste cancelled")
                }
                win.sessionChanged()
                win.noteSplitTabMoved(tabModel)
                if (win.pendingShareOpen && win.pendingShareOpen.model === tabModel) {
                    win.finishShareOpen(false)
                    if (confirm.visible && confirm.purpose === "share-open") confirm.close()
                }
            }
            // Mounts and connections finish on a worker; every tab reports
            // here, so a result still lands if the user switched tabs.
            onBookmarks_ready: (revision, rows) => {
                if (revision !== win.bookmarkRevision) return
                win.applyBookmarks(rows)
                win.qaDump("bookmarks-ready")
            }
            onPlace_done: (op, name, message) => win.placeDone(op, name, message, tabModel)
            onDelete_plan_ready: (plan) => {
                if (win.deleteModel === tabModel) win.showDeletePlan(plan)
            }
            onDelete_done: (permanent, error) => win.finishDelete(tabModel, permanent, error)
            onTrash_undo_done: (error) => win.finishUndo("Undo: restore", error)
            onTrash_list_ready: (items, message) => {
                if (win.trashPanelModel === tabModel) trashPanel.applyList(items, message)
            }
            onEmpty_trash_ready: (summary) => win.showEmptyTrashPlan(tabModel, summary)
            onEmpty_trash_progress: (progress) => {
                if (win.emptyTrashModel === tabModel && win.emptyTrashState === "running") {
                    win.emptyTrashProgress = progress
                    win.qaDump("empty-trash-progress")
                }
            }
            onEmpty_trash_done: (message, error) => win.finishEmptyTrash(tabModel, message, error)
            onTrash_restore_done: (label, message) => {
                if (message === "") hints.message = qsTr("Restored %1").arg(label)
                if (win.trashPanelModel === tabModel) {
                    if (message === "") win.refreshTrashPanel()
                    else trashPanel.error = message
                } else if (message !== "") win.alertText = message
                win.qaDump("trash-restore")
            }
            onShare_list_ready: (server, choices, auth, error) => win.shareListReady(tabModel, server, choices, auth, error)
            onSsh_check_required: win.showSshCheck(tabModel)
            onShare_open_requested: (name) => win.askOpenShare(tabModel, name)
            onLaunch_done: (success, message) => {
                if (success) hints.message = message
                else win.queueOpenFailure(message)
                win.qaDump("launch-done")
            }
            onPaste_ready: (message, allowImage) => win.pasteFinished(tabModel, message, allowImage)
            onConflict_display_changed: {
                if (win.conflictModel === tabModel) win.showNextConflict()
                else win.drainConflicts()
            }
            onNew_file_finished: (ticket, error) => win.finishNewFile(tabModel, ticket, error, false)
            onNew_file_cancelled: (ticket) => win.finishNewFile(tabModel, ticket, "", true)
            onTemplate_created: (name, error) => win.templateFinished(tabModel, name, error)
            onPermissions_done: (token, error, message, partial) => {
                if (token !== 0) return
                if (error !== "") win.alertText = error
                else hints.message = message
                win.qaDump("program-permissions-done")
            }
            onDevices_changed: {
                win.refreshDevices()
                win.qaDump("devices-changed")
            }
            // Preferences are one process-wide state behind every model.
            // Every tab subscribes, so a save result or failure still lands
            // when the tab on screen changes or the first tab is closed.
            onPreferences_changed: win.prefsNotified()
            Component.onCompleted: {
                hold_live_updates(win.liveHold)
                preferences_subscribe()
            }
        }
        onObjectAdded: win.refreshActiveModel()
        onObjectRemoved: (index, object) => {
            win.forgetConnectionOwner(object)
            win.forgetConflictOwner(object)
            win.refreshActiveModel()
        }
    }


    // Snapshot of the running job, or null. Read by the drawer and QA.
    property var job: null

    // Set once the user has agreed to stop the transfers and close. The
    // window then waits for them to actually stop; "stop requested" is not
    // "stopped" while a slow drive or remote call has not returned.
    property bool closing: false
    // Set only when the user chose to close without waiting for that stop.
    property bool closeNow: false

    // A window close must not silently abandon pending transfers (plan §2).
    //
    // This handler covers a close the toolkit tells us about. A graceful
    // compositor close (an xdg_toplevel close, e.g. Hyprland 0.56's
    // `hl.dsp.window.close` on Qt 6.12) does reach it; an older pairing
    // (Qt 6.11) was seen not to. A forced kill never does. So it is not
    // the only protection: a copy stages under a private name and is
    // renamed atomically, so a killed transfer never publishes a partial
    // file. Its temporary files can remain, and a remote place may keep
    // them on purpose.
    /// Every tab whose transfer is still running — not just the one on
    /// screen. A copy started in another tab is just as much the user's.
    function runningJobModels() {
        const out = []
        for (let i = 0; i < tabList.count; i++) {
            const m = tabs.objectAt(i)
            if (m && (m.job_running() || m.sharing_busy)) out.push(m)
        }
        return out
    }

    /// Every tab still holding files open: a transfer (running or still
    /// stopping), archive work or a permissions change. The last two cannot
    /// be stopped part-way; a permissions change also still owes its undo.
    function busyModels() {
        const out = []
        for (let i = 0; i < tabList.count; i++) {
            const m = tabs.objectAt(i)
            if (m && (m.job_running() || m.archive_running() || m.permissions_running() || m.trash_busy || m.sharing_busy))
                out.push(m)
        }
        return out
    }

    onClosing: (close) => {
        if (confirm.visible && confirm.purpose === "empty-trash") confirm.close()
        // Running work is always settled first: its confirm (or the user's
        // choice not to wait) comes before anything else. Then preferences.
        const busy = win.closeNow ? [] : win.busyModels()
        if (busy.length === 0) {
            win.prefsClose(close)
            return
        }
        close.accepted = false
        // Prefs' own quit, if it was one, ends here; the next close is the user's.
        win.prefsQuitRequested = false
        if (win.closing) {
            // Stop was already asked for and something has not finished:
            // usually a remote call that has not come back yet. Closing
            // anyway is the user's call, so ask rather than wait silently
            // or quit behind their back.
            confirm.purpose = "closewait"
            confirm.open(qsTr("Still stopping"),
                qsTr("Waiting for the drive. Closing now may leave temporary files. Check the destination.")
                    + (busy.some(m => m.permissions_running())
                       ? qsTr(" A permissions change may be left part-way, and Ctrl+Z cannot put it back.") : ""),
                qsTr("Close anyway"),
                true)
            win.qaDump("close-still-stopping")
            return
        }
        const running = busy.filter(m => m.job_running() || m.sharing_busy || m === win.emptyTrashModel)
        const archiving = busy.some(m => m.archive_running())
        const permissions = busy.some(m => m.permissions_running())
        const trashing = busy.some(m => m.trash_busy)
        confirm.purpose = "close"
        if (win.emptyTrashModel) {
            confirm.open(qsTr("Empty Trash is still running"),
                qsTr("Closing asks it to stop. Items already removed cannot be restored."),
                qsTr("Stop and close"), true)
            win.qaDump("close-blocked")
            return
        }
        if (busy.some(m => m.sharing_busy)) {
            confirm.open(qsTr("File sharing is still running"),
                qsTr("Closing asks it to stop. Changes may already have been accepted."),
                qsTr("Stop and close"), true)
            win.qaDump("close-blocked")
            return
        }
        if (running.length === 0) {
            // Neither can be stopped part-way: say so, and only wait.
            if (trashing)
                confirm.open(qsTr("File operations are still running"),
                    qsTr("Gust closes when the operations finish."), qsTr("Close when finished"), false)
            else if (archiving && permissions)
                confirm.open(qsTr("Archive work and a permissions change are still running"),
                    qsTr("They can't stop part-way. Gust closes when they're done."),
                    qsTr("Close when finished"),
                    false)
            else if (permissions)
                confirm.open(qsTr("Permissions are still being changed"),
                    qsTr("Gust cannot stop it part-way. It closes when finished."),
                    qsTr("Close when finished"),
                    false)
            else
                confirm.open(qsTr("Archive work is still running"),
                    qsTr("Gust cannot stop it part-way. It closes when finished."),
                    qsTr("Close when finished"),
                    false)
            win.qaDump("close-blocked")
            return
        }
        const detail = running.length > 1
            ? qsTr("%1 in different tabs. ").arg(running.length)
            : (win.job && win.job.message && running[0] === dirModel) ? win.job.message + ". "
            : qsTr("In another tab. ")
        const archive = (archiving
            ? qsTr(" Archive work finishes first.") : "")
            + (permissions
            ? qsTr(" A permissions change cannot be stopped; Gust waits for it.") : "")
            + (trashing ? qsTr(" Gust also waits for the Trash operation.") : "")
        confirm.open(
            running.length > 1 ? qsTr("Transfers are still running") : qsTr("A transfer is still running"),
            detail + qsTr("Closing asks it to stop; the current item may leave temporary files.") + archive,
            qsTr("Stop and close"),
            true)
        win.qaDump("close-blocked")
    }

    // Close only once every worker has actually stopped. A
    // stop can wait on a remote call for as long as the connection takes to
    // answer, so there is no deadline here: quitting at one would drop the
    // work while it still holds files open. The user can still choose to
    // close without waiting (onClosing above).
    Timer {
        id: closeAfterCancel
        interval: 150
        repeat: true
        property int ticks: 0
        onTriggered: {
            ticks += 1
            if (win.busyModels().length === 0) {
                stop()
                win.closeNow = true
                Qt.quit()
                return
            }
            if (ticks === 8)
                hints.message = qsTr("Still stopping…")
        }
    }

    // --- preferences at close (DESIGN §2.1) ---------------------------------
    // Waiting for the preferences worker to acknowledge the latest revision.
    property bool prefsClosing: false
    // Revision the close is waiting for, as Rust's decimal u64 string.
    property string prefsCloseTarget: ""
    // The save failure already showing when the flush began, and the
    // worker's completed attempt count then (a decimal string).
    property string prefsCloseError: ""
    property string prefsCloseAttempt: ""
    // Set by prefsClose's own Qt.quit(), so that close is not mistaken for
    // the user asking a second time.
    property bool prefsQuitRequested: false
    // What the user agreed to lose with "Close anyway": the admitted revision
    // and the rejected choices showing then. "" when nothing was accepted. A
    // newer change or another rejection is not covered and is asked about.
    property string prefsLossAccepted: ""
    // The same, for the question on screen: what "Close anyway" accepts.
    property string prefsLossAsked: ""

    /// Revisions are decimal u64 strings: a JS number loses precision past
    /// 2^53, so compare as digit strings (length, then lexically).
    function revisionAtLeast(a, b) {
        const x = String(a === undefined || a === null || a === "" ? "0" : a).replace(/^0+(?=\d)/, "")
        const y = String(b === undefined || b === null || b === "" ? "0" : b).replace(/^0+(?=\d)/, "")
        return x.length !== y.length ? x.length > y.length : x >= y
    }

    /// The window's last step before it goes: save preferences without
    /// blocking the event loop. `close` is the close event, or null when the
    /// worker reports progress or the deadline passes. Leaves
    /// close.accepted alone when nothing would be lost; otherwise holds the
    /// window, asks the worker to flush, and quits once the latest revision
    /// is acknowledged with no error. A rejected choice was never admitted,
    /// so no acknowledgement covers it and a flush cannot retry it: once
    /// nothing else is being saved, it asks at once. A failure or timeout
    /// asks too; only "Close anyway" loses changes. A change made while
    /// waiting extends the wait.
    function prefsClose(close) {
        const fromUser = close !== null && !win.prefsQuitRequested
        if (close !== null) {
            win.prefsQuitRequested = false
            // The final tab list is part of what must be saved: the user's
            // first close always captures it (an earlier save may have been
            // skipped, as with restore off since enabled), and any close
            // captures an unadmitted change, even after its debounce fired or
            // was refused. Prefs' own quit re-entering here, a second close
            // while waiting and the close after "Close anyway" admit only a
            // real change, so no identical revision is admitted again.
            const capture = win.sessionDirty || sessionSaveTimer.running
                            || (fromUser && !win.prefsClosing && win.prefsLossAccepted === "")
            sessionSaveTimer.stop()
            if (capture) win.saveSession()
        }
        // Progress never answers over a question already on screen: this
        // one, or any other the user is reading (asked again once it goes).
        if (close === null && (!win.prefsClosing || confirm.visible))
            return
        // A fresh snapshot, not the bound copy: a change admitted just now
        // has not been published to the QML properties yet.
        let p = {}
        try { p = JSON.parse(dirModel.settings_json()) } catch (e) {}
        const revision = String(p.revision || "0")
        const rejected = String(p.admission_error || "")
        // A tab change made while waiting is due from its debounce; one whose
        // save was refused (or could not run yet) is a loss to report.
        const tabsDue = win.sessionDirty && sessionSaveTimer.running
        const tabsRefused = win.sessionDirty && !sessionSaveTimer.running
                            ? (win.sessionSaveError !== "" ? win.sessionSaveError : qsTr("not accepted")) : ""
        const error = tabsRefused !== "" ? qsTr("Tabs not saved: ") + tabsRefused : String(p.error || "")
        // A save failure, without the rejected choices the worker appends.
        const failure = tabsRefused !== "" ? error
                      : rejected !== "" && error.endsWith(rejected)
                        ? error.slice(0, error.length - rejected.length).replace(/; $/, "") : error
        // What "Close anyway" is asked about and, once chosen, covers.
        const lossState = revision + "\n" + rejected + "\n" + (win.sessionDirty ? "tabs" : "")
        if (win.prefsLossAccepted !== "" && win.prefsLossAccepted === lossState)
            return
        // Admitted but not yet acknowledged. Before the first load nothing
        // can have been admitted; a refusal then is still an error below.
        const waiting = tabsDue
                        || (p.ready === true && (p.pending === true || !win.revisionAtLeast(p.saved_revision, revision)))
        if (!waiting && error === "") {
            const waited = win.prefsClosing
            win.prefsClosing = false
            prefsCloseDeadline.stop()
            if (close === null && waited) {
                win.prefsQuitRequested = true
                win.qaDump("close-prefs-saved")
                win.qaFlush()
                Qt.quit()
            }
            return
        }
        if (close !== null) close.accepted = false
        // Nothing further can arrive that would save it: ask now.
        const settled = tabsRefused !== "" || (!waiting && rejected !== "")
        if (!win.prefsClosing) {
            win.prefsClosing = true
            win.prefsCloseError = tabsRefused !== "" ? "" : failure
            win.prefsCloseAttempt = String(p.completed_attempt || "")
            win.prefsCloseTarget = dirModel.preferences_flush()
            prefsCloseDeadline.restart()
            hints.message = qsTr("Saving settings…")
            win.qaDump("close-prefs-saving")
            if (!settled) return
        } else if (!win.revisionAtLeast(win.prefsCloseTarget, revision))
            win.prefsCloseTarget = dirModel.preferences_flush()
        // A failure showing when the flush began may be from before it, and
        // the next attempt may already have been running then. The second
        // attempt after the flush began must have read it, so the same
        // failure then is news; so is a different one. Without counts, the
        // deadline decides. Attempt counts stay far below 2^53.
        const before = Number(win.prefsCloseAttempt)
        const now = Number(p.completed_attempt)
        const retried = win.prefsCloseAttempt !== "" && Number.isSafeInteger(before)
                        && Number.isSafeInteger(now) && now >= before + 2
        const failed = failure !== "" && (failure !== win.prefsCloseError || retried)
        if (!fromUser && !failed && !settled && !prefsCloseDeadline.expired) return
        prefsCloseDeadline.stop()
        win.prefsLossAsked = lossState
        confirm.purpose = "closeprefs"
        confirm.open(qsTr("Settings not saved"),
            (error !== "" ? error + ". " : qsTr("Saving is taking too long. "))
                + qsTr("Closing now may lose the latest settings, sort, view or tab changes."),
            qsTr("Close anyway"),
            true)
        win.qaDump("close-prefs-unsaved")
    }

    // How long a close waits for preferences before asking. The worker is
    // never joined: a stalled config folder cannot hang the window.
    Timer {
        id: prefsCloseDeadline
        interval: 3000
        property bool expired: false
        onRunningChanged: if (running) expired = false
        onTriggered: { expired = true; win.prefsClose(null) }
    }

    // Live selection summary. Bound to the model, so no handler can leave a
    // stale count on screen by forgetting to refresh it.
    readonly property string selectionText: dirModel.selection_text

    // A refusal or failure the user must read. Any new action clears it, so
    // a stale warning never lingers over unrelated state.
    property string alertText: ""
    // Workers may update alertText while the user is reading an open failure.
    property string currentOpenFailure: ""
    readonly property string actionAlert: win.currentOpenFailure || win.alertText
    property list<string> pendingOpenFailures: []
    function queueOpenFailure(message) {
        win.pendingOpenFailures.push(message)
        win.showNextOpenFailure()
    }
    function showNextOpenFailure() {
        if (win.actionAlert === "" && win.pendingOpenFailures.length > 0)
            win.currentOpenFailure = win.pendingOpenFailures.shift()
    }
    function dismissAlert() {
        if (win.currentOpenFailure !== "")
            win.currentOpenFailure = ""
        else
            win.alertText = ""
    }
    // Let the action that cleared the strip finish setting its own feedback.
    onActionAlertChanged: {
        if (win.actionAlert === "" && win.pendingOpenFailures.length > 0)
            Qt.callLater(win.showNextOpenFailure)
    }

    /// Aliases of remote places connected right now. Refreshed after every
    /// connect/disconnect rather than polled, so the rail always reflects
    /// what actually happened.
    property var connectedPlaces: []

    /// Removable devices, refreshed when the window opens and after any
    /// mount or eject. Not polled: a rail that lies about what is attached
    /// is worse than one that says nothing (DESIGN §6.13).
    property var deviceList: []

    // Pinned folders from ~/.config/gtk-3.0/bookmarks (shared with the
    // desktop). Re-read when Gust changes them; another app's edit shows on
    // the next start or pin.
    property var bookmarkList: []
    property string bookmarkMenuPath: ""
    property int bookmarkRevision: 0
    function applyBookmarks(raw) {
        try { win.bookmarkList = JSON.parse(raw) }
        catch (e) { win.bookmarkList = [] }
    }
    function refreshBookmarks() {
        win.bookmarkRevision += 1
        dirModel.request_bookmarks(win.bookmarkRevision)
    }
    function openNetworkBookmark(bookmark) {
        const scheme = bookmark.scheme
        if (scheme !== "sftp" && scheme !== "ssh" && scheme !== "smb") {
            win.alertText = qsTr("Gust cannot open this kind of bookmark (%1).").arg(scheme)
            win.qaDump("bookmark-unsupported")
            return
        }
        if (!bookmark.uri) {
            win.alertText = qsTr("This bookmark must have an address without embedded credentials.")
            return
        }
        if (scheme === "smb") {
            if (!/^smb:\/\/[^/]+\/.+/i.test(bookmark.uri)) {
                win.alertText = qsTr("This SMB bookmark needs a server and share.")
                return
            }
            const address = bookmark.uri.replace(/^(smb:\/\/)[^/]*@/i, "$1")
            win.shareAddressEntered(address)
            return
        }
        if (!win.requireSupport("ssh")) return
        if (!win.beginPlaceFeedback("bookmark-connect", bookmark.label, qsTr("Connecting to %1…").arg(bookmark.label))) return
        connectPanel.supportKey = "ssh"
        const error = win.connectionOwner.bookmark_connect(bookmark.uri, bookmark.label)
        if (error !== "") win.finishPlaceFeedback("bookmark-connect", bookmark.label, error, win.connectionOwner)
    }

    // --- settings --------------------------------------------------------
    // The preferences worker's cached snapshot (DirModel.settings_json(),
    // no I/O). Re-read once per event-loop turn after any tab reports
    // preferences_changed, and at once after a change made here.
    property int prefsTick: 0
    readonly property var prefs: {
        // Reading the tick is what re-evaluates this; it is never negative.
        if (win.prefsTick < 0 || !dirModel) return ({})
        try { return JSON.parse(dirModel.settings_json()) } catch (e) { return ({}) }
    }
    readonly property bool prefsReady: win.prefs.ready === true
    readonly property string prefsError: win.prefs.error || ""
    readonly property string prefsRevision: String(win.prefs.revision || "0")
    readonly property string prefsSavedRevision: String(win.prefs.saved_revision || "0")
    // Saved means the worker acknowledged this revision, not just accepted it.
    readonly property bool prefsPending: win.prefs.pending === true
                                         || !win.revisionAtLeast(win.prefsSavedRevision, win.prefsRevision)
    // One word for the panel, the settings button and QA.
    // A rejected choice (admission_error) was never admitted: unsaved too.
    readonly property string prefsStatus: win.prefsError !== ""
                                          ? (win.prefsPending || (win.prefs.admission_error || "") !== "" ? "unsaved" : "problem")
                                          : !win.prefsReady ? "loading"
                                          : win.prefsPending ? "saving" : "saved"
    // The strip's notice while something is unsaved. Derived, never copied
    // into alertText: it goes when a save succeeds, and an async result never
    // clears an unrelated alert.
    readonly property string prefsNotice: win.prefsStatus === "unsaved" ? qsTr("Settings not saved: ") + win.prefsError : ""
    property string integrationRefreshTarget: ""
    function prefsNotified() { Qt.callLater(win.prefsPublished) }
    function prefsPublished() {
        win.prefsTick += 1
        // Admission and older worker notifications are not this refresh's answer.
        if (win.integrationRefreshTarget !== ""
                && win.revisionAtLeast(String(win.prefs.integration_refresh || "0"), win.integrationRefreshTarget)) {
            settingsPanel.revealAfterLayout(settingsPanel.busyKey)
            settingsPanel.busyKey = ""
            win.integrationRefreshTarget = ""
        }
        if (win.prefsReady && !win.prefsStarted) win.startWithPrefs(false)
        win.applySettings()
        win.qaDump("preferences")
        if (win.prefsClosing) win.prefsClose(null)
    }

    // Startup steps that need the loaded preferences ran (at launch, or once
    // they arrived). Until then no tab list is saved: the default single tab
    // must not overwrite last time's tabs before they were restored.
    property bool prefsStarted: false
    // What the window opened with (Component.onCompleted). A change to any
    // of it before preferences arrive is the user's, and is kept.
    property var prefsLaunch: ({})
    /// The user has not moved, filtered, selected, re-sorted, changed view
    /// or hidden files, or opened a tab since the window opened.
    function prefsLaunchUntouched() {
        const was = win.prefsLaunch
        return tabList.count === 1 && !dirModel.can_go_back()
               && dirModel.location_token() === was.token
               && win.viewMode === was.view
               && dirModel.show_hidden === was.hidden
               && dirModel.filter === was.filter
               && dirModel.cursor === was.cursor
               && dirModel.sel_count() === was.selected
               && dirModel.sort_field === was.sortField
               && dirModel.sort_ascending === was.ascending
    }
    function startWithPrefs(atLaunch) {
        win.prefsStarted = true
        // Loaded late: only adopt last time's tabs, sort, view and hidden
        // files if the window is untouched. Nothing is pulled out from under
        // the user; their tabs are saved instead of last time's.
        const untouched = atLaunch || win.prefsLaunchUntouched()
        let restored = false
        if (untouched) {
            // The placeholder tab is nobody's session.
            win.sessionDirty = false
            win.sessionSaveError = ""
            // Last time's tabs list themselves. Otherwise this folder lists
            // once with the cached remembered sort: a late load's first
            // listing had only the default. Later updates never reorder it.
            restored = win.restoreSession()
            if (!restored) dirModel.reload()
        } else if (win.sessionDirty) win.saveSession()
        win.applySettings()
        if (!untouched) return
        // Restored tabs keep the view they had. The folder Gust opens with
        // gets its remembered view too.
        if (!restored) win.adoptView(win.defaultView)
        applyRememberedView()
        if (win.defaultShowHidden && !dirModel.show_hidden) dirModel.toggle_hidden()
    }

    /// Apply saved settings to this window when they change (here, from
    /// another Gust window or by hand). Only a field whose saved value moved
    /// is applied: a snapshot that only carried the tab list, or another
    /// setting, does not bounce back the sidebar toggled for this window.
    /// The renderer choice alone waits for the next start.
    property var appliedSettings: ({})
    function applySettings() {
        const s = win.prefs
        if (s.ready !== true) return
        const was = win.appliedSettings
        win.appliedSettings = { key_preset: s.key_preset, sidebar: s.sidebar, sidebar_width: s.sidebar_width,
                                browse: s.browse === true, browse_width: s.browse_width,
                                view: s.view, spacing: s.spacing, show_hidden: s.show_hidden }
        if (was.key_preset !== s.key_preset)
            win.keyPreset = ["vim", "mac", "windows"].includes(s.key_preset) ? s.key_preset : "standard"
        if (was.sidebar !== s.sidebar) win.sidebarVisible = s.sidebar !== false
        // Once, as the window opens: another window turning Browse on must
        // not open it here.
        if (was.browse === undefined && s.browse === true && win.chooserMode === "") {
            win.browse = true
            win.refreshPanes()
            win.viewMode = win.paneViewMode(win.activePane)
        }
        if (was.browse_width !== s.browse_width) win.browseWidth = s.browse_width || 0
        if (was.sidebar_width !== s.sidebar_width) win.sidebarWidth = s.sidebar_width || 0
        if (was.view !== s.view && s.view) win.defaultView = win.chooserMode !== "" ? "rows" : win.qaView || s.view
        if (was.spacing !== s.spacing) Tokens.density = s.spacing > 0 ? s.spacing : 1.0
        if (was.show_hidden !== s.show_hidden) win.defaultShowHidden = s.show_hidden === true
    }
    /// A refused save leaves the width as dragged for this window; it is not
    /// worth interrupting anyone over.
    function saveSidebarWidth() { dirModel.settings_set("sidebar_width", String(win.sidebarWidth)) }
    property bool defaultShowHidden: false
    function openSettings() {
        if (win.chooserMode) return
        win.menuIntent = null
        // Picks up edits made elsewhere and the desktop's integration state,
        // read by the worker; the panel follows when they arrive.
        dirModel.preferences_refresh()
        settingsPanel.show()
        win.qaDump("settings")
    }
    // qaDump for close lives in the panel's onClosed as well.

    // The tab being handed to a new window, while it starts.
    property var detachModel: null
    Timer {
        id: detachTimer
        interval: 100
        repeat: true
        onTriggered: {
            const m = win.detachModel
            if (!m) { stop(); return }
            const r = m.poll_detach()
            if (r === "wait") return
            stop()
            win.detachModel = null
            if (r === "ready") {
                // Find the tab again: others may have moved meanwhile.
                for (let i = 0; i < tabList.count; i++) {
                    if (tabs.objectAt(i) === m) { win.closeTab(i); break }
                }
                hints.message = qsTr("Opened in a new window")
                win.qaDump("tab-detached")
            } else {
                win.alertText = r
                win.qaDump("tab-detach-failed")
            }
        }
    }

    /// Visible tab centres in window coordinates, for the mouse QA harness.
    function tabCenters() {
        let out = []
        for (let i = 0; i < tabRepeater.count; i++) {
            const t = tabRepeater.itemAt(i)
            if (!t || !t.visible || !tabStrip.visible) continue
            const p = t.mapToItem(null, t.width / 2, t.height / 2)
            out.push([Math.round(p.x), Math.round(p.y)])
        }
        return out
    }

    /// Complete captions inside the clipped strip, for the desktop QA harness.
    function visibleTabLabels() {
        const labels = []
        for (let i = 0; i < tabRepeater.count; i++) {
            const tab = tabRepeater.itemAt(i)
            if (!tab || !tab.visible) continue
            const caption = tab.caption
            const left = caption.mapToItem(tabViewport, 0, 0).x
            if (!caption.truncated && left >= 0 && left + caption.width <= tabViewport.width)
                labels.push(caption.text)
        }
        return labels
    }

    function refreshDevices() {
        try {
            win.deviceList = JSON.parse(dirModel.devices_json())
        } catch (e) {
            win.deviceList = []
        }
    }

    // --- network shares (DESIGN §6.14) -----------------------------------
    property string shareAddress: ""
    property string shareBrowseServer: ""
    property string shareUser: ""
    property var pendingShareOpen: null

    function askOpenShare(model, name) {
        if (win.connectionOwner !== model || !connectPanel.open) {
            model.share_finish(false)
            win.finishPlaceFeedback("share", name, "", model)
            return
        }
        win.pendingShareOpen = { model: model, name: name }
        connectPanel.feedbackTitle = qsTr("Shared folder is ready")
        win.offerPendingShareOpen()
    }

    function offerPendingShareOpen() {
        const pending = win.pendingShareOpen
        if (!pending || confirm.visible || conflictDialog.visible
            || prompt.visible || prompt.claimingFocus
            || win.closing || win.closeNow || win.prefsClosing) return
        if (win.connectionOwner !== pending.model || !connectPanel.open
            || !pending.model.share_open_pending()) {
            win.finishShareOpen(false)
            return
        }
        confirm.purpose = "share-open"
        confirm.open(qsTr("Open Windows share?"),
                     qsTr("%1 is mounted. The desktop shares SMB connections across apps, so Gust cannot verify which account is in use.").arg(pending.name),
                     qsTr("Open share"), false)
        win.qaDump("share-open-question")
    }

    function finishShareOpen(open) {
        const pending = win.pendingShareOpen
        if (!pending) return
        win.pendingShareOpen = null
        win.finishPlaceFeedback("share", pending.name, "", pending.model)
        pending.model.share_finish(open)
        win.qaDump(open ? "share-open-confirmed" : "share-open-cancelled")
    }

    function shareDialogClosed() {
        if (confirm.purpose === "share-open") {
            confirm.purpose = "trash"
            win.finishShareOpen(false)
        }
        if (win.pendingShareOpen) Qt.callLater(win.offerPendingShareOpen)
    }

    /// Ask for the address first. A typo is caught here, before anybody
    /// types a secret.
    function askShareAddress() {
        win.shareBrowseServer = ""
        win.shareAddress = ""
        win.shareUser = ""
        prompt.secret = false
        prompt.mode = "share-address"
        prompt.openWith(qsTr("Shared folder address"), "",
                        qsTr("nas to list Windows shares, //nas/media to connect, or nfs://server/export for NFS"))
        win.qaDump("share-prompt")
    }

    function shareAddressEntered(text) {
        const server = dirModel.share_server(text)
        if (server !== "") {
            prompt.close()
            win.browseShares(server, "", "", dirModel)
            return
        }
        const bad = dirModel.share_check(text)
        if (bad !== "") {
            prompt.errorText = bad
            win.qaDump("share-bad-address")
            return
        }
        const supportKey = text.trim().toLowerCase().startsWith("nfs://") ? "nfs" : "smb"
        if (!win.requireSupport(supportKey)) { prompt.close(); return }
        win.shareAddress = text
        // NFS authorises by address, not by account. Asking for a username
        // and password it will never send would be theatre.
        if (text.trim().toLowerCase().startsWith("nfs://")) {
            prompt.close()
            win.shareUser = ""
            win.connectShare(text, "", "")
            win.shareAddress = ""
            return
        }
        prompt.secret = false
        prompt.mode = "share-user"
        prompt.openWith(qsTr("Username for that share"), "",
                        qsTr("Leave blank to try system credentials first, then guest access."))
        win.qaDump("share-prompt")
    }

    function shareUserEntered(text) {
        if (text.trim() === "") {
            if (win.shareBrowseServer !== "") return
            prompt.close()
            win.connectShare(win.shareAddress, "", "")
            win.shareAddress = ""
            return
        }
        win.shareUser = text
        // The only masked prompt in Gust. The value goes straight to GIO
        // and is not kept afterwards.
        prompt.secret = true
        prompt.mode = "share-password"
        prompt.openWith(qsTr("Password"), "",
                        qsTr("Sent to the server, never stored by Gust"))
        win.qaDump("share-prompt")
    }

    function sharePasswordEntered(text) {
        if (win.shareBrowseServer !== "") {
            win.browseShares(win.shareBrowseServer, win.shareUser, text, win.shareBrowseOwner)
            win.shareBrowseServer = ""
            win.shareBrowseOwner = null
        } else {
            win.connectShare(win.shareAddress, win.shareUser, text)
        }
        // Whatever happened, the secret does not stay in QML.
        prompt.secret = false
        win.shareAddress = ""
        win.shareUser = ""
    }
    property var shareBrowseOwner: null
    function browseShares(server, user, password, model) {
        if (!model || !win.requireSupport("smb")
            || !win.beginPlaceFeedback("share-browse", server, qsTr("Listing shares on %1…").arg(server), model)) return
        connectPanel.supportKey = "smb"
        model.share_browse(server, user, password)
    }

    function shareListReady(model, server, choices, auth, error) {
        const pending = connectPanel.operation
        if (win.connectionOwner !== model || !pending || pending.op !== "share-browse" || pending.name !== server) return
        win.finishPlaceFeedback("share-browse", server, error, model)
        if (!connectPanel.open || error !== "") return
        if (auth) {
            win.shareBrowseServer = server
            win.shareBrowseOwner = model
            prompt.secret = false
            prompt.mode = "share-user"
            prompt.openWith(qsTr("Username for %1").arg(server), "",
                            qsTr("This server asks you to sign in to list its shared folders."))
            return
        }
        connectPanel.showShares(server, JSON.parse(choices))
        win.qaDump("share-list")
    }

    function connectShare(address, user, password) {
        const supportKey = address.trim().toLowerCase().startsWith("nfs://") ? "nfs" : "smb"
        if (!win.requireSupport(supportKey)) return
        if (!win.beginPlaceFeedback("share", "", qsTr("Connecting to shared folder…"))) return
        connectPanel.supportKey = supportKey
        const model = win.connectionOwner
        const error = model.share_mount(address, user, "", password)
        if (error !== "") { win.alertText = error; win.finishPlaceFeedback("share", "", error, model) }
    }

    /// A mount, connect, eject or disconnect finished on its worker.
    /// "" is success; "ASK:" is a decision only the user can make.
    function placeDone(op, name, message, owner) {
        if (op === "paste-image") {
            if (message !== "") win.alertText = message
            else { win.alertText = ""; hints.message = name }
            win.qaDump("paste-image" + (message === "" ? "" : "-failed"))
            return
        }
        if (op === "open") {
            win.queueOpenFailure(message)
            win.qaDump("open-failed")
            return
        }
        if (!message.startsWith("ASKKEY:") && !message.startsWith("ASK:"))
            win.finishPlaceFeedback(op, name, message, owner)
        if (op === "tailnet-connect" && message.startsWith("ASKKEY:")) {
            // First connection to this device: show its SSH key and let the
            // user decide. Nothing is trusted on their behalf.
            let k = {}
            try { k = JSON.parse(message.substring(7)) } catch (e) { k = {} }
            const model = owner || win.connectionOwner
            win.finishPlaceFeedback(op, name, qsTr("Check the fingerprints."), model)
            connectPanel.feedbackTitle = qsTr("Verify this computer")
            connectPanel.feedbackFailed = false
            const attempt = win.sshAttempt
            const label = attempt && attempt.model === model && attempt.name === k.name ? attempt.label : k.name
            win.pendingTailnet = { name: k.name, target: k.target, model: model, label: label }
            win.pendingTailnetUser = k.user || ""
            confirm.purpose = "tailnetkey"
            confirm.open(qsTr("First connection to %1").arg(k.name),
                         qsTr("New SSH key. Trust it only if you expect these fingerprints.\n\n%1")
                             .arg((k.fingerprints || []).join("\n\n")),
                         qsTr("Trust and connect"), false)
            win.refreshPlaces()
            win.qaDump("place-tailnet-askkey")
            return
        }
        if (op === "device-unlock" && message.indexOf("passphrase did not unlock") >= 0) {
            // Wrong passphrase: ask again, saying why. Nothing changed.
            if (owner === dirModel) {
                win.askUnlock(name, 0)
                if (prompt.visible && prompt.mode === "unlock") prompt.showError(message)
            }
            dirModel.request_devices()
            win.qaDump("place-device-unlock-failed")
            return
        }
        if (op === "cloud-disconnect" && message.startsWith("ASK:")) {
            win.pendingCloudOff = name
            confirm.purpose = "clouddirty"
            confirm.open(qsTr("Uploads are not finished"),
                         message.substring(4),
                         qsTr("Disconnect anyway"), true)
        } else if (message !== "") {
            win.alertText = message
        }
        if (op.startsWith("device") || op.startsWith("phone") || op === "setup-install") dirModel.request_devices()
        win.refreshPlaces()
        win.qaDump("place-" + op + (message === "" ? "" : "-failed"))
    }

    // --- dragging a tab (DESIGN §6.20) -----------------------------------
    //
    // Where a drag currently is: "" (nowhere), "left", "right" or "outside".
    // A drop target is shown only for the first two, because "outside" has
    // no rectangle to highlight.
    property string tabDropZone: ""
    property int tabDragIndex: -1
    /// The last position the window actually saw. Wayland stops delivering
    /// motion once the pointer leaves the surface, so a release outside is
    /// reported at the edge — the last seen position is what decides.
    property point tabDragLast: Qt.point(0, 0)
    /// True once the drag has been seen leaving the window's own bounds.
    property bool tabDragLeft: false

    /// Which zone is this window position in?
    ///
    /// Left and right thirds of the PANE AREA split; anywhere beyond the
    /// window's own edges detaches. The middle is deliberately nothing: a
    /// drag that ends there puts the tab back, because losing a tab to an
    /// imprecise gesture is how people stop dragging tabs.
    function tabZoneAt(x, y) {
        if (x < 0 || y < 0 || x > win.width || y > win.height) return "outside"
        // Only over the file area — a drop on the header or the strip itself
        // is not a split.
        if (y < paneArea.mapToItem(null, 0, 0).y) return ""
        const left = paneArea.mapToItem(null, 0, 0).x
        const w = paneArea.width
        if (w <= 0) return ""
        const rel = (x - left) / w
        if (rel < 0 || rel > 1) return ""
        if (rel < 0.33) return "left"
        if (rel > 0.67) return "right"
        return ""
    }

    function tabDragMoved(index, x, y) {
        win.tabDragIndex = index
        win.tabDragLast = Qt.point(x, y)
        const zone = win.tabZoneAt(x, y)
        // Whether the drag is outside RIGHT NOW, not whether it ever was.
        // Latching on any excursion meant dragging out and back still
        // detached, which loses a tab to a gesture the user reversed.
        win.tabDragLeft = (zone === "outside")
        if (zone !== win.tabDropZone) {
            win.tabDropZone = zone
            hints.message = zone === "outside"
                ? qsTr("Release to open in a new window")
                : zone === "" ? ""
                : qsTr("Release to put this tab on the ") + zone
            win.qaDump("tab-drag")
        }
    }

    function tabDragEnded() {
        win.tabDropZone = ""
        win.tabDragIndex = -1
        win.tabDragLeft = false
        hints.message = ""
    }

    function tabDragDropped(index, x, y) {
        // A release outside the window arrives clamped to the edge, so the
        // drag having LEFT at any point is what decides — not where the
        // release happened to be reported.
        const zone = win.tabDragLeft ? "outside" : win.tabZoneAt(x, y)
        win.tabDragEnded()

        if (zone === "outside") {
            // The last tab detaching would close the window it came from,
            // which is a window-close gesture wearing a tab-drag costume.
            if (win.tabCount <= 1) {
                hints.message = qsTr("This is the only tab")
                win.qaDump("tab-detach-refused")
                return
            }
            const m = win.tabModelAt(index)
            if (!m) return
            const err = m.detach_here(win.tabLook(index))
            if (err !== "") {
                win.alertText = err
                win.qaDump("tab-detach-refused")
                return
            }
            // The tab closes only once the new window says it is on screen:
            // a window that fails to start must not take the tab with it.
            hints.message = qsTr("Opening in a new window…")
            win.detachModel = m
            detachTimer.start()
            win.qaDump("tab-detach-waiting")
            return
        }

        if (zone === "left" || zone === "right") {
            const wantPane = zone === "left" ? 0 : 1
            // Opening the second pane, but NOT through splitPane(): that
            // moves the ACTIVE tab across, which is right for :split and
            // wrong here — the drop already knows which tab to move, and
            // calling it first sent two tabs right and left pane 0 empty.
            if (win.paneCount < 2) {
                if (win.tabCount <= 1) {
                    hints.message = qsTr("Open another tab first")
                    win.qaDump("tab-split-refused")
                    return
                }
                win.paneCount = 2
                // The dragged tab goes to the new side; everything else
                // stays where it is.
                win.paneTab = [win.paneTab[0], index]
            }
            if (tabList.get(index).pane === wantPane) {
                // Already where it was dropped. Nothing happened, so nothing
                // is said.
                return
            }
            const cameFrom = tabList.get(index).pane
            tabList.setProperty(index, "pane", wantPane)
            // The pane it left must still show one of its OWN tabs, or it
            // points at a tab that now belongs to the other side.
            const left = win.paneTabs(cameFrom)
            const pt = win.paneTab.slice()
            pt[cameFrom] = left.length > 0 ? left[0] : -1
            pt[wantPane] = index
            win.paneTab = pt
            win.activePane = wantPane
            win.activateTab(index)
            win.refreshPaneTabCount()
            win.refreshPanes()
            hints.message = qsTr("Moved to the ") + zone + qsTr(" pane")
            win.qaDump("tab-split-drop")
        }
    }

    // --- dragging a sidebar place onto the file area (DESIGN §6.7) -------
    //
    // The same left and right thirds as a dragged tab. Left shows the place
    // in the left pane (the only pane, when there is one); right shows it in
    // the right pane, opening the split if needed. The middle does nothing.
    /// The place being dragged, by name, while a drag is up.
    property string placeDragLabel: ""
    property point placeDragAt: Qt.point(0, 0)

    // --- one snap preview for every drag that opens or fills a pane ------
    //
    // "" (none), "left", "right" or "full" (the only pane). A folder held
    // over the right-edge strip, a place, and a tab all draw the same
    // preview, over the area the result will actually take.
    readonly property bool snapFromEdge: paneA.overEdge
    readonly property string snapZone: win.snapFromEdge ? "right"
        : (win.placeDragLabel !== "" && win.paneCount < 2 && win.tabDropZone === "left") ? "full"
        : (win.tabDropZone === "left" || win.tabDropZone === "right") ? win.tabDropZone
        : ""
    readonly property string snapTitle: win.snapFromEdge ? paneA.dragFolderName
        : win.placeDragLabel !== "" ? win.placeDragLabel
        : (win.tabDragIndex >= 0 && win.tabDragIndex < tabList.count) ? tabList.get(win.tabDragIndex).label
        : ""
    readonly property string snapCaption: win.snapZone === "full" ? qsTr("Opens here")
        : (win.snapZone === "right" && win.paneCount < 2) ? qsTr("Opens in a new pane")
        : win.snapZone === "left" ? qsTr("Left pane")
        : win.snapZone === "right" ? qsTr("Right pane")
        : ""

    function placeDragMoved(label, x, y) {
        win.placeDragLabel = label
        win.placeDragAt = Qt.point(x, y)
        let zone = win.tabZoneAt(x, y)
        if (zone === "outside") zone = ""
        if (zone !== win.tabDropZone) {
            win.tabDropZone = zone
            hints.message = zone === "" ? ""
                : qsTr("Release to open %1 in the %2 pane").arg(label).arg(zone)
            win.qaDump("place-drag")
        }
    }
    function placeDragEnded() {
        win.placeDragLabel = ""
        win.tabDropZone = ""
        hints.message = ""
    }
    function placeDragDropped(path, x, y) {
        const zone = win.tabZoneAt(x, y)
        win.placeDragEnded()
        if (zone === "left") win.openPathInPane(path, 0)
        else if (zone === "right") win.openPathInPane(path, 1)
        win.qaDump("place-drop")
    }

    // --- bulk rename (DESIGN §6.16) --------------------------------------
    property string bulkPattern: ""
    property string bulkLines: ""
    property string bulkSummary: ""

    /// Opens the preview once the rename prompt has finished fading, so the
    /// prompt's own refocus cannot steal the keyboard from the dialog.
    Timer {
        id: bulkConfirmAfterPrompt
        interval: Tokens.animFast + 60
        repeat: false
        onTriggered: {
            confirm.purpose = "bulk"
            confirm.open(win.bulkSummary, win.bulkLines, qsTr("Rename"), false)
            win.bulkConfirmPending = false
            win.qaDump("bulk-confirm-open")
        }
    }
    /// Between a bulk pattern's prompt closing and its confirmation opening.
    property bool bulkConfirmPending: false

    /// A selection the user just made can still be on its way into the list
    /// (DESIGN §2.2.1). Anything that counts, names or acts on the selection
    /// waits for it rather than using the previous one: say so and refuse.
    function selectionSettling() {
        // The previous rows stay painted until the new query is published.
        // Their selection must never stand in for the pending results.
        if (dirModel && dirModel.find_pending) return true
        if (!dirModel || !dirModel.selection_pending) return false
        // The same words the model uses when it refuses for this reason.
        win.alertText = qsTr("Selection is still being applied; wait and try again.")
        win.qaDump("selection-pending")
        return true
    }

    function askBulkRename() {
        if (!dirModel || dirModel.count === 0) return
        if (win.selectionSettling()) return
        const names = dirModel.bulk_names(dirModel.cursor)
        if (names !== "") {
            renameCard.openWith(dirModel, dirModel.cursor, names)
            win.qaDump("rename-card")
            return
        }
        // A name with a line break cannot be one line of the card: fall
        // back to the pattern prompt, which never shows names as lines.
        askBulkPattern()
    }

    /// Rename by pattern ({n}, {name}, {ext}): the palette's "Bulk rename
    /// by pattern", and the fallback for names the card cannot show.
    function askBulkPattern() {
        if (!dirModel || dirModel.count === 0) return
        if (win.selectionSettling()) return
        prompt.secret = false
        prompt.mode = "bulk"
        prompt.openWith(qsTr("Rename these files"), "{name}.{ext}",
                        qsTr("{n} number · {name} name · {ext} extension"))
        win.qaDump("bulk-prompt")
    }

    /// Show the plan before anything happens. A bulk rename the user has
    /// not seen is the most dangerous ordinary operation there is.
    function bulkPreview(pattern) {
        win.bulkPattern = pattern
        let plan = null
        try {
            plan = JSON.parse(dirModel.bulk_preview(dirModel.cursor, pattern))
        } catch (e) {
            plan = null
        }
        if (!plan) {
            prompt.errorText = qsTr("That pattern could not be read")
            win.qaDump("bulk-bad")
            return
        }
        if (!plan.ok) {
            // Stay in the prompt with the reason, so the pattern can be
            // corrected without retyping it.
            prompt.errorText = plan.summary
                + (plan.problems.length > 0 ? "  ·  " + plan.problems[0] : "")
            win.qaDump("bulk-refused")
            return
        }

        // Build the old → new list the user confirms against.
        let lines = []
        for (let i = 0; i < plan.rows.length && i < 12; i++) {
            const r = plan.rows[i]
            if (r.unchanged) continue
            lines.push(r.from + "  →  " + r.to)
        }
        if (plan.changing > lines.length)
            lines.push("… and " + (plan.changing - lines.length) + " more")

        // NOT confirm.open() straight after prompt.close(): closing the
        // prompt schedules a focusList() for when its fade finishes, and
        // that would land after the dialog took focus and hand the keyboard
        // back to the file list. Open the dialog once the prompt is gone.
        win.bulkLines = lines.join("\n")
        win.bulkSummary = plan.summary
        // Rows hold still from here until the confirmation is up: the plan
        // shown is the one applied (see liveHold).
        win.bulkConfirmPending = true
        bulkConfirmAfterPrompt.start()
        prompt.close()
        win.qaDump("bulk-confirm")
    }

    function bulkApply() {
        const err = dirModel.bulk_apply(dirModel.cursor, win.bulkPattern)
        if (err !== "") win.alertText = err
        win.bulkPattern = ""
        win.qaDump("bulk-done")
    }

    /// Eject a device. Refused while a transfer is running, because pulling
    /// a filesystem out from under a copy is how people lose data.
    function ejectDevice(path, revision) {
        const row = win.deviceList.find(d => d.path === path)
        const err = dirModel.device_unmount(path, revision || (row ? row.revision : 0))
        if (err !== "") win.alertText = err
    }

    /// The drive a sidebar menu was opened on.
    property string deviceMenuPath: ""
    property int deviceMenuRevision: 0
    /// The phone a sidebar menu was opened on.
    property string phoneMenuId: ""
    /// A phone row was clicked: browse it if it is open; while it waits for
    /// Trust, a second click stops waiting; otherwise open it (gio asks the
    /// phone; Gust answers the Trust question until the person taps it).
    function openPhone(id, stateKey, apps, fromMenu) {
        const d = win.deviceList.find((x) => x.name === id)
        const requirement = d && (win.placesInfo.setup || []).find(r => r.key === d.phone)
        if (d && (requirement ? requirement.packages.length > 0 : stateKey === "needs-package")) {
            connectPanel.showSupport(d.phone)
            return
        }
        if (!apps && !fromMenu && stateKey === "open" && d && d.mountPoint) { dirModel.navigate(d.mountPoint); return }
        if (stateKey === "trust" || stateKey === "unlock" || stateKey === "opening") {
            if (fromMenu) {
                connectPanel.showFeedback(qsTr("Waiting for your device"), qsTr("Keep it unlocked and tap Trust if asked."), false)
                return
            }
            dirModel.phone_cancel(id)
            hints.message = qsTr("Stopped waiting for the phone")
            return
        }
        if (!d) {
            connectPanel.showFeedback(qsTr("Device is no longer connected"), qsTr("Reconnect it, then choose it under Devices."), false)
            return
        }
        if (!win.beginPlaceFeedback("phone-open", id, qsTr("Opening %1…").arg(d.label))) return
        connectPanel.supportKey = d.phone
        connectPanel.feedbackBody = d.phone === "apple"
            ? qsTr("Unlock it and tap Trust if asked.")
            : qsTr("Unlock it and choose File transfer in its USB notification.")
        const model = win.connectionOwner
        const error = model.phone_open(id, apps === true)
        if (error !== "") win.finishPlaceFeedback("phone-open", id, error, model)
        win.qaDump("phone-open")
    }

    /// A device row was clicked: browse it if it is mounted, otherwise
    /// mount it. Gust never mounts anything on its own.
    function openDevice(path, revision) {
        const dev = win.deviceList.find(x => x.path === path)
        if (!dev || !dev.canAct) {
            win.alertText = qsTr("This drive or its identity is unavailable.")
            return
        }
        if (dev.locked) { win.askUnlock(path, revision || dev.revision); return }
        const err = dirModel.device_mount(path, revision || dev.revision)
        if (err !== "") win.alertText = err
    }

    property string unlockPath: ""
    property var unlockModel: null
    function askUnlock(path, revision) {
        const d = win.deviceList.find(x => x.path === path)
        if (!d || !dirModel.device_prepare_unlock(path, revision)) {
            win.alertText = qsTr("The device list changed. Choose the drive again.")
            return
        }
        win.unlockModel = dirModel
        win.unlockPath = path
        prompt.secret = true
        prompt.mode = "unlock"
        prompt.openWith(qsTr("Unlock %1").arg(d.label), "", qsTr("Never stored"))
        win.qaDump("unlock-prompt")
    }
    function unlockEntered(text) {
        const model = win.unlockModel
        win.unlockModel = null
        prompt.secret = false
        if (!model || model !== dirModel) return
        const err = model.device_unlock(win.unlockPath, text)
        if (err !== "") win.alertText = err
    }

    /// Ask for a fresh list of every place (on a worker); the sidebar and
    /// the Connect panel follow from places_json when it arrives.
    function refreshPlaces() {
        if (dirModel) dirModel.request_places()
    }
    /// Every connectable place, parsed (DESIGN §6.4.1).
    property var placesInfo: ({})
    function placesArrived() {
        let info = {}
        try { info = JSON.parse(dirModel.places_json) } catch (e) { info = {} }
        win.placesInfo = info
        const on = []
        const lost = []
        for (const kind of ["tailnet", "ssh", "cloud"]) {
            for (const p of (info[kind] || [])) {
                if (!p.connected) continue
                on.push({ kind: kind, name: p.name, path: p.path, lost: p.lost })
                if (p.lost) lost.push(p.name)
            }
        }
        const sidebarPlaces = []
        for (const c of (info.computers || [])) {
            const mounted = c.routes.filter(r => r.connected)
            if (mounted.length === 0) continue
            const r = mounted.find(r => !r.lost) || mounted[0]
            sidebarPlaces.push({kind: r.kind, name: r.name, label: c.name, path: r.path, lost: r.lost})
            for (const other of mounted) {
                if (other === r || !other.lost) continue
                sidebarPlaces.push({kind: other.kind, name: other.name,
                    label: qsTr("%1 · %2").arg(c.name).arg(other.name), path: other.path, lost: true})
            }
        }
        for (const p of (info.cloud || []))
            if (p.connected) sidebarPlaces.push({kind: "cloud", name: p.name, path: p.path, lost: p.lost})
        win.connectedPlaces = sidebarPlaces
        win.lostPlaces = lost
        const lostKeys = on.filter(p => p.lost).map(p => p.kind + ":" + p.name)
        const recovery = connectPanel.recoveryCandidate(win.seenLostRoutes, dirModel.location)
        win.seenLostRoutes = lostKeys
        // Never replace a pending decision or interrupt a running file job.
        // The Connections picker remains available when a suggestion is deferred.
        if (recovery !== "" && !confirm.visible && !connectionRecovery.visible && !prompt.visible && !prompt.claimingFocus
            && !connectPanel.open && !palette.visible && !quickLook.open && !conflictDialog.visible
            && !contextMenu.open && !settingsPanel.open && !renameCard.open && !permissionsDialog.open && !trashPanel.open
            && !recentPanel.open && !everywherePanel.open && !filterInput.activeFocus && !searchInput.activeFocus
            && win.runningJobModels().length === 0) {
            connectionRecovery.routeKey = recovery
            connectionRecovery.open(qsTr("Connection lost"),
                qsTr("Another connection to this computer is known. Choose a connection to browse again. "
                     + "Its own SSH identity, account and folder will be checked; interrupted file operations are not retried."),
                qsTr("Choose connection"), false)
        }
        win.qaDump("places")
    }
    Connections {
        target: win.dirModel
        function onPlaces_jsonChanged() { win.placesArrived() }
    }

    /// Connect a place from the Connect panel. A Tailscale device first
    /// asks which login to use; the rest connect as configured.
    property var pendingTailnet: null
    property var sshAttempt: null
    property var connectionOwner: null
    function beginPlaceFeedback(op, name, title, owner) {
        if (connectPanel.busy) { connectPanel.showFeedback("", "", false); return false }
        const model = owner || dirModel
        if (!model) return false
        if (model.place_busy) {
            connectPanel.showFeedback(qsTr("Another connection is in progress"),
                qsTr("Wait for it to finish."), false)
            return false
        }
        if (!connectPanel.beginFeedback(op, name, title)) return false
        win.connectionOwner = model
        win.sshAttempt = null
        win.alertText = ""
        return true
    }
    function showSshCheck(model) {
        if (!win.sshAttempt || win.sshAttempt.model !== model || win.connectionOwner !== model || !connectPanel.busy) return
        connectPanel.sshCheck = true
        connectPanel.feedbackTitle = qsTr("Tailscale needs you to confirm this login to %1").arg(win.sshAttempt.label)
        connectPanel.feedbackBody = qsTr("Open the login page to continue connecting.")
        win.qaDump("ssh-check")
    }

    function retrySshCheck() {
        const attempt = win.sshAttempt
        if (connectPanel.busy || !connectPanel.sshRetry || !attempt || !attempt.model) return
        if (attempt.kind === "tailnet") win.startTailnetAttempt(attempt, attempt.user, false)
        else win.startSshAttempt(attempt.name, attempt.model, attempt.label)
    }

    function startSshAttempt(name, model, label) {
        if (!win.beginPlaceFeedback("remote-connect", name, qsTr("Connecting to %1…").arg(name), model)) return
        win.sshAttempt = { kind: "ssh", name: name, model: model, label: label || name }
        connectPanel.supportKey = "ssh"
        const error = model.remote_connect(name)
        if (error !== "") { win.alertText = error; win.finishPlaceFeedback("remote-connect", name, error, model) }
    }
    function finishPlaceFeedback(op, name, message, owner) {
        if (!win.connectionOwner || (owner && owner !== win.connectionOwner)) return
        if (connectPanel.completeFeedback(op, name, message)) {
            win.connectionOwner = null
            if (op === "cloud-setup") {
                connectPanel.feedbackTitle = message !== "" ? qsTr("Cloud storage setup needs attention") : qsTr("Continue setup in your terminal")
                if (message === "") {
                    connectPanel.feedbackBody = qsTr("Finish rclone config in the terminal, then check again.")
                    hints.message = connectPanel.feedbackBody
                }
            }
            if (op === "setup-install") {
                connectPanel.feedbackTitle = message === "" ? qsTr("Connection support is installed") : qsTr("Setup did not finish")
                if (message === "") connectPanel.feedbackBody = name === "apple"
                    ? qsTr("Reconnect your device, then choose it under Devices.")
                    : qsTr("Choose what to connect to.")
                win.refreshPlaces()
            }
        }
    }
    function installSupport(key) {
        if (win.chooserMode) return
        if (connectPanel.busy) { connectPanel.showFeedback("", "", false); return }
        connectPanel.showSupport(key)
        if (!connectPanel.missingSupport || !connectPanel.requirement.installable) return
        if (!win.beginPlaceFeedback("setup-install", key, qsTr("Installing connection support…"))) return
        connectPanel.feedbackBody = qsTr("Approve the system prompt and keep Gust open.")
        const model = win.connectionOwner
        const error = model.install_support(key)
        if (error !== "") win.finishPlaceFeedback("setup-install", key, error, model)
    }
    function forgetConnectionOwner(model) {
        if (win.pendingShareOpen && win.pendingShareOpen.model === model) {
            win.pendingShareOpen = null
            if (confirm.purpose === "share-open" && confirm.visible) confirm.close()
        }
        if (win.pendingTailnet && win.pendingTailnet.model === model) win.pendingTailnet = null
        if (win.sshAttempt && win.sshAttempt.model === model) {
            win.sshAttempt = null
            connectPanel.sshCheck = false
            connectPanel.sshRetry = false
        }
        if (win.shareBrowseOwner === model) {
            win.shareBrowseOwner = null
            win.shareBrowseServer = ""
        }
        if (win.connectionOwner !== model) return
        model.cancel_bookmark_connect()
        const pending = connectPanel.operation
        if (pending) connectPanel.completeFeedback(pending.op, pending.name,
            qsTr("Its tab was closed; the outcome is unknown."))
        win.connectionOwner = null
    }
    function requireSupport(key) {
        const requirement = (win.placesInfo.setup || []).find(r => r.key === key)
        if ((requirement && requirement.packages.length > 0) || (key === "ssh" && win.placesInfo.sshfs === false)) {
            connectPanel.showSupport(key)
            return false
        }
        return true
    }
    function connectPlace(kind, name, target, user, label) {
        if (kind === "mobile") { win.runAction("device-share:" + name); return }
        if (!win.requireSupport(kind === "cloud" ? "cloud" : "ssh")) return
        if (kind === "ssh") { win.startSshAttempt(name, dirModel, label); return }
        if (kind === "cloud") {
            if (!win.beginPlaceFeedback("cloud-connect", name, qsTr("Connecting to %1…").arg(name))) return
            connectPanel.supportKey = "cloud"
            const model = win.connectionOwner
            const error = model.cloud_connect(name)
            if (error !== "") { win.alertText = error; win.finishPlaceFeedback("cloud-connect", name, error, model) }
            return
        }
        if (connectPanel.busy) { connectPanel.showFeedback("", "", false); return }
        win.pendingTailnet = { name: name, target: target, model: dirModel, label: label || name }
        prompt.mode = "tailnet-user"
        prompt.secret = false
        prompt.openWith(qsTr("Log in to %1 as").arg(name), user,
                        qsTr("Uses your SSH key"))
        win.qaDump("tailnet-user-prompt")
    }
    function tailnetUserEntered(text) {
        const t = win.pendingTailnet
        prompt.close()
        win.pendingTailnetUser = text
        win.startTailnetAttempt(t, text, false)
    }
    function startTailnetAttempt(t, user, trust) {
        win.pendingTailnet = null
        if (!t || !t.model) {
            connectPanel.showFeedback(qsTr("Connection not started"),
                qsTr("Choose the computer again."), false)
            return
        }
        if (!win.beginPlaceFeedback("tailnet-connect", t.name, qsTr("Connecting to %1…").arg(t.name), t.model)) return
        connectPanel.supportKey = "ssh"
        win.sshAttempt = { kind: "tailnet", name: t.name, target: t.target, model: t.model, user: user, label: t.label || t.name }
        const error = t.model.tailnet_connect(t.name, t.target, user, trust)
        if (error !== "") { win.alertText = error; win.finishPlaceFeedback("tailnet-connect", t.name, error, t.model) }
    }
    property string pendingTailnetUser: ""
    /// Why `name` cannot be disconnected yet, or "" when nothing in any tab
    /// is still using it. A transfer that was asked to stop still holds the
    /// place until its worker has stopped: unmounting under a remote call
    /// that has not returned turns a clean stop into a failure.
    function placeWorkBlocker(kind, name) {
        // A stopping transfer is named first: it is the one the user may
        // already be waiting on.
        const rank = ["", "archive", "trash", "permissions", "transfer", "stopping"]
        let found = ""
        for (let i = 0; i < tabList.count; i++) {
            const m = tabs.objectAt(i)
            const w = m ? m.work_on_place(kind, name) : ""
            if (rank.indexOf(w) > rank.indexOf(found)) found = w
        }
        if (found === "stopping")
            return qsTr("A transfer on %1 is still stopping").arg(name)
        if (found === "transfer")
            return qsTr("A transfer on %1 is still running").arg(name)
        if (found === "permissions")
            return qsTr("Permissions on %1 are still being changed").arg(name)
        if (found === "trash")
            return qsTr("A Trash or Delete operation on %1 is still running").arg(name)
        if (found === "archive")
            return qsTr("Archive work on %1 is still running").arg(name)
        return ""
    }
    /// Refuse a disconnect while work still uses the place, saying so where
    /// the user asked for it.
    function refuseBusyDisconnect(kind, name) {
        const why = win.placeWorkBlocker(kind, name)
        if (why === "") return false
        if (connectPanel.open)
            connectPanel.showFeedback(qsTr("Not disconnected yet"), why, false)
        win.alertText = why
        win.qaDump("disconnect-refused-busy")
        return true
    }
    function disconnectPlace(kind, name) {
        if (kind === "ssh") win.runAction("remote-off:" + name)
        else if (kind === "cloud") win.runAction("cloud-off:" + name)
        else {
            if (win.refuseBusyDisconnect("tailnet", name)) return
            const e = dirModel.tailnet_disconnect(name)
            if (e !== "") win.alertText = e
        }
    }
    property var remoteMenuPlace: null
    // Mounted places whose server no longer answers. Still mounted (so
    // Disconnect is what clears them) but never shown as "connected".
    property var lostPlaces: []
    property var seenLostRoutes: []
    Timer {
        interval: 10000
        repeat: true
        running: win.connectedPlaces.length > 0 && win.active && !connectPanel.open && !connectionRecovery.visible
        onTriggered: if (dirModel && !dirModel.place_busy) win.refreshPlaces()
    }
    width: 1180
    height: 720
    minimumWidth: 520
    minimumHeight: 320
    visible: true
    title: (win.adminMode ? qsTr("Administrator — ") : "") + dirModel.location_display + " — Gust"
    /// The root window started by "Open as administrator".
    readonly property bool adminMode: dirModel ? dirModel.is_admin() : false
    color: Tokens.background

    // "standard" (safe default) or "vim". Both keep / for filter, : for
    // actions. Standard uses type-ahead to SELECT, never to search.
    property string keyPreset: "standard"
    property string viewMode: "grid"
    /// How a folder opens that has no remembered view (Settings). An Open or
    /// Save dialog starts as a list: there the name and date decide.
    property string defaultView: "grid"
    /// Lets the desktop suite, written for rows, choose where it starts.
    readonly property string qaView: { return qaWriter.env_path("GUST_QA_VIEW") }
    // A cross-location drop defaults to Copy (plan §2). Holding Shift asks
    // for Move explicitly — it is never inferred from where things came from.
    readonly property bool dropAsMove: false
    /// The sidebar shows names; false leaves its icons.
    property bool sidebarVisible: true
    /// Too narrow for names beside the files: they lie over them on request.
    readonly property bool narrow: win.width < Tokens.px(870)
    property bool sidebarOver: false
    onNarrowChanged: win.sidebarOver = false
    function toggleSidebar() {
        if (win.narrow) win.sidebarOver = !win.sidebarOver
        else win.sidebarVisible = !win.sidebarVisible
        win.qaDump("sidebar")
    }
    // The design's own second set of heights, for a low window. Measured
    // against the theme alone, not against what it changes.
    Binding { target: Tokens; property: "screenHeight"; value: win.screen ? win.screen.height : 0 }
    Binding { target: Tokens; property: "windowSize"; value: Qt.size(win.width, win.height) }
    Binding { target: Tokens; property: "lowWindow"; value: win.height < Tokens.px(810) }

    /// Nothing in this folder has been chosen yet, so nothing is marked. The
    /// cursor is there all the same: the first arrow key shows it, and so
    /// does the first key that would act on it (wake), without acting.
    property bool quiet: false
    property string quietPlace: ""
    /// The mouse chose something, or cleared the choice on empty space.
    property bool emptyTouch: false
    function touched() { win.quiet = win.emptyTouch; win.emptyTouch = false }
    function wake() {
        if (!win.quiet) return false
        win.quiet = false
        return true
    }
    /// A folder just opened. Coming up out of one keeps that one marked.
    function settleQuiet() {
        const at = dirModel ? dirModel.location : ""
        const up = win.quietPlace !== "" && win.quietPlace.startsWith(at === "/" ? at : at + "/")
        win.quietPlace = at
        win.quiet = !up && win.chooserMode === "" && dirModel.cursor <= 0 && dirModel.sel_count() === 0
    }
    Connections {
        target: dirModel
        function onLocationChanged() { win.settleQuiet() }
        // The folder the window opened with never changed to it.
        function onSettledChanged() { if (win.quietPlace === "" && dirModel.settled) win.settleQuiet() }
        function onCursorChanged() { if (dirModel.cursor > 0) win.quiet = false }
        function onSelection_textChanged() { if (dirModel.selection_text !== "") win.quiet = false }
    }
    // What the selection bar is about: what is selected, else the cursor.
    readonly property int chosenCount: {
        if (!dirModel || dirModel.count === 0) return 0
        const n = dirModel.selection_text !== "" ? dirModel.sel_count() : 0
        return n > 0 ? n : win.quiet ? 0 : 1
    }
    readonly property string chosenName: { return dirModel && dirModel.count > 0 ? (dirModel.cursor, win.namesTick, dirModel.entry_name(dirModel.cursor)) : "" }
    readonly property bool chosenIsFolder: { return !!dirModel && dirModel.count > 0 && (dirModel.cursor, win.namesTick, dirModel.is_dir(dirModel.cursor)) }
    readonly property string chosenPath: { return win.chosenIsFolder ? (dirModel.cursor, win.namesTick, dirModel.entry_path(dirModel.cursor)) : "" }
    /// Rows can change under a cursor that stays at the same number.
    property int namesTick: 0
    Connections {
        target: dirModel
        ignoreUnknownSignals: true
        function onRows_replaced(keep) { win.namesTick++ }
        function onStatusChanged() { win.namesTick++ }
    }

    readonly property var pinnedPaths: { return win.bookmarkList.filter(b => !b.scheme).map(b => b.path) }
    /// Pin or unpin the chosen folder, or the one shown.
    function togglePinAt(chosen) {
        const path = chosen && win.chosenPath !== "" ? win.chosenPath : dirModel.location
        const pinned = win.pinnedPaths.indexOf(path) >= 0
        win.runAction((pinned ? "unpin-" : "pin-") + (path === dirModel.location ? "here" : "row"))
    }
    /// The drive whose first folder a model shows: {label, icon, space}.
    function driveAt(m) {
        const at = m ? m.location : ""
        const d = at ? win.deviceList.find(x => x.mounted && x.mountPoint === at) : null
        return d && d.space ? { label: d.label, icon: d.phone ? "phone" : "drive", space: d.space } : null
    }
    /// Width the sidebar was dragged to; 0 is the theme's own width.
    property real sidebarWidth: 0

    // --- another app's Open or Save dialog (DESIGN §6.27) -----------------
    /// "" in an ordinary window. Set once at start, never bound: a binding
    /// here would rewrite the window size on every tab switch.
    property string chooserMode: ""
    /// These end in a folder, so making one is part of the job.
    readonly property bool chooserMakesFolders: chooserMode === "open-folder" || chooserMode === "save" || chooserMode === "save-many"
    /// chooser_target(): what accepting returns right now.
    property var chooserTarget: ({ kind: "none", name: "", count: 0 })
    /// No overlay owns the keyboard, so accepting cannot reach past one.
    readonly property bool chooserKeysFree: !win.overlayUp && !quickLook.open && !keyMapPanel.open
    /// The newest chooser_check still waiting. 0 is none; -1 is the moment
    /// inside the call, because a refusal is answered before it returns.
    property int chooserToken: 0
    readonly property bool chooserBusy: chooserToken !== 0
    property var chooserEarly: null
    /// The name and folder a check or a Replace question was about.
    /// chooser_accept reads the folder on screen, so an answer is only good
    /// while both still hold.
    property var chooserAsked: null
    /// The answer is written. Nothing may write a second one.
    property bool chooserAnswered: false
    /// A folder was just made here and is on its way to being the choice.
    property bool chooserMaking: false
    /// Ctrl+Return came in between: accept the new folder once it is.
    property bool chooserWaiting: false

    // --- tabs ---------------------------------------------------------
    //
    // A tab IS a DirModel: the model already owns location, history,
    // selection and filter, so a tab needs no new state type (DESIGN §6.6).
    // `dirModel` resolves to the active one, so all 120-odd existing call
    // sites keep working and there is exactly one definition of "current".
    // --- panes ----------------------------------------------------------
    //
    // At most two, side by side (DESIGN §6.7). A pane owns a set of tabs and
    // which one of them is showing; a tab already owns everything else, so
    // there is no third kind of state.
    property int paneCount: 1
    property int activePane: 0
    property real paneRatio: 0.5
    /// Each pane's active tab, as an INDEX INTO tabList.
    property var paneTab: [0, -1]

    /// The active tab of the active pane. Every existing call site that says
    /// `activeTab` keeps meaning "the tab the user is working in".
    property int activeTab: 0

    /// Indices of the tabs belonging to a pane, in list order.
    function paneTabs(p) {
        const out = []
        for (let i = 0; i < tabList.count; i++)
            if (tabList.get(i).pane === p) out.push(i)
        return out
    }
    /// The model a pane is showing, or null if it has no tabs.
    function paneModel(p) {
        const t = win.paneTab[p]
        return (t >= 0 && t < tabList.count) ? tabs.objectAt(t) : null
    }
    /// A pane's view mode is the view of the tab it is showing.
    /// Browse is on for the window, not for a folder or a tab: only its
    /// button and F4 change it, so it never opens or closes by itself
    /// (DESIGN §6.30). Two panes leave no room for it; it returns with one.
    property bool browse: false
    property real browseWidth: 0
    function setBrowse(on) {
        // Neither on nor off: a key that seems to do nothing must not decide
        // what the window looks like once the split is gone.
        if (win.paneCount > 1) {
            hints.message = qsTr("Browse needs the whole window. F3 closes the second pane.")
            win.qaDump("view")
            return
        }
        win.browse = on
        // A dialog's choice is for that dialog.
        if (win.chooserMode === "") dirModel.settings_set("browse", String(on))
        hints.message = ""
        win.refreshPanes()
        win.viewMode = win.paneViewMode(win.activePane)
        win.focusList()
        win.qaDump("view")
    }
    /// How a tab lists its folder, whether or not Browse covers it. An older
    /// Gust could remember "columns" here; that is Browse's business now.
    function tabLook(t) {
        const look = t >= 0 && t < tabViews.length ? tabViews[t] : ""
        return look === "rows" || look === "grid" || look === "mixed" ? look : win.defaultView
    }
    function paneViewMode(p) {
        if (win.browse && win.paneCount === 1) return "columns"
        const look = win.tabLook(win.paneTab[p])
        // Folders, then a list: the grid, with its files as lines.
        return look === "mixed" ? "grid" : look
    }

    /// Make a pane active. Focus moves only on an explicit action, never
    /// because a job finished or a listing settled (DESIGN §6.7 rule 1).
    function focusPane(p) {
        if (p < 0 || p >= win.paneCount) return
        if (win.activePane === p) return
        win.activePane = p
        win.activeTab = win.paneTab[p]
        win.refreshActiveModel()
        win.viewMode = win.paneViewMode(p)
        win.focusList()
        win.refreshPaneTabCount()
        win.qaDump("pane-focus")
    }

    /// Open the second pane, moving the active tab into it when there is
    /// more than one to spare, or opening a fresh tab there when there is not.
    function splitPane() {
        if (win.chooserMode) return
        if (win.paneCount > 1) {
            hints.message = qsTr("Already two panes")
            return
        }
        win.paneCount = 2
        const mine = win.paneTabs(0)
        if (mine.length > 1) {
            // Move the active tab across: the user asked for this location
            // beside the others, not for a duplicate of it.
            const moving = win.activeTab
            tabList.setProperty(moving, "pane", 1)
            win.paneTab = [win.firstTabOf(0), moving]
        } else {
            // The only tab stays put; the new pane opens where it is, so the
            // split shows something immediately rather than an empty half.
            tabList.append({ startPath: win.hereTarget(win.dirModel), label: "…", pane: 1 })
            tabViews.push(win.tabLook(win.paneTab[0]))
            win.paneTab = [win.paneTab[0], tabList.count - 1]
            win.splitMadeModel = win.tabModelAt(tabList.count - 1)
        }
        win.activePane = 1
        win.activeTab = win.paneTab[1]
        win.activateTab(win.activeTab)
        win.armSplitTab(tabList.get(win.activeTab).startPath)
        win.refreshPaneTabCount()
        win.qaDump("pane-split")
    }

    /// The tab the split itself opened (single-tab split, folder or place
    /// dropped on the right). The user never asked for it as a tab, so
    /// closing the pane takes it away again (DESIGN §6.7 rule 2), but only
    /// while it is untouched: once it goes somewhere else or starts work it
    /// is the user's tab for good.
    property var splitMadeModel: null
    onSplitMadeModelChanged: splitMadeAt = ""
    /// Where that tab opened, as its raw location token (two folders can share
    /// a label); going anywhere else makes the tab the user's.
    property string splitMadeAt: ""

    /// Navigation publishes later, and the initial folder may already be the
    /// model's startup location. Record its intended identity without waiting
    /// for a location-change signal that might never fire.
    function armSplitTab(target) {
        const m = win.splitMadeModel
        win.splitMadeAt = !m ? "" : target.startsWith("token:") ? target.substring(6) : m.token_for(target)
    }

    /// A transfer makes the split's own tab the user's, even after it
    /// finishes, fails or is undone. Call before polling: the poll that sees
    /// a job end also forgets it.
    function noteSplitTabWork(m) {
        if (m === win.splitMadeModel && m.job_running()) win.splitMadeModel = null
    }

    function noteSplitTabMoved(m) {
        if (m === win.splitMadeModel && win.splitMadeAt !== "" && m.location_token() !== win.splitMadeAt)
            win.splitMadeModel = null
    }

    /// Is tab `i` that tab, untouched and with nothing running or undoable?
    function isSplitScratch(i) {
        const m = win.tabModelAt(i)
        return !!m && m === win.splitMadeModel
            && !m.job_running() && !m.archive_running() && !m.sharing_busy && !m.trash_busy
            && m.undo_label() === ""
            && closeTabAfterCancel.models.indexOf(m) < 0
    }

    /// Where to go, as tabs and panes pass it around: "token:" + a raw path
    /// token for a folder Gust is showing, else a path the user typed or
    /// picked from a list of places (DESIGN §2.2.1). A token is opened by its
    /// exact bytes and never retried as text; a refusal is what the user sees.
    function navigateTarget(m, target) {
        if (target.startsWith("token:")) m.navigate_token(target.substring(6))
        else m.navigate(target)
    }
    /// A displayed row as such a target, or "" when that row is gone.
    function rowTarget(m, row) {
        const t = m ? m.entry_token(row) : ""
        return t !== "" ? "token:" + t : ""
    }
    /// The folder a model is showing as such a target ("" without one).
    function hereTarget(m) {
        const t = m ? m.location_token() : ""
        return t !== "" ? "token:" + t : ""
    }
    /// Said when a row asked for is no longer in the list.
    function rowGone() {
        win.alertText = qsTr("That folder is no longer in the list")
        win.qaDump("row-gone")
    }

    /// Show `path` (a target, see navigateTarget) in pane `side` (0 left,
    /// 1 right), labelled `label` until the tab names itself. With one pane,
    /// the left is the pane already open and the right opens the split.
    function openPathInPane(path, side, label) {
        if (!path || path === "") return
        if (side === 0 && win.paneCount < 2) {
            win.navigateTarget(win.dirModel, path)
            win.focusList()
            win.qaDump("pane-open-path")
            return
        }
        if (win.paneCount > 1) {
            const m = win.paneModel(side)
            win.focusPane(side)
            if (m) win.navigateTarget(m, path)
            win.focusList()
            win.qaDump("pane-open-path")
            return
        }
        // A token's hex is never a label.
        const shown = label ? label : path.startsWith("token:") ? "…" : win.lastSegment(path)
        tabList.append({ startPath: path, label: shown, pane: 1 })
        tabViews.push(win.tabLook(win.paneTab[0]))
        const at = tabList.count - 1
        win.paneCount = 2
        win.paneTab = [win.paneTab[0], at]
        win.splitMadeModel = win.tabModelAt(at)
        win.activePane = 1
        win.activeTab = at
        win.activateTab(at)
        win.armSplitTab(tabList.get(win.activeTab).startPath)
        win.refreshPaneTabCount()
        win.focusList()
        win.qaDump("pane-split")
    }

    /// The pane holding nothing but the split's own idle tab, or -1.
    function scratchPane() {
        for (let q = 0; q < win.paneCount; q++) {
            const t = win.paneTabs(q)
            if (t.length === 1 && win.isSplitScratch(t[0])) return q
        }
        return -1
    }

    /// Close a pane. Its tabs move to the survivor rather than being
    /// discarded: a pane is a layout, and closing a layout must not lose a
    /// location, still less a running job (DESIGN §6.7 rule 2). The one
    /// exception is the tab the split opened by itself: while it is still
    /// its pane's only tab and idle, turning the split off closes that pane
    /// and the tab with it, whichever pane had the focus.
    function closePane(p) {
        if (win.paneCount < 2) {
            hints.message = qsTr("This is the only pane")
            return
        }
        // A pane that already emptied itself (its last tab closed) is the
        // one to close; otherwise the split's own pane goes first.
        const s = win.scratchPane()
        if (s >= 0 && win.paneTabs(p).length > 0) p = s
        const keep = p === 0 ? 1 : 0
        const mine = win.paneTabs(p)
        const scratch = mine.length === 1 && win.isSplitScratch(mine[0]) ? mine[0] : -1
        win.splitMadeModel = null
        for (let i = 0; i < tabList.count; i++)
            if (tabList.get(i).pane === p) tabList.setProperty(i, "pane", keep)
        win.paneCount = 1
        // Everything is pane 0 again once there is only one pane.
        for (let j = 0; j < tabList.count; j++) tabList.setProperty(j, "pane", 0)
        let showing = win.paneTab[keep]
        if (scratch >= 0) {
            tabList.remove(scratch)
            tabViews.splice(scratch, 1)
            if (showing > scratch) showing -= 1
        }
        win.paneTab = [showing >= 0 ? showing : 0, -1]
        win.activePane = 0
        win.activeTab = win.paneTab[0]
        win.activateTab(win.activeTab)
        win.refreshPaneTabCount()
        win.qaDump("pane-close")
    }

    /// The last path segment, for naming a destination in a sentence.
    function lastSegment(p) {
        if (!p || p === "") return "?"
        const cut = p.lastIndexOf("/")
        return (cut >= 0 && cut < p.length - 1) ? p.substring(cut + 1) : p
    }

    function firstTabOf(p) {
        const t = win.paneTabs(p)
        return t.length > 0 ? t[0] : -1
    }

    /// Copy or move the selection to the other pane's folder. Both go
    /// through the same engine, journal and undo as any other operation
    /// (DESIGN §6.7 rule 4); with one pane there is no other side, and
    /// refusing with a reason beats doing nothing.
    function sendToOtherPane(asMove) {
        if (win.chooserMode) return
        if (win.paneCount < 2) {
            win.alertText = qsTr("Only one pane is open — split first (:split)")
            win.qaDump("pane-send-refused")
            return
        }
        const other = win.activePane === 0 ? 1 : 0
        const dest = win.paneModel(other)
        const src = win.dirModel
        if (!dest || !src) return
        const destToken = dest.location_token()
        if (destToken === src.location_token()) {
            win.alertText = qsTr("Both panes are showing the same folder")
            win.qaDump("pane-send-refused")
            return
        }
        const err = asMove ? src.move_selection_to_token(destToken)
                           : src.copy_selection_to_token(destToken)
        if (err === "?conflict") { win.transferStarted(src, err, "pane-send"); return }
        if (err !== "") {
            win.alertText = err
            win.qaDump("pane-send-refused")
            return
        }
        // A job nobody polls never finishes, and then every later operation
        // is refused because one is "still running".
        hints.message = (asMove ? qsTr("Moving to ") : qsTr("Copying to "))
                     + win.lastSegment(dest.location)
        jobTimer.start()
        win.qaDump("pane-send")
    }

    // NOT `tabs.objectAt(activeTab)` as a binding: objectAt is a function
    // call with no change notification, so the binding evaluated once while
    // the Instantiator was still empty and stayed null forever. It is a
    // plain property, refreshed whenever the tab set or the active tab
    // changes.
    property var dirModel: null
    // Each tab has its own model: a newly active one fetches the place list
    // so the sidebar never shows another tab's stale connections.
    onDirModelChanged: {
        if (dirModel && dirModel.places_json === "{}") win.refreshPlaces()
        hints.message = ""
        // A menu waiting for another tab's selection never opens over this one.
        if (win.menuIntent && win.menuIntent.model !== dirModel) win.menuIntent = null
        if (win.deleteModel && win.deleteModel !== dirModel) {
            win.cancelDeletePlan()
            if (confirm.visible && confirm.purpose === "trash") confirm.close()
        }
        if (win.trashPanelModel && win.trashPanelModel !== dirModel) trashPanel.hide()
        win.syncFilterBar(true)
    }

    /// The editor belongs to one folder in one tab. A delayed keystroke must
    /// never start a walk in a newly focused pane. An unused field may stay
    /// open when cycling tabs.
    function syncFilterBar(switched = false) {
        if (switched) {
            searchDebounce.stop()
            if (searchInput.text !== "" || !dirModel || dirModel.finding || dirModel.filter !== "") {
                filterBar.searchActive = false
                searchInput.text = ""
            }
        }
        if (!dirModel || filterBar.searchActive) return
        const text = dirModel.filter
        if (!switched && text === filterInput.text && filterInput.activeFocus) return
        const typing = filterInput.activeFocus
        filterInput.text = text
        filterBar.filterActive = text !== ""
        if (typing && !filterBar.filterActive) win.focusList()
    }
    Connections {
        target: dirModel
        function onFilterChanged() { win.syncFilterBar() }
        function onLocationChanged() { win.syncFilterBar(true) }
    }

    // Back/Forward availability. can_go_back() is a call, which QML never
    // re-evaluates on its own: the arrows kept whatever look they had at
    // start-up (Back dim while it worked). Reading `location` makes the
    // binding re-run on every navigation.
    readonly property bool canBack: dirModel ? (dirModel.location, dirModel.can_go_back()) : false
    readonly property bool canForward: dirModel ? (dirModel.location, dirModel.can_go_forward()) : false

    // While an overlay refers to a row BY INDEX (the rename prompt or card, a
    // context menu, Quick Look, a confirm or conflict dialog), or a drag or a
    // selection band is in flight, a file created or deleted by another program must not shift the
    // rows under it: the rename would hit the wrong file. Live updates, and
    // finished re-sorts and re-filters, wait and land when it closes.
    readonly property bool liveHold: palette.visible || confirm.visible || connectionRecovery.visible || settingsPanel.open || trashPanel.open || recentPanel.open || connectPanel.open || deviceSharing.open || everywherePanel.open
                                     || contextMenu.open || contextMenu.dispatching || conflictDialog.visible || quickLook.open
                                     || prompt.visible || prompt.claimingFocus || renameCard.open
                                     || paneA.dragActive || (paneBLoader.item ? paneBLoader.item.dragActive : false)
                                     || paneA.bandActive || (paneBLoader.item ? paneBLoader.item.bandActive : false)
                                     || !!win.menuIntent || !!win.bulkConfirmPending
    onLiveHoldChanged: {
        for (let i = 0; i < tabList.count; i++) {
            const m = tabs.objectAt(i)
            if (m) m.hold_live_updates(win.liveHold)
        }
    }

    function refreshActiveModel() {
        // The Instantiator drops and rebuilds delegates when the tab set
        // changes; objectAt() is null for those frames. Every binding in the
        // tree would throw, so hold the last good model until a real one
        // exists. The UI is never handed a null.
        const m = tabs.objectAt(win.activeTab)
        if (m) win.dirModel = m
        win.refreshTabLabels()
        win.refreshPaneTabCount()
    }

    /// The visible name of each tab: the last path segment, or "/" at the
    /// root. Recomputed on every navigation because a tab is named by where
    /// it currently is.
    function refreshTabLabels() {
        for (let i = 0; i < tabList.count; i++) {
            const m = tabs.objectAt(i)
            if (!m) continue
            // A tab not opened yet (restored, or opened in the background)
            // keeps the name it was given until it lists its folder.
            const keep = !m.everActivated && tabList.get(i).startPath !== "" && i !== win.activeTab
            const name = keep ? tabList.get(i).label : m.tabLabel
            if (tabList.get(i).label !== name)
                tabList.setProperty(i, "label", name)
            if (tabList.get(i).fullPath !== m.tabPath)
                tabList.setProperty(i, "fullPath", m.tabPath)
        }
    }
    onActiveTabChanged: {
        win.sessionChanged()
        refreshActiveModel()
        // The transfer card belongs to the tab on screen.
        win.job = null
        if (win.runningJobModels().length > 0) jobTimer.start()
    }
    // tabList.count, NOT tabs.count: Instantiator's count does not notify,
    // so the strip stayed hidden after a second tab appeared. The ListModel
    // is the source of truth for how many tabs there are.
    readonly property int tabCount: tabList.count
    /// How many tabs the ACTIVE pane has — what the strip reflects.
    property int activePaneTabCount: 1

    // Each pane's model and view as PLAIN PROPERTIES. They were bindings
    // over paneModel()/paneViewMode(), which are function calls: QML cannot
    // track those, so they evaluated once against an empty Instantiator and
    // the panes rendered nothing at all (DESIGN §6.6.1).
    property var paneAModel: null
    property var paneBModel: null
    property string paneAView: "rows"
    property string paneBView: "rows"
    property string paneALook: "grid"
    property string paneBLook: "grid"
    /// Rows or Grid for the active tab, for the switcher and the menus.
    property string shownLook: "grid"

    function refreshPanes() {
        const a = win.paneModel(0)
        if (a) win.paneAModel = a
        win.paneBModel = win.paneCount > 1 ? win.paneModel(1) : null
        win.paneAView = win.paneViewMode(0)
        win.paneBView = win.paneViewMode(1)
        win.paneALook = win.tabLook(win.paneTab[0])
        win.paneBLook = win.tabLook(win.paneCount > 1 ? win.paneTab[1] : -1)
        win.shownLook = win.tabLook(win.activeTab)
        // Restored/same-view tabs never pass through setView(). The pane
        // owners, including the inactive split, decide which models render.
        for (let i = 0; i < tabList.count; i++) {
            const m = tabs.objectAt(i)
            // Every view draws a picture's thumbnail beside its name.
            if (m) m.request_thumbnails(m === win.paneAModel || m === win.paneBModel)
        }
    }
    function refreshPaneTabCount() {
        win.activePaneTabCount = win.paneTabs(win.activePane).length
        win.refreshPanes()
    }

    // Per-tab view mode. Kept beside the tab rather than in the model,
    // because the view lives in QML (the model does not duplicate it).
    property var tabViews: ["grid"]

    function tabModelAt(i) { return tabs.objectAt(i) }

    /// `path` is a target (see navigateTarget); none opens this folder again.
    function newTab(path) {
        if (win.chooserMode) return
        const here = path && path !== "" ? path : win.hereTarget(dirModel)
        // Opens BESIDE the active tab, not at the end: "open in new tab"
        // should land where the eye already is.
        const at = activeTab + 1
        tabList.insert(at, { startPath: here, label: "…",
                             pane: win.activePane })
        tabViews.splice(at, 0, win.defaultView)
        // Other panes still show their original tab after the shared list shifts.
        win.paneTab = win.paneTab.map(function (t) {
            return t >= at ? t + 1 : t
        })
        activateTab(at)
        win.refreshPaneTabCount()
        win.qaDump("tab-new")
    }

    function closeTab(i) {
        if (tabList.count <= 1) {
            // A file manager with no tab has nothing to show.
            hints.message = qsTr("This is the last tab")
            return
        }
        const m = tabModelAt(i)
        if (m && closeTabAfterCancel.models.indexOf(m) >= 0) {
            // Already asked and confirmed: the tab is waiting for its work to
            // stop, and a second request must not ask again or skip the wait.
            hints.message = qsTr("Still stopping…")
            win.qaDump("tab-close-waiting")
            return
        }
        if (m && (m.job_running() || m.archive_running() || m.permissions_running() || m.trash_busy || m.sharing_busy)) {
            // Work belongs to the tab that started it. Closing it asks
            // first, exactly as closing the window does.
            win.pendingCloseTab = i
            confirm.purpose = "closetab"
            if (m === win.emptyTrashModel)
                confirm.open(qsTr("Empty Trash is still running"),
                    qsTr("Closing asks it to stop. Items already removed cannot be restored."),
                    qsTr("Stop and close"), true)
            else if (m.sharing_busy)
                confirm.open(qsTr("File sharing is still running"),
                    qsTr("Closing asks it to stop. Changes may already have been accepted."),
                    qsTr("Stop and close"), true)
            else if (m.job_running())
                confirm.open(qsTr("A transfer is still running"),
                             qsTr("Closing asks it to stop; the current item may leave temporary files."),
                             qsTr("Stop and close"), true)
            else if (m.trash_busy)
                confirm.open(qsTr("File operations are still running"),
                             qsTr("The tab closes when the operations finish."),
                             qsTr("Close when finished"), false)
            else if (m.permissions_running() && !m.archive_running())
                confirm.open(qsTr("Permissions are still being changed"),
                             qsTr("It can't stop part-way. The tab closes when it's done."),
                             qsTr("Close when finished"), false)
            else if (m.permissions_running())
                confirm.open(qsTr("Archive work and a permissions change are still running"),
                             qsTr("They can't stop part-way. The tab closes when they're done."),
                             qsTr("Close when finished"), false)
            else
                confirm.open(qsTr("Archive work is still running"),
                             qsTr("It can't stop part-way. The tab closes when it's done."),
                             qsTr("Close when finished"), false)
            win.qaDump("tab-close-blocked")
            return
        }
        const owner = tabList.get(i).pane
        tabList.remove(i)
        tabViews.splice(i, 1)
        // Every stored index above the removed one shifts down by one.
        const pt = win.paneTab.map(function (t) {
            return t > i ? t - 1 : (t === i ? -1 : t)
        })
        win.paneTab = pt
        if (activeTab >= tabList.count) activeTab = tabList.count - 1
        else if (i < activeTab) activeTab -= 1
        // A pane that just lost its last tab closes: an empty half of the
        // window shows nothing and does nothing.
        if (win.paneCount > 1 && win.paneTabs(owner).length === 0) {
            win.closePane(owner)
            return
        }
        if (win.paneTab[win.activePane] < 0) {
            const left = win.paneTabs(win.activePane)
            if (left.length > 0) activeTab = left[0]
        }
        activateTab(activeTab)
        win.refreshPaneTabCount()
        win.qaDump("tab-close")
    }

    property int pendingCloseTab: -1
    property string pendingCloudOff: ""

    function activateTab(i) {
        if (i < 0 || i >= tabList.count) return
        activeTab = i
        // The pane showing this tab is the one the user is now in.
        const owner = tabList.get(i).pane
        if (owner !== win.activePane && owner < win.paneCount)
            win.activePane = owner
        const pt = win.paneTab.slice()
        pt[win.activePane] = i
        win.paneTab = pt
        const it = tabs.objectAt(i)
        if (it && !it.everActivated) {
            it.everActivated = true
            const p = it.startPath
            if (p && p.startsWith("token:")) it.navigate_token(p.substring(6))
            else if (p && p !== "") it.navigate(p)
            else it.reload()
        }
        win.viewMode = win.paneViewMode(win.activePane)
        // activeTab's synchronous handler ran before paneTab was updated.
        // Publish the final pane owner even when the tab/view did not change.
        win.refreshPaneTabCount()
        win.focusList()
        win.qaDump("tab-activate")
    }

    function nextTab(step) {
        // Cycling stays inside the active pane: Ctrl+Tab should not throw the
        // user into the other half of the window.
        const mine = win.paneTabs(win.activePane)
        if (mine.length <= 1) return
        const at = mine.indexOf(win.activeTab)
        let k = (at + step) % mine.length
        if (k < 0) k += mine.length
        activateTab(mine[k])
    }

    // --- helpers -----------------------------------------------------------
    function activePaneItem() {
        if (win.activePane === 1 && paneBLoader.item) return paneBLoader.item
        return paneA
    }
    function currentView() { return win.activePaneItem().currentView() }
    function setView(m) {
        if (m === "columns") { win.setBrowse(true); return }
        // Each tab keeps its own view, so switching tabs restores what that
        // tab was showing rather than what the last one chose.
        if (win.activeTab >= 0) win.tabViews[win.activeTab] = m
        win.refreshPanes()
        // While Browse is on this is how it draws a previewed folder.
        viewMode = win.paneViewMode(win.activePane)
        // Transient feedback must not outlive what it describes.
        hints.message = ""
        // An EXPLICIT choice, so it is remembered for this location.
        // applyRememberedView() must never call this.
        dirModel.remember_view(m)
        win.sessionChanged()
        focusList()
        qaDump("view")
    }
    // Adopt the view this location should use, without recording anything.
    //
    // A remembered explicit choice wins; otherwise a suggestion (Grid for
    // Pictures); otherwise whatever is already showing stays. Deliberately
    // does NOT call setView(), because that would write the suggestion back
    // as though the user had chosen it.
    function applyRememberedView() { win.adoptView(dirModel.view_for_here()) }
    function adoptView(want) {
        if ((want === "rows" || want === "grid" || want === "mixed") && want !== win.tabLook(win.activeTab)) {
            // The pane shows tabViews, not viewMode: update both, or the
            // switcher says one view while the pane shows another.
            if (win.activeTab >= 0) win.tabViews[win.activeTab] = want
            win.refreshPanes()
            viewMode = win.paneViewMode(win.activePane)
            qaDump("view")
        }
    }

    function clearFilter() {
        dirModel.set_filter_text("")
        filterBar.filterActive = false
        hints.message = ""
        win.focusList()
        win.qaDump("filter-cleared")
    }

    function keepFilter() {
        if (filterInput.text === "") win.clearFilter()
        else { win.wake(); win.focusList() }
    }

    function openFilter() {
        if (filterBar.searchActive) win.closeSearch(true)
        filterBar.filterActive = true
        filterInput.forceActiveFocus()
    }

    /// Ctrl+F: everywhere (DESIGN §6.31). Results of a search in this folder
    /// are edited where they are. The administrator window searches only the
    /// folder it shows.
    function searchEverywhere() {
        if (win.adminMode || (dirModel && dirModel.finding)) {
            win.openSearch()
            return
        }
        hints.message = ""
        if (filterBar.searchActive) win.closeSearch(false)
        forgetNames.stop()
        everywherePanel.show("")
        win.qaDump("everywhere-open")
    }
    // The names of every file take memory. Keep them while they are likely to
    // be wanted again.
    Timer {
        id: forgetNames
        interval: 5 * 60 * 1000
        onTriggered: if (dirModel) dirModel.everywhere_forget()
    }

    /// This folder and below. Edits the query whose results are on screen.
    function openSearch(insideFiles = false) {
        hints.message = ""
        if (filterBar.filterActive) win.clearFilter()
        if (!filterBar.searchActive) {
            filterBar.contentSearch = dirModel.find_content
            searchInput.text = dirModel.finding ? dirModel.findNeedle : ""
            filterBar.searchActive = true
        }
        if (insideFiles) {
            searchDebounce.stop()
            filterBar.contentSearch = true
        }
        searchInput.forceActiveFocus()
        searchInput.selectAll()
        win.qaDump("search-open")
    }

    function applySearch() {
        const query = searchInput.text.trim()
        if (query === "") dirModel.find_clear()
        else if (!dirModel.finding || query !== dirModel.findNeedle || filterBar.contentSearch !== dirModel.find_content) {
            if (filterBar.contentSearch) dirModel.grep_start(query)
            else dirModel.find_start(query)
        } else if (dirModel.empty_reason) {
            dirModel.find_retry()
        }
    }

    /// Enter submits even before the debounce expires. Escape restores the
    /// folder and the row the search started from.
    function closeSearch(keep) {
        searchDebounce.stop()
        if (keep) win.applySearch()
        else dirModel.find_clear()
        filterBar.searchActive = false
        win.focusList()
        win.qaDump(keep ? "search-kept" : "search-closed")
    }

    function focusList() {
        // Overlays own the keyboard while they are up. The filter BAR is not
        // an overlay: a committed filter keeps narrowing the list while the
        // list itself takes the keys again, so it must not block refocusing
        // or every key after Return goes nowhere.
        // `prompt.claimingFocus` as well as `prompt.visible`: the prompt's
        // visibility is an animated opacity, so for the first frames after
        // it opens it does not count as visible. The palette closing in that
        // window used to steal the keyboard, leaving a prompt on screen that
        // could not be typed into.
        if (win.overlayUp) return
        listFocus.forceActiveFocus()
    }
    readonly property bool overlayUp:
        palette.visible || confirm.visible || connectionRecovery.visible || contextMenu.open
        || conflictDialog.visible || settingsPanel.open || trashPanel.open || recentPanel.open || connectPanel.open
        || everywherePanel.open
        || prompt.visible || prompt.claimingFocus || renameCard.open || permissionsDialog.open
        || deviceSharing.open

    /// Open Quick Look for the cursor row, or close it if it is already up.
    /// Never launches the file: peek_row reads bytes and metadata only.
    function toggleQuickLook() {
        if (quickLook.open) {
            quickLook.hide()
            win.focusList()
            win.qaDump("quicklook")
            return
        }
        if (!dirModel || dirModel.count === 0) return
        quickLook.show(dirModel.peek_row(dirModel.cursor), dirModel.cursor)
        win.qaDump("quicklook")
    }

    /// Ask the model what accepting would return. The button's words come
    /// from this, so it runs after every change to the list, never on a timer.
    function refreshChooserTarget() {
        if (win.chooserMode === "") return
        try { win.chooserTarget = JSON.parse(dirModel.chooser_target()) } catch (e) {}
        win.qaDump("chooser-target")
    }

    /// Choosing for another app: the primary button, Return in the name
    /// field and Ctrl+Return all land here. Nothing is opened, copied or
    /// changed; the app does what it wants with the answer.
    function chooserAccept() {
        if (win.chooserAnswered || win.chooserBusy) return
        if (win.chooserMaking) { win.chooserWaiting = true; return }
        if (!win.chooserKeysFree) return
        if (chooserBar.resultsPending && (dirModel.find_pending || filterBar.queryPending)) {
            // What was found is not on screen yet, so nobody chose it.
            hints.message = qsTr("Still searching: press again when the results are in")
            return
        }
        if (win.selectionSettling() || dirModel.filter_pending) return
        win.refreshChooserTarget()
        if (!chooserBar.canAccept) return
        chooserBar.error = ""
        const name = chooserFooter.name
        if (win.chooserMode !== "save" && win.chooserMode !== "save-many") {
            win.chooserAnswer(name)
            return
        }
        // A Save replaces whatever is there, so the disk is asked first, on
        // a worker. Cancel keeps working meanwhile: a stalled mount never
        // traps the user in here.
        win.chooserAsked = { name: name, location: dirModel.location }
        win.chooserToken = -1
        win.chooserEarly = null
        const token = dirModel.chooser_check(name)
        win.chooserToken = token
        const early = win.chooserEarly
        win.chooserEarly = null
        if (early && early.token === token) win.chooserChecked(token, early.status)
        win.qaDump("chooser-check")
    }

    /// A folder made here is the choice now, or (false) the user moved on.
    function chooserFolderMade(chosen) {
        const accept = win.chooserWaiting && chosen
        win.chooserMaking = false
        win.chooserWaiting = false
        win.refreshChooserTarget()
        if (accept) win.chooserAccept()
    }

    /// chooser_checked: the disk's answer about the name that was asked.
    function chooserChecked(token, statusJson) {
        if (win.chooserToken === -1) {
            win.chooserEarly = { token: token, status: statusJson }
            return
        }
        // Only the newest question counts. Leaving the folder also drops it
        // (chooserForgetCheck), so an old "clear" cannot bless a new folder.
        if (token === 0 || token !== win.chooserToken) return
        win.chooserToken = 0
        let status
        try { status = JSON.parse(statusJson) }
        catch (e) { status = { state: "error", message: qsTr("Could not check the name") } }
        const asked = win.chooserAsked
        // Something else took over while the disk answered. Its question is
        // the one on screen, so this answer waits for the user to ask again.
        if (!win.chooserKeysFree) {
            win.chooserAsked = null
            hints.message = qsTr("Not saved yet: press Save again")
            return
        }
        if (status.state === "clear") {
            win.chooserAsked = null
            win.chooserAnswer(asked.name)
        } else if (status.state === "replaces") {
            win.chooserAskReplace(status.names)
        } else if (status.state === "folder") {
            // The typed name is a folder: open it and keep the name, which
            // may be meant for a file inside.
            win.chooserAsked = null
            dirModel.navigate(status.path)
            chooserFooter.focusName()
        } else {
            win.chooserAsked = null
            chooserBar.error = status.message
        }
        win.qaDump("chooser-checked")
    }

    /// The folder changed under a check that had not answered.
    function chooserForgetCheck() {
        if (!win.chooserBusy) return
        dirModel.chooser_forget()
        win.chooserToken = 0
        win.chooserAsked = null
    }

    function chooserAskReplace(names) {
        const shown = names.slice(0, 3).join(", ")
        const more = names.length - 3
        confirm.purpose = "chooser-replace"
        if (names.length === 1)
            confirm.open(qsTr("Replace “%1”?").arg(names[0]),
                qsTr("A file with this name is already in this folder. Replacing it overwrites what it holds."),
                qsTr("Replace"), true)
        else
            confirm.open(qsTr("Replace %1 files?").arg(names.length),
                (more > 0 ? qsTr("Already in this folder: %1 and %2 more.").arg(shown).arg(more)
                          : qsTr("Already in this folder: %1.").arg(shown))
                    + " " + qsTr("Replacing them overwrites what they hold."),
                qsTr("Replace"), true)
    }

    function chooserReplaceConfirmed() {
        const asked = win.chooserAsked
        win.chooserAsked = null
        if (!asked) return
        if (asked.location !== dirModel.location) {
            chooserBar.error = qsTr("The folder changed. Check the name and save again.")
            return
        }
        win.chooserAnswer(asked.name)
    }

    /// Write the answer and close. The only path to chooser_accept, and the
    /// flag makes it the only time.
    function chooserAnswer(name) {
        if (win.chooserAnswered) return
        const err = dirModel.chooser_accept(name)
        chooserBar.error = err
        win.qaDump("chooser-accept")
        if (err !== "") return
        win.chooserAnswered = true
        Qt.quit()
    }

    function chooserCancel() {
        win.chooserForgetCheck()
        Qt.quit()
    }

    /// The bottom strip's keys in a dialog. The most useful come first: a
    /// narrow window drops hints from the end.
    readonly property var chooserHints: {
        const m = win.chooserMode
        if (m === "") return []
        const saving = m === "save" || m === "save-many"
        const typing = chooserFooter.nameFocused
        const list = [
            { k: "Enter", d: typing ? qsTr("save") : m === "open" || m === "open-many" ? qsTr("open") : qsTr("open folder") },
            { k: "Ctrl+Enter", d: saving ? qsTr("save") : qsTr("choose") },
            { k: "Esc", d: dirModel.selection_text !== "" && !typing ? qsTr("clear selection") : qsTr("cancel") }
        ]
        if (m === "open-many" || m === "open-folder") list.splice(2, 0, { k: "Ctrl+Space", d: qsTr("select") })
        if (win.chooserMakesFolders) list.push({ k: "Ctrl+N", d: qsTr("new folder") })
        if (!typing) list.push({ k: "Ctrl+H", d: qsTr("hidden files") })
        return list
    }

    /// Return or a double-click on a row of a dialog. Folders open; no file
    /// is ever launched from here, and a row is only a choice where the
    /// dialog is choosing files.
    function chooserActivate(row) {
        if (chooserBar.resultsPending || row < 0 || row >= dirModel.count) return
        const kind = dirModel.chooser_enter(row)
        if (kind === "folder") {
            win.qaDump("activate")
        } else if (kind === "pending") {
            hints.message = qsTr("Still reading that link: press Enter again")
        } else if (win.chooserMode === "open" || win.chooserMode === "open-many") {
            dirModel.focus_row(row)
            win.chooserAccept()
        } else if (win.chooserMode === "save") {
            // The name being checked is the one that gets answered: it does
            // not change underneath the question.
            if (win.chooserBusy) return
            // To replace it the user still presses Save, and is asked.
            const name = dirModel.chooser_file_name(row)
            if (name === "") {
                hints.message = qsTr("This name cannot be typed here")
                return
            }
            chooserFooter.name = name
            chooserFooter.focusName()
        } else {
            hints.message = win.chooserMode === "open-folder"
                ? qsTr("This dialog chooses a folder") : qsTr("This dialog saves into a folder")
        }
    }

    /// Return in the list of a dialog. It means one thing in every preset:
    /// Mac's Enter-to-rename has no place here, and the hint says "open".
    function chooserReturn(event) {
        if (win.chooserMode === "" || (event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter)
                || (event.modifiers & ~Qt.KeypadModifier) !== Qt.NoModifier)
            return false
        win.activateRow(dirModel.cursor)
        return true
    }

    /// Keep each page above the footer. Longer lists end in a next-page entry.
    function chooserFilterPage(names, ticked, room, page) {
        const row = (i) => ({
            label: names[i], hint: i === ticked ? "✓" : "", action: "chooser-filter-" + i })
        if (names.length <= room) return names.map((name, i) => row(i))
        const size = Math.max(1, room - 1)
        const pages = Math.ceil(names.length / size)
        const shown = ((page % pages) + pages) % pages
        const out = []
        for (let i = shown * size; i < Math.min(names.length, (shown + 1) * size); i++) out.push(row(i))
        out.push({ label: qsTr("More file types…"), hint: (shown + 1) + "/" + pages,
                   action: "chooser-types-page-" + (shown + 1) })
        return out
    }

    /// The file type button: the shared menu, with the current type ticked.
    function openChooserFilterMenu(page) {
        if (quickLook.open) quickLook.hide()
        // Above its button: below it there is only the hint strip.
        const p = chooserFooter.filterPoint()
        const room = Math.floor((p.y - Tokens.spaceSm - contextMenu.padY * 2) / contextMenu.rowH)
        const items = win.chooserFilterPage(chooserFooter.filters, chooserFooter.filterIndex,
                                            room, page || 0)
        contextMenu.popup(p.x, p.y - contextMenu.padY * 2 - contextMenu.rowH * items.length, items)
        win.qaDump("chooser-filter-menu")
    }

    /// What a dialog must not offer: a surface it cannot show (tabs, panes,
    /// Settings, panels) or a launch, when the job here is to pick.
    readonly property var chooserRefused: [
        "settings", "trash-view", "empty-trash", "recent", "new-tab", "open-tab", "bm-open-tab", "rp-open-tab",
        "open-other-pane", "split", "unsplit", "toggle-split", "send-copy", "send-move",
        "open-with", "run", "terminal", "open-admin", "cloud-setup", "device-share-here",
        "device-share-folder", "device-send", "device-sharing"
    ]
    function chooserFits(a) {
        if (win.chooserMode === "") return true
        if (a.startsWith("openwith:") || a.startsWith("custom:") || a.startsWith("device-share:")) return false
        return win.chooserRefused.indexOf(a) < 0
    }

    /// A menu's entries that make sense here, without doubled separators.
    function chooserMenu(items) {
        const out = []
        for (const it of items) {
            if (it.separator ? out.length > 0 && !out[out.length - 1].separator : win.chooserFits(it.action))
                out.push(it)
        }
        if (out.length > 0 && out[out.length - 1].separator) out.pop()
        return out
    }

    function activateRow(row) {
        if (win.chooserMode) { win.chooserActivate(row); return }
        // Several files selected: one viewer showing all of them beats five
        // viewers showing one each (DESIGN §6.18). Returns "" when this is
        // not a multi-file situation, so ordinary activation still runs.
        // Until a pending selection lands, how many are selected is unknown.
        if (win.selectionSettling()) return
        if (dirModel.sel_count() > 1) {
            const many = dirModel.activate_selection()
            if (many === "pending") return
            if (many.startsWith("OK:")) {
                hints.message = many.substring(3)
                win.qaDump("activate-many")
                return
            }
            if (many !== "") {
                win.queueOpenFailure(many)
                win.qaDump("activate-refused")
                return
            }
        }
        const r = dirModel.activate(row)
        // A program is never opened by a click; the Run prompt explains it
        // and, if it is not allowed to run yet, offers that too.
        if (r === "program") { win.askRun(row); return }
        if (r.startsWith("blocked:"))
            hints.message = r.substring(8)
        else if (r === "file")
            hints.message = ""
        win.qaDump("activate")
    }

    /// Run an action from the key table. Returns false when the action does
    /// not apply right now, so the key falls through to the usual handling.
    /// Toggle a colour tag ("1"–"7") or remove the colours ("clear") on the
    /// selection, else the cursor row (DESIGN §6.25).
    function applyTag(op) {
        const err = dirModel.set_tags(op)
        if (err !== "") win.alertText = err
        else win.alertText = ""
        // Said as a message, not left in the status: the reload that shows
        // the new dots finishes after this and puts "N items" back.
        hints.message = err === "" ? dirModel.status : ""
        win.qaDump("tags")
    }

    function runKeyAction(a) {
        if (!win.chooserFits(a)) return false
        if (a === "columns-up" || a === "columns-enter") {
            if (win.viewMode !== "columns") return false
            if (a === "columns-up") dirModel.navigate_up()
            else dirModel.columns_enter()
            return true
        }
        if (a.startsWith("tag-")) {
            win.applyTag(a.substring(4))
            return true
        }
        if (a.startsWith("tab-")) {
            const n = parseInt(a.substring(4))
            const mine = win.paneTabs(win.activePane)
            if (n >= 1 && n <= mine.length) activateTab(mine[n - 1])
            else hints.message = qsTr("There is no tab ") + n
            win.qaDump("tab-number")
            return true
        }
        if (a === "invert-selection") {
            dirModel.sel_invert()
            win.qaDump("select")
            return true
        }
        if (a === "deselect-all") { dirModel.sel_clear(); win.qaDump("select"); return true }
        if (a === "keymap") { win.showKeyMap(); return true }
        if (a === "toggle-split") {
            if (win.paneCount > 1) win.closePane(win.activePane)
            else win.splitPane()
            return true
        }
        if (a === "toggle-browse") { win.setBrowse(!win.browse); return true }
        if (a === "toggle-sidebar") { win.toggleSidebar(); return true }
        if (a === "zoom-in" || a === "zoom-out" || a === "zoom-reset") {
            win.zoom(a)
            return true
        }
        if (a === "new-file") { win.askNewFile(); return true }
        if (a === "new-folder") { win.askNewFolder(); return true }
        if (a === "jump") { palette.openJump(); return true }
        if (a === "search") { win.searchEverywhere(); return true }
        if (a === "search-here") { win.openSearch(); return true }
        if (a === "eject") {
            const dev = dirModel.device_here()
            if (dev === "") hints.message = qsTr("This folder is not on a removable drive")
            else {
                const err = dirModel.device_unmount(dev, 0)
                if (err !== "") win.alertText = err
            }
            win.qaDump("eject")
            return true
        }
        if (a === "back") { dirModel.go_back(); return true }
        if (a === "forward") { dirModel.go_forward(); return true }
        if (a === "up") { dirModel.navigate_up(); return true }
        if (a === "open") { win.activateRow(dirModel.cursor); return true }
        if (a === "rename") { win.askRename(); return true }
        if (a === "trash") { win.askTrash(); return true }
        return false
    }

    /// Ctrl+= / Ctrl+- / Ctrl+0, as in the rest of Omarchy. In Grid the
    /// tiles grow and shrink (what a user zooming a photo folder wants);
    /// elsewhere text and rows do. Not saved: a zoom is for now.
    function zoom(a) {
        if (win.viewMode === "grid" && win.shownLook === "grid") {
            const g = win.activePaneItem().currentView()
            if (a === "zoom-in") g.zoomIn()
            else if (a === "zoom-out") g.zoomOut()
            else g.zoomReset()
            hints.message = qsTr("Tile size ") + g.tileSize
        } else {
            const steps = [0.8, 0.9, 1.0, 1.1, 1.25, 1.4, 1.6]
            let i = steps.indexOf(Tokens.zoom)
            if (i < 0) i = 2
            if (a === "zoom-in") i = Math.min(steps.length - 1, i + 1)
            else if (a === "zoom-out") i = Math.max(0, i - 1)
            else i = 2
            Tokens.zoom = steps[i]
            hints.message = qsTr("Zoom ") + Math.round(Tokens.zoom * 100) + "%"
        }
        win.qaDump("zoom")
    }

    function showKeyMap() {
        keyMapPanel.show(dirModel.keymap_json(win.keyPreset), win.keyPreset)
        win.qaDump("keymap")
    }

    /// The permissions card reads the same targets every dialog names
    /// (D46) on a worker, then shows them as checkboxes (DESIGN §6.26).
    function askPermissions() {
        win.alertText = ""
        permissionsDialog.openFor(dirModel)
        win.qaDump("permissions")
    }

    /// The safe prompt before running a program: names the file; Cancel has
    /// the focus, so Enter cancels. A program that arrived without its run
    /// permission (a downloaded AppImage) is offered that permission here,
    /// in the same deliberate step, rather than sent to Permissions….
    property var pendingRunModel: null
    property int pendingRunToken: 0
    function askRun(row) {
        if (win.chooserMode) return
        const model = dirModel
        const target = JSON.parse(model.run_prepare(row))
        if (target.error) {
            win.alertText = target.error
            win.qaDump("run-refused")
            return
        }
        const allow = target.state === "allow"
        win.pendingRunModel = model
        win.pendingRunToken = target.token
        confirm.purpose = allow ? "allow-run" : "run"
        confirm.open(allow ? qsTr("Allow %1 to run?").arg(target.name) : qsTr("Run %1?").arg(target.name),
                     qsTr("Only run programs you trust."),
                     allow ? qsTr("Allow and run") : qsTr("Run"), true)
        win.qaDump("run-confirm-open")
    }

    property int newFileTicket: 0
    property var newFileIntent: null

    function askNewFile() {
        win.newFileIntent = null
        prompt.mode = "newfile"
        prompt.openWith(qsTr("New file"), qsTr("untitled.txt"), qsTr("An empty file, created in this folder."), -1)
        win.qaDump("prompt")
    }

    function finishNewFile(model, ticket, error, cancelled) {
        const intent = win.newFileIntent
        if (!intent || intent.model !== model || intent.ticket !== ticket
                || prompt.mode !== "newfile" || !prompt.claimingFocus) return
        win.newFileIntent = null
        if (cancelled) {
            prompt.close()
        } else if (error === "") {
            hints.message = qsTr("Created ") + intent.name
            prompt.close()
            win.qaDump("prompt-ok")
        } else {
            prompt.showError(error)
            win.qaDump("prompt-error")
        }
    }

    readonly property var templateList: {
        if (!dirModel || win.chooserMode !== "" || win.adminMode || dirModel.finding) return []
        try { return JSON.parse(dirModel.template_items) } catch (e) { return [] }
    }
    property var templateMenuModel: null
    property var templateIntent: null
    onTemplateListChanged: {
        if (contextMenu.open && win.templateMenuModel === dirModel)
            contextMenu.refreshRoot(win.chooserMenu(win.contextItems(-1)))
    }

    function templateChoices() {
        return win.templateList.map(item => ({ label: item.label, action: "template:" + item.token }))
    }

    function openTemplateMenu() {
        const choices = win.templateChoices()
        if (choices.length === 0) return
        const p = win.activePaneItem().cursorAnchor()
        contextMenu.popup(p.x, p.y, choices)
        contextMenu.current = contextMenu.step(-1, 1)
        win.qaDump("template-menu")
    }

    function askTemplate(token) {
        const item = win.templateList.find(entry => entry.token === token)
        if (!item) {
            win.alertText = qsTr("The templates changed. Choose the template again.")
            return
        }
        win.templateIntent = { model: dirModel, destination: dirModel.location_token(), token: token, submitted: false }
        prompt.mode = "template"
        prompt.openWith(qsTr("New from template"), item.label,
                        qsTr("Create a copy of %1 in this folder.").arg(item.label), -1)
        win.qaDump("prompt")
    }

    function templateFinished(model, name, error) {
        const intent = win.templateIntent
        if (intent && intent.model === model && intent.submitted
                && prompt.mode === "template" && prompt.claimingFocus) {
            intent.submitted = false
            if (error === "") prompt.close()
            else prompt.showError(error)
        } else if (error !== "") {
            win.alertText = error
        }
        if (error === "" && model === dirModel) hints.message = qsTr("Created %1").arg(name)
        win.qaDump("template-created")
    }

    /// Middle-click on a folder: open it in a new tab behind this one, as a
    /// browser does (Flea #219). Appended, so no other tab index moves.
    function openRowInBackgroundTab(model, row) {
        if (win.chooserMode) return
        if (!model || !model.is_dir(row)) return
        const target = win.rowTarget(model, row)
        if (target === "") { win.rowGone(); return }
        tabList.append({ startPath: target, label: model.entry_name(row),
                         pane: win.activePane })
        tabViews.push(win.defaultView)
        win.refreshPaneTabCount()
        hints.message = qsTr("Opened in a new tab: ") + model.entry_name(row) + qsTr("  ·  Ctrl+Tab to go there")
        win.qaDump("tab-new-background")
    }

    /// Every command the palette and the right-click menu can run. One
    /// dispatcher, so a menu entry and its palette twin can never drift.
    function runAction(a) {
        if (!win.chooserFits(a)) return
        // More and the command palette are also reachable with the mouse
        // while a search is pending. Never act on the preceding query's
        // selection. Navigation and changing the query remain available.
        if (dirModel && dirModel.find_pending
                && (a.startsWith("custom:") || a.startsWith("openwith:") || a.startsWith("tag-")
                    || ["open", "open-with", "open-tab", "open-other-pane", "quicklook", "run",
                        "copy", "cut", "copy-path", "paste-into", "pin-row", "unpin-row", "device-share-folder",
                        "rename", "bulk", "bulk-pattern", "duplicate", "trash", "permissions", "owner",
                        "compress", "extract", "make-link", "send-copy", "send-move", "device-send",
                        "select-all", "invert-selection", "deselect-all"].includes(a))) {
            win.alertText = qsTr("Search is still running. Wait for the results and try again.")
            return
        }
        if (a === "open") win.activateRow(dirModel.cursor)
        else if (a.startsWith("chooser-types-page-")) {
            win.openChooserFilterMenu(parseInt(a.substring(19)))
        }
        else if (a.startsWith("chooser-filter-")) {
            const i = parseInt(a.substring(15))
            dirModel.chooser_set_filter(i)
            chooserFooter.filterIndex = dirModel.chooser_filter_index()
            win.focusList()
            win.qaDump("chooser-filter")
        }
        else if (a === "quicklook") win.toggleQuickLook()
        else if (a === "settings") win.openSettings()
        else if (a === "empty-trash") win.askEmptyTrash()
        else if (a === "trash-view") {
            win.trashPanelModel = dirModel
            trashPanel.show()
            win.refreshTrashPanel()
            win.qaDump("trash-open")
        }
        else if (a === "recent") { recentPanel.show(dirModel.recent_list()); win.qaDump("recent-open-panel") }
        else if (a === "connect") { win.refreshPlaces(); connectPanel.show(); win.qaDump("connect-open") }
        else if (a === "tag-menu") {
            // The seven colours, in the place the menu was (DESIGN §6.25).
            const names = [qsTr("Red"), qsTr("Orange"), qsTr("Yellow"), qsTr("Green"),
                           qsTr("Blue"), qsTr("Purple"), qsTr("Gray")]
            const have = dirModel.entry_tags(dirModel.cursor).split(",")
            const keys = ["red", "orange", "yellow", "green", "blue", "purple", "gray"]
            const items = names.map((n, i) => ({
                label: (have.indexOf(keys[i]) >= 0 ? "\u2713 " : "") + n,
                hint: "Alt+" + (i + 1), action: "tag-" + (i + 1) }))
            items.push({ separator: true })
            items.push({ label: qsTr("Remove colours"), hint: "Alt+0", action: "tag-clear" })
            const at = contextMenu.lastAt
            contextMenu.popup(at.x, at.y, items)
            win.qaDump("tag-menu")
        }
        else if (a.startsWith("tag-")) win.applyTag(a.substring(4))
        else if (a === "dv-open") {
            const d = win.deviceList.find((x) => x.path === win.deviceMenuPath)
            if (d) win.openDevice(d.path, win.deviceMenuRevision)
        }
        else if (a === "dv-eject") win.ejectDevice(win.deviceMenuPath, win.deviceMenuRevision)
        else if (a === "ph-open" || a === "ph-apps") {
            const phone = win.deviceList.find(d => d.name === win.phoneMenuId)
            win.openPhone(win.phoneMenuId, phone ? phone.stateKey : "", a === "ph-apps", true)
        }
        else if (a === "ph-eject") {
            const err = dirModel.phone_eject(win.phoneMenuId)
            if (err !== "") win.alertText = err
        }
        else if (a === "rp-off" && win.remoteMenuPlace) win.disconnectPlace(win.remoteMenuPlace.kind, win.remoteMenuPlace.name)
        else if (a === "rp-open-tab" && win.remoteMenuPlace) {
            const rp = win.connectedPlaces.find(x => x.name === win.remoteMenuPlace.name)
            if (rp) win.newTab(rp.path)
        }
        else if (a === "pin-row" || a === "unpin-row") {
            const p = dirModel.entry_path(dirModel.cursor)
            const err = a === "pin-row" ? dirModel.bookmark_add(p) : dirModel.bookmark_remove(p)
            if (err !== "") win.alertText = err
            else hints.message = (a === "pin-row" ? qsTr("Pinned: ") : qsTr("Unpinned: ")) + p
            win.refreshBookmarks()
            win.qaDump(a)
        }
        else if (a === "pin-here" || a === "unpin-here") {
            const err = a === "pin-here" ? dirModel.bookmark_add(dirModel.location)
                                         : dirModel.bookmark_remove(dirModel.location)
            if (err !== "") win.alertText = err
            else hints.message = (a === "pin-here" ? qsTr("Pinned: ") : qsTr("Unpinned: ")) + dirModel.location
            win.refreshBookmarks()
            win.qaDump(a)
        }
        else if (a === "bm-open") { dirModel.navigate(win.bookmarkMenuPath); win.focusList() }
        else if (a === "bm-open-tab") win.newTab(win.bookmarkMenuPath)
        else if (a === "bm-remove") {
            const err = dirModel.bookmark_remove(win.bookmarkMenuPath)
            if (err !== "") win.alertText = err
            else hints.message = qsTr("Unpinned: ") + win.bookmarkMenuPath
            win.refreshBookmarks()
            win.qaDump(a)
        }
        else if (a === "open-with") { palette.openWith("open with "); return }
        else if (a === "open-tab" || a === "open-other-pane") {
            const target = win.rowTarget(dirModel, dirModel.cursor)
            if (target === "") win.rowGone()
            else if (a === "open-tab") win.newTab(target)
            else win.openPathInPane(target, win.paneCount > 1 && win.activePane === 1 ? 0 : 1,
                                    dirModel.entry_name(dirModel.cursor))
        }
        else if (a === "copy-path") hints.message = dirModel.copy_path(dirModel.cursor)
        else if (a === "copy-path-folder") hints.message = dirModel.copy_path(-1)
        else if (a === "paste-into") {
            win.transferStarted(dirModel, dirModel.clip_paste_into(dirModel.cursor), "paste")
        }
        else if (a === "sort-menu") win.openSortMenu()
        else if (a === "view-rows") win.setView("rows")
        else if (a === "view-mixed") win.setView("mixed")
        else if (a === "jump") palette.openJump()
        else if (a.startsWith("search:")) { win.searchEverywhere(); if (everywherePanel.open) everywherePanel.item.type(a.substring(7)) }
        else if (a === "filter") win.openFilter()
        else if (a === "close-tab") win.closeTab(win.activeTab)
        else if (a === "split") win.splitPane()
        else if (a === "unsplit") win.closePane(win.activePane)
        else if (a === "send-copy") win.sendToOtherPane(false)
        else if (a === "send-move") win.sendToOtherPane(true)
        else if (a === "view-grid") win.setView("grid")
        else if (a === "view-columns") win.setView("columns")
        else if (a === "toggle-hidden") dirModel.toggle_hidden()
        else if (a === "reload") dirModel.reload_all()
        else if (a === "up") dirModel.navigate_up()
        else if (a === "trash") win.askTrash()
        else if (a === "new-folder") win.askNewFolder()
        else if (a === "rename") win.askRename()
        else if (a === "duplicate") win.doDuplicate()
        else if (a === "copy") hints.message = dirModel.clip_copy(dirModel.cursor)
        else if (a === "cut") hints.message = dirModel.clip_cut(dirModel.cursor)
        else if (a === "paste") win.doPaste()
        else if (a === "terminal") hints.message = dirModel.open_terminal()
        else if (a === "keys") win.showKeyMap()
        else if (a === "run") win.askRun(dirModel.cursor)
        else if (a.startsWith("custom:")) {
            const err = dirModel.run_custom_action(a.substring(7))
            if (err !== "") win.alertText = err
            win.qaDump("custom-action")
        }
        else if (a.startsWith("sortto-")) {
            // The sort menu: a field keeps the current direction.
            dirModel.set_sort_to(a.substring(7), dirModel.sort_ascending)
            win.qaDump("sort")
        }
        else if (a === "sortdir-asc" || a === "sortdir-desc") {
            dirModel.set_sort_to(dirModel.sort_field, a === "sortdir-asc")
            win.qaDump("sort")
        }
        else if (a.startsWith("sort-")) { dirModel.set_sort(a.substring(5)); win.qaDump("sort") }
        else if (a === "make-link") {
            const err = dirModel.make_link()
            if (err !== "") win.alertText = err
            win.qaDump("make-link")
        }
        else if (a === "permissions") win.askPermissions()
        else if (a === "new-file") win.askNewFile()
        else if (a === "template-menu") win.openTemplateMenu()
        else if (a.startsWith("template:")) win.askTemplate(a.substring(9))
        else if (a === "select-all") { dirModel.sel_all(); win.qaDump("select") }
        else if (a === "undo") win.doUndo()
        else if (a === "new-tab") win.newTab("")
        else if (a === "palette") { palette.open(); return }
        else if (a === "grep") { win.openSearch(true); return }
        else if (a === "invert-selection") { dirModel.sel_invert(); win.qaDump("select") }
        else if (a === "deselect-all") { dirModel.sel_clear(); win.qaDump("select") }
        else if (a === "owner") win.askOwner()
        else if (a === "paste-image") win.pasteImage()
        else if (a === "open-admin") {
            const e = dirModel.open_as_admin()
            if (e !== "") win.alertText = e
            else hints.message = qsTr("Asked for administrator rights")
            win.qaDump("open-admin")
        }
        else if (a === "drop-copy" || a === "drop-move") {
            const m = win.dropMenuModel
            if (m) win.transferStarted(m, m.drop_on_row(win.dropMenuRow, a === "drop-move"), "drop")
        }
        else if (a === "drop-link") {
            const m = win.dropMenuModel
            if (m) {
                win.alertText = ""
                hints.message = ""
                const e = m.drop_link_on_row(win.dropMenuRow)
                if (e !== "") win.alertText = e
            }
            win.qaDump("drop-link")
        }
        else if (a === "noop") { /* nothing to do */ }
        else if (a.startsWith("openwith:")) {
            const msg = dirModel.open_with_id(dirModel.cursor, a.substring(9))
            if (msg !== "") win.alertText = msg
            win.qaDump("open-with")
        }
        else if (a === "bulk") {
            win.askBulkRename()
        }
        else if (a === "bulk-pattern") {
            win.askBulkPattern()
        }
        else if (a === "search" || a === "search-here") {
            if (a === "search") win.searchEverywhere()
            else win.openSearch()
            return // Keep the keyboard in the search field.
        }
        else if (a === "close-search") win.closeSearch(false)
        else if (a === "retry-search") {
            if (filterBar.searchActive) win.closeSearch(true)
            else dirModel.find_retry()
        }
        else if (a === "clear-filter") win.clearFilter()
        else if (a === "compress") {
            const cerr = dirModel.compress_selection(dirModel.cursor)
            if (cerr !== "") win.alertText = cerr
            win.qaDump("compress")
        }
        else if (a === "extract") {
            // Only offer to extract something that looks like an archive:
            // "Extract here" on a text file would be a button that can
            // only fail.
            if (!dirModel.row_is_archive(dirModel.cursor)) {
                win.alertText = qsTr("That is not an archive Gust can open.")
                win.qaDump("extract-refused")
            } else {
                const xerr = dirModel.extract_row(dirModel.cursor)
                if (xerr !== "") win.alertText = xerr
                win.qaDump("extract")
            }
        }
        else if (a === "share-add") {
            win.askShareAddress()
        }
        else if (a === "device-sharing" || a.startsWith("device-share:")) {
            connectPanel.hide()
            // The whole sheet offers Send only for files someone explicitly
            // selected; the cursor alone is not a choice to send anything.
            const selection = !dirModel.find_pending && dirModel.sel_count() > 0 ? dirModel.prepare_device_send(-1) : ""
            deviceSharing.show(dirModel, selection, "", a.startsWith("device-share:") ? a.substring(13) : "", "")
        }
        else if (a === "device-send") {
            const selection = dirModel.prepare_device_send(dirModel.cursor)
            deviceSharing.show(dirModel, selection, "", "", "send")
        }
        else if (a === "device-share-here" || a === "device-share-folder") {
            const folder = JSON.parse(dirModel.device_folder(a === "device-share-here" ? -1 : dirModel.cursor))
            deviceSharing.show(dirModel, "", folder, "", "folder")
        }
        else if (a.startsWith("device-mount:")) {
            win.openDevice(a.substring(13), 0)
        }
        else if (a.startsWith("device-eject:")) {
            win.ejectDevice(a.substring(13))
        }
        else if (a.startsWith("grep:")) {
            dirModel.grep_start(a.substring(5))
            win.qaDump("grep")
        }
        else if (a.startsWith("cloud-on:")) {
            win.connectPlace("cloud", a.substring(9), "", "")
        }
        else if (a.startsWith("cloud-off:")) {
            const cname2 = a.substring(10)
            if (win.refuseBusyDisconnect("cloud", cname2)) return
            // Never force on the first try: unfinished uploads must be
            // reported, not silently discarded (DESIGN §6.8).
            // The answer ("ASK:" or a failure) arrives in placeDone.
            const cerr2 = dirModel.cloud_disconnect(cname2, false)
            if (cerr2 !== "") win.alertText = cerr2
        }
        else if (a === "cloud-setup") {
            if (connectPanel.busy) { connectPanel.showFeedback("", "", false); return }
            if (!win.requireSupport("cloud")) return
            connectPanel.supportKey = "cloud"
            if (!win.beginPlaceFeedback("cloud-setup", "", qsTr("Opening a terminal…"))) return
            win.connectionOwner.cloud_setup()
            win.qaDump("cloud-setup")
        }
        else if (a.startsWith("remote-on:")) {
            win.connectPlace("ssh", a.substring(10), "", "")
        }
        else if (a.startsWith("remote-off:")) {
            const alias2 = a.substring(11)
            if (win.refuseBusyDisconnect("ssh", alias2)) return
            const err2 = dirModel.remote_disconnect(alias2)
            if (err2 !== "") win.alertText = err2
        }
        else if (a.startsWith("find:")) {
            dirModel.find_start(a.substring(5))
            win.qaDump("find-start")
        }
        else if (a.startsWith("filter:")) {
            if (filterBar.searchActive) win.closeSearch(true)
            dirModel.set_filter_text(a.substring(7))
        }
        else hints.message = a + " is not wired up yet"
        win.qaDump("action")
        win.focusList()
    }

    /// What a right-click offers. `row` -1 is the folder itself.
    function contextItems(row) {
        const sep = { separator: true }
        const canPaste = dirModel.can_paste()
        if (row < 0) {
            const templates = win.templateChoices()
            return [
                { label: qsTr("New folder"), hint: "Ctrl+N", action: "new-folder" },
                { label: qsTr("New file"), hint: "Ctrl+Shift+N", action: "new-file" },
                ...(templates.length ? [{ label: qsTr("New from template"), action: "template-menu",
                                          children: templates }] : []),
                { label: qsTr("Paste"), hint: "Ctrl+V", action: "paste", enabled: canPaste },
                sep,
                { label: qsTr("Open terminal here"), hint: "", action: "terminal" },
                { label: qsTr("Open as administrator"), hint: "", action: "open-admin" },
                { label: qsTr("Copy folder path"), hint: "", action: "copy-path-folder" },
                { label: qsTr("Let devices open this folder…"), hint: "", action: "device-share-here" },
                win.bookmarkList.some(b => b.path === dirModel.location)
                    ? { label: qsTr("Unpin this folder"), hint: "", action: "unpin-here" }
                    : { label: qsTr("Pin this folder"), hint: "Ctrl+B", action: "pin-here" },
                sep,
                { label: dirModel.show_hidden ? qsTr("Hide hidden files") : qsTr("Show hidden files"),
                  hint: "Ctrl+H", action: "toggle-hidden" },
                { label: qsTr("Sort"), action: "sort-menu", children: win.sortMenuItems() },
                { label: qsTr("Reload"), hint: "Ctrl+R", action: "reload" }
            ]
        }
        const many = dirModel.sel_count() > 1
        const n = dirModel.sel_count()
        const dir = dirModel.is_dir(row)
        const list = []
        // What is used every day; the rest is one step further, under More.
        list.push({ label: many ? qsTr("Open %1 items").arg(n) : qsTr("Open"), hint: "Enter", action: "open" })
        if (!many && dir) list.push({ label: qsTr("Open in new tab"), hint: "", action: "open-tab" })
        if (!many && !dir) list.push({ label: qsTr("Open with…"), hint: win.keyPreset === "vim" ? "o" : "", action: "open-with", icon: "app" })
        // Programs start only from here or the palette, after a prompt.
        if (!many && !dir && dirModel.program_state(row) !== "")
            list.push({ label: qsTr("Run…"), hint: "", action: "run" })
        if (!many && dir)
            list.push(win.pinnedPaths.indexOf(dirModel.entry_path(row)) >= 0
                ? { label: qsTr("Unpin"), hint: "Ctrl+B", action: "unpin-row" }
                : { label: qsTr("Pin to sidebar"), hint: "Ctrl+B", action: "pin-row" })
        list.push({ label: qsTr("Quick Look"), hint: "Space", action: "quicklook" })
        list.push(sep)
        list.push({ label: qsTr("Copy"), hint: "Ctrl+C", action: "copy" })
        list.push({ label: qsTr("Cut"), hint: "Ctrl+X", action: "cut" })
        // On a folder, Paste goes INTO that folder — the one that was
        // clicked — never silently into the folder around it.
        if (!many && dir) list.push({ label: qsTr("Paste into folder"), hint: "", action: "paste-into", enabled: canPaste })
        else list.push({ label: qsTr("Paste"), hint: "Ctrl+V", action: "paste", enabled: canPaste })
        if (many) list.push({ label: qsTr("Rename %1 items…").arg(n), hint: "", action: "bulk" })
        else list.push({ label: qsTr("Rename…"), hint: "F2", action: "rename" })
        list.push({ label: qsTr("Color tags"), hint: "Alt+1–7", action: "tags", tags: dirModel.entry_tags(row) })
        list.push({ label: qsTr("Move to Trash…"), hint: "Delete", action: "trash", danger: true })
        // The user's own actions (~/.config/gust/actions/*.toml) that fit
        // this selection.
        let custom = []
        try { custom = JSON.parse(dirModel.custom_actions_json()).actions } catch (e) { custom = [] }
        if (custom.length > 0) {
            list.push(sep)
            for (const c of custom) list.push({ label: c.name, hint: "", action: "custom:" + c.id })
        }
        list.push(sep)
        const more = []
        if (!many && dir) more.push({ label: win.paneCount > 1 ? qsTr("Open in other pane") : qsTr("Open in new pane"),
                                      hint: "", action: "open-other-pane" })
        more.push({ label: qsTr("Duplicate"), hint: "Ctrl+D", action: "duplicate" })
        more.push({ label: many ? qsTr("Copy paths") : qsTr("Copy path"), hint: "Ctrl+Shift+C", action: "copy-path" })
        if (!many) more.push({ label: qsTr("Make link"), hint: "", action: "make-link" })
        more.push({ label: qsTr("Compress"), hint: "", action: "compress" })
        if (!many && dir) more.push({ label: qsTr("Let devices open this folder…"), hint: "", action: "device-share-folder" })
        if (many || !dir) more.push({ label: qsTr("Send a copy to a device…"), hint: "", action: "device-send" })
        more.push(sep)
        if (!many) more.push({ label: qsTr("Properties"), hint: "Alt+Enter", action: "quicklook", icon: "info" })
        more.push({ label: qsTr("Permissions…"), hint: "", action: "permissions" })
        more.push({ label: qsTr("Owner…"), hint: "", action: "owner" })
        if (!many && dirModel.row_is_archive(row)) list.push({ label: qsTr("Extract here"), hint: "", action: "extract" })
        list.push({ label: qsTr("More"), action: "more-menu", children: more })
        return list
    }

    function openContextMenu(row, x, y, fromKeyboard) {
        if (!dirModel) return
        if (row >= 0 && dirModel.find_pending) return
        win.alertText = ""
        // A row's menu counts and names the selection ("Open 3 items"). The
        // right-click that opens it usually selects that row first; while
        // that selection is being applied, the menu waits for it (once)
        // rather than describing the previous selection (DESIGN §2.2.1).
        // A newer menu gesture replaces one still waiting.
        if (row >= 0 && dirModel.selection_pending) {
            const token = dirModel.entry_token(row)
            if (token === "") {
                win.menuIntent = null
                win.selectionSettling()
            } else {
                win.menuIntent = { model: dirModel, row: row, token: token,
                                   x: x, y: y, fromKeyboard: !!fromKeyboard }
                win.qaDump("context-menu-waiting")
            }
        } else {
            win.popupContextMenu(row, x, y, fromKeyboard)
            win.menuIntent = null
        }
        // Only now, with the menu (or its waiting intent) holding the rows,
        // may Quick Look go: rows never move between the click and the menu.
        if (quickLook.open) quickLook.hide()
    }
    function popupContextMenu(row, x, y, fromKeyboard) {
        if (row >= 0) win.quiet = false
        win.templateMenuModel = row < 0 ? dirModel : null
        if (row < 0) dirModel.refresh_templates()
        contextMenu.popup(x, y, win.chooserMenu(win.contextItems(row)))
        if (fromKeyboard) contextMenu.current = contextMenu.step(-1, 1)
        win.qaDump("context-menu")
    }

    /// The one row menu waiting for its selection: the model, the exact
    /// displayed entry (raw token at that row) and where it was asked for.
    /// Rows cannot move meanwhile (it holds live updates); it is dropped if
    /// the tab or folder changes, a newer click or band in a list
    /// (selectionTouched) or another menu or dialog comes up, or the
    /// selection that lands no longer holds that entry. Keyboard selection
    /// keys do not drop it; the menu then describes the selection that
    /// landed. It only ever opens a menu: nothing in it is run.
    property var menuIntent: null
    Connections {
        target: win.menuIntent ? win.menuIntent.model : null
        function onSelection_pendingChanged() { win.menuIntentSettled() }
        function onLocationChanged() { win.menuIntent = null }
    }
    readonly property bool menuBlocked: contextMenu.open || contextMenu.dispatching
            || palette.visible || prompt.visible || prompt.claimingFocus
            || confirm.visible || connectionRecovery.visible || conflictDialog.visible
            || renameCard.open || quickLook.open || settingsPanel.open
            || trashPanel.open || recentPanel.open || connectPanel.open || deviceSharing.open || everywherePanel.open
            || permissionsDialog.open || keyMapPanel.open || !!win.bulkConfirmPending
    onMenuBlockedChanged: { if (win.menuBlocked) win.menuIntent = null }
    function menuIntentSettled() {
        const it = win.menuIntent
        if (!it || it.model.selection_pending) return
        const ok = it.model === win.dirModel
                && it.model.entry_token(it.row) === it.token
                && it.model.sel_contains(it.row)
                && !win.menuBlocked
        // Open before letting go, so the live hold never lapses in between.
        if (ok) win.popupContextMenu(it.row, it.x, it.y, it.fromKeyboard)
        win.menuIntent = null
        if (!ok) win.qaDump("context-menu-dropped")
    }

    function sortMenuItems() {
        const f = dirModel.sort_field
        const asc = dirModel.sort_ascending
        const mark = (on) => on ? "✓" : ""
        return [
            { label: qsTr("Name"), hint: mark(f === "name"), action: "sortto-name" },
            { label: qsTr("Kind"), hint: mark(f === "kind"), action: "sortto-kind" },
            { label: qsTr("Size"), hint: mark(f === "size"), action: "sortto-size" },
            { label: qsTr("Date modified"), hint: mark(f === "modified"), action: "sortto-modified" },
            { separator: true },
            { label: qsTr("Ascending"), hint: mark(asc), action: "sortdir-asc" },
            { label: qsTr("Descending"), hint: mark(!asc), action: "sortdir-desc" }
        ]
    }

    /// How the folder is laid out, and in what order.
    function openViewMenu(sortOnly = false) {
        if (!dirModel) return
        if (quickLook.open) quickLook.hide()
        const p = viewButton.mapToItem(null, 0, viewButton.height + Tokens.px(3))
        const mark = (look) => win.shownLook === look ? "✓" : ""
        const icons = { name: "text", kind: "documents", size: "data", modified: "calendar" }
        const sort = win.sortMenuItems().map(i => i.separator ? i
            : Object.assign({ icon: icons[i.action.split("-")[1]] || (i.action === "sortdir-asc" ? "up" : "down-arrow") }, i))
        contextMenu.popup(p.x, p.y, sortOnly ? sort : [
            { label: qsTr("Grid"), hint: mark("grid"), action: "view-grid", icon: "grid" },
            { label: qsTr("Folders, then a list"), hint: mark("mixed"), action: "view-mixed", icon: "folder" },
            { label: qsTr("List"), hint: mark("rows"), action: "view-rows", icon: "rows" },
            { separator: true },
            ...sort
        ])
        win.qaDump(sortOnly ? "sort-menu" : "view-menu")
    }
    function openSortMenu() { win.openViewMenu(true) }

    /// Undo the last change (Ctrl+Z and the More menu).
    function doUndo() {
        const label = dirModel.undo_label()
        const err = dirModel.undo_last()
        if (err === "" && dirModel.trash_busy) return
        win.finishUndo(label, err)
    }

    function finishUndo(label, err) {
        if (err === "") {
            win.alertText = ""
            hints.message = label === "Undo: remove the link" ? qsTr("Removed the link")
                         : label === "Undo: remove the links" ? qsTr("Removed the links")
                         : label === "Undo: put owners back" ? qsTr("Owners put back")
                         : label === "Undo: remove the pasted image" ? qsTr("Removed the pasted image")
                         : label === "Undo: put permissions back" ? qsTr("Permissions put back")
                         : label === "Undo: restore the original name" ? qsTr("Restored the original name")
                         : /^Undo: put \d+ names? back$/.test(label) ? qsTr("Names put back")
                         : label === "Undo: put the tags back" ? qsTr("Tags put back")
                         : label.startsWith("Undo: remove") ? "Copies removed"
                         : label.startsWith("Undo: move") ? "Moved back"
                         : "Restored from Trash"
        } else {
            win.alertText = "Cannot undo: " + err
        }
        win.qaDump("undo")
    }

    /// The toolbar's More menu, under its button: what the window can do
    /// that has no button of its own, each with its key.
    function openMoreMenu() {
        if (!dirModel) return
        if (quickLook.open) quickLook.hide()
        win.alertText = ""
        const sep = { separator: true }
        const p = moreButton.mapToItem(null, 0, moreButton.height + Tokens.px(3))
        contextMenu.popup(p.x, p.y, win.chooserMenu([
            { label: qsTr("New tab"), hint: "Ctrl+T", action: "new-tab" },
            ...(win.activePaneTabCount > 1 ? [{ label: qsTr("Close tab"), hint: "Ctrl+W", action: "close-tab" }] : []),
            win.paneCount > 1
                ? { label: qsTr("Close second pane"), hint: "F3", action: "unsplit" }
                : { label: qsTr("Two panes"), hint: "F3", action: "split" },
            { label: qsTr("New folder"), hint: "Ctrl+N", action: "new-folder" },
            { label: qsTr("New file"), hint: "Ctrl+Shift+N", action: "new-file" },
            { label: qsTr("Connect a device"), action: "connect" },
            sep,
            { label: qsTr("Paste"), hint: "Ctrl+V", action: "paste", enabled: dirModel.can_paste() },
            { label: qsTr("Select all"), hint: "Ctrl+A", action: "select-all",
              enabled: dirModel.count > 0 && !dirModel.find_pending },
            { label: qsTr("Undo"), hint: "Ctrl+Z", action: "undo" },
            sep,
            ...(filterButton.visible ? [] : [{ label: qsTr("Filter this folder"), hint: "/", action: "filter", icon: "filter" }]),
            { label: qsTr("Search this folder"), hint: "Ctrl+Shift+F", action: "search-here" },
            { label: qsTr("Search inside files…"), hint: "", action: "grep" },
            { label: dirModel.show_hidden ? qsTr("Hide hidden files") : qsTr("Show hidden files"),
              hint: "Ctrl+H", action: "toggle-hidden" },
            { label: qsTr("Reload"), hint: "Ctrl+R", action: "reload" },
            sep,
            { label: qsTr("Go to path"), hint: "Ctrl+L", action: "jump" },
            { label: qsTr("Command palette"), hint: ":", action: "palette" },
            { label: qsTr("Keyboard shortcuts"), hint: "F1", action: "keys" },
            { label: win.prefsStatus === "unsaved" ? qsTr("Settings — not saved")
                   : win.prefsStatus === "problem" ? qsTr("Settings — problem") : qsTr("Settings"),
              hint: "Ctrl+,", action: "settings" }
        ]))
        win.qaDump("more-menu")
    }

    /// Menu key / Shift+F10: the same menu, anchored under the cursor row.
    function openContextMenuFromKeyboard() {
        const row = dirModel.count > 0 && !win.quiet ? dirModel.cursor : -1
        if (row >= 0 && !dirModel.sel_contains(row) && dirModel.sel_count() > 0)
            dirModel.sel_only(row)
        const p = row >= 0 ? win.activePaneItem().cursorAnchor() : Qt.point(win.width / 3, win.height / 3)
        win.openContextMenu(row, p.x, p.y, true)
    }

    property var deleteModel: null
    property var trashPanelModel: null

    // --- operations --------------------------------------------------
    function askRename() {
        if (win.selectionSettling()) return
        // Several selected: rename them all at once in the card.
        if (dirModel.sel_count() > 1) { win.askBulkRename(); return }
        const row = dirModel.cursor
        const name = dirModel.entry_name(row)
        if (name === "") { hints.message = "Nothing selected"; return }
        prompt.mode = "rename"
        prompt.openWith(qsTr("Rename"), name,
                        qsTr("Enter rename · Esc cancel"), row)
        win.qaDump("prompt")
    }

    function askNewFolder() {
        prompt.mode = "newfolder"
        prompt.openWith(qsTr("New folder"), "", qsTr("Create in %1").arg(dirModel.tabLabel), -1)
        win.qaDump("prompt")
    }

    function doPaste() {
        const r = dirModel.clip_paste()
        // No files to paste: an image on the clipboard becomes a file.
        if (r === "nothing to paste") { win.pasteImage(); return }
        win.transferStarted(dirModel, r, "paste")
    }
    function pasteFinished(model, message, allowImage) {
        if (message === "nothing to paste" && allowImage) { win.pasteImage(model); return }
        win.transferStarted(model, message, "paste")
    }
    function pasteImage(model) {
        const e = (model || dirModel).paste_image()
        if (e !== "") { win.alertText = e; return }
        hints.message = qsTr("Pasting the image…")
        win.qaDump("paste-image-started")
    }

    function askOwner() {
        if (win.selectionSettling()) return
        const n = dirModel.sel_count()
        prompt.mode = "owner"
        prompt.openWith(n > 1 ? qsTr("Owner for ") + n + qsTr(" items") : qsTr("Owner"), "",
                        qsTr("Now: ") + dirModel.owner_text() + qsTr("  ·  user, :group or user:group"), -1)
        win.qaDump("prompt")
    }

    /// Where a right-button drag was released, and in which pane's model.
    /// That model holds the drag (its payload, and rows held still) until
    /// the menu is over: the chosen action consumes the payload first, then
    /// releaseDropDrag() lets it go, whether Copy, Move, Link, Cancel, Esc
    /// or a click elsewhere ended it.
    property var dropMenuModel: null
    property int dropMenuRow: -1
    function releaseDropDrag() {
        const m = win.dropMenuModel
        win.dropMenuModel = null
        win.dropMenuRow = -1
        if (m) m.drag_end()
    }
    function openDropMenu(model, row, x, y) {
        win.releaseDropDrag()
        win.dropMenuModel = model
        win.dropMenuRow = row
        contextMenu.popup(x, y, [
            { label: qsTr("Copy here"), hint: "", action: "drop-copy" },
            { label: qsTr("Move here"), hint: "", action: "drop-move" },
            { label: qsTr("Link here"), hint: "", action: "drop-link" },
            { separator: true },
            { label: qsTr("Cancel"), hint: "Esc", action: "noop" }
        ])
        hints.message = qsTr("Choose Copy, Move or Link · Esc cancels")
        win.qaDump("drop-menu")
    }

    // --- tabs at start ------------------------------------------------------
    // The tab list changed since its last admitted (or deliberately skipped)
    // save. Kept through loading, an expired debounce and a refusal: only an
    // accepted save clears it, so the close can still capture or report it.
    property bool sessionDirty: false
    // Why the last session save was not admitted ("" when it was).
    property string sessionSaveError: ""
    function sessionChanged() {
        win.sessionDirty = true
        sessionSaveTimer.restart()
    }
    Timer {
        id: sessionSaveTimer
        interval: 600
        onTriggered: win.saveSession()
    }
    onTabCountChanged: win.sessionChanged()
    /// Admit the current tabs. "" when admitted or intentionally not kept
    /// (admin, chooser, restore off, an untouched window before loading);
    /// otherwise the refusal, and the tabs stay dirty to be retried.
    function saveSession() {
        if (win.adminMode || win.chooserMode) { win.sessionDirty = false; return "" }
        if (!win.prefsStarted) {
            // Last time's tabs have not been offered back yet. An untouched
            // window has nothing of the user's to keep, and its placeholder
            // tab must not replace them; anything else waits for startWithPrefs.
            if (win.prefsLaunchUntouched()) { win.sessionDirty = false; win.sessionSaveError = ""; return "" }
            win.sessionSaveError = qsTr("preferences are still loading")
            return win.sessionSaveError
        }
        const lines = []
        for (let i = 0; i < tabList.count; i++) {
            const m = tabs.objectAt(i)
            const sp = tabList.get(i).startPath
            let tok = ""
            if (m && (m.everActivated || sp === "")) tok = m.location_token()
            else if (sp.startsWith("token:")) tok = sp.substring(6)
            else tok = dirModel.token_for(sp)
            lines.push(tok + " " + win.tabLook(i))
        }
        // "" is admitted (or deliberately not kept); otherwise the refusal.
        const err = dirModel.session_save(lines.join("\n"), win.activeTab)
        if (err === "") win.sessionDirty = false
        win.sessionSaveError = err
        return err
    }
    /// Reopen last time's tabs (Settings → Tabs at start). Only the active
    /// one lists its folder now; the others when they are first shown.
    function restoreSession() {
        const raw = dirModel.session_json()
        if (raw === "") return false
        let s
        try { s = JSON.parse(raw) } catch (e) { return false }
        if (!s.tabs || s.tabs.length === 0) return false
        dirModel.start_at_token(s.tabs[0].token)
        win.tabViews[0] = s.tabs[0].view
        for (let i = 1; i < s.tabs.length; i++) {
            tabList.append({ startPath: "token:" + s.tabs[i].token, label: s.tabs[i].name, pane: 0 })
            win.tabViews.push(s.tabs[i].view)
        }
        win.refreshPaneTabCount()
        if (s.active > 0 && s.active < tabList.count) Qt.callLater(() => win.activateTab(s.active))
        else { win.refreshPanes(); win.viewMode = win.paneViewMode(0) }
        hints.message = qsTr("Reopened ") + s.tabs.length + qsTr(" tabs from last time")
        return true
    }

    /// Every copy/move funnel returns "" (started), "?conflict" (names are
    /// taken: ask first) or a refusal. One handler, so paste, drop and
    /// send-to-pane cannot answer the same situation three different ways.
    function transferStarted(model, err, tag) {
        // A new mouse action must not keep displaying an older refusal.
        // Keyboard actions already clear it, but a drop need not send a key.
        win.alertText = ""
        if (err === "?clipboard") {
            hints.message = qsTr("Reading the clipboard…")
            win.qaDump("clipboard-reading")
            return
        }
        if (err === "?conflict") {
            win.queueConflict(model)
            return
        }
        if (err !== "") { win.alertText = err; win.qaDump(tag + "-refused"); return }
        hints.message = qsTr("Started")
        jobTimer.start()
        win.qaDump(tag + "-started")
    }

    /// The model whose transfer is waiting on the conflict dialog.
    property var conflictModel: null
    property var conflictQueue: []

    function conflictOwnerLive(model) {
        if (!model) return false
        for (let i = 0; i < tabList.count; i++) {
            if (tabs.objectAt(i) === model) return true
        }
        return false
    }

    function queueConflict(model) {
        if (!win.conflictOwnerLive(model) || win.conflictModel === model
            || win.conflictQueue.indexOf(model) >= 0) return
        win.conflictQueue = win.conflictQueue.concat([model])
        win.drainConflicts()
    }

    function drainConflicts() {
        // cancelled() precedes close(): never present a queued owner while
        // the previous dialog is still visible or owns its answer route.
        if (win.conflictModel || conflictDialog.visible || confirm.visible) return
        while (win.conflictQueue.length > 0) {
            const m = win.conflictQueue[0]
            const raw = win.conflictOwnerLive(m) ? m.conflict_json() : ""
            if (raw === "?conflict") return
            win.conflictQueue = win.conflictQueue.slice(1)
            if (raw === "") continue
            win.conflictModel = m
            win.showNextConflict()
            return
        }
    }

    function forgetConflictOwner(model) {
        win.conflictQueue = win.conflictQueue.filter(m => m !== model)
        if (win.conflictModel === model) {
            win.conflictModel = null
            conflictDialog.close()
        }
    }

    function showNextConflict() {
        const raw = win.conflictOwnerLive(win.conflictModel) ? win.conflictModel.conflict_json() : ""
        if (raw === "") { win.conflictModel = null; conflictDialog.close(); return }
        if (raw === "?conflict") { conflictDialog.waiting = true; return }
        conflictDialog.show(JSON.parse(raw))
        win.qaDump("conflict")
    }

    function doDuplicate() {
        const err = dirModel.duplicate_row(dirModel.cursor)
        if (err !== "") { win.alertText = err; win.qaDump("dup-refused"); return }
        hints.message = qsTr("Duplicating…")
        jobTimer.start()
        win.qaDump("dup-started")
    }

    // The confirmation's body before the total arrives.
    property string deleteBody: ""
    Connections {
        target: dirModel
        function onDelete_totalChanged() {
            if (!confirm.visible || confirm.purpose !== "trash" || win.deleteModel !== dirModel
                    || dirModel.delete_total === "") return
            if (win.deleteBody === "") win.deleteBody = confirm.body.split("\n\n")[0]
            confirm.body = win.deleteBody + "\n\n" + dirModel.delete_total
            // Dump after the dialog has laid out the new text, so the
            // button positions in the state match the screen.
            Qt.callLater(() => win.qaDump("delete-total"))
        }
    }

    function askTrash() {
        if (win.deleteModel || confirm.visible || dirModel.count === 0 || win.selectionSettling()) return
        win.deleteModel = dirModel
        const error = dirModel.request_delete_plan()
        if (error !== "") {
            win.cancelDeletePlan()
            win.alertText = error
            win.qaDump("delete-refused")
        }
    }

    function cancelDeletePlan() {
        if (win.deleteModel) win.deleteModel.cancel_delete_plan()
        win.deleteModel = null
    }

    function showDeletePlan(raw) {
        const plan = JSON.parse(raw)
        if (win.deleteModel !== dirModel || confirm.visible) {
            win.cancelDeletePlan()
            return
        }
        if (plan.route === "refused") {
            win.cancelDeletePlan()
            win.alertText = plan.reason
            win.qaDump("delete-refused")
            return
        }
        const hard = plan.route === "permanent"
        const subject = plan.count > 1 ? qsTr("%1 selected items").arg(plan.count) : "\"" + plan.target + "\""
        win.deleteBody = ""
        dirModel.request_delete_total()
        confirm.purpose = "trash"
        confirm.open(hard ? "Delete permanently?" : "Move to Trash?",
            (hard ? subject + " — no Trash here. This CANNOT be undone." : subject)
                + "\n\n" + qsTr("Counting…"), plan.label, hard)
    }

    function finishDelete(model, permanent, error) {
        if (error !== "") win.alertText = error
        else if (!permanent) hints.message = model.undo_label() + "  (Ctrl+Z)"
        win.qaDump(permanent ? "delete-permanent" : "trashed")
    }

    property var emptyTrashModel: null
    property string emptyTrashState: ""
    property string emptyTrashProgress: ""
    function askEmptyTrash() {
        if (win.emptyTrashModel || confirm.visible || win.chooserMode) return
        if (!trashPanel.open) win.runAction("trash-view")
        const owner = win.trashPanelModel
        win.emptyTrashModel = owner
        win.emptyTrashState = "preparing"
        win.emptyTrashProgress = qsTr("Checking Trash…")
        trashPanel.error = ""
        const error = owner.request_empty_trash()
        if (error !== "") win.finishEmptyTrash(owner, "", error)
    }
    function showEmptyTrashPlan(owner, raw) {
        if (win.emptyTrashModel !== owner || win.emptyTrashState !== "preparing"
                || confirm.visible || win.trashPanelModel !== owner) {
            owner.cancel_empty_trash()
            return
        }
        const scope = JSON.parse(raw)
        win.emptyTrashState = "confirming"
        win.emptyTrashProgress = ""
        confirm.purpose = "empty-trash"
        const count = scope.items === 1 ? qsTr("1 item") : qsTr("%1 items").arg(scope.items)
        let body = qsTr("Permanently delete %1 from Trash? This cannot be undone.").arg(count)
        if (scope.uncheckedItems > 0) {
            body += "\n\n" + (scope.uncheckedItems === 1 ? qsTr("1 item could not be checked and will be kept.")
                : qsTr("%1 items could not be checked and will be kept.").arg(scope.uncheckedItems))
        }
        confirm.open(qsTr("Empty Trash permanently?"), body, qsTr("Empty Trash"), true)
    }
    function cancelEmptyTrash() {
        if (!win.emptyTrashModel) return
        win.emptyTrashState = "stopping"
        win.emptyTrashProgress = qsTr("Stopping Empty Trash…")
        win.emptyTrashModel.cancel_empty_trash()
    }
    function finishEmptyTrash(owner, message, error) {
        if (win.emptyTrashModel !== owner) return
        win.emptyTrashModel = null
        win.emptyTrashState = ""
        win.emptyTrashProgress = ""
        if (win.trashPanelModel === owner) {
            win.refreshTrashPanel()
            trashPanel.operationResult = error || message
        } else if (error) win.alertText = error
        else if (message) hints.message = message
        win.qaDump("empty-trash-finished")
    }

    function refreshTrashPanel() {
        trashPanel.loading = true
        const error = win.trashPanelModel.request_trash_list()
        if (error !== "") trashPanel.applyList("[]", error)
    }

    // --- layout ------------------------------------------------------------
    // The mouse's side buttons are Back and Forward everywhere in the
    // window. A handler, not a MouseArea: it takes only those two buttons
    // and never competes with a click, drag or menu.
    TapHandler {
        acceptedButtons: Qt.BackButton | Qt.ForwardButton
        gesturePolicy: TapHandler.WithinBounds
        onTapped: (point, button) => {
            if (button === Qt.BackButton) dirModel.go_back()
            else dirModel.go_forward()
        }
    }

    Column {
        id: windowLayout
        anchors.fill: parent

        // Share a low window between the top bar (two rows), the files (one)
        // and whatever else is open.
        readonly property real rowCount: 4 + (win.activePaneTabCount > 1 ? 1.2 : 0)
            + (win.adminMode ? 1 : 0) + (filterBar.shown ? 1.2 : 0) + (selectionBar.visible ? 1.4 : 0)
        readonly property int controlHeight: Math.min(Tokens.controlHeight,
            Math.floor(Math.max(0, height - chooserBar.height - chooserFooter.height) / rowCount))

        // The administrator window says so, on every screen of it.
        Rectangle {
            id: adminBanner
            width: parent.width
            height: win.adminMode ? windowLayout.controlHeight : 0
            visible: win.adminMode
            color: Tokens.mix(Tokens.danger, 0.16, Tokens.background)
            Rectangle {
                width: Tokens.borderWidth * 3
                height: parent.height
                color: Tokens.danger
            }
            Text {
                textFormat: Text.PlainText
                anchors.verticalCenter: parent.verticalCenter
                x: Tokens.rowPaddingX
                width: parent.width - Tokens.rowPaddingX * 2
                text: qsTr("Administrator — changes affect the whole system")
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }
            Accessible.role: Accessible.StaticText
            Accessible.name: qsTr("Administrator window")
        }

        // Another app's Open/Save dialog: Cancel, what it asked, the answer.
        ChooserBar {
            id: chooserBar
            width: parent.width
            mode: win.chooserMode
            target: win.chooserTarget
            busy: win.chooserBusy
            resultsPending: filterBar.resultsPending
            hereName: dirModel ? dirModel.tabLabel : ""
            hasName: chooserFooter.hasName
            onAccepted: win.chooserAccept()
            onCancelled: win.chooserCancel()
        }

        // The sidebar runs the full height; everything about the files is
        // beside it.
        Item {
            id: stage
            width: parent.width
            height: Math.max(0, parent.height - adminBanner.height - chooserBar.height - chooserFooter.height - hints.height)

            Sidebar {
                id: sidebar
                readonly property real ownWidth: Tokens.px(stage.width > Tokens.px(1170) ? 210 : 182)
                readonly property real most: Math.max(Tokens.px(164), Math.min(Tokens.px(335), stage.width * 0.3))
                // The files come first: in a narrow tile the names give way,
                // and are asked for over the files instead.
                compact: win.narrow ? !win.sidebarOver : !win.sidebarVisible
                width: compact ? compactWidth : Math.round(Math.max(Tokens.px(164), Math.min(win.sidebarWidth || ownWidth, most)))
                onToggled: win.toggleSidebar()
                onUnpinned: (path) => { win.bookmarkMenuPath = path; win.runAction("bm-remove") }
                onWidthDragged: (w, done) => {
                    if (w < Tokens.px(105) && !win.narrow) { win.sidebarVisible = false; return }
                    win.sidebarWidth = Math.round(Math.max(Tokens.px(164), Math.min(w, most)))
                    if (done) win.saveSidebarWidth()
                }
                onWidthReset: { win.sidebarWidth = 0; win.saveSidebarWidth() }
                height: parent.height
                z: 7
                picker: win.chooserMode !== ""
                model: dirModel
                activePanel: trashPanel.open ? "trash" : recentPanel.open ? "recent" : ""
                onPlaceChosen: (p) => { win.sidebarOver = false; dirModel.navigate(p); win.focusList() }
                onPlaceDragMoved: (path, label, x, y) => win.placeDragMoved(label, x, y)
                onPlaceDragDropped: (path, x, y) => win.placeDragDropped(path, x, y)
                onPlaceDragEnded: win.placeDragEnded()
                onDragHover: (t) => { hints.message = t; win.qaDump("drag-hover") }
                onDragLanded: (m, e) => { hints.message = ""; win.transferStarted(m, e, "drop") }
                remotePlaces: win.connectedPlaces
                onConnectChosen: win.runAction("connect")
                onRemoteChosen: (p) => { dirModel.navigate(p); win.focusList() }
                onRemoteMenu: (kind, name, x, y) => {
                    win.remoteMenuPlace = { kind: kind, name: name }
                    contextMenu.popup(x, y, win.chooserMenu([
                        { label: qsTr("Open in new tab"), hint: "", action: "rp-open-tab" },
                        { separator: true },
                        { label: qsTr("Disconnect"), hint: "", action: "rp-off" }
                    ]))
                    win.qaDump("remote-menu")
                }
                devices: win.deviceList
                bookmarks: win.chooserMode === "" ? win.bookmarkList : win.bookmarkList.filter(b => !b.scheme)
                onNetworkBookmarkChosen: (bookmark) => win.openNetworkBookmark(bookmark)
                onDeviceChosen: (path, revision) => win.openDevice(path, revision)
                onDeviceMenu: (path, revision, mounted, encrypted, locked, x, y) => {
                    win.deviceMenuPath = path
                    win.deviceMenuRevision = revision
                    const items = [{ label: locked ? qsTr("Unlock…") : qsTr("Open"), hint: "", action: "dv-open" }]
                    // A locked drive has nothing mounted and nothing to eject.
                    if (!locked && (mounted || encrypted)) {
                        items.push({ separator: true })
                        items.push({ label: encrypted ? qsTr("Lock and eject") : qsTr("Eject"),
                                     hint: "", action: "dv-eject" })
                    }
                    contextMenu.popup(x, y, items)
                    win.qaDump("device-menu")
                }
                onPhoneChosen: (id, stateKey) => win.openPhone(id, stateKey)
                onPhoneMenu: (id, apps, open, x, y) => {
                    win.phoneMenuId = id
                    const items = [{ label: qsTr("Open photos and files"), hint: "", action: "ph-open" }]
                    if (apps) items.push({ label: qsTr("Open app files"), hint: "", action: "ph-apps" })
                    items.push({ separator: true })
                    items.push({ label: qsTr("Eject"), hint: "", action: "ph-eject" })
                    contextMenu.popup(x, y, items)
                    win.qaDump("phone-menu")
                }
                onTrashChosen: win.runAction("trash-view")
                onTrashMenu: (x, y) => {
                    contextMenu.popup(x, y, [
                        { label: qsTr("Open Trash"), hint: "", action: "trash-view" },
                        { label: qsTr("Empty Trash…"), hint: "", action: "empty-trash", danger: true }
                    ])
                    win.qaDump("trash-menu")
                }
                onRecentChosen: win.runAction("recent")
                onBookmarkMenu: (path, x, y) => {
                    win.bookmarkMenuPath = path
                    contextMenu.popup(x, y, win.chooserMenu([
                        { label: qsTr("Open"), hint: "", action: "bm-open" },
                        { label: qsTr("Open in new tab"), hint: "", action: "bm-open-tab" },
                        { separator: true },
                        { label: qsTr("Unpin"), hint: "", action: "bm-remove" }
                    ]))
                }
            }

            // Where the sidebar lies over the files, a click beside it closes it.
            MouseArea {
                anchors.fill: parent
                z: 6
                visible: win.narrow && win.sidebarOver
                onClicked: win.sidebarOver = false
            }

            Item {
                id: body
                x: win.narrow ? sidebar.compactWidth : sidebar.width
                width: Math.max(0, parent.width - x)
                height: parent.height

                // Tab strip. Hidden with a single tab: one tab is not a choice, and
                // a strip showing it is chrome that earns nothing.
                Rectangle {
                    id: tabStrip
                    z: 1 // Let the path tip extend over the toolbar below the strip.
                    width: parent.width
                    // Height and visibility both come from the SAME condition. Using
                    // `height: visible ? X : 0` makes height depend on a sibling
                    // binding's evaluation order: visible flipped true while height
                    // stayed 0, so the strip was shown and occupied no space at all.
                    height: win.activePaneTabCount > 1 ? Math.round(windowLayout.controlHeight * 1.3) : 0
                    color: Tokens.background
                    visible: win.activePaneTabCount > 1

                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: Tokens.borderWidth
                        color: Tokens.line
                    }

                    Flickable {
                        id: tabViewport
                        anchors.fill: parent
                        anchors.leftMargin: Tokens.px(20)
                        anchors.rightMargin: (tabTools.visible ? tabTools.width : 0) + Tokens.px(20)
                        contentWidth: tabRow.width
                        contentHeight: height
                        clip: true
                        flickableDirection: Flickable.HorizontalFlick
                        boundsBehavior: Flickable.StopAtBounds

                        // Leave room for letters on both sides of a middle ellipsis,
                        // even when Search reduces the strip height. Scroll the rest.
                        TextMetrics {
                            id: tabCaptionMetrics
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                            text: "MM…M"
                        }
                        readonly property int tabCount: Math.max(1, win.activePaneTabCount)
                        // The next tab always peeks in, whatever the text size.
                        readonly property real tabBudget: Math.min(width * (tabCount > 1 ? 0.6 : 1),
                            Math.max(Math.ceil(tabCaptionMetrics.advanceWidth) + tabRow.iconRoom,
                                     (width - (tabCount - 1) * tabRow.spacing) / tabCount))

                        function scrollTo(x) {
                            contentX = Math.max(0, Math.min(x, contentWidth - width))
                        }
                        function revealActive() {
                            const tab = tabRepeater.itemAt(win.activeTab)
                            if (!tab || !tab.visible) return
                            const right = tab.x + tab.width
                            scrollTo(Math.max(right - width, Math.min(tab.x, contentX)))
                        }
                        onWidthChanged: {
                            Qt.callLater(revealActive)
                            if (visible) win.qaDump("tab-strip")
                        }
                        onMovementEnded: win.qaDump("tab-strip")
                        // A mouse wheel supplies vertical deltas even on a horizontal strip.
                        WheelHandler {
                            enabled: tabViewport.contentWidth > tabViewport.width
                            target: null
                            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                            onWheel: (event) => {
                                const delta = event.pixelDelta.y || event.angleDelta.y / 120 * tabStrip.height
                                tabViewport.scrollTo(tabViewport.contentX - delta)
                                win.qaDump("tab-strip")
                            }
                        }
                        Connections {
                            target: win
                            function onActiveTabChanged() { Qt.callLater(tabViewport.revealActive) }
                        }

                        Row {
                            id: tabRow
                            onPositioningComplete: tabViewport.revealActive()
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Tokens.px(6)
                            /// Where names barely fit, they come without the folder.
                            readonly property bool drawn: tabViewport.width > Tokens.px(240)
                            readonly property real iconRoom: Tokens.px(12) * 2 + (drawn ? Tokens.px(16) + Tokens.px(9) : 0)

                            Repeater {
                                id: tabRepeater
                                model: tabList
                                delegate: Rectangle {
                                    // Only this pane's tabs. A strip mixing both panes
                                    // makes a click jump the user across the window.
                                    id: folderTab
                                    required property int pane
                                    visible: pane === win.activePane
                                    // `index` is supplied by the Repeater; `label` comes
                                    // from the ListModel role. Both must be declared or
                                    // the delegate fails to create — silently, leaving an
                                    // empty strip and one line in the log.
                                    required property int index
                                    required property string label
                                    required property string fullPath
                                    Accessible.role: Accessible.PageTab
                                    Accessible.name: fullPath
                                    Accessible.selectable: true
                                    Accessible.selected: current
                                    Accessible.onPressAction: win.activateTab(index)
                                    readonly property bool current: index === win.activeTab
                                    readonly property alias caption: tabText

                                    implicitWidth: Math.min(Tokens.px(240), tabText.implicitWidth + tabRow.iconRoom)
                                    width: Math.min(implicitWidth, tabViewport.tabBudget)
                                    height: tabStrip.height - Tokens.px(12)
                                    radius: Tokens.radius
                                    color: current ? Tokens.pick : tabMouse.containsMouse ? Tokens.hover : "transparent"
                                    Rectangle {
                                        anchors.bottom: parent.bottom
                                        width: parent.width
                                        height: Tokens.borderWidth * 2
                                        visible: parent.current
                                        color: Tokens.accent
                                    }
                                    Glyph {
                                        visible: tabRow.drawn
                                        x: Tokens.px(12)
                                        anchors.verticalCenter: parent.verticalCenter
                                        name: "folder"
                                        size: Tokens.px(16)
                                        color: tabText.color
                                    }
                                    Text {
                                        textFormat: Text.PlainText
                                        id: tabText
                                        Accessible.ignored: true
                                        anchors.verticalCenter: parent.verticalCenter
                                        x: Tokens.px(tabRow.drawn ? 37 : 12)
                                        width: Math.max(0, parent.width - x - Tokens.px(12))
                                        elide: Text.ElideMiddle
                                        text: parent.label
                                        color: parent.current ? Tokens.foreground : Tokens.foregroundDim
                                        font: tabCaptionMetrics.font
                                    }

                                    MouseArea {
                                        id: tabMouse
                                        hoverEnabled: true
                                        onEntered: tabPathTip.inspect(folderTab)
                                        onExited: tabPathTip.leave(folderTab)
                                        anchors.fill: parent
                                        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
                                        preventStealing: true
                                        // A few pixels before a click becomes a drag, so
                                        // a slightly imprecise click is still a click —
                                        // the same threshold the file list uses.
                                        property point pressAt: Qt.point(0, 0)
                                        property bool dragging: false

                                        onPressed: (mouse) => {
                                            tabPathTip.dismiss()
                                            tabMouse.pressAt = Qt.point(mouse.x, mouse.y)
                                            tabMouse.dragging = false
                                        }
                                        onPositionChanged: (mouse) => {
                                            if (!(mouse.buttons & Qt.LeftButton)) return
                                            const dx = mouse.x - tabMouse.pressAt.x
                                            const dy = mouse.y - tabMouse.pressAt.y
                                            if (!tabMouse.dragging
                                                && Math.abs(dx) + Math.abs(dy) < 8) return
                                            tabMouse.dragging = true
                                            const p = tabMouse.mapToItem(null, mouse.x, mouse.y)
                                            win.tabDragMoved(parent.index, p.x, p.y)
                                        }
                                        onReleased: (mouse) => {
                                            if (!tabMouse.dragging) return
                                            tabMouse.dragging = false
                                            const p = tabMouse.mapToItem(null, mouse.x, mouse.y)
                                            win.tabDragDropped(parent.index, p.x, p.y)
                                        }
                                        onCanceled: {
                                            tabMouse.dragging = false
                                            win.tabDragEnded()
                                        }
                                        onClicked: (mouse) => {
                                            if (tabMouse.dragging) return
                                            if (mouse.button === Qt.MiddleButton)
                                                win.closeTab(parent.index)
                                            else
                                                win.activateTab(parent.index)
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Row {
                        id: tabTools
                        // The tabs come first; both are in the More menu too.
                        visible: tabStrip.width > Tokens.px(300)
                        // Beside the last tab, until the tabs need the room.
                        x: Math.min(tabViewport.x + tabRow.width + Tokens.px(6), parent.width - width - Tokens.px(14))
                        anchors.verticalCenter: parent.verticalCenter
                        BarButton {
                            objectName: "newTabButton"
                            height: tabStrip.height - Tokens.px(12)
                            icon: "plus"
                            label: qsTr("New tab")
                            keys: "Ctrl+T"
                            onClicked: win.newTab("")
                        }
                        BarButton {
                            objectName: "closeTabButton"
                            height: tabStrip.height - Tokens.px(12)
                            icon: "close"
                            label: qsTr("Close tab")
                            keys: "Ctrl+W"
                            onClicked: win.closeTab(win.activeTab)
                        }
                    }

                        TabPathTip {
                            id: tabPathTip
                            y: tabStrip.height
                            availableHeight: win.height - tabStrip.y - y
                            // Tab positions are relative to the horizontally scrolling row.
                            tabCenter: tab ? tabViewport.x + tab.x - tabViewport.contentX + tab.width / 2 : 0
                            onVisibleChanged: win.qaDump("tab-path")
                            onAtEndChanged: if (visible) win.qaDump("tab-path")
                        }
                    }

                // Where you are, and what can be done about it.
                Rectangle {
                    id: headerBar
                    y: tabStrip.height
                    width: parent.width
                    height: Math.min(Tokens.px(win.narrow ? 62 : Tokens.lowWindow ? 59 : 74), windowLayout.controlHeight * 2)
                    color: Tokens.background

                    readonly property bool roomy: width > Tokens.px(960)
                    readonly property bool named: width > Tokens.px(500)
                    // The path keeps room for a name; what else can be reached
                    // from the More menu goes first.
                    readonly property bool whole: width > Tokens.px(400)
                    readonly property real toolWidth: Math.min(Tokens.px(roomy ? 37 : 33), width / 10)
                    /// The largest icon in a button that wide, so none touch.
                    readonly property real mark: Math.floor(toolWidth * 0.62)
                    readonly property real sideMargin: Tokens.px(roomy ? 26 : win.narrow ? 9 : 13)

                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: Tokens.borderWidth
                        color: Tokens.line
                    }

                    Row {
                        id: leftTools
                        x: headerBar.sideMargin
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: headerBar.roomy ? Tokens.px(3) : 0

                        Repeater {
                            id: navButtons
                            model: [
                                { act: "back",    nm: qsTr("Back"),          key: "Alt+←" },
                                { act: "forward", nm: qsTr("Forward"),       key: "Alt+→" },
                                { act: "up",      nm: qsTr("Up one folder"), key: "Backspace" }
                            ]
                            delegate: BarButton {
                                height: windowLayout.controlHeight
                                objectName: "nav-" + modelData.act
                                width: headerBar.toolWidth
                                icon: modelData.act
                                iconSize: Math.min(Tokens.iconSize, headerBar.mark)
                                label: modelData.nm
                                keys: modelData.key
                                available: modelData.act === "back" ? win.canBack
                                         : modelData.act === "forward" ? win.canForward
                                         : !dirModel || dirModel.location !== "/"
                                onClicked: {
                                    if (modelData.act === "back") dirModel.go_back()
                                    else if (modelData.act === "forward") dirModel.go_forward()
                                    else dirModel.navigate_up()
                                    win.focusList()
                                }
                            }
                        }
                    }
                    Rectangle {
                        id: headerRule
                        visible: !win.narrow
                        x: leftTools.x + leftTools.width + Tokens.px(8)
                        anchors.verticalCenter: parent.verticalCenter
                        width: Tokens.borderWidth
                        height: Tokens.px(19)
                        color: Tokens.line
                    }

                    Breadcrumbs {
                        id: crumbs
                        height: windowLayout.controlHeight
                        onDragHover: (t) => { hints.message = t; win.qaDump("drag-hover") }
                        onDragLanded: (m, e) => { hints.message = ""; win.transferStarted(m, e, "drop") }
                        model: dirModel
                        anchors.verticalCenter: parent.verticalCenter
                        x: leftTools.x + leftTools.width + (headerRule.visible ? Tokens.px(17) : Tokens.px(4))
                        width: Math.max(0, Math.min(implicitWidth, tools.x - x - (pinHere.visible ? pinHere.width : 0) - Tokens.px(8)))
                        onPathChosen: (p) => { dirModel.navigate(p); win.focusList() }
                        onJumpRequested: if (win.chooserKeysFree && !win.chooserBusy) palette.openJump()
                    }

                    BarButton {
                        id: pinHere
                        objectName: "pinHereButton"
                        x: crumbs.x + crumbs.width
                        anchors.verticalCenter: parent.verticalCenter
                        width: headerBar.toolWidth
                        height: windowLayout.controlHeight
                        visible: headerBar.whole && win.chooserMode === ""
                        readonly property bool pinned: !!dirModel && win.pinnedPaths.indexOf(dirModel.location) >= 0
                        icon: "pin"
                        iconSize: Math.min(Tokens.px(18), headerBar.mark)
                        active: pinned
                        underlined: pinned
                        label: pinned ? qsTr("Unpin this folder") : qsTr("Pin this folder to the sidebar")
                        onClicked: win.runAction(pinned ? "unpin-here" : "pin-here")
                    }

                    Row {
                        id: tools
                        anchors.right: parent.right
                        anchors.rightMargin: headerBar.sideMargin
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: headerBar.roomy ? Tokens.px(3) : 0

                        // Search looks like the field it opens.
                        Rectangle {
                            id: searchButton
                            objectName: "searchButton"
                            width: headerBar.roomy ? Math.max(Tokens.px(207), Math.min(Tokens.px(265), win.width * 0.17)) : headerBar.toolWidth
                            height: windowLayout.controlHeight
                            radius: Tokens.radius
                            color: searchMouse.containsMouse && headerBar.roomy ? Tokens.line
                                 : headerBar.roomy || searchMouse.containsMouse ? Tokens.hover : "transparent"
                            readonly property string label: win.adminMode ? qsTr("Search this folder") : qsTr("Search everywhere")
                            Glyph {
                                x: headerBar.roomy ? Tokens.px(12) : Math.round((parent.width - width) / 2)
                                anchors.verticalCenter: parent.verticalCenter
                                name: "search"
                                size: headerBar.roomy ? Tokens.px(18) : Math.min(Tokens.px(18), headerBar.mark)
                                color: Tokens.foregroundDim
                            }
                            Text {
                                visible: headerBar.roomy
                                textFormat: Text.PlainText
                                anchors.verticalCenter: parent.verticalCenter
                                x: Tokens.px(40)
                                width: Math.max(0, searchKeys.x - x - Tokens.spaceMd)
                                text: searchButton.label
                                color: Tokens.foregroundDim
                                elide: Text.ElideRight
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontSmall
                            }
                            Text {
                                id: searchKeys
                                visible: headerBar.roomy
                                textFormat: Text.PlainText
                                anchors.right: parent.right
                                anchors.rightMargin: Tokens.px(12)
                                anchors.verticalCenter: parent.verticalCenter
                                text: "Ctrl F"
                                color: Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontCaption
                                font.weight: Font.Medium
                            }
                            MouseArea {
                                id: searchMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    if (filterBar.searchActive) win.closeSearch(false)
                                    else win.searchEverywhere()
                                }
                            }
                            Accessible.role: Accessible.Button
                            Accessible.name: label
                            Accessible.description: "Ctrl+F"
                            Accessible.onPressAction: win.searchEverywhere()
                        }
                        Item { width: headerBar.roomy ? Tokens.px(11) : 0; height: 1 }
                        // Making a folder to put things in is half of what
                        // these dialogs are for.
                        BarButton {
                            id: newFolderButton
                            objectName: "newFolderButton"
                            visible: headerBar.whole && win.chooserMakesFolders
                            height: windowLayout.controlHeight
                            width: headerBar.named ? implicitWidth : headerBar.toolWidth
                            showLabel: headerBar.named
                            icon: "new-folder"
                            iconSize: Math.min(Tokens.px(18), headerBar.mark)
                            label: qsTr("New folder")
                            keys: "Ctrl+N"
                            onClicked: if (!win.chooserBusy) win.askNewFolder()
                        }
                        BarButton {
                            id: browseButton
                            objectName: "browseButton"
                            height: windowLayout.controlHeight
                            width: showLabel ? implicitWidth : headerBar.toolWidth
                            showLabel: headerBar.named && !newFolderButton.visible
                            icon: "browse"
                            iconSize: Math.min(Tokens.px(18), headerBar.mark)
                            caption: qsTr("Browse")
                            label: win.browse ? qsTr("Hide the file column") : qsTr("Browse: a file column with a preview")
                            keys: "F4"
                            active: win.browse && win.paneCount === 1
                            underlined: true
                            onClicked: win.setBrowse(!win.browse)
                        }
                        Item { width: headerBar.roomy ? Tokens.px(6) : 0; height: 1 }
                        BarButton {
                            id: filterButton
                            objectName: "filterButton"
                            visible: headerBar.whole
                            height: windowLayout.controlHeight
                            width: headerBar.toolWidth
                            icon: "filter"
                            iconSize: Math.min(Tokens.iconSize, headerBar.mark)
                            label: qsTr("Filter this folder")
                            keys: "/"
                            active: filterBar.filterActive
                            onClicked: filterBar.filterActive ? win.clearFilter() : win.openFilter()
                        }
                        BarButton {
                            id: viewButton
                            objectName: "viewButton"
                            height: windowLayout.controlHeight
                            width: headerBar.toolWidth
                            icon: win.browse && win.paneCount === 1 ? "columns" : win.shownLook === "rows" ? "rows" : "grid"
                            iconSize: Math.min(Tokens.iconSize, headerBar.mark)
                            label: qsTr("View and sort")
                            onClicked: win.openViewMenu()
                        }
                        // Everything else the window can do, in words.
                        BarButton {
                            id: moreButton
                            objectName: "moreButton"
                            height: windowLayout.controlHeight
                            width: headerBar.toolWidth
                            icon: "more"
                            iconSize: Math.min(Tokens.iconSize, headerBar.mark)
                            label: win.prefsStatus === "unsaved" ? qsTr("More — settings not saved")
                                 : win.prefsStatus === "problem" ? qsTr("More — settings problem") : qsTr("More actions")
                            onClicked: win.openMoreMenu()
                            // A preferences failure stays visible here until a save
                            // succeeds: a failed sort or view save is otherwise silent.
                            Rectangle {
                                objectName: "settingsProblemDot"
                                visible: win.prefsError !== ""
                                anchors.top: parent.top
                                anchors.right: parent.right
                                anchors.margins: Tokens.px(5)
                                width: Tokens.px(7)
                                height: width
                                radius: width / 2
                                color: Tokens.danger
                            }
                        }
                    }
                }

                // Keep the search scope and query beside the location, including
                // after Enter has returned the keyboard to the matching files.
                Rectangle {
                    id: filterBar
                    y: headerBar.y + headerBar.height
                    property bool filterActive: false
                    property bool searchActive: false
                    property bool contentSearch: false
                    // Before the debounce fires (or a content search is submitted),
                    // the visible selection still belongs to the previous query.
                    readonly property bool queryPending: searchActive && (!dirModel || searchInput.inputMethodComposing
                        || searchDebounce.running || searchInput.text.trim() !== dirModel.findNeedle
                        || (dirModel.finding && contentSearch !== dirModel.find_content))
                    readonly property bool resultsPending: !dirModel || dirModel.find_pending || dirModel.filter_pending
                                                           || dirModel.selection_pending || queryPending

                    // Only the explicit path chord crosses the editor boundary.
                    // Ctrl+C and Ctrl+X still belong to the query's text selection.
                    function copyResultPath(event, field) {
                        if (event.key !== Qt.Key_C || event.modifiers !== (Qt.ControlModifier | Qt.ShiftModifier)
                                || field.inputMethodComposing) return
                        event.accepted = true
                        if (resultsPending || dirModel.cursor < 0 || dirModel.cursor >= dirModel.count) return
                        hints.message = dirModel.copy_path(dirModel.cursor)
                        win.qaDump("copy-path")
                    }

                    readonly property bool showSearch: searchActive || (!filterActive && !!dirModel && dirModel.finding)
                    readonly property bool shown: filterActive || showSearch
                    readonly property bool editingContent: searchActive ? contentSearch : !!dirModel && dirModel.find_content
                    width: parent.width
                    height: shown ? Math.round(windowLayout.controlHeight * 1.25) : 0
                    visible: shown
                    color: Tokens.hover
                    onFilterActiveChanged: win.qaDump("filterbar")
                    onSearchActiveChanged: win.qaDump("searchbar")


                    Item {
                        id: searchRow
                        anchors.fill: parent
                        anchors.leftMargin: headerBar.sideMargin
                        anchors.rightMargin: headerBar.sideMargin

                        Glyph {
                            id: searchLabel
                            // What a screen reader calls the field, and what the
                            // field is for while it is empty.
                            readonly property string words: filterBar.filterActive
                                ? (dirModel && dirModel.finding ? qsTr("Filter these results") : qsTr("Filter this folder"))
                                : filterBar.editingContent ? qsTr("Search inside files, here and below") : qsTr("Search names, here and below")
                            anchors.verticalCenter: parent.verticalCenter
                            name: filterBar.filterActive ? "filter" : "search"
                            size: Tokens.px(17)
                            color: Tokens.foregroundDim
                        }

                        Item {
                            id: queryField
                            anchors.left: searchLabel.right
                            anchors.leftMargin: Tokens.px(12)
                            anchors.right: searchEnd.left
                            anchors.rightMargin: Tokens.px(12)
                            height: parent.height
                            clip: true

                            Text {
                                textFormat: Text.PlainText
                                visible: filterBar.filterActive ? filterInput.text === ""
                                         : filterBar.searchActive && searchInput.text === ""
                                anchors.verticalCenter: parent.verticalCenter
                                width: parent.width
                                elide: Text.ElideRight
                                text: searchLabel.words
                                color: Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                            }
                            TextInput {
                                id: filterInput
                                objectName: "filterInput"
                                visible: filterBar.filterActive
                                anchors.fill: parent
                                verticalAlignment: TextInput.AlignVCenter
                                color: Tokens.foreground
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                                selectByMouse: true
                                selectionColor: Tokens.accent
                                selectedTextColor: Tokens.background
                                onTextEdited: dirModel.set_filter_text(text)
                                Keys.onPressed: (event) => filterBar.copyResultPath(event, filterInput)
                                Keys.onEscapePressed: win.clearFilter()
                                Keys.onReturnPressed: win.keepFilter()
                                Keys.onEnterPressed: win.keepFilter()
                                Keys.onDownPressed: win.keepFilter()
                                Accessible.role: Accessible.EditableText
                                Accessible.name: searchLabel.words
                            }
                            TextInput {
                                id: searchInput
                                objectName: "searchInput"
                                visible: filterBar.searchActive
                                anchors.fill: parent
                                verticalAlignment: TextInput.AlignVCenter
                                color: Tokens.foreground
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                                selectByMouse: true
                                selectionColor: Tokens.accent
                                selectedTextColor: Tokens.background
                                // Content search reads files. Wait for submission
                                // instead of scanning again on every pause in typing.
                                onTextEdited: if (!filterBar.contentSearch) searchDebounce.restart()
                                Keys.onPressed: (event) => filterBar.copyResultPath(event, searchInput)
                                Keys.onEscapePressed: win.closeSearch(false)
                                Keys.onReturnPressed: win.closeSearch(true)
                                Keys.onEnterPressed: win.closeSearch(true)
                                Keys.onDownPressed: if (!filterBar.contentSearch) win.closeSearch(true)
                                Accessible.role: Accessible.EditableText
                                Accessible.name: searchLabel.words
                                Accessible.description: qsTr("This folder and subfolders")
                            }
                            Text {
                                id: keptQuery
                                textFormat: Text.PlainText
                                visible: filterBar.showSearch && !filterBar.searchActive
                                anchors.fill: parent
                                verticalAlignment: Text.AlignVCenter
                                text: dirModel ? dirModel.findNeedle : ""
                                elide: Text.ElideRight
                                color: Tokens.foreground
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                                MouseArea {
                                    anchors.fill: parent
                                    cursorShape: Qt.IBeamCursor
                                    onClicked: win.openSearch()
                                }
                                Accessible.role: Accessible.Button
                                Accessible.name: qsTr("Edit search for %1").arg(text)
                                Accessible.onPressAction: win.openSearch()
                            }
                        }

                        Row {
                            id: searchEnd
                            anchors.right: parent.right
                            height: parent.height
                            spacing: Tokens.px(6)
                            Text {
                                id: searchHint
                                textFormat: Text.PlainText
                                anchors.verticalCenter: parent.verticalCenter
                                readonly property bool notice: hints.searchNotice !== ""
                                readonly property real available: Math.max(0, searchRow.width - Tokens.px(200) - contentSubmit.width - clearButton.width)
                                visible: notice ? available > Tokens.px(60) : implicitWidth <= available
                                width: Math.min(implicitWidth, available)
                                elide: Text.ElideRight
                                text: notice ? hints.searchNotice
                                    : dirModel && dirModel.find_pending ? qsTr("Searching…")
                                    : contentSubmit.visible ? qsTr("Enter to search")
                                    : dirModel && filterBar.showSearch && dirModel.finding ? (dirModel.count === 1 ? qsTr("1 match") : qsTr("%1 matches").arg(dirModel.count))
                                    : dirModel && filterBar.filterActive && filterInput.text !== "" ? qsTr("%1 shown").arg(dirModel.count)
                                    : ""
                                color: notice ? Tokens.foreground : Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontSmall
                                Accessible.role: Accessible.StaticText
                                Accessible.name: text
                                Accessible.ignored: !notice
                            }
                            BarButton {
                                id: contentSubmit
                                visible: filterBar.searchActive && filterBar.contentSearch
                                showLabel: visible
                                height: windowLayout.controlHeight
                                anchors.verticalCenter: parent.verticalCenter
                                icon: "search"
                                label: qsTr("Search")
                                keys: "Enter"
                                available: visible && searchInput.text.trim() !== ""
                                onClicked: win.closeSearch(true)
                            }
                            BarButton {
                                id: clearButton
                                height: windowLayout.controlHeight
                                anchors.verticalCenter: parent.verticalCenter
                                icon: "close"
                                keys: "Esc"
                                label: filterBar.filterActive ? qsTr("Clear filter") : qsTr("Clear search")
                                onClicked: filterBar.filterActive ? win.clearFilter() : win.closeSearch(false)
                            }
                        }
                    }

                        Timer {
                            id: searchDebounce
                            interval: 120
                            onTriggered: {
                                if (!filterBar.searchActive || !dirModel) return
                                win.applySearch()
                                win.qaDump("search-typed")
                            }
                        }
                    }

                Item {
                    id: paneArea
                    y: filterBar.y + filterBar.height
                    width: parent.width
                    height: Math.max(0, parent.height - y - selectionBar.height - interruptedNotice.height - jobDrawer.height)

                    // Two panes side by side, or one filling the area. With a
                    // single pane there is no splitter and no pane border:
                    // chrome that earns nothing is not shown (DESIGN §6.7).
                    Pane {
                        id: paneA
                        clickSelects: win.chooserMode === "open-folder"
                        x: 0
                        y: 0
                        width: win.paneCount > 1
                             ? Math.round((paneArea.width - paneSplit.width) * win.paneRatio)
                             : paneArea.width
                        height: paneArea.height
                        model: win.paneAModel
                        viewMode: win.paneAView
                        look: win.paneALook
                        quiet: win.quiet && win.activePane === 0
                        drive: { return win.driveAt(win.paneAModel) }
                        pinnedPaths: win.pinnedPaths
                        onTagToggled: (number) => win.applyTag(String(number))
                        onPinToggled: win.togglePinAt(true)
                        browseWidth: win.browseWidth
                        onBrowseDragged: (width, done) => {
                            win.browseWidth = Math.round(width)
                            if (done) dirModel.settings_set("browse_width", String(win.browseWidth))
                        }
                        onBrowseReset: { win.browseWidth = 0; dirModel.settings_set("browse_width", "0") }
                        dropAsMove: win.dropAsMove
                        onActivated: (r) => { win.focusPane(0); win.activateRow(r) }
                        onEmptyAction: (action) => { win.focusPane(0); win.runAction(action) }
                        onOpenInNewTab: (r) => win.openRowInBackgroundTab(win.paneAModel, r)
                        // A click in the list gives the list the keyboard, even
                        // when this pane was already active (e.g. from a text
                        // field such as the Save name).
                        onEmptied: win.emptyTouch = true
                        onSelectionTouched: { win.touched(); win.menuIntent = null; win.focusPane(0); win.focusList(); win.qaDump("select") }
                        onScrollObserved: { if (win.activePane === 0 && win.qaStatePath !== "") qaSettle.restart() }
                        onDragBegan: { win.focusPane(0); win.qaDump("drag-begin") }
                        onDropPreview: (t) => { hints.message = t }
                        onDropFailed: (owner, message) => { win.transferStarted(owner, message, "drop") }
                        onDropMenu: (r, x, y) => { win.focusPane(0); win.openDropMenu(win.paneAModel, r, x, y) }
                        onDropDone: (owner) => { win.transferStarted(owner, "", "drop") }
                        onContextRequested: (r, x, y) => { win.focusPane(0); win.openContextMenu(r, x, y) }
                        canEdgeSplit: win.paneCount < 2 && win.chooserMode === ""
                        onOpenInSplit: (target, label) => win.openPathInPane(target, 1, label)
                    }

                    // The divider. It is a visible seam, not a decoration: the
                    // user needs to see where one pane ends.
                    Rectangle {
                        id: paneSplit
                        visible: win.paneCount > 1
                        width: visible ? Tokens.borderWidth : 0
                        height: paneArea.height
                        x: paneA.width
                        color: Tokens.line
                    }

                    // A Loader, not a hidden Pane: an unopened pane holds a null
                    // model, and every binding inside its three views throws on
                    // the first frame. A pane that is not open does not exist.
                    Loader {
                        id: paneBLoader
                        active: win.paneCount > 1
                        x: paneA.width + paneSplit.width
                        y: 0
                        width: active ? paneArea.width - x : 0
                        height: paneArea.height
                        sourceComponent: Pane {
                            model: win.paneBModel
                            viewMode: win.paneBView
                            look: win.paneBLook
                            quiet: win.quiet && win.activePane === 1
                            drive: { return win.driveAt(win.paneBModel) }
                            dropAsMove: win.dropAsMove
                            onActivated: (r) => { win.focusPane(1); win.activateRow(r) }
                            onEmptyAction: (action) => { win.focusPane(1); win.runAction(action) }
                        onOpenInNewTab: (r) => win.openRowInBackgroundTab(win.paneBModel, r)
                            onEmptied: win.emptyTouch = true
                            onSelectionTouched: { win.touched(); win.menuIntent = null; win.focusPane(1); win.focusList(); win.qaDump("select") }
                            onScrollObserved: { if (win.activePane === 1 && win.qaStatePath !== "") qaSettle.restart() }
                            onDragBegan: { win.focusPane(1); win.qaDump("drag-begin") }
                            onDropPreview: (t) => { hints.message = t }
                            onDropFailed: (owner, message) => { win.transferStarted(owner, message, "drop") }
                            onDropMenu: (r, x, y) => { win.focusPane(1); win.openDropMenu(win.paneBModel, r, x, y) }
                            onDropDone: (owner) => { win.transferStarted(owner, "", "drop") }
                            onContextRequested: (r, x, y) => { win.focusPane(1); win.openContextMenu(r, x, y) }
                        }
                    }

                    // Where a drag would land, drawn over the WHOLE area the
                    // result will occupy — the half a new pane opens in, the pane
                    // a tab or place goes to — the way a window snaps to a
                    // screen edge. Shown only over a real target: a highlight with
                    // no drop behind it would promise something that does not
                    // happen.
                    Rectangle {
                        id: snapPreview
                        z: 20
                        enabled: false
                        /// The last real zone, so the rectangle fades out where it
                        /// was instead of jumping to nowhere first.
                        property string zone: ""
                        readonly property string live: win.snapZone
                        onLiveChanged: if (live !== "") zone = live
                        // The exact rectangle the pane will occupy, computed the
                        // way paneA / paneSplit / paneBLoader lay themselves out,
                        // so what lights up is pixel for pixel what you get.
                        readonly property real splitW: Tokens.borderWidth
                        readonly property real leftW: win.paneCount > 1
                            ? paneA.width
                            : Math.round((paneArea.width - splitW) * win.paneRatio)
                        readonly property real rightX: leftW + splitW
                        x: zone === "right" ? rightX : 0
                        y: 0
                        width: zone === "full" ? paneArea.width
                             : zone === "right" ? paneArea.width - rightX
                             : leftW
                        height: paneArea.height
                        opacity: live !== "" ? 1 : 0
                        visible: opacity > 0
                        // Opaque like a pane: it stands in for the pane that will
                        // be there, bordered the way the active pane is.
                        color: Tokens.background
                        border.width: Tokens.borderWidth
                        border.color: Tokens.accent
                        radius: Tokens.radius
                        Behavior on opacity { NumberAnimation { duration: Tokens.animFast } }
                        Rectangle {
                            anchors.fill: parent
                            anchors.margins: parent.border.width
                            color: Tokens.withAlpha(Tokens.accent, 0.06)
                        }

                        Column {
                            anchors.centerIn: parent
                            width: parent.width - Tokens.spaceXxl * 2
                            spacing: Tokens.spaceMd
                            Text {
                                textFormat: Text.PlainText
                                width: parent.width
                                horizontalAlignment: Text.AlignHCenter
                                elide: Text.ElideMiddle
                                text: win.snapTitle
                                color: Tokens.foregroundBright
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontHeading
                                font.bold: true
                            }
                            Text {
                                textFormat: Text.PlainText
                                width: parent.width
                                horizontalAlignment: Text.AlignHCenter
                                text: win.snapCaption
                                color: Tokens.foregroundDim
                                font.family: Tokens.fontFamily
                                font.pixelSize: Tokens.fontBody
                            }
                        }
                    }

                    // The place being dragged follows the pointer, so the drag
                    // reads as a drag before any zone lights up.
                    Rectangle {
                        parent: win.contentItem
                        z: 1000
                        enabled: false
                        // Over a target the snap preview names the place instead.
                        visible: win.placeDragLabel !== "" && win.snapZone === ""
                        x: Math.min(win.placeDragAt.x + Tokens.spaceLg, win.width - width)
                        y: Math.min(win.placeDragAt.y + Tokens.spaceLg, win.height - height)
                        width: placeChip.implicitWidth + Tokens.spaceLg * 2
                        height: placeChip.implicitHeight + Tokens.spaceSm * 2
                        radius: Tokens.radius
                        color: Tokens.withAlpha(Tokens.backgroundDark, 0.92)
                        border.width: Tokens.borderWidth
                        border.color: Tokens.accent
                        Text {
                            id: placeChip
                            anchors.centerIn: parent
                            textFormat: Text.PlainText
                            text: win.placeDragLabel
                            color: Tokens.foregroundBright
                            font.family: Tokens.fontFamily
                            font.pixelSize: Tokens.fontSmall
                        }
                    }

                    // The active pane is marked by a border, not by colour alone:
                    // a theme may make the two backgrounds nearly identical.
                    // z: above the panes, or their own backgrounds cover it.
                    Rectangle {
                        z: 10
                        visible: win.paneCount > 1
                        x: win.activePane === 0 ? paneA.x : paneBLoader.x
                        y: 0
                        width: win.activePane === 0 ? paneA.width : paneBLoader.width
                        height: paneArea.height
                        color: "transparent"
                        border.width: Tokens.borderWidth
                        border.color: Tokens.accent
                    }
                }

                // What is chosen, and what can be done with it.
                SelectionBar {
                    id: selectionBar
                    anchors.bottom: interruptedNotice.top
                    width: parent.width
                    count: win.chosenCount
                    visible: win.chooserMode === "" && count > 0 && !(win.viewMode === "columns" && count === 1)
                    readonly property int row: dirModel ? dirModel.cursor : -1
                    folder: count === 1 && win.chosenIsFolder
                    pinned: folder && win.pinnedPaths.indexOf(win.chosenPath) >= 0
                    label: !dirModel || count === 0 ? "" : count > 1 ? dirModel.selection_text || qsTr("%1 selected").arg(count) : win.chosenName
                    onPinToggled: win.togglePinAt(true)
                    onDetails: win.toggleQuickLook()
                    onCopied: { hints.message = dirModel.clip_copy(dirModel.cursor); win.qaDump("clip"); win.focusList() }
                    onMenuRequested: (x, y) => win.openContextMenu(dirModel.cursor, x, y, true)
                    onCleared: { dirModel.sel_clear(); win.quiet = true; win.focusList(); win.qaDump("select") }
                }

                InterruptedNotice {
                    id: interruptedNotice
                    width: parent.width
                    anchors.bottom: jobDrawer.top
                    onOpenDestination: (path) => {
                        dirModel.navigate(path)
                        win.qaDump("interrupted-open")
                    }
                    onDismiss: {
                        dirModel.acknowledge_interrupted()
                        interruptedNotice.items = []
                        win.qaDump("interrupted-dismissed")
                    }
                }

                JobDrawer {
                    id: jobDrawer
                    width: parent.width
                    anchors.bottom: parent.bottom
                    model: dirModel
                    job: win.job
                    onRequestPause: {
                        win.noteSplitTabWork(dirModel)
                        dirModel.pause_job()
                        hints.message = qsTr("Paused · Resume carries on, Cancel stops")
                        const raw = dirModel.poll_job()
                        if (raw !== "") { try { win.job = JSON.parse(raw) } catch (e) {} }
                        win.qaDump("job-pause")
                    }
                    onRequestResume: {
                        win.noteSplitTabWork(dirModel)
                        dirModel.resume_job()
                        hints.message = qsTr("Resumed")
                        const raw = dirModel.poll_job()
                        if (raw !== "") { try { win.job = JSON.parse(raw) } catch (e) {} }
                        win.qaDump("job-resume")
                    }
                    onRequestCancel: {
                        win.noteSplitTabWork(dirModel)
                        dirModel.cancel_job()
                        // Show "Stopping" now, not on the next poll.
                        const raw = dirModel.poll_job()
                        if (raw !== "") { try { win.job = JSON.parse(raw) } catch (e) {} }
                        win.qaDump("job-cancel")
                    }
                }

            }
        }

        ChooserFooter {
            id: chooserFooter
            width: parent.width
            mode: win.chooserMode
            busy: win.chooserBusy
            onNameChanged: chooserBar.error = ""
            onAccepted: win.chooserAccept()
            onCancelled: win.chooserCancel()
            onFilterMenuRequested: win.openChooserFilterMenu()
            onLocationRequested: if (win.chooserKeysFree) palette.openJump()
            onSearchRequested: if (win.chooserKeysFree) win.searchEverywhere()
            onNewFolderRequested: if (win.chooserKeysFree) win.askNewFolder()
            onListWanted: win.focusList()
        }

        HintStrip {
            id: hints
            height: strip ? windowLayout.controlHeight : 0
            width: parent.width
            pickerKeys: win.chooserHints
            // Bound for good: transient messages go to `message`, which
            // gives way when the folder, tab or pane changes. Writing
            // to `status` here destroyed this binding after the first action
            // ("12 items" and "reading…" never reached the strip again).
            status: dirModel.status
            searchNotice: dirModel.count > 0 || dirModel.shown_filter !== "" ? dirModel.find_notice : ""
            // Bound, not assigned: a selection is live state and must not go
            // stale behind a message some earlier keystroke left here.
            selection: win.selectionText
            alert: win.actionAlert || win.prefsNotice || dirModel.notice
            showingOpenFailure: win.currentOpenFailure !== ""
            queuedOpenFailures: win.pendingOpenFailures.length
            onDismissAlert: { win.dismissAlert(); win.qaDump("hint") }
            dialog: confirm.visible || connectionRecovery.visible
            onStatusChanged: win.qaDump("hint")
            onMessageChanged: win.qaDump("hint")
            // A message belongs to the folder it was said in: leaving it, or
            // switching tab or pane, brings the folder's own status back.
            Connections {
                target: dirModel
                function onLocationChanged() { hints.message = "" }
                function onFind_pendingChanged() {
                    if (dirModel.find_pending) hints.message = ""
                }
                function onFilterChanged() {
                    if (dirModel.finding) hints.message = ""
                }
                function onSelection_pendingChanged() {
                    if (dirModel.selection_pending) hints.messageAboutSelection = false
                }
            }
        }
    }

    Toast {
        id: toast
        // News stays behind a dialog. A problem comes in front, unless the
        // dialog is the one that says it.
        z: problem && !connectPanel.open ? 150 : 45
        most: Math.min(Tokens.px(720), win.width - Tokens.px(40))
        anchors.horizontalCenter: parent.horizontalCenter
        // Over the files, clear of whatever stands along the bottom.
        y: parent.height - height - Tokens.px(28) - (selectionBar.visible ? selectionBar.height : 0)
           - interruptedNotice.height - jobDrawer.height - chooserFooter.height
        text: hints.strip ? "" : hints.toast
        problem: hints.alert !== ""
        action: problem ? hints.alertAction || qsTr("Dismiss") : ""
        onActionChosen: {
            if (win.actionAlert !== "") win.dismissAlert()
            else toast.up = false
            win.qaDump("hint")
        }
    }

    // Let modal content scroll first, then consume any wheel event it leaves
    // behind, including wheel gestures over the scrim and at scroll limits.
    MouseArea {
        anchors.fill: parent
        z: 2
        visible: win.overlayUp || keyMapPanel.open || quickLook.open
        acceptedButtons: Qt.NoButton
        onWheel: (wheel) => { wheel.accepted = true }
    }

    // --- keyboard ----------------------------------------------------------
    // A single focus item owns file-list keys. Text fields take focus away, so
    // typing in them can never trigger a file action.
    Item {
        id: listFocus
        objectName: "listFocus"
        anchors.fill: parent
        focus: true
        z: -1

        // Beside the Tab order of a dialog's buttons and fields.
        activeFocusOnTab: win.chooserMode !== ""

        Keys.onPressed: (event) => {
            // A warning is about the action that produced it. The next
            // keystroke moves on, so it must not linger over unrelated state.
            if (event.key !== Qt.Key_Z)
                win.dismissAlert()

            // h in Quick Look computes the file's SHA-256 (on a worker;
            // Escape or closing stops it). Checked before the key table so
            // Vim's h does not go up a folder under an open preview.
            if (quickLook.open && event.key === Qt.Key_H && event.modifiers === Qt.NoModifier) {
                dirModel.hash_row(quickLook.row)
                win.qaDump("hash")
                event.accepted = true; return
            }
            // A preview owns arrow keys so they cannot navigate the list
            // underneath it. PDF pages keep Left/Right; audio seeks with Shift.
            if (quickLook.open && event.modifiers === Qt.ShiftModifier
                && (event.key === Qt.Key_Left || event.key === Qt.Key_Right)) {
                quickLook.seekBy(event.key === Qt.Key_Left ? -5 : 5)
                win.qaDump("quicklook-key")
                event.accepted = true; return
            }
            if (quickLook.open && event.modifiers === Qt.NoModifier) {
                let used = false
                if (event.key === Qt.Key_P || event.key === Qt.Key_K) used = quickLook.togglePlay()
                else if (event.key === Qt.Key_X && quickLook.programSeen) {
                    // x flips the run permission of the program shown.
                    quickLook.setRunnable(quickLook.program !== "run")
                    used = true
                }
                else if (event.key === Qt.Key_Left) used = quickLook.turnPage(-1) || quickLook.browse(-1)
                else if (event.key === Qt.Key_Right) used = quickLook.turnPage(1) || quickLook.browse(1)
                else if (event.key === Qt.Key_Up) used = quickLook.zoomBy(1)
                else if (event.key === Qt.Key_Down) used = quickLook.zoomBy(-1)
                else if (event.key === Qt.Key_PageUp) used = quickLook.turnPage(-1)
                else if (event.key === Qt.Key_PageDown) used = quickLook.turnPage(1)
                else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                    // Enter opens the file in its own application; the
                    // preview (and any sound it is playing) gets out of the way.
                    quickLook.hide()
                    win.activateRow(dirModel.cursor)
                    win.qaDump("quicklook")
                    event.accepted = true; return
                }
                if (used) { win.qaDump("quicklook-key"); event.accepted = true; return }
            }

            // Return can leave either query editor before its rows arrive.
            // Keep navigation and editing available, but don't apply a second
            // Return or a selection shortcut to the previous query's rows.
            const changingFilter = dirModel.filter_pending && dirModel.filter !== dirModel.shown_filter
            if ((dirModel.find_pending || changingFilter) && event.key !== Qt.Key_Escape
                    && event.key !== Qt.Key_Backspace && event.key !== Qt.Key_F3
                    && event.key !== Qt.Key_Tab && event.key !== Qt.Key_Backtab
                    && event.text !== "/"
                    && !((event.modifiers & Qt.ControlModifier)
                         && [Qt.Key_F, Qt.Key_L, Qt.Key_T, Qt.Key_W, Qt.Key_H, Qt.Key_R].includes(event.key))
                    && !((event.modifiers & Qt.AltModifier)
                         && [Qt.Key_Up, Qt.Key_Left, Qt.Key_Right].includes(event.key))) {
                event.accepted = true
                return
            }

            if (win.chooserReturn(event)) { event.accepted = true; return }

            // Preset-aware chords from the shared key table (gust-core
            // keymap.rs), which also renders the ? key map: a shortcut and
            // its documentation cannot drift apart.
            const mapped = dirModel.key_action(win.keyPreset, event.key, event.modifiers)
            if (win.quiet && dirModel.count > 0 && win.viewMode !== "columns"
                    && (["open", "rename", "trash"].includes(mapped) || mapped.startsWith("tag-"))) {
                win.wake()
                win.qaDump("wake")
                event.accepted = true; return
            }
            if (mapped !== "" && win.runKeyAction(mapped)) {
                event.accepted = true; return
            }

            // Filter and palette are shared by both presets.
            if (event.text === "/") {
                win.openFilter()
                event.accepted = true; return
            }
            if (event.text === ":" && win.chooserMode === "") {
                palette.open()
                event.accepted = true; return
            }
            if (event.key === Qt.Key_Menu
                || (event.key === Qt.Key_F10 && (event.modifiers & Qt.ShiftModifier))) {
                win.openContextMenuFromKeyboard()
                event.accepted = true; return
            }

            // Nothing is marked yet: a key that acts on the cursor row, or
            // moves from it, first shows which row that is.
            if (win.quiet && !quickLook.open && dirModel.count > 0 && win.viewMode !== "columns") {
                const ctrl = event.modifiers & Qt.ControlModifier
                const arrow = [Qt.Key_Up, Qt.Key_Down, Qt.Key_Left, Qt.Key_Right].includes(event.key)
                              && !(event.modifiers & Qt.AltModifier)
                const acts = [Qt.Key_Return, Qt.Key_Enter, Qt.Key_Space, Qt.Key_Delete, Qt.Key_F2, Qt.Key_F5, Qt.Key_F6].includes(event.key)
                             || ctrl && [Qt.Key_C, Qt.Key_X, Qt.Key_D].includes(event.key)
                             || win.keyPreset === "vim" && !ctrl
                                && [Qt.Key_J, Qt.Key_K, Qt.Key_L, Qt.Key_X, Qt.Key_Y, Qt.Key_D, Qt.Key_R, Qt.Key_O].includes(event.key)
                if (arrow || acts) {
                    win.wake()
                    win.qaDump("wake")
                    event.accepted = true; return
                }
                if ([Qt.Key_Home, Qt.Key_End, Qt.Key_PageDown, Qt.Key_PageUp].includes(event.key)) win.wake()
            }

            // Navigation common to both presets.
            // In Grid, Up/Down move a whole row (two-dimensional selection);
            // Left/Right move one tile. Rows/Columns move one entry.
            const step = win.activePaneItem().pageStep()
            const extend = (event.modifiers & Qt.ShiftModifier) !== 0

            // Keep one line of context while paging. Like arrow keys, plain
            // paging moves the cursor and Shift extends from the selection anchor.
            const pageKey = event.key === Qt.Key_PageDown || event.key === Qt.Key_PageUp
            const tileKey = win.viewMode === "grid" && !(event.modifiers & Qt.AltModifier)
                            && (event.key === Qt.Key_Left || event.key === Qt.Key_Right)
            if (pageKey || tileKey || event.key === Qt.Key_Down || event.key === Qt.Key_Up) {
                const view = win.currentView()
                const distance = pageKey ? view.pageDistance() : tileKey ? 1 : step
                const back = event.key === Qt.Key_PageUp || event.key === Qt.Key_Left || event.key === Qt.Key_Up
                // Grid's lines differ in length and height, so it says where
                // up and down lead; elsewhere every row is one step.
                const delta = view.neighbour && !tileKey
                              ? view.neighbour(dirModel.cursor, back ? -1 : 1, pageKey) - dirModel.cursor
                              : back ? -distance : distance
                if (extend) {
                    dirModel.sel_range_to(dirModel.cursor + delta)
                    win.qaDump("select")
                } else dirModel.move_cursor(delta)
                event.accepted = true; return
            }
            if (event.key === Qt.Key_Home || event.key === Qt.Key_End) {
                const target = event.key === Qt.Key_Home ? 0 : dirModel.count - 1
                if (extend) {
                    dirModel.sel_range_to(target)
                    win.qaDump("select")
                } else dirModel.focus_row(target)
                event.accepted = true; return
            }

            // Alt+Left / Alt+Right: Back and Forward, as in every browser
            // and file manager. Without them the history existed but only
            // the toolbar arrows could reach it.
            if ((event.modifiers & Qt.AltModifier)
                    && (event.key === Qt.Key_Left || event.key === Qt.Key_Right)) {
                if (event.key === Qt.Key_Left) dirModel.go_back()
                else dirModel.go_forward()
                event.accepted = true; return
            }

            // Alt+Enter: Properties, the convention on every desktop.
            if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                    && (event.modifiers & Qt.AltModifier)) {
                win.toggleQuickLook()
                event.accepted = true; return
            }

            switch (event.key) {
            case Qt.Key_Space:
                // Space is Quick Look (the plan's mockups say so in three
                // places); selection toggling moved to Ctrl+Space.
                //
                // Only UNMODIFIED Space: this switch runs before the Ctrl
                // block below, so without the guard Ctrl+Space opened Quick
                // Look and keyboard multi-select silently stopped working.
                if (event.modifiers & Qt.ControlModifier) break
                win.toggleQuickLook()
                event.accepted = true; return
            case Qt.Key_Return:
            case Qt.Key_Enter:
                win.activateRow(dirModel.cursor); event.accepted = true; return
            case Qt.Key_Backspace:
                dirModel.navigate_up(); event.accepted = true; return
            case Qt.Key_Tab:
                // Ctrl+Tab is the next tab, split or not: it used to be
                // swallowed here and switch pane instead.
                if (event.modifiers & Qt.ControlModifier) break
                if (win.paneCount > 1) {
                    win.focusPane(win.activePane === 0 ? 1 : 0)
                    event.accepted = true; return
                }
                break
            case Qt.Key_F5:
                win.sendToOtherPane(false); event.accepted = true; return
            case Qt.Key_F6:
                win.sendToOtherPane(true); event.accepted = true; return
            case Qt.Key_Delete:
                win.askTrash(); event.accepted = true; return
            case Qt.Key_Escape: {
                // Quick Look comes first: it is the most recently opened
                // thing, so Escape must close it before touching a job or
                // the selection (DESIGN §6.9 rule 4).
                if (quickLook.open) {
                    jobDrawer.clearStopHint()
                    quickLook.hide()
                    win.focusList()
                    win.qaDump("quicklook")
                    event.accepted = true; return
                }
                // Settings opened by mouse may not hold the keyboard yet;
                // Escape still closes it rather than acting underneath.
                if (settingsPanel.open) {
                    jobDrawer.clearStopHint()
                    settingsPanel.hide()
                    win.qaDump("settings-closed")
                    event.accepted = true; return
                }
                if (dirModel.clipboard_busy()) {
                    jobDrawer.clearStopHint()
                    dirModel.cancel_clip_paste()
                    hints.message = qsTr("Paste cancelled")
                    win.qaDump("clipboard-cancelled")
                    event.accepted = true; return
                }
                if (chooserBar.active && (win.chooserBusy
                        || (dirModel.sel_count() === 0 && dirModel.filter === ""
                            && !dirModel.finding && !filterBar.shown))) {
                    // Escape in an Open/Save dialog is Cancel, as everywhere.
                    jobDrawer.clearStopHint()
                    win.chooserCancel()
                    event.accepted = true; return
                }
                if (filterBar.showSearch) {
                    jobDrawer.clearStopHint()
                    win.closeSearch(false)
                    win.qaDump("find-clear")
                    event.accepted = true; return
                }
                if (dirModel.sel_count() > 0) {
                    jobDrawer.clearStopHint()
                    dirModel.sel_clear()
                    win.qaDump("select")
                    event.accepted = true; return
                }
                if (filterBar.filterActive || dirModel.filter !== "") {
                    jobDrawer.clearStopHint()
                    win.clearFilter()
                    event.accepted = true; return
                }
                if (dirModel.job_running()) {
                    if (!event.isAutoRepeat) {
                        const action = dirModel.job_stop_shortcut(true)
                        if (action === "stop") {
                            jobDrawer.clearStopHint()
                            dirModel.cancel_job()
                            hints.message = qsTr("Cancelling…")
                            win.qaDump("job-cancel")
                        } else if (action !== "") {
                            const hint = action === "move" ? qsTr("Press Esc again to stop moving")
                                                           : qsTr("Press Esc again to stop copying")
                            jobDrawer.showStopHint(dirModel, hints, hint)
                            win.qaDump(jobDrawer.stopHintInCard ? "job-stop-hint-in-card" : "job-stop-hint")
                        }
                    }
                    event.accepted = true; return
                }
                // Last rung: abandon a pending copy or cut. Without this a
                // clipboard could only ever be replaced, never given up —
                // and clip_clear() had no caller anywhere in the UI.
                if (dirModel.clip_summary() !== "") {
                    dirModel.clip_clear()
                    hints.message = qsTr("Clipboard cleared")
                    win.qaDump("clip-cleared")
                    event.accepted = true; return
                }
                if (win.sidebarOver) { win.sidebarOver = false; event.accepted = true; return }
                if (toast.open) toast.up = false
                if (!win.quiet && win.chooserMode === "" && win.viewMode !== "columns") {
                    win.quiet = true
                    win.qaDump("select")
                    event.accepted = true; return
                }
                break
            }
            case Qt.Key_F1:
                win.showKeyMap()
                event.accepted = true; return
            }

            if (event.modifiers & Qt.ControlModifier) {
                if (event.key === Qt.Key_Space) {
                    // Multi-select by keyboard: Space itself is now Quick
                    // Look, so the toggle moved here rather than vanishing.
                    dirModel.sel_toggle(dirModel.cursor)
                    win.qaDump("select")
                    event.accepted = true; return
                }
                if (event.key === Qt.Key_A) {
                    dirModel.sel_all()
                    win.qaDump("select")
                    event.accepted = true; return
                }
                if (event.key === Qt.Key_H) { dirModel.toggle_hidden(); event.accepted = true; return }
                if (event.key === Qt.Key_L) { palette.openJump(); event.accepted = true; return }
                // Tabs (plan §2). Ctrl+T opens beside this one, Ctrl+W closes
                // it, Tab / Shift+Tab cycle.
                if (event.key === Qt.Key_T) { win.newTab(""); event.accepted = true; return }
                if (event.key === Qt.Key_W) { win.closeTab(win.activeTab); event.accepted = true; return }
                if (event.key === Qt.Key_Tab) {
                    win.nextTab((event.modifiers & Qt.ShiftModifier) ? -1 : 1)
                    event.accepted = true; return
                }
                if (event.key === Qt.Key_Backtab) {
                    win.nextTab(-1); event.accepted = true; return
                }
                if (event.key === Qt.Key_R) { dirModel.reload_all(); event.accepted = true; return }
                if (event.key === Qt.Key_Comma) { win.openSettings(); event.accepted = true; return }
                if (event.key === Qt.Key_B) {
                    // The folder under the cursor, else the one being viewed.
                    // Until something is marked, that is the one meant (D107).
                    const marked = !win.quiet || win.viewMode === "columns"
                    const onDir = marked && dirModel.count > 0 && dirModel.is_dir(dirModel.cursor)
                    const p = onDir ? dirModel.entry_path(dirModel.cursor) : dirModel.location
                    const pinned = win.bookmarkList.some(b => b.path === p)
                    if (onDir) win.runAction(pinned ? "unpin-row" : "pin-row")
                    else win.runAction(pinned ? "unpin-here" : "pin-here")
                    event.accepted = true; return
                }
                if (event.key === Qt.Key_Z) {
                    win.doUndo()
                    event.accepted = true; return
                }
                if (event.key === Qt.Key_C && (event.modifiers & Qt.ShiftModifier)) {
                    hints.message = dirModel.copy_path(dirModel.cursor)
                    win.qaDump("copy-path"); event.accepted = true; return
                }
                if (event.key === Qt.Key_C) {
                    hints.message = dirModel.clip_copy(dirModel.cursor)
                    win.qaDump("clip"); event.accepted = true; return
                }
                if (event.key === Qt.Key_X) {
                    hints.message = dirModel.clip_cut(dirModel.cursor)
                    win.qaDump("clip"); event.accepted = true; return
                }
                if (event.key === Qt.Key_V) { win.doPaste(); event.accepted = true; return }
                if (event.key === Qt.Key_D) { win.doDuplicate(); event.accepted = true; return }
                if (event.key === Qt.Key_N) { win.askNewFolder(); event.accepted = true; return }
                return
            }
            if (event.key === Qt.Key_F2) { win.askRename(); event.accepted = true; return }

            if (win.keyPreset === "vim") {
                // Bare letters navigate. Type-ahead is NOT active in this
                // preset: two features cannot own the same keys.
                switch (event.key) {
                case Qt.Key_J: dirModel.move_cursor(1);  event.accepted = true; return
                case Qt.Key_K: dirModel.move_cursor(-1); event.accepted = true; return
                case Qt.Key_L: win.activateRow(dirModel.cursor); event.accepted = true; return
                case Qt.Key_H: dirModel.navigate_up(); event.accepted = true; return
                case Qt.Key_G: dirModel.focus_row(0); event.accepted = true; return
                case Qt.Key_V: win.setView(win.shownLook === "rows" ? "grid" : "rows")
                               event.accepted = true; return
                case Qt.Key_R:
                    // Shift+R is bulk rename over the selection (mockup C);
                    // plain r renames the one under the cursor.
                    if (event.modifiers & Qt.ShiftModifier) win.askBulkRename()
                    else win.askRename()
                    event.accepted = true; return
                case Qt.Key_O:
                    // "o open with…" (mockup B). The palette shows the list,
                    // because which applications exist depends on the file.
                    palette.openWith("open with ")
                    event.accepted = true; return
                case Qt.Key_X: dirModel.sel_toggle(dirModel.cursor)
                               win.qaDump("select"); event.accepted = true; return
                case Qt.Key_Y: hints.message = dirModel.clip_copy(dirModel.cursor)
                               win.qaDump("clip"); event.accepted = true; return
                case Qt.Key_D: hints.message = dirModel.clip_cut(dirModel.cursor)
                               win.qaDump("clip"); event.accepted = true; return
                case Qt.Key_P: win.doPaste(); event.accepted = true; return
                }
                return
            }

            // Standard preset: printable keys select a matching row in THIS
            // folder. They never start a search (Nautilus #1157).
            if (event.text.length === 1 && event.text >= " ") {
                const row = dirModel.type_ahead(event.text)
                if (row >= 0) win.quiet = false
                // Found: the mark itself shows which.
                hints.message = row >= 0 ? ""
                    : "No file starting with \"" + event.text + "\""
                event.accepted = true
            }
        }
    }

    // Ctrl+Return accepts from anywhere in a dialog: list, name field, file
    // type. A window shortcut, so no field has to remember it. It stays on
    // under an overlay, where chooserAccept refuses: the key must be used up,
    // because a confirmation's focused button takes Ctrl+Return as Return.
    // The rename card is the exception, its own Ctrl+Return applies.
    Shortcut {
        sequences: ["Ctrl+Return", "Ctrl+Enter"]
        enabled: win.chooserMode !== "" && !renameCard.open
        onActivated: {
            if (everywherePanel.open) everywherePanel.item.go(true)
            else win.chooserAccept()
        }
    }

    // The primary button's words. Selection, cursor, folder and filter each
    // reach the model differently; dataChanged carries the selection flags,
    // and a row's own change, so this is every way the answer can change.
    Connections {
        target: win.chooserMode !== "" ? dirModel : null
        function onCursorChanged() { Qt.callLater(win.refreshChooserTarget) }
        function onCountChanged() { Qt.callLater(win.refreshChooserTarget) }
        function onDataChanged() { Qt.callLater(win.refreshChooserTarget) }
        function onModelReset() { Qt.callLater(win.refreshChooserTarget) }
        function onLocationChanged() {
            win.chooserForgetCheck()
            Qt.callLater(win.refreshChooserTarget)
        }
        function onChooser_checked(token, status) { win.chooserChecked(token, status) }
        function onFolder_made(chosen) { win.chooserFolderMade(chosen) }
        function onChooser_chosen() {
            if (win.chooserAnswered) return
            win.chooserAnswered = true
            Qt.quit()
        }
    }

    // Poll the worker thread. The UI thread never touches the filesystem;
    // it only reads a snapshot the job publishes.
    Timer {
        id: jobTimer
        property int ticks: 0
        interval: 100
        repeat: true
        running: false
        onTriggered: {
            // Every tab's job advances and finishes even when its tab is not
            // on screen: a job is finalised (reload, undo record) only when
            // its own model is polled, and a background copy used to hang
            // there as "running" until its tab was shown again.
            for (let i = 0; i < tabList.count; i++) {
                const o = tabs.objectAt(i)
                if (o) win.noteSplitTabWork(o)
                if (o && o !== dirModel && o.job_running()) o.poll_job()
            }
            const raw = dirModel.poll_job()
            if (raw === "") {
                // This tab has no job (finished, or never had one). Keep
                // ticking while any other tab still does.
                win.job = null
                if (win.runningJobModels().length === 0) {
                    jobTimer.stop()
                    win.qaDump("job-done")
                }
                return
            }
            try {
                win.job = JSON.parse(raw)
            } catch (e) {
                win.job = null
            }
            // Twice a second while running, so QA can watch speed and ETA.
            if (win.job && win.job.state === "Running" && (++jobTimer.ticks % 5) === 0)
                win.qaDump("job-progress")
            if (win.job && win.job.state !== "Running") {
                if (win.runningJobModels().length === 0) jobTimer.stop()
                hints.message = win.job.message
                // A failed transfer is often a place that went away: say so
                // in the sidebar at once rather than still showing it
                // "connected".
                if (win.job.state === "Failed") win.refreshPlaces()
                win.qaDump("job-finished")
            }
        }
    }

    // A finished transfer needs no answer: its outcome is in the hint strip
    // too, so the card gives its space back to the files. One that failed,
    // was cancelled or refused an item stays until the next one.
    Timer {
        // Which job is finished, not whether one is: a second copy can end
        // before the first card has gone, and its card gets its own time.
        readonly property string finished: win.job && win.job.state === "Confirmed"
                                           && !(win.job.refused > 0) ? win.job.id : ""
        onFinishedChanged: finished === "" ? stop() : restart()
        interval: 4000
        onTriggered: {
            win.job = null
            win.qaDump("job-card-closed")
        }
    }

    TextPrompt {
        id: prompt
        anchors.fill: parent
        property string mode: ""
        acceptText: mode === "newfolder" || mode === "newfile" || mode === "template" ? qsTr("Create")
                  : mode === "rename" ? qsTr("Rename") : qsTr("OK")
        allowEmpty: mode === "share-user" && win.shareBrowseServer === ""
        emptyAcceptText: mode === "share-user" ? qsTr("Connect automatically") : ""
        onVisibleChanged: win.qaDump("prompt")
        onClosed: {
            if (prompt.claimingFocus) return
            if (prompt.mode === "newfile") win.newFileIntent = null
            if (win.shareBrowseServer !== "" && (prompt.mode === "share-user" || prompt.mode === "share-password")) {
                win.shareBrowseServer = ""
                win.shareBrowseOwner = null
                win.shareUser = ""
            }
            // A worker can open a question while the text prompt fades out.
            if (connectPanel.open && !confirm.visible && !conflictDialog.visible) connectPanel.refocus()
            // In a Save what is left after making a folder is the name.
            else if (prompt.mode === "newfolder" && win.chooserMode === "save" && win.chooserKeysFree) chooserFooter.focusName()
            else win.focusList()
            if (win.pendingShareOpen) Qt.callLater(win.offerPendingShareOpen)
        }
        onAccepted: (text) => {
            if (prompt.mode === "template") {
                const intent = win.templateIntent
                if (!intent || intent.submitted) return
                if (intent.model !== dirModel) {
                    prompt.showError(qsTr("The destination changed. Choose the template again."))
                    return
                }
                const error = intent.model.create_from_template(intent.token, intent.destination, text)
                if (error !== "") prompt.showError(error)
                else intent.submitted = true
                win.qaDump("template-submit")
                return
            }
            if (prompt.mode === "newfile") {
                if (win.newFileIntent) return
                const ticket = ++win.newFileTicket
                const error = dirModel.new_file(text, ticket)
                if (error === "") win.newFileIntent = { model: dirModel, ticket: ticket, name: text }
                else {
                    prompt.showError(error)
                    win.qaDump("prompt-error")
                }
                return
            }
            // The share steps chain: each one opens the next rather than
            // finishing, so they return early.
            if (prompt.mode === "bulk") {
                win.bulkPreview(text)
                return
            }
            if (prompt.mode === "share-address") {
                win.shareAddressEntered(text)
                return
            }
            if (prompt.mode === "tailnet-user") {
                win.tailnetUserEntered(text)
                return
            }
            if (prompt.mode === "share-user") {
                win.shareUserEntered(text)
                return
            }
            if (prompt.mode === "share-password") {
                prompt.close()
                win.sharePasswordEntered(text)
                return
            }
            if (prompt.mode === "unlock") {
                prompt.close()
                win.unlockEntered(text)
                return
            }

            let err = ""
            if (prompt.mode === "rename")
                err = dirModel.rename_row(prompt.targetRow, text)
            else if (prompt.mode === "newfolder") {
                // Before the call: a model may answer inside it.
                win.chooserMaking = win.chooserMakesFolders
                win.chooserWaiting = false
                err = dirModel.new_folder(text)
                if (err !== "") win.chooserMaking = false
            }
            else if (prompt.mode === "owner") {
                err = dirModel.set_owner(text)
                if (err === "") { prompt.close(); win.qaDump("prompt-ok"); return }
            }

            if (err === "") {
                hints.message = prompt.mode === "rename"
                    ? qsTr("Renamed to ") + text
                    : qsTr("Created ") + text
                prompt.close()
                win.qaDump("prompt-ok")
            } else {
                // Stay open so the name can be corrected.
                prompt.showError(err)
                win.qaDump("prompt-error")
            }
        }
    }

    CommandPalette {
        id: palette
        places: {
            const home = dirModel ? dirModel.home_path : ""
            const own = [["", qsTr("Home")], ["/Documents", qsTr("Documents")], ["/Downloads", qsTr("Downloads")],
                         ["/Pictures", qsTr("Pictures")], ["/Videos", qsTr("Videos")], ["/Music", qsTr("Music")]]
            return own.map(p => ({ label: p[1], path: home + p[0], hint: p[0] === "" ? qsTr("Location") : qsTr("Home") }))
                .concat(win.bookmarkList.filter(b => !b.scheme && b.exists !== false)
                           .map(b => ({ label: b.label, path: b.path, hint: qsTr("Pinned") })))
                .concat(win.deviceList.filter(d => d.mounted && d.mountPoint)
                           .map(d => ({ label: d.label, path: d.mountPoint, hint: qsTr("Device") })))
                .concat(win.connectedPlaces.filter(p => !p.lost)
                           .map(p => ({ label: p.label || p.name, path: p.path, hint: qsTr("Connected") })))
        }
        picker: win.chooserMode !== ""
        model: dirModel
        canUseTemplates: win.templateList.length > 0
        onVisibleChanged: {
            if (visible && dirModel) dirModel.refresh_templates()
            win.qaDump("palette")
        }
        // Also dump when the RESULTS change, not only when the palette
        // opens and closes: a test that reads the state file after typing
        // was seeing the snapshot from before anything was typed.
        onResultsChanged: win.qaDump("palette-results")
        onJumpFirstChanged: win.qaDump("palette-results")
        // A command runs before the palette closes. Search already gave
        // its editor the keyboard, so don't take it back for the list.
        onClosed: if (!searchInput.activeFocus) win.focusList()
        onNavigateRequested: (p) => { dirModel.navigate(p); win.focusList() }
        onActionRequested: (a) => win.runAction(a)
    }

    // Instantiate these sheets on first use. Opening stays synchronous so the
    // initiating key hands off focus and holds the selection in the same turn.
    // Keep the item after dismissal: sharing can finish in the background.
    component LazyPanel: Loader {
        anchors.fill: parent
        active: false
        readonly property bool open: !!item && item.open
        z: item ? item.z : 0
        function load() {
            active = true
            return item
        }
    }

    LazyPanel {
        id: everywherePanel
        function show(text) { load().show(text) }
        sourceComponent: SearchPanel {
            model: dirModel
            picker: win.chooserMode
            onClosed: { forgetNames.restart(); win.focusList(); win.qaDump("everywhere-closed") }
            onHereRequested: (text) => {
                win.openSearch()
                searchInput.text = text
                searchDebounce.restart()
            }
            onAnswerChanged: win.qaDump("everywhere")
            onCurrentChanged: win.qaDump("everywhere")
        }
    }
    LazyPanel {
        id: recentPanel
        function show(json) { load().show(json) }
        sourceComponent: RecentPanel {
            id: recentSheet
            onOpenRequested: (path) => {
                const err = dirModel.open_path(path)
                recentSheet.error = err
                if (err === "") { hints.message = ""; recentSheet.hide() }
                win.qaDump("recent-open")
            }
            onRevealRequested: (path) => { recentSheet.hide(); dirModel.reveal(path); win.qaDump("recent-reveal") }
            onClosed: { win.focusList(); win.qaDump("recent-closed") }
        }
    }

    ConnectPanel {
        id: connectPanel
        picker: win.chooserMode !== ""
        places: win.placesInfo
        onConnectRequested: (kind, name, target, user, label) => {
            win.connectPlace(kind, name, target, user, label)
        }
        onOpenSshCheckRequested: if (win.connectionOwner) win.connectionOwner.open_ssh_check()
        onCancelConnectRequested: if (win.connectionOwner) win.connectionOwner.cancel_connect_work()
        onRetrySshRequested: win.retrySshCheck()
        onRefreshRequested: win.refreshPlaces()
        onOpenRequested: (path) => { connectPanel.hide(); dirModel.navigate(path) }
        onDisconnectRequested: (kind, name) => win.disconnectPlace(kind, name)
        onActionRequested: (a) => {
            if (a.startsWith("setup-install:")) win.installSupport(a.substring(14))
            else if (a.startsWith("share-choice:")) {
                connectPanel.shareChoices = null
                win.shareAddressEntered(a.substring(13))
            } else win.runAction(a)
        }
        onClosed: {
            if (connectPanel.operation && connectPanel.operation.op === "share-browse" && win.connectionOwner)
                win.connectionOwner.cancel_connect_work()
            connectPanel.shareChoices = null
            if (win.connectionOwner && connectPanel.operation && connectPanel.operation.op === "bookmark-connect")
                win.connectionOwner.cancel_bookmark_connect()
            win.finishShareOpen(false)
            win.focusList()
            win.qaDump("connect-closed")
        }
        onVisibleChanged: win.qaDump("connect")
        onSelectionKeyChanged: win.qaDump("connect-select")
    }

    LazyPanel {
        id: deviceSharing
        function show(model, selection, folder, device, mode) {
            load().show(model, selection, folder, device, mode)
        }
        sourceComponent: DeviceSharingPanel {
            id: sharingSheet
            onOpenRequested: (path) => { if (path) dirModel.navigate(path) }
            onClosed: { win.focusList(); win.qaDump("sharing-closed") }
            onOpenChanged: win.qaDump("sharing")
            onMessageChanged: win.qaDump("sharing-message")
            onBusyChanged: {
                if (!sharingSheet.busy && hints.message === qsTr("Transfer continues") && win.busyModels().length === 0)
                    hints.message = ""
                win.qaDump("sharing-busy")
            }
            onCheckingChanged: win.qaDump("sharing-checking")
            onStateChanged: win.qaDump("sharing-state")
            onFocusedButtonChanged: win.qaDump("sharing-focus")
            onFolderConfirmationOpenChanged: win.qaDump("sharing-confirm")
            onHelpOpenChanged: win.qaDump("sharing-help")
        }
    }

    TrashPanel {
        id: trashPanel
        restoring: win.trashPanelModel && win.trashPanelModel !== win.emptyTrashModel ? !!win.trashPanelModel.trash_busy : false
        emptying: win.emptyTrashModel !== null
        hideEmptyAction: win.emptyTrashState === "confirming" || win.emptyTrashState === "stopping"
        emptyProgress: win.emptyTrashProgress
        onEmptyRequested: win.askEmptyTrash()
        onCancelEmptyRequested: win.cancelEmptyTrash()
        onRestoreRequested: (token) => {
            if (win.trashPanelModel) trashPanel.error = win.trashPanelModel.trash_restore(token)
        }
        onShowFolder: (token) => {
            const model = win.trashPanelModel
            trashPanel.hide()
            if (model) model.navigate_token(token)
        }
        onClosed: {
            if (win.emptyTrashState === "confirming" && confirm.visible && confirm.purpose === "empty-trash")
                confirm.close()
            else if (win.emptyTrashState === "preparing") win.cancelEmptyTrash()
            win.trashPanelModel = null
            win.focusList()
            win.qaDump("trash-closed")
        }
        onLoadingChanged: win.qaDump("trash-list")
    }

    LazyPanel {
        id: keyMapPanel
        function show(json, preset) { load().show(json, preset) }
        sourceComponent: KeyMapPanel {
            onClosed: { win.focusList(); win.qaDump("keymap-closed") }
        }
    }

    SettingsPanel {
        id: settingsPanel
        onCurrentChanged: win.qaDump("settings-row")
        onScrollYChanged: { if (open && win.qaStatePath !== "") qaSettle.restart() }
        // Bound, never assigned: every published snapshot reaches the panel.
        s: win.prefs
        status: win.prefsStatus
        error: win.prefsError
        onChanged: (key, value) => {
            // "" means accepted, not saved: the status line says when it is.
            const err = dirModel.settings_set(key, value)
            // A new action: its refusal, or nothing, replaces the last one's words.
            win.alertText = err
            hints.message = ""
            // The accepted value shows at once.
            win.prefsTick += 1
            // New tabs honour hidden-files; the current one follows too,
            // since the user just asked for it.
            if (err === "" && key === "show_hidden" && (value === "true") !== dirModel.show_hidden)
                dirModel.toggle_hidden()
            if (err === "" && key === "view") {
                win.adoptView(value)
                win.applyRememberedView()
            }
            if (err === "" && key === "folders_first") {
                for (let i = 0; i < tabList.count; i++) {
                    const model = tabs.objectAt(i)
                    if (model) model.apply_folders_first(value === "true")
                }
            }
            win.applySettings()
            win.qaDump("settings-changed")
        }
        // Retry is a request, never a timer: the worker reads and writes again.
        onRetryRequested: {
            win.alertText = ""
            hints.message = ""
            // Refused tabs are retried by asking again, never on a timer.
            if (win.sessionDirty && !sessionSaveTimer.running) win.saveSession()
            dirModel.preferences_flush()
            win.qaDump("settings-retry")
        }
        // Desktop integration runs once per choice and is never retried or
        // replayed. Its state is re-read by the preferences worker; the row
        // waits for that answer instead of showing a guess.
        onDialogsRequested: (on) => {
            const err = dirModel.set_file_dialogs(on)
            if (err !== "") win.alertText = err
            else settingsPanel.busyKey = "file_dialogs"
            win.integrationRefreshTarget = dirModel.preferences_refresh()
            if (win.integrationRefreshTarget === "") {
                settingsPanel.busyKey = ""
                win.alertText = qsTr("Could not refresh desktop integration")
            }
            win.qaDump("settings-dialogs")
        }
        onKeysRequested: (on) => {
            const err = dirModel.set_omarchy_keys(on)
            if (err !== "") win.alertText = err
            else settingsPanel.busyKey = "omarchy_keys"
            win.integrationRefreshTarget = dirModel.preferences_refresh()
            if (win.integrationRefreshTarget === "") {
                settingsPanel.busyKey = ""
                win.alertText = qsTr("Could not refresh desktop integration")
            }
            win.qaDump("settings-keys")
        }
        onDefaultRequested: (on) => {
            const err = dirModel.set_default_file_manager(on)
            if (err !== "") win.alertText = err
            else settingsPanel.busyKey = "default"
            win.integrationRefreshTarget = dirModel.preferences_refresh()
            if (win.integrationRefreshTarget === "") {
                settingsPanel.busyKey = ""
                win.alertText = qsTr("Could not refresh desktop integration")
            }
            win.qaDump("settings-default")
        }
        onClosed: { win.focusList(); win.qaDump("settings-closed") }
    }

    QuickLook {
        id: quickLook
        model: dirModel
        onVisualChanged: win.qaDump("quicklook-visual")
        onOpenRequested: { quickLook.hide(); win.activateRow(dirModel.cursor); win.qaDump("quicklook") }
        onHashRequested: { dirModel.hash_row(quickLook.row); win.qaDump("hash") }
        onTagToggled: (number) => win.applyTag(String(number))
        // Polled player state; dumped so qa can follow playback.
        onAudioChanged: win.qaDump("quicklook-audio")
        onHashChanged: win.qaDump("hash")
        onProgramChanged: win.qaDump("quicklook-program")
        onRunRequested: (row) => {
            // Resolve the program and open its confirmation while the
            // preview still holds the rows; the dialog holds them after.
            if (row >= 0) win.askRun(row)
            else win.alertText = qsTr("That file is gone")
            quickLook.hide()
        }
        onClosed: win.focusList()
    }

    ContextMenu {
        id: contextMenu
        onHeightChanged: if (open) win.qaDump("context-menu")
        onChosen: (a) => win.runAction(a)
        onFinished: (a) => { if (win.dropMenuModel) win.releaseDropDrag() }
        onHighlightMoved: win.qaDump("context-menu")
        onPageChanged: win.qaDump("context-menu")
        onClosed: {
            win.templateMenuModel = null
            win.focusList()
            win.qaDump("context-menu")
        }
    }

    LazyPanel {
        id: permissionsDialog
        function openFor(model) { load().openFor(model) }
        sourceComponent: PermissionsDialog {
            objectName: "permissionsDialog"
            onOpenChanged: win.qaDump("permissions")
            onLoadingChanged: win.qaDump("permissions")
            onDraftChanged: win.qaDump("permissions")
            onErrorTextChanged: win.qaDump("permissions")
            onExplainingChanged: win.qaDump("permissions")
            // What changed and that Ctrl+Z puts it back, as other actions say
            // it, over the count of the very items it changed; items the system
            // refused must be read, so they alert.
            onFinished: (message, partial) => {
                if (partial) win.alertText = message
                else { hints.message = message; hints.messageAboutSelection = true }
                win.qaDump("permissions-done")
            }
            onClosed: win.focusList()
        }
    }

    LazyPanel {
        id: renameCard
        function openWith(model, row, names) { load().openWith(model, row, names) }
        sourceComponent: RenameCard {
            id: renameSheet
            objectName: "renameCard"
            onVisibleChanged: win.qaDump("rename-card")
            onCheckChanged: win.qaDump("rename-check")
            onClosed: win.focusList()
            onAccepted: (names) => {
                const m = renameSheet.model
                const r = renameSheet.row
                // Apply while the open card still holds the rows: closing first
                // could let a waiting re-sort land, and the checked lines would
                // then be matched to files in the new order.
                const err = m ? m.bulk_apply_names(r, names) : ""
                renameSheet.close()
                if (!m) return
                if (err !== "") win.alertText = err
                win.qaDump("bulk-done")
            }
        }
    }

    ConflictDialog {
        id: conflictDialog
        objectName: "conflictDialog"
        onAnswered: (choice, all) => {
            const m = win.conflictModel
            const raw = win.conflictOwnerLive(m) ? m.conflict_json() : ""
            if (raw === "?conflict") return
            if (raw === "") {
                win.conflictModel = null
                conflictDialog.close()
                return
            }
            const err = m.conflict_answer(choice, all)
            if (err === "?conflict") { win.showNextConflict(); return }
            win.conflictModel = null
            conflictDialog.close()
            if (err !== "") { win.alertText = err; win.qaDump("conflict-refused"); return }
            hints.message = qsTr("Started")
            jobTimer.start()
            win.qaDump("conflict-resolved")
        }
        onCancelled: {
            if (win.conflictOwnerLive(win.conflictModel)) win.conflictModel.conflict_cancel()
            win.conflictModel = null
            hints.message = qsTr("Cancelled — nothing was changed")
            win.qaDump("conflict-cancelled")
        }
        onClosed: {
            win.conflictModel = null
            win.focusList()
            // Run after close()/cancel() and their current handlers unwind.
            Qt.callLater(() => win.drainConflicts())
            if (win.pendingShareOpen) Qt.callLater(win.offerPendingShareOpen)
        }
    }

    ConfirmDialog {
        id: connectionRecovery
        preferCancel: true
        property string routeKey: ""
        onAccepted: {
            const key = routeKey
            Qt.callLater(() => connectPanel.showRoutes(key))
        }
        onClosed: win.focusList()
    }

    ConfirmDialog {
        id: confirm
        objectName: "confirmDialog"
        // What this confirmation is FOR. Two different questions must never
        // share one handler by accident.
        property string purpose: "trash"
        preferCancel: purpose === "share-open"
        onVisibleChanged: win.qaDump("confirm")
        onClosed: {
            if (confirm.purpose === "empty-trash" && win.emptyTrashState === "confirming")
                win.cancelEmptyTrash()
            win.shareDialogClosed()
            if (confirm.purpose === "empty-trash" && trashPanel.open) trashPanel.refocus()
            // The keyboard returns to the panel the question was asked over;
            // focusList() leaves an open panel alone on purpose.
            if (confirm.purpose === "chooser-replace") chooserFooter.focusName()
            else if (connectPanel.open) connectPanel.refocus()
            else if (settingsPanel.open) settingsPanel.refocus()
            else win.focusList()
            // A close still waiting on preferences did not ask over this
            // question; it asks now if a failure or the deadline came meanwhile.
            if (win.prefsClosing) Qt.callLater(win.prefsClose, null)
            // A late paste may be waiting for this question to release focus.
            if (win.conflictQueue.length) Qt.callLater(win.drainConflicts)
        }
        onAccepted: {
            if (confirm.purpose === "empty-trash") {
                const model = win.emptyTrashModel
                if (!model || win.emptyTrashState !== "confirming") return
                win.emptyTrashState = "running"
                win.emptyTrashProgress = qsTr("Emptying Trash…")
                const error = model.confirm_empty_trash()
                if (error !== "") win.finishEmptyTrash(model, "", error)
                return
            }
            if (confirm.purpose === "share-open") {
                win.finishShareOpen(true)
                return
            }
            if (confirm.purpose === "chooser-replace") {
                win.chooserReplaceConfirmed()
                return
            }
            if (confirm.purpose === "run" || confirm.purpose === "allow-run") {
                const model = win.pendingRunModel
                const token = win.pendingRunToken
                win.pendingRunModel = null
                win.pendingRunToken = 0
                if (!model || token <= 0) return
                const err = model.run_confirm(token, confirm.purpose === "allow-run")
                // Said as a message: the reload after a permission change
                // puts "N items" back in the status before it can be read.
                if (err !== "") win.alertText = err
                else hints.message = model.status
                win.qaDump("run")
                return
            }
            if (confirm.purpose === "bulk") {
                win.bulkApply()
                return
            }
            if (confirm.purpose === "tailnetkey") {
                const t = win.pendingTailnet
                win.startTailnetAttempt(t, win.pendingTailnetUser, true)
                win.qaDump("tailnet-trusted")
                return
            }
            if (confirm.purpose === "clouddirty") {
                // The user was told exactly how many files are unfinished
                // and chose to go anyway. Only now is force allowed.
                const cn = win.pendingCloudOff
                win.pendingCloudOff = ""
                if (cn === "") return
                // A transfer may have started while the question was open.
                if (win.refuseBusyDisconnect("cloud", cn)) return
                const e = dirModel.cloud_disconnect(cn, true)
                if (e !== "") win.alertText = e
                return
            }
            if (confirm.purpose === "closetab") {
                const i = win.pendingCloseTab
                win.pendingCloseTab = -1
                if (i < 0) return
                const m = win.tabModelAt(i)
                if (!m) return
                // Archive work has no cancel; it is only waited for.
                if (m.job_running() || m.sharing_busy) m.cancel_job()
                if (m === win.emptyTrashModel) win.cancelEmptyTrash()
                // The tab stays, showing "Stopping", until its worker has
                // actually stopped — the same wait the window close makes.
                closeTabAfterCancel.wait(m)
                win.qaDump("tab-close-confirmed")
                return
            }
            if (confirm.purpose === "close") {
                // The user chose to abandon the transfers. Cancel every one
                // and close once each worker has actually stopped; whatever
                // cleanup it manages is its own business, not promised here.
                win.runningJobModels().forEach(m => m.cancel_job())
                win.cancelEmptyTrash()
                win.closing = true
                win.qaDump("close-confirmed")
                closeAfterCancel.start()
                return
            }
            if (confirm.purpose === "closeprefs") {
                // Preferences failed or timed out, and the user chose to go
                // anyway, told what may be lost. The only way past a flush.
                confirm.purpose = "trash"
                win.prefsLossAccepted = win.prefsLossAsked
                win.prefsClosing = false
                win.qaDump("close-prefs-abandoned")
                win.qaFlush()
                Qt.quit()
                return
            }
            if (confirm.purpose === "closewait") {
                // The user chose not to wait for a stop that has not
                // finished. Their decision, made with the consequence shown.
                confirm.purpose = "trash"
                closeAfterCancel.stop()
                win.closeNow = true
                win.qaDump("close-without-waiting")
                win.qaFlush()
                Qt.quit()
                return
            }
            const model = win.deleteModel
            win.deleteModel = null
            if (!model || model !== dirModel) return
            const error = model.confirm_delete_plan()
            if (error !== "") win.alertText = error
            win.qaDump("delete-confirmed")
        }
        onRejected: {
            if (confirm.purpose === "empty-trash") {
                win.cancelEmptyTrash()
                return
            }
            if (confirm.purpose === "share-open") {
                win.finishShareOpen(false)
                return
            }
            if (confirm.purpose === "chooser-replace") {
                win.chooserAsked = null
                win.qaDump("chooser-replace-cancelled")
                return
            }
            if (confirm.purpose === "run" || confirm.purpose === "allow-run") {
                if (win.pendingRunModel) win.pendingRunModel.run_discard(win.pendingRunToken)
                win.pendingRunModel = null
                win.pendingRunToken = 0
                win.qaDump("run-cancelled")
                return
            }
            // Cancel means CANCEL. This handler used to carry a copy of the
            // accept branches, so cancelling "disconnect anyway?" force-
            // disconnected and cancelling "close this tab?" closed it —
            // exactly the opposite of what the button says.
            if (confirm.purpose === "clouddirty") {
                win.pendingCloudOff = ""
                win.qaDump("cloud-disconnect-cancelled")
                return
            }
            if (confirm.purpose === "tailnetkey") {
                // Cancel: nothing recorded, nothing connected.
                win.pendingTailnet = null
                connectPanel.showFeedback(qsTr("Not connected"), qsTr("Nothing was trusted."), false)
                hints.message = qsTr("Not connected")
                win.qaDump("tailnet-key-cancelled")
                return
            }
            if (confirm.purpose === "bulk") {
                win.bulkPattern = ""
                win.qaDump("bulk-cancelled")
                return
            }
            if (confirm.purpose === "closetab") {
                // Keep the tab AND its transfer: that is what Cancel means.
                win.pendingCloseTab = -1
                hints.message = qsTr("Transfer continues")
                win.qaDump("tab-close-cancelled")
                return
            }
            if (confirm.purpose === "close") {
                confirm.purpose = "trash"
                // Keeping the window takes back an earlier "Close anyway".
                win.prefsLossAccepted = ""
                hints.message = qsTr("Transfer continues")
                win.qaDump("close-cancelled")
                win.focusList()
                return
            }
            if (confirm.purpose === "closeprefs") {
                // Keep the window. The next close waits for jobs and saves
                // again from the start; the settings button keeps any error.
                confirm.purpose = "trash"
                win.prefsClosing = false
                win.prefsLossAccepted = ""
                win.closeNow = false
                win.closing = false
                // Neutral: the strip's notice says whether settings are
                // unsaved and goes once they save, so this never contradicts it.
                hints.message = qsTr("Window kept open — Ctrl+, for settings")
                win.qaDump("close-prefs-kept")
                win.focusList()
                return
            }
            if (confirm.purpose === "closewait") {
                confirm.purpose = "trash"
                hints.message = qsTr("Still stopping…")
                win.qaDump("close-keep-waiting")
                win.focusList()
                return
            }
            hints.message = "Cancelled — nothing was changed"
            win.cancelDeletePlan()
            win.focusList()
        }
    }

    // QA state probe. Enabled ONLY when GUST_QA_STATE names a file, so an
    // ordinary run writes nothing and has no extra surface. The harness reads
    // this instead of guessing from OCR.
    property string qaStatePath: ""
    property int qaTick: 0

    // Geometry in the probe (cursorPoint) is read when the dump is written;
    // a cursor move scrolls the list AFTER that. One settle dump shortly
    // after the last one reports where the row really ended up. QA only.
    Timer { id: qaSettle; interval: 300; onTriggered: win.qaDump("settle") }

    // Building the probe reads much of the window and serialises it, so it is
    // never done inside the signal that asked for it (a row publication can
    // emit several): qaDump only notes the tag, and one dump of the newest
    // state is written on the next turn of the event loop. Still GUI-thread
    // work, just outside the caller. `tags` lists what this dump stands for.
    property string qaPendingTag: ""
    property var qaPendingTags: []
    Timer { id: qaPending; interval: 0; onTriggered: win.qaWrite(win.qaTakePending()) }

    function qaDump(tag) {
        if (qaStatePath === "") return
        if (tag !== "settle") qaSettle.restart()
        win.qaPendingTag = tag
        // Bounded: the oldest tags drop off a long burst.
        win.qaPendingTags = win.qaPendingTags.slice(-15).concat([tag])
        if (!qaPending.running) qaPending.start()
    }
    /// The tags noted since the last write, cleared for the next one.
    function qaTakePending() {
        const p = { tag: win.qaPendingTag, tags: win.qaPendingTags }
        win.qaPendingTag = ""
        win.qaPendingTags = []
        return p
    }
    /// Write a noted dump now: the last state before the app quits, when the
    /// next turn of the event loop will not come.
    function qaFlush() {
        if (!qaPending.running) return
        qaPending.stop()
        win.qaWrite(win.qaTakePending())
    }

    function qaPoint(item, x = item.width / 2) {
        const p = item.mapToItem(null, x, item.height / 2)
        return [Math.round(p.x), Math.round(p.y)]
    }

    function qaWrite(pending) {
        const tag = pending.tag
        const upButton = navButtons.itemAt(2)
        const sharing = deviceSharing.item
        const payload = {
            tag: tag,
            tags: pending.tags,
            view: win.viewMode,
            // A file is being dragged inside the window (qa).
            dragging: (function () {
                const it = win.activePaneItem()
                const v = it && it.currentView ? it.currentView() : null
                return v ? !!v.dragActive : false
            })(),
            // The row ringed for a drag from another window, -1 if none (qa).
            dropRing: (function () {
                const it = win.activePaneItem()
                const v = it && it.currentView ? it.currentView() : null
                return v && v.platformDrop ? v.dropRow : -1
            })(),
            // The name riding under the pointer during a drag, "" if none (qa).
            dragGhost: (function () {
                const it = win.activePaneItem()
                return it && it.ghostName ? it.ghostName() : ""
            })(),
            preset: win.keyPreset,
            filterBarActive: filterBar.filterActive,
            searchBarActive: filterBar.searchActive,
            queryVisible: filterBar.shown,
            queryClearPoint: filterBar.shown ? win.qaPoint(clearButton) : null,
            contentSubmitPoint: contentSubmit.visible ? win.qaPoint(contentSubmit) : null,
            queryEditPoint: keptQuery.visible ? win.qaPoint(keptQuery) : null,
            findPending: dirModel.find_pending,
            findContent: dirModel.find_content,
            findNotice: dirModel.find_notice,
            emptyScope: dirModel.empty_scope,
            emptyActionPoint: win.currentView().emptyActionPoint(),
            pageDistance: win.currentView().pageDistance(),
            searchText: searchInput.text,
            searchFieldEdges: [win.qaPoint(searchInput, 0)[0], win.qaPoint(searchInput, searchInput.width)[0]],
            searchTextFits: searchInput.contentWidth > 0 && searchInput.contentWidth < searchInput.width,
            searchHintShown: searchHint.visible,
            finding: dirModel.finding,
            findNeedle: dirModel.findNeedle,
            tabCount: win.tabCount,
            activeTab: win.activeTab,
            tabPaths: (function () {
                let out = []
                for (let i = 0; i < win.tabCount; i++) {
                    const m = win.tabModelAt(i)
                    out.push(m ? m.location : "")
                }
                return out
            })(),
            paneCount: win.paneCount,
            activePane: win.activePane,
            activePaneModelMatches: (function () {
                const it = win.activePaneItem()
                return !!it && it.model === win.dirModel
            })(),
            presentedPaneLocations: (function () {
                const out = []
                for (let p = 0; p < win.paneCount; p++) {
                    const it = p === 0 ? paneA : paneBLoader.item
                    out.push(it && it.model ? it.model.location : "")
                }
                return out
            })(),
            paneModelBindingsMatch: (function () {
                const out = []
                for (let p = 0; p < win.paneCount; p++) {
                    const it = p === 0 ? paneA : paneBLoader.item
                    out.push(!!it && it.model === win.paneModel(p))
                }
                return out
            })(),
            paneLocations: (function () {
                let out = []
                for (let p = 0; p < win.paneCount; p++) {
                    const m = win.paneModel(p)
                    out.push(m ? m.location : "")
                }
                return out
            })(),
            paneTabs: (function () {
                let out = []
                for (let p = 0; p < win.paneCount; p++)
                    out.push(win.paneTabs(p).length)
                return out
            })(),
            quickLookOpen: quickLook.open,
            quickLookProgram: quickLook.open ? quickLook.program : "",
            quickLookHash: quickLook.hash,
            keyMapOpen: keyMapPanel.open,
            breadcrumbText: crumbs.shownText(),
            rowHeight: Tokens.rowHeight,
            // Centre of the cursor row in window coordinates, so a mouse
            // case can click a row without guessing pixel offsets.
            cursorPoint: (function () {
                const it = win.activePaneItem()
                if (!it || !it.cursorAnchor) return null
                const p = it.cursorAnchor()
                return [Math.round(p.x + Tokens.rowPaddingX * 4), Math.round(p.y - Tokens.rowHeight / 2)]
            })(),
            nameHeaderPoint: (function () {
                const it = win.activePaneItem()
                if (!it || !it.nameHeaderPoint) return null
                const p = it.nameHeaderPoint()
                return p ? [Math.round(p.x), Math.round(p.y)] : null
            })(),
            headerTexts: (function () {
                const it = win.activePaneItem()
                return it && it.headerTexts ? it.headerTexts() : []
            })(),
            keyMapRows: keyMapPanel.open ? keyMapPanel.item.rows.length : 0,
            zoom: Tokens.zoom,
            adminMode: win.adminMode,
            hintsCut: hints.cutHints(),
            quickLookCloseInside: quickLook.closeInside(),
            // How far the hint strip's bottom edge sits past the window's
            // (0 when it is fully inside; > 0 means it was pushed off).
            hintsOverflow: Math.round(hints.mapToItem(null, 0, hints.height).y - win.height),
            jobPaused: win.job ? !!win.job.paused : false,
            jobPausePoint: jobDrawer.pausePoint(),
            menuEdges: contextMenu.open ? contextMenu.horizontalEdges() : [],
            menuPoints: contextMenu.open ? contextMenu.itemPoints() : ({}),
            placePoints: sidebar.placePoints(),
            crumbPoints: crumbs.crumbPoints(),
            rowTags: (function () {
                const out = {}
                if (!dirModel) return out
                for (let i = 0; i < Math.min(dirModel.count, 60); i++) {
                    const t = dirModel.entry_tags(i)
                    if (t !== "") out[dirModel.entry_name(i)] = t
                }
                return out
            })(),
            rowPoints: (function () {
                const it = win.activePaneItem()
                return it && it.rowPoints ? it.rowPoints() : ({})
            })(),
            columnsSide: (function () {
                const it = win.activePaneItem()
                return it && it.columnsSide ? it.columnsSide() : null
            })(),
            columnsPicture: win.currentView().pictureShown ? win.currentView().pictureShown() : "",
            columnsPreviewPoints: (function () {
                const it = win.activePaneItem()
                return it && it.columnsPreviewPoints ? it.columnsPreviewPoints() : null
            })(),
            activeTabPath: win.dirModel ? win.dirModel.location : "",
            quickLookName: quickLook.info ? quickLook.info.name : "",
            quickLookKind: quickLook.info ? quickLook.info.kindWords : "",
            quickLookLines: quickLook.info && quickLook.info.lines
                            ? quickLook.info.lines.length : 0,
            quickLookNoPreview: quickLook.info && !quickLook.visual ? quickLook.info.noPreview : "",
            quickLookFacts: quickLook.info && quickLook.info.facts ? quickLook.info.facts : [],
            quickLookImage: quickLook.open ? quickLook.imageInfo() : null,
            quickLookVisual: quickLook.visual ? (quickLook.visual.image ? "image" : quickLook.visual.archive ? "archive:" + quickLook.visual.total
                             : quickLook.visual.markdown !== undefined ? "markdown"
                             : quickLook.visual.audio !== undefined ? "audio:" + quickLook.visual.audio : "why:" + quickLook.visual.why) : "",
            quickLookPage: [quickLook.page, quickLook.pages],
            quickLookVideo: quickLook.visual !== null && quickLook.visual.video === true,
            quickLookMarkdown: quickLook.visual && quickLook.visual.markdown !== undefined ? quickLook.visual.markdown : "",
            quickLookAudio: quickLook.open ? dirModel.audio_status() : "",
            audioBarPoint: quickLook.open ? quickLook.audioBarPoint() : null,
            tabDropZone: win.tabDropZone,
            paletteOpen: palette.visible,
            paletteResults: palette.visible ? palette.resultLabels() : [],
            paletteText: palette.visible ? palette.inputText() : "",
            promptOpen: prompt.visible,
            promptMode: prompt.mode,
            promptError: prompt.errorText,
            promptHint: prompt.hint,
            promptTitle: prompt.title,
            clip: dirModel.clip_summary(),
            selCount: dirModel.sel_count(),
            selSummary: dirModel.sel_summary(),
            sortPending: !!dirModel.sort_pending,
            filterPending: !!dirModel.filter_pending,
            selectionPending: !!dirModel.selection_pending,
            shownFilter: dirModel.shown_filter || "",
            hintShown: hints.displayText,
            hintKeys: hints.shownKeys,
            alertText: win.alertText,
            jobRunning: dirModel.job_running(),
            clipboardReading: dirModel.clipboard_busy(),
            jobsRunningAllTabs: win.runningJobModels().length,
            jobState: win.job ? win.job.state : "",
            jobStopping: win.job ? !!win.job.stopping : false,
            jobMessage: win.job ? win.job.message : "",
            jobRefused: win.job ? win.job.refused : 0,
            menuOpen: contextMenu.open,
            menuCurrent: contextMenu.current >= 0 && contextMenu.items[contextMenu.current]
                         ? contextMenu.items[contextMenu.current].label : "",
            menuItems: contextMenu.open
                       ? contextMenu.items.map(it => it.separator ? "-" : (it.enabled === false ? "(" + it.label + ")" : it.label))
                       : [],
            confirmOpen: confirm.visible,
            conflictOpen: conflictDialog.visible,
            live: dirModel.is_live(),
            emptyReason: dirModel.empty_reason,
            theme: Tokens.themeName,
            renderer: win.GraphicsInfo.api === GraphicsInfo.Software ? "software" : "hardware",
            themeBackground: "" + Tokens.background,
            themeRevision: Tokens.tokens.revision,
            interrupted: interruptedNotice.items.map(i => i.text),
            liveHold: win.liveHold,
            canBack: win.canBack,
            paneView: win.activePane === 1 ? win.paneBView : win.paneAView,
            canForward: win.canForward,
            chooserMode: chooserBar.mode,
            chooserError: chooserBar.error,
            chooserLabel: chooserBar.primaryLabel,
            chooserCanAccept: chooserBar.canAccept,
            chooserBusy: win.chooserBusy,
            chooserAnswered: win.chooserAnswered,
            chooserTarget: win.chooserTarget,
            chooserName: chooserFooter.name,
            chooserFilter: chooserFooter.filterIndex,
            chooserPoints: chooserBar.active
                ? Object.assign(chooserBar.points(), chooserFooter.points()) : null,
            settingsOpen: settingsPanel.open,
            settingsPoints: settingsPanel.open ? { close: win.qaPoint(settingsPanel.closeButton) } : {},
            settingsOptionPoints: settingsPanel.open ? settingsPanel.visibleOptionPoints() : {},
            settingsScrollY: settingsPanel.scrollY,
            trashOpen: trashPanel.open,
            recentOpen: recentPanel.open,
            everywhereOpen: everywherePanel.open,
            everywhereText: everywherePanel.open ? everywherePanel.item.text : "",
            everywhereResults: everywherePanel.open ? everywherePanel.item.resultNames().slice(0, 12) : [],
            everywhereCurrent: everywherePanel.open ? everywherePanel.item.current : -1,
            everywhereSettled: everywherePanel.open && everywherePanel.item.settled && !everywherePanel.item.answer.reading,
            everywhereStatus: everywherePanel.open ? everywherePanel.item.statusText() : "",
            deleteTotal: dirModel.delete_total,
            recentItems: recentPanel.item ? recentPanel.item.items.slice(0, 5).map(i => i.name + "|" + i.folder) : [],
            trashItems: trashPanel.items.map(i => i.shown + "|" + i.from),
            trashError: trashPanel.error,
            trashStatus: trashPanel.statusText,
            emptyTrashResult: trashPanel.operationResult,
            emptyTrashState: win.emptyTrashState,
            trashEmptyPoint: trashPanel.open ? trashPanel.emptyPoint() : null,
            settings: settingsPanel.s,
            prefsReady: win.prefsReady,
            prefsPending: win.prefsPending,
            prefsError: win.prefsError,
            prefsRevision: win.prefsRevision,
            prefsSavedRevision: win.prefsSavedRevision,
            prefsStatus: win.prefsStatus,
            prefsStarted: win.prefsStarted,
            prefsClosing: win.prefsClosing,
            prefsCloseTarget: win.prefsCloseTarget,
            prefsLossAccepted: win.prefsLossAccepted !== "",
            settingsStatusText: settingsPanel.statusText,
            settingsBusyKey: settingsPanel.busyKey,
            keyPreset: win.keyPreset,
            sidebarVisible: win.sidebarVisible,
            sidebarWidth: sidebar.width, sidebarCompact: sidebar.compact,
            browse: win.browse, browseWidth: win.browseWidth, look: win.shownLook,
            density: Tokens.density,
            spacingScale: Tokens.spacingScale,
            fontBody: Tokens.fontBody, screenHeight: Tokens.screenHeight,
            bookmarks: win.bookmarkList.map(b => b.label + "=" + b.path),
            bookmarkAvailability: win.bookmarkList.map(b => b.exists === undefined ? null : b.exists),
            jobState: win.job ? win.job.state : "",
            jobBytes: win.job ? (win.job.bytes_text || "") : "",
            jobSpeed: win.job ? (win.job.speed || "") : "",
            jobEta: win.job ? (win.job.eta || "") : "",
            conflictName: conflictDialog.clash ? conflictDialog.clash.name : "",
            permissionsOpen: permissionsDialog.open,
            permissions: permissionsDialog.open ? permissionsDialog.item.qaState() : null,
            permissionsPoints: permissionsDialog.open && permissionsDialog.item.ready ? permissionsDialog.item.points() : null,
            renameCardOpen: renameCard.open,
            renameCardBad: renameCard.open ? renameCard.item.badLines() : 0,
            renameCardOk: renameCard.open ? renameCard.item.check.ok : false,
            renameCardSummary: renameCard.open ? renameCard.item.check.summary : "",
            renameCardPoints: renameCard.open ? renameCard.item.buttonPoints() : ({}),
            conflictCanMerge: !!(conflictDialog.clash && conflictDialog.clash.canMerge),
            conflictFocus: conflictDialog.focusedChoice(),
            conflictPoints: conflictDialog.visible ? conflictDialog.buttonPoints() : ({}),
            devices: win.deviceList.map((x) => x.label + "|" + x.state),
            connectedPlaces: win.connectedPlaces.map(p => p.name),
            lostPlaces: win.lostPlaces,
            connectionRecoveryOpen: connectionRecovery.visible,
            connectionRecoveryButtons: connectionRecovery.buttonCenters(),
            connectRouteKey: connectPanel.routeKey,
            connectRows: connectPanel.rows,
            connectSelection: connectPanel.selectionKey,
            connectOpen: connectPanel.open,
            connectFeedbackTitle: connectPanel.statusTitle,
            connectFeedbackBody: connectPanel.statusBody,
            connectBusy: connectPanel.busy,
            connectPoints: connectPanel.open ? connectPanel.buttonPoints() : ({}),
            sharingOpen: deviceSharing.open,
            sharingBusy: sharing ? sharing.busy : false,
            sharingChecking: sharing ? sharing.checking : false,
            sharingMessage: sharing ? sharing.message : "",
            sharingFailed: sharing ? sharing.failed : false,
            sharingState: sharing ? sharing.state : {},
            sharingPoints: deviceSharing.open ? sharing.buttonPoints() : ({}),
            sharingConfirmOpen: deviceSharing.open && sharing.folderConfirmationOpen,
            sharingConfirmTitle: sharing ? sharing.folderConfirmationTitle : "",
            sharingConfirmBody: sharing ? sharing.folderConfirmationBody : "",
            sharingFocus: sharing ? sharing.focusedButton : "closeDeviceSharing",
            sharingHelpOpen: sharing ? sharing.helpOpen : false,
            sharingOnly: sharing ? sharing.only : "",
            sharingTitle: sharing ? sharing.preferredDevice : "",
            sharingLastAction: sharing ? sharing.lastAction : "",
            sharingInboxButton: deviceSharing.open && sharing.inboxTouched,
            windowWidth: win.width,
            windowHeight: win.height,
            places: win.placesInfo,
            tabCenters: win.tabCenters(),
            visibleTabLabels: win.visibleTabLabels(),
            tabDisclosure: tabPathTip.visible && tabPathTip.tab ? {
                path: tabPathTip.text, accessibleName: tabPathTip.tab.Accessible.name,
                truncated: tabPathTip.tab.caption.truncated,
                center: win.qaPoint(tabPathTip),
                right: tabPathTip.x + tabPathTip.width, left: tabPathTip.x,
                top: tabStrip.y + tabPathTip.y, bottom: tabStrip.y + tabPathTip.y + tabPathTip.height,
                atEnd: tabPathTip.atEnd
            } : null,
            confirmTitle: confirm.title,
            confirmBody: confirm.body,
            confirmButtons: confirm.visible ? confirm.buttonCenters() : null,
            confirmIsDangerous: confirm.dangerous,
            hintStatus: hints.message !== "" ? hints.message : hints.status,
            hintAlert: hints.alert,
            notice: dirModel.notice,
            undoLabel: dirModel.undo_label(),
            // Which item holds the keyboard: "listFocus" is the window's key
            // handler; anything else means arrow keys go somewhere else.
            focusOwner: win.activeFocusItem
                        ? (win.activeFocusItem.objectName !== "" ? win.activeFocusItem.objectName
                                                                 : String(win.activeFocusItem))
                        : "",
            listScroll: (function () {
                const it = win.activePaneItem()
                return it && it.scrollTop ? it.scrollTop() : -1
            })(),
            scrollbar: win.currentView().scrollbarMetrics ? win.currentView().scrollbarMetrics() : {},
            columnsGutterX: win.currentView().bandGutterX ? win.currentView().bandGutterX() : null,
            modifiedLabels: win.currentView().modifiedLabels ? win.currentView().modifiedLabels() : {},
            iconFont: Icons.family,
            icons: (function () {
                const it = win.activePaneItem()
                return it && it.iconInfo ? it.iconInfo() : []
            })(),
            sortButtonPoint: win.qaPoint(viewButton),
            quiet: win.quiet,
            look: win.shownLook,
            chosen: { count: win.chosenCount, name: win.chosenName },
            selectionBar: selectionBar.points(),
            toast: toast.open ? toast.shown : "",
            toastPoint: toast.actionPoint(),
            navButtonSize: [upButton.width, upButton.height],
            toolbarPoints: {
                sidebar: sidebar.togglePoint(),
                back: win.qaPoint(navButtons.itemAt(0)), forward: win.qaPoint(navButtons.itemAt(1)),
                up: win.qaPoint(upButton),
                upEnd: win.qaPoint(upButton, upButton.width),
                view: win.qaPoint(viewButton), browse: win.qaPoint(browseButton),
                filter: filterButton.visible ? win.qaPoint(filterButton) : null,
                pin: pinHere.visible ? win.qaPoint(pinHere) : null,
                newFolder: newFolderButton.visible ? win.qaPoint(newFolderButton) : null,
                more: win.qaPoint(moreButton), search: win.qaPoint(searchButton),
                searchStart: win.qaPoint(searchButton, 0),
                moreEnd: win.qaPoint(moreButton, moreButton.width),
                pathStart: win.qaPoint(crumbs, 0), pathEnd: win.qaPoint(crumbs, crumbs.width)
            },
            model: JSON.parse(dirModel.state_json())
        }
        qaWriter.write(qaStatePath, JSON.stringify(payload, null, 2))
    }

    // A cancelled job must stop and clean up its staging file before its
    // tab disappears: the tab's model owns the job, so removing it early
    // would drop the work while a slow drive or remote call still holds
    // files open. No deadline — the stop takes as long as the call does.
    // Tracked by model, not index, because tabs can open and close while
    // this waits.
    Timer {
        id: closeTabAfterCancel
        interval: 150
        repeat: true
        property var models: []
        function wait(m) {
            if (models.indexOf(m) < 0) models = models.concat([m])
            start()
        }
        onTriggered: {
            // Avoid per-tick closures here: Qt 6.4's ARM64 JIT can leave
            // invalid GC roots while creating their call contexts.
            const done = []
            const pending = []
            for (let i = 0; i < models.length; i++) {
                const m = models[i]
                if (!m.job_running() && !m.archive_running()
                        && !m.permissions_running() && !m.sharing_busy && !m.trash_busy)
                    done.push(m)
                else
                    pending.push(m)
            }
            models = pending
            if (models.length === 0) stop()
            // Off the waiting list first, so closeTab removes it for real.
            for (const m of done) {
                for (let i = 0; i < tabList.count; i++) {
                    if (win.tabModelAt(i) === m) { win.closeTab(i); break }
                }
            }
        }
    }

    QaWriter { id: qaWriter }

    // Anything that can change what the user sees re-dumps the state.
    Connections {
        target: dirModel
        function onLocationChanged() {
            if (hints.message.startsWith("Selected ") || hints.message.startsWith("No file starting"))
                hints.message = ""
            win.refreshTabLabels()
            // A tab's view follows the location it is showing.
            if (win.activeTab >= 0) win.tabViews[win.activeTab] = win.tabLook(win.activeTab)
            // Adopt this location's remembered view before anything else
            // reacts to the new folder.
            win.applyRememberedView()
            win.qaDump("location")
        }
        function onCountChanged()    { win.qaDump("count") }
        function onCursorChanged()   { win.qaDump("cursor") }
        function onFilterChanged()   { win.qaDump("filter") }
        function onStatusChanged()   { win.qaDump("status") }
        function onSettledChanged()  { win.qaDump("settled") }
        function onMeta_revChanged() { win.qaDump("row-details") }
        function onShow_hiddenChanged() { win.qaDump("hidden") }
    }

    Connections {
        target: win.qaStatePath === "" ? null : dirModel
        function onThumbnail_pass_finished() { win.qaDump("thumbnail-pass-finished") }
    }

    // A theme switch repaints everything by itself; record it for QA.
    Connections {
        target: Tokens.tokens
        function onRevisionChanged() { win.qaDump("theme") }
    }

    onActiveFocusItemChanged: if (win.chooserMode !== "") win.qaDump("chooser-focus")

    Component.onCompleted: {
        // A dialog's size, for when no compositor rule sets one (a rule wins,
        // it resizes the window after this). Omarchy's floating windows are
        // this size, so a dialog looks the same with and without the rule.
        win.chooserMode = dirModel.chooser_mode()
        if (win.chooserMode !== "") {
            win.width = 875
            win.height = 600
        }
        // The model does not list anything until it is told to: construction
        // must not do I/O. This is the one explicit kick at startup — or the
        // first restored tab, when Settings asks for last time's tabs.
        // Preferences are normally loaded before the window exists; if not,
        // the folder lists now and they apply when they arrive, with one more
        // listing for its remembered sort if the user has not touched it.
        dirModel.preferences_subscribe()
        win.prefsTick += 1
        win.prefsLaunch = { token: dirModel.location_token(), view: win.viewMode, hidden: dirModel.show_hidden,
                            filter: dirModel.filter, cursor: dirModel.cursor, selected: dirModel.sel_count(),
                            sortField: dirModel.sort_field, ascending: dirModel.sort_ascending }
        if (win.prefsReady) win.startWithPrefs(true)
        else dirModel.reload()
        // `gust /no/such/file` opened somewhere else: say so, once.
        const startupNotice = dirModel.startup_notice()
        if (startupNotice !== "") win.alertText = startupNotice
        // After a crash, say what was interrupted — read once, here.
        if (win.chooserMode === "")
            try { interruptedNotice.items = JSON.parse(dirModel.interrupted_jobs()) } catch (e) {}
        // A local read of the kernel's own view: no daemon, no network.
        dirModel.request_devices()
        dirModel.watch_devices()
        win.refreshPlaces()
        win.refreshBookmarks()
        chooserBar.mode = dirModel.chooser_mode()
        if (chooserBar.active) {
            chooserBar.title = dirModel.chooser_title()
            chooserBar.acceptLabel = dirModel.chooser_accept_label()
            chooserFooter.name = dirModel.chooser_name()
            chooserFooter.fileCount = dirModel.chooser_file_count()
            try { chooserFooter.filters = JSON.parse(dirModel.chooser_filter_names()) } catch (e) {}
            chooserFooter.filterIndex = dirModel.chooser_filter_index()
            win.title = Qt.binding(() => (chooserBar.title || qsTr("Choose")) + " — Gust")
            win.refreshChooserTarget()
            if (win.chooserMode === "save") Qt.callLater(chooserFooter.focusName)
        }
        qaStatePath = qaWriter.env_path("GUST_QA_STATE")
        // Started by a tab detach: take the view it had, then tell the
        // window it came from that this one is on screen.
        const hv = dirModel.handoff_view()
        if (hv !== "") win.setView(hv)
        Qt.callLater(() => dirModel.signal_ready())
        console.log("GUST_READY location=" + dirModel.location
                    + " count=" + dirModel.count
                    + " theme=" + Tokens.themeName)
        win.focusList()
        qaDump("ready")
    }
}
