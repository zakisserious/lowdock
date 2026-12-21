import QtQuick
import Quickshell

// Turns what is typed into the dock's icons: apps, open windows by their title, sums, and the web last.
// Ids starting with "=" are answers and with "?" web searches.
QtObject {
    id: search

    required property var shell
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
        for (const id in shell.windowsByApp)
            if (!found.some(f => f[0] === id) && titled(id))
                found.push([id, 55]);
        found.sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
        const sum = answer(query);
        return [...sum === null ? [] : ["=" + sum], ...found.slice(0, 7).map(f => f[0]), "?" + query.trim()];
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
