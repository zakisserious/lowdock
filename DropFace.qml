import QtQuick
import Quickshell.Widgets

// What is on the drop that comes out of the dock. It says how big it would like to be.
Item {
    id: face

    required property var live
    required property var theme
    required property var shell
    property string kind: "" // the one shown, also while it goes
    property var notice: null
    property bool bars: false
    property var node: null

    readonly property bool held: card.pressed

    signal pressed
    signal pulled(at: point, from: point)
    signal dropped

    readonly property var sizes: ({
            song: Qt.size(Math.min(300, 70 + Math.max(title.implicitWidth, artist.implicitWidth)), 54),
            volume: Qt.size(212, 40),
            note: Qt.size(Math.min(320, 62 + Math.max(noteTitle.implicitWidth, noteText.implicitWidth)), 50),
            call: Qt.size(callRow.implicitWidth + 26, 40),
            lyrics: Qt.size(Math.max(180, words.wide + 44), (words.rows > 1 ? 58 : 40) + words.below),
            player: Qt.size(338, card.height + 4)
        })
    readonly property size wanted: sizes[kind] ?? Qt.size(120, 40)

    component Words: Text {
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: face.theme.text
        font.family: "Rubik"
        font.pixelSize: 13
        font.weight: Font.DemiBold
    }

    component Face: Item {
        property string of

        anchors.fill: parent
        visible: opacity > 0
        opacity: face.kind === of ? 1 : 0

        Behavior on opacity { NumberAnimation { duration: 150 } }
    }

    // Behind the buttons
    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        onClicked: face.pressed()
    }

    Face {
        of: "song"

        ClippingRectangle {
            x: 8
            anchors.verticalCenter: parent.verticalCenter
            width: 38
            height: 38
            radius: 11
            color: face.theme.raised

            Text {
                anchors.centerIn: parent
                text: "\u266a"
                color: face.theme.muted
                font.pixelSize: 18
            }

            Image {
                anchors.fill: parent
                asynchronous: true
                source: face.shell.player?.trackArtUrl ?? ""
                sourceSize: Qt.size(76, 76)
                fillMode: Image.PreserveAspectCrop
            }
        }

        Column {
            x: 55
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - 69
            spacing: 1

            Words {
                id: title

                width: parent.width
                text: face.shell.player?.trackTitle ?? ""
            }

            Words {
                id: artist

                width: parent.width
                visible: text !== ""
                text: face.shell.player?.trackArtist ?? ""
                color: Qt.tint(face.theme.muted, Qt.alpha(face.theme.text, 0.35))
                font.pixelSize: 12
                font.weight: Font.Normal
            }
        }
    }

    Face {
        of: "volume"

        Sign {
            x: 14
            anchors.verticalCenter: parent.verticalCenter
            visible: !volumeOf.visible
            names: face.notice?.muted || !face.notice?.value ? ["audio-volume-muted-symbolic"] : face.notice.value < 0.5 ? ["audio-volume-low-symbolic"] : ["audio-volume-high-symbolic"]
            ink: face.theme.text
        }

        // Whose it is, if only of one app
        Image {
            id: volumeOf

            visible: !!face.notice?.app
            x: 10
            anchors.verticalCenter: parent.verticalCenter
            width: 24
            height: 24
            sourceSize: Qt.size(48, 48)
            opacity: face.notice?.muted ? 0.4 : 1
            source: face.notice?.app ? face.shell.iconOf(face.notice.app) : ""
        }

        Rectangle {
            x: 42
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - 94
            height: 6
            radius: 3
            color: Qt.alpha(face.theme.text, 0.2)

            Rectangle {
                width: Math.max(height, parent.width * (face.notice?.value ?? 0))
                height: parent.height
                radius: 3
                opacity: face.notice?.muted ? 0.4 : 1
                gradient: Gradient {
                    orientation: Gradient.Horizontal

                    GradientStop { position: 0; color: face.theme.accent2 }
                    GradientStop { position: 1; color: face.theme.accent }
                }

                Behavior on width { NumberAnimation { duration: 110; easing.type: Easing.OutCubic } }
            }
        }

        Words {
            anchors.right: parent.right
            anchors.rightMargin: 14
            anchors.verticalCenter: parent.verticalCenter
            text: Math.round((face.notice?.value ?? 0) * 100)
        }
    }

    Face {
        of: "note"

        Sign {
            x: 15
            anchors.verticalCenter: parent.verticalCenter
            width: 22
            height: 22
            names: face.notice?.signs ?? []
            ink: face.theme.text
        }

        Column {
            x: 48
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - 62

            Words {
                id: noteTitle

                width: parent.width
                text: face.notice?.title ?? ""
            }

            Words {
                id: noteText

                width: parent.width
                visible: text !== ""
                text: face.notice?.text ?? ""
                color: Qt.tint(face.theme.muted, Qt.alpha(face.theme.text, 0.35))
                font.pixelSize: 12
                font.weight: Font.Normal
            }
        }
    }

    Face {
        of: "call"

        Row {
            id: callRow

            anchors.centerIn: parent
            spacing: 9

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: 8
                height: 8
                radius: 4
                color: face.live.silent ? face.theme.muted : "#3ddc84"

                SequentialAnimation on opacity {
                    running: face.kind === "call" && face.visible && !face.live.silent
                    loops: Animation.Infinite
                    alwaysRunToEnd: true

                    NumberAnimation { to: 0.35; duration: 800; easing.type: Easing.InOutSine }
                    NumberAnimation { to: 1; duration: 800; easing.type: Easing.InOutSine }
                }
            }

            Words {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, 120)
                text: face.live.caller
            }

            Words {
                anchors.verticalCenter: parent.verticalCenter
                text: face.shell.timeOf(face.live.seconds)
                font.weight: Font.Normal
                font.features: ({ "tnum": 1 })
            }

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: 28
                height: 28
                radius: 14
                color: face.live.silent ? face.theme.badge : Qt.alpha(face.theme.text, micMouse.containsMouse ? 0.22 : 0.12)

                Sign {
                    anchors.centerIn: parent
                    names: face.live.silent ? ["microphone-sensitivity-muted-symbolic", "audio-input-microphone-muted-symbolic"] : ["audio-input-microphone-symbolic", "microphone-sensitivity-high-symbolic"]
                    ink: face.live.silent ? face.theme.onBadge : face.theme.text
                }

                MouseArea {
                    id: micMouse

                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: face.live.toggleMicrophone()
                }
            }
        }
    }

    Face {
        of: "lyrics"

        LyricLine {
            id: words

            anchors.centerIn: parent
            width: 340
            height: parent.height - 4
            more: true
            lyrics: face.shell.lyrics
            theme: face.theme
            on: face.kind === "lyrics" && face.live.kind === "lyrics"
        }
    }

    MediaCard {
        id: card

        anchors.centerIn: parent
        player: face.shell.player
        theme: face.theme
        current: face.kind === "player"
        showBars: face.bars
        node: face.node
        lyrics: face.shell.lyrics
        movable: true
        onPulled: (at, from) => face.pulled(at, from)
        onDropped: face.dropped()
        onRaised: face.shell.raisePlayer()
    }
}
