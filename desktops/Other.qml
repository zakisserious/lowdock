import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

// Any desktop with the common Wayland protocols, such as Sway, niri, labwc, Wayfire or River. They tell
// apps which windows there are and which screens they are on, but not where. See Hyprland.qml.
Scope {
    id: desk

    readonly property string name: "other"
    readonly property bool pictures: false
    // Sway and niri have no minimise
    readonly property bool canHide: !Quickshell.env("SWAYSOCK") && !Quickshell.env("NIRI_SOCKET")
    readonly property var windows: ToplevelManager.toplevels.values
    readonly property var activeWindow: ToplevelManager.activeToplevel
    readonly property var focusedScreen: activeWindow?.screens[0] ?? Quickshell.screens[0]
    readonly property var attention: []
    property bool watching: false
    property string position: "bottom"

    // Only how much room there is can be asked for, not which side a bar takes it from. Most are at the
    // top, or at the bottom of a dock that is on the side.
    function reservedOn(screen: var): var {
        const p = probes.instances.find(p => p.modelData === screen);
        if (!p?.width || !p.backingWindowVisible)
            return [0, 0, 0, 0];
        const across = Math.max(0, screen.width - p.width), down = Math.max(0, screen.height - p.height);
        return position === "left" ? [0, down, across, 0] : [across, down, 0, 0];
    }

    // niri says a window is on its screen even from a workspace that isn't in view, so there niri itself is asked
    // which are. Null until it has answered.
    readonly property bool niri: !!Quickshell.env("NIRI_SOCKET")
    property var workspaces: null // id -> { output, is_active, active_window_id }
    property var named: ({}) // window id -> { title, app_id }

    function read(line: string): void {
        let e;
        try {
            e = JSON.parse(line);
        } catch (err) {
            return;
        }
        const w = Object.assign({}, workspaces), n = Object.assign({}, named);
        if (e.WorkspacesChanged) {
            const all = {};
            for (const s of e.WorkspacesChanged.workspaces)
                all[s.id] = s;
            workspaces = all;
        } else if (e.WorkspaceActivated && w[e.WorkspaceActivated.id]) {
            const to = w[e.WorkspaceActivated.id];
            for (const id in w)
                if (w[id].output === to.output)
                    w[id] = Object.assign({}, w[id], { is_active: w[id] === to });
            workspaces = w;
        } else if (e.WorkspaceActiveWindowChanged && w[e.WorkspaceActiveWindowChanged.workspace_id]) {
            const id = e.WorkspaceActiveWindowChanged.workspace_id;
            w[id] = Object.assign({}, w[id], { active_window_id: e.WorkspaceActiveWindowChanged.active_window_id });
            workspaces = w;
        } else if (e.WindowsChanged) {
            const all = {};
            for (const o of e.WindowsChanged.windows)
                all[o.id] = { title: o.title, app_id: o.app_id };
            named = all;
        } else if (e.WindowOpenedOrChanged) {
            const o = e.WindowOpenedOrChanged.window;
            if (n[o.id]?.title === o.title && n[o.id]?.app_id === o.app_id)
                return;
            n[o.id] = { title: o.title, app_id: o.app_id };
            named = n;
        } else if (e.WindowClosed) {
            delete n[e.WindowClosed.id];
            named = n;
        }
    }

    Process {
        running: desk.niri
        command: ["niri", "msg", "--json", "event-stream"]

        stdout: SplitParser {
            onRead: line => desk.read(line)
        }
    }

    // The window in front on the workspace in view, which is as much as niri tells apart
    function inView(screen: var): var {
        const s = Object.values(workspaces).find(s => s.is_active && s.output === screen?.name);
        const is = named[s?.active_window_id];
        return is ? windows.filter(w => w.appId === is.app_id && w.title === is.title && w.screens.includes(screen)).slice(0, 1) : [];
    }

    function placedOn(screen: var): var {
        if (niri && !workspaces)
            return null;
        return (niri ? inView(screen) : windows.filter(w => !w.minimized && w.screens.includes(screen))).map(w => ({
                    window: w,
                    appId: w.appId,
                    known: false,
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                    floating: false,
                    fullscreen: w.fullscreen,
                    z: 0
                }));
    }

    // Whether a window is on a screen. Also if there is no telling, so that it is never missing
    function isOn(window: var, screen: var): bool {
        return !window.screens?.length || window.screens.includes(screen);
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
        window.minimized = true;
    }

    function unhide(window: var, follow: bool): void {
        window.minimized = false;
        if (follow)
            window.activate();
    }

    Variants {
        id: probes

        model: Quickshell.screens

        PanelWindow {
            required property ShellScreen modelData

            screen: modelData
            color: "transparent"
            mask: Region {}
            anchors.left: true
            anchors.right: true
            anchors.top: true
            anchors.bottom: true
            exclusiveZone: 0
            WlrLayershell.layer: WlrLayer.Background
            WlrLayershell.namespace: "quickshell-dock-probe"
        }
    }
}
