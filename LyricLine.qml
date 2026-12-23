import QtQuick

// The line of the song that is sung now, lit up word by word. The next one waits below it, if there is room for
// that, and moves up into its place.
Item {
    id: view

    required property var lyrics
    required property var theme
    property bool on: false // in sight, so the words are worth looking for
    property bool more: false // with the next line below
    property int size: 14

    readonly property int rows: now.lineCount
    readonly property string line: lyrics?.line || "\u266a"
    readonly property string ahead: more ? lyrics?.ahead ?? "" : ""
    readonly property int at: lyrics?.index ?? -1 // a line can come twice
    // As wide as both, so that it seldom changes
    readonly property real wide: Math.min(width, Math.max(now.implicitWidth, more ? after.implicitWidth : 0))
    readonly property real below: ahead ? size + 5 : 0
    property string shown: line
    property real turn: 1

    function count(yes: bool): void {
        if (yes !== counted && lyrics)
            lyrics.viewers += yes ? 1 : -1;
        counted = yes;
    }

    property bool counted: false
    onOnChanged: count(on)
    Component.onCompleted: count(on)
    Component.onDestruction: count(false)

    function go(): void {
        before.text = shown;
        shown = line;
        if (on)
            change.restart();
    }

    onAtChanged: Qt.callLater(go)
    onLineChanged: Qt.callLater(go)

    // What has been sung, the word that is, and what is to come
    function lit(text: string, word: int): string {
        const safe = text.replace(/&/g, "&amp;").replace(/</g, "&lt;").split(" ");
        const paint = (words, colour) => words.length ? `<font color="${colour}">${words.join(" ")}</font>` : "";
        const dim = Qt.tint(theme.surface, Qt.alpha(theme.text, 0.5));
        return [paint(safe.slice(0, Math.max(0, word - 1)), theme.text), paint(safe.slice(Math.max(0, word - 1), word), Qt.tint(theme.text, Qt.alpha(theme.accent, 0.75))), paint(safe.slice(word), dim)].filter(p => p).join(" ");
    }

    NumberAnimation {
        id: change

        target: view
        property: "turn"
        from: 0
        to: 1
        duration: 380
        easing.type: Easing.OutCubic
        onStopped: view.turn = 1
    }

    component Line: Text {
        width: view.width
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
        height: view.height - view.below
        y: -16 * view.turn
        opacity: Math.max(0, 1 - view.turn * 2)
    }

    Line {
        id: now

        readonly property real small: view.more ? 0.8 + 0.2 * view.turn : 1

        height: view.height - view.below
        y: (view.more ? height / 2 + 8 : 14) * (1 - view.turn)
        scale: small
        opacity: view.more ? 0.5 + 0.5 * view.turn : Math.max(0, view.turn * 1.5 - 0.5)
        textFormat: view.shown === "\u266a" || view.lyrics?.plain ? Text.PlainText : Text.StyledText
        text: textFormat === Text.PlainText ? view.shown : view.lit(view.shown, view.lyrics?.word ?? 0)
    }

    Line {
        id: after

        visible: view.more && text !== ""
        y: view.height - view.below - 1
        height: view.below
        maximumLineCount: 1
        wrapMode: Text.NoWrap
        font.pixelSize: view.size - 3
        opacity: 0.45 * Math.max(0, view.turn * 2 - 1)
        text: view.ahead
    }
}
