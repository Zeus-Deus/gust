import QtQuick
import com.gust.app

// Clickable breadcrumbs. Keeps context while navigating.
Item {
    id: root
    required property var model
    signal pathChosen(string path)
    signal jumpRequested()
    signal dragHover(string text)
    signal dragLanded(var model, string err)

    /// Centre of each crumb by its path, in window coordinates (qa).
    function crumbPoints() {
        const out = {}
        for (let i = 0; i < crumbRow.children.length; i++) {
            const d = crumbRow.children[i]
            if (!d.crumbPath || !d.included) continue
            const p = d.mapToItem(null, d.crumbCenter, d.height / 2)
            out[d.crumbPath] = [Math.round(p.x), Math.round(p.y)]
        }
        return out
    }

    // BOTH dimensions must be declared. An Item defaults to zero width, and a
    // zero-width item inside a Row simply does not appear — the crumbs existed
    // but were invisible until implicitWidth was bound to the content.
    implicitHeight: Tokens.controlHeight
    implicitWidth: crumbRow.implicitWidth
    // A path too long for the bar keeps its END in view (where the user
    // is), marks the cut, and never draws over the buttons beside it.
    readonly property bool overflowing: crumbRow.implicitWidth > width + 1
    clip: overflowing

    /// What the path bar shows, as text, for tests: visible separators and
    /// crumb labels in order, space-separated.
    function shownText() {
        const out = overflowing ? ["…"] : []
        for (let i = 0; i < crumbRow.children.length; i++) {
            const d = crumbRow.children[i]
            if (!d.crumbLabel || !d.included) continue
            if (d.sepShown) out.push("/")
            out.push(d.crumbLabel)
        }
        return out.join(" ")
    }

    MouseArea {
        x: crumbRow.implicitWidth
        width: Math.max(0, root.width - x)
        height: root.height
        cursorShape: Qt.IBeamCursor
        onClicked: root.jumpRequested()
    }

    Row {
        id: crumbRow
        // Keep the longest suffix of whole crumbs that fits. The last
        // crumb alone may elide, and its layout slot stays at natural width
        // so measuring the path never depends on which labels fit.
        readonly property real firstX: {
            if (!root.overflowing) return 0
            const limit = implicitWidth - root.width + cut.width
            let first = 0
            for (let i = rep.count - 1; i >= 0; --i) {
                const item = rep.itemAt(i)
                if (!item || (i < rep.count - 1 && item.x < limit)) break
                first = item.x
            }
            return first
        }
        x: root.overflowing ? cut.width - firstX : 0
        anchors.verticalCenter: parent.verticalCenter
        spacing: 0

        Repeater {
            id: rep
            // `revision` is read so this re-evaluates on every navigation
            // AND whenever the pane hands over a different model.
            model: (root.revision, root.model) ? root.model.breadcrumbs() : []

            delegate: Row {
                id: crumb
                spacing: 0
                readonly property bool included: x >= crumbRow.firstX
                readonly property real separator: sep.visible ? sep.implicitWidth : 0
                width: separator + crumbText.implicitWidth + Tokens.spaceLg
                // Keep the measured slot in the Row, but never let a hidden
                // ancestor accept clicks, drops or accessibility actions.
                opacity: included ? 1 : 0
                enabled: included
                readonly property bool sepShown: sep.visible
                readonly property string crumbLabel: crumbText.text
                // Each crumb is "path\tlabel" (a mounted place is named by
                // what it is, not by its mount path).
                readonly property string crumbPath: modelData.split("\t")[0]
                readonly property string crumbName: modelData.split("\t").slice(1).join("\t")
                readonly property real crumbCenter: crumbBox.x + crumbBox.width / 2
                Text {
                    textFormat: Text.PlainText
                    id: sep
                    // The root crumb is itself "/", so the crumb after it
                    // needs no separator ("/ tmp", not "/ / tmp"). A place's
                    // name is not a separator: "nas / Shared".
                    visible: index > 1 || (index === 1 && root.fromPlace)
                    text: "/"
                    color: Tokens.foregroundDim
                    font.family: Tokens.fontFamily
                    font.pixelSize: Tokens.fontBody
                    anchors.verticalCenter: parent.verticalCenter
                }
                Rectangle {
                    id: crumbBox
                    width: root.overflowing && index === rep.count - 1
                           ? Math.max(0, Math.min(crumb.width, root.width - cut.width) - crumb.separator)
                           : crumb.width - crumb.separator
                    height: Math.max(0, root.height - Tokens.spaceSm)
                    color: hover.hovered ? Tokens.withAlpha(Tokens.foreground, 0.08) : "transparent"
                    radius: Tokens.radius

                    HoverHandler { id: hover }

                    Text {
                        textFormat: Text.PlainText
                        id: crumbText
                        objectName: "crumbLabel"
                        anchors.centerIn: parent
                        width: Math.max(0, parent.width - Tokens.spaceLg)
                        elide: Text.ElideMiddle
                        // Last crumb is the current folder: brighter, bolder.
                        text: crumbName
                        color: index === rep.count - 1 ? Tokens.foregroundBright : Tokens.foreground
                        font.family: Tokens.fontFamily
                        font.pixelSize: Tokens.fontBody
                        font.bold: index === rep.count - 1
                    }

                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.pathChosen(crumbPath)
                    }

                    // Drop onto a crumb: into that parent folder.
                    DragTarget {
                        objectName: "crumbDrop"
                        receiver: root.model
                        anchors.fill: parent
                        path: crumb.included ? crumbPath : ""
                        onHover: (t) => root.dragHover(t)
                        onLanded: (m, e) => root.dragLanded(m, e)
                    }

                    Accessible.role: Accessible.Button
                    Accessible.name: qsTr("Go to %1").arg(crumbName)
                    Accessible.ignored: !crumb.included
                    Accessible.onPressAction: if (crumb.included) root.pathChosen(crumbPath)
                }
            }
        }
    }

    // The ellipsis stands for omitted parents. Up still goes there.
    Rectangle {
        id: cut
        objectName: "crumbCutBox"
        visible: root.overflowing
        anchors.left: parent.left
        width: cutMark.implicitWidth + Tokens.spaceLg
        height: parent.height
        color: Tokens.barBackground
        Text {
            id: cutMark
            objectName: "crumbCut"
            textFormat: Text.PlainText
            anchors.centerIn: parent
            text: "…"
            color: Tokens.foregroundDim
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontBody
        }
        // A crumb hidden under the mark must not take its click.
        MouseArea { anchors.fill: parent }
    }

    // Rebuild when the location changes. Assigning rep.model here would
    // DESTROY the binding below and freeze the crumbs on whichever model was
    // current at the time — switching panes swaps the model without a
    // locationChanged, and the crumbs kept the other pane's path.
    property int revision: 0
    /// The first crumb is a place's name, not "/": the crumb after it needs
    /// a separator ("nas / Shared").
    readonly property bool fromPlace: {
        const m = rep.model
        return m && m.length > 0 && m[0].split("\t").slice(1).join("\t") !== "/"
    }
    Connections {
        target: root.model
        function onLocationChanged() { root.revision++ }
    }
    onModelChanged: root.revision++
}
