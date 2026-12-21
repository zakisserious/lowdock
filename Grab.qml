import QtQuick
import Quickshell
import Quickshell.Wayland

// Keeps the keyboard on `windows` until something else is clicked
Scope {
    id: grab

    required property var desk
    property bool active: false
    property var windows: []

    signal cleared

    LazyLoader {
        active: grab.desk.name === "hyprland"
        source: "HyprlandGrab.qml"
        onItemChanged: {
            if (!item)
                return;
            item.active = Qt.binding(() => grab.active);
            item.windows = Qt.binding(() => grab.windows);
            item.cleared.connect(grab.cleared);
        }
    }

    // Elsewhere, an invisible window under the dock takes the click, as a menu would
    Variants {
        model: grab.desk.name !== "hyprland" && grab.active ? Quickshell.screens : []

        PanelWindow {
            required property ShellScreen modelData

            screen: modelData
            color: "transparent"
            exclusionMode: ExclusionMode.Ignore
            anchors.left: true
            anchors.right: true
            anchors.top: true
            anchors.bottom: true
            WlrLayershell.layer: WlrLayer.Top
            WlrLayershell.namespace: "quickshell-dock-away"

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.AllButtons
                onPressed: grab.cleared()
            }
        }
    }
}
