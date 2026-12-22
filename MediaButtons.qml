import QtQuick

// Previous, play or pause, and next
Row {
    id: buttons

    required property var player
    required property var theme
    property bool all: true // also those it can't do, faintly

    spacing: 2

    Repeater {
        model: ["back", "toggle", "next"]

        Rectangle {
            id: button

            required property string modelData

            readonly property bool can: (modelData === "back" ? buttons.player?.canGoPrevious : modelData === "next" ? buttons.player?.canGoNext : buttons.player?.canTogglePlaying) ?? false

            function run(): void {
                if (modelData === "back")
                    buttons.player.previous();
                else if (modelData === "next")
                    buttons.player.next();
                else
                    buttons.player.togglePlaying();
            }

            visible: buttons.all || can
            width: 34
            height: 28
            radius: 9
            opacity: can ? 1 : 0.35
            color: Qt.alpha(buttons.theme.text, can && mouse.containsMouse ? 0.14 : 0)

            Canvas {
                id: glyph

                readonly property string icon: button.modelData !== "toggle" ? button.modelData : buttons.player?.isPlaying ? "pause" : "play"
                readonly property color ink: buttons.theme.text

                anchors.centerIn: parent
                width: 16
                height: 14
                onIconChanged: requestPaint()
                onInkChanged: requestPaint()
                onPaint: {
                    const c = getContext("2d");
                    c.reset();
                    c.fillStyle = ink;
                    const arrow = (x, w, way) => {
                        c.beginPath();
                        c.moveTo(way > 0 ? x : x + w, 1);
                        c.lineTo(way > 0 ? x + w : x, 7);
                        c.lineTo(way > 0 ? x : x + w, 13);
                        c.fill();
                    };
                    if (icon === "play") {
                        arrow(3, 11, 1);
                    } else if (icon === "pause") {
                        c.fillRect(3, 1, 3.6, 12);
                        c.fillRect(9.4, 1, 3.6, 12);
                    } else if (icon === "next") {
                        arrow(1, 10, 1);
                        c.fillRect(12, 1, 2.6, 12);
                    } else {
                        arrow(5, 10, -1);
                        c.fillRect(1.4, 1, 2.6, 12);
                    }
                }
            }

            MouseArea {
                id: mouse

                anchors.fill: parent
                hoverEnabled: true
                enabled: button.can
                onClicked: button.run()
            }
        }
    }
}
