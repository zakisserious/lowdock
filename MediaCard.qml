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

    signal raised

    function time(s: real): string {
        const n = Math.max(0, Math.floor(s));
        return `${Math.floor(n / 60)}:${String(n % 60).padStart(2, "0")}`;
    }

    width: 330
    height: 104
    visible: opacity > 0
    opacity: current ? 1 : 0

    Behavior on opacity { NumberAnimation { duration: 140 } }

    // Players say where they are only when asked
    Timer {
        interval: 500
        repeat: true
        triggeredOnStart: true
        running: card.current && (card.player?.isPlaying ?? false)
        onTriggered: card.player?.positionChanged()
    }

    ClippingRectangle {
        x: 8
        y: 8
        width: 88
        height: 88
        radius: 10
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
            source: card.player?.trackArtUrl ?? ""
            sourceSize: Qt.size(176, 176)
            fillMode: Image.PreserveAspectCrop
        }

        MouseArea {
            anchors.fill: parent
            onClicked: card.raised()
        }
    }

    Column {
        x: 108
        y: 9
        width: parent.width - 118
        spacing: 1

        Text {
            width: parent.width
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
            color: card.theme.muted
            font.family: "Rubik"
            font.pixelSize: 12
        }
    }

    MediaButtons {
        x: 100
        y: 44
        player: card.player
        theme: card.theme
    }

    Bars {
        visible: active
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
        readonly property real done: length > 0 ? Math.max(0, Math.min(1, (card.player?.position ?? 0) / length)) : 0

        id: bar

        visible: length > 0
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
        }

        Text {
            y: 9
            text: card.time(card.player?.position ?? 0)
            color: card.theme.muted
            font.family: "Rubik"
            font.pixelSize: 10
        }

        Text {
            y: 9
            anchors.right: parent.right
            text: card.time(bar.length)
            color: card.theme.muted
            font.family: "Rubik"
            font.pixelSize: 10
        }

        MouseArea {
            anchors.fill: parent
            enabled: card.player?.canSeek ?? false
            onClicked: mouse => {
                card.player.position = bar.length * Math.max(0, Math.min(1, mouse.x / width));
            }
        }
    }
}
