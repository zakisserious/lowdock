import QtQuick

// The player's drop and its neck, over the dock they come out of. See Morph.qml and liquid.frag
ShaderEffect {
    id: liquid

    required property Morph morph
    required property var theme
    required property Item pill // the dock's slab, beside which this is
    required property var laid // turns a rectangle on the screen into one here
    property bool glass: false
    property var backdrop: null
    property var picture: null // that was taken from
    property var watch

    readonly property rect body: laid(morph.body)
    readonly property var pieces: morph.neck.map(p => {
        const a = laid(Qt.rect(p.from.x, p.from.y, 0, 0)), b = laid(Qt.rect(p.to.x, p.to.y, 0, 0));
        return [a.x, a.y, b.x, b.y, p.r1, p.r2];
    })
    // No more of the window than what can be any different
    readonly property rect area: {
        let l = body.x, t = body.y, r = body.x + body.width, b = body.y + body.height;
        for (const p of pieces) {
            const most = Math.max(p[4], p[5]);
            l = Math.min(l, p[0] - most, p[2] - most);
            t = Math.min(t, p[1] - most, p[3] - most);
            r = Math.max(r, p[0] + most, p[2] + most);
            b = Math.max(b, p[1] + most, p[3] + most);
        }
        const more = 18 + goo * 1.25;
        return Qt.rect(Math.floor(l - more), Math.floor(t - more), Math.ceil(r - l + more * 2) + 1, Math.ceil(b - t + more * 2) + 1);
    }

    function columns(v: var): matrix4x4 {
        return Qt.matrix4x4(...v.map((_, i) => v[i % 4 * 4 + (i >> 2)]));
    }

    function some(from: int): var {
        const all = [];
        for (let i = 0; i < 4; i++) {
            const p = pieces[from + i];
            all.push(...(p ? [p[0] - x, p[1] - y, p[2] - x, p[3] - y] : [0, 0, 0, 0]));
        }
        return all;
    }

    readonly property real radius: pill.radius
    readonly property real round_: morph.round
    readonly property real goo: morph.goo
    readonly property size size: Qt.size(width, height)
    readonly property vector4d slab: Qt.vector4d(pill.x + pill.width / 2 - x, pill.y + pill.height / 2 - y, pill.width / 2, pill.height / 2)
    readonly property vector4d drop: Qt.vector4d(body.x + body.width / 2 - x, body.y + body.height / 2 - y, body.width / 2, body.height / 2)
    property matrix4x4 waves
    readonly property matrix4x4 neckA: columns(some(0))
    readonly property matrix4x4 neckB: columns(some(4))
    readonly property matrix4x4 thick: columns([0, 1, 2, 3, 4, 5, 6, 7].map(i => pieces[i]?.[4] ?? 0).concat([0, 1, 2, 3, 4, 5, 6, 7].map(i => pieces[i]?.[5] ?? 0)))
    property color fill
    readonly property color into: theme.raised
    readonly property real turned: Math.max(0, Math.min(1, Math.max(morph.grown, morph.wide ? 1 - morph.swell : 0)))
    readonly property real glassy: glass ? 1 : 0
    readonly property color line: Qt.alpha(theme.text, 0.13)
    readonly property color rim: Qt.alpha(theme.accent, 0.5)
    readonly property color glow2: theme.glow2
    readonly property size area_: picture ? Qt.size(picture.width, picture.height) : Qt.size(1, 1)
    readonly property var placed: {
        watch;
        x;
        y;
        if (!glass || !picture)
            return { origin: Qt.point(0, 0), x: Qt.point(1, 0), y: Qt.point(0, 1) };
        const o = mapToItem(picture, 0, 0), ox = mapToItem(picture, 1, 0), oy = mapToItem(picture, 0, 1);
        return { origin: o, x: Qt.point(ox.x - o.x, ox.y - o.y), y: Qt.point(oy.x - o.x, oy.y - o.y) };
    }
    readonly property point origin: placed.origin
    readonly property point axisX: placed.x
    readonly property point axisY: placed.y

    x: area.x
    y: area.y
    width: area.width
    height: area.height
    fragmentShader: Qt.resolvedUrl("liquid.frag.qsb")
}
