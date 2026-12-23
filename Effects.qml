import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.UPower

// Whether to go easy on this computer: no live glass, fewer and shorter movements, and less of everything in
// memory. In the settings, or else worked out from what the computer has and how it keeps up.
Scope {
    id: effects

    required property string wanted // "auto", "full" or "light"
    required property bool moving // something on the dock is
    property bool busy: false // starting apps, so not now

    readonly property bool light: wanted === "light" || wanted !== "full" && why !== ""
    readonly property string why: software ? "there is no graphics card to draw with" : small ? "this computer is small" : saving ? "the battery is being saved" : slow ? "it was drawn too slowly" : ""

    property bool small: false
    property bool software: Quickshell.env("QT_QUICK_BACKEND") === "software"
    property bool slow: false
    readonly property bool saving: UPower.onBattery && PowerProfiles.profile === PowerProfile.PowerSaver

    onWhyChanged: if (wanted === "auto" && why) console.info(`Light effects, as ${why}`)
    onWantedChanged: slow = false

    // Mesa draws on the processor in threads of that name. They are there once something has been drawn
    Timer {
        interval: 1200
        running: true
        onTriggered: look.running = true
    }

    Process {
        id: look

        command: ["sh", "-c", 'cat /proc/$1/task/*/comm | grep -c llvmpipe; nproc; awk "/^MemTotal/ { print int(\\$2 / 1024) }" /proc/meminfo', "sh", Quickshell.processId]

        stdout: StdioCollector {
            onStreamFinished: {
                const [threads, cores, memory] = text.split("\n").map(Number);
                if (threads > 0)
                    effects.software = true;
                effects.small = cores <= 2 || cores <= 4 && memory > 0 && memory < 4200;
            }
        }
    }

    // Without a graphics card, Qt's own way of drawing takes a small part of the processor time and memory that
    // Mesa's does. It can only be chosen at the start, so the dock starts once more. If that fails, as before.
    Timer {
        interval: 1000
        running: effects.software && effects.light && !effects.busy && !Quickshell.env("QT_QUICK_BACKEND") && !Quickshell.env("LOWDOCK_AGAIN")
        onTriggered: {
            Quickshell.execDetached(["sh", "-c", 'for i in $(seq 50); do kill -0 "$1" 2>/dev/null || break; sleep 0.1; done; export LOWDOCK_AGAIN=1; QT_QUICK_BACKEND=software qs -p "$2" -d -n || exec qs -p "$2" -d -n', "sh", Quickshell.processId, Quickshell.shellDir]);
            Qt.quit();
        }
    }

    // Under 25 pictures a second for four seconds of moving, with none in between that went well. It stays light
    // from then on, until the setting is changed or the dock starts again.
    FrameAnimation {
        property real time: 0
        property int frames: 0
        property int bad: 0

        running: effects.moving && !effects.light && effects.wanted === "auto"
        onRunningChanged: {
            time = 0;
            frames = 0;
        }
        onTriggered: {
            if (frameTime > 0.4) { // the screen was off, or the computer asleep
                time = 0;
                frames = 0;
                return;
            }
            time += frameTime;
            frames++;
            if (time < 1)
                return;
            bad = frames / time < 25 ? bad + 1 : 0;
            time = 0;
            frames = 0;
            if (bad >= 4)
                effects.slow = true;
        }
    }
}
