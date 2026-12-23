import QtQuick
import Quickshell

// A small button in the popup of one of the tools
Rectangle {
    id: button

    required property var theme
    property alias text: said.text
    property bool chosen: false
    property bool quiet: false // no more than its text until pointed at

    signal clicked

    implicitWidth: said.implicitWidth + (quiet ? 14 : 22)
    implicitHeight: quiet ? 22 : 26
    radius: 8
    color: chosen ? theme.accent : Qt.alpha(theme.text, mouse.containsMouse ? 0.18 : quiet ? 0 : 0.09)

    Text {
        id: said

        anchors.centerIn: parent
        textFormat: Text.PlainText
        color: button.chosen ? button.theme.surface : button.theme.text
        font.family: "Rubik"
        font.pixelSize: 12
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        hoverEnabled: true
        onClicked: button.clicked()
    }
}
