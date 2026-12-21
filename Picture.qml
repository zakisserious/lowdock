import QtQuick
import Quickshell.Wayland

// A picture of a window or a screen, however this desktop takes them. Set `source` to take one, and
// call again() for another.
Item {
    id: picture

    required property var desk
    property var source: null
    property bool live: false
    property size limit // the most pixels worth having; none for as many as there are
    readonly property bool plasma: desk.name === "plasma"
    readonly property bool hasContent: plasma ? image.status === Image.Ready : view.item?.hasContent ?? false
    // Width over height
    readonly property real ratio: !hasContent ? 0 : plasma ? image.implicitWidth / image.implicitHeight : view.item.implicitWidth / view.item.implicitHeight
    property bool waiting: false // for KWin's answer; others may have asked for the same thing
    readonly property string key: plasma && source ? source.wid ?? source.name : ""

    function again(): void {
        if (plasma)
            ask();
        else if (view.item?.hasContent)
            view.item.captureFrame();
    }

    // Starts over, for a source that couldn't be pictured yet
    function retry(): void {
        const s = source;
        source = null;
        source = s;
    }

    function ask(): void {
        waiting = key !== "";
        if (waiting)
            desk.send(`${source.wid ? "shot" : "screen"} ${key} ${Math.round(limit.width) || 0}`);
    }

    onKeyChanged: {
        image.source = "";
        ask();
    }

    Loader {
        id: view

        anchors.fill: parent
        active: !picture.plasma && picture.desk.name !== ""

        sourceComponent: ScreencopyView {
            captureSource: picture.source
            live: picture.live
            constraintSize: picture.limit
        }
    }

    Image {
        id: image

        anchors.fill: parent
        visible: picture.plasma
        cache: false
        retainWhileLoading: true
        mipmap: true
    }

    Connections {
        target: picture.plasma ? picture.desk : null

        function onPictured(id: string, path: string): void {
            if (!picture.waiting || id !== picture.key)
                return;
            picture.waiting = false;
            if (path) {
                image.source = "";
                image.source = "file://" + path;
            }
        }
    }

    // About 12 a second is as fast as it is worth asking KWin
    Timer {
        interval: 80
        repeat: true
        running: picture.plasma && picture.live && picture.visible && picture.key !== ""
        onTriggered: picture.ask()
    }
}
