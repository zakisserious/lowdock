import QtQuick
import Quickshell.Widgets

// What is on the floating player, from a drop with only the cover to the whole of it. As large as its parent
Item {
    id: face

    required property var player
    required property var theme
    required property var lyrics
    property var cover: ({ x: 12, y: 10, size: 88, radius: 12 })
    property real grown: 1 // 0 is the drop
    property real round: 22
    property real wash: 0.3 // how much of the cover's colours
    property bool bars: false
    property var node: null
    property bool movable: false
    readonly property alias card: card

    anchors.fill: parent

    // The colours of the cover, over the slab. As a picture of so few dots there is nothing of it left but those
    ClippingRectangle {
        anchors.fill: parent
        anchors.margins: 1
        radius: Math.max(0, face.round - 1)
        color: "transparent"
        opacity: face.wash * face.grown
        visible: opacity > 0

        Image {
            anchors.fill: parent
            asynchronous: true
            source: face.player?.trackArtUrl ?? ""
            sourceSize: Qt.size(3, 3)
            fillMode: Image.Stretch
            smooth: true
        }
    }

    // Its shadow, once it lies on something
    Repeater {
        model: face.grown > 0.5 ? 4 : 0

        Rectangle {
            required property int index

            x: place.x - index
            y: place.y - index + 2
            width: place.width + index * 2
            height: place.height + index * 2
            radius: place.radius + index
            color: Qt.rgba(0, 0, 0, 0.09 * (face.grown - 0.5) * 2)
        }
    }

    ClippingRectangle {
        id: place

        x: face.cover.x
        y: face.cover.y
        width: face.cover.size
        height: width
        radius: face.cover.radius
        color: face.theme.surface

        Text {
            anchors.centerIn: parent
            text: "\u266a"
            color: face.theme.muted
            font.pixelSize: parent.width * 0.4
        }

        Image {
            anchors.fill: parent
            asynchronous: true
            source: face.player?.trackArtUrl ?? ""
            sourceSize: Qt.size(176, 176)
            fillMode: Image.PreserveAspectCrop
        }
    }

    // It closes faster than the words are gone
    Item {
        anchors.fill: parent
        clip: face.grown < 1

        MediaCard {
            id: card

            x: face.cover.x - 8
            y: face.cover.y - 8
            player: face.player
            theme: face.theme
            lyrics: face.lyrics
            current: true
            bare: true
            words: Math.max(0, Math.min(1, (face.grown - 0.72) / 0.25)) // not before there is room
            showBars: face.bars
            node: face.node
            movable: face.movable
            every: 1000 // it may be there all day
        }
    }
}
