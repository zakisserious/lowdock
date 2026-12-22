import QtQuick
import Quickshell
import Quickshell.Wayland

// Notices when something other than the dock is clicked
Scope {
    id: grab

    property bool active: false

    signal cleared

    // An invisible window under the dock takes the click, as a menu would. Hyprland has a grab of its own,
    // but it ends itself when the dock insists on the keyboard
    Variants {
        model: grab.active ? Quickshell.screens : []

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
