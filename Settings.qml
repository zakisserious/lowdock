import QtQuick
import QtQuick.Dialogs
import Quickshell
import Quickshell.Io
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

    property string transferNote: ""

    function transfer(kind: string, url: string): void {
        const path = decodeURIComponent(String(url).replace(/^file:\/\//, ""));
        if (!path)
            return;
        transferProcess.importing = kind === "import";
        transferNote = kind === "export" ? "Exporting\u2026" : "Importing\u2026";
        transferProcess.command = ["python3", `${Quickshell.shellDir}/transfer.py`, kind, path];
        transferProcess.running = true;
    }

    Process {
        id: transferProcess

        property bool importing: false

        stdout: StdioCollector {
            onStreamFinished: if (text.trim()) panel.transferNote = text.trim()
        }
        stderr: StdioCollector {
            onStreamFinished: if (text.trim()) panel.transferNote = text.trim()
        }
        onExited: code => {
            if (code === 0 && transferProcess.importing)
                panel.shell.reloadSettings();
        }
    }

    FileDialog {
        id: filePicker

        property bool saving: true

        title: saving ? "Export Settings" : "Import Settings"
        fileMode: saving ? FileDialog.SaveFile : FileDialog.OpenFile
        nameFilters: ["Lowdock settings (*.json)"]
        defaultSuffix: saving ? "json" : ""
        currentFolder: "file://" + panel.shell.home
        onAccepted: panel.transfer(saving ? "export" : "import", selectedFile.toString())
    }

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

    property string page: "look"
    readonly property color quiet: Qt.tint(theme.muted, Qt.alpha(theme.text, 0.25))
    // Dark or light, whichever shows on the accent colour
    readonly property color onAccent: 0.299 * theme.accent.r + 0.587 * theme.accent.g + 0.114 * theme.accent.b > 0.6 ? "#1b1b22" : "white"
    readonly property var pages: [
        { id: "look", name: "Look", signs: ["preferences-desktop-color-symbolic", "color-management-symbolic", "applications-graphics-symbolic"], view: lookPage },
        { id: "dock", name: "Dock", signs: ["view-restore-symbolic", "window-symbolic", "video-display-symbolic"], view: dockPage },
        { id: "start", name: "Start and search", signs: ["system-search-symbolic", "edit-find-symbolic"], view: startPage },
        { id: "music", name: "Music", signs: ["folder-music-symbolic", "audio-x-generic-symbolic", "applications-multimedia-symbolic"], view: musicPage },
        { id: "tools", name: "Tools", signs: ["applications-utilities-symbolic", "configure-symbolic"], view: toolsPage },
        { id: "more", name: "More", signs: ["view-more-symbolic", "preferences-system-symbolic"], view: morePage }
    ]

    color: "transparent"
    implicitWidth: 580
    implicitHeight: Math.min(500, (screen?.height ?? 1080) - (config.position === "bottom" ? 2 * (dock.margin + dock.pillHeight + 10) : 80))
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
        border.color: Qt.alpha(panel.theme.text, 0.13)

        Column {
            x: 12
            y: 16
            width: 154
            spacing: 2

            Label {
                x: 10
                height: 34
                text: "Dock Settings"
                font.pixelSize: 16
                font.weight: Font.DemiBold
            }

            Repeater {
                model: panel.pages

                Rectangle {
                    id: tab

                    required property var modelData
                    readonly property bool current: panel.page === modelData.id

                    width: parent.width
                    height: 36
                    radius: 10
                    color: Qt.alpha(panel.theme.text, !current && tabMouse.containsMouse ? 0.08 : 0)

                    Rectangle {
                        anchors.fill: parent
                        visible: tab.current
                        radius: parent.radius
                        gradient: Gradient {
                            orientation: Gradient.Horizontal

                            GradientStop { position: 0; color: Qt.alpha(panel.theme.accent, 0.3) }
                            GradientStop { position: 1; color: Qt.alpha(panel.theme.accent2, 0.14) }
                        }
                    }

                    Sign {
                        x: 10
                        anchors.verticalCenter: parent.verticalCenter
                        names: tab.modelData.signs
                        ink: panel.theme.text
                    }

                    Label {
                        x: 36
                        anchors.verticalCenter: parent.verticalCenter
                        font.weight: tab.current ? Font.DemiBold : Font.Normal
                        text: tab.modelData.name
                    }

                    MouseArea {
                        id: tabMouse

                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: panel.page = tab.modelData.id
                    }
                }
            }
        }

        Label {
            x: 22
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 16
            color: panel.quiet
            text: `lowdock ${panel.shell.version}`
            font.pixelSize: 11
        }

        Flickable {
            id: view

            x: 178
            y: 14
            width: parent.width - x - 14
            height: parent.height - 28
            contentHeight: body.height
            boundsBehavior: Flickable.StopAtBounds
            interactive: contentHeight > height
            clip: interactive

            Loader {
                id: body

                width: parent.width
                sourceComponent: panel.pages.find(p => p.id === panel.page).view
                onLoaded: view.contentY = 0
            }
        }

        // There is more below
        Rectangle {
            visible: view.contentHeight - view.contentY > view.height + 4
            x: view.x
            y: view.y + view.height - height
            width: view.width
            height: 26
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.alpha(panel.theme.raised, 0) }
                GradientStop { position: 1; color: panel.theme.raised }
            }
        }
    }

    // ---- The pages ----

    Component {
        id: lookPage

        Column {
            width: parent?.width ?? 0
            spacing: 12

            Card {
                title: "Colors"

                Flow {
                    width: parent.width
                    spacing: 9

                    Button {
                        width: 108
                        text: "My theme"
                        chosen: !Object.keys(panel.config[panel.theme.own]).length
                        onClicked: panel.shell.set(panel.theme.own, {})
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
                            border.width: panel.config[panel.theme.own].surface === modelData.surface ? 3 : 1
                            border.color: panel.config[panel.theme.own].surface === modelData.surface ? panel.theme.accent : panel.theme.muted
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
                    onMoved: to => panel.config[panel.theme.own] = panel.palette(to, Math.max(0.1, Math.min(0.9, panel.theme.surface.hslLightness)))
                }

                Slide {
                    label: "Brightness"
                    from: 0.04
                    to: 0.94
                    value: panel.theme.surface.hslLightness
                    onMoved: to => panel.config[panel.theme.own] = panel.palette(Math.max(0, panel.theme.surface.hslHue), to)
                }

                Toggle {
                    label: "Day and night"
                    note: !on ? "Other colors when your desktop is light than when it's dark" : panel.theme.day ? "It's day: these are the colors for a light desktop" : "It's night: these are the colors for a dark desktop"
                    on: panel.config.dayNight
                    onToggled: panel.shell.setDayNight(!on)
                }

                Toggle {
                    label: "Follow the music"
                    note: "Takes the colors of the cover while a song plays"
                    on: panel.config.musicColors
                    onToggled: panel.shell.set("musicColors", !on)
                }
            }

            Card {
                title: "Style"

                Choice {
                    label: "Material"
                    options: [["Solid", 0], ["See-through", 1], ["Glass", 2]]
                    now: panel.config.glass ? 2 : panel.theme.alpha < 1 ? 1 : 0
                    onPicked: to => panel.shell.setLook(to)
                }

                Slide {
                    visible: panel.config.glass || panel.theme.alpha < 1
                    label: "Transparency"
                    from: 0.05
                    to: 1
                    value: 1 - panel.alpha
                    shown: Math.round(value * 100) + "%"
                    onMoved: to => panel.config.opacity = Math.round((1 - to) * 100) / 100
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
                    label: "Grow icons under the pointer"
                    on: panel.config.magnify
                    onToggled: panel.shell.set("magnify", !on)
                }

                Slide {
                    visible: panel.config.magnify
                    label: "How much"
                    from: 1.1
                    to: 2.2
                    value: panel.config.magnification
                    shown: value.toFixed(1) + "\u00d7"
                    onMoved: to => panel.config.magnification = Math.round(to * 10) / 10
                }
            }
        }
    }

    Component {
        id: dockPage

        Column {
            width: parent?.width ?? 0
            spacing: 12

            Card {
                title: "Place"

                Choice {
                    label: "Side of the screen"
                    options: [["Left", "left"], ["Bottom", "bottom"], ["Right", "right"]]
                    now: panel.config.position
                    onPicked: to => panel.shell.set("position", to)
                }

                Choice {
                    label: "When windows are open"
                    options: [["Hide", 0], ["Float over", 1], ["Keep room", 2]]
                    now: panel.config.autoHide ? 0 : panel.config.makeRoom ? 2 : 1
                    onPicked: to => {
                        panel.shell.set("autoHide", to === 0);
                        if (to)
                            panel.shell.set("makeRoom", to === 2);
                    }
                }

                Toggle {
                    visible: panel.config.autoHide
                    label: "Show it on an empty desktop"
                    on: panel.config.showOnEmpty
                    onToggled: panel.shell.set("showOnEmpty", !on)
                }
            }

            Card {
                title: "Screens"

                Toggle {
                    label: "On every screen"
                    on: panel.config.everyScreen
                    onToggled: panel.shell.set("everyScreen", !on)
                }

                Toggle {
                    visible: panel.config.everyScreen
                    label: "Each screen shows only its own apps"
                    on: panel.config.ownWindows
                    onToggled: panel.shell.set("ownWindows", !on)
                }
            }

            Card {
                title: "Apps"

                Toggle {
                    label: "Preview windows"
                    note: "Rest on an app to see what it has open"
                    on: panel.config.previews
                    onToggled: panel.shell.set("previews", !on)
                }

                Toggle {
                    label: "Come up when an app needs you"
                    on: panel.config.attention
                    onToggled: panel.shell.set("attention", !on)
                }
            }
        }
    }

    Component {
        id: startPage

        Column {
            width: parent?.width ?? 0
            spacing: 12

            Card {
                title: "Start menu"

                Toggle {
                    label: "Start button"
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
                    label: "Recent files"
                    note: "On the menu's first page"
                    on: panel.config.startRecent
                    onToggled: panel.shell.set("startRecent", !on)
                }
            }

            Card {
                title: "Search"

                Toggle {
                    label: "Search button"
                    on: panel.config.search
                    onToggled: panel.shell.set("search", !on)
                }

                Toggle {
                    label: "Find files too"
                    on: panel.config.searchFiles
                    onToggled: panel.shell.set("searchFiles", !on)
                }

                Toggle {
                    label: "Just start typing"
                    note: "Typing with the pointer on the dock searches"
                    on: panel.config.typeOver
                    onToggled: panel.shell.set("typeOver", !on)
                }
            }
        }
    }

    Component {
        id: musicPage

        Column {
            width: parent?.width ?? 0
            spacing: 12

            Card {
                title: "Dance"

                Toggle {
                    label: "Dance to the music"
                    cost: 2
                    note: "The dock's edge moves with the sound"
                    on: panel.config.dance
                    onToggled: panel.shell.set("dance", !on)
                }

                Toggle {
                    visible: panel.config.dance
                    label: "Icons too"
                    cost: 1
                    on: panel.config.danceIcons
                    onToggled: panel.shell.set("danceIcons", !on)
                }
            }

            Card {
                title: "Player"

                Toggle {
                    label: "Show what's playing"
                    on: panel.config.media
                    onToggled: panel.shell.set("media", !on)
                }

                Toggle {
                    label: "Lyrics"
                    note: "Asks lrclib.net, which sees the name of the song"
                    on: panel.config.lyrics
                    onToggled: panel.shell.set("lyrics", !on)
                }

                Toggle {
                    visible: panel.config.lyrics
                    label: "Keep lyrics on the dock"
                    cost: 2
                    on: panel.config.lyricsDrop
                    onToggled: panel.shell.set("lyricsDrop", !on)
                }

                Choice {
                    visible: panel.config.lyrics && panel.config.lyricsDrop
                    label: "Where they show"
                    options: [["Left end", "left"], ["Right end", "right"], ["Both ends", "both"], ["Above", "above"]]
                    now: panel.config.lyricsSide
                    onPicked: to => panel.shell.set("lyricsSide", to)
                }

                Toggle {
                    label: "Mark apps that make sound"
                    on: panel.config.sounds
                    onToggled: panel.shell.set("sounds", !on)
                }

                Toggle {
                    label: "Sound bars in previews"
                    on: panel.config.visualizer
                    onToggled: panel.shell.set("visualizer", !on)
                }
            }

            Card {
                title: "Pop-ups"

                Toggle {
                    label: "Songs, calls and downloads"
                    note: "A drop comes out of the dock for a moment"
                    on: panel.config.live
                    onToggled: panel.shell.set("live", !on)
                }

                Toggle {
                    visible: panel.config.live
                    label: "Volume too"
                    on: panel.config.liveVolume
                    onToggled: panel.shell.set("liveVolume", !on)
                }
            }
        }
    }

    Component {
        id: toolsPage

        Column {
            width: parent?.width ?? 0
            spacing: 12

            Card {
                title: "On the dock"

                Toggle {
                    label: "File shelf"
                    note: "Drop files on it to have them at hand"
                    on: panel.config.shelf
                    onToggled: panel.shell.set("shelf", !on)
                }

                Toggle {
                    label: "Clipboard"
                    note: "What you copied, until you log out"
                    on: panel.config.clipboard
                    onToggled: panel.shell.set("clipboard", !on)
                }

                Toggle {
                    visible: panel.config.clipboard
                    label: "Pause the clipboard"
                    on: panel.config.clipboardPaused
                    onToggled: panel.shell.set("clipboardPaused", !on)
                }

                Toggle {
                    label: "System stats"
                    note: "Processor, memory and network"
                    on: panel.config.stats
                    onToggled: panel.shell.set("stats", !on)
                }

                Toggle {
                    label: "Weather"
                    note: "Asks Open-Meteo, which sees the town"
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
                    visible: panel.config.weather
                    label: "In Fahrenheit"
                    on: panel.config.weatherFahrenheit
                    onToggled: panel.shell.set("weatherFahrenheit", !on)
                }
            }

            Card {
                title: "Also there"

                Toggle {
                    label: "Trash"
                    on: panel.config.trash
                    onToggled: panel.shell.set("trash", !on)
                }

                Toggle {
                    label: "USB drives"
                    note: "While they are plugged in"
                    on: panel.config.drives
                    onToggled: panel.shell.set("drives", !on)
                }

                Toggle {
                    label: "Clock and system tray"
                    note: "In the corner"
                    on: panel.config.clock
                    onToggled: panel.shell.set("clock", !on)
                }
            }
        }
    }

    Component {
        id: morePage

        Column {
            width: parent?.width ?? 0
            spacing: 12

            Card {
                title: "Fun"

                Toggle {
                    label: "Icons spring when clicked"
                    note: "And move aside for one that is dragged"
                    on: panel.config.lively
                    onToggled: panel.shell.set("lively", !on)
                }

                Toggle {
                    label: "A little pet"
                    cost: 1
                    note: "Walks, naps and dances on the dock's upper edge"
                    on: panel.config.pet
                    onToggled: panel.shell.set("pet", !on)
                }

                Choice {
                    visible: panel.config.pet
                    label: "Which one"
                    options: [["Cat", "cat"], ["Dog", "dog"], ["Bunny", "bunny"], ["Penguin", "penguin"], ["Duck", "duck"], ["Slime", "slime"]]
                    now: panel.config.petKind
                    onPicked: to => panel.shell.set("petKind", to)
                }

                Choice {
                    visible: panel.config.pet
                    label: "Drawn"
                    options: [["Smooth", false], ["Pixels", true]]
                    now: panel.config.petPixels
                    onPicked: to => panel.shell.set("petPixels", to)
                }

                Toggle {
                    label: "Weather on the dock"
                    cost: 1
                    note: "Rain, snow or sunlight, from the weather in Tools"
                    on: panel.config.weatherGlass
                    onToggled: panel.shell.set("weatherGlass", !on)
                }
            }

            Card {
                id: computer

                title: "This computer"

                Item {
                    readonly property var updater: panel.shell.updater

                    width: parent.width
                    height: 34

                    Label {
                        text: `lowdock ${panel.shell.version}`
                    }

                    Label {
                        y: 17
                        color: panel.quiet
                        font.pixelSize: 11
                        text: parent.updater.says || "Is there a newer version?"
                    }

                    Button {
                        anchors.right: parent.right
                        text: parent.updater.working ? "Updating\u2026" : parent.updater.newer ? `Update to ${parent.updater.newest}` : "Check for updates"
                        chosen: parent.updater.newer
                        onClicked: {
                            if (parent.updater.newer && !parent.updater.working)
                                parent.updater.go();
                            else if (!parent.updater.newer)
                                parent.updater.check();
                        }
                    }
                }

                // What the dock uses now. Only looked at while this can be seen.
                Item {
                    id: usage

                    property real last: 0
                    property real at: 0
                    property string now: "\u2026"

                    function look(): void {
                        stat.reload();
                        memory.reload();
                        const s = stat.text(), t = Date.now();
                        const f = s.slice(s.lastIndexOf(")") + 2).split(" ");
                        const spent = (Number(f[11]) + Number(f[12])) * 10; // ms, as Linux counts in hundredths of a second
                        const mb = Math.round(Number(memory.text().match(/RssAnon:\s+(\d+)/)?.[1] ?? 0) / 1024);
                        if (at > 0)
                            now = `${((spent - last) / (t - at) * 100).toFixed(1)}% of one core, ${mb} MB`;
                        last = spent;
                        at = t;
                    }

                    width: parent.width
                    height: 56

                    Label { text: "The dock uses now" }

                    Label {
                        anchors.right: parent.right
                        color: panel.theme.muted
                        text: usage.now
                    }

                    Label {
                        y: 22
                        width: parent.width
                        wrapMode: Text.WordWrap
                        color: panel.quiet
                        font.pixelSize: 11
                        text: "What is marked \u201cUses more\u201d keeps the processor busy while it moves. All the rest costs next to nothing."
                    }

                    FileView { id: stat; path: "/proc/self/stat"; blockLoading: true }
                    FileView { id: memory; path: "/proc/self/status"; blockLoading: true }

                    Timer {
                        interval: 2000
                        repeat: true
                        running: computer.visible
                        triggeredOnStart: true
                        onTriggered: usage.look()
                        onRunningChanged: usage.at = 0
                    }
                }

                Choice {
                    label: "Effects"
                    options: [["Auto", "auto"], ["Full", "full"], ["Light", "light"]]
                    now: panel.config.effects
                    onPicked: to => panel.shell.set("effects", to)
                }

                Item {
                    visible: panel.terminals.length > 0
                    width: parent.width
                    height: 28

                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Terminal"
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

                Toggle {
                    label: "Tell me about new versions"
                    on: panel.config.updates
                    onToggled: panel.shell.set("updates", !on)
                }
            }

            Card {
                title: "Settings file"

                Row {
                    spacing: 8

                    Button {
                        text: "Export\u2026"
                        onClicked: {
                            filePicker.saving = true;
                            filePicker.open();
                        }
                    }

                    Button {
                        text: "Import\u2026"
                        onClicked: {
                            filePicker.saving = false;
                            filePicker.open();
                        }
                    }
                }

                Label {
                    visible: panel.transferNote !== ""
                    width: parent.width
                    wrapMode: Text.Wrap
                    color: panel.quiet
                    font.pixelSize: 11
                    text: panel.transferNote
                }

                Label {
                    width: parent.width
                    wrapMode: Text.Wrap
                    color: panel.quiet
                    font.pixelSize: 11
                    text: "Apps, folders, terminal and your weather town stay on this computer."
                }
            }

            Card {
                visible: panel.keptOff.length > 0
                title: "Kept off the dock"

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
            }

            Label {
                x: 4
                width: parent.width - 8
                color: panel.quiet
                font.pixelSize: 12
                wrapMode: Text.Wrap
                text: "Right-click an app on the dock to keep it, remove it or open it at login. Drag icons to put them in order."
            }
        }
    }

    // ---- Pieces ----

    component Label: Text {
        color: panel.theme.text
        textFormat: Text.PlainText
        font.family: "Rubik"
        font.pixelSize: 13
    }

    // A few settings that belong together
    component Card: Rectangle {
        id: card

        property string title
        default property alias items: list.data

        width: parent?.width ?? 0
        height: list.height + 24
        radius: 14
        color: Qt.alpha(panel.theme.text, 0.045)

        Column {
            id: list

            x: 14
            y: 12
            width: parent.width - 28
            spacing: 10

            Label {
                color: panel.quiet
                font.pixelSize: 12
                font.weight: Font.DemiBold
                text: card.title
            }
        }
    }

    // One of a few
    component Choice: Item {
        id: choices

        property string label
        property var options: [] // [name, value]
        property var now

        signal picked(to: var)

        width: parent.width
        height: 54

        Label { text: choices.label }

        Row {
            y: 24
            width: parent.width
            spacing: 6

            Repeater {
                model: choices.options

                Button {
                    required property var modelData

                    width: (choices.width - 6 * (choices.options.length - 1)) / choices.options.length
                    text: modelData[0]
                    chosen: choices.now === modelData[1]
                    onClicked: choices.picked(modelData[1])
                }
            }
        }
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
            color: button.chosen ? panel.onAccent : panel.theme.text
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
        property string note
        property int cost // what it uses while it moves: 1 a little more, 2 more
        property bool on

        signal toggled

        width: parent.width
        height: note ? 36 : 24

        Label {
            id: named

            y: toggle.note ? 0 : 4
            text: toggle.label
        }

        SettingCost {
            anchors.left: named.right
            anchors.leftMargin: 8
            anchors.verticalCenter: named.verticalCenter
            level: toggle.cost
            ink: panel.theme.text
        }

        Label {
            visible: toggle.note !== ""
            y: 19
            width: parent.width - 54
            elide: Text.ElideRight
            color: panel.quiet
            font.pixelSize: 11
            text: toggle.note
        }

        Rectangle {
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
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
                color: toggle.on ? panel.onAccent : panel.theme.text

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
