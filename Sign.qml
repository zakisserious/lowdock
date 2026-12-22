import QtQuick
import QtQuick.Effects
import Quickshell

// One of the desktop's plain icons, such as "go-home-symbolic", in a colour of our own
Item {
    id: sign

    property var names: [] // the first that the icon theme has
    property color ink: "white"
    readonly property string path: {
        for (const name of names) {
            const found = Quickshell.iconPath(name, true);
            if (found)
                return found;
        }
        return "";
    }

    implicitWidth: 16
    implicitHeight: 16

    Image {
        id: plain

        anchors.fill: parent
        visible: false
        source: sign.path
        sourceSize: Qt.size(sign.width * 2, sign.height * 2)
        fillMode: Image.PreserveAspectFit
    }

    MultiEffect {
        anchors.fill: parent
        visible: sign.path !== ""
        source: plain
        brightness: 1
        colorization: 1
        colorizationColor: sign.ink
    }
}
