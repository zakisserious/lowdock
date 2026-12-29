import QtQuick
import Quickshell
import Quickshell.Io

// The words of the song that plays, line by line, from lrclib.net. That is sent the names of the song, artist
// and album and how long it is, so nothing is asked unless it was switched on and somebody is looking.
Scope {
    id: lyrics

    required property var player
    required property bool active
    property bool always: false // also with no LyricLine in sight
    property int viewers: 0 // LyricLines in sight

    // "asking", "found" or "none"; "failed" may be tried again, and "" hasn't been asked
    property string found: ""
    property var lines: [] // { at, text }, in order
    property int index: -1
    readonly property string line: lines[index]?.text ?? ""
    readonly property string ahead: index + 1 < lines.length ? lines[index + 1].text || "\u266a" : "" // the one after it
    property int word: 0 // how many of its words have been sung or are now
    property bool plain: false // a slow computer lights up the whole line at once
    readonly property bool wanted: active && player !== null && (always || viewers > 0)
    readonly property bool room: active && (found === "asking" || found === "found")

    readonly property int length: player?.lengthSupported ? Math.round(player.length) : 0
    readonly property string song: active && player?.trackTitle && player.trackArtist ? [player.trackTitle, player.trackArtist, player.trackAlbum ?? "", length].join("\n") : ""
    readonly property string dir: `${Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache"}/lowdock/lyrics`
    property string key: "" // of the song that is looked for
    property real notBefore: 0 // the server is left alone after it failed

    onSongChanged: {
        found = "";
        lines = [];
        index = -1;
        key = "";
        look();
    }
    onWantedChanged: {
        look();
        settle();
    }

    function look(): void {
        if (wanted && song && (!found || found === "failed"))
            wait.restart();
        else
            wait.stop();
    }

    // Players change the title, artist and length one by one, and some songs are only skipped
    Timer {
        id: wait

        interval: 700
        onTriggered: {
            lyrics.key = Qt.md5(lyrics.song);
            lyrics.found = "asking";
            const path = `${lyrics.dir}/${lyrics.key}.lrc`;
            if (file.path === path)
                file.reload();
            else
                file.path = path;
        }
    }

    // What was found before. One with no times in it says that there is nothing.
    FileView {
        id: file

        printErrors: false
        onLoaded: {
            if (lyrics.found !== "asking")
                return;
            if (text().trim() === "[none]") // from before 1.8.4, which looked less well
                lyrics.ask();
            else
                lyrics.use(text());
        }
        onLoadFailed: if (lyrics.found === "asking") lyrics.ask()
    }

    function ask(): void {
        if (Date.now() < notBefore) {
            found = "failed";
            return;
        }
        if (asker.running) // about the last song; it looks again when that is done
            return;
        asker.about = key;
        const [title, artist, album, length] = song.split("\n");
        // Searched for without what only this release calls it: "(feat. Somebody)", " - 2011 Remaster"
        const plain = title.replace(/\s*[(\[](?:feat|ft|with|prod)\b[^)\]]*[)\]]/gi, "").replace(/\s+(?:-\s+|[(\[])[^()\[\]]*\b(?:remaster(?:ed)?|version|edit|mono|stereo|deluxe)\b[^()\[\]]*[)\]]?\s*$/i, "").trim() || title;
        const names = ["--data-urlencode", `track_name=${title}`, "--data-urlencode", `artist_name=${artist}`];
        const more = [...(album ? ["--data-urlencode", `album_name=${album}`] : []), ...(length > 0 ? ["--data-urlencode", `duration=${length}`] : [])];
        asker.length = Number(length);
        asker.command = ["sh", "-c", asker.script, "sh", dir, String(more.length), plain, ...more, ...names];
        asker.running = true;
    }

    Process {
        id: asker

        property string about: ""
        property int length: 0

        // Keeps the newest 200, and forgets after a month that there was nothing. Then the very song, or
        // else what goes by that name, as albums have more than one.
        readonly property string script: `mkdir -p -- "$1" && cd -- "$1" || exit
ls -t | tail -n +200 | while IFS= read -r f; do rm -f -- "$f"; done
find . -name '*.lrc' -size -8c -mtime +30 -delete
n=$2 plain=$3; shift 3
get() { curl -s --proto =https --max-time 12 --max-filesize 3M -A lowdock -w '\\n%{http_code}' -G "$@"; }
out=$(get "$@" https://lrclib.net/api/get)
case $out in
*404 | *'"syncedLyrics":null'*200) shift "$n"
    out=$(get --data-urlencode "track_name=$plain" "$3" "$4" https://lrclib.net/api/search) ;;
esac
printf '%s' "$out"`

        stdout: StdioCollector {
            onStreamFinished: lyrics.answer(asker.about, text)
        }
        onExited: if (lyrics.found === "asking" && about !== lyrics.key) lyrics.ask()
    }

    function answer(about: string, text: string): void {
        if (about !== key || found !== "asking")
            return;
        const end = text.lastIndexOf("\n");
        const code = Number(text.slice(end + 1));
        let words = "";
        try {
            if (code !== 200 && code !== 404)
                throw `it said ${code}`;
            if (code === 200)
                words = pick(JSON.parse(text.slice(0, end)), asker.length);
        } catch (e) {
            notBefore = Date.now() + 5 * 60000;
            found = "failed";
            return;
        }
        file.setText(words || "[no]");
        use(words);
    }

    // The one song, or of a list the one that is as long
    function pick(json: var, length: int): string {
        const all = Array.isArray(json) ? json.filter(s => s && length > 0 && Math.abs(s.duration - length) <= 3) : [json];
        const words = all.find(s => typeof s?.syncedLyrics === "string" && s.syncedLyrics)?.syncedLyrics ?? "";
        return words.length < 60000 && parse(words).length ? words : "";
    }

    function use(words: string): void {
        lines = parse(words);
        index = -1;
        found = lines.length ? "found" : "none";
        settle();
    }

    // LRC: "[01:23.45]Words", at times with more than one time before them, or a time in front of each word
    function parse(words: string): var {
        const out = [];
        let shift = 0;
        for (const row of words.split(/\r?\n/).slice(0, 2000)) {
            const offset = /^\s*\[offset:\s*([+-]?\d+)\s*\]/i.exec(row);
            if (offset)
                shift = Number(offset[1]) / 1000; // more is sooner
            const times = [];
            let rest = row.trim();
            for (let m; m = /^\[(\d{1,3}):(\d{1,2}(?:[.:]\d{1,3})?)\]\s*/.exec(rest); rest = rest.slice(m[0].length))
                times.push(m[1] * 60 + Number(m[2].replace(":", ".")));
            // Some come with a time for each word
            const marks = (rest.match(/<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>(?=\s*[^<\s])/g) ?? []).map(m => {
                const at = m.slice(1, -1).split(":");
                return at[0] * 60 + Number(at.slice(1).join("."));
            });
            const text = rest.replace(/<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>/g, "").replace(/\s+/g, " ").trim().slice(0, 300);
            for (const at of times)
                out.push({ at, text, marks: times.length === 1 && marks.length === text.split(" ").length ? marks : [] });
        }
        for (const l of out) {
            l.at = Math.max(0, l.at - shift);
            l.marks = l.marks.map(m => m - shift);
        }
        return out.sort((a, b) => a.at - b.at);
    }

    // ---- The line that is sung now ----

    // Sets it, and wakes up again when the next is due
    function settle(): void {
        next.stop();
        if (!wanted || !lines.length)
            return;
        const at = player.position + 0.12; // it takes that long to come up
        let i = -1;
        while (i + 1 < lines.length && lines[i + 1].at <= at)
            i++;
        index = i;
        sing();
        if (!player.isPlaying || i + 1 >= lines.length)
            return;
        next.interval = Math.max(20, Math.min(3600000, (lines[i + 1].at - at) / (player.rate > 0 ? player.rate : 1) * 1000 + 10));
        next.start();
    }

    // When each word of a line is due. Without times of their own, by how long they are: people sing about 13
    // letters a second, or faster if the next line comes sooner
    function dues(i: int): var {
        const l = lines[i];
        if (l.marks.length)
            return l.marks;
        const words = l.text.split(" "), all = l.text.length + 1;
        const time = Math.min((lines[i + 1]?.at ?? l.at + 5) - l.at - 0.15, all / 13 + 0.3);
        let before = 0;
        return words.map(w => {
            const at = l.at + Math.max(0, time) * before / all;
            before += w.length + 1;
            return at;
        });
    }

    function sing(): void {
        later.stop();
        if (index < 0 || !line) {
            word = 0;
            return;
        }
        const all = dues(index), at = player.position + 0.12;
        const n = plain ? all.length : all.filter(t => t <= at).length;
        word = n;
        if (n >= all.length || !player.isPlaying)
            return;
        later.interval = Math.max(20, (all[n] - at) / (player.rate > 0 ? player.rate : 1) * 1000 + 5);
        later.start();
    }

    Timer {
        id: later

        onTriggered: lyrics.sing()
    }

    Timer {
        id: next

        onTriggered: lyrics.settle()
    }

    Connections {
        target: lyrics.wanted ? lyrics.player : null

        function onPositionChanged(): void { // also when it was moved
            lyrics.settle();
        }

        function onPlaybackStateChanged(): void {
            lyrics.settle();
        }

        function onRateChanged(): void {
            lyrics.settle();
        }
    }
}
