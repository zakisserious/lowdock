import QtQuick
import Quickshell

// One of the desktop's plain icons, such as "go-home-symbolic", in exactly the colour it is given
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
        visible: GraphicsInfo.api === GraphicsInfo.Software // which has no shaders
        source: sign.path
        sourceSize: Qt.size(sign.width * 2, sign.height * 2)
        fillMode: Image.PreserveAspectFit
    }

    ShaderEffect {
        readonly property Image source: plain
        readonly property color ink: sign.ink

        anchors.fill: parent
        visible: sign.path !== ""
        fragmentShader: Qt.resolvedUrl("sign.frag.qsb")
    }
}
