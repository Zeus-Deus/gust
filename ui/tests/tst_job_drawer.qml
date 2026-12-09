import QtQuick
import QtTest

// The actual JobDrawer (copied beside this file by
// crates/app/tests/work_guard_regressions.py); theme tokens are stubbed.
TestCase {
    name: "JobDrawer"
    width: 900
    height: 120
    visible: true
    when: windowShown

    JobDrawer { id: drawer; width: 900 }

    function snapshot(extra) {
        return Object.assign({id: "j", state: "Running", done: 0, total: 1, bytes_done: 1048576,
                              bytes_total: 4194304, message: "Copying payload.bin", refused: 0,
                              bytes_text: "1 MB of 4 MB", speed: "", eta: "", stopping: false,
                              paused: false}, extra)
    }
    function message() { return findChild(drawer, "jobMessage").text }

    function test_a_requested_stop_is_not_shown_as_done_or_cleaned() {
        drawer.job = snapshot({stopping: true})
        compare(drawer.stateText, "Stopping")
        const text = message()
        verify(text.indexOf("Waiting for the drive") === 0, text)
        verify(!/discard|remov|clean/i.test(text), text)
        verify(!findChild(drawer, "jobCancel").visible, "no second Cancel while stopping")
    }

    function test_the_end_of_a_stop_shows_the_job_outcome() {
        drawer.job = snapshot({stopping: true})
        drawer.job = snapshot({state: "Cancelled", message: "Cancelled — finished items were kept"})
        compare(drawer.stateText, "Cancelled")
        compare(message(), "Cancelled — finished items were kept")
        compare(drawer.stoppingFor, 0)
    }

    function test_item_progress_for_empty_and_mixed_copies() {
        const detail = findChild(drawer, "jobDetail")
        const fill = findChild(drawer, "jobProgressFill")
        for (const byteTotal of [0, 4194304]) {
            drawer.job = snapshot({done: 12345, total: 150000, bytes_done: 0,
                                   bytes_total: byteTotal, item_progress: true,
                                   bytes_text: byteTotal > 0 ? "0 bytes of 4 MB" : ""})
            compare(drawer.stateText, "Working")
            compare(detail.text, Number(12345).toLocaleString(Qt.locale(), "f", 0) + " / "
                                 + Number(150000).toLocaleString(Qt.locale(), "f", 0) + " items")
            tryVerify(() => fill.visible && Math.abs(fill.width / fill.parent.width - 12345 / 150000) < 0.001)
        }
    }

    function test_writes_at_full_bytes_show_flush_without_progress_or_eta() {
        drawer.job = snapshot({bytes_done: 4194304, bytes_text: "4 MB of 4 MB",
                               speed: "12 MB/s", eta: "0 s left", writing_to_disk: true})
        compare(drawer.stateText, "Writing to disk…")
        verify(!findChild(drawer, "jobPhase").truncated)
        compare(findChild(drawer, "jobDetail").text, "")
        verify(!findChild(drawer, "jobProgressFill").visible)
        drawer.job = snapshot({state: "Confirmed", done: 1, message: "Copied 1 item"})
        compare(drawer.stateText, "Done")
        drawer.job = snapshot({writing_to_disk: true, stopping: true})
        compare(drawer.stateText, "Stopping")
    }
}
