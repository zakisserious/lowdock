import QtQuick
import Quickshell

// A folder of pinned apps, opened over the dock. Rename it, open one, drag one out or take it out
// from the menu row.
Item {
    id: folder

    required property var win
    required property var shell
    required property var theme
    required property string groupId

    readonly property var apps: shell.groupApps(groupId).filter(id => shell.entryFor(id))
    readonly property string groupName: shell.groupFor(groupId)?.name ?? groupId.slice(1)
    readonly property int columns: 3
    readonly property real tileHeight: 82
    property string held: ""
    property real heldX: 0
    property real heldY: 0
    property string rowsApp: ""

    implicitWidth: 264
    implicitHeight: 46 + Math.max(tileHeight, Math.min(3, Math.ceil(apps.length / columns)) * tileHeight) + 8

    function rename(): void {
        title.forceActiveFocus();
        title.selectAll();
    }

    function commit(): void {
        const id = shell.renameGroup(folder.groupId, title.text);
        if (id !== folder.groupId)
            win.groupId = id;
        title.text = shell.groupFor(id)?.name ?? title.text;
    }

    function openApp(app: string): void {
        win.closePopup();
        shell.activate(app, false);
    }

    function takeOut(app: string): void {
        shell.takeOutOfGroup(app, folder.groupId);
        rowsApp = "";
        if (!shell.isGroup(folder.groupId))
            win.closePopup();
    }

    Component.onCompleted: if (win.groupRename) Qt.callLater(rename)

    Connections {
        target: folder.win

        function onGroupRenameChanged(): void {
            if (folder.win.groupRename && folder.win.groupId === folder.groupId)
                Qt.callLater(folder.rename);
        }
    }

    Rectangle {
        x: 0
        y: 0
        width: parent.width
        height: 34
        radius: 9
        color: Qt.alpha(folder.theme.text, title.activeFocus ? 0.08 : 0)

        TextInput {
            id: title

            x: 8
            width: parent.width - 16
            anchors.verticalCenter: parent.verticalCenter
            clip: true
            maximumLength: 40
            color: folder.theme.text
            selectionColor: Qt.alpha(folder.theme.accent, 0.5)
            font.family: "Rubik"
            font.pixelSize: 15
            font.weight: Font.DemiBold
            text: folder.groupName
            onAccepted: folder.commit()
            onActiveFocusChanged: if (!activeFocus) folder.commit()
            Keys.onPressed: event => {
                if (event.key === Qt.Key_Escape) {
                    text = folder.groupName;
                    event.accepted = true;
                    focus = false;
                }
            }
        }
    }

    Flickable {
        id: view

        x: 0
        y: 42
        width: parent.width
        height: parent.implicitHeight - y - 6
        contentHeight: grid.height
        interactive: contentHeight > height
        clip: interactive
        boundsBehavior: Flickable.StopAtBounds

        Grid {
            id: grid

            width: parent.width
            columns: folder.columns
            spacing: 0

            Repeater {
                model: folder.apps

                Item {
                    id: tile

                    required property string modelData

                    width: grid.width / folder.columns
                    height: folder.tileHeight

                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: 2
                        radius: 10
                        color: Qt.alpha(folder.theme.text, tileMouse.containsMouse ? 0.1 : 0)
                    }

                    Image {
                        x: (parent.width - width) / 2
                        y: 8
                        width: 40
                        height: 40
                        sourceSize: Qt.size(80, 80)
                        source: folder.shell.iconOf(tile.modelData)
                        fillMode: Image.PreserveAspectFit
                        opacity: folder.held === tile.modelData ? 0.35 : 1
                        asynchronous: true
                    }

                    Text {
                        x: 5
                        y: 52
                        width: parent.width - 10
                        horizontalAlignment: Text.AlignHCenter
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                        color: folder.theme.text
                        font.family: "Rubik"
                        font.pixelSize: 11
                        text: folder.shell.nameOf(tile.modelData)
                    }

                    MouseArea {
                        id: tileMouse

                        property point from
                        property bool moved

                        anchors.fill: parent
                        hoverEnabled: true
                        preventStealing: true
                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                        onPressed: mouse => {
                            from = Qt.point(mouse.x, mouse.y);
                            moved = false;
                        }
                        onPositionChanged: mouse => {
                            if (!(pressedButtons & Qt.LeftButton))
                                return;
                            if (!moved && Math.hypot(mouse.x - from.x, mouse.y - from.y) > 8) {
                                moved = true;
                                folder.held = tile.modelData;
                                folder.win.groupDragging = true;
                            }
                            if (moved) {
                                const p = mapToItem(folder, mouse.x, mouse.y);
                                folder.heldX = p.x;
                                folder.heldY = p.y;
                            }
                        }
                        onReleased: mouse => {
                            if (moved) {
                                const p = mapToItem(folder, mouse.x, mouse.y);
                                folder.held = "";
                                folder.win.groupDragging = false;
                                if (p.x < -12 || p.y < -12 || p.x > folder.width + 12 || p.y > folder.height + 12)
                                    folder.takeOut(tile.modelData);
                            } else if (mouse.button === Qt.RightButton) {
                                folder.rowsApp = folder.rowsApp === tile.modelData ? "" : tile.modelData;
                            }
                        }
                        onCanceled: {
                            folder.held = "";
                            folder.win.groupDragging = false;
                        }
                        onClicked: mouse => {
                            if (!moved && mouse.button === Qt.LeftButton)
                                folder.openApp(tile.modelData);
                        }
                    }
                }
            }
        }
    }

    // What a right click on one of them offers, with a row that takes it out
    Rectangle {
        visible: folder.rowsApp !== ""
        x: 0
        y: 42
        width: parent.width
        height: Math.min(parent.height - y - 6, rows.implicitHeight + 8)
        radius: 10
        color: Qt.tint(folder.theme.raised, Qt.alpha(folder.theme.text, 0.05))
        border.width: 1
        border.color: Qt.alpha(folder.theme.text, 0.12)
        z: 2

        MouseArea {
            anchors.fill: parent
            onClicked: folder.rowsApp = ""
        }

        Column {
            id: rows

            x: 4
            y: 4
            width: parent.width - 8

            Repeater {
                model: [
                    { text: "Open", run: () => folder.openApp(folder.rowsApp) },
                    { text: "Take out of the folder", run: () => folder.takeOut(folder.rowsApp) },
                    { text: "Remove from Dock", run: () => {
                        folder.shell.togglePin(folder.rowsApp);
                        folder.rowsApp = "";
                        folder.win.closePopup();
                    } }
                ]

                Rectangle {
                    required property var modelData

                    width: rows.width
                    height: 30
                    radius: 7
                    color: Qt.alpha(folder.theme.text, rowMouse.containsMouse ? 0.11 : 0)

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 10
                        width: parent.width - 20
                        text: parent.modelData.text
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: folder.theme.text
                        font.family: "Rubik"
                        font.pixelSize: 13
                    }

                    MouseArea {
                        id: rowMouse

                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: parent.modelData.run()
                    }
                }
            }
        }
    }

    // The one being dragged out follows the pointer
    Image {
        visible: folder.held !== ""
        x: folder.heldX - width / 2
        y: folder.heldY - height / 2
        width: 40
        height: 40
        sourceSize: Qt.size(80, 80)
        source: folder.held !== "" ? folder.shell.iconOf(folder.held) : ""
        fillMode: Image.PreserveAspectFit
        opacity: 0.85
        z: 3
    }
}
