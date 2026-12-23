import QtQuick
import Quickshell

// A grid of pinned apps, on the Start menu's first page or in a folder. They are dragged to another place, and on the
// first page onto each other to make a folder.
Item {
    id: pins

    required property var menu
    property var ids: []
    property string within: "" // the folder these are in
    property int across: 5
    property real tall: 90
    property bool fixed: false // only to open them

    property string held: ""
    property string onto: "" // what it would go into a folder with
    property bool out: false // dragged out of the folder
    property var moved: null // the order if it were dropped now
    property var next: null // that, once the pointer rests: whatever it passes stays where it is
    readonly property var shown: moved ?? ids

    function carry(id: string, x: real, y: real): void {
        held = id;
        out = within !== "" && (x < -20 || y < -40 || x > width + 20 || y > height + 30);
        onto = "";
        const wanted = next;
        next = null;
        if (out) {
            moved = null;
            return;
        }
        const each = width / across;
        const column = Math.max(0, Math.min(across - 1, Math.floor(x / each)));
        const others = shown.filter(i => i !== id);
        const target = shown[Math.max(0, Math.floor(y / tall)) * across + column];
        if (target === id)
            return;
        const beside = x - (column + 0.5) * each;
        if (target && !within && id[0] !== "/" && Math.abs(beside) < each * 0.27) {
            onto = target;
            return;
        }
        others.splice(target ? others.indexOf(target) + (beside > 0 ? 1 : 0) : others.length, 0, id);
        if (others.join() === shown.join())
            return;
        next = others;
        if (wanted?.join() !== others.join())
            rest.restart();
    }

    Timer {
        id: rest

        interval: 130
        onTriggered: if (pins.next) {
            pins.moved = pins.next;
            pins.next = null;
        }
    }

    function drop(kept: bool): void {
        const id = held;
        if (kept && out)
            menu.takeOut(id, within);
        else if (kept && onto)
            menu.join(id, onto);
        else if (kept && (next || moved))
            menu.setOrder(next ?? moved, within);
        held = "";
        onto = "";
        out = false;
        next = null;
        moved = null;
        menu.carrying("", 0, 0);
    }

    height: Math.ceil(shown.length / across) * tall

    Repeater {
        model: ScriptModel {
            values: pins.shown
        }

        StartSpot {
            id: tile

            required property string modelData
            required property int index
            readonly property bool folder: modelData[0] === "/"

            menu: pins.menu
            app: modelData
            at: index
            within: pins.within
            movable: !pins.fixed
            cut: name.truncated ? name.text : ""
            opacity: held ? 0.3 : 1
            x: index % pins.across * width
            y: Math.floor(index / pins.across) * height
            width: pins.width / pins.across
            height: pins.tall
            onCarried: (x, y) => {
                const p = mapToItem(pins, x, y), q = mapToItem(pins.menu.body, x, y);
                pins.menu.carrying(modelData, q.x, q.y);
                pins.carry(modelData, p.x, p.y);
            }
            onLetGo: kept => pins.drop(kept)

            Behavior on x { enabled: pins.held !== "" && !pins.menu.calm; NumberAnimation { duration: 170; easing.type: Easing.OutCubic } }
            Behavior on y { enabled: pins.held !== "" && !pins.menu.calm; NumberAnimation { duration: 170; easing.type: Easing.OutCubic } }

            // It would make a folder, or go into this one
            Rectangle {
                visible: pins.onto === tile.modelData
                anchors.horizontalCenter: parent.horizontalCenter
                y: 4
                width: 56
                height: 52
                radius: 15
                color: Qt.alpha(pins.menu.theme.accent, 0.22)
                border.width: 1.5
                border.color: pins.menu.strong
            }

            Loader {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 9
                sourceComponent: tile.folder ? some : one
            }

            Component {
                id: one

                StartIcon {
                    menu: pins.menu
                    app: tile.modelData
                }
            }

            // A folder shows the first four in it
            Component {
                id: some

                Rectangle {
                    width: 42
                    height: 42
                    radius: 12
                    color: Qt.alpha(pins.menu.theme.text, 0.09)
                    border.width: 1
                    border.color: Qt.alpha(pins.menu.theme.text, 0.1)

                    Repeater {
                        model: pins.menu.inFolder(tile.modelData).slice(0, 4)

                        StartIcon {
                            required property string modelData
                            required property int index

                            x: 5 + index % 2 * 17
                            y: 5 + (index >> 1) * 17
                            size: 15
                            menu: pins.menu
                            app: modelData
                        }
                    }
                }
            }

            // Open now
            Rectangle {
                visible: !tile.folder && (pins.menu.shell.windowsByApp[tile.modelData]?.length ?? 0) > 0
                anchors.horizontalCenter: parent.horizontalCenter
                y: 51
                width: 14
                height: 3
                radius: 1.5
                color: pins.menu.strong
            }

            Text {
                id: name

                x: 4
                y: 56
                width: parent.width - 8
                height: 32
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                textFormat: Text.PlainText
                color: pins.menu.theme.text
                font.family: "Rubik"
                font.pixelSize: 12
                text: pins.menu.nameOf(tile.modelData)
            }
        }
    }
}
