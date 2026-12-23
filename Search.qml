import QtQuick
import Quickshell
import Quickshell.Io

// Turns what is typed into the dock's icons: apps, open windows by their title, sums, and the web last.
// Ids starting with "=" are answers and with "?" web searches.
QtObject {
    id: search

    required property var shell
    property bool lookForFiles: true
    property string query: ""
    readonly property string wanted: query.trim().toLowerCase()
    property var used: ({}) // app id -> times opened from here

    readonly property var results: {
        if (!wanted)
            return [];
        const found = [];
        for (const e of DesktopEntries.applications.values) {
            const s = e.noDisplay ? 0 : score(e);
            if (s)
                found.push([e.id, s + Math.min(9, used[e.id] ?? 0)]);
        }
        // Nothing with those letters in its name: perhaps one of them is wrong
        if (wanted.length > 3 && !found.some(f => f[1] >= 60))
            for (const e of DesktopEntries.applications.values)
                if (!e.noDisplay && !found.some(f => f[0] === e.id) && e.name.toLowerCase().split(/[\s\-_.]+/).some(slipped))
                    found.push([e.id, 45 + Math.min(9, used[e.id] ?? 0)]);
        for (const id in shell.windowsByApp)
            if (!found.some(f => f[0] === id) && titled(id))
                found.push([id, 55]);
        found.sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
        const sum = answer(query) ?? converted(query);
        const time = timer(query);
        const acts = Object.keys(actions).filter(a => wanted.length > 2 && actions[a].words.some(w => w.startsWith(wanted)));
        // Exactly the word comes first; the start of one after any apps
        const exact = acts.filter(a => actions[a].words.includes(wanted)).map(a => "!" + a);
        const near = acts.map(a => "!" + a).filter(a => !exact.includes(a));
        const apps = found.slice(0, 7).map(f => f[0]);
        return [...sum === null ? [] : ["=" + sum], ...time ? ["!timer:" + time] : [], ...exact, ...apps, ...filesFor(wanted, Math.max(2, 7 - apps.length)), ...near, "?" + query.trim()];
    }

    // ---- Files ----

    property var files: [] // paths, newest first; only ever kept in memory

    function look(): void {
        if (lookForFiles)
            finding.running = true;
        else
            files = [];
    }

    // Every word has to be in the name. Names that start with the first come first, then the newest
    function filesFor(text: string, most: int): var {
        if (text.length < 3 || !lookForFiles)
            return [];
        const words = text.split(/\s+/);
        const first = [], rest = [];
        for (const f of files) {
            const name = f.slice(f.lastIndexOf("/") + 1).toLowerCase();
            if (words.every(w => name.includes(w)))
                (name.startsWith(words[0]) ? first : rest).push("%" + f);
            if (first.length >= most)
                break;
        }
        return [...first, ...rest].slice(0, most);
    }

    readonly property Process finding: Process {
        command: ["sh", "-c", `for d in DESKTOP DOCUMENTS DOWNLOAD PICTURES MUSIC VIDEOS; do
                d=$(xdg-user-dir $d) && [ "$d" != "$HOME" ] && [ -d "$d" ] && printf '%s\\0' "$d"
            done | sort -zu | xargs -0r sh -c 'find "$@" -maxdepth 5 \\( -name ".?*" -o -name node_modules -o -name __pycache__ \\) -prune -o -type f -printf "%T@\\t%p\\n"' sh | sort -rn | head -n 30000 | cut -f2-`]
        stdout: StdioCollector {
            onStreamFinished: search.files = text.split("\n").filter(f => f)
        }
    }

    // ---- Things to do ----

    signal timed(seconds: int)

    property string sure: "" // asked for once; restarting and the like want Enter twice

    onQueryChanged: sure = ""

    readonly property var actions: ({
            lock: { name: "Lock the Screen", icon: "system-lock-screen", words: ["lock"], run: ["loginctl", "lock-session"] },
            sleep: { name: "Sleep", icon: "system-suspend", words: ["sleep", "suspend"], run: ["systemctl", "suspend"] },
            logout: { name: "Log Out", icon: "system-log-out", words: ["log out", "logout", "sign out"], twice: true, run: ["sh", "-c", 'loginctl terminate-session "${XDG_SESSION_ID:-$(loginctl show-user "$USER" -p Display --value)}"'] },
            restart: { name: "Restart", icon: "system-reboot", words: ["restart", "reboot"], twice: true, run: ["systemctl", "reboot"] },
            off: { name: "Shut Down", icon: "system-shutdown", words: ["shut down", "shutdown", "power off"], twice: true, run: ["systemctl", "poweroff"] }
        })

    function sayAction(id: string): string {
        if (id.startsWith("!timer:"))
            return `Start a timer for ${sayTime(Number(id.slice(7)))}`;
        const a = actions[id.slice(1)];
        return sure === id ? `Press Enter again to ${a.name.toLowerCase()}` : a.name;
    }

    function actionIcon(id: string): string {
        return id === "&timer" || id.startsWith("!timer:") ? "alarm-symbolic" : actions[id.slice(1)].icon;
    }

    // Says whether it is done, or wants asking again
    function act(id: string): bool {
        if (id.startsWith("!timer:")) {
            timed(Number(id.slice(7)));
            return true;
        }
        const a = actions[id.slice(1)];
        if (a.twice && sure !== id) {
            sure = id;
            return false;
        }
        Quickshell.execDetached(a.run);
        return true;
    }

    function sayTime(s: int): string {
        const part = (n, word) => n ? [`${n} ${word}${n === 1 ? "" : "s"}`] : [];
        return [...part(Math.floor(s / 3600), "hour"), ...part(Math.floor(s / 60) % 60, "minute"), ...part(s % 60, "second")].join(" ");
    }

    // "timer 5m", "timer 1h 30m", "20 min timer", "timer 10"
    function timer(text: string): int {
        const t = text.trim().toLowerCase();
        if (!/^timer\b|\btimer$/.test(t))
            return 0;
        const rest = t.replace(/^timer|timer$/, "").replace(/\b(for|of|a)\b/g, "").trim();
        if (/^\d+(\.\d+)?$/.test(rest))
            return Math.min(86400, Math.round(rest * 60));
        let sum = 0;
        const left = rest.replace(/(\d+(?:\.\d+)?)\s*(hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)\b/g, (_, n, u) => {
            sum += n * (u[0] === "h" ? 3600 : u[0] === "m" ? 60 : 1);
            return "";
        });
        return left.trim() ? 0 : Math.min(86400, Math.round(sum));
    }

    readonly property var units: {
        const all = {};
        const add = (kind, size, names) => names.split(" ").forEach(n => all[n] = [kind, size]);
        add("length", 0.001, "mm millimetre millimetres millimeter millimeters");
        add("length", 0.01, "cm centimetre centimetres centimeter centimeters");
        add("length", 1, "m metre metres meter meters");
        add("length", 1000, "km kilometre kilometres kilometer kilometers");
        add("length", 0.0254, "in inch inches");
        add("length", 0.3048, "ft foot feet");
        add("length", 0.9144, "yd yard yards");
        add("length", 1609.344, "mi mile miles");
        add("weight", 0.001, "g gram grams");
        add("weight", 1, "kg kilo kilos kilogram kilograms");
        add("weight", 0.028349523125, "oz ounce ounces");
        add("weight", 0.45359237, "lb lbs pound pounds");
        add("volume", 0.001, "ml millilitre millilitres milliliter milliliters");
        add("volume", 1, "l litre litres liter liters");
        add("volume", 0.2365882365, "cup cups");
        add("volume", 3.785411784, "gal gallon gallons");
        add("speed", 1, "kmh km/h kph");
        add("speed", 1.609344, "mph");
        add("data", 1, "mb megabyte megabytes");
        add("data", 1000, "gb gigabyte gigabytes");
        add("data", 1000000, "tb terabyte terabytes");
        add("time", 1, "seconds second secs sec s");
        add("time", 60, "minutes minute mins min");
        add("time", 3600, "hours hour hrs hr h");
        add("time", 86400, "days day");
        add("time", 604800, "weeks week");
        return all;
    }

    // "10 km in miles", "70f to c"
    function converted(text: string): var {
        const m = /^(-?\d+(?:\.\d+)?)\s*(\S+?)\s+(?:in|to|as|=)\s+(\S+)$/.exec(text.trim().toLowerCase().replace(/\u00b0/g, ""));
        if (!m)
            return null;
        const n = Number(m[1]);
        const say = v => String(Number(v.toPrecision(6)));
        const heat = { c: "c", celsius: "c", f: "f", fahrenheit: "f" };
        if (heat[m[2]] && heat[m[3]])
            return `${say(heat[m[2]] === heat[m[3]] ? n : heat[m[2]] === "c" ? n * 9 / 5 + 32 : (n - 32) * 5 / 9)} \u00b0${heat[m[3]].toUpperCase()}`;
        const a = units[m[2]], b = units[m[3]];
        return a && b && a[0] === b[0] ? `${say(n * a[1] / b[1])} ${m[3]}` : null;
    }

    // An open window of the app with the words in its title
    function titled(id: string): var {
        return wanted.length < 2 ? null : (shell.windowsByApp[id] ?? []).find(w => (w.title ?? "").toLowerCase().includes(wanted)) ?? null;
    }

    function score(e: var): int {
        const name = e.name.toLowerCase();
        const open = shell.windowsByApp[e.id] ? 5 : 0;
        if (name === wanted)
            return 120 + open;
        if (name.startsWith(wanted))
            return 100 + open;
        const words = name.split(/[\s\-_.]+/);
        if (words.some(w => w.startsWith(wanted)))
            return 80 + open;
        if (words.length > 1 && words.map(w => w[0] ?? "").join("").startsWith(wanted))
            return 75 + open;
        if (name.includes(wanted))
            return 60 + open;
        if (wanted.length > 2 && [e.genericName, ...(e.keywords ?? [])].some(k => (k ?? "").toLowerCase().split(/[\s\-_]+/).some(w => w.startsWith(wanted))))
            return 40 + open;
        // Letters in order, starting with the first: "vscd" for VSCodium
        if (wanted.length > 2 && name[0] === wanted[0]) {
            let at = 0;
            for (const c of name)
                if (c === wanted[at])
                    at++;
            if (at === wanted.length)
                return 20 + open;
        }
        return 0;
    }

    // Whether a word starts with what is typed but for one letter: another, one too many, one missing, or two
    // the wrong way round
    function slipped(word: string): bool {
        let i = 0;
        while (i < wanted.length && wanted[i] === word[i])
            i++;
        const rest = wanted.slice(i + 1);
        return i < word.length && (word.startsWith(rest, i + 1) || word.startsWith(rest, i) || word.startsWith(wanted.slice(i), i + 1) || wanted[i] === word[i + 1] && wanted[i + 1] === word[i] && word.startsWith(wanted.slice(i + 2), i + 2));
    }

    // The answer to a sum, or null if it isn't one
    function answer(text: string): var {
        const s = text.replace(/\s|,(?=\d{3})/g, "").replace(/\u00d7/g, "*").replace(/\u00f7/g, "/").replace(/\*\*/g, "^").replace(/^=/, "");
        if (!/^[\d.+\-*/^%()]+$/.test(s) || !/\d.*[+\-*/^%]/.test(s))
            return null;
        let at = 0;
        const eat = c => s[at] === c && ++at;
        function sum() {
            let v = product();
            for (;;) {
                if (eat("+"))
                    v += product();
                else if (eat("-"))
                    v -= product();
                else
                    return v;
            }
        }
        function product() {
            let v = power();
            for (;;) {
                if (eat("*"))
                    v *= power();
                else if (eat("/"))
                    v /= power();
                else if (s[at] === "%" && /[\d(]/.test(s[at + 1] ?? "") && eat("%"))
                    v %= power();
                else
                    return v;
            }
        }
        function power() {
            if (eat("-"))
                return -power();
            let v = one();
            while (eat("%"))
                v /= 100;
            return eat("^") ? v ** power() : v;
        }
        function one() {
            if (eat("(")) {
                const v = sum();
                return eat(")") ? v : NaN;
            }
            const n = /^(\d+\.?\d*|\.\d+)/.exec(s.slice(at));
            if (!n)
                return NaN;
            at += n[0].length;
            return Number(n[0]);
        }
        const v = sum();
        return at === s.length && Number.isFinite(v) ? String(Number(v.toPrecision(12))) : null;
    }

    function opened(id: string): void {
        used = Object.assign({}, used, { [id]: (used[id] ?? 0) + 1 });
    }
}
