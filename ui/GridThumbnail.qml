import QtQuick

// Only validated cache PNGs reach this item: Normal ones, or x-large where a
// picture covers its whole tile. Decode inside that size's box; fit the
// displayed geometry without asking Qt to enlarge pixels during decoding
// (Image.PreserveAspectFit changes the decode-size policy).
Image {
    id: root
    property real inset: 0
    /// Fill the parent, which clips the overhang, instead of fitting in it.
    property bool cover: false
    /// The box to decode inside: a small tile has no use for the large one.
    property int decode: cover ? 512 : 128
    readonly property real fitScale: parent && implicitWidth > 0 && implicitHeight > 0
        ? Math.max(0, (cover ? Math.max : Math.min)((parent.width - inset * 2) / implicitWidth,
                                                    (parent.height - inset * 2) / implicitHeight))
        : 0
    width: implicitWidth * fitScale
    height: implicitHeight * fitScale
    visible: status === Image.Ready
    asynchronous: true
    // The worker versions URLs by source identity, including subsecond edits.
    cache: true
    fillMode: Image.Stretch
    sourceSize.width: decode
    sourceSize.height: decode
}
