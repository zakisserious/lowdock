pragma ComponentBehavior: Bound

import QtQuick
import Quickshell

// The weather now, by the hour and for the next days
Item {
    id: view

    required property var win
    required property var shell
    required property var tools
    required property var theme
    readonly property var weather: tools.weather
    readonly property var now: weather?.now ?? null
    readonly property var hours: now ? weather.ahead() : []
    readonly property var days: now ? weather.daysAhead() : []
    readonly property real coldest: Math.min(...days.map(d => d.low))
    readonly property real warmest: Math.max(...days.map(d => d.high))
    readonly property bool half: /a/i.test(Qt.locale().timeFormat(Locale.ShortFormat)) // 3 PM

    implicitWidth: 360
    implicitHeight: now ? 178 + days.length * 28 + 26 : 104

    Component.onCompleted: weather?.look()

    function key(event: var): bool {
        const step = event.key === Qt.Key_Right ? 1 : event.key === Qt.Key_Left ? -1 : 0;
        strip.move(step * 135);
        return step !== 0;
    }

    function hour(at: string): string {
        const h = Number(at.slice(11, 13));
        return half ? `${h % 12 || 12} ${h < 12 ? "AM" : "PM"}` : `${h}:00`;
    }

    component Said: Text {
        textFormat: Text.PlainText
        color: view.theme.text
        font.family: "Rubik"
        font.pixelSize: 12
    }

    Column {
        visible: !view.now
        anchors.centerIn: parent
        spacing: 10

        Said {
            anchors.horizontalCenter: parent.horizontalCenter
            text: !view.weather?.place ? "Which town should this be about?" : view.weather.failed ? "The weather couldn't be fetched" : "Asking for the weather\u2026"
            font.pixelSize: 13
        }

        ToolButton {
            visible: !view.weather?.place
            anchors.horizontalCenter: parent.horizontalCenter
            theme: view.theme
            text: "Choose It in the Settings"
            onClicked: view.shell.openSettings()
        }
    }

    Item {
        visible: !!view.now
        anchors.fill: parent

        Image {
            x: 10
            y: 6
            width: 60
            height: 60
            sourceSize: Qt.size(120, 120)
            source: view.now ? view.tools.iconOf("&weather") : ""
        }

        Said {
            id: warmth

            x: 82
            y: 8
            text: view.now ? view.weather.degrees(view.now.warmth) : ""
            font.pixelSize: 34
            font.weight: Font.Medium
        }

        Said {
            x: 84
            y: 50
            width: parent.width - x - 10
            elide: Text.ElideRight
            text: view.now ? view.weather.say(view.now.code) : ""
        }

        Said {
            anchors.right: parent.right
            anchors.rightMargin: 10
            y: 16
            width: Math.min(implicitWidth, parent.width - warmth.x - warmth.width - 24)
            elide: Text.ElideRight
            text: view.weather?.shortPlace ?? ""
            font.pixelSize: 13
            font.weight: Font.DemiBold
        }

        Said {
            anchors.right: parent.right
            anchors.rightMargin: 10
            y: 34
            color: view.theme.muted
            text: view.days.length ? `${view.weather.degrees(view.days[0].low)} to ${view.weather.degrees(view.days[0].high)}` : ""
        }

        Rectangle {
            x: 8
            y: 76
            width: parent.width - 16
            height: 1
            color: Qt.alpha(view.theme.text, 0.1)
        }

        ListView {
            id: strip

            function move(by: real): void {
                contentX = Math.max(0, Math.min(contentWidth - width, contentX + by));
            }

            x: 4
            y: 82
            width: parent.width - 8
            height: 84
            orientation: ListView.Horizontal
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: view.hours

            Behavior on contentX { enabled: !strip.moving; NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }

            WheelHandler {
                acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                onWheel: event => strip.move(-(event.angleDelta.y || event.angleDelta.x) * 0.8)
            }

            delegate: Item {
                id: hourly

                required property var modelData
                required property int index

                width: 46
                height: 84

                Said {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 2
                    color: view.theme.muted
                    font.pixelSize: 11
                    text: hourly.index ? view.hour(hourly.modelData.at) : "Now"
                }

                Image {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 18
                    width: 26
                    height: 26
                    sourceSize: Qt.size(52, 52)
                    source: Qt.resolvedUrl(`${view.weather.icon(hourly.modelData.code, hourly.modelData.day)}.svg`)
                }

                Said {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 46
                    text: view.weather.degrees(hourly.modelData.warmth)
                    font.pixelSize: 13
                }

                Said {
                    visible: hourly.modelData.wet >= 10
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 64
                    color: view.theme.muted
                    font.pixelSize: 11
                    text: `${hourly.modelData.wet}%`
                }
            }
        }

        Rectangle {
            x: 8
            y: 170
            width: parent.width - 16
            height: 1
            color: Qt.alpha(view.theme.text, 0.1)
        }

        Column {
            y: 176
            width: parent.width

            Repeater {
                model: view.days

                Item {
                    id: daily

                    required property var modelData
                    required property int index
                    readonly property real range: Math.max(1, view.warmest - view.coldest)

                    width: parent.width
                    height: 28

                    Said {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 10
                        font.pixelSize: 13
                        text: daily.index ? Qt.locale().dayName(new Date(daily.modelData.date + "T12:00:00Z").getUTCDay(), Locale.ShortFormat) : "Today"
                    }

                    Image {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 66
                        width: 22
                        height: 22
                        sourceSize: Qt.size(44, 44)
                        source: Qt.resolvedUrl(`${view.weather.icon(daily.modelData.code, true)}.svg`)
                    }

                    Said {
                        visible: daily.modelData.wet >= 10
                        anchors.verticalCenter: parent.verticalCenter
                        x: 94
                        color: view.theme.muted
                        font.pixelSize: 11
                        text: `${daily.modelData.wet}%`
                    }

                    Said {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 136
                        width: 36
                        horizontalAlignment: Text.AlignRight
                        color: view.theme.muted
                        text: view.weather.degrees(daily.modelData.low)
                    }

                    Rectangle {
                        id: scale

                        anchors.verticalCenter: parent.verticalCenter
                        x: 184
                        width: 122
                        height: 5
                        radius: 3
                        color: Qt.alpha(view.theme.text, 0.12)

                        Rectangle {
                            x: (daily.modelData.low - view.coldest) / daily.range * (scale.width - 5)
                            width: 5 + (daily.modelData.high - daily.modelData.low) / daily.range * (scale.width - 5)
                            height: 5
                            radius: 3
                            color: view.theme.accent
                        }
                    }

                    Said {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 314
                        width: 36
                        text: view.weather.degrees(daily.modelData.high)
                    }
                }
            }
        }

        // They ask to be named
        ToolButton {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 2
            theme: view.theme
            quiet: true
            opacity: 0.7
            text: "Weather data by Open-Meteo.com"
            onClicked: {
                Quickshell.execDetached(["xdg-open", "https://open-meteo.com/"]);
                view.shell.hide();
            }
        }
    }
}
