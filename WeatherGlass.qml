import QtQuick

// Rain, snow or sunlight on the dock's glass, from the weather that was fetched for the weather tool.
// Only drawn while there is something to see; nothing runs or is made when it is dry or the dock is hidden.
Canvas {
    id: glass

    required property var weather
    required property var theme
    required property bool calm // light effects

    readonly property string kind: weather?.now ? weather.sky(weather.now.code, weather.now.day) : ""

    property var drops: []
    property real time: 0

    visible: kind !== ""
    antialiasing: true
    property color ink: theme.text
    onInkChanged: requestPaint()
    onKindChanged: reset()
    onWidthChanged: reset()
    onHeightChanged: reset()

    Timer {
        property real last: 0

        interval: glass.kind === "sun" ? (glass.calm ? 90 : 60) : glass.calm ? 55 : 33
        repeat: true
        running: glass.kind !== "" && glass.visible
        onRunningChanged: last = Date.now()
        onTriggered: {
            const now = Date.now();
            glass.tick(Math.max(0.016, Math.min(0.08, (now - last) / 1000)));
            last = now;
        }
    }

    function reset(): void {
        drops = [];
        time = 0;
        if (width <= 0 || height <= 0 || !kind)
            return;
        if (kind === "rain") {
            const n = Math.max(16, Math.min(42, Math.floor(width / 24)));
            for (let i = 0; i < n; i++)
                drops.push({ x: Math.random() * (width + 30), y: Math.random() * height, speed: 70 + Math.random() * 90, length: 7 + Math.random() * 10, alpha: 0.18 + Math.random() * 0.28 });
        } else if (kind === "snow") {
            const n = Math.max(12, Math.min(34, Math.floor(width / 30)));
            for (let i = 0; i < n; i++)
                drops.push({ x: Math.random() * width, y: Math.random() * height, speed: 14 + Math.random() * 24, size: 1.1 + Math.random() * 2.1, sway: 8 + Math.random() * 16, phase: Math.random() * Math.PI * 2, alpha: 0.35 + Math.random() * 0.4 });
        }
        requestPaint();
    }

    function tick(dt: real): void {
        if (kind === "rain") {
            for (const d of drops) {
                d.y += d.speed * dt;
                d.x -= d.speed * 0.22 * dt;
                if (d.y > height + 8) {
                    d.y = -d.length;
                    d.x = Math.random() * (width + 30);
                }
                if (d.x < -10)
                    d.x = width + 10;
            }
        } else if (kind === "snow") {
            for (const f of drops) {
                f.phase += dt * 1.6;
                f.y += f.speed * dt;
                f.x += Math.sin(f.phase) * f.sway * dt;
                if (f.y > height + 4) {
                    f.y = -4;
                    f.x = Math.random() * width;
                }
                if (f.x < 2)
                    f.x = 2;
                else if (f.x > width - 2)
                    f.x = width - 2;
            }
        } else if (kind === "sun") {
            time += dt;
        }
        requestPaint();
    }

    function clipPill(c: var, w: real, h: real, r: real): void {
        r = Math.min(r, w / 2, h / 2);
        c.beginPath();
        c.moveTo(r, 0);
        c.lineTo(w - r, 0);
        c.arc(w - r, r, r, -Math.PI / 2, 0);
        c.lineTo(w, h - r);
        c.arc(w - r, h - r, r, 0, Math.PI / 2);
        c.lineTo(r, h);
        c.arc(r, h - r, r, Math.PI / 2, Math.PI);
        c.lineTo(0, r);
        c.arc(r, r, r, Math.PI, Math.PI * 1.5);
        c.closePath();
        c.clip();
    }

    function draw(c: var): void {
        const w = width, h = height;
        c.clearRect(0, 0, w, h);
        if (!kind || w < 2 || h < 2)
            return;
        c.save();
        clipPill(c, w, h, Math.min(28, h * 0.38));
        if (kind === "rain") {
            c.lineCap = "round";
            for (const d of drops) {
                c.strokeStyle = Qt.rgba(ink.r, ink.g, ink.b, d.alpha);
                c.lineWidth = Math.max(1, h * 0.018);
                c.beginPath();
                c.moveTo(d.x, d.y);
                c.lineTo(d.x - d.length * 0.24, d.y + d.length);
                c.stroke();
            }
        } else if (kind === "snow") {
            for (const f of drops) {
                c.fillStyle = Qt.rgba(ink.r, ink.g, ink.b, f.alpha);
                c.beginPath();
                c.arc(f.x, f.y, f.size, 0, Math.PI * 2);
                c.fill();
            }
        } else if (kind === "sun") {
            const span = w + h;
            const shift = time * 18 % (span * 1.6);
            c.save();
            c.translate(w / 2, h / 2);
            c.rotate(-0.5);
            for (let i = 0; i < 3; i++) {
                const cx = (i * span * 0.6 + shift) % (span * 1.8) - span * 0.9;
                const beam = c.createLinearGradient(cx - 34, 0, cx + 34, 0);
                beam.addColorStop(0, "rgba(255,225,155,0)");
                beam.addColorStop(0.5, "rgba(255,225,155,0.16)");
                beam.addColorStop(1, "rgba(255,225,155,0)");
                c.fillStyle = beam;
                c.fillRect(cx - 34, -span, 68, span * 2);
            }
            c.restore();
            const glow = c.createRadialGradient(w * 0.16, 0, 0, w * 0.16, 0, Math.max(w * 0.55, 80));
            glow.addColorStop(0, "rgba(255,232,170,0.18)");
            glow.addColorStop(1, "rgba(255,232,170,0)");
            c.fillStyle = glow;
            c.fillRect(0, 0, w, h);
        }
        c.restore();
    }

    onPaint: draw(getContext("2d"))
}
