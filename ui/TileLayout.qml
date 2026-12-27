import QtQuick

// Where every tile of the Grid view goes (DESIGN §6.29): big folders, then
// file tiles or, in a folder of pictures, a mosaic. Arithmetic only — no
// items, no model — so any row of a 100,000-file folder is placed without
// visiting the ones before it, and the rules can be tested on their own.
//
// Rows keep the model's order: left to right, top to bottom, section by
// section. Every rectangle is in content coordinates.
QtObject {
    id: root
    property int count: 0
    /// Folders before the first file; -1 when folders and files mix.
    property int leadDirs: 0
    /// Every file is a picture.
    property bool pictures: false
    property real width: 0

    /// Files as lines with their details, under the folders.
    property bool listed: false
    property real lineHeight: 53

    /// Folders a line, whatever the width: a folder is looked for by place.
    property int folderColumns: 6
    property real folderHeight: 167
    /// Smallest file tile; the tiles of a line share out the full width.
    property real tileWidth: 122
    property real tileHeight: 146
    property real photoWidth: 180
    /// Between two tiles, across and down, for each kind.
    property size folderGap: Qt.size(12, 7)
    property real tileGap: 6
    property real photoGap: 7
    /// Something of the view's own above the first section.
    property real introHeight: 0
    /// Room above everything.
    property real lead: 0
    /// A heading over each section, and the room above every one but the
    /// first, which a line runs through the top of.
    property real headingHeight: 54
    property real nextHeadingHeight: 69
    property real sectionGap: 23

    // Ten pictures fill five columns by three lines: one large, two wide.
    // The last few of a folder have their own patterns, so no hole is left.
    // Each entry is [column, line, columns, lines].
    readonly property var full: [[0,0,2,2],[2,0,1,1],[3,0,2,1],[2,1,1,1],[3,1,1,1],[4,1,1,1],
                                 [0,2,1,1],[1,2,2,1],[3,2,1,1],[4,2,1,1]]
    readonly property var rest: [[],
        [[0,0,2,2]],
        [[0,0,3,2],[3,0,2,2]],
        [[0,0,3,2],[3,0,2,1],[3,1,2,1]],
        [[0,0,2,2],[2,0,3,1],[2,1,2,1],[4,1,1,1]],
        [[0,0,2,2],[2,0,2,1],[4,0,1,1],[2,1,1,1],[3,1,2,1]],
        [[0,0,2,2],[2,0,2,1],[4,0,1,1],[2,1,1,1],[3,1,1,1],[4,1,1,1]],
        [[0,0,2,2],[2,0,1,1],[3,0,1,1],[4,0,1,1],[2,1,1,1],[3,1,1,1],[4,1,1,1]],
        [[0,0,2,1],[2,0,1,1],[3,0,1,1],[4,0,1,1],[0,1,1,1],[1,1,1,1],[2,1,1,1],[3,1,2,1]],
        [[0,0,2,1],[2,0,1,1],[3,0,1,1],[4,0,1,1],[0,1,1,1],[1,1,1,1],[2,1,1,1],[3,1,1,1],[4,1,1,1]]]

    readonly property int folders: Math.max(0, Math.min(leadDirs, count))
    /// Folders and files in one order: one section holds both.
    readonly property bool mixed: leadDirs < 0

    // A few pictures get cells of their own: [columns, height as a share of
    // the width, smallest and largest height]. Five have a wide first one.
    readonly property var few: ({ 4: [2, 0.24, 128, 224] })
    readonly property var fewer: [3, 0.18, 126, 205]

    /// Each {kind, from, to, head, top, bottom, cols, w, h, gapX, gapY}. `w`
    /// and `h` include the gap after a tile. A mosaic also has `across`, its
    /// blocks of ten per band. `head` is where its heading goes.
    readonly property var sections: {
        const out = []
        let y = lead + introHeight
        function add(kind, from, to, minWidth, height, gap) {
            if (to <= from || root.width <= 0) return
            const next = out.length > 0 || root.introHeight > 0
            const head = y
            const tall = next ? root.nextHeadingHeight : root.headingHeight
            y += tall
            const n = to - from
            const s = { kind: kind, from: from, to: to, head: head, tall: tall, divided: next, top: y,
                        gapX: gap.width, gapY: gap.height }
            if (kind === "photo" && n >= 10) {
                s.mosaic = true
                s.across = Math.max(1, Math.floor(root.width / (minWidth * 5)))
                s.cols = s.across * 5
                s.w = Math.max(1, (root.width + s.gapX) / s.cols)
                s.h = Math.max(1, Math.round(s.w * 0.66))
                const blocks = Math.ceil(n / 10)
                const bands = Math.ceil(blocks / s.across)
                // A band is three lines, unless all it holds is a last
                // pattern of two.
                const lone = n % 10 !== 0 && blocks - (bands - 1) * s.across === 1
                s.bottom = y + ((bands - 1) * 3 + (lone ? 2 : 3)) * s.h
            } else {
                if (kind === "photo") {
                    const f = root.few[n] || root.fewer
                    s.cols = f[0]
                    s.wide = n === 5
                    const k = minWidth / 180
                    // On a very wide window a strip would show nothing of them.
                    height = Math.max(f[2] * k, Math.min(root.width * f[1], Math.max(f[3] * k, root.width / f[0] * 0.42)))
                             + s.gapY
                } else if (kind === "folder") {
                    s.cols = Math.max(1, root.folderColumns)
                } else {
                    s.cols = kind === "line" ? 1
                           : Math.max(1, Math.floor((root.width + s.gapX) / Math.max(1, minWidth + s.gapX)))
                }
                s.w = Math.max(1, (root.width + s.gapX) / s.cols)
                s.h = Math.max(1, Math.round(height))
                s.bottom = y + Math.ceil((n + (s.wide ? 1 : 0)) / s.cols) * s.h
            }
            out.push(s)
            y = s.bottom + root.sectionGap
        }
        add("folder", 0, folders, 0, folderHeight + folderGap.height, folderGap)
        if (pictures) add("photo", folders, count, photoWidth, 0, Qt.size(photoGap, photoGap))
        else if (listed) add("line", folders, count, 0, lineHeight, Qt.size(0, 1))
        else add("tile", folders, count, tileWidth, tileHeight + tileGap, Qt.size(tileGap, tileGap))
        return out
    }
    readonly property real height: sections.length > 0 ? sections[sections.length - 1].bottom : 0

    function sectionOf(i) {
        for (const s of sections) if (i < s.to) return s
        return sections.length > 0 ? sections[sections.length - 1] : null
    }
    function kindOf(i) {
        const s = sectionOf(i)
        return s ? s.kind : "tile"
    }
    /// The pattern of a mosaic's block `b`.
    function pattern(s, b) {
        const left = s.to - s.from - b * 10
        return left >= 10 ? full : rest[Math.max(0, left)]
    }

    function rect(i) {
        const s = sectionOf(i)
        if (!s || i < 0 || i >= s.to) return Qt.rect(0, 0, 0, 0)
        const n = i - s.from
        if (!s.mosaic) {
            const at = s.wide && n > 0 ? n + 1 : n
            return Qt.rect((at % s.cols) * s.w, s.top + Math.floor(at / s.cols) * s.h,
                           s.w * (s.wide && n === 0 ? 2 : 1) - s.gapX, s.h - s.gapY)
        }
        const b = Math.floor(n / 10)
        const c = pattern(s, b)[n % 10]
        return Qt.rect(((b % s.across) * 5 + c[0]) * s.w,
                       s.top + (Math.floor(b / s.across) * 3 + c[1]) * s.h,
                       c[2] * s.w - s.gapX, c[3] * s.h - s.gapY)
    }

    /// The tile at a point, or -1 on a heading, a gap or past the end.
    function indexAt(x, y) {
        const i = cellAt(x, y)
        if (i < 0) return -1
        const r = rect(i)
        return x < r.x + r.width && y < r.y + r.height ? i : -1
    }
    /// The same, with the gap after a tile counted as the tile.
    function cellAt(x, y) {
        if (x < 0) return -1
        for (const s of sections) {
            if (y < s.top || y >= s.bottom) continue
            const col = Math.floor(x / s.w)
            if (col >= s.cols) return -1
            const line = Math.floor((y - s.top) / s.h)
            if (!s.mosaic) {
                const at = line * s.cols + col
                const i = s.from + (s.wide && at > 0 ? at - 1 : at)
                return i < s.to ? i : -1
            }
            const b = Math.floor(line / 3) * s.across + Math.floor(col / 5)
            const cells = b * 10 < s.to - s.from ? pattern(s, b) : []
            const at = cells.findIndex(c => col % 5 >= c[0] && col % 5 < c[0] + c[2]
                                            && line % 3 >= c[1] && line % 3 < c[1] + c[3])
            return at >= 0 ? s.from + b * 10 + at : -1
        }
        return -1
    }

    /// First and last row that may touch the lines from `y0` to `y1`. A
    /// mosaic answers in whole bands, so a few more than strictly visible.
    function range(y0, y1) {
        let first = -1, last = -1
        for (const s of sections) {
            if (s.bottom <= y0 || s.top >= y1) continue
            const lines = s.mosaic ? 3 : 1
            const per = s.mosaic ? s.across * 10 : s.cols
            const a = Math.max(0, Math.floor((y0 - s.top) / (s.h * lines)))
            const b = Math.max(a, Math.ceil((y1 - s.top) / (s.h * lines)) - 1)
            if (first < 0) first = Math.min(s.to - 1, s.from + a * per - (s.wide && a > 0 ? 1 : 0))
            last = Math.min(s.to, s.from + (b + 1) * per) - 1
        }
        if (first >= 0 || count === 0 || sections.length === 0) return [first, last]
        // Between two sections, or past the end: the nearest row.
        const near = nearest(0, y0)
        return [near, near]
    }

    /// The tile closest to a point; -1 only when there are none.
    function nearest(x, y) {
        let best = -1, least = Infinity
        for (const s of sections) {
            // The two lines around the point hold the closest tile.
            const line = Math.max(0, Math.min(Math.round((s.bottom - s.top) / s.h) - 1,
                                              Math.floor((y - s.top) / s.h)))
            const from = s.mosaic ? s.from + Math.floor(line / 3) * s.across * 10
                                  : s.from + line * s.cols - (s.wide && line > 0 ? 1 : 0)
            const to = Math.min(s.to, from + (s.mosaic ? s.across * 10 : s.cols))
            for (let i = from; i < to; i++) {
                const r = rect(i)
                const dy = Math.max(r.y - y, 0, y - (r.y + r.height))
                const dx = Math.max(r.x - x, 0, x - (r.x + r.width))
                // The right line first, then the nearest tile on it.
                const d = dy * 1e4 + dx
                if (d < least) { least = d; best = i }
            }
        }
        return best
    }

    /// The tile above (-1) or below (1) `i`: straight up or down, else the
    /// closest on that line. `i` itself at the top and bottom.
    function step(i, direction) {
        const s = sectionOf(i)
        if (!s) return i
        const r = rect(i)
        const x = r.x + r.width / 2
        // Just past the edge, across a heading if need be.
        let y = direction > 0 ? r.y + r.height + s.gapY + 1 : r.y - s.gapY - 1
        const k = sections.indexOf(s)
        if (y >= s.bottom) {
            if (k + 1 >= sections.length) return i
            y = sections[k + 1].top + 1
        } else if (y < s.top) {
            if (k === 0) return i
            y = sections[k - 1].bottom - 1
        }
        const to = nearest(x, y)
        // Below a short last line there is nothing: its nearest tile may
        // be on this very line, or behind.
        return direction > 0 ? Math.max(i, to) : Math.min(i, to)
    }

    /// A viewport's height up or down, keeping one line in view.
    function page(i, direction, viewport) {
        const s = sectionOf(i)
        if (!s) return i
        const r = rect(i)
        const far = r.y + r.height / 2 + direction * Math.max(s.h, viewport - s.h)
        const to = nearest(r.x + r.width / 2, Math.max(0, Math.min(height - 1, far)))
        return to === i ? step(i, direction) : to
    }

    /// The rows a rectangle touches, as [from, to, from, to, …].
    function rangesIn(x1, y1, x2, y2) {
        const out = []
        function take(a, b) {
            if (out.length > 0 && out[out.length - 1] === a - 1) out[out.length - 1] = b
            else out.push(a, b)
        }
        for (const s of sections) {
            if (y2 < s.top || y1 >= s.bottom || x1 >= s.cols * s.w || x2 < 0) continue
            const first = Math.max(0, Math.floor((y1 - s.top) / s.h))
            const last = Math.floor((Math.min(y2, s.bottom - 0.5) - s.top) / s.h)
            if (!s.mosaic && !s.wide) {
                // Starting in the gap after a tile does not touch it.
                const left = Math.max(0, Math.floor((x1 + s.gapX) / s.w))
                const right = Math.min(s.cols - 1, Math.floor(x2 / s.w))
                const from = Math.max(0, Math.floor((y1 + s.gapY - s.top) / s.h))
                for (let line = from; line <= last; line++) {
                    const a = s.from + line * s.cols + left
                    const b = Math.min(s.to - 1, s.from + line * s.cols + right)
                    if (a <= b) take(a, b)
                }
                continue
            }
            const a = s.wide ? s.from : s.from + Math.floor(first / 3) * s.across * 10
            const b = s.wide ? s.to : Math.min(s.to, s.from + (Math.floor(last / 3) + 1) * s.across * 10)
            for (let i = a; i < b; i++) {
                const r = rect(i)
                if (r.x <= x2 && r.x + r.width > x1 && r.y <= y2 && r.y + r.height > y1) take(i, i)
            }
        }
        return out
    }
}
