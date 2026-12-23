import QtQuick
import Quickshell
import Quickshell.Services.Pipewire
import Quickshell.Services.UPower

// What the dock tells about for a moment, in a drop of its own glass: the next song, a full download, the
// end of a timer. A call stays for as long as it lasts.
Scope {
    id: live

    required property var shell
    required property bool active
    required property bool volumes // also when something else changes the volume
    property bool singing: false // the words of the song stay on it, when there is nothing else to tell

    // The latest: { kind: "song" | "volume" | "note", ... }, or null
    property var notice: null
    readonly property string kind: active && notice ? notice.kind : active && calling ? "call" : singing ? "lyrics" : ""
    property bool held: false // the pointer is on it

    signal pulsed // the same kind again, so it bounces instead

    function tell(what: var, time: int): void {
        if (!active)
            return;
        const again = notice?.kind === what.kind;
        notice = what;
        away.interval = time;
        away.restart();
        if (again && what.kind !== "volume")
            pulsed();
    }

    function note(signs: var, title: string, text: string, time: int): void {
        tell({ kind: "note", signs, title, text }, time);
    }

    function dismiss(): void {
        notice = null;
    }

    onActiveChanged: if (!active) notice = null

    Timer {
        id: away

        onTriggered: live.held ? restart() : live.notice = null
    }

    // Not for what is already so when the dock starts
    property bool ready: false

    Timer {
        interval: 2500
        running: true
        onTriggered: live.ready = true
    }

    // ---- Music ----

    readonly property var player: shell.player
    readonly property string song: player?.isPlaying ? `${player.trackTitle}\n${player.trackArtist}` : ""
    property string told: ""

    // Players change the title, artist and cover one by one
    onSongChanged: if (song) songTimer.restart()

    Timer {
        id: songTimer

        interval: 450
        onTriggered: {
            if (!live.song || live.song === live.told)
                return;
            live.told = live.song;
            if (live.ready)
                live.tell({ kind: "song" }, 4200);
        }
    }

    // ---- Volume ----

    function volume(value: real, muted: bool): void {
        tell({ kind: "volume", value: Math.max(0, Math.min(1, value)), muted }, 1500);
    }

    // Of one app only
    function volumeOf(app: string, value: real, muted: bool): void {
        tell({ kind: "volume", app, value: Math.max(0, Math.min(1, value)), muted }, 1500);
    }

    readonly property var sink: volumes && active ? Pipewire.defaultAudioSink : null
    readonly property real loud: sink?.ready ? sink.audio?.volume ?? -1 : -1
    readonly property bool quiet: sink?.ready ? sink.audio?.muted ?? false : false
    property var heardOf: null // whose volume it was, as another output has its own

    onLoudChanged: heard()
    onQuietChanged: heard()

    function heard(): void {
        const same = heardOf === sink;
        heardOf = loud < 0 ? null : sink;
        if (same && loud >= 0 && ready)
            volume(loud, quiet);
    }

    // ---- Calls: an app that listens to the microphone ----

    readonly property var listening: active ? Pipewire.nodes.values.filter(n => n.type === PwNodeType.AudioInStream) : []
    readonly property var callers: listening.filter(n => {
        const p = n.properties ?? {};
        // Not what listens to the sound that plays, as visualizers do
        return n.ready && p["stream.capture.sink"] !== "true" && p["stream.monitor"] !== "true" && !/cava|quickshell|lowdock|pavucontrol|plasmashell|kwin/i.test(`${p["application.name"] ?? ""} ${p["application.process.binary"] ?? ""} ${n.name}`);
    })
    readonly property bool calling: callers.length > 0 && since > 0
    readonly property string caller: callers.length ? callers[0].properties["application.name"] || callers[0].name : ""
    readonly property var microphone: Pipewire.defaultAudioSource
    readonly property bool silent: microphone?.audio?.muted ?? false
    property real since: 0
    property int seconds: 0

    // Some only try the microphone for a moment
    onCallersChanged: {
        if (!callers.length)
            since = 0;
        else if (!since && !callTimer.running)
            callTimer.start();
    }

    Timer {
        id: callTimer

        interval: 1500
        onTriggered: if (live.callers.length) {
            live.seconds = 1;
            live.since = Date.now() - 1500;
        }
    }

    Timer {
        interval: 1000
        repeat: true
        triggeredOnStart: true
        running: live.calling
        onTriggered: live.seconds = Math.floor((Date.now() - live.since) / 1000)
    }

    function toggleMicrophone(): void {
        if (microphone?.audio)
            microphone.audio.muted = !microphone.audio.muted;
    }

    PwObjectTracker {
        objects: [...live.listening, ...live.sink ? [live.sink] : [], ...live.calling && live.microphone ? [live.microphone] : []]
    }

    // ---- Downloads ----

    readonly property var badges: shell.badges
    property var far: ({}) // app id -> how far it was

    onBadgesChanged: {
        const now = {};
        for (const id in badges) {
            const b = badges[id];
            if (b.working)
                now[id] = b.progress;
            else if (far[id] > 0.9 && ready)
                note(["folder-download-symbolic", "emblem-downloads-symbolic", "document-save-symbolic"], "Download finished", shell.nameOf(id), 4200);
        }
        far = now;
    }

    // ---- Battery ----

    readonly property var battery: UPower.displayDevice?.isLaptopBattery ? UPower.displayDevice : null
    readonly property int charge: Math.round((battery?.percentage ?? 1) * 100)
    readonly property bool unplugged: battery !== null && UPower.onBattery

    onUnpluggedChanged: if (ready && battery && !unplugged) note(["battery-good-charging-symbolic", "battery-symbolic"], "Charging", `${charge}%`, 3000)
    onChargeChanged: if (ready && unplugged && [20, 10, 5].includes(charge)) note(["battery-caution-symbolic", "battery-low-symbolic"], "Battery low", `${charge}% left`, 6000)

    // ---- Headphones and the like ----

    // On its own, as Quickshell may have been built without it
    Loader {
        id: devices

        active: live.active
        source: "Devices.qml"
    }

    Connections {
        target: devices.item
        ignoreUnknownSignals: true

        function onArrived(name: string, charge: int): void {
            if (live.ready)
                live.note(["audio-headphones-symbolic", "bluetooth-symbolic", "bluetooth-active-symbolic"], name, charge >= 0 ? `Connected, ${charge}%` : "Connected", 3600);
        }
    }
}
