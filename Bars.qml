import QtQuick
import Quickshell.Io
import Quickshell.Services.Pipewire

// Bars that move with the sound. With cava installed they are its notes, from low to high, of everything that
// plays. Without it they are how loud this app has been, the latest on the right. Nothing runs unless active.
Item {
    id: bars

    required property bool active
    required property color ink
    property var node: null // the app's sound

    readonly property int count: 16
    readonly property var flat: Array(count).fill(0)
    property var levels: flat
    property bool plain: false // there is no cava
    property int failed: 0 // times it ended by itself
    property real loud: 0

    onActiveChanged: {
        failed = 0;
        levels = flat;
        loud = 0;
    }

    Timer {
        id: again

        interval: 200 * (1 + bars.failed)
    }

    Process {
        running: bars.active && !bars.plain && !again.running
        // It takes its settings only from a file that it can write to
        command: ["sh", "-c", `command -v cava >/dev/null && [ -d "$XDG_RUNTIME_DIR" ] || exit 9
f=$XDG_RUNTIME_DIR/lowdock-cava
printf '%s\n' '[general]' 'framerate=30' 'bars=${bars.count}' '[output]' 'method=raw' 'channels=mono' 'raw_target=/dev/stdout' 'data_format=ascii' 'ascii_max_range=100' >"$f" || exit 9
exec cava -p "$f"`]
        onExited: code => {
            // It can also end by itself, or have been stopped from here just before the next song
            if (code === 9 || bars.active && ++bars.failed > 5)
                bars.plain = true;
            else
                again.restart();
        }

        stdout: SplitParser {
            onRead: line => {
                const now = line.split(";").filter(v => v !== "").map(v => Math.min(1, Number(v) / 100 || 0));
                if (bars.active && now.length === bars.count)
                    bars.levels = now;
            }
        }
    }

    PwNodePeakMonitor {
        node: bars.node
        enabled: bars.active && bars.plain && (bars.node?.audio?.channels.length ?? 0) > 1 && !bars.node.audio.channels.includes(PwAudioChannel.Unknown) // it can't measure those
        onPeaksChanged: bars.loud = Math.max(bars.loud, Math.min(1, Math.sqrt(peak) * 1.2))
    }

    Timer {
        interval: 70
        repeat: true
        running: bars.active && bars.plain
        onTriggered: {
            bars.levels = [...bars.levels.slice(1), bars.loud];
            bars.loud = 0;
        }
    }

    Repeater {
        model: bars.count

        Rectangle {
            required property int index

            readonly property real level: bars.levels[index] ?? 0
            readonly property real each: bars.width / bars.count

            x: each * (index + 0.19)
            width: each * 0.62
            height: Math.max(Math.min(width, 3), bars.height * level)
            anchors.bottom: parent?.bottom
            radius: width / 2
            color: Qt.alpha(bars.ink, 0.55 + 0.45 * level)
        }
    }
}
