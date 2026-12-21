import QtQuick
import Quickshell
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

    function placedOn(screen: var): var {
        return windows.filter(w => !w.minimized && w.screens.includes(screen)).map(w => ({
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
