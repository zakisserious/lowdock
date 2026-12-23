import QtQuick

// The line of the song that is sung now. The next one pushes it up and away.
Item {
    id: view

    required property var lyrics
    required property var theme
    property bool on: false // in sight, so the words are worth looking for
    property int size: 14

    readonly property real wide: Math.min(width, now.implicitWidth)
    readonly property int rows: now.lineCount
    readonly property string line: lyrics?.line || "\u266a"
    property real turn: 1

    function count(yes: bool): void {
        if (yes !== counted && lyrics)
            lyrics.viewers += yes ? 1 : -1;
        counted = yes;
    }

    property bool counted: false
    onOnChanged: count(on)
    Component.onCompleted: {
        now.text = line;
        count(on);
    }
    Component.onDestruction: count(false)

    onLineChanged: {
        before.text = now.text;
        now.text = line;
        if (on)
            change.restart();
    }

    NumberAnimation {
        id: change

        target: view
        property: "turn"
        from: 0
        to: 1
        duration: 280
        easing.type: Easing.OutCubic
        onStopped: view.turn = 1
    }

    component Line: Text {
        width: view.width
        height: view.height
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        maximumLineCount: 2
        elide: Text.ElideRight
        color: view.theme.text
        font.family: "Rubik"
        font.pixelSize: view.size
        font.weight: Font.Medium
    }

    Line {
        id: before

        visible: view.turn < 1
        y: -14 * view.turn
        opacity: Math.max(0, 1 - view.turn * 1.8)
    }

    Line {
        id: now

        y: 14 * (1 - view.turn)
        opacity: Math.max(0, view.turn * 1.5 - 0.5)
    }
}
