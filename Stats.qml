import QtQuick
import Quickshell
import Quickshell.Io

// How busy the computer is, read from the kernel's own files every two seconds while a dock is in sight
Scope {
    id: stats

    required property bool seen

    property int processor: -1 // per cent, or -1 if not known yet
    property real memory: 0 // bytes in use
    property real memoryAll: 0
    readonly property real memoryPart: memoryAll ? memory / memoryAll : 0
    property int warmth: 0 // degrees Celsius, or 0 if nothing says
    property real down: -1 // bytes a second
    property real up: -1
    property var past: [] // the last of them: { processor, down, up }

    property var ticks: null // [busy, all] as last read
    property var bytes: null // [when, down, up]

    readonly property string summary: `${processor < 0 ? "" : `Processor ${processor}%, `}memory ${Math.round(memoryPart * 100)}%${warmth ? `, ${warmth}\u00b0` : ""}`

    function size(n: real): string {
        for (const [unit, name] of [[2 ** 30, "GB"], [2 ** 20, "MB"]])
            if (n >= unit)
                return `${(n / unit).toFixed(n < unit * 10 ? 1 : 0)} ${name}`;
        return `${Math.round(Math.max(0, n) / 1024)} KB`;
    }

    // The reads are of files in memory, so they are done at once
    component Kernel: FileView {
        blockAllReads: true
        printErrors: false
        preload: false

        function read(): string {
            reload();
            return text();
        }
    }

    Kernel { id: statFile; path: "/proc/stat" }
    Kernel { id: memoryFile; path: "/proc/meminfo" }
    Kernel { id: networkFile; path: "/proc/net/dev" }
    Kernel { id: warmthFile }

    Component {
        id: kernel

        Kernel {}
    }

    Timer {
        interval: 2000
        repeat: true
        triggeredOnStart: true
        running: stats.seen
        onTriggered: stats.look()
    }

    function look(): void {
        const t = statFile.read().split("\n")[0].trim().split(/\s+/).slice(1, 9).map(Number);
        const all = t.reduce((a, b) => a + b, 0), busy = all - t[3] - (t[4] ?? 0);
        if (ticks && all > ticks[1])
            processor = Math.max(0, Math.min(100, Math.round((busy - ticks[0]) / (all - ticks[1]) * 100)));
        ticks = [busy, all];

        const text = memoryFile.read();
        const kb = name => Number(new RegExp(`^${name}:\\s+(\\d+)`, "m").exec(text)?.[1] ?? 0) * 1024;
        memoryAll = kb("MemTotal");
        memory = memoryAll - (kb("MemAvailable") || kb("MemFree"));

        if (warmthFile.path)
            warmth = Math.round(Number(warmthFile.read()) / 1000) || 0;

        // Real ones, as what goes through a tunnel or bridge goes through one of these too
        const lines = networkFile.read().split("\n").slice(2).map(l => l.trim().split(/[:\s]+/)).filter(l => l.length > 9 && l[0] !== "lo");
        const real = lines.filter(l => /^(en|eth|wl|ww|usb)/.test(l[0]));
        const sum = i => (real.length ? real : lines).reduce((n, l) => n + Number(l[i]), 0);
        const at = Date.now(), d = sum(1), u = sum(9);
        if (bytes && at > bytes[0]) {
            const s = (at - bytes[0]) / 1000;
            down = Math.max(0, (d - bytes[1]) / s);
            up = Math.max(0, (u - bytes[2]) / s);
        }
        bytes = [at, d, u];
        if (processor >= 0)
            past = [...past, { processor, down, up }].slice(-40);
    }

    // Which file has the processor's temperature
    Component.onCompleted: {
        const file = kernel.createObject(stats);
        const read = path => {
            file.path = path;
            return file.text().trim();
        };
        const found = [];
        for (let i = 0; i < 24; i++) {
            const place = ["k10temp", "zenpower", "coretemp", "cpu_thermal", "soc_thermal"].indexOf(read(`/sys/class/hwmon/hwmon${i}/name`));
            if (place >= 0)
                found.push([place, `/sys/class/hwmon/hwmon${i}/temp1_input`]);
        }
        for (let i = 0; i < 24 && !found.length; i++) {
            const place = [/x86_pkg_temp/, /cpu|soc/i, /acpitz/].findIndex(r => r.test(read(`/sys/class/thermal/thermal_zone${i}/type`)));
            if (place >= 0)
                found.push([place, `/sys/class/thermal/thermal_zone${i}/temp`]);
        }
        file.destroy();
        warmthFile.path = found.sort((a, b) => a[0] - b[0])[0]?.[1] ?? "";
    }
}
