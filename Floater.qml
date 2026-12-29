import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

// The player, pulled off the dock: a small window of its own that stays where it is put. Dropped on the
// dock, it goes away again.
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
    readonly property bool showing: open && (player !== null || between.running)
    readonly property real pad: 22 // for the shadow of the glass

    // Browsers have no player for a moment between two songs
    onPlayerChanged: if (!player) between.restart()

    Timer {
        id: between

        interval: 5000
    }

    // The pointer has a place of the player, `from`, and is now at this one, from the corner of all screens
    function carry(at: point, from: point, across: bool): void {
        if (across) {
            const s = Quickshell.screens.find(s => at.x >= s.x && at.x < s.x + s.width && at.y >= s.y && at.y < s.y + s.height);
            if (s)
                on = s.name;
        }
        if (!screen)
            return;
        // `from` is on the card, which is this far inside the player
        x = keep(at.x - screen.x - from.x - 4, screen.width - size.width);
        y = keep(at.y - screen.y - from.y - 2, screen.height - size.height);

        const dock = shell.dockOn(screen);
        const over = dock.home === screen && dock.holds(Qt.point(at.x - screen.x, at.y - screen.y));
        if (over && !returning && !dock.out)
            shell.show(screen);
        returning = over;
    }

    property size size: Qt.size(338, 108)

    function keep(v: real, most: real): real {
        return Math.round(Math.max(8, Math.min(most - 8, v)));
    }

    function pull(at: point, from: point): void {
        pulling = true;
        carry(at, from, true);
        open = true;
    }

    function letGo(): void {
        if (returning)
            open = false;
        pulling = false;
        returning = false;
        folder.running = true;
    }

    // From the menu: where it last was
    function toggle(): void {
        open = !open;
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
                width: card.pressed ? win.width : 0
                height: card.pressed ? win.height : 0

                Region {
                    item: floater.pulling ? null : body
                }
            }

            Item {
                id: place

                // Until it has been somewhere, in the lower right
                x: floater.keep(floater.x < 0 ? win.wide - floater.size.width - 40 : floater.x, win.wide - floater.size.width) - floater.pad
                y: floater.keep(floater.y < 0 ? win.high - floater.size.height - 140 : floater.y, win.high - floater.size.height) - floater.pad
                width: floater.size.width + floater.pad * 2
                height: floater.size.height + floater.pad * 2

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
                        sourceSize: Qt.size(128, 128)
                        fillMode: Image.PreserveAspectCrop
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

                    x: floater.pad
                    y: floater.pad
                    width: floater.size.width
                    height: floater.size.height
                    radius: 22
                    color: floater.shell.glassy ? "transparent" : Qt.alpha(floater.theme.raised, 0.97)
                    border.width: floater.shell.glassy ? 0 : 1
                    border.color: Qt.alpha(floater.theme.line, 0.6)
                    // Smaller when it would go into the dock
                    scale: floater.returning ? 0.7 : 1
                    opacity: floater.returning ? 0.7 : 1

                    Behavior on scale { NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                    Behavior on opacity { NumberAnimation { duration: 150 } }

                    Glass {
                        visible: floater.shell.glassy
                        backdrop: backdrop
                        picture: behind
                        tint: floater.theme.raised
                        tintAmount: 0.78
                        blur: 14
                    }

                    HoverHandler {
                        id: hover
                    }

                    MediaCard {
                        id: card

                        anchors.centerIn: parent
                        player: floater.player
                        theme: floater.theme
                        lyrics: floater.lyrics
                        current: true
                        movable: true
                        beside: 22
                        every: 1000 // it may be there all day
                        onHeightChanged: floater.size = Qt.size(338, height + 4)
                        Component.onCompleted: floater.size = Qt.size(338, height + 4)
                        onRaised: floater.shell.raisePlayer()
                        onPulled: (at, from) => {
                            last = Qt.point(win.screen.x + at.x, win.screen.y + at.y);
                            held = from;
                            floater.carry(last, held, false);
                        }
                        onDropped: {
                            floater.carry(last, held, true); // also onto another screen
                            floater.letGo();
                        }

                        property point last
                        property point held
                    }

                    Rectangle {
                        x: parent.width - width - 7
                        y: 7
                        width: 22
                        height: 22
                        radius: 11
                        opacity: hover.hovered ? 1 : 0.55
                        color: closeMouse.containsMouse ? floater.theme.badge : Qt.alpha(floater.theme.text, 0.1)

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
