// Run inside KWin by lowdock-kwin, which replaces @BUS@ with its own address. Tells it what the
// window protocol leaves out: the space panels take on each screen, and which screen is in use.
function report() {
    const screens = workspace.screens.map(s => {
        const all = s.geometry;
        const free = workspace.clientArea(KWin.MaximizeArea, s, workspace.currentDesktop);
        return {
            name: s.name,
            x: all.x,
            y: all.y,
            reserved: [free.x - all.x, free.y - all.y, all.x + all.width - free.x - free.width, all.y + all.height - free.y - free.height]
        };
    });
    callDBus("@BUS@", "/lowdock", "org.lowdock.Bridge", "Screens", JSON.stringify({
        screens: screens,
        focused: workspace.activeScreen ? workspace.activeScreen.name : ""
    }));
}

workspace.windowActivated.connect(report);
workspace.screensChanged.connect(report);
workspace.currentDesktopChanged.connect(report);
workspace.windowAdded.connect(w => {
    if (w.dock)
        w.frameGeometryChanged.connect(report);
    report();
});
workspace.windowRemoved.connect(report);
workspace.windowList().filter(w => w.dock).forEach(w => w.frameGeometryChanged.connect(report));
report();
