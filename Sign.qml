import QtQuick
import Quickshell

// One of the desktop's plain icons, such as "go-home-symbolic", in exactly the colour it is given
Item {
    id: sign

    property var names: [] // the first that the icon theme has
    property color ink: "white"
    property color ink2: ink // towards the lower right
    property string file: "" // a picture of the dock's own instead
    property real dots: width * 2
    property real weight: 1
    readonly property string path: {
        if (file)
            return file;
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
        sourceSize: Qt.size(sign.dots, sign.dots)
        fillMode: Image.PreserveAspectFit
    }

    ShaderEffect {
        readonly property Image source: plain
        readonly property color ink: sign.ink
        readonly property color ink2: sign.ink2
        readonly property real weight: sign.weight

        anchors.fill: parent
        visible: sign.path !== ""
        fragmentShader: Qt.resolvedUrl("sign.frag.qsb")
    }
}
