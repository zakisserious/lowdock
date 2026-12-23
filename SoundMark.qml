import QtQuick
import Quickshell.Services.Pipewire

// Bars that move with what an app is playing, or a crossed-out speaker when it is muted
Rectangle {
    id: mark

    required property var streams
    required property bool muted
    required property color ink
    property bool active: true
    property bool calm: false // nobody is looking closely, so the bars stand still
    property bool heard: false // when last listened to, now and then while calm
    property bool listening: false
    property real loud: 0 // recent loudness, 0 to 1

    // Quickshell can't measure a stream with one channel, so those just show as playing
    readonly property bool measured: (streams[0]?.audio?.channels.length ?? 0) > 1
    readonly property real level: measured ? calm ? heard ? 0.6 : 0 : loud : streams.length ? 0.5 : 0

    readonly property var shapes: [0.55, 1, 0.7]

    visible: muted || level > 0.01
    width: 20
    height: 20
    radius: 10

    PwNodePeakMonitor {
        node: mark.streams[0] ?? null
        enabled: mark.active && !(node?.audio?.channels.includes(PwAudioChannel.Unknown) ?? false) && !mark.muted && mark.measured && (!mark.calm || mark.listening)
        onPeaksChanged: mark.loud = Math.max(Math.min(1, Math.sqrt(peak) * 1.2), mark.loud)
        onEnabledChanged: if (!enabled) mark.loud = 0
    }

    onCalmChanged: {
        heard = loud > 0.01;
        listening = false;
    }

    Timer {
        interval: mark.listening ? 250 : 1750
        repeat: true
        running: mark.active && mark.calm && !mark.muted && mark.measured
        onTriggered: {
            if (mark.listening)
                mark.heard = mark.loud > 0.01;
            mark.listening = !mark.listening;
        }
    }

    // Falls away between peaks, and stops once it is quiet
    Timer {
        interval: 60
        repeat: true
        running: mark.loud > 0
        onTriggered: mark.loud = mark.loud < 0.01 ? 0 : mark.loud * 0.8
    }

    Row {
        visible: !mark.muted
        anchors.centerIn: parent
        spacing: 2

        Repeater {
            model: mark.shapes

            Rectangle {
                required property real modelData

                anchors.verticalCenter: parent?.verticalCenter
                width: 2.5
                height: 3 + 9 * mark.level * modelData
                radius: 1.25
                color: mark.ink

                Behavior on height { NumberAnimation { duration: 60 } }
            }
        }
    }

    Item {
        visible: mark.muted
        anchors.centerIn: parent
        width: 12
        height: 12

        Rectangle { x: 1; y: 4; width: 4; height: 4; color: mark.ink }
        Rectangle { x: 4; y: 1.5; width: 3; height: 9; radius: 1; color: mark.ink }
        Rectangle { anchors.centerIn: parent; width: 14; height: 1.8; radius: 1; rotation: 45; color: mark.ink }
    }
}
