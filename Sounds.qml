import QtQuick
import Quickshell
import Quickshell.Services.Pipewire

// Which apps are playing sound
Scope {
    id: sounds

    required property var shell
    property bool active: false

    readonly property var streams: active ? Pipewire.nodes.values.filter(n => n.type === PwNodeType.AudioOutStream) : []

    // App id -> its streams
    readonly property var byApp: {
        const map = {};
        for (const n of streams) {
            const id = appOf(n);
            if (id)
                map[id] = [...(map[id] ?? []), n];
        }
        return map;
    }

    function appOf(node: var): string {
        const p = node.properties ?? {};
        const names = [p["pipewire.access.portal.app_id"], p["application.id"], p["application.process.binary"], p["application.name"], node.name].filter(n => n);
        const running = Object.keys(shell.windowsByApp);
        for (const name of names) {
            const plain = name.toLowerCase().replace(/[-.](bin|wrapped)$/, "");
            const id = running.find(r => r.toLowerCase() === plain) ?? running.find(r => r.toLowerCase().split(".").pop() === plain) ?? DesktopEntries.heuristicLookup(name)?.id;
            if (id)
                return id;
        }
        return "";
    }

    function muted(id: string): bool {
        const all = byApp[id] ?? [];
        return all.length > 0 && all.every(n => n.audio?.muted);
    }

    function toggle(id: string): void {
        const to = !muted(id);
        for (const n of byApp[id] ?? [])
            if (n.audio)
                n.audio.muted = to;
    }

    // The loudest of its streams, which is most often the only one
    function loudness(id: string): real {
        return Math.max(0, ...(byApp[id] ?? []).map(n => n.audio?.volume ?? 0));
    }

    function setLoudness(id: string, to: real): void {
        for (const n of byApp[id] ?? [])
            if (n.audio)
                n.audio.volume = Math.max(0, Math.min(1, to));
    }

    // Louder or quieter, each from where it was. Louder also ends being muted.
    function change(id: string, by: real): void {
        for (const n of byApp[id] ?? []) {
            if (!n.audio)
                continue;
            n.audio.volume = Math.max(0, Math.min(Math.max(1, by > 0 ? n.audio.volume : 0), n.audio.volume + by));
            if (by > 0)
                n.audio.muted = false;
        }
    }

    PwObjectTracker {
        objects: sounds.streams
    }
}
