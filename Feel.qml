import QtQuick

// How the icons answer: a squash when clicked, room made for one that is dragged, and a pop where one was
// taken away. One for the whole dock, so that nothing is made for each icon and nothing runs in between.
Item {
    id: feel

    required property var dock // the dock's window
    required property var shell
    required property bool active

    property string pressed: "" // the icon that was clicked
    property real squash: 0
    property real giving: active && dock.dragId !== "" && !dock.dragOut ? 1 : 0
    property string held: "" // the one that was dragged last
    property bool kept: false // and whether it was kept in the dock
    property var before: []

    Behavior on giving {
        enabled: feel.active
        NumberAnimation { duration: 160; easing.type: Easing.OutCubic }
    }

    // Turned off in the settings, or the desktop leaves animations out: stop at once and stay still
    onActiveChanged: {
        if (active)
            return;
        pressed = "";
        spring.stop();
        squash = 0;
        popping.stop();
        ghost.source = "";
        ghost.opacity = 0;
    }

    function click(id: string, at: real): void {
        if (!active)
            return;
        pressed = id;
        spring.restart();
        shell.beat.poke(dock, at);
    }

    // How far an icon moves aside, by where it is from the one that is dragged
    function aside(from: real): real {
        const far = Math.abs(from) / dock.cell;
        return giving && far < 2.2 ? Math.sign(from) * giving * dock.cell * 0.13 * (1 - far / 2.2) * Math.min(1, far * 3) : 0;
    }

    function pop(id: string, x: real, y: real): void {
        ghost.source = shell.iconOf(id);
        ghost.x = x - ghost.width / 2;
        ghost.y = y - ghost.height / 2;
        popping.restart();
    }

    SequentialAnimation {
        id: spring

        NumberAnimation { target: feel; property: "squash"; to: 0.15; duration: 60; easing.type: Easing.OutQuad }
        NumberAnimation { target: feel; property: "squash"; to: -0.07; duration: 100; easing.type: Easing.InOutQuad }
        NumberAnimation { target: feel; property: "squash"; to: 0; duration: 110; easing.type: Easing.InOutQuad }
    }

    Component.onCompleted: before = [...dock.slots]

    Connections {
        target: feel.dock

        function onSlotsChanged(): void {
            const now = [...feel.dock.slots];
            const was = feel.before;
            feel.before = now;
            // Not while searching, or for one that is dragged out and not yet let go
            if (!feel.active || !feel.dock.out || feel.dock.keys || feel.dock.dragId || /^[=?!%]/.test(was[0] ?? ""))
                return;
            const gone = was.filter(id => !now.includes(id) && !feel.shell.isDivider(id));
            const come = now.filter(id => !was.includes(id) && !feel.shell.isDivider(id));
            const middle = i => now.slice(0, i).reduce((sum, _, n) => sum + feel.dock.slotWidth(n), 0);
            // The row closes around where it was
            if (gone.length === 1 && !come.length)
                feel.pop(gone[0], feel.dock.rowLeft + middle(was.indexOf(gone[0])), feel.dock.depth - feel.dock.margin - 14 - feel.dock.icon / 2);
            else if (come.length === 1 && !gone.length)
                feel.shell.beat.poke(feel.dock, (middle(now.indexOf(come[0])) + feel.dock.cell / 2) / Math.max(1, feel.dock.rowWidth));
        }

        function onDragIdChanged(): void {
            const id = feel.dock.dragId;
            if (id) {
                feel.held = id;
                feel.kept = feel.shell.isKept(id);
            } else if (feel.active && feel.dock.dragOut && feel.kept && !feel.shell.isKept(feel.held)) {
                feel.pop(feel.held, feel.dock.dragPos.x, feel.dock.dragPos.y);
            }
        }
    }

    Image {
        id: ghost

        width: feel.dock.icon
        height: width
        opacity: 0
        visible: opacity > 0
        sourceSize: Qt.size(width, height)
        fillMode: Image.PreserveAspectFit
        transform: [ // upright on a dock turned onto its side
            Scale { origin.x: ghost.width / 2; origin.y: ghost.height / 2; yScale: feel.dock.flipped ? -1 : 1 },
            Rotation { origin.x: ghost.width / 2; origin.y: ghost.height / 2; angle: -feel.dock.turn }
        ]

        SequentialAnimation {
            id: popping

            onStopped: ghost.source = ""

            ParallelAnimation {
                NumberAnimation { target: ghost; property: "scale"; from: 0.9; to: 1.4; duration: 220; easing.type: Easing.OutCubic }
                NumberAnimation { target: ghost; property: "opacity"; from: 0.8; to: 0; duration: 220; easing.type: Easing.OutQuad }
            }
        }
    }
}
