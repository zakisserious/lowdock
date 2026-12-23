import QtQuick
import Quickshell.Io

// A small pet that lives on the dock's upper edge. It walks from one end to the other, sits, blinks and naps, dances while music plays,
// runs to the pointer when that is on the dock, and is glad about a click. The six of them are drawn in
// pets.json, which the Windows version uses too. While it naps nothing runs but the timer that wakes it.
Item {
    id: pet

    required property var dock // the dock's window
    required property string kind
    required property bool playing // music is playing
    required property bool still // the desktop leaves animations out
    required property bool calm // light effects

    readonly property int dot: Math.max(2, Math.round(dock.icon / 26)) // the size of one of its squares
    readonly property bool shown: dock.out && dock.slide > 0
    readonly property real span: Math.max(1, dock.rowWidth + dock.pad * 2 - 16 - width)
    readonly property var look: all?.pets[kind] ?? all?.pets.cat ?? null
    // Glad comes before all else, then company, then music
    readonly property string mood: still ? "nap" : glad > 0 ? "glad" : dock.hovering ? far ? "run" : "stay" : playing ? "dance" : own
    readonly property real wanted: dock.rowLeft + dock.cursor - from - width / 2 // where the pointer is
    readonly property bool far: Math.abs(wanted - place * span) > width * 0.8
    readonly property real from: dock.rowLeft - dock.pad + 8
    readonly property int picture: mood === "nap" ? 6 : mood === "walk" || mood === "run" ? (foot >> 1) % 4 : mood === "glad" || mood === "dance" ? 4 + foot % 2 : blink ? 5 : 4
    readonly property int lift: mood === "walk" || mood === "run" ? look?.lift[(foot >> 1) % 4] ?? 0 : (mood === "glad" || mood === "dance") && foot % 2 ? 3 : 0

    property var all: null
    property string own: "walk" // what it does by itself: walk, stay or nap
    property int steps: 0 // left of that, unless it walks: then it goes on to the end
    property int glad: 0
    property int foot: 0
    property bool blink: false
    property int dir: 1
    property real place: 0.15 // along the dock's upper edge, 0 to 1

    width: 18 * dot
    height: 14 * dot
    visible: shown && look !== null
    x: from + Math.max(0, Math.min(1, place)) * span
    y: dock.depth - dock.margin - dock.pillHeight - height + 2 * dot - lift * dot - (dock.dancing > 0 ? dock.waveAt((x + width / 2 - dock.rowLeft + dock.pad + dock.wingLeft) / Math.max(1, dock.rowWidth + dock.pad * 2 + dock.wingLeft + dock.wingRight)) * 0.85 : 0)

    function go(by: int): void {
        dir = by < 0 ? -1 : 1;
        place = Math.max(0, Math.min(1, place + by * dot / span));
    }

    function step(): void {
        foot = (foot + 1) % 8;
        blink = mood === "stay" && !blink;
        if (mood === "glad") {
            glad--;
        } else if (mood === "run") {
            go(wanted > place * span ? 3 : -3);
        } else if (mood === "stay" && dock.hovering) {
            dir = wanted < place * span ? -1 : 1;
        } else if (mood === "dance") {
            if (foot % 4 === 0)
                dir = -dir;
        } else {
            let next = "walk"; // on, the way it was going
            if (own === "walk") {
                go(dir);
                const end = dir > 0 ? place === 1 : place === 0;
                if (!end && Math.random() > 0.004)
                    return;
                next = end && Math.random() < 0.4 ? "nap" : "stay";
                if (end)
                    dir = -dir;
            } else if (--steps > 0) {
                return;
            }
            steps = next === "stay" ? 2 + 2 * Math.floor(Math.random() * 3) : 1;
            own = next;
        }
    }

    FileView {
        path: Qt.resolvedUrl("pets.json")
        onLoaded: pet.all = JSON.parse(text())
    }

    Timer {
        interval: ({ glad: 170, run: 60, dance: 260, walk: 100, stay: pet.blink ? 160 : 2600, nap: 25000 })[pet.mood] * (pet.calm ? 1.5 : 1)
        repeat: true
        running: pet.visible && !pet.still
        onTriggered: pet.step()
    }

    MouseArea {
        anchors.fill: parent
        cursorShape: Qt.PointingHandCursor
        onClicked: {
            pet.glad = 9;
            pet.own = "stay";
            pet.steps = 4;
        }
    }

    // Upright at the sides of the screen too
    Item {
        anchors.fill: parent
        transform: [
            Scale { origin.x: pet.width / 2; origin.y: pet.height / 2; yScale: pet.dock.flipped ? -1 : 1 },
            Rotation { origin.x: pet.width / 2; origin.y: pet.height / 2; angle: -pet.dock.turn }
        ]

        Item {
            anchors.fill: parent
            transform: Scale { origin.x: pet.width / 2; xScale: pet.dir }

            Repeater {
                model: pet.look ? [...pet.look.walk, pet.look.sit, pet.look.blink, pet.look.sleep] : []

                Dots {
                    required property var modelData
                    required property int index

                    rows: modelData
                    colors: pet.look.colors
                    visible: index === pet.picture
                }
            }
        }

        // What it feels, over its head
        Repeater {
            model: pet.all ? [["glad", "heart"], ["dance", "note"], ["nap", "sleep"]] : []

            Dots {
                required property var modelData
                readonly property var sign: pet.all.signs[modelData[1]]

                rows: sign.rows
                colors: ({ a: sign.color })
                visible: pet.mood === modelData[0]
                x: pet.width / 2 + (pet.mood === "dance" && pet.foot % 4 > 1 ? -9 : 3) * pet.dot
                y: (pet.mood === "nap" ? -1 : pet.foot % 2 - 6) * pet.dot
            }
        }
    }

    // Painted once and then only shown, hidden or moved. Dark all round, so that it stands out on every wallpaper
    component Dots: Canvas {
        property var rows
        property var colors

        width: (rows[0].length + 2) * pet.dot
        height: (rows.length + 2) * pet.dot
        onPaint: {
            const c = getContext("2d"), d = pet.dot;
            c.reset();
            for (const edge of [true, false])
                rows.forEach((row, y) => [...row].forEach((dot, x) => {
                    if (dot === ".")
                        return;
                    c.fillStyle = edge ? "#14141c" : colors[dot];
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
