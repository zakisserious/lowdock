import QtQuick

// Fills its parent with liquid glass. `backdrop` is a picture of the screen without the dock, and
// `picture` the item it was taken from, lined up with the screen.
ShaderEffect {
    id: glass

    required property var backdrop
    required property Item picture
    // Anything that moves or turns the glass, so where it sits on the picture is worked out again
    property var watch
    property real radius: parent.radius
    property color tint
    property real tintAmount: 0.3

    // A dock that dances: how high its upper edge is at 16 places, room for that, and light on it
    property real above: 0
    property matrix4x4 waves: Qt.matrix4x4(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
    property color glow: "transparent"
    property color glow2: glow
    property real peak: above
    // A drop that comes out of it: its middle, from that of the glass, and half its size
    property real beside: 0
    property vector4d drop: Qt.vector4d(0, 0, 0, 0)
    property real goo: 0
    property color rim: "transparent"
    property vector2d room: Qt.vector2d(1000, 1000) // from it to the edge of its window: at the sides and above, and below
    property vector2d spot: Qt.vector2d(0, 0) // where the pointer is, from the middle, and its light

    readonly property real margin: 22
    readonly property real bezel: Math.min(18, Math.min(parent.width, parent.height) * 0.42)
    readonly property real bend: bezel * 1.9
    property real blur: 7
    readonly property size size: Qt.size(width, height)
    readonly property size area: Qt.size(backdrop.width, backdrop.height)

    // Where this item's corner and axes land on the picture
    readonly property var placed: {
        watch;
        x;
        y;
        width;
        height;
        const o = mapToItem(picture, 0, 0);
        const ox = mapToItem(picture, 1, 0);
        const oy = mapToItem(picture, 0, 1);
        return { origin: o, x: Qt.point(ox.x - o.x, ox.y - o.y), y: Qt.point(oy.x - o.x, oy.y - o.y) };
    }
    readonly property point origin: placed.origin
    readonly property point axisX: placed.x
    readonly property point axisY: placed.y

    x: -margin - beside
    y: -margin - above
    width: parent.width + margin * 2 + beside * 2
    height: parent.height + margin * 2 + above
    fragmentShader: Qt.resolvedUrl("glass.frag.qsb")
}
