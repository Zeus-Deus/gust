import QtQuick
import com.gust.app

// One delay per view. A recycled delegate or a scroll must never disclose
// a previous file's name, or intercept a click on the item below the tip.
Item {
    id: root
    anchors.fill: parent
    enabled: false
    z: 6
    property Text target: null
    function hover(label, entered) {
        if (!entered && label !== target) return
        dismiss()
        if (!entered || !label.truncated) return
        target = label
        delay.start()
    }
    function dismiss() {
        delay.stop()
        target = null
    }
    onWidthChanged: dismiss()
    onHeightChanged: dismiss()
    onVisibleChanged: if (!visible) dismiss()

    Timer {
        id: delay
        interval: 600
        onTriggered: {
            const label = root.target
            if (!label || !label.visible || !label.truncated) return
            const p = label.mapToItem(root, 0, 0)
            card.x = Math.round(Math.max(0, Math.min(p.x - Tokens.spaceLg, root.width - card.width)))
            const below = p.y + label.height + Tokens.spaceSm
            card.y = Math.round(below + card.height <= root.height ? below
                                : Math.max(0, p.y - Tokens.spaceSm - card.height))
            card.visible = true
        }
    }

    Rectangle {
        id: card
        objectName: "fileNameTip"
        visible: false
        width: Math.min(root.width, fullName.implicitWidth + Tokens.spaceLg * 2)
        height: Math.min(root.height, fullName.implicitHeight + Tokens.spaceSm * 2)
        clip: true
        color: Tokens.menuBackground
        border.width: Tokens.borderWidth
        border.color: Tokens.withAlpha(Tokens.border, Tokens.borderAlpha)
        radius: Tokens.radius
        Text {
            id: fullName
            textFormat: Text.PlainText
            text: root.target ? root.target.text : ""
            onTextChanged: card.visible = false
            x: Tokens.spaceLg
            y: Tokens.spaceSm
            width: Math.max(0, parent.width - Tokens.spaceLg * 2)
            wrapMode: Text.Wrap
            color: Tokens.foregroundBright
            font.family: Tokens.fontFamily
            font.pixelSize: Tokens.fontBody
        }
    }
}
