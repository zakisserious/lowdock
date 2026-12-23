import QtQuick
import Quickshell.Io

// The files opened last, from the list that apps keep for the desktop. Read once, when this is made, and only its
// last 2 MB. Files that are gone, and those an app calls private, are left out.
QtObject {
    id: recent

    required property var shell
    property int most: 6
    property var files: [] // { path, when, picture }, the latest first
    property var maybe: []

    function plain(uri: string): string {
        try {
            const path = decodeURIComponent(uri.replace(/^file:\/\/(localhost)?/, ""));
            return path[0] === "/" && !/[\n\r\t]/.test(path) ? path : "";
        } catch (e) {
            return ""; // not UTF-8
        }
    }

    readonly property Process reading: Process {
        running: true
        command: ["sh", "-c", `tail -c 2000000 "\${XDG_DATA_HOME:-$HOME/.local/share}/recently-used.xbel" 2>/dev/null | awk -v RS='</bookmark>' '
            /<bookmark:private/ { next }
            match($0, /<bookmark [^>]*href="file:[^>]*>/) {
                t = substr($0, RSTART, RLENGTH)
                u = t; sub(/.*href="/, "", u); sub(/".*/, "", u)
                m = t; if (sub(/.*modified="/, "", m)) sub(/".*/, "", m); else m = ""
                print m "\\t" u
            }' | sort -r | head -n 40`]

        stdout: StdioCollector {
            onStreamFinished: {
                const all = [];
                for (const line of text.split("\n")) {
                    const [when, link] = line.split("\t");
                    const uri = (link ?? "").replace(/&apos;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
                    const path = recent.plain(uri);
                    if (path && !all.some(f => f.path === path))
                        all.push({ path, when: Date.parse(when) || 0, small: Qt.md5(uri) + ".png" });
                }
                recent.maybe = all;
                // Which are still there, and what to show for a photo: the desktop's own small picture, or the file
                // if it isn't too large to load. A disk that doesn't answer isn't waited for
                looking.command = ["timeout", "3", "sh", "-c", `most=$1 small=\${XDG_CACHE_HOME:-$HOME/.cache}/thumbnails; shift
                    while [ $# -gt 1 ] && [ "$most" -gt 0 ]; do
                        if [ -f "$1" ]; then
                            most=$((most - 1)); p=
                            if [ -f "$small/normal/$2" ]; then p=$small/normal/$2
                            elif [ -f "$small/large/$2" ]; then p=$small/large/$2
                            elif [ "$(stat -Lc %s -- "$1")" -lt 8000000 ]; then p=$1; fi
                            printf '%s\\t%s\\n' "$1" "$p"
                        fi
                        shift 2
                    done`, "sh", String(recent.most), ...[].concat(...all.map(f => [f.path, f.small]))];
                looking.running = all.length > 0;
            }
        }
    }

    readonly property Process looking: Process {
        id: looking

        stdout: StdioCollector {
            onStreamFinished: recent.files = text.split("\n").filter(l => l).map(l => {
                const [path, picture] = l.split("\t");
                return {
                    path,
                    when: recent.maybe.find(f => f.path === path)?.when ?? 0,
                    picture: picture && recent.shell.isPicture(path) ? recent.shell.fileUrl(picture) : ""
                };
            })
        }
    }

    function ago(when: real): string {
        const m = Math.floor((Date.now() - when) / 60000);
        if (!when || m < 0)
            return "";
        const say = (n, word) => `${n} ${word}${n === 1 ? "" : "s"} ago`;
        return m < 1 ? "just now" : m < 60 ? `${m} min ago` : m < 1440 ? say(Math.floor(m / 60), "hour") : m < 43200 ? say(Math.floor(m / 1440), "day") : new Date(when).toLocaleDateString(Qt.locale(), Locale.ShortFormat);
    }
}
