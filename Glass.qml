import QtQuick

// Fills its parent with liquid glass. `backdrop` is a picture of the screen without the dock.
ShaderEffect {
    required property var backdrop
    required property point place // where the parent is on that picture
    property real radius: parent.radius
    property color tint
    property real tintAmount: 0.3

    readonly property real margin: 22
    readonly property real bezel: Math.min(18, parent.height * 0.42)
    readonly property real bend: bezel * 1.9
    property real blur: 7
    readonly property size size: Qt.size(width, height)
    readonly property size area: Qt.size(backdrop.width, backdrop.height)
    readonly property point origin: Qt.point(place.x - margin, place.y - margin)

    x: -margin
    y: -margin
    width: parent.width + margin * 2
    height: parent.height + margin * 2
    fragmentShader: Qt.resolvedUrl("glass.frag.qsb")
}
