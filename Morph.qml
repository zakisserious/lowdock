import QtQuick

// The player coming off the dock as one liquid with it. First it is only a round drop with the cover in it, on a
// neck that gets thinner the further it is pulled, bends after it, and snaps: each end springs back into what it
// hangs on, a bead falls back into the dock, and the drop springs open into the player. Near the dock again it
// closes, and they reach for each other. Let go of there it is swallowed. All places are on the screen, and nothing
// here runs once it has settled. The same as morph.rs of the Windows version.
QtObject {
    id: morph

    readonly property real reach: 104 // how far the neck goes before it snaps
    readonly property real near: 44 // and how near the player has to come for a new one
    readonly property real thick: 40 // on each side of its middle, to begin with
    readonly property real drop: 92 // how large that is

    property bool on: false
    property string goal: "stay" // where it was put or the pointer has it; "go" by itself to `to`; "sink" into the dock
    property point to
    property rect seed // what it comes out of or goes into: the cover on the dock, or the player beside it
    property rect dock // the dock's slab
    property rect home // and the cover on it
    property rect full // where the whole player would be
    property point hold: Qt.point(0.5, 0.5) // the place of the player, 0 to 1, that it grows around
    property bool small: false // over the dock, as large as the cover
    property bool held: false // the pointer has it
    property bool joined: false // the neck is there

    property real swell: 0 // 0 is the seed, 1 the drop
    property real grown: 0 // 0 is the drop, 1 the whole player
    property real ends: 0 // how much of each end is left after it snapped
    property real squash: 0 // how much wider and lower it is than it should be
    property var speed: ({}) // how fast each of these changes
    property point snapped
    property var mid: null // of the neck, which is a little late
    property var bead: null

    readonly property bool wide: seed.width > drop * 1.2 // it comes out of a player, not out of a cover
    readonly property bool hangs: on && (joined || ends > 0.02)
    readonly property rect body: bodyOf(full)
    readonly property real round: roundOf(body)

    signal rippled(at: point) // the edge of the dock moves there
    signal swallowed
    signal arrived

    function start(goal_: string, seed_: rect, out: bool, joined_: bool): void {
        goal = goal_;
        seed = seed_;
        swell = grown = out ? 1 : 0;
        ends = squash = 0;
        speed = {};
        mid = bead = null;
        joined = joined_;
        hold = Qt.point(0.5, 0.5);
        on = true;
    }

    // By itself from now on, opening around its middle
    function send(goal_: string, to_: point): void {
        const b = body;
        goal = goal_;
        to = to_;
        hold = Qt.point(0.5, 0.5);
        speed.x = speed.y = 0;
        full = Qt.rect(b.x + (b.width - full.width) / 2, b.y + (b.height - full.height) / 2, full.width, full.height);
    }

    function part(v: real): real {
        return Math.max(0, Math.min(1, v));
    }

    function mix(a: real, b: real, k: real): real {
        return a + (b - a) * k;
    }

    function between(a: point, b: point, k: real): point {
        return Qt.point(mix(a.x, b.x, k), mix(a.y, b.y, k));
    }

    function middle(r: rect): point {
        return Qt.point(r.x + r.width / 2, r.y + r.height / 2);
    }

    // The nearest place to `p` that is this deep inside of a rectangle
    function into(r: rect, p: point, deep: real): point {
        const c = middle(r), x = Math.max(0, r.width / 2 - deep), y = Math.max(0, r.height / 2 - deep);
        return Qt.point(c.x + Math.max(-x, Math.min(x, p.x - c.x)), c.y + Math.max(-y, Math.min(y, p.y - c.y)));
    }

    function apart(a: rect, b: rect): real {
        return Math.hypot(Math.max(0, a.x - b.x - b.width, b.x - a.x - a.width), Math.max(0, a.y - b.y - b.height, b.y - a.y - a.height));
    }

    function bodyOf(full: rect): rect {
        const k = Math.max(0, Math.min(wide ? 1 : 1.15, swell));
        const open = Math.max(0, Math.min(1.05, grown));
        const w = mix(mix(seed.width, drop, k), full.width, open), h = mix(mix(seed.height, drop, k), full.height, open);
        const most = 0.16 - 0.08 * open;
        const q = Math.max(-most, Math.min(most, squash));
        const wide_ = w * (1 + q * 0.5), tall = h * (1 - q);
        return Qt.rect(full.x + (full.width - w) * hold.x + (w - wide_) / 2, full.y + (full.height - h) * hold.y + (h - tall) / 2, wide_, tall);
    }

    function roundOf(b: rect): real {
        const half = Math.min(b.width, b.height) / 2, k = part(swell);
        const drop_ = wide ? mix(Math.min(14, half), half, k) : half * (0.5 + 0.5 * k); // what it comes out of has corners too
        return Math.min(half, mix(drop_, 22, part(grown)));
    }

    // Where the cover is on it, from its corner, and how round that is
    readonly property var cover: {
        const k = part(swell), open = part(grown), edge = mix(2, 6, k);
        let size = Math.min(body.width, body.height) - edge * 2;
        let x = (body.width - size) / 2, y = (body.height - size) / 2, r = round - edge;
        if (wide) {
            x = mix(14, x, k);
            y = mix(14, y, k);
            r = mix(12, r, k);
            size = mix(88, size, k);
        }
        size = mix(size, 88, open);
        return { x: mix(x, 12, open), y: mix(y, 10, open), size: Math.max(1, size), radius: Math.max(0, Math.min(size / 2, mix(r, 12, open))) };
    }

    // One step of a spring. Whatever is on one of these comes to rest exactly where it should
    function spring(name: string, to: real, pull: real, damp: real, near: real, time: real): void {
        let v = speed[name] ?? 0, at = morph[name];
        const steps = Math.ceil(time / 0.008), dt = time / steps;
        for (let i = 0; i < steps; i++) {
            v += (pull * (to - at) - damp * v) * dt;
            at += v * dt;
        }
        if (Math.abs(to - at) < near && Math.abs(v) < near * 20) {
            at = to;
            v = 0;
        }
        speed[name] = v;
        morph[name] = at;
    }

    // Where the neck begins, in the dock, and where it ends, in the player
    function endsOf(b: rect): var {
        const deep = thick + 16; // not at the very ends of the dock, which are round
        const from = into(b, into(dock, middle(b), deep), 46);
        return { dock: into(dock, from, deep), body: from };
    }

    property real x // of the player while it goes by itself, for spring()
    property real y

    function go(time: real): void {
        const sinks = goal === "sink";
        if (sinks)
            seed = home;
        else if (swell > 0.98)
            seed = Qt.rect(0, 0, 34, 34); // over the dock it is only the cover, as that is what it would be there
        const b = body, gap = apart(dock, b);
        // It only opens once it is free, and closes faster than that
        if (joined || small || sinks)
            spring("grown", 0, 520, 42, 0.004, time);
        else
            spring("grown", 1, 250, 22, 0.003, time);
        const away = small || sinks && gap < 6;
        spring("swell", away ? 0 : 1, away ? 210 : 330, away ? 27 : 23, 0.004, time);
        spring("squash", 0, 420, 13, 0.002, time);

        let there = false;
        if (goal !== "stay") {
            const c = middle(b), s = middle(seed);
            const at = sinks ? Qt.point(full.x + s.x - c.x, full.y + s.y - c.y) : to;
            x = full.x;
            y = full.y;
            spring("x", at.x, 95, 16.5, 0.4, time); // off at once, and a little past it
            spring("y", at.y, 95, 16.5, 0.4, time);
            full = Qt.rect(x, y, full.width, full.height);
            there = x === at.x && y === at.y;
        }

        const e = endsOf(b), centre = between(e.dock, e.body, 0.5);
        const late = () => ({ x: centre.x, y: centre.y, vx: 0, vy: 0 });
        if (mid) {
            const m = Object.assign({}, mid), steps = Math.ceil(time / 0.008), dt = time / steps;
            for (let i = 0; i < steps; i++) {
                m.vx += (520 * (centre.x - m.x) - 30 * m.vx) * dt;
                m.vy += (520 * (centre.y - m.y) - 30 * m.vy) * dt;
                m.x += m.vx * dt;
                m.y += m.vy * dt;
            }
            mid = m;
        }
        if (joined) {
            if (!mid)
                mid = late();
            if (gap > reach || goal === "stay" && !held) { // put down it lets go
                joined = false;
                ends = 1;
                speed.ends = 0;
                snapped = Qt.point(mid.x, mid.y);
                bead = { x: mid.x, y: mid.y, vx: 0, vy: 0 };
                mid = null;
                speed.squash = (speed.squash ?? 0) - 2.4;
                rippled(e.dock);
            }
        } else if (gap < near && ends <= 0.02 && (sinks || held)) {
            joined = true;
            mid = late();
            speed.squash = (speed.squash ?? 0) + 1.6;
            rippled(e.dock);
        }
        spring("ends", 0, 330, 30, 0.01, time);

        if (bead) {
            // Down is towards the dock, wherever that is
            const dx = e.dock.x - bead.x, dy = e.dock.y - bead.y, pull = 3400 * time / Math.max(1, Math.hypot(dx, dy));
            const v = { vx: bead.vx + dx * pull, vy: bead.vy + dy * pull };
            const at = Qt.point(bead.x + v.vx * time, bead.y + v.vy * time);
            if (apart(dock, Qt.rect(at.x, at.y, 0, 0)) <= 0) {
                bead = null;
                rippled(at);
            } else {
                bead = { x: at.x, y: at.y, vx: v.vx, vy: v.vy };
            }
        }

        const now = middle(body);
        if (sinks && grown < 0.05 && swell < 0.08 && now.x > seed.x - 8 && now.x < seed.x + seed.width + 8 && now.y > seed.y - 8 && now.y < seed.y + seed.height + 8) {
            on = false;
            rippled(middle(seed));
            swallowed();
        } else if (goal === "go" && there) {
            goal = "stay";
            arrived();
        }
        if (on && goal === "stay" && !held && !hangs && !bead && grown === 1 && swell === 1 && squash === 0)
            on = false;
    }

    // The liquid between the two: pieces of it, each from one place to another with a thickness at each end
    readonly property var neck: {
        if (!on)
            return [];
        const e = endsOf(body), far = Math.hypot(e.body.x - e.dock.x, e.body.y - e.dock.y);
        // It mustn't stick out behind what it hangs on. So where it is thicker than that, it begins nearer to the other
        const hung = (p, other, r, on_) => {
            const most = Math.max(1, Math.min(on_.width, on_.height) / 2 - 10);
            r = Math.min(r, most + far * 0.45);
            return { p: between(p, other, Math.max(0, r - most) / Math.max(1, far)), r };
        };
        const all = [];
        if (joined) {
            const u = part(apart(dock, body) / reach), end = thick * (1 - 0.4 * u);
            const a = hung(e.dock, e.body, end, dock), b = hung(e.body, e.dock, end, body);
            const m = mid ? Qt.point(mid.x, mid.y) : between(e.dock, e.body, 0.5);
            const waist = Math.min(a.r, b.r, Math.max(1.5, thick * 0.9 * Math.pow(1 - u, 1.9)));
            for (const s of [a, b]) {
                // No steeper than a round end can follow, or that would stand out as a ball
                const r = Math.min(s.r, waist + Math.hypot(s.p.x - m.x, s.p.y - m.y) * 0.5);
                for (let n = 0; n < 3; n++) // hollow on both sides, and not two straight pieces
                    all.push({ from: between(m, s.p, n / 3), to: between(m, s.p, (n + 1) / 3), r1: waist + (r - waist) * Math.pow(n / 3, 1.8), r2: waist + (r - waist) * Math.pow((n + 1) / 3, 1.8) });
            }
        } else if (ends > 0.02) {
            for (const s of [hung(e.dock, e.body, thick * 0.55, dock), hung(e.body, e.dock, thick * 0.55, body)])
                all.push({ from: s.p, to: between(s.p, snapped, ends), r1: s.r * (0.4 + 0.6 * ends), r2: 1.6 + 5 * (1 - ends) });
        }
        if (bead)
            all.push({ from: Qt.point(bead.x, bead.y), to: Qt.point(bead.x, bead.y), r1: 4.5, r2: 4.5 });
        return all;
    }

    // How far the dock and the player pull at each other: not before the player looks out of it
    readonly property real goo: {
        const c = middle(body), half = Math.min(dock.width, dock.height) / 2, a = into(dock, c, half);
        return 24 * Math.max(0.01, Math.min(1, Math.hypot(c.x - a.x, c.y - a.y) / Math.max(1, half)));
    }

    readonly property FrameAnimation frames: FrameAnimation {
        running: morph.on
        onTriggered: morph.go(Math.max(0.001, Math.min(0.05, frameTime)))
    }
}
