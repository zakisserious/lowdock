import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Pipewire

// What the dock dances to: its upper edge as the surface of a liquid that the sound pushes at. Low notes
// swell in the middle and high ones at both ends, and each beat sends a ripple outwards. From cava if it is
// installed, or else from how loud everything is. Nothing runs unless active.
Scope {
    id: beat

    required property bool active
    property bool light: false // half as often

    readonly property int count: 8 // parts of the sound, from low to high
    readonly property int places: 16 // along the edge
    property var levels: Array(places).fill(0) // how high the edge is there; about 0 to 1
    property real glow: 0 // 0 to 1, bright at a beat
    property bool plain: false // there is no cava
    property int failed: 0 // times it ended by itself
    property real loud: 0
    property var poked: null // the dock whose edge was pushed at, by a click, until that has settled
    property real pokedFor: 0

    // What it is moved by
    property var heard: Array(count).fill(0)
    property var speeds: Array(places).fill(0)
    property var low: Array(count).fill(0) // each part's usual range, so that all of it shows however
    property var high: Array(count).fill(0.3) // loud the music is
    property real bass: 0
    property real since: 0

    function hear(now: var): void {
        // How much of the way to go each time, so that it dances the same at 30 times a second as at 60
        const part = of => light ? 1 - (1 - of) ** 2 : of;
        const [down, slow, up] = [part(0.15), part(0.004), part(0.3)];
        low = low.map((v, i) => v + (now[i] - v) * (now[i] < v ? down : slow));
        high = high.map((v, i) => v + (now[i] - v) * (now[i] > v ? up : slow));
        heard = now.map((v, i) => Math.pow(Math.max(0, Math.min(1, (v - low[i]) / Math.max(0.2, high[i] - low[i]))), 1.2));

        // A beat is when the low notes jump
        const deep = Math.max(heard[0], heard[1]);
        if (deep - bass > 0.3 && since > 0.2) {
            since = 0;
            glow = 1;
            speeds = speeds.map((v, i) => v + 15 * Math.exp(-(((i - (places - 1) / 2) / 1.6) ** 2)));
        }
        bass += (deep - bass) * part(0.25);
    }

    function move(time: real): void {
        const y = levels.slice();
        const v = speeds.slice();
        const middle = (places - 1) / 2;
        const steps = Math.ceil(time / 0.006);
        const dt = time / steps;
        for (let n = 0; n < steps; n++) {
            for (let i = 0; i < places; i++) {
                const to = heard[Math.floor(Math.abs(i - middle))] * (i % (places - 1) ? 1.4 : 0.7); // lower at the corners
                const pull = (y[i - 1] ?? 0) + (y[i + 1] ?? 0) - 2 * y[i]; // by what is beside it
                v[i] += (330 * (to - y[i]) + 170 * pull - 17 * v[i]) * dt;
            }
            for (let i = 0; i < places; i++)
                y[i] = Math.max(-0.12, Math.min(1.25, y[i] + v[i] * dt));
        }
        speeds = v;
        levels = y;
        since += time;
        glow *= Math.exp(-time * 5);
    }

    // A push at one place of a dock's edge, from 0 to 1. It dips there and a small ripple runs along. With the
    // music it joins in, and without it is over in under 300 ms.
    function poke(dock: var, part: real): void {
        if (!active) {
            levels = Array(places).fill(0);
            speeds = levels;
            heard = Array(count).fill(0);
            glow = 0;
            pokedFor = 0;
            poked = dock;
        }
        const at = part * 17 - 1;
        speeds = speeds.map((v, i) => v - 30 * Math.exp(-(((i - at) / 1.4) ** 2)) + 13 * Math.exp(-(((i - at) / 3) ** 2)));
    }

    // Left as it is when it stops: the dock settles by itself
    onActiveChanged: {
        if (!active)
            return;
        poked = null;
        failed = 0;
        levels = Array(places).fill(0);
        speeds = levels;
        heard = Array(count).fill(0);
        loud = 0;
        glow = 0;
    }

    FrameAnimation {
        property real gone: 0

        running: beat.active && !beat.light || beat.poked !== null
        onTriggered: {
            gone += frameTime;
            if (gone < 0.0155) // 60 times a second is plenty on a faster screen
                return;
            const time = Math.min(0.05, gone);
            gone = 0;
            if (beat.active) {
                beat.move(time);
                return;
            }
            beat.pokedFor += time;
            beat.move(time * 1.5); // quicker than to music
            if (beat.pokedFor < 0.28) {
                const left = 1 - (beat.pokedFor / 0.28) ** 3;
                beat.levels = beat.levels.map(v => v * left);
            } else {
                beat.levels = Array(beat.places).fill(0);
                beat.poked = null;
            }
        }
    }

    // A running FrameAnimation has every window drawn on each frame of the screen, and this only what moved
    Timer {
        property real last: 0

        interval: 33
        repeat: true
        running: beat.active && beat.light
        onRunningChanged: last = Date.now()
        onTriggered: {
            const now = Date.now();
            beat.move(Math.max(0.01, Math.min(0.05, (now - last) / 1000)));
            last = now;
        }
    }

    Timer {
        id: again

        interval: 200 * (1 + beat.failed)
    }

    Process {
        running: beat.active && !beat.plain && !again.running
        command: ["sh", "-c", `command -v cava >/dev/null && [ -d "$XDG_RUNTIME_DIR" ] || exit 9
f=$XDG_RUNTIME_DIR/lowdock-beat
printf '%s\n' '[general]' 'framerate=${beat.light ? 30 : 60}' 'bars=${beat.count}' 'lower_cutoff_freq=40' 'higher_cutoff_freq=10000' '[smoothing]' 'noise_reduction=35' '[output]' 'method=raw' 'channels=mono' 'raw_target=/dev/stdout' 'data_format=ascii' 'ascii_max_range=1000' >"$f" || exit 9
exec cava -p "$f"`]
        onExited: code => {
            // It can also end by itself, or have been stopped from here just before the next song
            if (code === 9 || beat.active && ++beat.failed > 5)
                beat.plain = true;
            else
                again.restart();
        }

        stdout: SplitParser {
            onRead: line => {
                const now = line.split(";").filter(v => v !== "").map(v => Math.min(1, Number(v) / 1000 || 0));
                if (beat.active && now.length === beat.count)
                    beat.hear(now);
            }
        }
    }

    readonly property bool listens: active && plain

    PwObjectTracker {
        objects: beat.listens ? [Pipewire.defaultAudioSink] : []
    }

    PwNodePeakMonitor {
        node: Pipewire.defaultAudioSink
        enabled: beat.listens && (Pipewire.defaultAudioSink?.audio?.channels.length ?? 0) > 1 && !Pipewire.defaultAudioSink.audio.channels.includes(PwAudioChannel.Unknown) // it can't measure those
        onPeaksChanged: beat.loud = Math.max(beat.loud, Math.min(1, Math.sqrt(peak) * 1.2))
    }

    Timer {
        interval: beat.light ? 33 : 16
        repeat: true
        running: beat.listens
        onTriggered: {
            beat.hear([1, 0.8, 0.55, 0.7, 0.5, 0.65, 0.4, 0.5].map(part => part * beat.loud));
            beat.loud *= beat.light ? 0.72 : 0.85;
        }
    }
}
