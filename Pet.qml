import QtQuick

// A small cat that lives on the dock's upper edge. Now and then it walks along it, sleeps in between and
// dances for a while, or while music plays. Off unless switched on, and still while the dock is hidden.
Item {
    id: pet

    required property var dock // the dock's window
    required property var theme
    required property bool active
    required property bool playing // music is playing
    required property bool still // the desktop leaves animations out
    required property bool calm // light effects

    readonly property real size: Math.max(22, Math.round(dock.icon * 0.42))
    readonly property bool shown: active && dock.out && dock.slide > 0
    readonly property bool moving: shown && !still
    readonly property real from: dock.rowLeft - dock.pad + 8
    readonly property real span: Math.max(0, dock.rowWidth + dock.pad * 2 - 16 - width)

    property real place: 0.12 // along the dock's upper edge, 0 to 1
    property int dir: 1
    property string stateName: "walk" // walk, sleep or dance
    property real wait: 6 // seconds until the next thing
    property real phase: 0

    width: size
    height: Math.round(size * 0.72)
    visible: shown
    x: from + place * span
    y: dock.depth - dock.margin - dock.pillHeight - height + 4 - (dock.dancing > 0 ? dock.waveAt((x + width / 2 - dock.rowLeft + dock.pad + dock.wingLeft) / Math.max(1, dock.rowWidth + dock.pad * 2 + dock.wingLeft + dock.wingRight)) * 0.85 : 0)
    transform: [
        Scale { origin.x: pet.width / 2; origin.y: pet.height / 2; yScale: dock.flipped ? -1 : 1 },
        Rotation { origin.x: pet.width / 2; origin.y: pet.height / 2; angle: -dock.turn }
    ]

    function enter(name: string, seconds: real): void {
        stateName = name;
        wait = seconds;
        phase = 0;
        if (name === "walk")
            dir = place <= 0.5 ? 1 : -1;
        face.requestPaint();
    }

    function step(): void {
        if (!moving)
            return;
        if (playing) {
            if (stateName !== "dance")
                enter("dance", 4);
            else
                wait = 4;
            return;
        }
        wait -= 1;
        if (wait > 0)
            return;
        if (stateName === "walk")
            enter("sleep", 5 + Math.random() * 4);
        else if (stateName === "sleep")
            enter("dance", 3 + Math.random() * 2);
        else
            enter("walk", 4 + Math.random() * 3);
    }

    function tick(dt: real): void {
        if (!moving)
            return;
        if (stateName === "walk") {
            phase += dt * 8;
            place = Math.max(0, Math.min(1, place + dir * dt * 0.065));
            if (place >= 1)
                dir = -1;
            else if (place <= 0)
                dir = 1;
        } else if (stateName === "dance") {
            phase += dt * 9;
        }
        face.requestPaint();
    }

    onPlayingChanged: if (playing && moving && stateName !== "dance")
        enter("dance", 4)
    onStillChanged: if (still && stateName !== "sleep") {
        stateName = "sleep";
        phase = 0;
        face.requestPaint();
    } else if (!still && stateName === "sleep")
        enter("walk", 5)

    Timer {
        interval: 1000
        repeat: true
        running: pet.moving
        onTriggered: pet.step()
    }

    Timer {
        property real last: 0

        interval: pet.calm ? 60 : 40
        repeat: true
        running: pet.moving && pet.stateName !== "sleep"
        onRunningChanged: last = Date.now()
        onTriggered: {
            const now = Date.now();
            pet.tick(Math.max(0.016, Math.min(0.08, (now - last) / 1000)));
            last = now;
        }
    }

    Canvas {
        id: face

        anchors.fill: parent
        antialiasing: true
        property color ink: pet.theme.text
        property color accent: pet.theme.accent
        property color back: pet.theme.surface
        onInkChanged: requestPaint()
        onAccentChanged: requestPaint()
        onBackChanged: requestPaint()
        onPaint: pet.draw(getContext("2d"))
    }

    function oval(c: var, x: real, y: real, rx: real, ry: real, color: string): void {
        c.save();
        c.translate(x, y);
        c.scale(rx, ry);
        c.beginPath();
        c.arc(0, 0, 1, 0, Math.PI * 2);
        c.restore();
        c.fillStyle = color;
        c.fill();
    }

    function ear(c: var, x: real, y: real, w: real, h: real, color: string): void {
        c.fillStyle = color;
        c.beginPath();
        c.moveTo(x, y);
        c.lineTo(x - w * 0.45, y - h);
        c.lineTo(x + w * 0.55, y - h * 0.25);
        c.closePath();
        c.fill();
    }

    function draw(c: var): void {
        const w = face.width, h = face.height;
        c.clearRect(0, 0, w, h);
        if (w < 2 || h < 2)
            return;
        const body = Qt.rgba(face.ink.r, face.ink.g, face.ink.b, 0.92);
        const soft = Qt.rgba(face.ink.r, face.ink.g, face.ink.b, 0.55);
        const dark = Qt.rgba(face.back.r, face.back.g, face.back.b, 0.95);
        const accent = Qt.rgba(face.accent.r, face.accent.g, face.accent.b, 0.95);

        c.save();
        if (pet.dir < 0) {
            c.translate(w, 0);
            c.scale(-1, 1);
        }
        if (pet.stateName === "sleep") {
            // Curled up, with its head resting on its paws
            c.strokeStyle = soft;
            c.lineWidth = h * 0.13;
            c.lineCap = "round";
            c.beginPath();
            c.moveTo(w * 0.22, h * 0.74);
            c.quadraticCurveTo(w * 0.07, h * 0.55, w * 0.29, h * 0.48);
            c.stroke();
            oval(c, w * 0.48, h * 0.72, w * 0.36, h * 0.22, body);
            ear(c, w * 0.59, h * 0.53, w * 0.17, h * 0.25, body);
            ear(c, w * 0.80, h * 0.53, w * 0.17, h * 0.25, body);
            oval(c, w * 0.69, h * 0.63, w * 0.19, h * 0.17, body);
            oval(c, w * 0.70, h * 0.57, w * 0.055, h * 0.045, accent);
            c.strokeStyle = dark;
            c.lineWidth = h * 0.055;
            c.lineCap = "round";
            for (const ex of [0.61, 0.77]) {
                c.beginPath();
                c.arc(w * ex, h * 0.64, w * 0.045, 0.15 * Math.PI, 0.85 * Math.PI);
                c.stroke();
            }
            // A small z above it
            c.strokeStyle = soft;
            c.lineWidth = h * 0.045;
            const zx = w * 0.86, zy = h * 0.24;
            c.beginPath();
            c.moveTo(zx, zy);
            c.lineTo(zx + w * 0.09, zy);
            c.lineTo(zx, zy + h * 0.13);
            c.lineTo(zx + w * 0.09, zy + h * 0.13);
            c.stroke();
        } else if (pet.stateName === "dance") {
            const bounce = Math.abs(Math.sin(pet.phase * 1.4)) * h * 0.16;
            const cx = w * 0.5, cy = h * 0.68 - bounce;
            const wag = Math.sin(pet.phase * 1.4) * w * 0.12;
            c.strokeStyle = soft;
            c.lineWidth = h * 0.13;
            c.lineCap = "round";
            c.beginPath();
            c.moveTo(w * 0.34, cy + h * 0.05);
            c.quadraticCurveTo(w * 0.12, cy - h * 0.02, w * 0.17 + wag, cy - h * 0.24);
            c.stroke();
            const arm = Math.sin(pet.phase * 2) * h * 0.10;
            c.strokeStyle = body;
            c.lineWidth = h * 0.11;
            c.beginPath();
            c.moveTo(cx - w * 0.15, cy - h * 0.03);
            c.lineTo(cx - w * 0.36, cy - h * 0.12 - arm);
            c.moveTo(cx + w * 0.15, cy - h * 0.03);
            c.lineTo(cx + w * 0.36, cy - h * 0.12 + arm);
            c.stroke();
            oval(c, cx, cy, w * 0.21, h * 0.24, body);
            const hy = cy - h * 0.34;
            ear(c, cx - w * 0.13, hy - h * 0.05, w * 0.16, h * 0.24, body);
            ear(c, cx + w * 0.13, hy - h * 0.05, w * 0.16, h * 0.24, body);
            oval(c, cx, hy, w * 0.19, h * 0.18, body);
            c.strokeStyle = dark;
            c.lineWidth = h * 0.055;
            c.lineCap = "round";
            for (const ex of [-0.075, 0.075]) {
                c.beginPath();
                c.arc(cx + w * ex, hy + h * 0.01, w * 0.045, 1.15 * Math.PI, 1.85 * Math.PI);
                c.stroke();
            }
            oval(c, cx, hy + h * 0.08, w * 0.025, h * 0.03, accent);
            // A couple of notes bounce beside it
            oval(c, w * 0.87, h * 0.22 - bounce * 0.5, w * 0.035, h * 0.04, accent);
            oval(c, w * 0.12, h * 0.28 - bounce * 0.3, w * 0.03, h * 0.035, accent);
        } else {
            const bob = Math.sin(pet.phase * 2) * h * 0.035;
            const cx = w * 0.48, cy = h * 0.56 + bob;
            // Tail
            c.strokeStyle = soft;
            c.lineWidth = h * 0.13;
            c.lineCap = "round";
            c.beginPath();
            c.moveTo(w * 0.25, cy + h * 0.02);
            c.quadraticCurveTo(w * 0.05, cy - h * 0.05 + Math.sin(pet.phase) * h * 0.10, w * 0.12, cy - h * 0.28);
            c.stroke();
            // Four little legs, two pairs moving against each other
            c.strokeStyle = body;
            c.lineWidth = h * 0.11;
            for (const leg of [[0.32, 0], [0.43, Math.PI], [0.55, Math.PI], [0.66, 0]]) {
                const dx = Math.sin(pet.phase + leg[1]) * w * 0.045;
                c.beginPath();
                c.moveTo(w * leg[0], cy + h * 0.09);
                c.lineTo(w * leg[0] + dx, h * 0.95);
                c.stroke();
            }
            oval(c, cx, cy, w * 0.28, h * 0.23, body);
            const hx = w * 0.71, hy = h * 0.42 + bob;
            ear(c, hx - w * 0.12, hy - h * 0.06, w * 0.16, h * 0.24, body);
            ear(c, hx + w * 0.12, hy - h * 0.06, w * 0.16, h * 0.24, body);
            oval(c, hx, hy, w * 0.19, h * 0.18, body);
            oval(c, hx - w * 0.05, hy - h * 0.02, w * 0.035, h * 0.05, dark);
            oval(c, hx + w * 0.07, hy - h * 0.02, w * 0.035, h * 0.05, dark);
            oval(c, hx + w * 0.01, hy + h * 0.07, w * 0.025, h * 0.025, accent);
        }
        c.restore();
    }
}
