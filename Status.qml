import QtQuick
import Quickshell
import Quickshell.Services.Pipewire
import Quickshell.Services.SystemTray
import Quickshell.Services.UPower
import Quickshell.Wayland
import Quickshell.Widgets

// The clock and the system tray, for a desktop without a bar. In the corner, and only out with the dock.
// It looks as it does on Windows, where windows/src/status.rs draws it.
PanelWindow {
    id: bar

    required property var shell
    required property var config
    required property var theme
    required property var dock

    readonly property var sink: Pipewire.defaultAudioSink?.audio ?? null
    readonly property real loud: sink?.muted ? 0 : sink?.volume ?? 0
    readonly property var battery: UPower.displayDevice?.isLaptopBattery ? UPower.displayDevice : null
    readonly property int charge: Math.round((battery?.percentage ?? 0) * 100)
    // Also with something open, which closes by itself a moment after the pointer left
    readonly property bool hovered: hover.hovered || showing !== ""

    readonly property var reserved: shell.reservedOn(screen)
    readonly property real side: 8 + reserved[2] - (dock.reserves && config.position === "right" ? dock.exclusiveZone : 0)
    readonly property real below: 8 + reserved[3] - (dock.reserves && config.position === "bottom" ? dock.exclusiveZone : 0)
    // Above the dock where they would meet, or beside it on the right
    readonly property real dockEnd: dock.rowLeft + dock.rowWidth + dock.pad + dock.overflow * 1.4 + 24
    readonly property bool meets: config.position === "bottom" && dockEnd > dock.width - panel.width
    readonly property bool beside: config.position === "right" && dockEnd > dock.height - panel.height
    readonly property real inset: side + (beside ? dock.pillHeight + 12 : 0)
    readonly property real foot: below + (meets ? dock.pillHeight + 8 : 0)

    screen: dock.screen
    color: "transparent"
    // Down to the edge of the screen, to slide in from there, and with room for the glass and for names
    // Always as large as it can be: if it grew under a pointer that rests, that would be on something else
    implicitWidth: Math.max(panel.width, 320) + inset + 24
    implicitHeight: screen?.height ?? 1080
    exclusionMode: ExclusionMode.Ignore
    anchors.right: true
    anchors.bottom: true
    WlrLayershell.namespace: "quickshell-dock-status"
    WlrLayershell.layer: dock.WlrLayershell.layer

    HoverHandler {
        id: hover
    }

    // With a dock on every screen, this one is now in use
    onHoveredChanged: if (hovered) shell.take(dock, false)

    // At rest, panels above may take the pointer here too: see the cover in Dock.qml
    Scope {
        PanelWindow {
            visible: bar.dock.covered
            screen: bar.screen
            color: "transparent"
            implicitWidth: panel.width
            implicitHeight: panel.height
            exclusionMode: ExclusionMode.Ignore
            anchors.right: true
            anchors.bottom: true
            margins.right: bar.inset
            margins.bottom: bar.foot
            WlrLayershell.namespace: "quickshell-dock-edge"
            WlrLayershell.layer: WlrLayer.Overlay

            MouseArea {
                anchors.fill: parent
                hoverEnabled: true
                onEntered: bar.dock.touch()
            }
        }
    }

    // What is open above the bar: "tray", "menu" of a tray icon, "calendar" or "quick"
    property string showing: ""
    // The menu of a tray icon, and those inside it that were opened
    property var path: []
    // Says what the pointer rests on, and where
    property string hint: ""
    property real hintAt: 0

    function toggle(what: string): void {
        showing = showing === what ? "" : what;
    }

    onShowingChanged: if (showing !== "menu") path = []

    Connections {
        target: bar.dock

        function onOutChanged(): void {
            bar.showing = "";
        }
    }

    Timer {
        interval: 1500
        running: bar.showing !== "" && !hover.hovered
        onTriggered: bar.showing = ""
    }

    // Whichever of these programs there is, or else one of those for a terminal
    function link(programs: string, plain: string): void {
        Quickshell.execDetached(["sh", "-c", `for c in $1; do command -v "\${c%%:*}" >/dev/null && exec $(printf %s "$c" | tr : " "); done
for c in $2; do command -v "$c" >/dev/null && exec "$3" -e "$c"; done
notify-send -a lowdock -- "There is no program for these settings" "Any of these would do: $(printf %s "$1 $2" | sed "s/:[^ ]*//g; s/ /, /g")"`, "sh", programs, plain, config.terminal]);
        shell.hide();
    }

    function networkSettings(): void {
        link("systemsettings:kcm_networkmanagement gnome-control-center:network nm-connection-editor", "nmtui");
    }

    function bluetoothSettings(): void {
        link("systemsettings:kcm_bluetooth gnome-control-center:bluetooth blueman-manager overskride blueberry", "bluetoothctl");
    }

    function soundSettings(): void {
        link("systemsettings:kcm_pulseaudio gnome-control-center:sound pavucontrol pwvucontrol", "wiremix pulsemixer alsamixer");
    }

    function turnSound(by: int): void {
        if (sink)
            sink.volume = Math.max(0, Math.min(1, sink.volume + (by > 0 ? 0.04 : -0.04)));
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

    // Nothing under the empty space around them is blocked
    mask: Region {
        item: panel

        Region {
            item: sheet.visible ? sheet : null
        }
    }

    PwObjectTracker {
        objects: [Pipewire.defaultAudioSink]
    }

    SystemClock {
        id: clock

        precision: SystemClock.Minutes
    }

    // ---- What the glass bends ----
    // As for the dock: a picture of the screen without it, taken together with the dock's own, and the
    // windows behind it as they are now.

    readonly property bool glass: shell.glassy && shot.hasContent
    readonly property Item picture: scene
    readonly property var behind: backdrop
    property bool shooting: false

    function shoot(): void {
        if (!shell.glassy)
            return;
        shooting = true;
        shot.source = null;
        shotDelay.restart();
        shotLimit.restart();
    }

    Component.onCompleted: shoot()

    Connections {
        target: bar.dock

        function onShootingChanged(): void {
            if (bar.dock.shooting)
                bar.shoot();
        }
    }

    Timer {
        id: shotDelay

        interval: bar.shell.desk.name === "plasma" ? 200 : 35
        onTriggered: shot.source = bar.screen
    }

    Timer {
        id: shotLimit

        interval: 500
        onTriggered: bar.shooting = false
    }

    readonly property var windows: !glass ? [] : dock.placed.filter(p => p.window && p.known && p.x + p.width > scene.width - bar.width && p.y + p.height > (sheet.visible ? sheet.y : panel.y) - 64).map(p => p.window)

    signal tick

    Timer {
        interval: bar.shell.desk.name === "plasma" ? 500 : 100
        repeat: true
        running: bar.windows.length > 0
        onTriggered: bar.tick()
    }

    Item {
        id: scene

        // Lined up with the screen
        x: bar.width - width
        y: bar.height - height
        width: bar.screen?.width ?? 0
        height: bar.screen?.height ?? 0
        visible: bar.shell.glassy

        Picture {
            id: shot

            anchors.fill: parent
            desk: bar.shell.desk
            onHasContentChanged: if (hasContent) bar.shooting = false
        }

        Repeater {
            model: ScriptModel {
                values: bar.windows
            }

            ClippingRectangle {
                id: live

                required property var modelData
                readonly property var at: bar.dock.placed.find(p => p.window === modelData) ?? null

                visible: at !== null
                x: at?.x ?? 0
                y: at?.y ?? 0
                width: at?.width ?? 0
                height: at?.height ?? 0
                z: at?.z ?? 0
                radius: 10
                color: "transparent"

                Picture {
                    id: view

                    anchors.fill: parent
                    desk: bar.shell.desk
                    source: live.modelData
                    limit: Qt.size(live.width / 2, live.height / 2)
                }

                Connections {
                    target: bar

                    property int misses: 0

                    function onTick(): void {
                        if (view.hasContent)
                            view.again();
                        else if (++misses % 5 === 0)
                            view.retry();
                    }
                }
            }
        }
    }

    ShaderEffectSource {
        id: backdrop

        width: scene.width
        height: scene.height
        textureSize: Qt.size(Math.max(1, width / 2), Math.max(1, height / 2))
        visible: false
        sourceItem: bar.shell.glassy ? scene : null
        hideSource: true
        mipmap: true
    }

    // ---- The bar ----

    Item {
        id: all

        anchors.fill: parent
        opacity: bar.shooting || bar.dock.shooting ? 0 : 1

        Slab {
            id: panel

            anchors.right: parent.right
            anchors.rightMargin: bar.inset
            // It comes and goes with the dock
            y: parent.height - bar.foot - height + (1 - bar.dock.slide) * (height + bar.foot + 2)
            width: row.width + 16
            height: Math.max(48, Math.min(68, bar.dock.pillHeight)) // as high as the dock, so that they are a pair
            radius: 22
            tint: bar.theme.surface
            solid: bar.config.glass ? 0.9 : bar.theme.alpha
            tintAmount: bar.config.opacity ?? 0.3
            blur: 7

            Row {
                id: row

                x: 8
                height: parent.height

                Spot {
                    visible: SystemTray.items.values.length > 0
                    hint: bar.showing === "tray" ? "" : `${SystemTray.items.values.length} tray icon${SystemTray.items.values.length === 1 ? "" : "s"}`
                    onClicked: bar.toggle("tray")

                    Mark {
                        kind: "arrow"
                        rotation: bar.showing === "tray" ? 180 : 0

                        Behavior on rotation { NumberAnimation { duration: 140 } }
                    }
                }

                Spot {
                    visible: bar.net?.known ?? false
                    hint: bar.net?.name ?? ""
                    onClicked: bar.toggle("quick")

                    Mark {
                        kind: bar.net?.cable ? "cable" : "wifi"
                        on: (bar.net?.cable || bar.net?.radio) ? true : false
                        value: bar.net?.strength ?? 1
                    }
                }

                Spot {
                    visible: bar.net?.bluetooth ?? false
                    hint: bar.net?.pairedNames ?? ""
                    onClicked: bar.bluetoothSettings()

                    Mark {
                        kind: "bluetooth"
                        opacity: bar.net?.paired.length ? 1 : 0.6
                    }

                    Rectangle {
                        visible: (bar.net?.paired.length ?? 0) > 0
                        x: parent.width / 2 + 6
                        y: parent.height / 2 + 3
                        width: 4
                        height: 4
                        radius: 2
                        color: bar.theme.accent
                    }
                }

                Spot {
                    visible: bar.sink !== null
                    hint: bar.sink?.muted ? "Muted" : `Volume ${Math.round(bar.loud * 100)}%`
                    onClicked: mouse => {
                        if (mouse.button === Qt.MiddleButton)
                            bar.sink.muted = !bar.sink.muted;
                        else
                            bar.toggle("quick");
                    }
                    onTurned: by => bar.turnSound(by)

                    Mark {
                        kind: "sound"
                        value: bar.loud
                    }
                }

                Spot {
                    visible: bar.battery !== null
                    hint: `Battery ${bar.charge}%${UPower.onBattery ? "" : ", plugged in"}`
                    onClicked: bar.toggle("quick")

                    Mark {
                        kind: "battery"
                        ink: bar.charge <= 20 && UPower.onBattery ? bar.theme.badge : bar.theme.text
                        value: bar.charge / 100
                        on: !UPower.onBattery
                    }
                }

                Spot {
                    id: when

                    // By whole steps, so that it doesn't shift with every minute
                    width: Math.ceil(Math.max(time.implicitWidth, date.implicitWidth) / 8) * 8 + 29
                    whole: true
                    hint: bar.showing === "calendar" ? "" : clock.date.toLocaleDateString(Qt.locale(), Locale.LongFormat)
                    onClicked: bar.toggle("calendar")

                    Words {
                        id: time

                        anchors.horizontalCenter: parent.horizontalCenter
                        anchors.bottom: parent.verticalCenter
                        anchors.bottomMargin: -3
                        font.weight: Font.DemiBold
                        font.pixelSize: 15
                        text: clock.date.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
                    }

                    Words {
                        id: date

                        // The way around that is usual here
                        readonly property bool monthFirst: /^[^Md]*M/.test(Qt.locale().dateFormat(Locale.ShortFormat))

                        anchors.horizontalCenter: parent.horizontalCenter
                        anchors.top: parent.verticalCenter
                        anchors.topMargin: 3
                        opacity: 0.75
                        font.pixelSize: 12
                        text: clock.date.toLocaleDateString(Qt.locale(), monthFirst ? "ddd, MMM d" : "ddd d MMM")
                    }
                }
            }
        }

        // ---- What opens above it ----

        Slab {
            id: sheet

            visible: bar.showing !== ""
            anchors.right: panel.right
            anchors.bottom: panel.top
            anchors.bottomMargin: 8
            width: (inside.item?.implicitWidth ?? 0) + 16
            height: Math.min((inside.item?.implicitHeight ?? 0) + 16, (bar.screen?.height ?? 1080) - 200)
            radius: 16

            Flickable {
                anchors.fill: parent
                anchors.margins: 8
                contentHeight: inside.item?.implicitHeight ?? 0
                boundsBehavior: Flickable.StopAtBounds
                interactive: contentHeight > height + 1
                clip: interactive

                Loader {
                    id: inside

                    sourceComponent: ({ tray: trayPage, menu: menuPage, calendar: calendarPage, quick: quickPage })[bar.showing] ?? null
                }
            }
        }

        // The name of what the pointer is on
        Slab {
            visible: bar.hint !== "" && (!sheet.visible || bar.showing === "tray")
            x: Math.max(4, Math.min(parent.width - width - bar.inset, bar.hintAt - width / 2))
            anchors.bottom: sheet.visible ? sheet.top : panel.top
            anchors.bottomMargin: 8
            width: noteText.width + 22
            height: 28
            radius: 10

            Words {
                id: noteText

                anchors.centerIn: parent
                width: Math.min(implicitWidth, bar.width - bar.inset - 50)
                elide: Text.ElideRight
                font.pixelSize: 12
                text: bar.hint
            }
        }
    }

    Component {
        id: trayPage

        Grid {
            columns: Math.min(6, Math.max(1, SystemTray.items.values.length))

            Repeater {
                model: SystemTray.items

                TrayIcon {}
            }
        }
    }

    // Drawn here, as Quickshell only opens the desktop's own menus with all of Qt's widgets loaded
    Component {
        id: menuPage

        Column {
            id: choiceList

            width: 252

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
                        bar.showing = "";
                    }
                }
            }
        }
    }

    Component {
        id: calendarPage

        Column {
            id: calendar

            readonly property date today: clock.date
            property int ahead: 0 // months from this one
            readonly property date month: new Date(today.getFullYear(), today.getMonth() + ahead, 1)
            readonly property int firstDay: Qt.locale().firstDayOfWeek % 7
            readonly property int skip: (month.getDay() - firstDay + 7) % 7

            width: 280
            spacing: 4

            Item {
                width: parent.width
                height: 34

                Words {
                    x: 10
                    anchors.verticalCenter: parent.verticalCenter
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    text: calendar.month.toLocaleDateString(Qt.locale(), "MMMM yyyy")
                }

                Row {
                    anchors.right: parent.right

                    Press {
                        width: 58
                        visible: calendar.ahead !== 0
                        words: "Today"
                        onClicked: calendar.ahead = 0
                    }

                    Press {
                        words: "\u2039"
                        onClicked: calendar.ahead--
                    }

                    Press {
                        words: "\u203a"
                        onClicked: calendar.ahead++
                    }
                }
            }

            Grid {
                columns: 7

                Repeater {
                    model: 7

                    Words {
                        required property int index

                        width: 40
                        height: 24
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        font.pixelSize: 11
                        opacity: 0.6
                        text: Qt.locale().dayName((calendar.firstDay + index) % 7, Locale.ShortFormat)
                    }
                }

                // Always six weeks, so that it stays as high
                Repeater {
                    model: 42

                    Item {
                        id: cell

                        required property int index
                        readonly property date day: new Date(calendar.month.getFullYear(), calendar.month.getMonth(), 1 - calendar.skip + index)
                        readonly property bool now: day.toDateString() === calendar.today.toDateString()

                        width: 40
                        height: 32

                        Rectangle {
                            visible: cell.now
                            anchors.centerIn: parent
                            width: 28
                            height: 28
                            radius: 14
                            color: bar.theme.accent
                        }

                        Words {
                            anchors.centerIn: parent
                            opacity: cell.day.getMonth() === calendar.month.getMonth() ? 1 : 0.35
                            color: cell.now ? bar.theme.surface : bar.theme.text
                            font.weight: cell.now ? Font.DemiBold : Font.Normal
                            text: cell.day.getDate()
                        }
                    }
                }
            }

            WheelHandler {
                property real turned: 0

                onWheel: event => {
                    turned += event.angleDelta.y;
                    if (Math.abs(turned) < 120)
                        return;
                    calendar.ahead += turned > 0 ? -1 : 1;
                    turned = 0;
                }
            }
        }
    }

    Component {
        id: quickPage

        Column {
            width: 300
            spacing: 8

            Row {
                spacing: 8

                Tile {
                    visible: bar.net?.hasWifi ?? false
                    kind: "wifi"
                    title: "Wi-Fi"
                    on: bar.net?.wifiOn ?? false
                    note: !on ? "Off" : bar.net.wifi?.name || "Not connected"
                    onClicked: bar.net.toggleWifi()
                }

                Tile {
                    visible: bar.net?.hasBluetooth ?? false
                    kind: "bluetooth"
                    title: "Bluetooth"
                    on: bar.net?.bluetooth ?? false
                    note: !on ? "Off" : bar.net.paired.map(d => d.name).join(", ") || "Not connected"
                    onClicked: bar.net.toggleBluetooth()
                }
            }

            Item {
                visible: bar.sink !== null
                width: parent.width
                height: 36

                Spot {
                    id: mute

                    height: parent.height
                    onClicked: bar.sink.muted = !bar.sink.muted

                    Mark {
                        kind: "sound"
                        value: bar.loud
                    }
                }

                MouseArea {
                    id: slider

                    function put(x: real): void {
                        bar.sink.volume = Math.max(0, Math.min(1, (x - 8) / (width - 16)));
                    }

                    anchors.left: mute.right
                    anchors.right: percent.left
                    height: parent.height
                    preventStealing: true
                    onPressed: mouse => put(mouse.x)
                    onPositionChanged: mouse => put(mouse.x)
                    onWheel: wheel => bar.turnSound(wheel.angleDelta.y)

                    Rectangle {
                        x: 8
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - 16
                        height: 6
                        radius: 3
                        color: Qt.alpha(bar.theme.text, 0.2)

                        Rectangle {
                            width: parent.width * Math.min(1, bar.sink?.volume ?? 0)
                            height: parent.height
                            radius: 3
                            color: bar.theme.accent
                            opacity: bar.sink?.muted ? 0.4 : 1

                            Rectangle {
                                anchors.horizontalCenter: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                width: 16
                                height: 16
                                radius: 8
                                color: bar.theme.accent
                            }
                        }
                    }
                }

                Words {
                    id: percent

                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    width: 42
                    horizontalAlignment: Text.AlignHCenter
                    text: `${Math.round((bar.sink?.volume ?? 0) * 100)}%`
                }
            }

            Item {
                visible: bar.battery !== null
                width: parent.width
                height: 28

                Item {
                    width: 32
                    height: parent.height

                    Mark {
                        kind: "battery"
                        value: bar.charge / 100
                        on: !UPower.onBattery
                    }
                }

                Words {
                    // UPower doesn't know at first
                    readonly property real lasts: (UPower.onBattery ? bar.battery?.timeToEmpty : bar.battery?.timeToFull) ?? 0

                    x: 40
                    anchors.verticalCenter: parent.verticalCenter
                    text: `Battery ${bar.charge}%` + (lasts >= 60 ? `, ${lasts >= 3600 ? Math.floor(lasts / 3600) + " h " : ""}${Math.floor(lasts / 60) % 60} min ${UPower.onBattery ? "left" : "until full"}` : UPower.onBattery ? "" : ", plugged in")
                }
            }

            Column {
                width: parent.width

                Rectangle {
                    x: 8
                    width: parent.width - 16
                    height: 1
                    color: Qt.alpha(bar.theme.text, 0.13)
                }

                Item {
                    width: 1
                    height: 6
                }

                Choice {
                    visible: bar.net?.known ?? false
                    words: "Network Settings\u2026"
                    onClicked: bar.networkSettings()
                }

                Choice {
                    visible: bar.net?.hasBluetooth ?? false
                    words: "Bluetooth Settings\u2026"
                    onClicked: bar.bluetoothSettings()
                }

                Choice {
                    visible: bar.sink !== null
                    words: "Sound Settings\u2026"
                    onClicked: bar.soundSettings()
                }
            }
        }
    }

    // ---- Parts ----

    // A piece of the dock's glass, or whichever look it has
    component Slab: Rectangle {
        id: slab

        property color tint: bar.theme.raised
        property real solid: 0.97
        property real tintAmount: 0.66
        property real blur: 14

        readonly property bool shaded: !bar.glass && GraphicsInfo.api !== GraphicsInfo.Software
        readonly property vector2d room: Qt.vector2d(Math.min(slab.x, slab.parent.width - slab.x - slab.width) - 3, slab.parent.height - slab.y - slab.height - 3) // in a corner of the screen it has to end sooner

        color: bar.glass || shaded ? "transparent" : Qt.alpha(tint, solid)
        border.width: bar.glass || shaded ? 0 : 1
        border.color: Qt.alpha(bar.theme.text, 0.13)

        Edge {
            visible: slab.shaded
            theme: bar.theme
            fill: Qt.alpha(slab.tint, slab.solid)
            room: slab.room
        }

        Glass {
            room: slab.room
            visible: bar.glass
            backdrop: bar.behind
            picture: bar.picture
            watch: [slab.x, slab.y, bar.width, bar.height, bar.picture.x, bar.picture.y]
            tint: slab.tint
            tintAmount: slab.tintAmount
            blur: slab.blur
        }
    }

    component Tile: MouseArea {
        id: tile

        property string kind
        property string title
        property string note
        property bool on: false

        width: bar.net?.hasWifi && bar.net?.hasBluetooth ? 146 : 300 // two beside each other, or one
        height: 54
        hoverEnabled: true

        Rectangle {
            anchors.fill: parent
            radius: 12
            color: tile.on ? Qt.alpha(bar.theme.accent, tile.containsMouse ? 0.42 : 0.32) : Qt.alpha(bar.theme.text, tile.containsMouse ? 0.16 : 0.09)
        }

        Item {
            width: 38
            height: parent.height

            Mark {
                kind: tile.kind
                opacity: tile.on ? 1 : 0.6
            }
        }

        Words {
            x: 40
            y: 10
            font.weight: Font.DemiBold
            text: tile.title
        }

        Words {
            x: 40
            y: 28
            width: parent.width - 48
            elide: Text.ElideRight
            font.pixelSize: 11
            opacity: 0.75
            text: tile.note
        }
    }

    component Press: MouseArea {
        id: press

        property string words

        width: 34
        height: 34
        hoverEnabled: true

        Rectangle {
            anchors.fill: parent
            radius: 9
            color: Qt.alpha(bar.theme.text, press.containsMouse ? 0.14 : 0)
        }

        Words {
            anchors.centerIn: parent
            font.pixelSize: press.words.length > 1 ? 13 : 18
            text: press.words
        }
    }

    // The signs of the Windows version, drawn alike
    component Mark: Canvas {
        id: mark

        property string kind
        property color ink: bar.theme.text
        property real value: 1
        property bool on: true

        anchors.centerIn: parent
        width: 24
        height: 24
        onKindChanged: requestPaint()
        onInkChanged: requestPaint()
        onValueChanged: requestPaint()
        onOnChanged: requestPaint()
        onPaint: {
            const c = getContext("2d");
            c.reset();
            c.translate(12, 12);
            c.lineCap = "round";
            c.lineJoin = "round";
            const line = (wide, faint, ...at) => {
                c.lineWidth = wide;
                c.strokeStyle = Qt.alpha(ink, faint);
                c.beginPath();
                at.forEach((p, i) => i ? c.lineTo(p[0], p[1]) : c.moveTo(p[0], p[1]));
                c.stroke();
            };
            const arc = (x, y, far, middle, wide, faint) => {
                c.lineWidth = wide;
                c.strokeStyle = Qt.alpha(ink, faint);
                c.beginPath();
                c.arc(x, y, far, middle - Math.PI / 4, middle + Math.PI / 4);
                c.stroke();
            };
            const box = (x, y, w, h, r, faint) => {
                c.fillStyle = Qt.alpha(ink, faint);
                c.beginPath();
                c.roundedRect(x, y, w, h, r, r);
                c.fill();
            };
            const frame = (x, y, w, h, r, wide) => {
                c.lineWidth = wide;
                c.strokeStyle = ink;
                c.beginPath();
                c.roundedRect(x + wide / 2, y + wide / 2, w - wide, h - wide, r, r);
                c.stroke();
            };
            if (kind === "arrow") {
                line(2, 1, [-5, 2.5], [0, -2.5], [5, 2.5]);
            } else if (kind === "wifi") {
                [4.5, 8.5, 12.5].forEach((far, i) => arc(0, 5, far, -Math.PI / 2, 1.8, on && value > i * 0.25 ? 1 : 0.3));
                box(-1.7, 3.3, 3.4, 3.4, 1.7, on ? 1 : 0.4);
                if (!on)
                    line(1.8, 1, [-6, -6], [6, 6]);
            } else if (kind === "cable") {
                frame(-8.5, -7.5, 17, 15, 4, 1.7);
                [-1, 0, 1].forEach(i => box(i * 3.6 - 0.8, -4.5, 1.6, 4, 0.8, 1));
                box(-3.5, 2.4, 7, 4, 1.2, 1);
            } else if (kind === "bluetooth") {
                line(1.6, 1, [-4.2, -4], [4.2, 3.8], [0, 7.8], [0, -7.8], [4.2, -3.8], [-4.2, 4]);
            } else if (kind === "sound") {
                box(-8, -2.5, 4, 5, 1, 1);
                c.beginPath();
                c.moveTo(0, -6);
                c.lineTo(-8, 0);
                c.lineTo(0, 6);
                c.fill();
                if (value <= 0) {
                    line(1.7, 1, [3, -3], [8, 3]);
                    line(1.7, 1, [3, 3], [8, -3]);
                } else {
                    [4, 8].forEach((far, i) => arc(0, 0, far, 0, 1.6, value > i * 0.5 ? 1 : 0.3));
                }
            } else if (kind === "battery") {
                frame(-10, -5.5, 18, 11, 3, 1.5);
                box(9, -2, 2, 4, 1, 1);
                box(-7.5, -3, Math.max(1, 13 * value), 6, 1.2, on ? 0.55 : 1);
                if (on)
                    line(1.8, 1, [1, -6.5], [-3, 0.5], [1.5, -0.5], [-2, 6.5]);
            }
        }
    }

    component TrayIcon: Spot {
        id: spot

        required property var modelData

        width: 36
        height: 36
        onClicked: mouse => {
            if (mouse.button === Qt.MiddleButton) {
                modelData.secondaryActivate();
            } else if (mouse.button === Qt.RightButton || modelData.onlyMenu) {
                if (modelData.menu) {
                    bar.path = [modelData.menu];
                    bar.showing = "menu";
                }
            } else {
                modelData.activate();
            }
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
        property bool whole: false // lit up all over, and not only round about an icon

        signal turned(by: int)

        function tell(): void {
            bar.hint = hint;
            bar.hintAt = mapToItem(null, width / 2, 0).x;
        }

        // Whether the pointer came here or left, the last one told wins
        onContainsMouseChanged: {
            if (containsMouse)
                tell();
            else if (bar.hint === hint)
                bar.hint = "";
        }
        onHintChanged: if (containsMouse) tell()
        Component.onDestruction: if (containsMouse && bar) bar.hint = ""

        width: 32
        height: parent?.height ?? 0
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
        onWheel: wheel => turned(wheel.angleDelta.y)

        Rectangle {
            anchors.centerIn: parent
            width: parent.width - (area.whole ? 0 : 2)
            height: area.whole ? parent.height - 12 : 32
            radius: 11
            color: Qt.alpha(bar.theme.text, area.containsMouse ? 0.14 : 0)
        }
    }
}
