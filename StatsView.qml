pragma ComponentBehavior: Bound

import QtQuick
import Quickshell

// How busy the computer is, with the last minute or so of it
Item {
    id: view

    required property var win
    required property var shell
    required property var tools
    required property var theme
    readonly property var stats: tools.stats
    readonly property var past: stats?.past ?? []
    readonly property var monitor: shell.monitors()[0] ?? null
    readonly property real busiest: Math.max(100 * 1024, ...past.map(p => p.down + p.up)) // so that next to nothing looks it

    implicitWidth: 300
    implicitHeight: rows.height + 12

    function key(event: var): bool {
        return false;
    }

    component Said: Text {
        textFormat: Text.PlainText
        color: view.theme.text
        font.family: "Rubik"
        font.pixelSize: 13
    }

    component Line: Item {
        id: line

        property string name
        property string value

        width: rows.width
        height: 24

        Said {
            anchors.verticalCenter: parent.verticalCenter
            text: line.name
        }

        Said {
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            text: line.value
            font.weight: Font.DemiBold
        }
    }

    // The newest at the right
    component Past: Item {
        id: chart

        property var of // how high one of them is, from 0 to 1

        width: rows.width
        height: 34

        Repeater {
            model: 40

            Rectangle {
                required property int index
                readonly property var at: view.past[index - 40 + view.past.length] ?? null

                x: index * (chart.width + 2) / 40
                width: (chart.width + 2) / 40 - 2
                height: at ? Math.max(2, chart.height * Math.min(1, chart.of(at))) : 2
                y: chart.height - height
                radius: 1.5
                color: at ? view.theme.accent : Qt.alpha(view.theme.text, 0.12)
            }
        }
    }

    Column {
        id: rows

        x: 10
        y: 4
        width: parent.width - 20
        spacing: 3

        Line {
            name: "Processor"
            value: (view.stats?.processor ?? -1) < 0 ? "\u2026" : `${view.stats.processor}%`
        }

        Past {
            of: p => p.processor / 100
        }

        Line {
            name: "Memory"
            value: view.stats ? `${view.stats.size(view.stats.memory)} of ${view.stats.size(view.stats.memoryAll)}` : ""
        }

        Rectangle {
            width: parent.width
            height: 6
            radius: 3
            color: Qt.alpha(view.theme.text, 0.12)

            Rectangle {
                width: parent.width * (view.stats?.memoryPart ?? 0)
                height: parent.height
                radius: 3
                color: view.theme.accent
            }
        }

        Line {
            visible: (view.stats?.warmth ?? 0) > 0
            name: "Temperature"
            value: `${view.stats?.warmth ?? 0} \u00b0C`
        }

        Line {
            name: "Network"
            value: (view.stats?.down ?? -1) < 0 ? "\u2026" : `\u2193 ${view.stats.size(view.stats.down)}/s   \u2191 ${view.stats.size(view.stats.up)}/s`
        }

        Past {
            of: p => (p.down + p.up) / view.busiest
        }

        Item {
            visible: view.monitor !== null
            width: parent.width
            height: 34

            ToolButton {
                anchors.bottom: parent.bottom
                width: parent.width
                theme: view.theme
                text: `Open ${view.monitor?.text ?? ""}`
                onClicked: view.monitor.run()
            }
        }
    }
}
