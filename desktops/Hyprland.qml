import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland

// What the dock needs to know from the desktop it runs on. Each file in this folder answers the same
// questions for a different one; see Other.qml for the plainest.
//
// Windows are objects with appId, title, activate() and close(). A placed window says where one is on
// a screen: { window, x, y, width, height, z, floating }.
Scope {
    id: desk

    readonly property string name: "hyprland"
    readonly property bool canHide: true
    readonly property bool canArrange: true
    readonly property bool pictures: true // of windows
    readonly property var windows: ToplevelManager.toplevels.values
    readonly property var activeWindow: ToplevelManager.activeToplevel
    readonly property var focusedScreen: Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0]
    property var attention: [] // windows asking to be looked at

    onActiveWindowChanged: attention = attention.filter(w => w !== activeWindow && windows.includes(w))

    property bool watching: false // whether it matters that positions are kept up to date
    property bool near: false // whether the dock is out
    property var hiddenFrom: ({}) // window address -> workspace it was hidden from

    function monitorOf(screen: var): var {
        return Hyprland.monitors.values.find(m => m.name === screen?.name) ?? null;
    }

    function hypr(window: var): var {
        return Hyprland.toplevels.values.find(h => h.wayland === window) ?? null;
    }

    // Space taken by bars and frames: [left, top, right, bottom]
    function reservedOn(screen: var): var {
        return monitorOf(screen)?.lastIpcObject.reserved ?? [0, 0, 0, 0];
    }

    // Windows in view, or null if that isn't known yet
    function placedOn(screen: var): var {
        const m = monitorOf(screen);
        if (!m?.activeWorkspace)
            return null;
        const special = m.lastIpcObject.specialWorkspace?.name;
        const at = m.lastIpcObject;
        return Hyprland.toplevels.values.filter(t => t.workspace && (t.workspace === m.activeWorkspace || special && t.workspace.name === special)).map(t => {
            const ipc = t.lastIpcObject;
            return {
                window: t.wayland,
                appId: t.wayland?.appId ?? ipc.class ?? "",
                known: !!(ipc.at && ipc.size),
                x: (ipc.at?.[0] ?? 0) - (at.x ?? 0),
                y: (ipc.at?.[1] ?? 0) - (at.y ?? 0),
                width: ipc.size?.[0] ?? 0,
                height: ipc.size?.[1] ?? 0,
                floating: ipc.floating ?? false,
                fullscreen: ipc.fullscreen >= 2, // 1 is maximised, with the bars still showing
                // Floating windows over tiled ones, the latest used on top
                z: (t.workspace.name.startsWith("special") ? 200 : 0) + (ipc.floating ? 100 - (ipc.focusHistoryID ?? 0) : 0)
            };
        });
    }

    // Whether a window is on a screen. Also if there is no telling, so that it is never missing
    function isOn(window: var, screen: var): bool {
        const on = hypr(window)?.monitor?.name;
        return !on || on === screen.name;
    }

    // Something covers the whole screen that the dock should keep away from
    function covered(screen: var): bool {
        return !!monitorOf(screen)?.lastIpcObject.specialWorkspace?.name;
    }

    function refresh(): void {
        Hyprland.refreshToplevels();
    }

    function refreshScreens(): void {
        Hyprland.refreshMonitors();
    }

    // Hiding parks a window on a special workspace, since Hyprland has no minimise

    function isHidden(window: var): bool {
        return hypr(window)?.workspace?.name === "special:dock";
    }

    function move(address: string, workspace: string, follow: bool): void {
        if (Hyprland.usingLua)
            Hyprland.dispatch(`hl.dsp.window.move({ window = "address:0x${address}", workspace = "${workspace}", follow = ${follow} })`);
        else
            Hyprland.dispatch(`${follow ? "movetoworkspace" : "movetoworkspacesilent"} ${workspace},address:0x${address}`);
    }

    function hide(window: var): void {
        const h = hypr(window);
        if (!h || isHidden(window))
            return;
        hiddenFrom[h.address] = h.workspace?.id ?? 0;
        move(h.address, "special:dock", false);
    }

    function unhide(window: var, follow: bool): void {
        const address = hypr(window)?.address;
        if (!address)
            return;
        const from = hiddenFrom[address] ?? 0;
        // Special and unknown workspaces have ids below 1; use the current one for those
        move(address, String(from > 0 ? from : Hyprland.focusedWorkspace?.id ?? 1), follow);
        delete hiddenFrom[address];
    }

    function floats(window: var): bool {
        return hypr(window)?.lastIpcObject.floating ?? false;
    }

    // One of "left", "right", "fill", "next" (screen) and "tile". Tiled windows float to be put somewhere.
    // With `beside`, on the screen and workspace of that window
    function arrange(window: var, where: string, beside: var): void {
        const h = hypr(window);
        if (!h)
            return;
        if (isHidden(window))
            unhide(window, true);
        const lua = Hyprland.usingLua;
        const at = `address:0x${h.address}`;
        const screens = Quickshell.screens;
        const other = beside ? hypr(beside) : null;
        const here = Math.max(0, screens.findIndex(s => s.name === (other ?? h).monitor?.name));
        if (other?.workspace && other.workspace !== h.workspace)
            move(h.address, other.workspace.id > 0 ? String(other.workspace.id) : `name:${other.workspace.name}`, false);
        if (where === "next") {
            const to = monitorOf(screens[(here + 1) % screens.length]);
            if (to?.activeWorkspace)
                move(h.address, to.activeWorkspace.id > 0 ? String(to.activeWorkspace.id) : `name:${to.activeWorkspace.name}`, true);
            return;
        }
        if (h.lastIpcObject.fullscreen && !lua)
            Hyprland.dispatch(`focuswindow ${at}`); // the next only works on the window in use
        if (h.lastIpcObject.fullscreen)
            Hyprland.dispatch(lua ? `hl.dsp.window.fullscreen_state({ window = "${at}", internal = 0, client = 0, action = "set" })` : `fullscreenstate 0 0`);
        Hyprland.dispatch(lua ? `hl.dsp.window.float({ window = "${at}", action = "${where === "tile" ? "disable" : "enable"}" })` : `${where === "tile" ? "settiled" : "setfloating"} ${at}`);
        if (where !== "tile") {
            const s = screens[here];
            const gap = 10;
            const [l, t, r, b] = reservedOn(s);
            const all = s.width - l - r - gap * 2;
            const w = Math.floor(where === "fill" ? all : (all - gap) / 2);
            const tall = s.height - t - b - gap * 2;
            const x = s.x + l + gap + (where === "right" ? all - w : 0), y = s.y + t + gap;
            Hyprland.dispatch(lua ? `hl.dsp.window.resize({ window = "${at}", x = ${w}, y = ${tall} })` : `resizewindowpixel exact ${w} ${tall},${at}`);
            Hyprland.dispatch(lua ? `hl.dsp.window.move({ window = "${at}", x = ${x}, y = ${y} })` : `movewindowpixel exact ${x} ${y},${at}`);
        }
        Hyprland.dispatch(lua ? `hl.dsp.focus({ window = "${at}" })` : `focuswindow ${at}`);
        refresh();
    }

    Connections {
        target: Hyprland

        function onRawEvent(event: HyprlandEvent): void {
            if (event.name === "urgent") {
                const w = Hyprland.toplevels.values.find(t => t.address === event.data.trim())?.wayland;
                if (w && w !== desk.activeWindow && !desk.attention.includes(w))
                    desk.attention = [...desk.attention, w];
            } else if (event.name === "activespecial")
                Hyprland.refreshMonitors();
            else if (event.name === "configreloaded") { // a screen's scale may be another
                Hyprland.refreshMonitors();
                Hyprland.refreshToplevels();
            }
            else if (desk.watching && ["openwindow", "closewindow", "movewindowv2", "changefloatingmode", "fullscreen", "workspacev2", "moveworkspacev2"].includes(event.name))
                Hyprland.refreshToplevels();
        }
    }

    // A floating window can be dragged without Hyprland saying so
    Timer {
        interval: desk.near ? 600 : 3000
        repeat: true
        running: desk.watching && Hyprland.toplevels.values.some(t => t.workspace?.active && t.lastIpcObject.floating)
        onTriggered: Hyprland.refreshToplevels()
    }
}
