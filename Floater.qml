import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

// The player, pulled off the dock: a small window of its own that stays where it is put. It comes out of the dock as
// a drop, and dropped on that it is swallowed again. As long as it hangs on the dock, that draws it.
Scope {
    id: floater

    required property var shell
    required property var config
    required property var theme
    required property var lyrics

    property bool open: false
    property bool pulling: false // off the dock, which still holds the pointer
    property bool returning: false // the pointer has it over the dock
    property string on: "" // the screen it is on
    property real x: -1 // where on that; the player itself, without the space around it
    property real y: -1

    readonly property var screen: Quickshell.screens.find(s => s.name === on) ?? Quickshell.screens[0] ?? null
    readonly property var player: shell.player
    readonly property bool plays: player !== null || between.running
    readonly property bool showing: (open || morph.on) && plays
    readonly property real pad: 22 // for the shadow of the glass

    // Browsers have no player for a moment between two songs
    onPlayerChanged: if (!player) between.restart()

    Timer {
        id: between

        interval: 5000
    }

    property size size: Qt.size(338, 108)
    property bool carried: false // the pointer has it, and took it from where it was put
    readonly property bool held: pulling || carried
    property point was // where it was kept before that

    // One liquid with the dock, where there are shaders, unless movement isn't wanted or this computer can't keep up
    readonly property bool liquid: shell.shaders && config.lively && !shell.still.wanted && (!shell.light || config.effects === "light")
    property var host: null // the dock it hangs on
    readonly property bool onDock: morph.on && host !== null && host.home === screen && (morph.hangs || morph.bead !== null || morph.small || morph.goal === "sink" || morph.grown < 0.98)
    // Two windows don't change in the same moment, so for a moment both have it
    property bool own: true
    property bool poured: false // the dock draws it

    onOnDockChanged: {
        if (onDock)
            poured = true;
        else if (open)
            own = true;
        else
            poured = false; // swallowed
        swap.restart();
    }

    Timer {
        id: swap

        interval: 34
        onTriggered: {
            floater.own = !floater.onDock;
            floater.poured = floater.onDock;
        }
    }

    readonly property Morph morph: Morph {
        dock: floater.host?.slabThere ?? Qt.rect(0, 0, 1, 1)
        home: floater.host?.coverThere ?? Qt.rect(0, 0, 28, 28)
        held: floater.held
        small: floater.held && floater.returning
        onRippled: at => {
            const d = floater.host;
            if (!d)
                return;
            const part = d.sideways ? (at.y - dock.y) / Math.max(1, dock.height) : (at.x - dock.x) / Math.max(1, dock.width);
            floater.shell.beat.poke(d, Math.max(0.05, Math.min(0.95, part)));
        }
    }

    onPlaysChanged: if (!plays) morph.on = false
    onSizeChanged: if (morph.on) morph.full = Qt.rect(morph.full.x, morph.full.y, size.width, size.height)
    onHostChanged: if (!host) morph.on = false

    // Where it is put, or as long as it hasn't been anywhere, the lower right
    readonly property rect rest: Qt.rect(keep(x < 0 ? (screen?.width ?? 1920) - size.width - 40 : x, (screen?.width ?? 1920) - size.width), keep(y < 0 ? (screen?.height ?? 1080) - size.height - 140 : y, (screen?.height ?? 1080) - size.height), size.width, size.height)
    readonly property rect body: morph.on ? morph.body : held ? Qt.rect(x, y, size.width, size.height) : rest

    // The pointer has a place of the player, `from`, and is now at this one, from the corner of all screens
    function carry(at: point, from: point, across: bool): void {
        if (across) {
            const s = Quickshell.screens.find(s => at.x >= s.x && at.x < s.x + s.width && at.y >= s.y && at.y < s.y + s.height);
            if (s && s.name !== on) {
                on = s.name;
                if (morph.on && host?.home !== screen)
                    morph.on = false;
            }
        }
        if (!screen)
            return;
        // `from` is on the card, which is this far inside the player. As a drop it goes wherever the pointer does,
        // and as the whole player it stays on the screen
        const loose = !morph.on ? 0 : morph.joined || morph.small ? 1 : 1 - Math.max(0, Math.min(1, morph.grown));
        const put = (v, most) => Math.round(v * loose + keep(v, most) * (1 - loose));
        x = put(at.x - screen.x - from.x - 4, screen.width - size.width);
        y = put(at.y - screen.y - from.y - 2, screen.height - size.height);
        if (morph.on)
            morph.full = Qt.rect(x, y, size.width, size.height);

        const dock = shell.dockOn(screen);
        const over = dock.home === screen && dock.holds(Qt.point(at.x - screen.x, at.y - screen.y));
        if (over && !returning && !dock.out)
            shell.show(screen);
        returning = over;

        // So near they reach for each other
        const now = Qt.rect(x, y, size.width, size.height);
        if (held && !morph.on && liquid && dock.home === screen && dock.out && morph.apart(dock.slabThere, now) < 70) {
            host = dock;
            morph.full = now;
            morph.start("stay", Qt.rect(0, 0, 34, 34), true, false);
            morph.hold = holdOf(from);
        }
    }

    function holdOf(from: point): point {
        return Qt.point(Math.max(0, Math.min(1, (from.x + 4) / size.width)), Math.max(0, Math.min(1, (from.y + 2) / size.height)));
    }

    function keep(v: real, most: real): real {
        return Math.round(Math.max(8, Math.min(most - 8, v)));
    }

    // Off the dock, out of `seed`
    function pull(at: point, from: point, dock: var, seed: rect): void {
        if (!pulling) {
            was = Qt.point(x, y);
            pulling = true;
            on = dock.home?.name ?? on;
            if (liquid) {
                host = dock;
                morph.full = Qt.rect(at.x - dock.home.x - from.x - 4, at.y - dock.home.y - from.y - 2, size.width, size.height);
                morph.start("stay", seed, false, true);
                morph.hold = holdOf(from);
                own = false;
            }
        }
        carry(at, from, true);
        open = true;
    }

    // From where it was put
    function drag(at: point, from: point): void {
        if (!carried) {
            was = Qt.point(x, y);
            carried = true;
        }
        carry(at, from, false);
    }

    function letGo(): void {
        // Still hanging on the dock is as good as in it
        const back = returning || morph.on && morph.joined && morph.apart(morph.dock, morph.body) < 12;
        const from = Qt.rect(x, y, size.width, size.height);
        pulling = false;
        carried = false;
        returning = false;
        if (back) {
            sink(from);
            x = was.x;
            y = was.y;
        } else {
            // Back onto the screen, if it was let go of half off it
            x = rest.x;
            y = rest.y;
            if (morph.on && (x !== from.x || y !== from.y))
                morph.send("go", Qt.point(x, y));
        }
        folder.running = true;
    }

    // Back into the dock, as far as that is there to see
    function sink(from: rect): void {
        open = false;
        const dock = shell.dockOn(screen);
        if (!liquid || !plays || dock.home !== screen || !dock.out) {
            morph.on = false;
            return;
        }
        if (!morph.on) {
            host = dock;
            morph.full = from;
            morph.start("sink", dock.coverThere, true, morph.apart(dock.slabThere, from) <= 0);
        }
        morph.send("sink", Qt.point(0, 0));
    }

    // From the menu: out to where it last was, or away again
    function toggle(): void {
        const dock = shell.dockOn(screen);
        if (open) {
            sink(body);
        } else {
            if (liquid && plays && dock.home === screen && dock.out) {
                const c = dock.coverThere;
                host = dock;
                morph.full = Qt.rect(c.x + (c.width - size.width) / 2, c.y + (c.height - size.height) / 2, size.width, size.height);
                morph.start("go", c, false, true);
                morph.to = Qt.point(rest.x, rest.y);
                own = false;
            }
            open = true;
        }
        folder.running = true;
    }

    FileView {
        id: kept

        path: `${Quickshell.env("XDG_STATE_HOME") || floater.shell.home + "/.local/state"}/lowdock/player.json`
        blockLoading: true
        printErrors: false
        onLoaded: {
            try {
                const was = JSON.parse(text());
                floater.on = String(was.screen ?? "");
                floater.x = Number(was.x ?? -1);
                floater.y = Number(was.y ?? -1);
                floater.open = was.open === true;
            } catch (e) {
                console.warn("Ignoring unreadable player.json:", e);
            }
        }
    }

    Process {
        id: folder

        command: ["mkdir", "-p", kept.path.replace(/\/[^/]*$/, "")]
        onExited: kept.setText(JSON.stringify({ screen: floater.screen?.name ?? "", x: floater.x, y: floater.y, open: floater.open }))
    }

    LazyLoader {
        active: floater.showing

        PanelWindow {
            id: win

            readonly property real wide: screen?.width ?? 1920
            readonly property real high: screen?.height ?? 1080

            visible: true
            screen: floater.screen
            color: "transparent"
            // As large as the screen, and the player moves about in it. A window that moves along with the pointer
            // is told where that is from where the window was before, so it would shake or fall behind.
            exclusionMode: ExclusionMode.Ignore
            anchors.left: true
            anchors.top: true
            anchors.right: true
            anchors.bottom: true
            WlrLayershell.namespace: "quickshell-dock-player"
            WlrLayershell.layer: floater.pulling ? WlrLayer.Overlay : WlrLayer.Top // games and films cover it

            // Only the player takes clicks. While it is held that is the whole window, as Hyprland ends a drag that
            // leaves this region. When it comes off the dock, that has the pointer until it lets go.
            mask: Region {
                width: face.card.pressed ? win.width : 0
                height: face.card.pressed ? win.height : 0

                Region {
                    item: floater.pulling || !floater.open ? null : body
                }
            }

            Item {
                id: place

                x: floater.body.x - floater.pad
                y: floater.body.y - floater.pad
                width: floater.body.width + floater.pad * 2
                height: floater.body.height + floater.pad * 2
                opacity: floater.own ? 1 : 0

                // What its glass bends. A picture of the screen would have to be taken again and again for as long as
                // this is open, so it is the cover that shines through.
                Item {
                    id: behind

                    width: place.width
                    height: place.height
                    visible: floater.shell.glassy

                    Rectangle {
                        anchors.fill: parent
                        gradient: Gradient {
                            orientation: Gradient.Horizontal

                            GradientStop { position: 0; color: floater.theme.accent }
                            GradientStop { position: 1; color: floater.theme.accent2 }
                        }
                    }

                    Image {
                        anchors.fill: parent
                        asynchronous: true
                        source: floater.shell.glassy ? floater.player?.trackArtUrl ?? "" : ""
                        sourceSize: Qt.size(4, 4) // only its colours
                        fillMode: Image.Stretch
                        smooth: true
                    }
                }

                ShaderEffectSource {
                    id: backdrop

                    width: behind.width
                    height: behind.height
                    visible: false
                    sourceItem: floater.shell.glassy ? behind : null
                    hideSource: true
                    mipmap: true
                }

                Rectangle {
                    id: body

                    readonly property bool shaded: floater.shell.shaders
                    readonly property bool away: floater.returning && !floater.morph.on

                    x: floater.pad
                    y: floater.pad
                    width: parent.width - floater.pad * 2
                    height: parent.height - floater.pad * 2
                    radius: floater.morph.on ? floater.morph.round : 22
                    color: shaded ? "transparent" : Qt.alpha(floater.theme.raised, 0.97)
                    border.width: shaded ? 0 : 1
                    border.color: Qt.alpha(floater.theme.line, 0.6)
                    // Smaller when it would go into the dock, where it isn't a liquid
                    scale: away ? 0.7 : 1
                    opacity: away ? 0.7 : 1

                    Behavior on scale { NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                    Behavior on opacity { NumberAnimation { duration: 150 } }

                    Edge {
                        visible: body.shaded && !floater.shell.glassy
                        theme: floater.theme
                        fill: Qt.alpha(floater.theme.raised, 0.97)
                    }

                    Glass {
                        visible: floater.shell.glassy
                        backdrop: backdrop
                        picture: behind
                        tint: floater.theme.raised
                        tintAmount: 0.78
                        blur: 14
                        rim: Qt.alpha(floater.theme.accent, 0.5)
                        glow2: floater.theme.glow2
                    }

                    HoverHandler {
                        id: hover
                    }

                    PlayerFace {
                        id: face

                        property point last
                        property point held

                        player: floater.player
                        theme: floater.theme
                        lyrics: floater.lyrics
                        cover: floater.morph.on ? floater.morph.cover : { x: 12, y: 10, size: 88, radius: 12 }
                        round: body.radius
                        wash: floater.shell.glassy ? 0 : 0.3 // glass has them from behind it
                        grown: floater.morph.on ? Math.max(0, Math.min(1, floater.morph.grown)) : 1
                        // Nobody sees them behind a game
                        bars: floater.config.visualizer && floater.own && floater.shell.fullscreenOn(floater.screen) !== true
                        node: bars ? floater.shell.soundOf(floater.player) : null
                        movable: true

                        Connections {
                            target: face.card

                            function onHeightChanged(): void {
                                floater.size = Qt.size(338, face.card.height + 4);
                            }

                            function onRaised(): void {
                                floater.shell.raisePlayer();
                            }

                            function onPulled(at: point, from: point): void {
                                face.last = Qt.point(win.screen.x + at.x, win.screen.y + at.y);
                                face.held = from;
                                floater.drag(face.last, face.held);
                            }

                            function onDropped(): void {
                                floater.carry(face.last, face.held, true); // also onto another screen
                                floater.letGo();
                            }
                        }

                        Component.onCompleted: floater.size = Qt.size(338, card.height + 4)
                    }

                    Rectangle {
                        x: parent.width - width - 7
                        y: 7
                        width: 22
                        height: 22
                        radius: 11
                        visible: opacity > 0
                        opacity: hover.hovered && !floater.held && face.grown === 1 ? 1 : 0
                        color: closeMouse.containsMouse ? floater.theme.badge : Qt.tint(floater.theme.raised, Qt.alpha(floater.theme.text, 0.16))

                        Behavior on opacity { NumberAnimation { duration: 120 } }

                        Text {
                            anchors.centerIn: parent
                            text: "\u2715"
                            color: closeMouse.containsMouse ? floater.theme.onBadge : floater.theme.text
                            font.pixelSize: 10
                        }

                        MouseArea {
                            id: closeMouse

                            anchors.fill: parent
                            hoverEnabled: true
                            preventStealing: true
                            onClicked: floater.toggle()
                        }
                    }
                }
            }
        }
    }
}
