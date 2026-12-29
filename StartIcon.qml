import QtQuick
import Quickshell

// An app's or a file's picture on the Start menu, loaded no larger than it is shown
Image {
    required property var menu
    property string app
    property real size: 40
    readonly property int dots: Math.ceil(size * Screen.devicePixelRatio)

    width: size
    height: size
    // Not asynchronous: KDE's icon loader crashes when two threads use it at once
    sourceSize: Qt.size(dots, dots)
    source: !app ? "" : app[0] === "!" ? Quickshell.iconPath(menu.finder.actionIcon(app), "preferences-system") : menu.shell.iconOf(app)
    fillMode: Image.PreserveAspectFit
}
