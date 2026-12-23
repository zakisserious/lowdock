import QtQuick
import Quickshell.Io

// A small pet that lives on the dock's upper edge: it walks along it, naps, and hops while music plays. The
// six of them are drawn in pets.json, which the Windows version uses too. While it naps nothing runs but
// the timer that wakes it.
Item {
    id: pet

    required property var dock // the dock's window
    required property string kind
    required property bool playing // music is playing
    required property bool still // the desktop leaves animations out
    required property bool calm // light effects

    readonly property int dot: Math.max(2, Math.round(dock.icon / 26)) // the size of one of its squares
    readonly property bool shown: dock.out && dock.slide > 0
    readonly property bool dancing: playing && !still
    readonly property real span: Math.max(0, dock.rowWidth + dock.pad * 2 - 16 - width)
    readonly property var look: all[kind] ?? all.cat ?? null

    property var all: ({})
    property bool awake: false
    property int steps: 0 // left until its nap
    property int foot: 0
    property int dir: 1
    property real place: 0.15 // along the dock's upper edge, 0 to 1

    width: 18 * dot
    height: 14 * dot
    visible: shown && look !== null
    x: dock.rowLeft - dock.pad + 8 + place * span
    y: dock.depth - dock.margin - dock.pillHeight - height + 2 * dot - (dancing && foot ? 2 * dot : 0) - (dock.dancing > 0 ? dock.waveAt((x + width / 2 - dock.rowLeft + dock.pad + dock.wingLeft) / Math.max(1, dock.rowWidth + dock.pad * 2 + dock.wingLeft + dock.wingRight)) * 0.85 : 0)
    transform: [
        Scale { origin.x: pet.width / 2; origin.y: pet.height / 2; xScale: pet.dir; yScale: pet.dock.flipped ? -1 : 1 },
        Rotation { origin.x: pet.width / 2; origin.y: pet.height / 2; angle: -pet.dock.turn }
    ]

    function step(): void {
        if (!awake && !dancing) {
            awake = true;
            steps = 30 + Math.random() * 50;
            if (Math.random() < 0.5)
                dir = -dir;
            return;
        }
        foot = 1 - foot;
        if (dancing) {
            if (Math.random() < 0.08)
                dir = -dir;
            return;
        }
        place = Math.max(0, Math.min(1, place + dir * dot / Math.max(1, span)));
        if (place === 0 || place === 1)
            dir = place ? -1 : 1;
        if (--steps <= 0)
            awake = false;
    }

    FileView {
        path: Qt.resolvedUrl("pets.json")
        onLoaded: pet.all = JSON.parse(text())
    }

    Timer {
        interval: pet.dancing ? 260 : pet.awake ? pet.calm ? 300 : 180 : 25000
        repeat: true
        running: pet.visible && !pet.still
        onTriggered: pet.step()
    }

    // Each picture is painted once and then only shown or hidden
    Repeater {
        model: pet.look ? [pet.look.walk[0], pet.look.walk[1], pet.look.sleep] : []

        Canvas {
            required property var modelData
            required property int index

            anchors.fill: parent
            visible: index === (pet.awake || pet.dancing ? pet.foot : 2)
            onPaint: {
                const c = getContext("2d"), d = pet.dot;
                c.reset();
                // Dark all round first, so that it stands out on every wallpaper
                for (const edge of [true, false])
                    modelData.forEach((row, y) => [...row].forEach((dot, x) => {
                        if (dot === ".")
                            return;
                        c.fillStyle = edge ? "#14141c" : pet.look.colors[dot];
                        if (edge) {
                            c.fillRect(x * d, (y + 1) * d, 3 * d, d);
                            c.fillRect((x + 1) * d, y * d, d, 3 * d);
                        } else {
                            c.fillRect((x + 1) * d, (y + 1) * d, d, d);
                        }
                    }));
            }
        }
    }
}
