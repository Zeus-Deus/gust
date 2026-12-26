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

    // Smallest cells; each kind then shares out the full width.
    property real folderWidth: 160
    property real folderHeight: 160
    property real tileWidth: 120
    property real tileHeight: 140
    property real photoWidth: 180
    /// A heading over each section, when there are two.
    property real headingHeight: 40
    property real sectionGap: 16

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
    /// One kind of cell from top to bottom, so a row and column name a tile.
    readonly property bool uniform: sections.length <= 1 && !(sections.length === 1 && sections[0].kind === "photo")

    /// Each {kind, from, to, head, top, bottom, cols, w, h}; a mosaic also
    /// has `across`, its blocks of ten per band. `head` is where a heading
    /// goes, or -1.
    readonly property var sections: {
        const out = []
        const split = folders > 0 && folders < count
        let y = 0
        function add(kind, from, to, minWidth, height) {
            if (to <= from || root.width <= 0) return
            const head = split ? y : -1
            if (split) y += root.headingHeight
            const s = { kind: kind, from: from, to: to, head: head, top: y }
            if (kind === "photo") {
                s.across = Math.max(1, Math.floor(root.width / (minWidth * 5)))
                s.cols = s.across * 5
                s.w = Math.max(1, root.width / s.cols)
                s.h = Math.max(1, Math.round(s.w * 0.7))
                const blocks = Math.ceil((to - from) / 10)
                const bands = Math.ceil(blocks / s.across)
                // A band is three lines, unless all it holds is a last
                // pattern of two.
                const lone = (to - from) % 10 !== 0 && blocks - (bands - 1) * s.across === 1
                s.bottom = y + ((bands - 1) * 3 + (lone ? 2 : 3)) * s.h
            } else {
                s.cols = Math.max(1, Math.floor(root.width / Math.max(1, minWidth)))
                s.w = Math.max(1, Math.floor(root.width / s.cols))
                s.h = Math.max(1, height)
                s.bottom = y + Math.ceil((to - from) / s.cols) * s.h
            }
            out.push(s)
            y = s.bottom + root.sectionGap
        }
        add("folder", 0, folders, folderWidth, folderHeight)
        add(pictures ? "photo" : "tile", folders, count, pictures ? photoWidth : tileWidth, tileHeight)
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
        if (s.kind !== "photo")
            return Qt.rect((n % s.cols) * s.w, s.top + Math.floor(n / s.cols) * s.h, s.w, s.h)
        const b = Math.floor(n / 10)
        const c = pattern(s, b)[n % 10]
        return Qt.rect(((b % s.across) * 5 + c[0]) * s.w,
                       s.top + (Math.floor(b / s.across) * 3 + c[1]) * s.h, c[2] * s.w, c[3] * s.h)
    }

    /// The tile at a point, or -1 on a heading, a gap or past the end.
    function indexAt(x, y) {
        if (x < 0) return -1
        for (const s of sections) {
            if (y < s.top || y >= s.bottom) continue
            const col = Math.floor(x / s.w)
            if (col >= s.cols) return -1
            const line = Math.floor((y - s.top) / s.h)
            if (s.kind !== "photo") {
                const i = s.from + line * s.cols + col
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
            const lines = s.kind === "photo" ? 3 : 1
            const per = s.kind === "photo" ? s.across * 10 : s.cols
            const a = Math.max(0, Math.floor((y0 - s.top) / (s.h * lines)))
            const b = Math.max(a, Math.ceil((y1 - s.top) / (s.h * lines)) - 1)
            if (first < 0) first = Math.min(s.to - 1, s.from + a * per)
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
            const from = s.kind === "photo" ? s.from + Math.floor(line / 3) * s.across * 10
                                            : s.from + line * s.cols
            const to = Math.min(s.to, from + (s.kind === "photo" ? s.across * 10 : s.cols))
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
        let y = direction > 0 ? r.y + r.height + 1 : r.y - 1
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
            if (s.kind !== "photo") {
                const left = Math.max(0, Math.floor(x1 / s.w))
                const right = Math.min(s.cols - 1, Math.floor(x2 / s.w))
                for (let line = first; line <= last; line++) {
                    const a = s.from + line * s.cols + left
                    const b = Math.min(s.to - 1, s.from + line * s.cols + right)
                    if (a <= b) take(a, b)
                }
                continue
            }
            const a = s.from + Math.floor(first / 3) * s.across * 10
            const b = Math.min(s.to, s.from + (Math.floor(last / 3) + 1) * s.across * 10)
            for (let i = a; i < b; i++) {
                const r = rect(i)
                if (r.x <= x2 && r.x + r.width > x1 && r.y <= y2 && r.y + r.height > y1) take(i, i)
            }
        }
        return out
    }
}
