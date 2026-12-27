import QtQuick
import QtTest
import "@UI_URL@" as Gust

// The Grid's arithmetic on its own: every way of asking where a tile is has
// to agree with where it is drawn, at every width and folder size.
TestCase {
    id: test
    name: "TileLayout"
    Component { id: layoutC; Gust.TileLayout {} }

    function make(folders, files, pictures, width) {
        return createTemporaryObject(layoutC, test, {
            count: folders + files, leadDirs: folders, pictures: pictures, width: width })
    }
    function shapes() {
        const out = []
        for (const width of [90, 311, 640, 1053, 2286])
            for (const pictures of [false, true])
                for (const [folders, files] of [[0, 1], [0, 47], [5, 0], [12, 5], [3, 10], [4, 23], [40, 131]])
                    out.push({ tag: width + (pictures ? " photos " : " files ") + folders + "+" + files,
                               width: width, pictures: pictures, folders: folders, files: files })
        // Each leftover pattern of the mosaic, alone and after a full block.
        for (let n = 1; n < 10; n++)
            for (const files of [n, 10 + n])
                out.push({ tag: "rest " + files, width: 1000, pictures: true, folders: 2, files: files })
        return out
    }
    function middle(r) { return Qt.point(r.x + r.width / 2, r.y + r.height / 2) }

    function test_tiles_never_overlap_and_are_found_where_they_are_data() { return shapes() }
    function test_tiles_never_overlap_and_are_found_where_they_are(data) {
        const l = make(data.folders, data.files, data.pictures, data.width)
        const rects = []
        for (let i = 0; i < l.count; i++) {
            const r = l.rect(i)
            verify(r.width > 0 && r.height > 0, "tile " + i)
            verify(r.x >= 0 && r.x + r.width <= data.width + 0.01, "tile " + i + " inside the width")
            verify(r.y >= 0 && r.y + r.height <= l.height + 0.01, "tile " + i + " inside the height")
            for (const [fx, fy] of [[0.02, 0.02], [0.5, 0.5], [0.98, 0.98]])
                compare(l.indexAt(r.x + r.width * fx, r.y + r.height * fy), i)
            compare(l.nearest(middle(r).x, middle(r).y), i)
            compare(l.kindOf(i), i < data.folders ? "folder" : data.pictures ? "photo" : "tile")
            for (const [j, o] of rects.entries())
                verify(r.x + 0.01 >= o.x + o.width || o.x + 0.01 >= r.x + r.width
                       || r.y + 0.01 >= o.y + o.height || o.y + 0.01 >= r.y + r.height, i + " over " + j)
            rects.push(r)
        }
    }

    function test_visible_range_misses_nothing_data() { return shapes() }
    function test_visible_range_misses_nothing(data) {
        const l = make(data.folders, data.files, data.pictures, data.width)
        for (let y = -50; y < l.height + 50; y += 97) {
            const [first, last] = l.range(y, y + 200)
            verify(first >= 0 && last < l.count && first <= last)
            for (let i = 0; i < l.count; i++) {
                const r = l.rect(i)
                if (r.y < y + 200 && r.y + r.height > y)
                    verify(i >= first && i <= last, "tile " + i + " at " + y)
            }
        }
    }

    function test_arrows_reach_both_ends_and_never_go_backwards_data() { return shapes() }
    function test_arrows_reach_both_ends_and_never_go_backwards(data) {
        const l = make(data.folders, data.files, data.pictures, data.width)
        for (let i = 0; i < l.count; i++) {
            const down = l.step(i, 1), up = l.step(i, -1)
            const r = l.rect(i)
            if (down !== i) verify(down > i && l.rect(down).y > r.y, "down from " + i)
            else verify(l.rect(l.count - 1).y + l.rect(l.count - 1).height <= r.y + r.height + 0.01
                        || l.sectionOf(i) === l.sections[l.sections.length - 1], "stuck at " + i)
            if (up !== i) verify(up < i && l.rect(up).y < r.y, "up from " + i)
            else compare(r.y, l.rect(0).y)
        }
        // Holding a key crosses from the folders to the last line and back.
        let at = 0
        for (let n = 0; n <= l.count; n++) at = l.step(at, 1)
        const end = l.rect(at)
        fuzzyCompare(end.y + end.height, l.height, l.sections[l.sections.length - 1].h + 0.01)
        for (let n = 0; n <= l.count; n++) at = l.step(at, -1)
        compare(l.rect(at).y, l.rect(0).y)
        for (let n = 0; n <= l.count; n++) at = l.page(at, 1, 300)
        fuzzyCompare(l.rect(at).y + l.rect(at).height, l.height, l.sections[l.sections.length - 1].h + 0.01)
    }

    function test_a_band_takes_exactly_what_it_touches_data() { return shapes() }
    function test_a_band_takes_exactly_what_it_touches(data) {
        const l = make(data.folders, data.files, data.pictures, data.width)
        const w = data.width, h = l.height
        for (const b of [[0, 0, w, h], [w * 0.3, h * 0.2, w * 0.6, h * 0.7], [5, 5, 6, 6],
                         [w * 0.5, 0, w * 0.5 + 1, h], [0, h * 0.5, w, h * 0.5 + 1]]) {
            const flat = l.rangesIn(b[0], b[1], b[2], b[3])
            const got = []
            for (let k = 0; k < flat.length; k += 2)
                for (let i = flat[k]; i <= flat[k + 1]; i++) got.push(i)
            const want = []
            for (let i = 0; i < l.count; i++) {
                const r = l.rect(i)
                if (r.x <= b[2] && r.x + r.width > b[0] && r.y <= b[3] && r.y + r.height > b[1]) want.push(i)
            }
            compare(got, want, "band " + b.map(Math.round))
        }
    }

    function test_every_section_has_a_heading_and_a_line_above_all_but_the_first() {
        for (const l of [make(4, 9, false, 900), make(4, 0, false, 900), make(0, 9, true, 900)]) {
            for (const [k, s] of l.sections.entries()) {
                compare(s.divided, k > 0)
                compare(s.top, s.head + s.tall)
                verify(k === 0 ? s.head === 0 : s.head > l.sections[k - 1].bottom)
            }
        }
        // What the view puts on top comes first, and is divided from the rest.
        const intro = make(4, 0, false, 900)
        intro.introHeight = 80
        compare(intro.sections[0].head, 80)
        verify(intro.sections[0].divided)
        // Folders among the files: one plain grid in the model's own order.
        const mixed = createTemporaryObject(layoutC, test, { count: 9, leadDirs: -1, width: 900 })
        compare(mixed.sections.length, 1)
        compare(mixed.kindOf(0), "tile")
        verify(mixed.mixed)
        compare(make(0, 0, false, 900).height, 0)
        compare(make(0, 0, false, 900).nearest(5, 5), -1)
    }

    function test_folders_keep_six_places_a_line_and_few_images_get_large_ones() {
        const wide = make(8, 0, false, 2200)
        compare(wide.rect(6).y, wide.rect(0).y + wide.sections[0].h)
        const four = make(0, 4, true, 1000)
        compare([0, 1, 2, 3].map(i => four.rect(i).x > 0), [false, true, false, true])
        const five = make(0, 5, true, 1000)
        verify(five.rect(0).width > five.rect(1).width * 1.9)
        compare(five.rect(2).x, 0)
        compare(five.rect(1).y, five.rect(0).y)
    }

    function test_listed_files_are_lines_under_the_folders() {
        const l = createTemporaryObject(layoutC, test, { count: 12, leadDirs: 4, listed: true, width: 900 })
        compare(l.sections.map(s => s.kind), ["folder", "line"])
        compare(l.rect(5).x, 0)
        compare(l.rect(5).width, 900)
        compare(l.step(4, 1), 5)
    }

    function test_a_huge_folder_costs_no_more_than_a_small_one() {
        const l = make(50000, 50000, true, 1200)
        const t = Date.now()
        for (let y = 0; y < l.height; y += l.height / 500) {
            const [first, last] = l.range(y, y + 900)
            verify(last - first < 200)
            l.rect(first); l.nearest(300, y); l.step(last, 1)
        }
        verify(Date.now() - t < 1500, "took " + (Date.now() - t) + " ms")
    }
}
