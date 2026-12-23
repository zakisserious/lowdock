import QtQuick
import Quickshell
import Quickshell.Io

// What was copied, for as long as the dock runs. Kept in memory and written nowhere.
Scope {
    id: clips

    required property bool paused

    readonly property int most: 50
    readonly property int mostText: 8e6 // characters in all, of which pictures are the most
    property var kept: [] // { type, data }, newest first. A picture is in base64
    property string problem: "" // "missing" without wl-clipboard, "failed" where it can't watch

    function add(type: string, data: string): void {
        const all = [{ type, data }, ...kept.filter(c => c.type !== type || c.data !== data)].slice(0, most);
        let size = 0;
        kept = all.filter((c, i) => (size += c.data.length) <= mostText || i === 0);
    }

    function remove(clip: var): void {
        kept = kept.filter(c => c !== clip);
    }

    function clear(): void {
        kept = [];
    }

    // Through a pipe, as others can read what a program is started with. wl-copy puts it in a file until it is
    // copied over, so that goes in the runtime folder, which is in memory
    function copy(clip: var): void {
        copier.running = false;
        copier.said = clip.type === "text" ? clip.data : clip.data + "\n";
        copier.command = ["sh", "-c", 'export TMPDIR=$XDG_RUNTIME_DIR; if [ "$1" = text ]; then exec wl-copy -t text/plain; else base64 -d | wl-copy -t "$1"; fi', "sh", clip.type];
        copier.running = true;
    }

    Process {
        id: copier

        property string said

        stdinEnabled: true
        onStarted: {
            write(said);
            stdinEnabled = false;
        }
        onExited: {
            said = "";
            stdinEnabled = true;
        }
    }

    function retry(): void {
        if (!paused && !watcher.running)
            watcher.running = true;
    }

    property bool rested: false
    onPausedChanged: {
        if (paused)
            rested = true;
        problem = "";
        watcher.running = !paused;
    }
    Component.onCompleted: watcher.running = !paused

    // Runs a few lines whenever something is copied, which say it here on a line of its own. The kinds are asked
    // before and after reading, so that a password copied just then isn't taken for what was there before it.
    Process {
        id: watcher

        property real since: 0

        command: ["sh", "-c", 'command -v wl-paste >/dev/null || exit 127; exec wl-paste --watch sh -c "$1"', "sh", `
case $CLIPBOARD_STATE in sensitive|nil|clear) exit;; esac
trap '' PIPE
kinds() { wl-paste --list-types 2>/dev/null; }
export LC_ALL=C
types=$(kinds)
case $types in *x-kde-passwordManagerHint*) exit;; esac
if printf '%s' "$types" | grep -qiE '^(text/plain|text$|string$|utf8_string)'; then type=text most=100000 data=$(wl-paste -n -t text 2>/dev/null | head -c 100001; echo x) data=\${data%x}
else type=$(printf '%s' "$types" | grep -m1 -E '^image/(png|jpeg|webp|gif|bmp)$') || exit
most=1333336 data=$(wl-paste -n -t "$type" 2>/dev/null | head -c 1000001 | base64 -w0); fi
[ -n "$data" ] && [ \${#data} -le $most ] && [ "$types" = "$(kinds)" ] || exit
printf '%s %s\\036' "$type" "$data" || kill $PPID
`]
        onStarted: {
            since = Date.now();
            clips.problem = "";
        }
        onExited: code => {
            if (!clips.paused)
                clips.problem = code === 127 ? "missing" : "failed";
        }

        stdout: SplitParser {
            splitMarker: "\u001e"
            onRead: line => {
                // It begins with what is there already. After a pause, that is what wasn't meant to be kept
                if (clips.paused || clips.rested && Date.now() - watcher.since < 1000)
                    return;
                const [, type, data] = /^(text|image\/\w+) ([^]*)$/.exec(line) ?? [];
                if (data?.trim())
                    clips.add(type, data);
            }
        }
    }
}
