import QtQuick

// A folder of pinned apps, opened over the Start menu's first page
Item {
    id: folder

    required property var menu
    required property string app // "/" and its name
    readonly property var theme: menu.theme

    function reveal(item: Item): void {
        const y = item.mapToItem(view.contentItem, 0, 0).y;
        view.contentY = Math.max(0, Math.min(y, Math.max(view.contentY, y + item.height - view.height)));
    }

    function rename(): void {
        title.forceActiveFocus();
        title.selectAll();
    }

    Rectangle {
        anchors.fill: parent
        radius: 14
        color: Qt.alpha(folder.theme.raised, 0.72)

        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            onClicked: folder.menu.closeFolder()
            onWheel: wheel => wheel.accepted = true
        }
    }

    Rectangle {
        anchors.centerIn: parent
        width: 428
        height: Math.min(parent.height - 12, 56 + pins.height + 10)
        radius: 18
        color: Qt.tint(folder.theme.raised, Qt.alpha(folder.theme.text, 0.05))
        border.width: 1
        border.color: Qt.alpha(folder.theme.text, 0.14)

        NumberAnimation on scale {
            from: 0.92
            to: 1
            duration: folder.menu.calm ? 0 : 150
            easing.type: Easing.OutCubic
        }

        MouseArea {
            anchors.fill: parent
        }

        Rectangle {
            x: 12
            y: 10
            width: parent.width - 24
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
                text: folder.app.slice(1)
                onAccepted: folder.menu.listen()
                onActiveFocusChanged: if (!activeFocus) folder.menu.rename(folder.app, text)
                Keys.onPressed: event => {
                    if (event.key === Qt.Key_Escape || event.key === Qt.Key_Down || event.key === Qt.Key_Tab) {
                        if (event.key === Qt.Key_Escape)
                            text = folder.app.slice(1);
                        event.accepted = true;
                        folder.menu.listen();
                    }
                }
            }
        }

        Flickable {
            id: view

            x: 10
            y: 52
            width: parent.width - 20
            height: parent.height - y - 6
            contentHeight: pins.height
            interactive: contentHeight > height
            clip: interactive
            boundsBehavior: Flickable.StopAtBounds

            StartPins {
                id: pins

                width: parent.width
                menu: folder.menu
                ids: folder.menu.inFolder(folder.app)
                within: folder.app
                across: 4
            }
        }
    }
}
