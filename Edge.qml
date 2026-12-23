import QtQuick

// Fills its parent with the dock's look without glass, for what stands beside the dock
ShaderEffect {
    required property var theme
    required property color fill
    property vector2d room: Qt.vector2d(1000, 1000) // from it to the edge of its window: at the sides and above, and below
    readonly property real radius: parent.radius
    readonly property size size: Qt.size(width, height)
    readonly property color line: Qt.alpha(theme.text, 0.13)
    readonly property color rim: Qt.alpha(theme.accent, 0.5)
    readonly property color glow: "transparent"
    readonly property color glow2: theme.glow2
    readonly property matrix4x4 waves: Qt.matrix4x4(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
    readonly property vector4d drop: Qt.vector4d(0, 0, 0, 0)
    readonly property vector2d spot: Qt.vector2d(0, 0)
    readonly property real above: 0
    readonly property real beside: 0
    readonly property real goo: 0
    readonly property real peak: 1
    readonly property real margin: 16

    x: -margin
    y: -margin
    width: parent.width + margin * 2
    height: parent.height + margin * 2
    fragmentShader: Qt.resolvedUrl("edge.frag.qsb")
}
