import QtQuick

// How loud one app or window is, to drag or scroll. Clicking the speaker mutes it.
Item {
    id: row

    required property var sounds
    required property var of // an app's id, or streams
    required property var theme

    readonly property real value: sounds.loudness(of)
    readonly property bool muted: sounds.muted(of)

    Sign {
        x: 10
        anchors.verticalCenter: parent.verticalCenter
        names: row.muted || row.value <= 0 ? ["audio-volume-muted-symbolic"] : row.value < 0.5 ? ["audio-volume-low-symbolic"] : ["audio-volume-high-symbolic"]
        ink: Qt.alpha(row.theme.text, 0.8)
    }

    Rectangle {
        id: track

        x: 36
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width - 84
        height: 6
        radius: 3
        color: Qt.alpha(row.theme.text, 0.2)

        Rectangle {
            width: Math.max(height, parent.width * Math.min(1, row.value))
            height: parent.height
            radius: 3
            opacity: row.muted ? 0.4 : 1
            color: row.theme.accent
        }

        Rectangle {
            x: Math.min(1, row.value) * (parent.width - width)
            anchors.verticalCenter: parent.verticalCenter
            width: 14
            height: 14
            radius: 7
            color: row.theme.text
        }
    }

    Text {
        anchors.right: parent.right
        anchors.rightMargin: 10
        anchors.verticalCenter: parent.verticalCenter
        text: Math.round(row.value * 100)
        color: row.theme.text
        font.family: "Rubik"
        font.pixelSize: 13
    }

    MouseArea {
        property real wheeled: 0

        function follow(x: real): void {
            row.sounds.setLoudness(row.of, (x - track.x) / track.width);
        }

        anchors.fill: parent
        preventStealing: true
        onPressed: mouse => mouse.x < track.x - 6 ? row.sounds.toggle(row.of) : follow(mouse.x)
        onPositionChanged: mouse => {
            if (pressed && mouse.x >= track.x - 6)
                follow(mouse.x);
        }
        onWheel: wheel => {
            wheeled += wheel.angleDelta.y;
            if (Math.abs(wheeled) < 120)
                return;
            row.sounds.change(row.of, wheeled > 0 ? 0.05 : -0.05);
            wheeled = 0;
        }
    }
}
