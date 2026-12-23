import QtQuick
import Quickshell

// What the weather and the system's slots on the dock show. Drawn at the size of a resting icon; the dock scales it.
Item {
    id: face

    required property var tools
    required property var theme
    required property string tool
    readonly property var weather: tools.weather
    readonly property var stats: tools.stats

    Loader {
        anchors.fill: parent
        sourceComponent: face.tool === "&weather" ? sky : bars
    }

    Component {
        id: sky

        Item {
            readonly property bool known: !!face.weather?.now

            Image {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.known ? -height * 0.04 : (parent.height - height) / 2
                width: parent.width * (parent.known ? 0.74 : 0.9)
                height: width
                sourceSize: Qt.size(width * 2, height * 2)
                source: face.tools.iconOf("&weather")
                mipmap: true
            }

            Text {
                visible: parent.known
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.height - height * 0.88
                text: parent.known ? face.weather.degrees(face.weather.now.warmth) : ""
                leftPadding: font.pixelSize * 0.25 // so that the number is in the middle, not that and its sign
                color: face.theme.text
                font.family: "Rubik"
                font.pixelSize: Math.max(9, face.height * 0.34)
                font.weight: Font.DemiBold
            }
        }
    }

    Component {
        id: bars

        // The processor and the memory, as two bars that fill up
        Item {
            Sign {
                anchors.fill: parent
                file: Qt.resolvedUrl("own-stats.svg").toString()
                ink: face.theme.accent
                ink2: face.theme.accent2
            }

            Repeater {
                model: [[Math.max(0, face.stats?.processor ?? 0) / 100, 0.27], [face.stats?.memoryPart ?? 0, 0.55]]

                Rectangle {
                    required property var modelData
                    required property int index

                    x: parent.width * modelData[1]
                    y: parent.height * 0.22
                    width: parent.width * 0.18
                    height: parent.height * 0.56
                    radius: width * 0.4
                    color: Qt.alpha(face.theme.surface, 0.55)

                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: Math.max(width, parent.height * Math.min(1, parent.modelData[0]))
                        radius: parent.radius
                        color: parent.modelData[0] > 0.9 ? "#ff8f70" : parent.index ? face.theme.accent2 : face.theme.accent
                    }
                }
            }
        }
    }
}
