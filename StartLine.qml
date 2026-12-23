import QtQuick

// An app, a file or an answer on a line of its own, on the Start menu
StartSpot {
    id: line

    height: 38
    cut: name.truncated ? name.text : ""

    StartIcon {
        x: 10
        anchors.verticalCenter: parent.verticalCenter
        size: 24
        menu: line.menu
        app: line.app
    }

    Text {
        id: name

        x: 48
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width - x - note.width - 24
        elide: Text.ElideRight
        textFormat: Text.PlainText
        color: line.menu.theme.text
        font.family: "Rubik"
        font.pixelSize: 13
        text: line.menu.nameOf(line.app)
    }

    Text {
        id: note

        anchors.right: parent.right
        anchors.rightMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        width: Math.min(implicitWidth, 170)
        elide: Text.ElideRight
        textFormat: Text.PlainText
        color: line.menu.quiet
        font.family: "Rubik"
        font.pixelSize: 11
        text: line.menu.noteOf(line.app)
    }
}
