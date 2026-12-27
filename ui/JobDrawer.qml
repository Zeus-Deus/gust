import QtQuick
import com.gust.app

// Activity drawer: what is running, how far along, and how to stop it.
//
// The plan's rule is that a window close must not silently abandon pending
// transfers, so this stays visible until the job resolves and reports the
// outcome in words — including a partial one.
Rectangle {
    id: root

    property var model: null
    // Parsed snapshot from DirModel.poll_job().
    property var job: null
    property bool active: job !== null && job !== undefined

    signal requestCancel()
    signal requestPause()
    signal requestResume()

    /// Where the Pause/Resume button is, in window coordinates (qa).
    function pausePoint() {
        if (!pauseButton.visible) return null
        const p = pauseButton.mapToItem(null, pauseButton.width / 2, pauseButton.height / 2)
        return [Math.round(p.x), Math.round(p.y)]
    }
    readonly property bool paused: active && !!job.paused
    readonly property bool writingToDisk: active && !!job.writing_to_disk
    readonly property bool itemProgress: active && (!!job.item_progress || job.bytes_total <= 0)

    property var stopHint: null
    readonly property bool stopHintInCard: !!stopHint && stopHint.strip.displayText !== stopHint.text

    function showStopHint(owner, strip, text) {
        stopHint = { owner, strip, text }
        strip.message = text
        stopHintTimeout.restart()
    }

    function clearStopHint() {
        if (!stopHint) return
        const hint = stopHint
        stopHintTimeout.stop()
        // Disarm before removing the prompt from either surface.
        if (hint.owner)
            hint.owner.job_stop_shortcut(false)
        stopHint = null
        if (hint.strip.message === hint.text)
            hint.strip.message = ""
    }

    onModelChanged: clearStopHint()
    onJobChanged: {
        if (!job || (job.state !== "Planned" && job.state !== "Running"))
            clearStopHint()
    }
    Connections {
        target: root.stopHint ? root.stopHint.strip : null
        function onMessageChanged() {
            if (root.stopHint && root.stopHint.strip.message !== root.stopHint.text)
                root.clearStopHint()
        }
    }
    Timer {
        id: stopHintTimeout
        interval: 2000
        onTriggered: root.clearStopHint()
    }

    // When the stop was asked for. A stop waits for the read or write in
    // flight, which on a dropped connection can take many seconds; counting
    // the wait shows the card is alive without promising when it ends.
    property real stoppingSince: 0
    readonly property bool stopping: active && !!job.stopping
    onStoppingChanged: stoppingSince = stopping ? Date.now() : 0
    /// Whole seconds waited so far. Re-read on every poll, since each poll
    /// replaces `job`.
    readonly property int stoppingFor: {
        if (!root.stopping || root.stoppingSince <= 0 || !root.job)
            return 0
        return Math.floor((Date.now() - root.stoppingSince) / 1000)
    }

    // At once, so a hint shown as the card opens is there to read.
    visible: height > 0 || active || stopHintInCard
    Behavior on height {
        enabled: !root.stopHintInCard
        NumberAnimation { duration: Tokens.animFast }
    }

    color: Tokens.backgroundDark
    clip: true
    Rectangle {
        width: parent.width
        height: Tokens.borderWidth
        color: Tokens.line
    }

    /// The job's state in words, as a BINDING for the same reason as
    /// stateColour: a function call would freeze at the first state.
    readonly property string stateText: {
        if (!root.active)
            return ""
        if (root.job.stopping)
            return qsTr("Stopping")
        if (root.writingToDisk)
            return qsTr("Writing to disk…")
        if (root.job.paused)
            return qsTr("Paused")
        switch (root.job.state) {
        case "Running":   return qsTr("Working")
        case "Confirmed": return qsTr("Done")
        case "Cancelled": return qsTr("Cancelled")
        case "Conflict":  return qsTr("Needs a decision")
        case "Failed":    return qsTr("Problem")
        default:          return root.job.state
        }
    }


    /// The colour for the job's current state, as a BINDING. It was a
    /// function call, which QML evaluates once — so a job that later failed
    /// or was cancelled kept the colour it had when the drawer appeared.
    readonly property color stateColour: {
        if (!root.active)
            return Tokens.foregroundDim
        if (root.job.stopping || root.job.paused)
            return Tokens.warn
        switch (root.job.state) {
        case "Confirmed": return Tokens.ok
        case "Failed":
        case "Conflict":  return Tokens.danger
        case "Cancelled": return Tokens.warn
        default:          return Tokens.accent
        }
    }


    // One line of facts and a bar. The height follows the content, so a
    // larger font or spacing scale can never clip the detail line.
    height: active || stopHintInCard ? body.implicitHeight + Tokens.px(10) + Tokens.px(14) : 0

    Column {
        id: body
        x: Tokens.px(22)
        y: Tokens.px(10)
        width: parent.width - x * 2
        spacing: Tokens.px(8)

        Item {
            width: parent.width
            height: Math.max(Tokens.controlHeight, stateText.implicitHeight)

            Text {
                textFormat: Text.PlainText
                id: stateText
                objectName: "jobPhase"
                anchors.verticalCenter: parent.verticalCenter
                text: root.stateText
                color: root.stateColour
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
                font.weight: Font.DemiBold
                width: {
                    const base = Math.round(96 * Tokens.spacingScale)
                    if (root.writingToDisk && !root.stopping)
                        return Math.max(base, Math.min(implicitWidth, detailText.x - Tokens.spaceLg))
                    return base
                }
                elide: Text.ElideRight
            }

            Text {
                textFormat: Text.PlainText
                id: messageText
                objectName: "jobMessage"
                anchors.left: stateText.right
                anchors.leftMargin: root.writingToDisk && !root.stopping ? Tokens.spaceSm : 0
                anchors.right: detailText.left
                anchors.rightMargin: Tokens.spaceLg
                anchors.verticalCenter: parent.verticalCenter
                // While stopping, say what it is waiting for. The stop is
                // REQUESTED, not done: the read or write in flight has to
                // return first, from a slow drive or a remote place that
                // stopped answering. Nothing is promised about the
                // unfinished item: a remote place may keep its temporary
                // files. A card that still said "Copying…" invited a second
                // Cancel; one that said "Cancelled" would be a lie.
                text: !root.active ? ""
                      : root.stopping ? qsTr("Waiting for the drive to answer…")
                      : root.job.message
                color: Tokens.foreground
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
                elide: Text.ElideMiddle
            }

            // Bytes · speed · time left — the facts that answer "how long?".
            Text {
                textFormat: Text.PlainText
                id: detailText
                objectName: "jobDetail"
                anchors.right: pauseButton.visible ? pauseButton.left : (cancelButton.visible ? cancelButton.left : parent.right)
                anchors.rightMargin: cancelButton.visible ? Tokens.spaceMd : 0
                anchors.verticalCenter: parent.verticalCenter
                text: {
                    if (!root.active)
                        return ""
                    var parts = []
                    if (root.stopping)
                        return root.stoppingFor >= 2 ? qsTr("waiting %1 s").arg(root.stoppingFor) : ""
                    if (root.writingToDisk)
                        return ""
                    if (!root.itemProgress && root.job.bytes_text && root.job.state === "Running")
                        parts.push(root.job.bytes_text)
                    else if (root.job.total > 0)
                        parts.push(qsTr("%1 / %2 items")
                                   .arg(Number(root.job.done).toLocaleString(Qt.locale(), "f", 0))
                                   .arg(Number(root.job.total).toLocaleString(Qt.locale(), "f", 0)))
                    if (root.job.paused) {
                        parts.push(qsTr("paused"))
                        return parts.join("  ·  ")
                    }
                    if (root.job.speed) parts.push(root.job.speed)
                    if (root.job.eta) parts.push(root.job.eta)
                    if (root.job.refused > 0)
                        parts.push(root.job.refused + qsTr(" could not be handled"))
                    return parts.join("  ·  ")
                }
                color: Tokens.foregroundDim
                font.family: Tokens.fontFamily
                font.pixelSize: Tokens.fontSmall
            }

            // Pause holds the copy between blocks; nothing is undone, and
            // Cancel still works while paused.
            PushButton {
                id: pauseButton
                objectName: "jobPause"
                anchors.right: cancelButton.left
                anchors.rightMargin: Tokens.px(6)
                anchors.verticalCenter: parent.verticalCenter
                visible: cancelButton.visible
                icon: root.paused ? "play" : "pause"
                label: root.paused ? qsTr("Resume") : qsTr("Pause")
                onClicked: root.paused ? root.requestResume() : root.requestPause()
            }
            PushButton {
                id: cancelButton
                objectName: "jobCancel"
                anchors.right: parent.right
                anchors.rightMargin: -Tokens.px(8)
                anchors.verticalCenter: parent.verticalCenter
                visible: root.active && root.job.state === "Running" && !root.job.stopping
                icon: "close"
                label: qsTr("Cancel")
                onClicked: root.requestCancel()
            }
        }

        // Progress track. An unknown total shows no fake percentage.
        Rectangle {
            width: parent.width
            height: Tokens.px(5)
            opacity: root.writingToDisk ? 0 : 1
            color: Tokens.line
            radius: Tokens.radius

            Rectangle {
                objectName: "jobProgressFill"
                visible: !root.writingToDisk
                height: parent.height
                radius: parent.radius
                color: root.stateColour
                width: {
                    if (!root.active || (root.job.total <= 0 && root.job.bytes_total <= 0))
                        return 0
                    // Item counts track transfers with entries that take no bytes.
                    // After a transfer ends, they show how many items landed.
                    var running = root.job.state === "Running"
                    var f = running && !root.itemProgress
                            ? root.job.bytes_done / root.job.bytes_total
                            : (root.job.total > 0 ? root.job.done / root.job.total : 0)
                    f = Math.max(0, Math.min(1, f))
                    // A started job shows a visible sliver rather than
                    // nothing, so "queued" never looks like "stuck".
                    return Math.max(f > 0 ? Tokens.spaceSm : 0, f * parent.width)
                }
                Behavior on width { NumberAnimation { duration: Tokens.animFast } }
            }
        }

        Text {
            textFormat: Text.PlainText
            objectName: "jobStopHint"
            visible: root.stopHintInCard
            width: parent.width
            text: root.stopHint ? root.stopHint.text : ""
            wrapMode: Text.Wrap
            color: Tokens.foreground
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontSmall
        }
    }
}
