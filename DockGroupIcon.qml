import QtQuick
import Quickshell

// A folder of pinned apps on the dock: up to four of its apps drawn small in a square
Rectangle {
    id: group

    required property var shell
    required property var theme
    required property string groupId
    readonly property var apps: shell.groupApps(groupId).filter(id => shell.entryFor(id)).slice(0, 4)
    readonly property real gap: Math.max(2, width * 0.06)
    readonly property real inset: width * 0.12
    readonly property real small: (width - inset * 2 - gap) / 2

    radius: Math.min(12, width * 0.28)
    color: Qt.alpha(theme.text, 0.09)
    border.width: Math.max(1, width * 0.02)
    border.color: Qt.alpha(theme.text, 0.14)

    Repeater {
        model: group.apps

        Image {
            required property string modelData
            required property int index

            x: group.inset + index % 2 * (group.small + group.gap)
            y: group.inset + (index >> 1) * (group.small + group.gap)
            width: group.small
            height: group.small
            sourceSize: Qt.size(Math.ceil(width * 2), Math.ceil(height * 2))
            source: group.shell.iconOf(modelData)
            fillMode: Image.PreserveAspectFit
            asynchronous: true
        }
    }
}
