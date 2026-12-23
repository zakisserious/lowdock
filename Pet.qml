import QtQuick

// A small pet that lives on the dock's upper edge. It walks from one end to the other, sits and naps, dances
// while music plays, runs to the pointer when that is on the dock, and is glad about a click. pets/draw.py
// drew the pictures, which the Windows version uses too.
Item {
    id: pet

    required property var dock // the dock's window
    required property string kind
    required property bool pixels // made of squares
    required property bool playing // music is playing
    required property bool still // the desktop leaves animations out
    required property bool calm // light effects

    readonly property bool shown: dock.out && dock.slide > 0
    readonly property real part: width / 136 // what it is drawn in
    readonly property real span: Math.max(1, dock.rowWidth + dock.pad * 2 - 100 * part)
    readonly property real wanted: Math.max(0, Math.min(span, dock.rowLeft + dock.cursor - from - 50 * part)) // the pointer
    readonly property bool far: Math.abs(wanted - place * span) > 45 * part
    readonly property real from: dock.rowLeft - dock.pad
    // Glad comes before all else, then company, then music
    readonly property string mood: still ? "nap" : glad > 0 ? "glad" : dock.hovering ? far ? "run" : "sit" : playing ? "dance" : own
    readonly property int frame: ({ walk: tick % 20, run: tick % 20, sit: 20 + tick % 24, nap: 44 + tick % 8, dance: 52 + tick % 20, glad: 52 + tick % 20 })[mood]

    property string own: "walk" // what it does by itself: walk, sit or nap
    property int rest: 0 // of that, unless it walks: then it goes on to the end
    property int glad: 0
    property int tick: 0
    property int dir: 1
    property real place: 0.1 // along the dock's upper edge, 0 to 1

    // Squares are only crisp at a whole number of pixels each
    width: pixels ? Math.max(2, Math.round(dock.icon * 1.15 / 26)) * 26 : Math.round(dock.icon * 1.15)
    height: width
    visible: shown
    x: from + place * span - 18 * part
    y: dock.depth - dock.margin - dock.pillHeight - height + 5 * part - (dock.dancing > 0 ? dock.waveAt((x + width / 2 - from + dock.wingLeft) / Math.max(1, dock.rowWidth + dock.pad * 2 + dock.wingLeft + dock.wingRight)) * 0.85 : 0)

    function go(by: real): void {
        dir = by < 0 ? -1 : 1;
        place = Math.max(0, Math.min(1, place + by * part / span));
    }

    function step(): void {
        const by = calm && mood !== "nap" ? 2 : 1; // half as often, two frames on
        tick = (tick + by) % 120;
        if (mood === "glad") {
            glad--;
            return;
        }
        if (mood === "run")
            return go(wanted > place * span ? 5.4 * by : -5.4 * by);
        if (dock.hovering) {
            if (Math.abs(wanted - place * span) > 12 * part)
                dir = wanted < place * span ? -1 : 1;
            return;
        }
        if (mood === "dance") {
            if (tick % 40 === 0)
                dir = -dir;
            return;
        }
        let next = "walk"; // on, the way it was going
        if (own === "walk") {
            go(dir * 1.8 * by);
            const end = dir > 0 ? place === 1 : place === 0;
            if (!end && Math.random() > 0.0012)
                return;
            next = end && Math.random() < 0.5 ? "nap" : "sit";
            if (end)
                dir = -dir;
        } else if (--rest > 0) {
            return;
        }
        rest = next === "sit" ? 40 + Math.random() * 50 : 60 + Math.random() * 60;
        own = next;
    }

    onMoodChanged: {
        tick = 0;
        if (!still)
            pop.restart();
    }

    // Into the next pose with a little bounce, rather than at once
    NumberAnimation {
        id: pop

        target: body
        property: "squash"
        from: 0.8
        to: 1
        duration: 260
        easing.type: Easing.OutBack
        easing.overshoot: 3
    }

    Timer {
        interval: ({ glad: 33, run: 22, dance: 40, walk: 33, sit: 110, nap: 350 })[pet.mood] * (pet.calm && pet.mood !== "nap" ? 2 : 1)
        repeat: true
        running: pet.visible && !pet.still
        onTriggered: pet.step()
    }

    MouseArea {
        x: 18 * pet.part
        y: 30 * pet.part
        width: 100 * pet.part
        height: pet.height - y
        cursorShape: Qt.PointingHandCursor
        onClicked: {
            pet.glad = 60;
            pet.own = "sit";
            pet.rest = 48;
        }
    }

    // At the sides of the screen it climbs, as it is turned with the dock
    Item {
        anchors.fill: parent

        Frame {
            id: body

            property real squash: 1
            property real facing: pet.dir

            Behavior on facing {
                NumberAnimation { duration: 140; easing.type: Easing.InOutQuad }
            }

            at: pet.frame
            transform: Scale { origin.x: pet.width / 2; origin.y: pet.height; xScale: body.facing * (2 - body.squash); yScale: body.squash }
        }

        // What it feels: a heart, a note or a z that goes up from its head and fades
        Frame {
            readonly property int long: pet.mood === "nap" ? 8 : 30
            readonly property real up: pet.tick % long / long

            at: ({ glad: 72, dance: 73, nap: 74 })[pet.mood] ?? 72
            visible: pet.mood === "glad" || pet.mood === "dance" || pet.mood === "nap"
            scale: pet.pixels ? 1 : 0.55 + up * 0.15
            opacity: 1 - up * up
            x: pet.width * (0.3 + 0.08 * Math.sin(up * 5)) * (pet.mood !== "nap" && pet.tick % 60 > 29 ? -1 : 1)
            y: pet.height * ((pet.mood === "nap" ? -0.05 : -0.38) - up * 0.22)
        }
    }

    component Frame: Item {
        property int at

        width: pet.width
        height: pet.height
        clip: true

        Image {
            x: -(parent.at % 10) * parent.width
            y: -Math.floor(parent.at / 10) * parent.height
            width: parent.width * 10
            height: parent.height * 8
            source: Qt.resolvedUrl(`pets/${["cat", "dog", "bunny", "penguin", "duck", "slime"].includes(pet.kind) ? pet.kind : "cat"}${pet.pixels ? "-pixels" : ""}.png`)
            mipmap: !pet.pixels
            smooth: !pet.pixels
        }
    }
}
