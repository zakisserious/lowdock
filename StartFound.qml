import QtQuick
import Quickshell

// What a search on the Start menu found: the best answer large, with what can be done with it, and the others below
Item {
    id: found

    required property var menu
    readonly property var theme: menu.theme
    readonly property string best: menu.order[0] ?? ""
    readonly property var rest: menu.order.slice(1)

    StartSpot {
        id: top

        visible: found.best !== ""
        y: 4
        width: parent.width
        height: Math.max(100, 16 + acts.height)
        menu: found.menu
        app: found.best
        at: 0
        color: Qt.alpha(found.theme.text, 0.04)

        StartIcon {
            x: 18
            anchors.verticalCenter: parent.verticalCenter
            size: 60
            menu: found.menu
            app: found.best
        }

        Column {
            x: 94
            anchors.verticalCenter: parent.verticalCenter
            width: acts.x - x - 12
            spacing: 4

            Words {
                width: parent.width
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                font.pixelSize: 18
                font.weight: Font.DemiBold
                text: found.menu.nameOf(found.best)
            }

            Words {
                visible: text !== ""
                width: parent.width
                elide: Text.ElideRight
                color: found.menu.quiet
                font.pixelSize: 12
                text: found.menu.noteOf(found.best)
            }
        }

        Column {
            id: acts

            anchors.right: parent.right
            anchors.rightMargin: 8
            anchors.verticalCenter: parent.verticalCenter
            width: 172

            Repeater {
                model: found.menu.acts

                Rectangle {
                    id: act

                    required property var modelData
                    required property int index
                    readonly property bool on: found.menu.chosen === 0 && found.menu.act === index && found.menu.footAt < 0

                    width: acts.width
                    height: 30
                    radius: 8
                    color: Qt.alpha(found.theme.text, on ? 0.12 : actMouse.containsMouse ? 0.08 : 0)

                    Sign {
                        x: 10
                        anchors.verticalCenter: parent.verticalCenter
                        names: act.modelData.signs
                        ink: act.on ? found.menu.strong : found.theme.text
                    }

                    Words {
                        x: 36
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - 44
                        elide: Text.ElideRight
                        text: act.modelData.text
                    }

                    MouseArea {
                        id: actMouse

                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: act.modelData.run()
                    }
                }
            }
        }
    }

    ListView {
        y: top.height + 8
        width: parent.width
        height: parent.height - y
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        reuseItems: true
        currentIndex: found.menu.chosen - 1
        highlightMoveDuration: 0
        model: ScriptModel {
            values: found.rest
        }

        delegate: Column {
            id: result

            required property string modelData
            required property int index
            readonly property string group: found.menu.groupOf(modelData)

            width: ListView.view.width

            Words {
                visible: result.index === 0 || found.menu.groupOf(found.rest[result.index - 1] ?? "") !== result.group
                x: 8
                height: 28
                verticalAlignment: Text.AlignVCenter
                color: found.menu.quiet
                font.pixelSize: 12
                font.weight: Font.DemiBold
                text: result.group
            }

            StartLine {
                width: parent.width
                menu: found.menu
                app: result.modelData
                at: result.index + 1
            }
        }
    }

    component Words: Text {
        color: found.theme.text
        textFormat: Text.PlainText
        font.family: "Rubik"
        font.pixelSize: 13
    }
}
