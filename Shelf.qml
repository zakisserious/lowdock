import QtQuick
import Quickshell
import Quickshell.Io

// Files kept at hand. Only their addresses: nothing here moves, changes or deletes a file.
Scope {
    id: shelf

    readonly property int most: 100
    property var files: [] // file:// addresses, newest first
    property var kinds: ({}) // address -> "folder" or "gone", as last looked at

    function add(urls: var): void {
        // Qt gives them with spaces and accents in them, which other apps may not take
        const fresh = [...new Set(urls)].filter(u => u.startsWith("file://")).map(u => encodeURI(u).replace(/%25/g, "%"));
        if (fresh.length)
            keep([...fresh, ...files.filter(f => !fresh.includes(f))].slice(0, most));
    }

    function remove(url: string): void {
        keep(files.filter(f => f !== url));
    }

    function clear(): void {
        keep([]);
    }

    function keep(list: var): void {
        files = list;
        folder.running = true;
        look();
    }

    // A name that isn't UTF-8 can't be written here, but its address still works
    function pathOf(url: string): string {
        try {
            return decodeURIComponent(url.slice(7));
        } catch (e) {
            return "";
        }
    }

    function nameOf(url: string): string {
        return (pathOf(url) || url).replace(/\/$/, "").split("/").pop() || "/";
    }

    // Which are folders, and which have since gone
    function look(): void {
        if (looking.running) {
            looking.again = true;
            return;
        }
        looking.asked = files.filter(f => pathOf(f));
        if (looking.asked.length)
            looking.running = true;
    }

    Process {
        id: looking

        property var asked: []
        property bool again: false

        command: ["sh", "-c", 'for f; do if [ -d "$f" ]; then echo folder; elif [ -e "$f" ]; then echo; else echo gone; fi; done', "sh", ...asked.map(f => shelf.pathOf(f))]
        onExited: {
            if (!again)
                return;
            again = false;
            Qt.callLater(shelf.look);
        }

        stdout: StdioCollector {
            onStreamFinished: {
                const said = text.split("\n");
                const kinds = {};
                looking.asked.forEach((f, i) => kinds[f] = said[i]);
                shelf.kinds = kinds;
            }
        }
    }

    FileView {
        id: file

        path: `${Quickshell.env("XDG_STATE_HOME") || Quickshell.env("HOME") + "/.local/state"}/lowdock/shelf.json`
        blockLoading: true
        printErrors: false
        onLoaded: {
            try {
                shelf.files = JSON.parse(text()).filter(f => typeof f === "string" && f.startsWith("file://")).slice(0, shelf.most);
                shelf.look();
            } catch (e) {
                console.warn("Ignoring unreadable shelf.json:", e);
            }
        }
    }

    Process {
        id: folder

        command: ["mkdir", "-p", file.path.replace(/\/[^/]*$/, "")]
        onExited: file.setText(JSON.stringify(shelf.files))
    }
}
