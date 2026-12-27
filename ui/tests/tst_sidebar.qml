import QtQuick
import QtTest
import com.gust.app

TestCase {
    id: test
    name: "SidebarSelection"
    width: 240
    height: 900
    visible: true
    when: windowShown

    QtObject {
        id: firstTab
        property string home_path: "/home/test"
        property string location: home_path
    }
    QtObject {
        id: secondTab
        property string home_path: "/home/test"
        property string location: "/run/gust/test-server/Documents"
    }
    Sidebar {
        id: sidebar
        anchors.fill: parent
        model: firstTab
    }
    SignalSpy { id: placeSpy; target: sidebar; signalName: "placeChosen" }
    SignalSpy { id: remoteSpy; target: sidebar; signalName: "remoteChosen" }
    SignalSpy { id: deviceSpy; target: sidebar; signalName: "deviceChosen" }
    SignalSpy { id: connectSpy; target: sidebar; signalName: "connectChosen" }
    SignalSpy { id: widthSpy; target: sidebar; signalName: "widthDragged" }
    SignalSpy { id: resetSpy; target: sidebar; signalName: "widthReset" }
    SignalSpy { id: phoneSpy; target: sidebar; signalName: "phoneChosen" }

    function init() {
        sidebar.model = firstTab
        firstTab.location = firstTab.home_path
        sidebar.activePanel = ""
        sidebar.bookmarks = [{label: "Documents", path: "/home/test/Documents", exists: true},
                             {label: "Projects", path: "/home/test/Projects", exists: true}]
        sidebar.devices = [{name: "USB", label: "USB", state: "mounted", path: "/dev/test-usb",
                            mountPoint: "/media/usb", mounted: true, revision: 42}]
        sidebar.remotePlaces = [{name: "test-server", kind: "ssh", path: "/run/gust/test-server", lost: false},
                                {name: "nested", kind: "ssh", path: "/run/gust/test-server/nested", lost: false}]
        // Let repeaters and the rail layout settle before using click coordinates.
        waitForRendering(sidebar)
        placeSpy.clear()
        remoteSpy.clear()
        deviceSpy.clear()
        phoneSpy.clear()
        connectSpy.clear()
        widthSpy.clear()
        resetSpy.clear()
    }

    function row(key) { return findChild(sidebar, "sidebar:" + key) }
    function test_connect_stays_beside_the_devices_heading() {
        const button = findChild(sidebar, "sidebarConnect")
        const wide = test.width
        try {
            for (const width of [wide, 156, sidebar.compactWidth]) {
                sidebar.compact = width === sidebar.compactWidth
                test.width = width
                waitForRendering(sidebar)
                const p = button.mapToItem(sidebar, 0, 0)
                verify(p.x >= 0 && p.x + button.width <= sidebar.width, "at " + width)
                mouseClick(button)
            }
            compare(connectSpy.count, 3)
        } finally { sidebar.compact = false; test.width = wide }
    }

    function test_icons_only_keeps_every_place_reachable_and_named() {
        const wide = test.width
        try {
            sidebar.compact = true
            test.width = sidebar.compactWidth
            waitForRendering(sidebar)
            verify(!findChild(row("place:1"), "sidebarLabel").visible)
            const point = sidebar.placePoints().Documents
            mouseClick(sidebar, point[0], point[1])
            compare(placeSpy.count, 1)
            compare(placeSpy.signalArguments[0][0], "/home/test/Documents")
            // The name an icon stands for shows beside it after a moment.
            const tip = findChild(test.Window.contentItem, "sidebarTip")
            mouseMove(sidebar, point[0] + 1, point[1])
            tryVerify(() => tip.visible)
            verify(tip.x >= sidebar.width - Tokens.spaceLg)
            sidebar.compact = false
            verify(!tip.visible, "Tip must not outlive the icons-only rail")
        } finally { sidebar.compact = false; test.width = wide }
    }

    function test_edge_stays_under_the_pointer_while_it_moves() {
        const wide = test.width
        const follow = (w) => test.width = w
        sidebar.widthDragged.connect(follow)
        try {
            // Pointer positions are in the window, as a real drag's are.
            mousePress(sidebar, wide - 2, 400)
            for (const x of [wide + 20, wide + 60, wide + 120, wide + 40]) {
                mouseMove(sidebar, x - 2, 400)
                compare(sidebar.width, x)
            }
            mouseRelease(sidebar, wide + 38, 400)
            compare(sidebar.width, wide + 40)
        } finally {
            sidebar.widthDragged.disconnect(follow)
            test.width = wide
        }
    }

    function test_edge_drags_and_double_click_resets() {
        const grip = findChild(sidebar, "sidebarGrip")
        const x = grip.width / 2
        mousePress(grip, x, 400)
        mouseMove(grip, x + 30, 400)
        verify(widthSpy.count > 0)
        let last = widthSpy.signalArguments[widthSpy.count - 1]
        compare(last[0], sidebar.width + 30)
        compare(last[1], false)
        mouseRelease(grip, x + 30, 400)
        last = widthSpy.signalArguments[widthSpy.count - 1]
        compare(last[1], true)
        // A click that never moved must not store a width.
        widthSpy.clear()
        mouseClick(grip, x, 400)
        compare(widthSpy.count, 0)
        mouseDoubleClickSequence(grip, x, 400)
        compare(resetSpy.count, 1)
        // Icons only, there is nothing to resize.
        sidebar.compact = true
        verify(!grip.visible)
        sidebar.compact = false
    }

    function test_pinned_subfolder_names_its_parent() {
        sidebar.bookmarks = [{label: "Projects", path: "/home/test/Projects", exists: true},
                             {label: "Invoices", path: "/home/test/Documents/Invoices", exists: true},
                             {label: "share", path: "smb://nas/share", scheme: "smb"}]
        waitForRendering(sidebar)
        compare(row("bookmark:0").caption, "")
        compare(row("bookmark:1").caption, "Documents")
        compare(row("bookmark:2").caption, "")
    }

    function test_empty_devices_offer_connect() {
        verify(!row("connect").visible)
        sidebar.devices = []
        sidebar.remotePlaces = []
        waitForRendering(sidebar)
        verify(row("connect").visible)
        mouseClick(row("connect"))
        compare(connectSpy.count, 1)
    }

    function selected(key, inside) {
        compare(sidebar.currentKey, key)
        const item = row(key)
        verify(item !== null)
        verify(item.current)
        // Filled when you are there; somewhere inside it only its icon is lit.
        compare(Qt.colorEqual(item.color, Tokens.pick), inside !== true, key + " " + item.color)
    }

    function test_every_row_has_its_icon_and_its_label_starts_after_it() {
        const want = {"place:0": "home", "place:2": "downloads", "recent": "recent", "trash": "trash",
                      "bookmark:0": "pin", "device:0": "drive", "remote:0": "server"}
        for (const key in want) {
            const item = row(key)
            verify(item !== null, key)
            compare(item.icon, want[key])
            verify(item.textInset > Tokens.iconSize + Tokens.spaceXl, key + " label overlaps its icon")
        }
        // A cloud place and a phone are told apart at a glance.
        sidebar.remotePlaces = [{name: "drive", kind: "cloud", path: "/run/gust/cloud", lost: false}]
        sidebar.devices = [{name: "phone", label: "Phone", state: "ready", path: "", phone: true}]
        waitForRendering(sidebar)
        compare(row("remote:0").icon, "cloud")
        compare(row("device:0").icon, "phone")
    }

    function test_places_follow_location_without_pointer_hover() {
        selected("place:0")
        const point = sidebar.placePoints().Documents
        mouseClick(sidebar, point[0], point[1])
        compare(placeSpy.count, 1)
        // A click requests navigation; only the model's resulting location
        // selects a row, so a refused navigation cannot leave a false highlight.
        selected("place:0")
        firstTab.location = placeSpy.signalArguments[0][0]
        mouseMove(sidebar, sidebar.width - 1, sidebar.height - 1)
        selected("place:1")
        verify(!row("place:0").current)
        verify(!row("bookmark:0").current, "Duplicate bookmark must not draw a second active row")
        firstTab.location = "/home/test/Pictures"
        selected("place:3")
        firstTab.location = "/home/test/Documents"
        selected("place:1")
    }

    function test_bookmarks_and_mounted_devices() {
        firstTab.location = "/home/test/Projects/src"
        selected("bookmark:1", true)
        const point = sidebar.placePoints()["device:USB"]
        mouseClick(sidebar, point[0], point[1])
        compare(deviceSpy.count, 1)
        compare(deviceSpy.signalArguments[0][0], "/dev/test-usb")
        compare(deviceSpy.signalArguments[0][1], 42, "opening is bound to the displayed device revision")
        firstTab.location = "/media/usb"
        selected("device:0")
        firstTab.location = "/media/usb/photos"
        selected("device:0", true)
        firstTab.location = "/dev/test-usb"
        compare(sidebar.currentKey, "", "The device identifier is not a browsable mount point")
        firstTab.location = "/media/usb-other"
        compare(sidebar.currentKey, "")
        sidebar.devices = [{name: "USB", label: "USB", state: "unmounted", path: "/dev/test-usb",
                            mountPoint: "", mounted: false}]
        firstTab.location = "/media/usb"
        compare(sidebar.currentKey, "")
    }

    function test_phone_uses_mount_point_and_keeps_action_identifier() {
        sidebar.devices = [{name: "test-phone", label: "Phone", state: "open", stateKey: "open",
                            path: "test-phone", mountPoint: "/run/test-gvfs/phone", mounted: true, phone: "apple"}]
        waitForRendering(sidebar)
        const point = sidebar.placePoints()["device:test-phone"]
        mouseClick(sidebar, point[0], point[1])
        compare(phoneSpy.count, 1)
        compare(phoneSpy.signalArguments[0][0], "test-phone")
        compare(phoneSpy.signalArguments[0][1], "open")
        firstTab.location = "/run/test-gvfs/phone"
        selected("device:0")
        firstTab.location += "/DCIM"
        selected("device:0", true)
        firstTab.location = "/run/test-gvfs/phone-other"
        compare(sidebar.currentKey, "")
    }

    function test_remote_click_children_and_path_boundaries() {
        const point = sidebar.placePoints()["remote:test-server"]
        mouseClick(sidebar, point[0], point[1])
        compare(remoteSpy.count, 1)
        firstTab.location = remoteSpy.signalArguments[0][0]
        mouseMove(sidebar, sidebar.width - 1, sidebar.height - 1)
        selected("remote:0")
        firstTab.location += "/Documents"
        selected("remote:0", true)
        firstTab.location = "/run/gust/test-server/nested/photos"
        selected("remote:1", true)
        firstTab.location = "/run/gust/test-server-other"
        compare(sidebar.currentKey, "")
        sidebar.remotePlaces = []
        firstTab.location = "/run/gust/test-server"
        compare(sidebar.currentKey, "")
    }

    function test_switching_active_tab_and_panels() {
        sidebar.model = secondTab
        selected("remote:0", true)
        sidebar.activePanel = "recent"
        selected("recent")
        verify(!row("remote:0").current)
        sidebar.activePanel = "trash"
        selected("trash")
        sidebar.activePanel = ""
        selected("remote:0", true)
        sidebar.model = firstTab
        selected("place:0")
    }
}
