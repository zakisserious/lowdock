import QtQuick
import Quickshell
import Quickshell.Services.Pipewire
import Quickshell.Services.SystemTray
import Quickshell.Services.UPower
import Quickshell.Wayland
import Quickshell.Widgets

// The clock and the system tray, for a desktop without a bar. In the corner, and only out with the dock.
PanelWindow {
    id: bar

    required property var shell
    required property var config
    required property var theme
    required property var dock

    readonly property var sink: Pipewire.defaultAudioSink?.audio ?? null
    readonly property var battery: UPower.displayDevice?.isLaptopBattery ? UPower.displayDevice : null
    readonly property bool hovered: hover.hovered
    // Above the dock where they would meet, or beside it on the right
    readonly property bool meets: config.position === "bottom" && dock.rowLeft + dock.rowWidth + dock.pad + dock.overflow * 1.4 + 24 > dock.width - width
    readonly property bool beside: config.position === "right" && dock.rowLeft + dock.rowWidth + dock.pad + dock.overflow * 1.4 + 24 > dock.height - height
    readonly property real deep: dock.pillHeight + 16

    screen: dock.screen
    color: "transparent"
    implicitWidth: Math.max(row.width + 20, expanded ? drawer.width : 0)
    implicitHeight: 48 + (expanded ? drawer.height + 8 : 0)
    exclusiveZone: 0
    anchors.right: true
    anchors.bottom: true
    margins.right: 8 + (beside && !dock.reserves ? deep : 0)
    margins.bottom: 8 + (meets && !dock.reserves ? deep : 0)
    WlrLayershell.namespace: "quickshell-dock-status"
    WlrLayershell.layer: WlrLayer.Top

    HoverHandler {
        id: hover
    }

    // Tray icons are kept in a drawer over the arrow
    property bool expanded: false

    onVisibleChanged: expanded = false

    Timer {
        interval: 1500
        running: bar.expanded && !bar.hovered
        onTriggered: bar.expanded = false
    }

    // Nothing under the empty space beside the drawer is blocked
    mask: Region {
        item: panel

        Region {
            item: bar.expanded ? drawer : null
        }
    }

    PwObjectTracker {
        objects: [Pipewire.defaultAudioSink]
    }

    SystemClock {
        id: clock

        precision: SystemClock.Minutes
    }

    Rectangle {
        id: drawer

        visible: bar.expanded
        anchors.right: parent.right
        width: icons.width + 16
        height: icons.height + 16
        radius: 16
        color: Qt.alpha(bar.theme.raised, 0.96)
        border.width: 1
        border.color: Qt.alpha(bar.theme.line, 0.7)

        Grid {
            id: icons

            anchors.centerIn: parent
            columns: Math.min(6, Math.max(1, SystemTray.items.values.length))

            Repeater {
                model: SystemTray.items

                TrayIcon {}
            }
        }
    }

    Rectangle {
        id: panel

        anchors.right: parent.right
        anchors.bottom: parent.bottom
        width: row.width + 20
        height: 48
        radius: 18
        color: Qt.alpha(bar.theme.surface, bar.config.glass ? 0.6 : bar.theme.alpha)
        border.width: 1
        border.color: Qt.alpha(bar.theme.line, 0.7)
    }

    Row {
        id: row

        anchors.centerIn: panel
        height: 36
        spacing: 0

        Spot {
            visible: SystemTray.items.values.length > 0
            onClicked: bar.expanded = !bar.expanded

            Words {
                anchors.centerIn: parent
                rotation: bar.expanded ? 180 : 0
                text: "\u2303"
                font.pixelSize: 16

                Behavior on rotation { NumberAnimation { duration: 140 } }
            }
        }

        Spot {
            visible: bar.sink !== null
            width: loud.implicitWidth + 16
            onClicked: bar.sink.muted = !bar.sink.muted
            onTurned: by => bar.sink.volume = Math.max(0, Math.min(1, bar.sink.volume + (by > 0 ? 0.04 : -0.04)))

            Words {
                id: loud

                anchors.centerIn: parent
                text: bar.sink?.muted ? "Muted" : `\u266a ${Math.round((bar.sink?.volume ?? 0) * 100)}%`
            }
        }

        Spot {
            visible: bar.battery !== null
            width: charge.implicitWidth + 16

            Words {
                id: charge

                anchors.centerIn: parent
                color: (bar.battery?.percentage ?? 1) < 0.2 && UPower.onBattery ? bar.theme.badge : bar.theme.text
                text: `${UPower.onBattery ? "" : "\u26a1"}${Math.round((bar.battery?.percentage ?? 0) * 100)}%`
            }
        }

        Spot {
            width: Math.max(time.implicitWidth, date.implicitWidth) + 20

            Words {
                id: time

                anchors.horizontalCenter: parent.horizontalCenter
                y: 2
                font.weight: Font.DemiBold
                text: clock.date.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
            }

            Words {
                id: date

                anchors.horizontalCenter: parent.horizontalCenter
                y: 19
                opacity: 0.75
                font.pixelSize: 11
                text: clock.date.toLocaleDateString(Qt.locale(), Locale.ShortFormat)
            }
        }
    }

    component TrayIcon: Spot {
        id: spot

        required property var modelData

        width: 34
        height: 34
        onClicked: mouse => {
            if (mouse.button === Qt.MiddleButton)
                modelData.secondaryActivate();
            else if (mouse.button === Qt.RightButton || modelData.onlyMenu)
                menu.open();
            else
                modelData.activate();
        }
        onTurned: by => modelData.scroll(by, false)

        IconImage {
            anchors.centerIn: parent
            implicitSize: 20
            source: spot.modelData.icon
        }

        QsMenuAnchor {
            id: menu

            menu: spot.modelData.menu
            anchor.item: spot
            anchor.edges: Edges.Top
            anchor.gravity: Edges.Top
        }
    }

    component Words: Text {
        color: bar.theme.text
        font.family: "Rubik"
        font.pixelSize: 13
    }

    component Spot: MouseArea {
        id: area

        signal turned(by: int)

        width: 28
        height: 36
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
        onWheel: wheel => turned(wheel.angleDelta.y)

        Rectangle {
            anchors.fill: parent
            radius: 9
            color: Qt.alpha(bar.theme.text, area.containsMouse ? 0.12 : 0)
        }
    }
}
