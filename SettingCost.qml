import QtQuick

// Says that a setting uses more of the computer while it moves. In words too, as not everyone tells the colors apart.
Rectangle {
    property int level // 1 a bit more, 2 more
    property color ink

    visible: level > 0
    width: words.implicitWidth + 12
    height: 16
    radius: 8
    color: Qt.alpha(level > 1 ? "#ff8a4c" : "#f2c14e", 0.22)

    Text {
        id: words

        anchors.centerIn: parent
        color: parent.ink
        font.family: "Rubik"
        font.pixelSize: 10
        font.weight: Font.Medium
        text: parent.level > 1 ? "Uses more" : "Uses a bit more"
    }
}
