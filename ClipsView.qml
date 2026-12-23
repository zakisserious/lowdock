pragma ComponentBehavior: Bound

import QtQuick
import Quickshell

// What was copied, newest first. Click one to copy it again.
Item {
    id: view

    required property var win
    required property var shell
    required property var tools
    required property var theme
    readonly property var clips: tools.clips?.kept ?? []
    readonly property bool paused: shell.tools.config.clipboardPaused
    readonly property string problem: tools.clips?.problem ?? ""
    readonly property string hint: ({
            missing: "Install wl-clipboard to use this, then open it again",
            failed: "This desktop doesn't let the dock see what is copied"
        })[problem] ?? (clips.length ? "" : paused ? "Paused. Nothing is kept" : "What you copy will be here")

    implicitWidth: 340
    implicitHeight: 38 + (hint ? 44 : 0) + list.height

    Component.onCompleted: if (problem) tools.clips.retry()

    function use(clip: var): void {
        tools.clips.copy(clip);
        shell.hide();
        win.closePopup();
    }

    function key(event: var): bool {
        const k = event.key;
        if (k === Qt.Key_Up)
            list.decrementCurrentIndex();
        else if (k === Qt.Key_Down)
            list.incrementCurrentIndex();
        else if ((k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space) && clips[list.currentIndex])
            use(clips[list.currentIndex]);
        else if (k === Qt.Key_Delete && clips[list.currentIndex])
            tools.clips.remove(clips[list.currentIndex]);
        else
            return false;
        return true;
    }

    Text {
        x: 10
        y: 10
        text: "Clipboard"
        color: view.theme.text
        font.family: "Rubik"
        font.pixelSize: 13
        font.weight: Font.DemiBold
    }

    Row {
        anchors.right: parent.right
        anchors.rightMargin: 6
        y: 5
        spacing: 6

        ToolButton {
            theme: view.theme
            chosen: view.paused
            text: view.paused ? "Paused" : "Pause"
            onClicked: view.shell.set("clipboardPaused", !view.paused)
        }

        ToolButton {
            visible: view.clips.length > 0
            theme: view.theme
            text: "Clear"
            onClicked: view.tools.clips.clear()
        }
    }

    Text {
        visible: text !== ""
        x: 10
        y: 38
        width: parent.width - 20
        height: 44
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.Wrap
        text: view.hint
        color: view.theme.muted
        font.family: "Rubik"
        font.pixelSize: 12
    }

    ListView {
        id: list

        y: view.implicitHeight - height
        width: parent.width
        height: Math.min(380, contentHeight)
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height
        model: ScriptModel {
            values: view.clips
        }

        delegate: Rectangle {
            id: row

            required property var modelData
            readonly property bool picture: modelData.type !== "text"

            width: ListView.view.width
            height: picture ? 84 : said.height + 16
            radius: 8
            color: Qt.alpha(view.theme.text, over.hovered || view.win.keys && ListView.isCurrentItem ? 0.11 : 0)

            HoverHandler {
                id: over
            }

            TapHandler {
                onTapped: view.use(row.modelData)
            }

            Image {
                visible: row.picture
                x: 10
                y: 8
                width: parent.width - 50
                height: 68
                horizontalAlignment: Image.AlignLeft
                asynchronous: true
                cache: false
                sourceSize.height: 136
                fillMode: Image.PreserveAspectFit
                source: row.picture ? `data:${row.modelData.type};base64,${row.modelData.data}` : ""
            }

            Text {
                id: said

                visible: !row.picture
                x: 10
                y: 8
                width: parent.width - 44
                text: row.picture ? "" : row.modelData.data.slice(0, 300).trim().replace(/\s*\n\s*/g, "\n")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                color: view.theme.text
                font.family: "Rubik"
                font.pixelSize: 13
            }

            ToolButton {
                visible: over.hovered
                anchors.verticalCenter: parent.verticalCenter
                x: parent.width - width - 6
                width: 22
                theme: view.theme
                quiet: true
                text: "\u2715"
                onClicked: view.tools.clips.remove(row.modelData)
            }
        }
    }
}
