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
        // Not all of them go by the name of their windows: Brave Origin's sound is only "brave"
        const near = plain => plain.length > 2 ? running.find(r => r.toLowerCase().split(/[.-]/).includes(plain)) : undefined;
        for (const name of names) {
            const plain = name.toLowerCase().replace(/[-.](bin|wrapped)$/, "");
            const id = running.find(r => r.toLowerCase() === plain) ?? running.find(r => r.toLowerCase().split(".").pop() === plain) ?? near(plain) ?? DesktopEntries.heuristicLookup(name)?.id;
            if (id)
                return id;
        }
        return "";
    }

    // Of an app by its id, or just these
    function streamsOf(of: var): var {
        return typeof of === "string" ? byApp[of] ?? [] : of ?? [];
    }

    // Which streams come from which of an app's windows: { of: a list for each window, rest: from none in
    // particular }. Programs don't say, but many call a stream what the window is called.
    function byWindow(id: string, windows: var): var {
        const all = byApp[id] ?? [];
        if (windows.length < 2)
            return { of: windows.map(() => all), rest: [] };
        const of = windows.map(() => []), rest = [];
        const titles = windows.map(w => (w.title ?? "").toLowerCase());
        for (const n of all) {
            const name = (n.properties?.["media.name"] ?? "").toLowerCase().trim();
            const fits = titles.map((t, i) => i).filter(i => name.length > 3 && titles[i].length > 3 && (titles[i].includes(name) || name.includes(titles[i])));
            (fits.length === 1 ? of[fits[0]] : rest).push(n);
        }
        return { of, rest };
    }

    function muted(of: var): bool {
        const all = streamsOf(of);
        return all.length > 0 && all.every(n => n.audio?.muted);
    }

    function toggle(of: var): void {
        const to = !muted(of);
        for (const n of streamsOf(of))
            if (n.audio)
                n.audio.muted = to;
    }

    // The loudest of its streams, which is most often the only one
    function loudness(of: var): real {
        return Math.max(0, ...(streamsOf(of)).map(n => n.audio?.volume ?? 0));
    }

    function setLoudness(of: var, to: real): void {
        for (const n of streamsOf(of))
            if (n.audio)
                n.audio.volume = Math.max(0, Math.min(1, to));
    }

    // Louder or quieter, each from where it was. Louder also ends being muted.
    function change(of: var, by: real): void {
        for (const n of streamsOf(of)) {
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
