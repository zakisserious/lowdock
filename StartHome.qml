import QtQuick
import Quickshell.Widgets

// The Start menu's first page: pinned apps, those used most, the latest files and what is playing. What there is
// none of takes no room
Flickable {
    id: home

    required property var menu
    readonly property var theme: menu.theme
    readonly property real tall: all.height

    function reveal(item: Item): void {
        const y = item.mapToItem(contentItem, 0, 0).y;
        contentY = Math.max(0, Math.min(y < 60 ? 0 : y - 6, Math.max(contentY, y + item.height + 6 - height)));
    }

    contentHeight: all.height
    boundsBehavior: Flickable.StopAtBounds
    interactive: contentHeight > height
    clip: interactive

    Column {
        id: all

        width: parent.width

        Heading { text: "Pinned" }

        StartPins {
            width: parent.width
            menu: home.menu
            ids: home.menu.pinned
            across: home.menu.across
        }

        Words {
            visible: !home.menu.pinned.length
            x: 8
            height: 50
            verticalAlignment: Text.AlignVCenter
            color: home.theme.muted
            text: "Right-click an app to pin it here."
        }

        Heading {
            visible: home.menu.recommended.length > 0
            text: "Most used"
        }

        Row {
            Repeater {
                model: home.menu.recommended

                StartSpot {
                    id: often

                    required property string modelData
                    required property int index

                    menu: home.menu
                    app: modelData
                    at: home.menu.pinned.length + index
                    width: all.width / home.menu.across
                    height: 66
                    cut: oftenName.truncated ? oftenName.text : ""

                    StartIcon {
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: 8
                        size: 32
                        menu: home.menu
                        app: often.modelData
                    }

                    Words {
                        id: oftenName

                        x: 4
                        y: 45
                        width: parent.width - 8
                        horizontalAlignment: Text.AlignHCenter
                        elide: Text.ElideRight
                        font.pixelSize: 12
                        text: home.menu.nameOf(often.modelData)
                    }
                }
            }
        }

        Heading {
            visible: home.menu.files.length > 0
            text: "Recent files"
        }

        Grid {
            columns: 2

            Repeater {
                model: home.menu.files

                StartSpot {
                    id: file

                    required property var modelData
                    required property int index

                    menu: home.menu
                    app: "%" + modelData.path
                    at: home.menu.pinned.length + home.menu.recommended.length + index
                    width: all.width / 2
                    height: 46
                    cut: fileName.truncated ? fileName.text : ""

                    ClippingRectangle {
                        visible: photo.status === Image.Ready
                        x: 8
                        anchors.verticalCenter: parent.verticalCenter
                        width: 34
                        height: 34
                        radius: 7
                        color: "transparent"

                        Image {
                            id: photo

                            anchors.fill: parent
                            asynchronous: true
                            autoTransform: true
                            sourceSize: Qt.size(Math.ceil(34 * Screen.devicePixelRatio), Math.ceil(34 * Screen.devicePixelRatio))
                            fillMode: Image.PreserveAspectCrop
                            source: file.modelData.picture
                        }
                    }

                    StartIcon {
                        visible: photo.status !== Image.Ready
                        x: 10
                        anchors.verticalCenter: parent.verticalCenter
                        size: 30
                        menu: home.menu
                        app: file.modelData.picture ? "" : file.app
                    }

                    Words {
                        id: fileName

                        x: 52
                        y: 7
                        width: parent.width - 60
                        elide: Text.ElideMiddle
                        text: file.modelData.path.split("/").pop()
                    }

                    Words {
                        x: 52
                        y: 25
                        width: parent.width - 60
                        elide: Text.ElideRight
                        color: home.menu.quiet
                        font.pixelSize: 11
                        text: [home.menu.noteOf(file.app), home.menu.ago(file.modelData.when)].filter(t => t).join(", ")
                    }
                }
            }
        }

        // ---- What is playing ----

        Item {
            visible: home.menu.playing
            width: parent.width
            height: 66

            StartSpot {
                y: 10
                width: parent.width
                height: 54
                menu: home.menu
                app: "&media"
                at: home.menu.order.length - 1
                color: Qt.alpha(home.theme.text, 0.05)

                ClippingRectangle {
                    x: 8
                    anchors.verticalCenter: parent.verticalCenter
                    width: 38
                    height: 38
                    radius: 8
                    color: Qt.alpha(home.theme.text, 0.08)

                    Words {
                        anchors.centerIn: parent
                        color: home.menu.quiet
                        font.pixelSize: 18
                        text: "\u266a"
                    }

                    Image {
                        anchors.fill: parent
                        asynchronous: true
                        source: home.menu.shell.player?.trackArtUrl ?? ""
                        sourceSize: Qt.size(Math.ceil(38 * Screen.devicePixelRatio), Math.ceil(38 * Screen.devicePixelRatio))
                        fillMode: Image.PreserveAspectCrop
                    }
                }

                Words {
                    x: 58
                    y: 11
                    width: ways.x - x - 10
                    elide: Text.ElideRight
                    font.weight: Font.DemiBold
                    text: home.menu.shell.player?.trackTitle || home.menu.shell.player?.identity || ""
                }

                Words {
                    x: 58
                    y: 29
                    width: ways.x - x - 10
                    elide: Text.ElideRight
                    color: home.menu.quiet
                    font.pixelSize: 11
                    text: home.menu.shell.player?.trackArtist || home.menu.shell.player?.trackAlbum || ""
                }

                MediaButtons {
                    id: ways

                    anchors.right: parent.right
                    anchors.rightMargin: 10
                    anchors.verticalCenter: parent.verticalCenter
                    player: home.menu.shell.player
                    theme: home.theme
                }
            }
        }
    }

    component Words: Text {
        color: home.theme.text
        textFormat: Text.PlainText
        font.family: "Rubik"
        font.pixelSize: 13
    }

    component Heading: Words {
        x: 8
        height: 34
        verticalAlignment: Text.AlignVCenter
        font.weight: Font.DemiBold
    }
}
