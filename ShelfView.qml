pragma ComponentBehavior: Bound

import QtQuick
import Quickshell

// The files on the shelf, as a folder's contents are shown. Each can be dragged to another app.
Item {
    id: view

    required property var win
    required property var shell
    required property var tools
    required property var theme
    readonly property var shelf: tools.shelf
    readonly property var files: shelf?.files ?? []

    implicitWidth: 400
    implicitHeight: files.length ? grid.height + 38 : 96

    Component.onCompleted: shelf?.look()

    function key(event: var): bool {
        const k = event.key;
        if (k === Qt.Key_Left)
            grid.moveCurrentIndexLeft();
        else if (k === Qt.Key_Right)
            grid.moveCurrentIndexRight();
        else if (k === Qt.Key_Up)
            grid.moveCurrentIndexUp();
        else if (k === Qt.Key_Down)
            grid.moveCurrentIndexDown();
        else if (k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space)
            grid.currentItem?.open();
        else if (k === Qt.Key_Delete)
            grid.currentItem?.drop();
        else
            return false;
        return true;
    }

    Column {
        visible: !view.files.length
        anchors.centerIn: parent
        spacing: 4

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: "Nothing on the shelf"
            color: view.theme.text
            font.family: "Rubik"
            font.pixelSize: 13
        }

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: "Drop files on it to have them at hand. They stay where they are."
            color: view.theme.muted
            font.family: "Rubik"
            font.pixelSize: 12
        }
    }

    GridView {
        id: grid

        width: parent.width
        height: Math.min(4, Math.ceil(view.files.length / 4)) * cellHeight
        cellWidth: 100
        cellHeight: 104
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height && !view.tools.dragging
        model: ScriptModel {
            values: view.files
        }

        delegate: Rectangle {
            id: item

            required property string modelData
            readonly property string name: view.shelf?.nameOf(modelData) ?? ""
            readonly property string kind: view.shelf?.kinds[modelData] ?? ""
            readonly property bool gone: kind === "gone"
            readonly property bool picture: !kind && view.shell.isPicture(name)

            function open(): void {
                if (gone)
                    return;
                if (kind === "folder") {
                    view.shell.openFolder(modelData);
                } else {
                    Quickshell.execDetached(["xdg-open", modelData]);
                    view.shell.hide();
                }
            }

            function drop(): void {
                view.shelf?.remove(modelData);
            }

            width: 100
            height: 104
            radius: 10
            color: Qt.alpha(view.theme.text, over.hovered || view.win.keys && GridView.isCurrentItem ? 0.12 : 0)

            HoverHandler {
                id: over
            }

            TapHandler {
                onTapped: item.open()
            }

            DragHandler {
                id: pull

                target: null
                enabled: !item.gone
                // Not until the pointer has moved, and then with a picture of what is carried
                onActiveChanged: {
                    if (active)
                        icon.grabToImage(shot => {
                            carried.Drag.imageSource = shot.url;
                            carried.Drag.active = pull.active;
                        }, Qt.size(56, 56));
                    else
                        carried.Drag.active = false;
                }
            }

            Item {
                id: carried

                Drag.dragType: Drag.Automatic
                Drag.supportedActions: Qt.CopyAction | Qt.LinkAction // never to be moved
                Drag.proposedAction: Qt.CopyAction
                Drag.hotSpot: Qt.point(28, 28)
                Drag.mimeData: ({ "text/uri-list": item.modelData + "\r\n" })
                Drag.onDragStarted: view.tools.dragging = true
                Drag.onDragFinished: view.tools.dragging = false
                Component.onDestruction: if (Drag.active) view.tools.dragging = false
            }

            Image {
                id: icon

                anchors.horizontalCenter: parent.horizontalCenter
                y: 8
                width: 56
                height: 56
                opacity: item.gone ? 0.35 : 1
                asynchronous: true
                sourceSize: Qt.size(112, 112)
                source: item.picture ? item.modelData : Quickshell.iconPath(item.kind === "folder" ? "folder" : view.shell.fileIcon(item.name), "text-x-generic")
                fillMode: Image.PreserveAspectFit
            }

            Text {
                y: 68
                x: 6
                width: parent.width - 12
                horizontalAlignment: Text.AlignHCenter
                text: item.gone ? `${item.name} is gone` : item.name
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                color: item.gone ? view.theme.muted : view.theme.text
                font.family: "Rubik"
                font.pixelSize: 11
            }

            ToolButton {
                visible: over.hovered
                x: parent.width - width - 4
                y: 4
                width: 22
                theme: view.theme
                text: "\u2715"
                onClicked: item.drop()
            }
        }
    }

    Item {
        visible: view.files.length > 0
        y: grid.height
        width: parent.width
        height: 38

        Text {
            anchors.verticalCenter: parent.verticalCenter
            x: 10
            text: "Drag them out to other apps"
            color: view.theme.muted
            font.family: "Rubik"
            font.pixelSize: 12
        }

        ToolButton {
            anchors.verticalCenter: parent.verticalCenter
            x: parent.width - width - 6
            theme: view.theme
            text: "Take All Off"
            onClicked: view.shelf?.clear()
        }
    }
}
