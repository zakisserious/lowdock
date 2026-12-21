import QtQuick
import Quickshell
import Quickshell.Io

// KDE Plasma, through the lowdock-kwin helper; see kwin/. See Hyprland.qml.
Scope {
    id: desk

    readonly property string name: "plasma"
    readonly property bool pictures: true
    readonly property bool screenPictures: true
    property var windows: []
    readonly property var activeWindow: windows.find(w => w.activated) ?? null
    readonly property var focusedScreen: Quickshell.screens.find(s => s.name === focused) ?? Quickshell.screens[0]
    readonly property var attention: windows.filter(w => w.attention)
    property bool watching: false

    property var screens: []
    property string focused: ""
    property string desktop: ""
    property var stack: []

    signal pictured(id: string, path: string, width: int, height: int)

    function send(line: string): void {
        if (helper.running)
            helper.write(line + "\n");
    }

    function screenOf(screen: var): var {
        return screens.find(s => s.name === screen?.name) ?? null;
    }

    function reservedOn(screen: var): var {
        return screenOf(screen)?.reserved ?? [0, 0, 0, 0];
    }

    function placedOn(screen: var): var {
        const s = screenOf(screen);
        if (!s)
            return null;
        return windows.filter(w => !w.minimized && (!w.desktops.length || w.desktops.includes(desktop))).map(w => ({
                    window: w,
                    appId: w.appId,
                    known: true,
                    x: w.x - s.x,
                    y: w.y - s.y,
                    width: w.width,
                    height: w.height,
                    floating: true,
                    fullscreen: w.fullscreen,
                    z: stack.indexOf(w.wid)
                })).filter(p => p.x < screen.width && p.x + p.width > 0 && p.y < screen.height && p.y + p.height > 0);
    }

    function covered(screen: var): bool {
        return false;
    }

    function refresh(): void {}

    function refreshScreens(): void {}

    function isHidden(window: var): bool {
        return window?.minimized ?? false;
    }

    function hide(window: var): void {
        send(`minimize ${window.wid}`);
    }

    // KWin can't bring a window back without going to it
    function unhide(window: var, follow: bool): void {
        send(`activate ${window.wid}`);
    }

    function read(line: string): void {
        let d;
        try {
            d = JSON.parse(line);
        } catch (e) {
            console.warn("Ignoring unreadable line from lowdock-kwin:", line);
            return;
        }
        if (d.shot !== undefined) {
            pictured(d.shot, d.path ?? "", d.width ?? 0, d.height ?? 0);
        } else if (d.screens) {
            screens = d.screens;
            focused = d.focused;
        } else if (d.windows) {
            desktop = d.desktop;
            stack = d.stack;
            // The same window keeps the same object, in the order they were opened
            const kept = windows.filter(w => d.windows.some(n => n.id === w.wid));
            const gone = windows.filter(w => !kept.includes(w));
            const added = d.windows.filter(n => !kept.some(w => w.wid === n.id)).reverse().map(n => windowType.createObject(desk, { wid: n.id }));
            const all = [...kept, ...added];
            for (const w of all) {
                const n = d.windows.find(n => n.id === w.wid);
                w.appId = n.appId;
                w.title = n.title;
                w.activated = n.active;
                w.minimized = n.minimized;
                w.fullscreen = n.fullscreen;
                w.attention = n.attention;
                w.pid = n.pid;
                w.desktops = n.desktops;
                w.x = n.x;
                w.y = n.y;
                w.width = n.width;
                w.height = n.height;
            }
            if (gone.length || added.length)
                windows = all;
            for (const w of gone)
                w.destroy(1000); // once nothing shows it any more
        }
    }

    Component {
        id: windowType

        QtObject {
            required property string wid
            property string appId
            property string title
            property bool activated
            property bool minimized
            property bool fullscreen
            property bool attention
            property int pid
            property var desktops: []
            property int x
            property int y
            property int width
            property int height

            function activate(): void {
                desk.send(`activate ${wid}`);
            }

            function close(): void {
                desk.send(`close ${wid}`);
            }
        }
    }

    Process {
        id: helper

        // Beside the dock when it is run from a folder. KWin only answers a helper whose desktop file
        // names it, so `make install` or the package is still needed.
        readonly property string folder: Quickshell.env("LOWDOCK_KWIN") || "/usr/lib/lowdock"

        command: [`${folder}/lowdock-kwin`, `${folder}/lowdock-kwin.js`]
        running: true
        stdinEnabled: true
        stdout: SplitParser {
            onRead: line => desk.read(line)
        }
        stderr: SplitParser {
            onRead: line => console.warn(line)
        }
        onExited: code => {
            desk.windows = [];
            again.start();
        }
    }

    // KWin may have restarted
    Timer {
        id: again

        interval: 3000
        onTriggered: helper.running = true
    }
}
