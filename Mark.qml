import QtQuick

// The dock's own signs, in the two colours of the theme: one of a few for the Start menu, which move while it
// is open, and a lens for the search
Item {
    id: mark

    required property var theme
    property bool search: false
    property string shape: "dock" // or "orb", "dots", "tiles", "petals", or the path of a picture
    readonly property bool picture: /^[~\/]/.test(shape)
    readonly property var shapes: ["dock", "orb", "dots", "tiles", "petals"]
    readonly property string kind: search ? "search" : picture ? "picture" : shapes.includes(shape) ? shape : "dock"
    property bool lit: false // the pointer is on it
    property bool open: false

    property string home
    // What is drawn on them: white, unless they are too light for it
    readonly property color ink: accentLight > 0.66 ? "#1b1b22" : "white"
    readonly property real accentLight: { const c = tone(0.5); return c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722; }

    // Between the two colours. A black or white one is left as it is
    function tone(part: real): color {
        const a = theme.accent, b = theme.accent2;
        return Qt.rgba(a.r + (b.r - a.r) * part, a.g + (b.g - a.g) * part, a.b + (b.b - a.b) * part, 1);
    }

    Item {
        id: petals

        readonly property bool tiles: mark.kind === "tiles"
        readonly property real side: mark.width * 0.76
        property real gap: side * (mark.open ? 0.03 : mark.lit ? 0.055 : 0.085)
        readonly property real petal: (side - gap) / 2

        visible: mark.kind === "petals" || tiles
        anchors.centerIn: parent
        width: side
        height: side
        rotation: !mark.open ? 0 : tiles ? 90 : 45
        scale: mark.open ? 0.94 : 1

        Behavior on rotation { SpringAnimation { spring: 4; damping: 0.3; epsilon: 0.1 } }
        Behavior on gap { NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }

        Repeater {
            model: 4

            Rectangle {
                required property int index
                readonly property bool east: index % 2 === 1
                readonly property bool low: index > 1
                readonly property color ink: mark.tone([0, 0.45, 0.55, 1][index])
                readonly property real outer: petal * (petals.tiles ? 0.3 : 0.56)
                property real inner: petal * (petals.tiles ? 0.23 : mark.open ? 0.5 : 0.2)
                readonly property real petal: petals.petal

                x: east ? petal + petals.gap : 0
                y: low ? petal + petals.gap : 0
                width: petal
                height: petal
                topLeftRadius: !east && !low ? outer : east && low ? inner : inner * 1.3
                topRightRadius: east && !low ? outer : !east && low ? inner : inner * 1.3
                bottomLeftRadius: !east && low ? outer : east && !low ? inner : inner * 1.3
                bottomRightRadius: east && low ? outer : !east && !low ? inner : inner * 1.3
                antialiasing: true
                gradient: Gradient {
                    GradientStop { position: 0; color: Qt.lighter(ink, 1.14) }
                    GradientStop { position: 1; color: ink }
                }

                Behavior on inner { NumberAnimation { duration: 200; easing.type: Easing.OutCubic } }
            }
        }
    }

    Item {
        visible: mark.kind === "search"
        anchors.centerIn: parent
        width: mark.width * 0.72
        height: width
        rotation: mark.lit ? -10 : 0

        Behavior on rotation { SpringAnimation { spring: 4; damping: 0.25; epsilon: 0.1 } }

        Rectangle {
            x: parent.width * 0.62
            y: parent.width * 0.76
            width: parent.width * 0.4
            height: parent.width * 0.135
            radius: height / 2
            rotation: 45
            antialiasing: true
            color: mark.tone(0.8)
        }

        Rectangle {
            width: parent.width * 0.76
            height: width
            radius: width / 2
            antialiasing: true
            color: Qt.alpha(mark.tone(0.2), 0.14)
            border.width: parent.width * 0.125
            border.color: mark.tone(0.25)
        }
    }

    // An icon like those of the apps beside it: a tile with a little dock, which comes up when the menu does
    Rectangle {
        id: tile

        visible: mark.kind === "dock"
        anchors.centerIn: parent
        width: mark.width * 0.86
        height: width
        radius: width * 0.27
        antialiasing: true
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.lighter(mark.tone(0.05), 1.15) }
            GradientStop { position: 1; color: mark.tone(0.95) }
        }

        // Light on its upper edge
        Rectangle {
            anchors.fill: parent
            anchors.margins: Math.max(1, parent.width * 0.03)
            radius: parent.radius - anchors.margins
            antialiasing: true
            color: "transparent"
            border.width: Math.max(1, parent.width * 0.03)
            border.color: Qt.alpha("white", 0.28)
        }

        Rectangle {
            readonly property real each: tile.width * 0.13

            anchors.horizontalCenter: parent.horizontalCenter
            y: tile.height * (mark.open ? 0.35 : mark.lit ? 0.5 : 0.56)
            width: tile.width * (mark.open ? 0.74 : 0.66)
            height: tile.height * 0.27
            radius: height * 0.42
            antialiasing: true
            color: mark.ink

            Behavior on y { SpringAnimation { spring: 4; damping: 0.3; epsilon: 0.05 } }
            Behavior on width { SpringAnimation { spring: 4; damping: 0.3; epsilon: 0.05 } }

            Row {
                anchors.centerIn: parent
                spacing: parent.each * 0.42

                Repeater {
                    model: 3

                    Rectangle {
                        required property int index

                        width: tile.width * 0.13
                        height: width
                        radius: width * 0.34
                        antialiasing: true
                        color: mark.tone([0.1, 0.5, 0.9][index])
                    }
                }
            }
        }
    }

    Rectangle {
        id: orb

        visible: mark.kind === "orb"
        anchors.centerIn: parent
        width: mark.width * 0.84
        height: width
        radius: width / 2
        antialiasing: true
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.lighter(mark.tone(0), 1.2) }
            GradientStop { position: 1; color: mark.tone(1) }
        }

        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            y: parent.height * 0.05
            width: parent.width * 0.72
            height: parent.height * 0.42
            radius: height / 2
            antialiasing: true
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.alpha("white", 0.5) }
                GradientStop { position: 1; color: Qt.alpha("white", 0) }
            }
        }

        Rectangle {
            anchors.centerIn: parent
            width: parent.width * (mark.open ? 0.56 : mark.lit ? 0.42 : 0.36)
            height: width
            radius: width / 2
            antialiasing: true
            color: "transparent"
            border.width: orb.width * 0.09
            border.color: mark.ink

            Behavior on width { SpringAnimation { spring: 4; damping: 0.25; epsilon: 0.05 } }
        }
    }

    Grid {
        visible: mark.kind === "dots"
        anchors.centerIn: parent
        columns: 3
        spacing: mark.width * (mark.open ? 0.13 : mark.lit ? 0.11 : 0.09)

        Behavior on spacing { SpringAnimation { spring: 4; damping: 0.28; epsilon: 0.02 } }

        Repeater {
            model: mark.kind === "dots" ? 9 : 0

            Rectangle {
                required property int index

                width: mark.width * 0.18
                height: width
                radius: width / 2
                antialiasing: true
                color: mark.tone((index % 3 + Math.floor(index / 3)) / 4)
            }
        }
    }

    // One of the user's own, which may move
    Loader {
        anchors.fill: parent
        active: mark.kind === "picture"

        sourceComponent: AnimatedImage {
            source: mark.picture ? "file://" + encodeURI(mark.shape.replace(/^~/, mark.home)) : ""
            fillMode: Image.PreserveAspectFit
            playing: mark.lit || mark.open
        }
    }
}
