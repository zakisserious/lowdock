import QtQuick
import Quickshell
import Quickshell.Wayland

// The Dock Settings popup. Changes show on the dock as they are made.
PanelWindow {
    id: panel

    required property var shell
    required property var config
    required property var theme
    required property var dock // the dock's window, which stays usable while this is open

    // One entry per command, the plainest: foot also installs "foot --server". Flatpaks can't be started by command name
    readonly property var terminals: DesktopEntries.applications.values.filter(e => e.categories.includes("TerminalEmulator") && !e.noDisplay).sort((a, b) => a.command.length - b.command.length).map(e => ({
                name: e.name,
                command: e.command[0].split("/").pop()
            })).filter((t, i, all) => t.command !== "flatpak" && all.findIndex(o => o.command === t.command) === i).sort((a, b) => a.name.localeCompare(b.name))
    readonly property real alpha: config.glass ? config.opacity ?? 0.3 : theme.alpha
    // Apps kept off the dock. Quickshell's own windows aren't worth listing
    readonly property var keptOff: config.ignored.filter(id => id !== "org.quickshell")

    signal dismissed

    function setTerminal(step: int): void {
        const n = terminals.length;
        if (n)
            shell.set("terminal", terminals[((terminals.findIndex(t => t.command === config.terminal) + step) % n + n) % n].command);
    }

    // A whole set of colours from one hue and how light the dock should be
    function palette(hue: real, light: real): var {
        const dark = light < 0.55;
        const c = (s, l) => String(Qt.hsla(hue, s, Math.max(0, Math.min(1, l)), 1));
        return {
            surface: c(0.45, light),
            raised: c(0.38, light + (dark ? 0.08 : 0.06)),
            text: c(0.4, dark ? 0.93 : 0.12),
            muted: c(0.22, dark ? light + 0.45 : light - 0.4),
            line: c(0.3, dark ? light + 0.18 : light - 0.16),
            accent: c(0.9, dark ? 0.76 : 0.38),
            accent2: String(Qt.hsla((hue + 0.89) % 1, 0.9, dark ? 0.72 : 0.42, 1))
        };
    }

    color: "transparent"
    implicitWidth: 440
    implicitHeight: Math.min(content.implicitHeight + 40, (screen?.height ?? 1080) - (config.position === "bottom" ? 2 * (dock.margin + dock.pillHeight + 10) : 80))
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.namespace: "quickshell-dock-settings"
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

    // Clicking anywhere else closes it
    Grab {
        active: panel.visible
        onCleared: panel.dismissed()
    }

    Shortcut {
        sequence: "Escape"
        onActivated: panel.dismissed()
    }

    Rectangle {
        anchors.fill: parent
        radius: 20
        color: Qt.alpha(panel.theme.raised, 0.98)
        border.width: 1
        border.color: Qt.alpha(panel.theme.line, 0.8)

        Flickable {
            anchors.fill: parent
            anchors.margins: 20
            contentHeight: content.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            interactive: contentHeight > height
            clip: interactive

            Column {
                id: content

                width: parent.width
                spacing: 12

                Item {
                    width: parent.width
                    height: 28

                    Label {
                        id: title

                        anchors.verticalCenter: parent.verticalCenter
                        text: "Dock Settings"
                        font.pixelSize: 17
                        font.weight: Font.DemiBold
                    }

                    Label {
                        anchors.left: title.right
                        anchors.leftMargin: 10
                        anchors.baseline: title.baseline
                        color: panel.theme.muted
                        text: `lowdock ${panel.shell.version}`
                        font.pixelSize: 12
                    }

                    Button {
                        anchors.right: parent.right
                        width: 28
                        text: "\u2715"
                        onClicked: panel.dismissed()
                    }
                }

                Slide {
                    label: "Icon size"
                    from: 28
                    to: 96
                    value: panel.config.iconSize
                    shown: Math.round(value)
                    onMoved: to => panel.config.iconSize = Math.round(to)
                }

                Toggle {
                    label: "Magnify icons under the pointer"
                    on: panel.config.magnify
                    onToggled: panel.shell.set("magnify", !on)
                }

                Slide {
                    enabled: panel.config.magnify
                    label: "Magnification"
                    from: 1.1
                    to: 2.2
                    value: panel.config.magnification
                    shown: value.toFixed(1) + "\u00d7"
                    onMoved: to => panel.config.magnification = Math.round(to * 10) / 10
                }

                Toggle {
                    label: "Let icons spring when clicked or dragged"
                    on: panel.config.lively
                    onToggled: panel.shell.set("lively", !on)
                }

                Toggle {
                    label: "Hide the dock when it isn't in use"
                    on: panel.config.autoHide
                    onToggled: panel.shell.set("autoHide", !on)
                }

                Toggle {
                    enabled: !panel.config.autoHide
                    label: "Keep windows off it"
                    on: panel.config.makeRoom
                    onToggled: panel.shell.set("makeRoom", !on)
                }

                Toggle {
                    enabled: panel.config.autoHide
                    label: "Keep it out until a window is in its way"
                    on: panel.config.showOnEmpty
                    onToggled: panel.shell.set("showOnEmpty", !on)
                }

                Row {
                    width: parent.width
                    spacing: 8

                    Repeater {
                        model: [["Left", "left"], ["Bottom", "bottom"], ["Right", "right"]]

                        Button {
                            required property var modelData

                            width: (content.width - 16) / 3
                            text: modelData[0]
                            chosen: panel.config.position === modelData[1]
                            onClicked: panel.shell.set("position", modelData[1])
                        }
                    }
                }

                Toggle {
                    label: "Show it on every screen"
                    on: panel.config.everyScreen
                    onToggled: panel.shell.set("everyScreen", !on)
                }

                Toggle {
                    enabled: panel.config.everyScreen
                    label: "Only show apps on the screen they are on"
                    on: panel.config.ownWindows
                    onToggled: panel.shell.set("ownWindows", !on)
                }

                Toggle {
                    label: "Preview windows when resting on an app"
                    on: panel.config.previews
                    onToggled: panel.shell.set("previews", !on)
                }

                Toggle {
                    label: "Show a Start button"
                    on: panel.config.start
                    onToggled: panel.shell.set("start", !on)
                }

                Row {
                    visible: panel.config.start
                    spacing: 8

                    Repeater {
                        model: ["dock", "orb", "dots", "tiles", "petals"]

                        Rectangle {
                            id: choice

                            required property string modelData

                            width: 44
                            height: 44
                            radius: 12
                            color: Qt.alpha(panel.theme.text, choiceMouse.containsMouse ? 0.12 : 0.05)
                            border.width: panel.config.startIcon === modelData ? 2 : 0
                            border.color: panel.theme.accent

                            Mark {
                                anchors.centerIn: parent
                                width: 32
                                height: 32
                                theme: panel.theme
                                shape: choice.modelData
                                lit: choiceMouse.containsMouse
                            }

                            MouseArea {
                                id: choiceMouse

                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: panel.shell.set("startIcon", choice.modelData)
                            }
                        }
                    }
                }

                Toggle {
                    label: "Show recent files on the Start menu"
                    on: panel.config.startRecent
                    onToggled: panel.shell.set("startRecent", !on)
                }

                Toggle {
                    label: "Show the search button"
                    on: panel.config.search
                    onToggled: panel.shell.set("search", !on)
                }

                Toggle {
                    label: "Find files when I search"
                    on: panel.config.searchFiles
                    onToggled: panel.shell.set("searchFiles", !on)
                }

                Toggle {
                    label: "Show what's playing"
                    on: panel.config.media
                    onToggled: panel.shell.set("media", !on)
                }

                Toggle {
                    label: "Move bars with the sound in previews"
                    on: panel.config.visualizer
                    onToggled: panel.shell.set("visualizer", !on)
                }

                Toggle {
                    label: "Move the dock's edge with the music"
                    on: panel.config.dance
                    onToggled: panel.shell.set("dance", !on)
                }

                Toggle {
                    enabled: panel.config.dance
                    label: "Move the icons with it"
                    on: panel.config.danceIcons
                    onToggled: panel.shell.set("danceIcons", !on)
                }

                Toggle {
                    label: "Tell about songs, calls and downloads"
                    on: panel.config.live
                    onToggled: panel.shell.set("live", !on)
                }

                Toggle {
                    enabled: panel.config.live
                    label: "And about the volume"
                    on: panel.config.liveVolume
                    onToggled: panel.shell.set("liveVolume", !on)
                }

                Toggle {
                    label: "Show lyrics (sends song names to lrclib.net)"
                    on: panel.config.lyrics
                    onToggled: panel.shell.set("lyrics", !on)
                }

                Toggle {
                    enabled: panel.config.lyrics
                    label: "And keep them on the dock while a song plays"
                    on: panel.config.lyricsDrop
                    onToggled: panel.shell.set("lyricsDrop", !on)
                }

                Toggle {
                    label: "Take colors from the music"
                    on: panel.config.musicColors
                    onToggled: panel.shell.set("musicColors", !on)
                }

                Toggle {
                    label: "Show USB drives"
                    on: panel.config.drives
                    onToggled: panel.shell.set("drives", !on)
                }

                Toggle {
                    label: "Mark apps that are playing sound"
                    on: panel.config.sounds
                    onToggled: panel.shell.set("sounds", !on)
                }

                Toggle {
                    label: "Search when typing over the dock"
                    on: panel.config.typeOver
                    onToggled: panel.shell.set("typeOver", !on)
                }

                Toggle {
                    label: "Show a shelf to drop files on"
                    on: panel.config.shelf
                    onToggled: panel.shell.set("shelf", !on)
                }

                Toggle {
                    label: "Remember what I copy, until I log out"
                    on: panel.config.clipboard
                    onToggled: panel.shell.set("clipboard", !on)
                }

                Toggle {
                    enabled: panel.config.clipboard
                    label: "Pause that"
                    on: panel.config.clipboardPaused
                    onToggled: panel.shell.set("clipboardPaused", !on)
                }

                Toggle {
                    label: "Show how busy the computer is"
                    on: panel.config.stats
                    onToggled: panel.shell.set("stats", !on)
                }

                Toggle {
                    label: "Show the weather, from Open-Meteo"
                    on: panel.config.weather
                    onToggled: panel.shell.set("weather", !on)
                }

                Loader {
                    active: panel.config.weather
                    visible: active
                    width: parent.width

                    sourceComponent: PlacePicker {
                        shell: panel.shell
                        config: panel.config
                        theme: panel.theme
                    }
                }

                Toggle {
                    enabled: panel.config.weather
                    label: "In Fahrenheit"
                    on: panel.config.weatherFahrenheit
                    onToggled: panel.shell.set("weatherFahrenheit", !on)
                }

                Toggle {
                    label: "Show the clock and system tray"
                    on: panel.config.clock
                    onToggled: panel.shell.set("clock", !on)
                }

                Toggle {
                    label: "Come up when an app wants attention"
                    on: panel.config.attention
                    onToggled: panel.shell.set("attention", !on)
                }

                Toggle {
                    label: "Say when there is a newer version"
                    on: panel.config.updates
                    onToggled: panel.shell.set("updates", !on)
                }

                Toggle {
                    label: "Show the Trash"
                    on: panel.config.trash
                    onToggled: panel.shell.set("trash", !on)
                }

                Line {}

                Row {
                    width: parent.width
                    spacing: 8

                    Repeater {
                        model: ["Solid", "See-Through", "Liquid Glass"]

                        Button {
                            required property string modelData
                            required property int index

                            width: (content.width - 16) / 3
                            text: modelData
                            chosen: index === (panel.config.glass ? 2 : panel.theme.alpha < 1 ? 1 : 0)
                            onClicked: panel.shell.setLook(index)
                        }
                    }
                }

                Row {
                    width: parent.width
                    spacing: 8

                    Repeater {
                        model: [["Effects: auto", "auto"], ["Full", "full"], ["Light", "light"]]

                        Button {
                            required property var modelData

                            width: (content.width - 16) / 3
                            text: modelData[0]
                            chosen: panel.config.effects === modelData[1]
                            onClicked: panel.shell.set("effects", modelData[1])
                        }
                    }
                }

                Slide {
                    enabled: panel.config.glass || panel.theme.alpha < 1
                    label: "Transparency"
                    from: 0.05
                    to: 1
                    value: 1 - panel.alpha
                    shown: Math.round(value * 100) + "%"
                    onMoved: to => panel.config.opacity = Math.round((1 - to) * 100) / 100
                }

                Flow {
                    width: parent.width
                    spacing: 9

                    Button {
                        width: 108
                        text: "My theme"
                        chosen: !Object.keys(panel.config.colors).length
                        onClicked: panel.shell.set("colors", {})
                    }

                    Repeater {
                        model: panel.theme.presets

                        Rectangle {
                            id: swatch

                            required property var modelData

                            width: 28
                            height: 28
                            radius: 14
                            gradient: Gradient {
                                orientation: Gradient.Horizontal

                                GradientStop { position: 0.25; color: swatch.modelData.swatch ?? swatch.modelData.accent }
                                GradientStop { position: 0.95; color: swatch.modelData.swatch ?? swatch.modelData.accent2 }
                            }
                            border.width: panel.config.colors.surface === modelData.surface ? 3 : 1
                            border.color: panel.config.colors.surface === modelData.surface ? panel.theme.accent : panel.theme.muted
                            scale: swatchMouse.containsMouse ? 1.12 : 1

                            MouseArea {
                                id: swatchMouse

                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: panel.shell.usePreset(swatch.modelData)
                            }
                        }
                    }
                }

                Slide {
                    label: "Color"
                    from: 0
                    to: 0.999
                    value: Math.max(0, panel.theme.surface.hslHue)
                    rainbow: true
                    onMoved: to => panel.config.colors = panel.palette(to, Math.max(0.1, Math.min(0.9, panel.theme.surface.hslLightness)))
                }

                Slide {
                    label: "Brightness"
                    from: 0.04
                    to: 0.94
                    value: panel.theme.surface.hslLightness
                    onMoved: to => panel.config.colors = panel.palette(Math.max(0, panel.theme.surface.hslHue), to)
                }

                Line {}

                Item {
                    visible: panel.terminals.length > 0
                    width: parent.width
                    height: 28

                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Terminal for command-line apps"
                    }

                    Row {
                        anchors.right: parent.right
                        spacing: 4

                        Button {
                            width: 28
                            text: "\u2039"
                            onClicked: panel.setTerminal(-1)
                        }

                        Label {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 92
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideRight
                            text: panel.terminals.find(t => t.command === panel.config.terminal)?.name ?? panel.config.terminal
                        }

                        Button {
                            width: 28
                            text: "\u203a"
                            onClicked: panel.setTerminal(1)
                        }
                    }
                }

                Label {
                    visible: panel.keptOff.length > 0
                    text: "Kept off the dock (click to allow)"
                }

                Flow {
                    visible: panel.keptOff.length > 0
                    width: parent.width
                    spacing: 8

                    Repeater {
                        model: panel.keptOff

                        Button {
                            required property string modelData

                            width: implicitWidth
                            text: `${panel.shell.nameOf(modelData)}  \u2715`
                            onClicked: panel.shell.set("ignored", panel.config.ignored.filter(id => id !== modelData))
                        }
                    }
                }

                Label {
                    width: parent.width
                    color: panel.theme.muted
                    font.pixelSize: 12
                    wrapMode: Text.Wrap
                    text: "Right-click an app to keep it, remove it or open it at login. Drag icons to reorder them."
                }
            }
        }
    }

    component Label: Text {
        color: panel.theme.text
        textFormat: Text.PlainText
        font.family: "Rubik"
        font.pixelSize: 13
    }

    component Line: Rectangle {
        width: parent.width
        height: 1
        color: panel.theme.line
    }

    component Button: Rectangle {
        id: button

        property alias text: buttonText.text
        property bool chosen: false

        signal clicked

        implicitWidth: buttonText.implicitWidth + 24
        height: 28
        radius: 9
        color: chosen ? panel.theme.accent : Qt.alpha(panel.theme.text, buttonMouse.containsMouse ? 0.18 : 0.09)

        Label {
            id: buttonText

            anchors.centerIn: parent
            color: button.chosen ? panel.theme.surface : panel.theme.text
        }

        MouseArea {
            id: buttonMouse

            anchors.fill: parent
            hoverEnabled: true
            onClicked: button.clicked()
        }
    }

    component Toggle: Item {
        id: toggle

        property string label
        property bool on

        signal toggled

        width: parent.width
        height: 24
        opacity: enabled ? 1 : 0.4

        Label {
            anchors.verticalCenter: parent.verticalCenter
            text: toggle.label
        }

        Rectangle {
            anchors.right: parent.right
            width: 42
            height: 24
            radius: 12
            color: toggle.on ? panel.theme.accent : Qt.alpha(panel.theme.text, 0.2)

            Rectangle {
                x: toggle.on ? parent.width - width - 3 : 3
                y: 3
                width: 18
                height: 18
                radius: 9
                color: toggle.on ? panel.theme.surface : panel.theme.text

                Behavior on x { NumberAnimation { duration: 130; easing.type: Easing.OutCubic } }
            }
        }

        MouseArea {
            anchors.fill: parent
            onClicked: toggle.toggled()
        }
    }

    // Moves the setting while dragging, and saves it when let go
    component Slide: Item {
        id: slide

        property string label
        property string shown
        property real from
        property real to
        property real value
        property bool rainbow: false
        readonly property real at: Math.max(0, Math.min(1, (value - from) / (to - from)))

        signal moved(to: real)

        width: parent.width
        height: 24
        opacity: enabled ? 1 : 0.35

        Label {
            anchors.verticalCenter: parent.verticalCenter
            text: slide.label
        }

        Label {
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            color: panel.theme.muted
            text: slide.shown
        }

        Item {
            id: track

            x: 116
            width: parent.width - x - 46
            height: parent.height

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                height: slide.rainbow ? 10 : 4
                radius: height / 2
                color: Qt.alpha(panel.theme.text, 0.2)
                gradient: slide.rainbow ? hues : null

                Gradient {
                    id: hues

                    orientation: Gradient.Horizontal
                    GradientStop { position: 0; color: "#ff5c5c" }
                    GradientStop { position: 0.17; color: "#ffff5c" }
                    GradientStop { position: 0.33; color: "#5cff5c" }
                    GradientStop { position: 0.5; color: "#5cffff" }
                    GradientStop { position: 0.67; color: "#5c5cff" }
                    GradientStop { position: 0.83; color: "#ff5cff" }
                    GradientStop { position: 1; color: "#ff5c5c" }
                }

                Rectangle {
                    visible: !slide.rainbow
                    width: parent.width * slide.at
                    height: parent.height
                    radius: 2
                    color: panel.theme.accent
                }
            }

            Rectangle {
                x: slide.at * (track.width - width)
                anchors.verticalCenter: parent.verticalCenter
                width: 18
                height: 18
                radius: 9
                color: "white"
                border.width: 1
                border.color: "#40000000"
            }

            MouseArea {
                anchors.fill: parent
                preventStealing: true

                function move(x: real): void {
                    const at = Math.max(0, Math.min(1, (x - 9) / (width - 18)));
                    slide.moved(slide.from + at * (slide.to - slide.from));
                }

                onPressed: mouse => move(mouse.x)
                onPositionChanged: mouse => move(mouse.x)
                onReleased: panel.shell.save()
            }
        }
    }
}
