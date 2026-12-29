import QtQuick
import Quickshell.Widgets

// What is playing, with its controls
Item {
    id: card

    required property var player
    required property var theme
    property bool current: false
    property bool showBars: false
    property var node: null // its sound
    property var lyrics: null
    property bool movable: false // can be pulled away
    property real beside: 0 // left free at the right of the title
    property bool bare: false // the cover is drawn by somebody else
    property real words: 1 // how much there is of all but the cover
    property int every: 500 // how often it looks how far the song is
    readonly property bool sings: lyrics?.room ?? false

    signal raised
    signal pulled(at: point, from: point) // where the pointer is on the window, and what place of the card it has
    signal dropped

    function time(s: real): string {
        const n = Math.max(0, Math.floor(s));
        return `${Math.floor(n / 60)}:${String(n % 60).padStart(2, "0")}`;
    }

    width: 330
    height: sings ? 142 : 104
    visible: opacity > 0
    opacity: current ? 1 : 0

    Behavior on opacity { NumberAnimation { duration: 140 } }

    // Players say where they are only when asked
    Timer {
        interval: card.every
        repeat: true
        triggeredOnStart: true
        running: card.current && (card.player?.isPlaying ?? false)
        onTriggered: card.player?.positionChanged()
    }

    // What it is on has to stay from the press on, or the pointer would be lost
    readonly property bool pressed: press.active || seek.pressed

    PointHandler {
        id: press

        enabled: card.movable
    }

    DragHandler {
        enabled: card.movable && !seek.pressed
        target: null
        dragThreshold: 16
        grabPermissions: PointerHandler.CanTakeOverFromAnything
        onCentroidChanged: if (active) card.pulled(centroid.scenePosition, centroid.pressPosition)
        onActiveChanged: if (!active) card.dropped()
    }

    // To be read on any colour
    readonly property color quiet: Qt.alpha(theme.text, 0.66)

    MouseArea {
        x: 8
        y: 8
        width: 88
        height: 88
        onClicked: card.raised()
    }

    // The shadow of the cover
    Repeater {
        model: card.bare ? 0 : 4

        Rectangle {
            required property int index

            x: 8 - index
            y: 10 - index
            width: 88 + index * 2
            height: width
            radius: 12 + index
            color: Qt.rgba(0, 0, 0, 0.09)
        }
    }

    ClippingRectangle {
        visible: !card.bare
        x: 8
        y: 8
        width: 88
        height: 88
        radius: 12
        color: card.theme.surface

        Text {
            anchors.centerIn: parent
            text: "\u266a"
            color: card.theme.muted
            font.pixelSize: 34
        }

        Image {
            anchors.fill: parent
            asynchronous: true
            source: card.bare ? "" : card.player?.trackArtUrl ?? ""
            sourceSize: Qt.size(176, 176)
            fillMode: Image.PreserveAspectCrop
        }
    }

    Column {
        opacity: card.words
        x: 108
        y: 9
        width: parent.width - 118
        spacing: 1

        Text {
            width: parent.width - card.beside
            text: card.player?.trackTitle || card.player?.identity || ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: card.theme.text
            font.family: "Rubik"
            font.pixelSize: 14
            font.weight: Font.DemiBold
        }

        Text {
            width: parent.width
            text: card.player?.trackArtist || card.player?.trackAlbum || ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: card.quiet
            font.family: "Rubik"
            font.pixelSize: 12
        }
    }

    MediaButtons {
        x: 100
        y: 43
        opacity: card.words
        player: card.player
        theme: card.theme
        disc: true
    }

    Bars {
        visible: active
        opacity: card.words
        x: 218
        y: 45
        width: 100
        height: 21
        active: card.showBars && card.current && (card.player?.isPlaying ?? false)
        node: card.node
        ink: card.theme.accent
    }

    Item {
        readonly property real length: card.player?.lengthSupported ? card.player.length : 0
        readonly property real at: Math.max(0, Math.min(1, seek.mouseX / width)) // where it is dragged to
        readonly property real done: seek.pressed ? at : length > 0 ? Math.max(0, Math.min(1, (card.player?.position ?? 0) / length)) : 0

        id: bar

        visible: length > 0
        opacity: card.words
        x: 108
        y: 76
        width: parent.width - 120
        height: 20

        Rectangle {
            y: 3
            width: parent.width
            height: 4
            radius: 2
            color: Qt.alpha(card.theme.text, 0.2)

            Rectangle {
                width: parent.width * bar.done
                height: parent.height
                radius: 2
                color: card.theme.accent
            }

            // To hold it by
            Rectangle {
                x: parent.width * bar.done - width / 2
                anchors.verticalCenter: parent.verticalCenter
                width: 11
                height: 11
                radius: 5.5
                color: card.theme.text
                scale: seek.enabled && (seek.containsMouse || seek.pressed) ? 1 : 0
                visible: scale > 0

                Behavior on scale { NumberAnimation { duration: 110; easing.type: Easing.OutCubic } }
            }
        }

        Text {
            y: 9
            text: card.time(seek.pressed ? bar.length * bar.at : card.player?.position ?? 0)
            color: card.quiet
            font.family: "Rubik"
            font.pixelSize: 10
        }

        Text {
            y: 9
            anchors.right: parent.right
            text: card.time(bar.length)
            color: card.quiet
            font.family: "Rubik"
            font.pixelSize: 10
        }

        MouseArea {
            id: seek

            anchors.fill: parent
            enabled: card.player?.canSeek ?? false
            hoverEnabled: true
            preventStealing: true
            onReleased: card.player.position = bar.length * bar.at
        }
    }

    // The line that is sung, below it all
    Loader {
        active: card.lyrics !== null
        opacity: card.words
        x: 12
        y: 100
        width: parent.width - 24
        height: 36

        sourceComponent: LyricLine {
            visible: card.sings
            lyrics: card.lyrics
            theme: card.theme
            on: card.current
        }
    }
}
