import QtQuick
import Quickshell

// Everyday tools with a place on the dock: a shelf for files, what was copied, the weather and how busy the
// computer is. All are off to begin with, and one that is off isn't even loaded.
Scope {
    id: tools

    required property var shell
    required property var config
    required property bool seen // whether a dock is in sight. Nothing is asked or measured while none is

    readonly property list<string> ids: [...(config.weather ? ["&weather"] : []), ...(config.stats ? ["&stats"] : []), ...(config.clipboard ? ["&clipboard"] : []), ...(config.shelf ? ["&shelf"] : [])]

    readonly property var shelf: shelfLoader.item
    readonly property var clips: clipsLoader.item
    readonly property var weather: weatherLoader.item
    readonly property var stats: statsLoader.item

    property bool dragging: false // a file is on its way from the shelf to another app

    function has(id: string): bool {
        return ids.includes(id);
    }

    // Those that show something that changes, over their icon or instead of it
    function hasFace(id: string): bool {
        return id === "&weather" || id === "&stats";
    }

    // Where dropped files go. The shelf also takes what lands on something that can do nothing with files.
    function target(id: string): string {
        return config.shelf && (!id || /^[|&=?!%^]/.test(id)) ? "&shelf" : id;
    }

    function nameOf(id: string): string {
        if (id === "&shelf")
            return shelf?.files.length ? `Shelf, ${shelf.files.length} file${shelf.files.length === 1 ? "" : "s"}` : "Shelf";
        if (id === "&clipboard")
            return config.clipboardPaused ? "Clipboard, paused" : "Clipboard";
        if (id === "&weather")
            return !weather?.place ? "Weather" : weather.now ? `${weather.degrees(weather.now.warmth)}, ${weather.say(weather.now.code).toLowerCase()} in ${weather.shortPlace}` : `Weather in ${weather.shortPlace}`;
        return stats?.summary ?? "System";
    }

    function iconOf(id: string): string {
        const name = id === "&weather" ? weather?.now ? weather.icon(weather.now.code, weather.now.day) : "weather-partly" : id === "&shelf" && shelf?.files.length ? "shelf-full" : id.slice(1);
        return Qt.resolvedUrl(`${name}.svg`).toString();
    }

    function viewOf(id: string): string {
        return ({ "&shelf": "ShelfView.qml", "&clipboard": "ClipsView.qml", "&weather": "WeatherView.qml", "&stats": "StatsView.qml" })[id] ?? "";
    }

    function menuFor(id: string): var {
        const rows = [{ text: "Open", run: () => shell.activate(id, false) }];
        if (id === "&shelf" && shelf?.files.length)
            rows.push({ text: "Take Everything Off", run: () => shelf.clear() });
        if (id === "&clipboard") {
            rows.push({ text: "Pause", checked: config.clipboardPaused, signs: [], run: () => shell.set("clipboardPaused", !config.clipboardPaused) });
            if (clips?.kept.length)
                rows.push({ text: "Clear", signs: ["edit-clear-all-symbolic", "edit-clear-symbolic"], run: () => clips.clear() });
        }
        if (id === "&weather")
            rows.push({ text: "Choose the Place\u2026", run: () => shell.openSettings() });
        if (id === "&stats")
            rows.push(...shell.monitors());
        return [...rows, {}, { text: "Remove from Dock", run: () => shell.set(id.slice(1), false) }];
    }

    LazyLoader {
        id: shelfLoader

        active: tools.config.shelf

        Shelf {}
    }

    LazyLoader {
        id: clipsLoader

        active: tools.config.clipboard

        Clips {
            paused: tools.config.clipboardPaused
        }
    }

    LazyLoader {
        id: weatherLoader

        active: tools.config.weather

        Weather {
            place: tools.config.weatherPlace?.name ? tools.config.weatherPlace : null
            fahrenheit: tools.config.weatherFahrenheit
            seen: tools.seen
        }
    }

    LazyLoader {
        id: statsLoader

        active: tools.config.stats

        Stats {
            seen: tools.seen
        }
    }
}
