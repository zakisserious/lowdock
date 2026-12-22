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
    implicitWidth: Math.max(row.width + 20, asked ? choices.width : expanded ? drawer.width : 0, hint ? note.width : 0)
    implicitHeight: 48 + (asked ? choices.height + 8 : expanded ? drawer.height + 8 : 0) + (hint && !asked ? note.height + 8 : 0)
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

    onVisibleChanged: {
        expanded = false;
        path = [];
    }

    // The menu of a tray icon, and those inside it that were opened
    property var path: []
    readonly property bool asked: path.length > 0

    function link(command: string): void {
        // Whichever of these there is
        Quickshell.execDetached(["sh", "-c", `for c in ${command}; do command -v "\${c%%:*}" >/dev/null && exec $(printf %s "$c" | tr : " "); done`]);
        shell.hide();
    }

    // On its own, as not every Quickshell knows about these
    LazyLoader {
        id: links

        active: true
        source: "Links.qml"
    }
    readonly property var net: links.item

    QsMenuOpener {
        id: opener

        menu: bar.path[bar.path.length - 1] ?? null
    }

    // Says what the pointer rests on
    property string hint: ""

    Timer {
        interval: 1500
        running: (bar.expanded || bar.asked) && !bar.hovered
        onTriggered: {
            bar.expanded = false;
            bar.path = [];
        }
    }

    // Nothing under the empty space beside the drawer is blocked
    mask: Region {
        item: panel

        Region {
            item: bar.asked ? choices : bar.expanded ? drawer : null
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

        visible: bar.expanded && !bar.asked
        anchors.right: parent.right
        anchors.bottom: panel.top
        anchors.bottomMargin: 8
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
        id: note

        visible: bar.hint !== "" && !bar.asked
        anchors.right: parent.right
        anchors.bottom: bar.expanded ? drawer.top : panel.top
        anchors.bottomMargin: 8
        width: noteText.implicitWidth + 22
        height: 30
        radius: 10
        color: Qt.alpha(Qt.tint(bar.theme.raised, Qt.alpha(bar.theme.text, 0.07)), 0.98)
        border.width: 1
        border.color: Qt.alpha(bar.theme.text, 0.18)

        Words {
            id: noteText

            anchors.centerIn: parent
            width: Math.min(implicitWidth, 320)
            elide: Text.ElideRight
            text: bar.hint
        }
    }

    // Drawn here, as Quickshell only opens the desktop's own menus with all of Qt's widgets loaded
    Rectangle {
        id: choices

        visible: bar.asked
        anchors.right: parent.right
        anchors.bottom: panel.top
        anchors.bottomMargin: 8
        width: 264
        height: Math.min(choiceList.height + 12, (bar.screen?.height ?? 1080) - 160)
        radius: 14
        color: Qt.alpha(bar.theme.raised, 0.98)
        border.width: 1
        border.color: Qt.alpha(bar.theme.text, 0.13)

        Flickable {
            anchors.fill: parent
            anchors.margins: 6
            contentHeight: choiceList.height
            boundsBehavior: Flickable.StopAtBounds
            interactive: contentHeight > height
            clip: true

            Column {
                id: choiceList

                width: parent.width

                Choice {
                    visible: bar.path.length > 1
                    words: "\u2039  Back"
                    onClicked: bar.path = bar.path.slice(0, -1)
                }

                Repeater {
                    model: opener.children

                    Choice {
                        required property var modelData

                        line: modelData.isSeparator
                        enabled: modelData.enabled && !line
                        // An underscore marks the letter to press
                        words: (modelData.text ?? "").replace(/_(?!_)/, "").replace(/__/g, "_")
                        sign: modelData.checkState === Qt.Checked ? "\u2713" : ""
                        picture: modelData.icon ?? ""
                        deeper: modelData.hasChildren
                        onClicked: {
                            if (deeper) {
                                bar.path = [...bar.path, modelData];
                                return;
                            }
                            modelData.triggered();
                            bar.path = [];
                            bar.expanded = false;
                        }
                    }
                }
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
            visible: bar.net?.known ?? false
            hint: bar.net?.name ?? ""
            onClicked: bar.link("systemsettings:kcm_networkmanagement gnome-control-center:network nm-connection-editor")

            Sign {
                anchors.centerIn: parent
                names: bar.net?.signs ?? []
                ink: bar.theme.text
            }
        }

        Spot {
            visible: bar.net?.bluetooth ?? false
            hint: bar.net?.pairedNames ?? ""
            onClicked: bar.link("systemsettings:kcm_bluetooth gnome-control-center:bluetooth blueman-manager overskride blueberry")

            Sign {
                anchors.centerIn: parent
                opacity: bar.net?.paired.length ? 1 : 0.6
                names: ["bluetooth-active-symbolic", "bluetooth-symbolic", "network-bluetooth-symbolic"]
                ink: bar.theme.text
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
                bar.path = modelData.menu ? [modelData.menu] : [];
            else
                modelData.activate();
        }
        onTurned: by => modelData.scroll(by, false)
        hint: modelData.tooltipTitle || modelData.title || ""

        IconImage {
            anchors.centerIn: parent
            implicitSize: 20
            source: spot.modelData.icon
        }
    }

    component Choice: MouseArea {
        id: choice

        property string words
        property string sign
        property string picture
        property bool line: false
        property bool deeper: false

        width: parent?.width ?? 0
        height: line ? 9 : 30
        hoverEnabled: true

        Rectangle {
            anchors.fill: parent
            radius: 7
            color: Qt.alpha(bar.theme.text, choice.containsMouse && choice.enabled ? 0.11 : 0)
        }

        Rectangle {
            visible: choice.line
            anchors.centerIn: parent
            width: parent.width - 16
            height: 1
            color: Qt.alpha(bar.theme.text, 0.1)
        }

        Words {
            visible: choice.sign !== ""
            x: 12
            anchors.verticalCenter: parent.verticalCenter
            color: bar.theme.accent
            text: choice.sign
        }

        IconImage {
            visible: choice.picture !== "" && choice.sign === "" && !choice.line
            x: 10
            anchors.verticalCenter: parent.verticalCenter
            implicitSize: 16
            source: choice.picture
        }

        Words {
            visible: !choice.line
            x: 36
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - 60
            elide: Text.ElideRight
            opacity: choice.enabled ? 1 : 0.45
            text: choice.words
        }

        Words {
            visible: choice.deeper
            anchors.right: parent.right
            anchors.rightMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            text: "\u203a"
        }
    }

    component Words: Text {
        textFormat: Text.PlainText
        color: bar.theme.text
        font.family: "Rubik"
        font.pixelSize: 13
    }

    component Spot: MouseArea {
        id: area

        property string hint: ""

        signal turned(by: int)

        // Whether the pointer came here or left, the last one told wins
        onContainsMouseChanged: {
            if (containsMouse)
                bar.hint = hint;
            else if (bar.hint === hint)
                bar.hint = "";
        }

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
