import QtQuick
import Quickshell
import Quickshell.Io

// KDE Plasma, through the lowdock-kwin helper; see kwin/. See Hyprland.qml.
Scope {
    id: desk

    readonly property string name: "plasma"
    readonly property bool canHide: true
    readonly property bool canArrange: true
    property var moves: [] // [window id, KWin shortcut] still to do
    readonly property bool pictures: true
    property var windows: []
    readonly property var activeWindow: windows.find(w => w.activated) ?? null
    readonly property var focusedScreen: Quickshell.screens.find(s => s.name === focused) ?? Quickshell.screens[0]
    readonly property var attention: windows.filter(w => w.attention)
    property bool watching: false

    property var screens: []
    property string focused: ""
    property string desktop: ""
    property bool bare: false // showing the desktop, with every window out of sight but not minimized
    property var stack: []

    signal pictured(id: string, path: string, width: int, height: int)

    function send(line: string): void {
        if (helper.running)
            helper.write(line + "\n");
    }

    // The pictures KWin took aren't wanted any more
    function tidy(): void {
        send("tidy all");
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
        return bare ? [] : windows.filter(w => !w.minimized && (!w.desktops.length || w.desktops.includes(desktop))).map(w => ({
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

    // Whether a window is on a screen. Also if there is no telling, so that it is never missing
    function isOn(window: var, screen: var): bool {
        return !window.screen || window.screen === screen.name;
    }

    function covered(screen: var): bool {
        return false;
    }

    function refresh(): void {}

    function refreshScreens(): void {}

    // KWin does this itself, for the window in use, so that comes first. One at a time
    function arrange(window: var, where: string, beside: var): void {
        const what = { left: "Window Quick Tile Left", right: "Window Quick Tile Right", fill: "Window Maximize", next: "Window to Next Screen" }[where];
        if (!what)
            return;
        // To the screen of the window it goes beside, one screen at a time
        const on = w => Quickshell.screens.findIndex(s => placedOn(s)?.some(p => p.window === w));
        const from = beside ? on(window) : 0, to = beside ? on(beside) : 0, n = Quickshell.screens.length;
        const steps = from < 0 || to < 0 ? 0 : (to - from + n) % n;
        moves = [...moves, ...Array(steps).fill([window.wid, "Window to Next Screen"]), [window.wid, what]];
        if (!moving.running)
            nextMove();
    }

    function nextMove(): void {
        if (!moves.length)
            return;
        send(`activate ${moves[0][0]}`);
        moving.restart();
    }

    Timer {
        id: moving

        interval: 350
        onTriggered: {
            const [wid, what] = desk.moves[0];
            // Someone may have gone to another window meanwhile, which should be left alone
            if (desk.activeWindow?.wid === wid)
                Quickshell.execDetached(["gdbus", "call", "--session", "--dest", "org.kde.kglobalaccel", "--object-path", "/component/kwin", "--method", "org.kde.kglobalaccel.Component.invokeShortcut", what]);
            after.restart();
        }
    }

    Timer {
        id: after

        interval: 150
        onTriggered: {
            desk.moves = desk.moves.slice(1);
            desk.nextMove();
        }
    }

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
            bare = d.bare ?? false;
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
            // The one its middle is on
            readonly property string screen: Quickshell.screens.find(s => x + width / 2 >= s.x && x + width / 2 < s.x + s.width && y + height / 2 >= s.y && y + height / 2 < s.y + s.height)?.name ?? ""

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
        onStarted: again.since = Date.now()
        onExited: code => {
            desk.windows = [];
            // Less and less often, if KWin won't have it
            again.interval = Date.now() - again.since > 20000 ? 3000 : Math.min(300000, again.interval * 2);
            again.start();
        }
    }

    // KWin may have restarted
    Timer {
        id: again

        property real since: 0

        interval: 3000
        onTriggered: helper.running = true
    }
}
