//@ pragma DefaultEnv QS_NO_RELOAD_POPUP=1
pragma ComponentBehavior: Bound

// A dock for Hyprland, KDE Plasma and other Wayland desktops. Settings: ~/.config/lowdock/dock.json (applied on save).
// Colours come from Caelestia, matugen, pywal or dock.json; see "Settings and theme" below.
// Rest the pointer on the edge of the screen it is on (bottom, left or right) to reveal it; move away to hide it.
// See README.md for everything it does. add-app.py is the "Add an App" picker.

import QtQuick
import Qt.labs.folderlistmodel
import Quickshell
import Quickshell.Io
import Quickshell.Services.Mpris
import Quickshell.Wayland
import Quickshell.Widgets

ShellRoot {
    id: root

    property bool open: false
    property var edgeScreen: null // screen whose reveal strip the pointer is on
    readonly property bool atEdge: edgeScreen !== null
    readonly property string version: "1.6.0"
    property bool settingsOpen: false
    property bool startOpen: false
    readonly property bool panelOpen: settingsOpen || startOpen
    readonly property var used: finder.used // app id -> times opened, for the Start menu
    property bool keys: false // being used from the keyboard, after `lowdock keys`
    property string launching: ""
    property var dragOrder: null // pinned apps as they'd be if the dragged icon were dropped now
    property var badges: ({}) // app id -> unread count
    // The dock takes focus only for the keyboard or its settings. Some desktops then call no window
    // active, so keep to the last one meanwhile.
    readonly property var activeWindow: desk.activeWindow ?? (win.typing || giveBack.running ? lastActive : null)
    property var lastActive: null
    readonly property string home: Quickshell.env("HOME")
    readonly property string configDir: `${Quickshell.env("XDG_CONFIG_HOME") || home + "/.config"}/lowdock`
    readonly property string trashDir: `${Quickshell.env("XDG_DATA_HOME") || home + "/.local/share"}/Trash`

    // The desktop this runs on; see desktops/
    readonly property var desk: deskLoader.item ?? noDesk

    Connections {
        target: root.desk

        function onActiveWindowChanged(): void {
            if (root.desk.activeWindow || !win.typing && !giveBack.running)
                root.lastActive = root.desk.activeWindow;
        }
    }

    // Until that has loaded
    QtObject {
        id: noDesk

        readonly property string name: ""
        readonly property bool pictures: false
        readonly property bool canHide: false
        readonly property bool canArrange: false
        readonly property var windows: []
        readonly property var activeWindow: null
        readonly property var focusedScreen: Quickshell.screens[0]
        readonly property var attention: []
        property bool watching

        signal pictured(id: string, path: string)

        function reservedOn(screen: var): var {
            return [0, 0, 0, 0];
        }

        function placedOn(screen: var): var {
            return null;
        }

        function covered(screen: var): bool {
            return true;
        }

        function refresh(): void {}

        function refreshScreens(): void {}
    }

    LazyLoader {
        id: deskLoader

        active: true
        source: `desktops/${Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE") ? "Hyprland" : /KDE/i.test(Quickshell.env("XDG_CURRENT_DESKTOP") ?? "") ? "Plasma" : "Other"}.qml`
    }

    Binding {
        target: root.desk
        property: "watching"
        value: root.open && config.glass || !config.autoHide || config.showOnEmpty
    }

    Binding {
        target: root.desk
        property: "near"
        value: root.open
        when: root.desk.name === "hyprland"
    }

    Binding {
        target: root.desk
        property: "position"
        value: config.position
        when: root.desk.name === "other"
    }

    // ---- Windows and slots ----

    readonly property var windowsByApp: {
        DesktopEntries.applications.values.length; // re-evaluate when entries (re)load
        const map = {};
        for (const t of desk.windows) {
            if (!t.appId || config.ignored.includes(t.appId))
                continue;
            const id = DesktopEntries.heuristicLookup(t.appId)?.id ?? t.appId;
            map[id] = [...(map[id] ?? []), t];
        }
        return map;
    }

    // What the dock shows, left to right: pinned apps, other running apps, then folders ("@/path")
    // and the Trash ("@trash"). Ids starting with "|" are dividers, "&media" is what's playing, "&search" opens search, and
    // while searching there are answers ("=42") and web searches ("?words").
    readonly property list<string> slots: {
        if (finder.query)
            return finder.results;
        const pinned = dragOrder ?? config.pinned.filter(id => entryFor(id) || windowsByApp[id]);
        const running = Object.keys(windowsByApp).filter(id => !pinned.includes(id));
        const places = config.folders.map(f => "@" + f.replace(/^~(?=\/|$)/, home));
        places.push(...drives.ids);
        if (config.trash)
            places.push("@trash");
        if (config.media && player)
            places.unshift("&media");
        if (timers.running)
            places.unshift("&timer");
        if (config.search)
            places.unshift("&search");
        const apps = [...(config.start ? ["&start"] : []), ...pinned, ...(running.length && pinned.length ? ["|"] : []), ...running];
        return [...apps, ...(apps.length && places.length ? ["|places"] : []), ...places];
    }

    function isDivider(id: string): bool {
        return id.startsWith("|");
    }

    function isPlace(id: string): bool {
        return id.startsWith("@");
    }

    function nameOf(id: string): string {
        if (id === "&search")
            return "Search";
        if (id === "&start")
            return "Start";
        if (id === "&media")
            return player?.trackTitle || player?.identity || "";
        if (id[0] === "!")
            return finder.sayAction(id);
        if (id === "&timer")
            return timers.left > 0 ? `${timers.say(timers.left)} left` : "Time's up";
        if (id[0] === "=")
            return `${id.slice(1)}  \u2014  Enter copies it`;
        if (id[0] === "?")
            return `Search the web for \u201c${id.slice(1)}\u201d`;
        if (id[0] === "%")
            return id.split("/").pop();
        if (id[0] === "^")
            return drives.busy[id] ? `Ejecting ${drives.all[id]?.name}\u2026` : drives.all[id]?.name ?? "";
        if (id === "@trash")
            return "Trash";
        return isPlace(id) ? id.split("/").pop() || "/" : entryFor(id)?.name ?? id;
    }

    function isPicture(name: string): bool {
        return /\.(png|jpe?g|webp|gif|bmp|svg)$/i.test(name);
    }

    function fileIcon(name: string): string {
        if (isPicture(name))
            return "image-x-generic";
        if (/\.(mp4|mkv|webm|mov|avi)$/i.test(name))
            return "video-x-generic";
        if (/\.(mp3|flac|ogg|opus|wav|m4a)$/i.test(name))
            return "audio-x-generic";
        if (/\.(zip|gz|xz|zst|bz2|tar|7z|rar|deb|rpm)$/i.test(name))
            return "package-x-generic";
        return /\.pdf$/i.test(name) ? "application-pdf" : "text-x-generic";
    }

    function iconOf(id: string): string {
        if (id[0] === "!" || id === "&timer")
            return Quickshell.iconPath(finder.actionIcon(id), "preferences-system");
        if (id === "&search")
            return Quickshell.iconPath("system-search", "edit-find");
        if (id === "&start")
            return Qt.resolvedUrl("start.svg").toString();
        if (id === "&media")
            return player?.trackArtUrl || Quickshell.iconPath(DesktopEntries.heuristicLookup(player?.desktopEntry || player?.identity || "")?.icon ?? "multimedia-player", "audio-x-generic");
        if (id[0] === "=")
            return Quickshell.iconPath("accessories-calculator", "application-x-executable");
        if (id[0] === "?")
            return Quickshell.iconPath("system-search", "web-browser");
        if (id[0] === "%")
            return isPicture(id) ? fileUrl(id.slice(1)) : Quickshell.iconPath(fileIcon(id), "text-x-generic");
        if (id[0] === "^")
            return Quickshell.iconPath("drive-removable-media", "drive-harddisk");
        if (id === "@trash")
            return Qt.resolvedUrl(trashFiles.count ? "trash-full.svg" : "trash.svg").toString();
        if (isPlace(id))
            return Quickshell.iconPath(/download/i.test(nameOf(id)) ? "folder-download" : "folder", "folder");
        return Quickshell.iconPath(entryFor(id)?.icon ?? id, "application-x-executable");
    }

    // Entries load asynchronously; touching `applications` makes callers update once they arrive
    function entryFor(id: string): DesktopEntry {
        DesktopEntries.applications.values.length;
        return DesktopEntries.byId(id);
    }

    // ---- Search, sound and what's playing ----

    Drives {
        id: drives

        on: config.drives
        onOpened: path => root.openFolder(root.fileUrl(path))
    }

    Search {
        id: finder

        shell: root
        lookForFiles: config.searchFiles
        onQueryChanged: win.select(0)
        onResultsChanged: if (query) win.select(0)
        onTimed: seconds => timers.start(seconds)
    }

    onKeysChanged: {
        finder.query = "";
        if (keys)
            finder.look();
        else
            finder.files = []; // up to 30,000 names, listed again next time
    }

    // A countdown started from the search
    QtObject {
        id: timers

        property real ends: 0
        property real length: 1
        property int left: 0
        property bool running: false

        function start(seconds: int): void {
            length = seconds;
            left = seconds;
            ends = Date.now() + seconds * 1000;
            running = true;
        }

        function stop(): void {
            running = false;
        }

        function say(s: int): string {
            const two = n => String(n).padStart(2, "0");
            return s >= 3600 ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
        }
    }

    Timer {
        // Out of sight, only its end matters
        interval: root.open ? 250 : Math.max(50, timers.ends - Date.now())
        repeat: true
        running: timers.running && timers.left > 0
        onTriggered: {
            timers.left = Math.max(0, Math.ceil((timers.ends - Date.now()) / 1000));
            if (timers.left)
                return;
            Quickshell.execDetached(["notify-send", "-a", "lowdock", "-i", "alarm-symbolic", "Time's up", `Your ${timers.say(timers.length)} timer has finished`]);
            if (!root.open) {
                peek.restart();
                root.show(root.desk.focusedScreen);
            }
        }
    }

    // How often each app has been opened from the dock, so the usual ones come first
    FileView {
        id: usedFile

        path: `${Quickshell.env("XDG_STATE_HOME") || root.home + "/.local/state"}/lowdock/used.json`
        blockLoading: true
        printErrors: false
        onLoaded: {
            try {
                finder.used = JSON.parse(text());
            } catch (e) {
                console.warn("Ignoring unreadable used.json:", e);
            }
        }
    }

    Process {
        id: usedFolder

        command: ["mkdir", "-p", usedFile.path.replace(/\/[^/]*$/, "")]
        onExited: usedFile.setText(JSON.stringify(finder.used))
    }

    Sounds {
        id: sounds

        shell: root
        active: (config.sounds || config.visualizer && win.previewId !== "") && root.open
    }

    // The one playing, or else the one that last was
    property var lastPlayer: null
    readonly property var player: {
        const all = Mpris.players.values.filter(p => p.trackTitle);
        return all.find(p => p.isPlaying) ?? (all.includes(lastPlayer) ? lastPlayer : null) ?? all[0] ?? null;
    }
    onPlayerChanged: if (player?.isPlaying) lastPlayer = player

    function appOfPlayer(p: var): string {
        return DesktopEntries.heuristicLookup(p?.desktopEntry || p?.identity || "")?.id ?? "";
    }

    // What an app plays, or has paused. A browser can have more than one.
    function playerOf(id: string): var {
        const its = Mpris.players.values.filter(p => p.canTogglePlaying && appOfPlayer(p) === id);
        return its.find(p => p.isPlaying) ?? its[0] ?? null;
    }

    // Players say how far they have got only when asked
    Timer {
        interval: 3000
        repeat: true
        triggeredOnStart: true
        running: root.open && config.media && (root.player?.isPlaying ?? false)
        onTriggered: root.player?.positionChanged()
    }

    // Apps that want to be looked at
    readonly property var wanting: {
        const ids = desk.attention.map(w => Object.keys(windowsByApp).find(id => windowsByApp[id].includes(w)));
        if (timers.running && !timers.left)
            ids.push("&timer");
        for (const id in badges)
            if (badges[id].urgent)
                ids.push(id);
        return ids.filter(id => id);
    }

    // A hidden dock comes up for a moment to say so, but not over something full screen
    onWantingChanged: {
        const news = wanting.filter(id => !toldOf.includes(id));
        toldOf = wanting;
        if (news.length && !open && config.attention && !desk.placedOn(desk.focusedScreen)?.some(p => p.fullscreen)) {
            peek.restart();
            show(desk.focusedScreen);
        }
    }
    property var toldOf: []

    Timer {
        id: peek

        interval: 2600
    }

    function show(screen: ShellScreen): void {
        win.screen = screen;
        shownOn = screen;
        win.hovering = false;
        win.closePopup();
        closeTimer.stop();
        launching = "";
        win.shoot();
        settleShot.restart();
        if (config.glass)
            desk.refresh();
        open = true;
    }

    function hide(): void {
        settingsOpen = false;
        startOpen = false;
        keys = false;
        summoned = false;
        if (!config.autoHide || resting) {
            win.closePopup();
            launching = "";
            return;
        }
        if (restScreen) {
            show(restScreen);
            return;
        }
        // If the pointer is still here (an app was clicked), don't pop straight back up
        if (win.hovering || atEdge)
            cooldown.restart();
        open = false;
    }

    // Whether a window in view on a screen is where the dock goes. Ignored apps don't count: some keep an
    // invisible window around.
    function blocked(screen: var): bool {
        const placed = desk.covered(screen) ? null : desk.placedOn(screen);
        if (!placed)
            return true;
        const r = desk.reservedOn(screen);
        const deep = r[win.edge] + 8 + win.pillHeight;
        const long = win.rowWidth + win.pad * 2;
        const w = screen.width, h = screen.height;
        const x = win.edge === 0 ? 0 : win.edge === 2 ? w - deep : (w + r[0] - r[2] - long) / 2;
        const y = win.sideways ? (h + r[1] - r[3] - long) / 2 : h - deep;
        const right = x + (win.sideways ? deep : long), bottom = y + (win.sideways ? long : deep);
        return placed.some(p => !config.ignored.includes(p.appId) && (!p.known || p.fullscreen || p.x < right && p.x + p.width > x && p.y < bottom && p.y + p.height > y));
    }

    // A screen where nothing is in the dock's way, so it stays out
    readonly property ShellScreen restScreen: {
        if (!config.autoHide || !config.showOnEmpty)
            return null;
        const free = Quickshell.screens.filter(s => !blocked(s));
        return free.find(s => open && s === win.screen) ?? free.find(s => s === desk.focusedScreen) ?? free[0] ?? null;
    }
    readonly property bool resting: open && restScreen !== null && win.screen === restScreen

    // Out with nobody using it: at rest, or with hiding off. Not in front of a fullscreen window, or where
    // there is no telling.
    readonly property bool settled: config.autoHide ? resting : open && !(fullscreenOn(win.screen) ?? true)

    // Brought out in front of a fullscreen window by holding the pointer at the edge, with hiding off
    property bool summoned: false
    property ShellScreen shownOn: null // the dock's own can't be used to say whether it is visible

    // Null if there is no telling
    function fullscreenOn(screen: var): var {
        return desk.placedOn(screen)?.some(p => p.fullscreen) ?? null;
    }

    Timer {
        interval: 300 // not for a workspace that is only passed through
        running: root.restScreen !== null && !root.open
        onTriggered: root.show(root.restScreen)
    }

    // Space reserved by bars and frames: [left, top, right, bottom]
    function reservedOn(screen: ShellScreen): var {
        return desk.reservedOn(screen);
    }

    Component.onCompleted: {
        if (!config.autoHide)
            show(focusedScreen());
    }

    // The dock's screen was unplugged
    Connections {
        target: Quickshell

        function onScreensChanged(): void {
            settleTimer.restart();
            root.edgeScreen = null;
            const screens = Quickshell.screens;
            if (!screens.length || screens.includes(win.screen))
                return;
            root.open = false;
            root.keys = false;
            root.settingsOpen = false;
            root.startOpen = false;
            root.summoned = false;
            win.closePopup();
            win.screen = screens[0];
            if (!config.autoHide)
                root.show(screens[0]);
        }
    }

    // By now the bar has reserved its space, if we started together at login
    Timer {
        id: settleTimer

        interval: 2000
        running: true
        onTriggered: {
            root.desk.refreshScreens();
            root.desk.refresh(); // where windows are changes with the screens
        }
    }

    // ---- Actions ----

    function activate(id: string, newWindow: bool): void {
        if (id === "&search") {
            toggleKeys();
            return;
        }
        if (id === "&start") {
            toggleStart();
            return;
        }
        if (id === "&timer") {
            timers.stop();
            return;
        }
        if (id[0] === "!") {
            if (finder.act(id))
                hide();
            return;
        }
        if (id === "&media") {
            player?.togglePlaying();
            return;
        }
        if (id[0] === "=") {
            Quickshell.clipboardText = id.slice(1);
            hide();
            return;
        }
        if (id[0] === "?") {
            Quickshell.execDetached(["xdg-open", "https://duckduckgo.com/?q=" + encodeURIComponent(id.slice(1))]);
            hide();
            return;
        }
        if (id[0] === "%") {
            const path = id.slice(1);
            // With Shift+Enter or the middle button, the folder it is in
            Quickshell.execDetached(["xdg-open", newWindow ? path.slice(0, path.lastIndexOf("/")) || "/" : path]);
            hide();
            return;
        }
        if (id[0] === "^") {
            drives.open(id);
            hide();
            return;
        }
        const titled = finder.query ? finder.titled(id) : null;
        if (id === "@trash") {
            openFolder("trash:///");
            return;
        }
        if (isPlace(id)) {
            win.openStack(id.slice(1));
            return;
        }

        if (keys && entryFor(id))
            count(id);
        const windows = windowsByApp[id] ?? [];
        if (titled && !newWindow) {
            focusWindow(titled);
            return;
        }
        if (windows.length && !newWindow) {
            for (const w of windows.slice(1))
                if (isHidden(w))
                    unhide(w, false);
            // Clicking the app you're already in moves to its next window
            focusWindow(windows[(windows.indexOf(activeWindow) + 1) % windows.length]);
            return;
        }

        if (!entryFor(id))
            return;
        keys = false;
        win.chosen = true;
        launch(id);
        launching = id;
        closeTimer.restart();
    }

    function count(id: string): void {
        finder.opened(id);
        usedFolder.running = true;
    }

    function startTimer(seconds: int): void {
        timers.start(seconds);
    }

    // Scrolling on an icon goes through the app's windows, and on what's playing changes the volume
    function scroll(id: string, step: int): void {
        if (id === "&media") {
            if (player?.volumeSupported)
                player.volume = Math.max(0, Math.min(1, player.volume - step * 0.05));
            return;
        }
        const windows = (windowsByApp[id] ?? []).filter(w => !isHidden(w));
        if (windows.length)
            windows[((windows.indexOf(activeWindow) + step) % windows.length + windows.length) % windows.length].activate();
    }

    function focusWindow(window: var): void {
        focusTimer.target = window;
        focusTimer.interval = open ? 300 : 1;
        win.chosen = true;
        hide();
        focusTimer.restart();
    }

    function launch(id: string): void {
        const entry = entryFor(id);
        if (!entry)
            return;
        if (entry.runInTerminal)
            Quickshell.execDetached({
                command: [config.terminal, "-e", ...entry.command],
                workingDirectory: entry.workingDirectory
            });
        else
            entry.execute();
    }

    function isHidden(window: var): bool {
        return desk.isHidden(window);
    }

    function hideApp(id: string): void {
        for (const w of windowsByApp[id] ?? [])
            if (!isHidden(w))
                desk.hide(w);
        hide();
    }

    function unhide(window: var, follow: bool): void {
        desk.unhide(window, follow);
    }

    function fileUrl(path: string): string {
        return "file://" + path.split("/").map(encodeURIComponent).join("/");
    }

    // Ask for the file manager itself: the default app for folders is often an editor
    function openFolder(url: string): void {
        Quickshell.execDetached(["sh", "-c", 'gdbus call --session --dest org.freedesktop.FileManager1 --object-path /org/freedesktop/FileManager1 --method org.freedesktop.FileManager1.ShowFolders "[\'$1\']" "" || xdg-open "$1"', "sh", url.replace(/'/g, "%27")]);
        hide();
    }

    // Files dropped on an icon: bin them, move them into the folder, or open them with the app
    function dropOn(id: string, urls: var): void {
        const files = urls.map(u => String(u)).filter(u => u.startsWith("file://"));
        // A name that isn't UTF-8 can't be turned into a path here; the bin takes the address itself
        const paths = [];
        for (const u of files) {
            try {
                paths.push(decodeURIComponent(u.slice(7)));
            } catch (e) {
                console.warn("Ignoring a dropped file with an unreadable name:", u);
            }
        }
        if (!files.length || isDivider(id) || /^[&=?!%^]/.test(id))
            return;
        if (id === "@trash")
            Quickshell.execDetached(["gio", "trash", "--", ...files]);
        else if (isPlace(id) && paths.length)
            Quickshell.execDetached(["mv", "-n", "-t", id.slice(1), "--", ...paths]);
        else if (entryFor(id))
            Quickshell.execDetached(["gtk-launch", id, ...files]);
        hide();
    }

    function focusedScreen(): ShellScreen {
        return desk.focusedScreen;
    }

    function toggleStart(): void {
        if (startOpen) {
            hide();
            return;
        }
        keys = false;
        settingsOpen = false;
        if (!open || win.screen !== focusedScreen() && !win.hovering)
            show(focusedScreen());
        win.closePopup();
        startOpen = true;
    }

    function openSettings(): void {
        keys = false;
        startOpen = false;
        if (!open)
            show(focusedScreen());
        settingsOpen = true;
    }

    // The shortcut opens the dock on the active app, or closes it again
    function toggleKeys(): void {
        if (keys) {
            hide();
            return;
        }
        if (!open || win.screen !== focusedScreen())
            show(focusedScreen());
        win.closePopup();
        settingsOpen = false;
        startOpen = false;
        keys = true;
        const active = slots.findIndex(id => windowsByApp[id]?.includes(activeWindow));
        win.select(active >= 0 ? active : win.nextSlot(-1, 1));
    }

    // Solid, see-through or liquid glass
    function setLook(look: int): void {
        set("glass", look === 2);
        set("opacity", [1, 0.65, null][look]);
    }

    function usePreset(p: var): void {
        set("colors", { surface: p.surface, raised: p.raised, text: p.text, muted: p.muted, line: p.line, accent: p.accent });
    }

    // Stays open, so colours can be tried one after another. Takes the opacity because config still
    // reads back the old one just after it is set to null.
    function colourMenu(opacity: var): var {
        const again = alpha => {
            win.menuRows = colourMenu(alpha);
            return true;
        };
        const current = config.colors.surface ?? "";
        const seeThrough = !config.glass && (opacity ?? theme.caelestiaAlpha) < 1;
        return [
            {
                text: "Follow My Theme",
                checked: !Object.keys(config.colors).length,
                run: () => {
                    set("colors", {});
                    if (!config.glass)
                        set("opacity", null);
                    return again(null);
                }
            },
            {},
            ...theme.presets.map(p => ({
                        text: p.name,
                        swatch: p.swatch ?? p.accent,
                        checked: current === p.surface,
                        run: () => {
                            usePreset(p);
                            return again(opacity);
                        }
                    })),
            {},
            {
                text: "See-Through",
                checked: seeThrough,
                run: () => {
                    setLook(seeThrough ? 0 : 1);
                    return again(seeThrough ? 1 : 0.65);
                }
            },
            {
                text: "Liquid Glass",
                checked: config.glass,
                run: () => {
                    const look = config.glass ? 0 : 2;
                    setLook(look);
                    return again(look ? null : 1);
                }
            },
            { text: "Choose My Own\u2026", run: () => openSettings() }
        ];
    }

    // Where the app's windows could go: the one in use, or the latest, and the first two side by side
    function moveMenu(id: string): var {
        const windows = windowsByApp[id] ?? [];
        const w = windows.find(o => o === lastActive) ?? windows[0];
        const row = (text, where) => ({
                    text: text,
                    run: () => {
                        desk.arrange(w, where);
                        hide();
                    }
                });
        const pair = () => {
            desk.arrange(windows[0], "left");
            desk.arrange(windows[1], "right", windows[0]);
            hide();
        };
        return [
            row("Left Half", "left"),
            row("Right Half", "right"),
            row("Fill the Screen", "fill"),
            ...windows.length > 1 ? [{}, { text: "Two Side by Side", run: pair }] : [],
            ...Quickshell.screens.length > 1 ? [{}, row("Next Screen", "next")] : [],
            ...desk.floats?.(w) ? [{}, row("Back Among the Others", "tile")] : []
        ];
    }

    // Signs for menu rows that are always the same. The icon theme may not have the first
    function signsOf(text: string): var {
        const t = (text ?? "").replace("\u2026", "").replace(/^Update to lowdock .*/, "Update");
        // Breeze has other names for these, and fills in a coloured icon for the usual ones, which is a plain square in one colour
        const breeze = desk.name === "plasma" && { "Colors": ["color-management-symbolic"] }[t] || [];
        return [...breeze, ...(({
                "Open": ["document-open-symbolic"],
                "New Window": ["window-new-symbolic", "list-add-symbolic"],
                "Add an App": ["list-add-symbolic"],
                "Keep in Dock": ["view-pin-symbolic", "pin-symbolic", "starred-symbolic"],
                "Remove from Dock": ["window-unpin-symbolic", "list-remove-symbolic"],
                "Open at Login": ["system-run-symbolic"],
                "Never Show in Dock": ["view-hidden-symbolic", "action-unavailable-symbolic"],
                "Move Window": ["view-dual-symbolic", "view-split-left-right-symbolic"],
                "Hide": ["window-minimize-symbolic"],
                "Show": ["window-restore-symbolic"],
                "Quit": ["window-close-symbolic", "application-exit-symbolic"],
                "Mute": ["audio-volume-muted-symbolic"],
                "Colors": ["preferences-color-symbolic", "color-select-symbolic", "applications-graphics-symbolic"],
                "Dock Settings": ["preferences-system-symbolic", "configure-symbolic"],
                "Eject": ["media-eject-symbolic"],
                "Update": ["system-software-update-symbolic", "update-none-symbolic", "folder-download-symbolic"],
                "Empty Trash": ["user-trash-full-symbolic", "edit-delete-symbolic"],
                "Show in Folder": ["folder-open-symbolic", "folder-symbolic"],
                "Copy Path": ["edit-copy-symbolic"],
                "Copy": ["edit-copy-symbolic"],
                "Search": ["system-search-symbolic", "edit-find-symbolic"],
                "Play": ["media-playback-start-symbolic"],
                "Pause": ["media-playback-pause-symbolic"],
                "Next": ["media-skip-forward-symbolic"],
                "Previous": ["media-skip-backward-symbolic"]
            })[t] ?? (/^Quit \(\d+ windows\)$/.test(t) ? ["window-close-symbolic", "application-exit-symbolic"] : []))];
    }

    // Menu rows: { text, run, checked?, swatch? }, or {} for a divider. `run` returns true to keep the menu
    // open. Built once per opening, so a window changing its title can't shuffle the menu under the
    // pointer.
    // The system monitors that are installed, the desktop's own first, and otherwise what says it is one
    function monitors(): var {
        const known = ["org.kde.plasma-systemmonitor", "org.gnome.SystemMonitor", "gnome-system-monitor", "io.missioncenter.MissionCenter", "net.nokyan.Resources", "org.kde.ksysguard", "xfce4-taskmanager", "mate-system-monitor", "qps", "btop", "htop", "bottom"];
        const all = DesktopEntries.applications.values.filter(e => !e.noDisplay && (known.includes(e.id) || (e.categories ?? []).includes("Monitor")));
        const place = e => known.includes(e.id) ? known.indexOf(e.id) : known.length;
        return all.sort((a, b) => place(a) - place(b)).slice(0, 3).map(e => ({
                    text: e.name,
                    signs: [...(desk.name === "plasma" ? ["view-statistics-symbolic"] : []), "utilities-system-monitor-symbolic", "org.gnome.SystemMonitor-symbolic", "view-statistics-symbolic"],
                    run: () => {
                        launch(e.id);
                        hide();
                    }
                }));
    }

    function menuFor(id: string): var {
        const add = { text: "Add an App\u2026", run: () => addApp() };
        if (!id || isDivider(id))
            return [
                ...updates.rows,
                add,
                ...monitors(),
                {},
                { text: config.autoHide ? "Turn Hiding Off" : "Turn Hiding On", run: () => set("autoHide", !config.autoHide) },
                { text: config.magnify ? "Turn Magnification Off" : "Turn Magnification On", run: () => set("magnify", !config.magnify) },
                { text: config.previews ? "Turn Window Previews Off" : "Turn Window Previews On", run: () => set("previews", !config.previews) },
                {},
                {
                    text: "Colors\u2026",
                    run: () => {
                        win.menuRows = colourMenu(config.opacity);
                        return true;
                    }
                },
                { text: "Dock Settings\u2026", run: () => openSettings() }
            ];

        if (id === "&timer")
            return [{ text: "Stop the Timer", run: () => timers.stop() }, { text: "One More Minute", run: () => timers.start(Math.max(0, timers.left) + 60) }];
        if (id[0] === "!")
            return [{ text: nameOf(id), run: () => activate(id, false) }];
        if (id[0] === "^")
            return [
                { text: "Open", run: () => activate(id, false) },
                { text: "Eject", run: () => drives.eject(id) },
                {},
                { text: "Don't Show Drives", run: () => set("drives", false) }
            ];
        if (id[0] === "%")
            return [
                { text: "Open", run: () => activate(id, false) },
                { text: "Show in Folder", run: () => activate(id, true) },
                { text: "Copy Path", run: () => { Quickshell.clipboardText = id.slice(1); hide(); } }
            ];
        if (id === "&start")
            return [
                { text: startOpen ? "Close" : "Open", run: () => toggleStart() },
                ...monitors(),
                ...updates.rows.slice(0, 1),
                { text: "Dock Settings\u2026", run: () => openSettings() },
                { text: "Remove from Dock", run: () => set("start", false) }
            ];
        if (id === "&search")
            return [
                { text: "Search", run: () => toggleKeys() },
                { text: "Remove from Dock", run: () => set("search", false) }
            ];
        if (id === "&media")
            return [
                { text: player?.isPlaying ? "Pause" : "Play", run: () => player?.togglePlaying() },
                { text: "Next", run: () => player?.next() },
                { text: "Previous", run: () => player?.previous() },
                {},
                { text: `Go to ${player?.identity ?? "Player"}`, run: () => raisePlayer() },
                { text: "Remove from Dock", run: () => set("media", false) }
            ];
        if (id[0] === "=" || id[0] === "?")
            return [{ text: id[0] === "=" ? "Copy" : "Search", run: () => activate(id, false) }];

        if (id === "@trash") {
            const n = trashFiles.count;
            const rows = [{ text: "Open", run: () => openFolder("trash:///") }];
            if (n)
                rows.push({
                    text: "Empty Trash\u2026",
                    run: () => {
                        win.menuRows = [
                            { text: `Permanently delete ${n} item${n === 1 ? "" : "s"}`, run: () => Quickshell.execDetached(["gio", "trash", "--empty"]) },
                            { text: "Cancel", run: () => {} }
                        ];
                        return true;
                    }
                });
            return rows;
        }

        if (isPlace(id))
            return [
                { text: `Open \u201c${nameOf(id)}\u201d`, run: () => openFolder(fileUrl(id.slice(1))) },
                {},
                { text: "Remove from Dock", run: () => set("folders", config.folders.filter(f => f.replace(/^~(?=\/|$)/, home) !== id.slice(1))) }
            ];

        const entry = entryFor(id);
        const windows = windowsByApp[id] ?? [];
        const rows = windows.slice(0, 10).map(w => ({
                    text: w.title || entry?.name || id,
                    checked: w === activeWindow,
                    run: () => focusWindow(w)
                }));
        if (rows.length)
            rows.push({});

        const actions = entry ? [...entry.actions] : [];
        if (entry && !windows.length)
            rows.push({ text: "Open", run: () => activate(id, true) });
        else if (entry && !actions.some(a => /new.*window/i.test(a.name)))
            rows.push({ text: "New Window", run: () => activate(id, true) });
        for (const a of actions)
            rows.push({
                text: a.name,
                run: () => {
                    a.execute();
                    hide();
                }
            });
        if (entry)
            rows.push({});

        if (sounds.byApp[id])
            rows.push({ text: "Mute", checked: sounds.muted(id), run: () => sounds.toggle(id) }, {});

        rows.push({ text: config.pinned.includes(id) ? "Remove from Dock" : "Keep in Dock", run: () => togglePin(id) });
        if (entry)
            rows.push({ text: "Open at Login", checked: config.openAtLogin.includes(id), run: () => toggleLogin(id) });
        rows.push(add);
        if (windows.length)
            rows.push({
                text: "Never Show in Dock",
                run: () => {
                    set("pinned", config.pinned.filter(p => p !== id));
                    set("ignored", [...config.ignored, ...new Set(windows.map(w => w.appId))]);
                }
            });

        if (windows.length)
            rows.push({}, ...!desk.canArrange ? [] : [{
                    text: "Move Window\u2026",
                    run: () => {
                        win.menuRows = moveMenu(id);
                        return true;
                    }
                }], ...!desk.canHide ? [] : [windows.every(isHidden) ? { text: "Show", run: () => activate(id, false) } : { text: "Hide", run: () => hideApp(id) }], {
                text: windows.length > 1 ? `Quit (${windows.length} windows)` : "Quit",
                run: () => {
                    for (const w of [...(windowsByApp[id] ?? [])])
                        w.close();
                    hide();
                }
            });
        return rows;
    }

    function raisePlayer(): void {
        const id = appOfPlayer(player);
        if (windowsByApp[id]?.length) {
            focusWindow(windowsByApp[id][0]);
            return;
        }
        if (player?.canRaise)
            player.raise();
        hide();
    }

    function set(key: string, value: var): void {
        config[key] = value;
        save();
    }

    function save(): void {
        if (configFile.broken)
            keepBroken.running = true;
        else
            configFile.writeAdapter();
    }

    // A dock.json with a slip in it can't be read, and would be lost if settings were saved over it
    Process {
        id: keepBroken

        command: ["cp", "--backup=numbered", "--", configFile.path, configFile.path + ".bad"]
        onExited: code => {
            if (code !== 0)
                return;
            configFile.broken = false;
            configFile.writeAdapter();
        }
    }

    function toggleLogin(id: string): void {
        set("openAtLogin", config.openAtLogin.includes(id) ? config.openAtLogin.filter(p => p !== id) : [...config.openAtLogin, id]);
    }

    // Called once by Hyprland at login (see `enable` in lowdock), not whenever the dock restarts
    IpcHandler {
        function login(): void {
            loginTimer.start();
        }

        function settings(): void {
            root.openSettings();
        }

        function keys(): void {
            root.toggleKeys();
        }

        function menu(): void {
            root.toggleStart();
        }

        // For scripts that change the wallpaper, as the glass keeps a picture of it
        function refresh(): void {
            wallpaperTimer.restart();
        }

        // The first app is 1. Folders, the trash and the like aren't counted
        function app(n: int): void {
            const id = root.slots.filter(s => !root.isDivider(s) && !/^[@&=?!%^]/.test(s))[n - 1];
            if (id)
                root.activate(id, false);
        }

        target: "dock"
    }

    // Whether there is a newer version. `lowdock newest` asks GitHub at most once a day, and nothing is fetched
    // or changed until someone chooses it in the menu
    QtObject {
        id: updates

        property string newest: ""
        property bool working: false
        readonly property bool newer: {
            const a = newest.split(".").map(Number), b = root.version.split(".").map(Number);
            const i = a.findIndex((n, i) => n !== b[i]);
            return config.updates && /^\d+\.\d+\.\d+$/.test(newest) && i >= 0 && a[i] > b[i];
        }
        readonly property var rows: !newer ? [] : [working ? { text: "Updating lowdock\u2026", run: () => {} } : { text: `Update to lowdock ${newest}`, run: () => go() }, {}]

        // The package asks for the password, so that happens in a terminal. A clone needs neither
        function go(): void {
            working = true;
            workingTimer.restart();
            Quickshell.execDetached(["sh", "-c", `c=$1/lowdock; [ -x "$c" ] || c=lowdock
if [ -e "$1/.git" ]; then said=$("$c" update 2>&1) || notify-send -a lowdock -- "lowdock couldn't be updated" "$said"
else exec "$2" -e sh -c '"$1" update; printf "\nPress Enter to close this. "; read -r _' sh "$c"; fi`, "sh", Quickshell.shellDir, config.terminal]);
            hide();
        }
    }

    Timer {
        id: workingTimer

        interval: 60000
        onTriggered: updates.working = false
    }

    Timer {
        property bool first: true

        interval: first ? 20000 : 6 * 3600 * 1000
        repeat: true
        running: config.updates
        onTriggered: {
            first = false;
            asking.running = true;
        }
    }

    Process {
        id: asking

        command: ["sh", "-c", 'c=$1/lowdock; [ -x "$c" ] || c=lowdock; exec "$c" newest', "sh", Quickshell.shellDir]

        stdout: StdioCollector {
            onStreamFinished: updates.newest = text.trim()
        }
    }

    Timer {
        id: loginTimer

        interval: 500
        repeat: true
        onTriggered: {
            if (!DesktopEntries.applications.values.length)
                return;
            stop();
            for (const id of config.openAtLogin)
                if (!root.windowsByApp[id])
                    root.launch(id);
        }
    }

    function addApp(): void {
        const apps = DesktopEntries.applications.values.filter(e => !e.noDisplay && !config.pinned.includes(e.id));
        picker.command = ["python3", `${Quickshell.shellDir}/add-app.py`, JSON.stringify(apps.map(e => ({
                        id: e.id,
                        name: e.name,
                        icon: e.icon
                    })))];
        picker.running = true;
        hide();
    }

    Process {
        id: picker

        stdout: StdioCollector {
            onStreamFinished: {
                const id = text.trim();
                if (root.isPlace(id)) {
                    if (!root.slots.includes(id))
                        root.set("folders", [...config.folders, id.slice(1)]);
                } else if (id && !config.pinned.includes(id))
                    root.togglePin(id);
            }
        }
    }

    // Move the dragged app to the slot under `cursor`. A running app dragged in among the pinned
    // ones becomes pinned, unless it is dragged back out before being dropped.
    // Dragged up and away (`out`), it leaves the dock.
    function dragTo(id: string, cursor: real, out: bool): void {
        const order = dragOrder ?? slots.filter(p => config.pinned.includes(p));
        const others = order.filter(p => p !== id);
        const index = Math.floor(cursor / win.cell) - (config.start ? 1 : 0);
        if (!out && (config.pinned.includes(id) || index < order.length))
            others.splice(Math.max(0, index), 0, id);
        if (others.join() !== order.join() || !dragOrder)
            dragOrder = others;
    }

    function endDrag(save: bool): void {
        if (save && dragOrder) {
            // Pins for apps that aren't installed right now aren't shown; keep them at the end
            const unseen = config.pinned.filter(p => !dragOrder.includes(p) && p !== win.dragId);
            set("pinned", [...dragOrder, ...unseen]);
        }
        dragOrder = null;
        win.dragId = "";
        win.dragOut = false;
    }

    function togglePin(id: string): void {
        set("pinned", config.pinned.includes(id) ? config.pinned.filter(p => p !== id) : [...config.pinned, id]);
    }

    // Focus the chosen window once the dock is gone, so the window under the pointer can't steal it
    Timer {
        id: focusTimer

        property var target: null

        onTriggered: {
            if (target && root.isHidden(target))
                root.unhide(target, true);
            else
                target?.activate();
            target = null;
        }
    }

    // Stay up for one bounce after launching something
    Timer {
        id: closeTimer

        interval: 420
        onTriggered: root.hide()
    }

    Timer {
        interval: 300
        running: root.open && (win.popupOpen || (config.autoHide ? !root.resting : root.summoned)) && !root.panelOpen && !root.keys && !peek.running && !(statusLoader.item?.hovered ?? false) && !win.hovering && !popupHover.hovered && !root.atEdge && !win.dragId && !closeTimer.running
        onTriggered: root.hide()
    }

    Timer {
        id: cooldown

        interval: 600
    }

    // ---- Trash and badges ----

    FolderListModel {
        id: trashFiles

        showHidden: true
        showDirs: true
        nameFilters: ["*"]
    }

    Process {
        // The folder has to exist before it can be watched
        command: ["mkdir", "-p", "-m", "700", `${root.trashDir}/files`, `${root.trashDir}/info`]
        running: true
        onExited: trashFiles.folder = root.fileUrl(`${root.trashDir}/files`)
    }

    // Apps announce unread counts, progress and urgency with the Unity launcher signal
    Process {
        running: true
        command: ["busctl", "--user", "--json=short", "monitor", "--match=type='signal',interface='com.canonical.Unity.LauncherEntry',member='Update'"]

        stdout: SplitParser {
            onRead: line => {
                try {
                    const message = JSON.parse(line);
                    const [uri, props] = message.payload.data;
                    const name = uri.replace(/^application:\/\//, "").replace(/\.desktop$/, "");
                    const id = root.entryFor(name)?.id ?? DesktopEntries.heuristicLookup(name)?.id ?? name;
                    const old = root.badges[id] ?? { count: 0, visible: false };
                    const badge = {
                        count: props.count?.data ?? old.count,
                        visible: props["count-visible"]?.data ?? old.visible,
                        progress: props.progress?.data ?? old.progress ?? 0,
                        working: props["progress-visible"]?.data ?? old.working ?? false,
                        urgent: props.urgent?.data ?? old.urgent ?? false,
                        sender: message.sender ?? ""
                    };
                    root.badges = Object.assign({}, root.badges, { [id]: badge });
                } catch (e) {
                    console.warn("Ignoring unreadable badge update:", e);
                }
            }
        }
    }

    // An app that crashes doesn't take its badge back. Only listens while there is one
    Process {
        running: Object.values(root.badges).some(b => b.sender && (b.visible || b.working || b.urgent))
        command: ["busctl", "--user", "--json=short", "monitor", "--match=type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg2=''"]

        stdout: SplitParser {
            onRead: line => {
                let gone;
                try {
                    gone = JSON.parse(line).payload.data[0];
                } catch (e) {
                    return;
                }
                const ids = Object.keys(root.badges), left = {};
                for (const id of ids)
                    if (root.badges[id].sender !== gone)
                        left[id] = root.badges[id];
                if (Object.keys(left).length !== ids.length)
                    root.badges = left;
            }
        }
    }

    // ---- Reveal strip ----

    Variants {
        model: Quickshell.screens

        PanelWindow {
            id: strip

            required property ShellScreen modelData

            readonly property var reserved: root.reservedOn(modelData)

            readonly property real length: win.rowWidth + win.pad * 2

            readonly property bool fullscreen: root.fullscreenOn(modelData) ?? false

            // An always-shown dock moves to whichever screen's edge the pointer rests on, and comes out in
            // front of a fullscreen window
            visible: (config.autoHide || win.screen !== modelData || fullscreen) && !win.remaking
            screen: modelData
            color: "transparent"
            implicitWidth: win.sideways ? 3 : length
            implicitHeight: win.sideways ? length : 3
            // Ignore reserved space so this is always the real screen edge, then line up with the dock
            exclusionMode: ExclusionMode.Ignore
            anchors.bottom: !win.sideways
            anchors.top: win.sideways
            anchors.left: config.position !== "right"
            anchors.right: config.position === "right"
            margins.left: win.sideways ? 0 : ((modelData?.width ?? 0) + reserved[0] - reserved[2] - length) / 2
            margins.top: win.sideways ? ((modelData?.height ?? 0) + reserved[1] - reserved[3] - length) / 2 : 0
            WlrLayershell.namespace: "quickshell-dock-edge"
            WlrLayershell.layer: WlrLayer.Overlay

            function enter(): void {
                root.edgeScreen = modelData;
                root.desk.refreshScreens();
                root.desk.refresh();
                if (!cooldown.running)
                    revealTimer.restart();
            }

            function leave(): void {
                // The pointer may already be on another screen's strip
                if (root.edgeScreen === modelData)
                    root.edgeScreen = null;
                revealTimer.stop();
            }

            MouseArea {
                anchors.fill: parent
                hoverEnabled: true
                onEntered: strip.enter()
                onExited: strip.leave()
            }

            // Files being dragged
            DropArea {
                anchors.fill: parent
                onEntered: strip.enter()
                onExited: strip.leave()
            }

            // Short rest, so brushing past the edge doesn't trigger it. Longer in a game or a film
            Timer {
                id: revealTimer

                interval: strip.fullscreen ? 500 : 100
                onTriggered: {
                    root.summoned = !config.autoHide && strip.fullscreen;
                    if (!root.open || win.screen !== strip.modelData || root.summoned)
                        root.show(strip.modelData);
                }
            }
        }
    }

    // Panels above a resting dock may take the pointer there, as Caelestia does around the edges of an
    // empty workspace. This covers the dock, and touching it brings the dock to the front. It then closes,
    // which makes Hyprland look again at what is under the pointer.
    PanelWindow {
        id: cover

        property bool touched: false

        readonly property real length: win.rowWidth + win.pad * 2
        readonly property real depth: win.margin + win.pillHeight

        visible: (win.low && root.settled || coverTimer.running) && !win.remaking
        screen: win.screen
        color: "transparent"
        implicitWidth: win.sideways ? depth : length
        implicitHeight: win.sideways ? length : depth
        exclusionMode: ExclusionMode.Ignore
        anchors.bottom: !win.sideways
        anchors.top: win.sideways
        anchors.left: config.position !== "right"
        anchors.right: config.position === "right"
        margins.left: win.sideways ? 0 : win.rowLeft - win.pad + root.reservedOn(win.screen)[0]
        margins.top: win.sideways ? win.rowLeft - win.pad + root.reservedOn(win.screen)[1] : 0
        WlrLayershell.namespace: "quickshell-dock-edge"
        WlrLayershell.layer: WlrLayer.Overlay

        function touch(): void {
            touched = true;
            touchTimer.restart();
        }

        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            onEntered: cover.touch()
        }

        DropArea {
            anchors.fill: parent
            onEntered: cover.touch()
        }

        // By then the pointer is on the dock itself, or has gone
        Timer {
            id: touchTimer

            interval: 500
            onTriggered: cover.touched = false
        }

        Timer {
            id: coverTimer

            interval: 40 // until the dock has come forward
        }
    }

    // ---- Settings and theme ----

    // Writes dock.json with the default browser, file manager and terminal pinned
    Process {
        id: firstRun

        command: ["python3", `${Quickshell.shellDir}/first-run.py`, configFile.path]
        onExited: configFile.reload()
    }

    FileView {
        id: configFile

        property bool broken: false

        path: `${root.configDir}/dock.json`
        blockLoading: true
        watchChanges: true
        onFileChanged: reload()
        onLoaded: {
            let wrong = "";
            try {
                JSON.parse(text());
            } catch (e) {
                wrong = String(e);
            }
            if (wrong && !broken)
                Quickshell.execDetached(["notify-send", "-a", "lowdock", "-i", "dialog-warning", "--", "The dock's settings can't be read", `There is a mistake in ${path}: ${wrong}. If you change a setting before fixing it, that file is kept as dock.json.bad.`]);
            broken = wrong !== "";
        }
        onLoadFailed: error => {
            if (error === FileViewError.FileNotFound)
                firstRun.running = true;
        }

        JsonAdapter {
            id: config

            property list<string> pinned: []
            property list<string> ignored: ["org.quickshell"]
            property list<string> openAtLogin: []
            property string terminal: "foot" // for apps that run in a terminal
            property list<string> folders: ["~/Downloads"]
            property bool trash: true
            property bool drives: true // USB sticks and the like, while they are in
            property bool musicColors: false // takes the colours of what's playing from its cover
            property bool search: true // a button for it, beside the folders
            property bool start: false // a button for the Start menu, before the apps
            property list<string> startPinned: [] // on its first page; those on the dock if there are none
            property bool searchFiles: true // in Documents, Downloads and the like
            property bool media: true // what's playing, beside the folders
            property bool visualizer: true // bars that move with the sound, in the preview of what plays it
            property bool sounds: true // mark apps playing sound
            property bool typeOver: true // typing with the pointer on the dock starts a search
            property bool clock: false // the time and the system tray, for a desktop without a bar
            property bool attention: true // come up when an app wants to be looked at
            property bool updates: true // say in the menu when there is a newer version
            property bool autoHide: true
            property bool makeRoom: false // with hiding off, keep windows off the dock instead of floating over them
            property string position: "bottom" // or "left" or "right"
            property bool showOnEmpty: true // stay out while no windows are in view
            property int iconSize: 52
            property bool magnify: true
            property real magnification: 1.6
            property bool previews: true
            property var colors: ({}) // overrides for any of theme.defaults
            property var opacity: null // 0 to 1, or null to match Caelestia
            property bool glass: false

            onAutoHideChanged: {
                if (!autoHide)
                    root.show(win.screen ?? Quickshell.screens[0]);
                else {
                    aboveShot.source = null;
                    root.desk.refreshScreens();
                }
            }
        }
    }

    QtObject {
        id: theme

        readonly property var defaults: ({
                surface: "#191114",
                raised: "#31282a",
                text: "#efdfe2",
                muted: "#9e8c91",
                line: "#514347",
                accent: "#ffb0ca",
                badge: "#ffb4ab",
                onBadge: "#690005"
            })
        // Offered in the menu; picking one copies it into config.colors
        readonly property var presets: [
            { name: "Black", swatch: "#000000", surface: "#000000", raised: "#1a1a1a", text: "#f2f2f2", muted: "#8a8a8a", line: "#3a3a3a", accent: "#ffffff" },
            { name: "White", swatch: "#f5f5f7", surface: "#f5f5f7", raised: "#ffffff", text: "#1d1d1f", muted: "#86868b", line: "#c7c7cc", accent: "#0071e3" },
            { name: "Blue", surface: "#14233c", raised: "#203354", text: "#dbe6f8", muted: "#8296b8", line: "#34496e", accent: "#7db4ff" },
            { name: "Purple", surface: "#251a3a", raised: "#362750", text: "#e8def8", muted: "#9d8cba", line: "#4c3b69", accent: "#c8a6ff" },
            { name: "Pink", surface: "#3a1728", raised: "#52243a", text: "#fbdde9", muted: "#bd8aa2", line: "#6c3750", accent: "#ff9ac4" },
            { name: "Red", surface: "#3b1515", raised: "#532222", text: "#fbdedc", muted: "#bd8a87", line: "#6d3533", accent: "#ff9a92" },
            { name: "Green", surface: "#142a1e", raised: "#203d2d", text: "#d8f0e0", muted: "#84a892", line: "#345542", accent: "#86dba6" }
        ]
        property var file: null // colors.json, written by matugen or anything else
        property var caelestia: null
        property var pywal: null
        readonly property var music: quantizer.art && quantizer.colors.length ? fromCover(quantizer.colors) : null
        property real caelestiaAlpha: 1
        readonly property real alpha: Math.max(0, Math.min(1, config.opacity ?? caelestiaAlpha))

        property color surface: pick("surface")
        property color raised: pick("raised")
        property color text: pick("text")
        property color muted: pick("muted")
        property color line: pick("line")
        property color accent: pick("accent")
        property color badge: pick("badge")
        property color onBadge: pick("onBadge")

        // First source that has a usable value for this colour
        function pick(name: string): color {
            for (const source of [config.musicColors ? music : null, config.colors, file, caelestia, pywal]) {
                const value = source?.[name];
                try {
                    if (value)
                        return Qt.color(String(value));
                } catch (e) {
                    console.warn(`Ignoring colour "${name}":`, value);
                }
            }
            return Qt.color(defaults[name]);
        }

        function fromCaelestia(c: var): var {
            const names = {
                surface: "surface",
                raised: "surfaceContainerHigh",
                text: "onSurface",
                muted: "outline",
                line: "outlineVariant",
                accent: "primary",
                badge: "error",
                onBadge: "onError"
            };
            const out = {};
            for (const name in names)
                if (c[names[name]])
                    out[name] = `#${c[names[name]]}`;
            return out;
        }

        // The cover's strongest colour, made dark enough to read on and light enough to be seen
        function fromCover(found: var): var {
            const best = [...found].sort((a, b) => b.hslSaturation * (1 - Math.abs(b.hslLightness * 2 - 1)) - a.hslSaturation * (1 - Math.abs(a.hslLightness * 2 - 1)))[0];
            if (!best)
                return null;
            const strength = best.hslSaturation * (1 - Math.abs(best.hslLightness * 2 - 1));
            const grey = strength < 0.08; // black and white covers
            const shade = (most, light) => Qt.hsla(Math.max(0, best.hslHue), grey ? 0 : Math.min(most, best.hslSaturation), light, 1);
            return { surface: shade(0.4, 0.12), raised: shade(0.35, 0.19), text: shade(0.5, 0.93), muted: shade(0.2, 0.62), line: shade(0.3, 0.31), accent: shade(0.9, 0.76) };
        }

        function fromPywal(w: var): var {
            const bg = Qt.color(w.special.background);
            const fg = Qt.color(w.special.foreground);
            const mix = amount => Qt.tint(bg, Qt.alpha(fg, amount));
            return {
                surface: bg,
                raised: mix(0.1),
                text: fg,
                muted: mix(0.55),
                line: mix(0.25),
                accent: w.colors.color4 // no red to rely on, so badges keep theirs
            };
        }

        Behavior on surface { ColorAnimation { duration: 300 } }
        Behavior on raised { ColorAnimation { duration: 300 } }
        Behavior on text { ColorAnimation { duration: 300 } }
        Behavior on muted { ColorAnimation { duration: 300 } }
        Behavior on line { ColorAnimation { duration: 300 } }
        Behavior on accent { ColorAnimation { duration: 300 } }
    }

    ColorQuantizer {
        id: quantizer

        readonly property string art: config.musicColors && root.player?.isPlaying ? root.player.trackArtUrl ?? "" : ""
        property string picture: "" // on this computer

        depth: 3
        rescaleSize: 64
        source: picture
        onArtChanged: {
            coverLoader.running = false;
            if (/^https?:/.test(art))
                coverLoader.fetch(art);
            else
                picture = art;
        }
    }

    // Covers from the web, as Spotify has them, have to be here to be looked at
    Process {
        id: coverLoader

        property int count: 0
        property string file

        function fetch(url: string): void {
            file = `${Quickshell.env("XDG_RUNTIME_DIR")}/lowdock-cover-${++count % 2}`;
            command = ["curl", "-sfL", "--proto", "=http,https", "--max-time", "10", "--max-filesize", "10M", "-o", file, "--", url];
            running = true;
        }

        onExited: code => {
            if (code === 0 && quantizer.art) {
                quantizer.picture = "";
                quantizer.picture = root.fileUrl(file);
            }
        }
    }

    ThemeFile {
        path: `${root.configDir}/colors.json`
        read: json => theme.file = json
    }

    ThemeFile {
        path: `${Quickshell.env("XDG_STATE_HOME") || root.home + "/.local/state"}/caelestia/scheme.json`
        read: json => theme.caelestia = theme.fromCaelestia(json.colours)
    }

    ThemeFile {
        path: `${Quickshell.env("XDG_CACHE_HOME") || root.home + "/.cache"}/wal/colors.json`
        read: json => theme.pywal = theme.fromPywal(json)
    }

    // A new wallpaper shows through the glass once it has faded in
    FileView {
        path: `${Quickshell.env("XDG_STATE_HOME") || root.home + "/.local/state"}/caelestia/wallpaper/path.txt`
        watchChanges: true
        printErrors: false
        onFileChanged: {
            reload();
            wallpaperTimer.restart();
        }
    }

    Timer {
        id: wallpaperTimer

        interval: 1500
        onTriggered: if (root.open) win.shoot()
    }

    // Match the transparency of Caelestia's own panels
    ThemeFile {
        path: `${Quickshell.env("XDG_CONFIG_HOME") || root.home + "/.config"}/caelestia/shell.json`
        read: json => {
            const t = json.appearance?.transparency;
            theme.caelestiaAlpha = t?.enabled ? t.base ?? 0.85 : 1;
        }
    }

    // ---- Dock ----

    PanelWindow {
        id: win

        // Liquid glass bends a picture of the screen taken just before the dock slides in. The dock
        // waits for it, but not for long.
        readonly property bool glass: config.glass && shot.hasContent
        property bool shooting: false

        // Whether windows are kept off it, as a bar does. Otherwise it floats over them.
        readonly property bool reserves: !config.autoHide && config.makeRoom

        function shoot(): void {
            if (!config.glass)
                return;
            pictured = liveWindows;
            shooting = true;
            shot.source = null;
            shotDelay.restart();
            shotLimit.restart();
        }

        Timer {
            id: shotDelay

            interval: root.desk.name === "plasma" ? 200 : 35 // let the empty window reach the screen first
            onTriggered: shot.source = win.screen
        }

        Timer {
            id: shotLimit

            interval: 500
            onTriggered: win.shooting = false
        }

        // Nothing pictured is needed while hidden
        onVisibleChanged: {
            if (!visible) {
                shot.source = null;
                aboveShot.source = null;
                picturing = false;
                root.desk.tidy?.();
            }
        }

        Connections {
            target: config

            function onGlassChanged(): void {
                if (root.open)
                    win.shoot();
            }
        }

        // Always shown, the dock is there when windows make room for it at login, so the first picture
        // can catch them on the way. It's taken again once they have settled.
        Timer {
            id: settleShot

            interval: 700
            onTriggered: {
                if (!root.open || !win.reserves)
                    return;
                root.desk.refreshScreens(); // the picture is lined up by the space bars reserve
                root.desk.refresh(); // and windows have moved to make room
                settledShot.restart();
            }
        }

        Timer {
            id: settledShot

            interval: 200
            onTriggered: if (root.open && win.reserves) win.shoot()
        }

        // Menus, previews and names open over windows, which change while an always-shown dock waits.
        // They get a fresh picture each time the pointer arrives, taken before any of them show.
        property bool aboveShooting: false

        onEngagedChanged: {
            if (!engaged || !win.reserves || !config.glass)
                return;
            aboveShooting = true;
            aboveShot.source = null;
            aboveDelay.restart();
            aboveLimit.restart();
        }

        Timer {
            id: aboveDelay

            interval: 1
            onTriggered: aboveShot.source = win.screen
        }

        Timer {
            id: aboveLimit

            interval: 250
            onTriggered: win.aboveShooting = false
        }

        // Where on the screen the glass is: the dock, its name label and any popup, with room for the
        // bend at their edges
        readonly property rect glassArea: {
            const items = [pill, label, popup, field].filter(i => i.visible);
            const left = Math.min(...items.map(i => i.x)) - 24;
            const right = Math.max(...items.map(i => i.x + i.width)) + 24;
            const top = Math.min(...items.map(i => i.y)) - 24;
            const bottom = Math.max(...items.map(i => i.y + i.height)) + 24;
            const r = toWindow(Qt.rect(left, top + dock.y, right - left, bottom - top));
            return Qt.rect(r.x - scene.x, r.y - scene.y, r.width, r.height);
        }

        // Windows behind the glass, drawn live through it
        readonly property var placed: glass && root.open && visible ? root.desk.placedOn(screen) ?? [] : []
        readonly property var liveWindows: {
            const a = glassArea;
            return placed.filter(p => p.window && p.known && p.x < a.x + a.width && p.x + p.width > a.x && p.y < a.y + a.height && p.y + p.height > a.y).map(p => p.window);
        }

        // A window in the still picture that has since gone would haunt the glass of a dock that stays out
        property var pictured: []

        onLiveWindowsChanged: if (!config.autoHide && root.open && pictured.some(w => !liveWindows.includes(w))) hauntTimer.restart()

        Timer {
            id: hauntTimer

            interval: 450
            onTriggered: if (root.open) win.shoot()
        }

        // About 20 pictures a second is plenty behind blurred glass, and far cheaper than every frame.
        // Windows can move without Hyprland saying so, as when tiles make room, so where they are is
        // asked again each second.
        signal liveTick

        Timer {
            property int ticks: 0

            interval: root.desk.name === "plasma" ? 100 : 50 // KWin sends each picture the long way round
            repeat: true
            running: win.liveWindows.length > 0
            onTriggered: {
                win.liveTick();
                if (++ticks % 20 === 0)
                    root.desk.refresh();
            }
        }

        // What the glass bends: a still picture of the screen taken without the dock, with the windows
        // behind it drawn live on top, so video and scrolling show through. Drawn only through the
        // glass; left in sight, an old picture would show in the other looks.
        Item {
            id: scene

            readonly property var reserved: root.reservedOn(win.screen)

            // Space other bars reserve on the dock's edge; an always-shown dock sits inside it
            readonly property real beyond: !win.reserves ? 0 : reserved[win.edge] - win.exclusiveZone

            visible: config.glass
            // Lined up with the screen
            x: config.position === "left" ? -beyond : config.position === "right" ? win.width - width + beyond : -reserved[0]
            y: win.sideways ? -reserved[1] : win.height - height + beyond
            width: win.screen?.width ?? 0
            height: win.screen?.height ?? 0

            Picture {
                id: shot

                desk: root.desk
                anchors.fill: parent
                onHasContentChanged: if (hasContent) win.shooting = false
            }

            // Beside an always-shown dock's own strip, so the dock itself is left out, along with the
            // space its icons grow into
            Item {
                readonly property real skip: scene.reserved[win.edge] + win.overflow + 30

                visible: win.reserves && aboveShot.hasContent
                x: config.position === "left" ? skip : 0
                width: parent.width - (win.sideways ? skip : 0)
                height: parent.height - (win.sideways ? 0 : skip)
                clip: true

                Picture {
                    id: aboveShot

                    desk: root.desk
                    x: -parent.x
                    width: scene.width
                    height: scene.height
                    onHasContentChanged: if (hasContent) win.aboveShooting = false
                }
            }

            Repeater {
                model: ScriptModel {
                    values: win.liveWindows
                }

                ClippingRectangle {
                    id: live

                    required property var modelData
                    readonly property var at: win.placed.find(p => p.window === modelData) ?? null

                    visible: at !== null
                    x: at?.x ?? 0
                    y: at?.y ?? 0
                    width: at?.width ?? 0
                    height: at?.height ?? 0
                    z: at?.z ?? 0
                    radius: 10
                    color: "transparent"

                    Picture {
                        id: liveView

                        anchors.fill: parent
                        desk: root.desk
                        source: live.modelData
                        limit: Qt.size(live.width / 2, live.height / 2) // the glass blurs it anyway
                    }

                    Connections {
                        target: win

                        property int misses: 0

                        // Only once the first picture has come; a window that has only just opened
                        // can't be pictured yet, so ask again now and then
                        function onLiveTick(): void {
                            if (liveView.hasContent)
                                liveView.again();
                            else if (++misses % 10 === 0)
                                liveView.retry();
                        }
                    }
                }
            }
        }

        ShaderEffectSource {
            id: backdrop

            width: scene.width
            height: scene.height
            visible: false
            sourceItem: config.glass && win.visible ? scene : null
            hideSource: true
            mipmap: true
        }


        // As big as asked for, or as fits: a long row on a short side of the screen has to be smaller
        readonly property real icon: {
            const lines = root.slots.filter(id => root.isDivider(id)).length;
            const room = length - 32 - lines * 17;
            return Math.max(12, Math.min(config.iconSize, room / Math.max(1, root.slots.length - lines) - 10));
        }
        readonly property real cell: icon + 10
        readonly property real pad: 8
        readonly property real pillHeight: icon + 24
        readonly property real maxScale: config.magnify ? Math.max(1, config.magnification) : 1
        readonly property real overflow: icon * (maxScale - 1)
        // On the left or right, the dock is laid out as if at the bottom and turned onto its side.
        // Icons, names, menus and previews are turned back upright.
        readonly property int turn: config.position === "left" ? 90 : config.position === "right" ? -90 : 0
        readonly property bool sideways: turn !== 0
        // Turned onto the right, the row would run upwards; flipped, it runs down as on the left
        readonly property bool flipped: config.position === "right"
        readonly property real length: sideways ? height : width // along the edge
        readonly property real depth: sideways ? width : height

        // A rectangle in the dock's own (unturned) layout, in this window
        function toWindow(r: rect): rect {
            if (turn === 90)
                return Qt.rect(depth - r.y - r.height, r.x, r.height, r.width);
            if (turn === -90)
                return Qt.rect(r.y, r.x, r.height, r.width); // turned and flipped
            return r;
        }

        // When always shown, the dock reserves its own space inside the frame instead
        readonly property int edge: ({ left: 0, right: 2 })[config.position] ?? 3 // as indexed in reservedOn()
        readonly property int frame: !win.reserves ? root.reservedOn(screen)[edge] : 0
        readonly property real margin: 8 + frame

        // Pointer position along the unmagnified row. The magnified row is laid out so the
        // same point stays under the pointer, so hit testing never depends on magnification.
        property real cursor: 0
        property bool hovering: false
        property bool menuOpen: false
        property var menuRows: []
        property real popupX: 0
        property string stackPath: "" // folder whose contents are showing
        readonly property bool popupOpen: menuOpen || stackPath !== ""
        property string previewId: "" // app whose windows are showing
        property Item previewGroup: null // the cards for that app

        property string pressedId: "" // icon the left button went down on
        property real pressedAt: 0
        property real pressedY: 0
        property string dragId: "" // icon being dragged
        property bool dragOut: false // ...far enough from the dock to remove it
        property point dragPos
        property var resizeFrom: null // { y, size } while the divider is being dragged

        readonly property bool engaged: root.open && (hovering || root.keys || popupOpen || previewId !== "" || dragId !== "")
        property real mag: engaged && !dragId && !resizeFrom ? 1 : 0
        property real slide: root.open && !away && !(shooting && config.autoHide) ? 1 : 0

        function slotWidth(i: int): real {
            return root.isDivider(root.slots[i]) ? 17 : cell;
        }

        // Index of the slot at a point along the unmagnified row, or -1
        function slotAt(at: real): int {
            let x = 0;
            for (let i = 0; i < root.slots.length; i++) {
                const w = slotWidth(i);
                if (at >= x && at < x + w)
                    return i;
                x += w;
            }
            return -1;
        }

        function closePopup(): void {
            menuOpen = false;
            stackPath = "";
            previewId = "";
        }

        function openMenu(at: real): void {
            const i = slotAt(cursor);
            menuRows = root.menuFor(i >= 0 ? root.slots[i] : "");
            popupX = at;
            menuOpen = true;
        }

        function openStack(path: string): void {
            popupX = geometry.left + (geometry.centres[hot] ?? 0);
            stackPath = path;
            stackGrid.currentIndex = 0;
        }

        // ---- Keyboard ----
        // The chosen icon is the one under `cursor`, as if the pointer rested on it, so it magnifies
        // and shows its name the same way.

        property int menuIndex: -1 // menu row chosen from the keyboard

        function select(i: int): void {
            if (i >= 0)
                cursor = root.slots.slice(0, i).reduce((sum, _, n) => sum + slotWidth(n), 0) + slotWidth(i) / 2;
        }

        // The next icon along, skipping dividers and wrapping round
        function nextSlot(from: int, step: int): int {
            const n = root.slots.length;
            if (from < 0)
                from = step > 0 ? -1 : n;
            for (let k = 1; k <= n; k++) {
                const i = ((from + step * k) % n + n) % n;
                if (!root.isDivider(root.slots[i]))
                    return i;
            }
            return -1;
        }

        function nextRow(from: int, step: int): int {
            const n = menuRows.length;
            for (let k = 1; k <= n; k++) {
                const i = (((from < 0 && step < 0 ? 0 : from) + step * k) % n + n) % n;
                if (menuRows[i].text)
                    return i;
            }
            return -1;
        }

        // Rebuilt rows (the colour menu does this after each pick) keep the same row chosen
        onMenuRowsChanged: if (!menuRows[menuIndex]?.text) menuIndex = root.keys ? nextRow(-1, 1) : -1
        onMenuOpenChanged: menuIndex = menuOpen && root.keys ? nextRow(-1, 1) : -1

        function key(event: var): void {
            const k = event.key;
            const shift = event.modifiers & Qt.ShiftModifier;
            const enter = k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space;
            event.accepted = true;

            if (stackPath) {
                if (k === Qt.Key_Left)
                    stackGrid.moveCurrentIndexLeft();
                else if (k === Qt.Key_Right)
                    stackGrid.moveCurrentIndexRight();
                else if (k === Qt.Key_Up)
                    stackGrid.moveCurrentIndexUp();
                else if (k === Qt.Key_Down)
                    stackGrid.moveCurrentIndexDown();
                else if (enter)
                    stackGrid.currentItem?.open();
                else if (k === Qt.Key_Escape)
                    closePopup();
                else
                    event.accepted = false;
                return;
            }

            if (menuOpen) {
                if (k === Qt.Key_Up || k === Qt.Key_Backtab)
                    menuIndex = nextRow(menuIndex, -1);
                else if (k === Qt.Key_Down || k === Qt.Key_Tab)
                    menuIndex = nextRow(menuIndex, 1);
                else if (enter && menuRows[menuIndex]?.text) {
                    if (!menuRows[menuIndex].run())
                        closePopup();
                } else if (k === Qt.Key_Escape || k === Qt.Key_Left || k === Qt.Key_Right)
                    closePopup();
                else
                    event.accepted = false;
                return;
            }

            // Along the dock, and away from the screen's edge to the menu
            const back = sideways ? Qt.Key_Up : Qt.Key_Left;
            const on = sideways ? Qt.Key_Down : Qt.Key_Right;
            const away = turn === 90 ? Qt.Key_Right : turn === -90 ? Qt.Key_Left : Qt.Key_Up;
            if (k === back || k === Qt.Key_Backtab || k === Qt.Key_Tab && shift)
                select(nextSlot(hot, -1));
            else if (k === on || k === Qt.Key_Tab)
                select(nextSlot(hot, 1));
            else if (k === Qt.Key_Home)
                select(nextSlot(-1, 1));
            else if (k === Qt.Key_End)
                select(nextSlot(-1, -1));
            else if (enter && hot >= 0 && !(k === Qt.Key_Space && finder.query))
                root.activate(root.slots[hot], shift);
            else if ((k === away || k === Qt.Key_Menu || k === Qt.Key_F10 && shift) && hot >= 0)
                openMenu(geometry.left + (geometry.centres[hot] ?? 0));
            else if (k === Qt.Key_Escape)
                finder.query ? finder.query = "" : root.hide();
            else if (k === Qt.Key_Backspace)
                finder.query = event.modifiers & Qt.ControlModifier ? "" : finder.query.slice(0, -1);
            else if (event.text && event.text >= " " && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)))
                finder.query += event.text;
            else
                event.accepted = false;
        }

        // Resting the pointer on the dock gives it the keyboard, so that typing starts a search
        property bool listening: false

        // An app was just chosen. No window can be given the keyboard while the dock holds it, and a dock that
        // stays out would go on holding it, so it lets go until the pointer has been away.
        property bool chosen: false

        Timer {
            interval: 400 // longer than it takes to get to the window
            running: win.chosen && !win.hovering
            onTriggered: win.chosen = false
        }

        Timer {
            interval: win.listening ? 1 : 150
            running: win.listening !== (config.typeOver && win.hovering && !win.chosen && root.open && !root.keys && !win.popupOpen && !win.holding && !fileDrop.containsDrag && !root.panelOpen)
            onTriggered: win.listening = !win.listening
        }

        // Not every desktop gives the keyboard back to the window that had it
        readonly property bool typing: listening || root.keys || root.panelOpen
        onTypingChanged: typing ? giveBack.stop() : giveBack.restart()

        Timer {
            id: giveBack

            interval: 120
            onTriggered: {
                if (!root.desk.activeWindow && root.launching === "" && !focusTimer.running && root.desk.windows.includes(root.lastActive) && !root.isHidden(root.lastActive))
                    root.lastActive.activate();
            }
        }

        function heard(event: var): void {
            if (root.keys) {
                key(event);
                return;
            }
            const letter = event.text && event.text > " " && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier));
            event.accepted = letter;
            if (letter) {
                root.toggleKeys();
                finder.query = event.text;
            }
        }

        // Asking less firmly, Hyprland leaves the keyboard with the window under the pointer
        WlrLayershell.keyboardFocus: listening || root.keys ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.None

        // Clicking anywhere else ends it
        Grab {
            active: root.keys && win.visible
            onCleared: root.keys = false
        }

        // The grab is behind a fullscreen window, so there the dock catches the clicks beside it as well
        readonly property bool catching: root.keys && root.fullscreenOn(root.shownOn) === true

        Item {
            focus: true
            Keys.onPressed: event => win.heard(event)
        }

        // Previews follow the pointer from app to app and, unlike the menu, never get in the way of
        // a click on the dock
        readonly property bool previewsAllowed: config.previews && root.open && !root.keys && !popupOpen && !holding && !fileDrop.containsDrag && root.launching === ""
        readonly property string previewWanted: {
            if (!previewsAllowed)
                return "";
            const id = popupHover.hovered ? previewId : hovering && hot >= 0 ? root.slots[hot] : "";
            return id === "&media" || root.desk.pictures && root.windowsByApp[id]?.length ? id : "";
        }

        // Recent pointer movement, and whether it is heading up towards the previews
        property point drift
        readonly property bool rising: drift.y < -2 && -drift.y > Math.abs(drift.x) * 0.3

        function applyPreview(): void {
            previewTimer.stop();
            const id = previewWanted;
            if (id && id !== previewId) {
                // Centred on where the icon rests, which doesn't move as the pointer does
                const i = root.slots.indexOf(id);
                popupX = rowLeft + root.slots.slice(0, i).reduce((sum, _, n) => sum + slotWidth(n), 0) + slotWidth(i) / 2;
            }
            previewId = id;
        }

        // Sliding along the dock switches almost at once, skipping apps that are only brushed past. On
        // the way up to a preview, hold it while the pointer crosses the neighbouring icons.
        onPreviewWantedChanged: {
            if (!previewsAllowed)
                previewId = "";
            else
                previewTimer.restart();
        }
        onRisingChanged: {
            if (!rising && previewId && hovering && previewsAllowed)
                previewTimer.restart();
        }

        // Every window is pictured once soon after the dock opens, so previews are never empty
        property bool picturing: false

        Timer {
            interval: 200
            running: win.visible && root.open && config.previews && !win.picturing
            onTriggered: win.picturing = true
        }

        Timer {
            id: previewTimer

            interval: !win.previewId ? 450 : win.hovering && !win.rising ? 60 : 250
            onTriggered: win.applyPreview()
        }

        readonly property real rowWidth: Math.max(cell * 2, root.slots.reduce((sum, _, i) => sum + slotWidth(i), 0)) // never too thin to right-click
        readonly property real rowLeft: (length - rowWidth) / 2
        // Width for a row of previews: the window's, or beside a dock on the side
        readonly property real previewRoom: (sideways ? width - margin - pillHeight - overflow - 20 : width) - 12

        readonly property int hot: {
            const i = engaged ? slotAt(cursor) : -1;
            return i >= 0 && !root.isDivider(root.slots[i]) ? i : -1;
        }

        readonly property var geometry: {
            const reach = cell * 2.6;
            const gain = (maxScale - 1) * mag;
            const centres = [];
            const scales = [];
            let base = 0;
            let x = 0;
            let anchor = cursor; // magnified position of the cursor's point in the row
            for (let i = 0; i < root.slots.length; i++) {
                const w = slotWidth(i);
                const d = Math.abs(cursor - (base + w / 2));
                const s = root.isDivider(root.slots[i]) || d >= reach ? 1 : 1 + gain * Math.cos(d / reach * Math.PI / 2) ** 2;
                if (cursor >= base)
                    anchor = x + Math.min(1, (cursor - base) / w) * w * s + Math.max(0, cursor - base - w);
                centres.push(x + w * s / 2);
                scales.push(s);
                base += w;
                x += w * s;
            }
            return { centres, scales, width: Math.max(x, rowWidth), left: rowLeft + cursor - anchor };
        }

        Behavior on mag { NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
        Behavior on slide { NumberAnimation { duration: 260; easing.type: root.open ? Easing.OutCubic : Easing.InCubic } }

        // Hyprland doesn't place a window again when it starts or stops reserving space, so the dock's
        // window is made afresh whenever hiding is turned on or off, or the dock moves to another edge
        property bool remaking: false

        // With hiding off, gone while something is fullscreen. Only being behind it isn't enough: a window
        // that can't be seen isn't drawn, and then can't change its layer to come out again either.
        readonly property bool away: !config.autoHide && !root.summoned && !root.keys && !root.panelOpen && root.fullscreenOn(root.shownOn) === true

        Timer {
            id: remake

            interval: 60
            onTriggered: {
                win.remaking = false;
                if (root.open) {
                    win.shoot();
                    settleShot.restart(); // windows are moving to make room, or into it
                }
            }
        }

        Connections {
            target: config

            function onMakeRoomChanged(): void {
                onAutoHideChanged();
            }

            function onAutoHideChanged(): void {
                win.remaking = true;
                remake.restart();
            }

            function onPositionChanged(): void {
                win.closePopup();
                win.remaking = true;
                remake.restart();
            }
        }

        visible: !remaking && (root.open && !away || slide > 0)
        color: "transparent"
        // Room for a tall menu, or wide previews on the side
        implicitHeight: Math.min(760, (screen?.height ?? 1080) - 40)
        implicitWidth: Math.min(760, (screen?.width ?? 1920) - 40)
        anchors.left: config.position !== "right"
        anchors.right: config.position !== "left"
        anchors.top: sideways
        anchors.bottom: true
        margins.left: config.position === "left" ? -frame : 0
        margins.right: config.position === "right" ? -frame : 0
        margins.bottom: sideways ? 0 : -frame
        exclusiveZone: !win.reserves ? 0 : pillHeight + margin
        WlrLayershell.namespace: "quickshell-dock"
        // Left alone it drops a layer, still above any window, so that launchers and
        // panels can open over it. Caelestia's are always there, so `lowdock enable` adds a rule to put
        // them in front.
        WlrLayershell.layer: (low || !config.autoHide && !root.settled && !root.summoned) && !root.keys && !root.panelOpen ? WlrLayer.Top : WlrLayer.Overlay

        property bool low: false
        readonly property bool lowWanted: root.settled && !root.atEdge && !cover.touched && !engaged && !popupHover.hovered
        onLowChanged: if (!low) coverTimer.restart()

        // A change of layer is lost if it comes while the dock is moving to another screen, so it waits
        Timer {
            interval: win.lowWanted ? 300 : cover.touched ? 1 : 60
            running: win.low !== win.lowWanted
            onTriggered: win.low = win.lowWanted
        }

        // Only the dock itself takes clicks; everything around it still reaches the app below.
        // While an icon or divider is held it takes the whole window, as Hyprland ends a drag that
        // leaves this region.
        readonly property bool holding: pressedId !== "" || dragId !== "" || resizeFrom !== null

        mask: Region {
            readonly property real tall: win.margin + win.pillHeight + (win.engaged ? win.overflow : 0)
            readonly property rect area: win.toWindow(win.holding || win.catching ? Qt.rect(0, 0, win.length, win.depth) : Qt.rect(win.rowLeft - win.pad, win.depth - tall, win.rowWidth + win.pad * 2, tall))

            x: area.x
            y: area.y
            width: area.width
            height: area.height

            Region {
                readonly property rect area: popup.visible ? win.toWindow(Qt.rect(popup.x, popup.y + dock.y, popup.width, popup.height)) : Qt.rect(0, 0, 0, 0)

                x: area.x
                y: area.y
                width: area.width
                height: area.height
            }
        }

        // Everything below is laid out as for a dock at the bottom: this turns it onto the screen's
        // side when it is on the left or right
        Item {
            id: turned

            width: win.length
            height: win.depth
            x: (win.width - width) / 2
            y: (win.height - height) / 2
            rotation: win.turn
            transform: Scale {
                origin.x: win.width / 2 - turned.x
                origin.y: win.height / 2 - turned.y
                yScale: win.flipped ? -1 : 1
            }

            // Files dragged from another window
            DropArea {
                id: fileDrop

                anchors.fill: parent
                onEntered: drag => {
                    win.closePopup();
                    win.cursor = drag.x - win.rowLeft;
                    win.hovering = true;
                }
                onPositionChanged: drag => win.cursor = drag.x - win.rowLeft
                onExited: win.hovering = false
                onDropped: drop => {
                    if (win.hot >= 0)
                        root.dropOn(root.slots[win.hot], drop.urls);
                    drop.accept();
                    win.hovering = false;
                }
            }

            MouseArea {
                id: mouseArea

                property bool handled: false // this press became a drag, resize or menu, not a click
                property point last

                anchors.fill: parent
                hoverEnabled: true
                acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                cursorShape: win.resizeFrom || (win.hovering && win.hot < 0 && root.isDivider(root.slots[win.slotAt(win.cursor)] ?? "")) ? (win.sideways ? Qt.SizeHorCursor : Qt.SizeVerCursor) : Qt.ArrowCursor
                onEntered: {
                    last = Qt.point(mouseX, mouseY);
                    win.drift = Qt.point(0, 0);
                    // Bringing the dock forward can report the pointer entering without it moving, which
                    // shouldn't take the icon chosen from the keyboard
                    if (!win.popupOpen && !root.keys)
                        win.cursor = mouseX - win.rowLeft;
                    win.hovering = true;
                }
                onPressed: mouse => {
                    handled = false;
                    win.pressedId = "";
                    if (win.catching && (mouse.y < win.depth - win.margin - win.pillHeight - win.overflow || mouse.x < win.rowLeft - win.pad || mouse.x > win.rowLeft + win.rowWidth + win.pad)) {
                        handled = true;
                        root.hide();
                        return;
                    }
                    if (mouse.button !== Qt.LeftButton || win.popupOpen)
                        return;
                    const id = root.slots[win.slotAt(win.cursor)] ?? "";
                    if (root.isDivider(id))
                        win.resizeFrom = { y: mouse.y, size: config.iconSize };
                    else if (id && !/^[@&=?!%^]/.test(id))
                        win.pressedId = id;
                    win.pressedAt = mouse.x;
                    win.pressedY = mouse.y;
                }
                onPressAndHold: mouse => {
                    if (mouse.button !== Qt.LeftButton || win.popupOpen || win.dragId || win.hot < 0)
                        return;
                    handled = true;
                    win.pressedId = "";
                    win.openMenu(mouse.x);
                }
                onPositionChanged: mouse => {
                    if (win.resizeFrom) {
                        const size = win.resizeFrom.size + win.resizeFrom.y - mouse.y;
                        config.iconSize = Math.max(28, Math.min(96, size));
                        handled = true;
                        return;
                    }
                    const moved = mouse.x !== last.x || mouse.y !== last.y;
                    win.drift = Qt.point(win.drift.x * 0.7 + mouse.x - last.x, win.drift.y * 0.7 + mouse.y - last.y);
                    last = Qt.point(mouse.x, mouse.y);
                    if (!win.popupOpen && (moved || !root.keys)) // hold still while choosing from a menu
                        win.cursor = mouse.x - win.rowLeft;
                    win.hovering = true;
                    if (win.pressedId && !win.dragId && Math.hypot(mouse.x - win.pressedAt, mouse.y - win.pressedY) > 10)
                        win.dragId = win.pressedId;
                    if (win.dragId) {
                        handled = true;
                        win.dragPos = Qt.point(mouse.x, mouse.y);
                        win.dragOut = mouse.y < height - win.margin - win.pillHeight * 2;
                        root.dragTo(win.dragId, win.cursor, win.dragOut);
                    }
                }
                onReleased: mouse => {
                    win.pressedId = "";
                    if (win.resizeFrom) {
                        win.resizeFrom = null;
                        root.save();
                    } else if (win.dragId) {
                        root.endDrag(true);
                    } else {
                        return;
                    }
                    // The button held the pointer, so it may have been let go away from the dock
                    win.hovering = mouse.y > height - win.margin - win.pillHeight - win.overflow && mouse.x > win.rowLeft - win.pad && mouse.x < win.rowLeft + win.rowWidth + win.pad;
                }
                onCanceled: {
                    win.pressedId = "";
                    win.resizeFrom = null;
                    root.endDrag(false);
                }
                onExited: win.hovering = false

                property real wheeled: 0

                onWheel: wheel => {
                    wheeled += wheel.angleDelta.y || wheel.angleDelta.x;
                    if (Math.abs(wheeled) < 120)
                        return;
                    if (win.hot >= 0 && !win.popupOpen)
                        root.scroll(root.slots[win.hot], wheeled > 0 ? -1 : 1);
                    wheeled = 0;
                }
                onClicked: mouse => {
                    if (handled)
                        return;
                    if (win.popupOpen) {
                        win.closePopup();
                        win.cursor = mouse.x - win.rowLeft;
                    } else if (mouse.button === Qt.RightButton) {
                        win.openMenu(mouse.x);
                    } else if (win.hot >= 0) {
                        root.activate(root.slots[win.hot], mouse.button === Qt.MiddleButton);
                    }
                }
            }

            Item {
                id: dock

                opacity: win.shooting ? 0 : 1
                width: parent.width
                height: parent.height
                y: (1 - win.slide) * (win.pillHeight + win.margin + 2)

                Rectangle {
                    id: pill

                    x: win.geometry.left - win.pad
                    y: parent.height - win.margin - height
                    width: win.geometry.width + win.pad * 2
                    height: win.pillHeight
                    radius: 22
                    color: win.glass ? "transparent" : Qt.alpha(theme.surface, config.glass ? 0.8 : theme.alpha)
                    border.width: win.glass ? 0 : 1
                    border.color: Qt.alpha(theme.text, 0.13)

                    Glass {
                        visible: win.glass
                        backdrop: backdrop
                        picture: scene
                        watch: [pill.x, pill.y, dock.y, scene.x, scene.y, win.turn, win.width, win.height]
                        tint: theme.surface
                        tintAmount: config.opacity ?? 0.3
                    }
                }

                Repeater {
                    model: ScriptModel {
                        values: root.slots
                    }

                    Item {
                        id: slot

                        required property string modelData
                        required property int index

                        readonly property bool media: modelData === "&media"
                        readonly property bool timing: modelData === "&timer"
                        readonly property bool working: timing ? true : media ? (root.player?.lengthSupported ?? false) && root.player.length > 0 : badge?.working ?? false
                        readonly property real progress: timing ? timers.left / timers.length : media ? (root.player?.position ?? 0) / Math.max(1, root.player?.length ?? 1) : badge?.progress ?? 0
                        readonly property bool wanted: root.wanting.includes(modelData)
                        readonly property bool separator: root.isDivider(modelData)
                        readonly property var windows: root.windowsByApp[modelData] ?? []
                        readonly property real size: win.icon * (win.geometry.scales[index] ?? 1)
                        readonly property bool hiddenApp: windows.length > 0 && windows.every(root.isHidden)
                        readonly property var badge: root.badges[modelData] ?? null
                        readonly property bool dragged: !win.dragOut && win.dragId !== "" && win.dragId === modelData
                        property real bounce: 0

                        x: dragged ? win.rowLeft + Math.max(0, Math.min(win.rowWidth, win.cursor)) : win.geometry.left + (win.geometry.centres[index] ?? 0)
                        y: pill.y + pill.height - (dragged ? 24 : 14)
                        z: dragged ? 1 : 0
                        scale: dragged ? 1.15 : arrived ? 1 : 0.4
                        opacity: arrived ? 1 : 0

                        // New icons grow into place
                        property bool arrived: false
                        Component.onCompleted: arrived = true
                        Behavior on scale { NumberAnimation { duration: 180; easing.type: Easing.OutBack } }
                        Behavior on opacity { NumberAnimation { duration: 120 } }

                        Behavior on x {
                            enabled: win.dragId !== "" && !slot.dragged
                            NumberAnimation { duration: 160; easing.type: Easing.OutCubic }
                        }

                        // The app in use, and the icon under the pointer where nothing is magnified
                        Rectangle {
                            readonly property bool under: win.hot === slot.index && !config.magnify && !root.keys
                            readonly property bool inUse: slot.windows.includes(root.activeWindow) || slot.modelData === "&start" && root.startOpen

                            visible: !slot.separator && !slot.dragged && (under || inUse)
                            x: -width / 2
                            y: -slot.size - 4 - slot.bounce
                            width: slot.size + 8
                            height: slot.size + 8
                            radius: 10 + slot.size * 0.06
                            color: Qt.alpha(theme.text, under ? 0.14 : 0.08)
                            border.width: 1
                            border.color: Qt.alpha(theme.text, 0.1)
                        }

                        // The icon chosen from the keyboard, which may not be magnified
                        Rectangle {
                            visible: root.keys && win.hot === slot.index
                            x: -width / 2
                            y: -slot.size - 6 - slot.bounce
                            width: slot.size + 12
                            height: slot.size + 12
                            radius: 12 + slot.size * 0.12
                            color: Qt.alpha(theme.text, 0.16)
                            border.width: 1.5
                            border.color: Qt.alpha(theme.accent, 0.9)
                        }

                        Rectangle {
                            visible: slot.separator
                            x: -0.5
                            y: -height
                            width: 1
                            height: win.icon
                            color: Qt.alpha(theme.text, 0.3) // the line colour vanishes against a see-through dock
                        }

                        Image {
                            id: iconImage

                            visible: !slot.separator && !(slot.media && root.player?.trackArtUrl)
                            x: -width / 2
                            y: -height - slot.bounce
                            width: slot.size
                            height: slot.size
                            transform: [ // upright on a dock turned onto its side
                                Scale { origin.x: iconImage.width / 2; origin.y: iconImage.height / 2; yScale: win.flipped ? -1 : 1 },
                                Rotation { origin.x: iconImage.width / 2; origin.y: iconImage.height / 2; angle: -win.turn }
                            ]
                            opacity: slot.hiddenApp ? 0.65 : 1
                            // Rendered once at full size, so magnifying never re-rasterises
                            sourceSize: Qt.size(win.icon * win.maxScale, win.icon * win.maxScale)
                            source: slot.separator ? "" : root.iconOf(slot.modelData)
                            fillMode: Image.PreserveAspectFit
                            mipmap: true
                            asynchronous: slot.modelData[0] === "%" // a photo takes a while
                        }

                        // A mark for each window, up to three, and a longer one for the one in use
                        Row {
                            visible: slot.windows.length > 0
                            x: -width / 2
                            y: 5
                            spacing: 3

                            Repeater {
                                model: Math.min(3, slot.windows.length)

                                Rectangle {
                                    required property int index
                                    // Windows after the third are counted with it
                                    readonly property int used: Math.min(2, slot.windows.indexOf(root.activeWindow))

                                    width: used === index ? 16 : 4
                                    height: 4
                                    radius: 2
                                    color: slot.wanted ? theme.badge : used === index ? theme.accent : win.glass ? theme.text : theme.muted

                                    Behavior on width { NumberAnimation { duration: 120 } }
                                }
                            }
                        }

                        // The icon's square, upright, for what goes on its corners
                        Item {
                            id: iconSquare

                            x: -slot.size / 2
                            y: -slot.size - slot.bounce
                            width: slot.size
                            height: slot.size
                            transform: [
                                Scale { origin.x: iconSquare.width / 2; origin.y: iconSquare.height / 2; yScale: win.flipped ? -1 : 1 },
                                Rotation { origin.x: iconSquare.width / 2; origin.y: iconSquare.height / 2; angle: -win.turn }
                            ]

                            ClippingRectangle {
                                visible: slot.media && !!root.player?.trackArtUrl
                                anchors.fill: parent
                                anchors.margins: parent.width * 0.06
                                radius: width * 0.22
                                color: theme.raised
                                opacity: root.player?.isPlaying ? 1 : 0.6

                                Image {
                                    anchors.fill: parent
                                    asynchronous: true
                                    source: slot.media ? root.player?.trackArtUrl ?? "" : ""
                                    sourceSize: Qt.size(win.icon * win.maxScale, win.icon * win.maxScale)
                                    fillMode: Image.PreserveAspectCrop
                                }
                            }

                            // How far a download, or the song, has got
                            Rectangle {
                                visible: slot.working
                                anchors.horizontalCenter: parent.horizontalCenter
                                y: parent.height - height - 1
                                width: parent.width * 0.84
                                height: 6
                                radius: 3
                                color: Qt.alpha(theme.surface, 0.85)

                                Rectangle {
                                    x: 1
                                    y: 1
                                    width: Math.max(4, (parent.width - 2) * Math.max(0, Math.min(1, slot.progress)))
                                    height: 4
                                    radius: 2
                                    color: theme.accent

                                    Behavior on width { NumberAnimation { duration: 200 } }
                                }
                            }

                            SoundMark {
                                x: -5
                                y: -4
                                streams: config.sounds ? sounds.byApp[slot.modelData] ?? [] : []
                                muted: sounds.muted(slot.modelData)
                                active: win.visible
                                calm: !win.engaged
                                color: theme.raised
                                ink: theme.text
                            }

                            Rectangle {
                                visible: (slot.badge?.visible ?? false) && slot.badge.count > 0
                                x: parent.width - width + 5
                                y: -3
                                width: Math.max(height, badgeText.implicitWidth + 10)
                                height: 20
                                radius: 10
                                color: theme.badge

                                Text {
                                    id: badgeText

                                    anchors.centerIn: parent
                                    text: (slot.badge?.count ?? 0) > 99 ? "99+" : slot.badge?.count ?? ""
                                    color: theme.onBadge
                                    font.family: "Rubik"
                                    font.pixelSize: 12
                                    font.weight: Font.DemiBold
                                }
                        }
                        }

                        SequentialAnimation {
                            running: slot.wanted && win.visible
                            loops: 4
                            onStopped: slot.bounce = 0

                            NumberAnimation { target: slot; property: "bounce"; to: 26; duration: 210; easing.type: Easing.OutQuad }
                            NumberAnimation { target: slot; property: "bounce"; to: 0; duration: 210; easing.type: Easing.InQuad }
                            PauseAnimation { duration: 120 }
                        }

                        SequentialAnimation {
                            running: root.launching !== "" && root.launching === slot.modelData
                            onStopped: slot.bounce = 0

                            NumberAnimation { target: slot; property: "bounce"; to: 22; duration: 190; easing.type: Easing.OutQuad }
                            NumberAnimation { target: slot; property: "bounce"; to: 0; duration: 190; easing.type: Easing.InQuad }
                        }
                    }
                }

                Rectangle {
                    id: label

                    readonly property string appId: win.hot >= 0 ? root.slots[win.hot] ?? "" : ""

                    visible: appId !== "" && !popup.visible && !win.dragId && !win.aboveShooting
                    x: win.geometry.left + (win.geometry.centres[win.hot] ?? 0) - width / 2
                    y: pill.y + pill.height - 14 - win.icon * (win.geometry.scales[win.hot] ?? 1) - height - 10
                    // On a turned dock the background is laid out turned too, and the name turned back upright
                    width: win.sideways ? 30 : labelText.implicitWidth + 24
                    height: win.sideways ? labelText.implicitWidth + 24 : 30
                    radius: 10
                    color: win.glass ? "transparent" : Qt.alpha(Qt.tint(theme.raised, Qt.alpha(theme.text, 0.07)), 0.98)
                    border.width: win.glass ? 0 : 1
                    border.color: Qt.alpha(theme.text, 0.18)

                    Glass {
                        visible: win.glass
                        backdrop: backdrop
                        picture: scene
                        watch: [label.x, label.y, dock.y, scene.x, scene.y, win.turn, win.width, win.height]
                        tint: theme.raised
                        tintAmount: 0.6
                    }

                    Text {
                        id: labelText

                        anchors.centerIn: parent
                        transform: [
                            Scale { origin.x: labelText.width / 2; origin.y: labelText.height / 2; yScale: win.flipped ? -1 : 1 },
                            Rotation { origin.x: labelText.width / 2; origin.y: labelText.height / 2; angle: -win.turn }
                        ]
                        text: root.nameOf(label.appId)
                        textFormat: Text.PlainText
                        color: theme.text
                        font.family: "Rubik"
                        font.pixelSize: 13
                    }
                }

                // What is being typed
                Rectangle {
                    id: field

                    readonly property real across: Math.max(170, fieldRow.width + 36)

                    visible: root.keys && !popup.visible && !win.aboveShooting
                    x: win.rowLeft + win.rowWidth / 2 - width / 2
                    y: pill.y + pill.height - 14 - win.icon * win.maxScale - 40 - (win.sideways ? 180 : 14) - height
                    width: win.sideways ? 38 : across
                    height: win.sideways ? across : 38
                    radius: 19
                    color: win.glass ? "transparent" : Qt.alpha(theme.raised, 0.97)
                    border.width: win.glass ? 0 : 1
                    border.color: Qt.alpha(theme.line, 0.6)

                    Glass {
                        visible: win.glass
                        backdrop: backdrop
                        picture: scene
                        watch: [field.x, field.y, dock.y, scene.x, scene.y, win.turn, win.width, win.height]
                        tint: theme.raised
                        tintAmount: 0.66
                        blur: 14
                    }

                    Row {
                        id: fieldRow

                        anchors.centerIn: parent
                        spacing: 1
                        transform: [
                            Scale { origin.x: fieldRow.width / 2; origin.y: fieldRow.height / 2; yScale: win.flipped ? -1 : 1 },
                            Rotation { origin.x: fieldRow.width / 2; origin.y: fieldRow.height / 2; angle: -win.turn }
                        ]

                        Text {
                            text: finder.query
                            textFormat: Text.PlainText
                            color: theme.text
                            font.family: "Rubik"
                            font.pixelSize: 16
                            font.weight: Font.Medium
                        }

                        Rectangle {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 1.5
                            height: 18
                            color: theme.accent

                            SequentialAnimation on opacity {
                                running: field.visible
                                loops: Animation.Infinite

                                PauseAnimation { duration: 500 }
                                NumberAnimation { to: 0; duration: 80 }
                                PauseAnimation { duration: 400 }
                                NumberAnimation { to: 1; duration: 80 }
                            }
                        }

                        Text {
                            visible: !finder.query
                            leftPadding: 4
                            text: "Type to search"
                            color: theme.muted
                            font.family: "Rubik"
                            font.pixelSize: 15
                        }
                    }
                }

                // Icon being dragged off the dock
                Item {
                    id: dragIcon

                    visible: win.dragOut
                    x: win.dragPos.x
                    y: win.dragPos.y
                    transform: [
                        Scale { origin.x: dragIcon.width / 2; origin.y: dragIcon.height / 2; yScale: win.flipped ? -1 : 1 },
                        Rotation { origin.x: dragIcon.width / 2; origin.y: dragIcon.height / 2; angle: -win.turn }
                    ]

                    Image {
                        anchors.centerIn: parent
                        width: win.icon
                        height: win.icon
                        opacity: 0.8
                        sourceSize: Qt.size(width, height)
                        source: win.dragOut ? root.iconOf(win.dragId) : ""
                        fillMode: Image.PreserveAspectFit
                    }

                    Rectangle {
                        visible: config.pinned.includes(win.dragId)
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: -win.icon / 2 - height - 8
                        width: removeText.implicitWidth + 24
                        height: 30
                        radius: 15
                        color: Qt.alpha(theme.raised, 0.95)
                        border.width: 1
                        border.color: Qt.alpha(theme.line, 0.6)

                        Text {
                            id: removeText

                            anchors.centerIn: parent
                            text: "Remove"
                            color: theme.text
                            font.family: "Rubik"
                            font.pixelSize: 13
                        }
                    }
                }

                // Right-click menu, a folder's contents, or an app's windows
                Rectangle {
                    id: popup

                    readonly property bool stack: win.stackPath !== ""
                    readonly property bool preview: !win.popupOpen && win.previewId !== ""

                    visible: (win.popupOpen || preview) && !win.aboveShooting
                    // Previews glide from app to app
                    property bool settled: false

                    onPreviewChanged: settled = false
                    Behavior on x { enabled: popup.settled; NumberAnimation { duration: 170; easing.type: Easing.OutCubic } }
                    Behavior on width { enabled: popup.settled; NumberAnimation { duration: 170; easing.type: Easing.OutCubic } }

                    Timer {
                        interval: 60
                        running: popup.preview
                        onTriggered: popup.settled = true
                    }

                    // Its size upright. On a turned dock the background is laid out turned, like the dock, and what
                    // is on it turned back upright.
                    readonly property real across: preview ? (win.previewGroup?.width ?? 0) + 12 : stack ? 412 : 264
                    readonly property real tall: (preview ? win.previewGroup?.height ?? 0 : stack ? stackView.height : menuColumn.implicitHeight) + 12

                    x: Math.max(0, Math.min(parent.width - width, win.popupX - width / 2))
                    y: pill.y + pill.height - 14 - win.icon * win.maxScale - height - 6
                    width: win.sideways ? tall : across
                    height: win.sideways ? across : tall
                    radius: 14
                    color: win.glass ? "transparent" : Qt.alpha(theme.raised, 0.97)
                    border.width: win.glass ? 0 : 1
                    border.color: Qt.alpha(theme.line, 0.6)

                    Glass {
                        visible: win.glass
                        backdrop: backdrop
                        picture: scene
                        watch: [popup.x, popup.y, dock.y, scene.x, scene.y, win.turn, win.width, win.height]
                        tint: theme.raised
                        tintAmount: 0.62
                        blur: 14
                    }

                    HoverHandler {
                        id: popupHover

                        enabled: popup.visible
                    }

                    // Keep the dock underneath from following the pointer
                    MouseArea {
                        anchors.fill: parent
                        enabled: popup.preview
                        hoverEnabled: enabled
                    }

                    Item {
                        id: popupBody

                        anchors.centerIn: parent
                        width: popup.across
                        height: popup.tall
                        transform: [
                            Scale { origin.x: popupBody.width / 2; origin.y: popupBody.height / 2; yScale: win.flipped ? -1 : 1 },
                            Rotation { origin.x: popupBody.width / 2; origin.y: popupBody.height / 2; angle: -win.turn }
                        ]

                        Item {
                            visible: popup.preview
                            x: 6
                            y: 6
                            width: parent.width - 12
                            height: parent.height - 12
                            clip: true

                            MediaCard {
                            anchors.horizontalCenter: parent.horizontalCenter
                            z: current ? 1 : 0
                            player: config.media ? root.player : null
                            theme: theme
                            current: win.previewId === "&media"
                            showBars: config.visualizer
                            node: current ? sounds.byApp[root.appOfPlayer(player)]?.[0] ?? null : null
                            onCurrentChanged: if (current) win.previewGroup = this
                            onRaised: root.raisePlayer()
                        }

                        // One row of cards per app, so the next app's can fade in over the last one's
                            Repeater {
                                model: ScriptModel {
                                    values: win.picturing && config.previews ? Object.keys(root.windowsByApp) : []
                                }

                                Column {
                                    id: group

                                    required property string modelData

                                    // As many as fit, shrinking to make room; the menu lists the rest
                                    readonly property var windows: (root.windowsByApp[modelData] ?? []).slice(0, Math.floor(win.previewRoom / 176))
                                    readonly property real cardWidth: Math.min(340, win.previewRoom / Math.max(1, windows.length) - 20)
                                    readonly property bool current: win.previewId === modelData
                                    readonly property var player: root.playerOf(modelData)

                                    // A browser has no player for some seconds between two songs. What it played
                                    // keeps its place, or the preview would shrink away from under the pointer.
                                    property var song: ({})
                                    readonly property bool plays: !!player || between.running

                                    function hear(): void {
                                        if (player?.trackTitle)
                                            song = { title: player.trackTitle, artist: player.trackArtist ?? "", art: player.trackArtUrl ?? "" };
                                    }

                                    onPlayerChanged: {
                                        hear();
                                        if (player)
                                            between.stop();
                                        else if (song.title)
                                            between.restart();
                                    }

                                    Connections {
                                        target: group.player

                                        function onPostTrackChanged(): void {
                                            group.hear();
                                        }

                                        function onTrackTitleChanged(): void {
                                            group.hear();
                                        }

                                        function onTrackArtUrlChanged(): void {
                                            group.hear();
                                        }
                                    }

                                    Timer {
                                        id: between

                                        interval: 5000
                                        onTriggered: group.song = {}
                                    }

                                    function claim(): void {
                                        if (current)
                                            win.previewGroup = this;
                                    }

                                    Component.onCompleted: {
                                        claim();
                                        hear();
                                    }
                                    onCurrentChanged: claim()

                                    anchors.horizontalCenter: parent.horizontalCenter
                                    z: current ? 1 : 0
                                    visible: opacity > 0
                                    opacity: current ? 1 : 0

                                    Behavior on opacity { NumberAnimation { duration: group.current ? 120 : 200; easing.type: group.current ? Easing.OutQuad : Easing.InQuad } }

                                    Row {
                                        id: cards

                                        anchors.horizontalCenter: parent.horizontalCenter

                                        Repeater {
                                            model: ScriptModel {
                                                values: group.windows
                                            }

                                            PreviewCard {
                                                app: group.modelData
                                                enabled: group.current
                                                live: group.visible
                                                maxWidth: group.cardWidth
                                            }
                                        }
                                    }

                                    // What it plays, and the buttons for it. They are at the right, where they
                                    // stay when it is paused, so that the same place starts it again.
                                    Item {
                                        id: playing

                                        readonly property real from: art.visible ? 54 : 8

                                        visible: group.plays
                                        enabled: group.current
                                        width: Math.max(300, cards.width)
                                        height: 52

                                        Rectangle {
                                            x: 8
                                            width: parent.width - 16
                                            height: 1
                                            color: Qt.alpha(theme.text, 0.08)
                                        }

                                        ClippingRectangle {
                                            id: art

                                            visible: cover.status === Image.Ready
                                            x: 8
                                            y: 9
                                            width: 36
                                            height: 36
                                            radius: 6
                                            color: "transparent"

                                            Image {
                                                id: cover

                                                anchors.fill: parent
                                                asynchronous: true
                                                fillMode: Image.PreserveAspectCrop
                                                sourceSize: Qt.size(72, 72)
                                                source: group.song.art ?? ""
                                            }
                                        }

                                        Column {
                                            anchors.verticalCenter: art.verticalCenter
                                            x: playing.from
                                            width: (wave.visible ? wave.x : groupButtons.x) - x - 8
                                            spacing: 1

                                            Text {
                                                width: parent.width
                                                text: group.song.title ?? ""
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                                color: theme.text
                                                font.family: "Rubik"
                                                font.pixelSize: 13
                                                font.weight: Font.DemiBold
                                            }

                                            Text {
                                                visible: text !== ""
                                                width: parent.width
                                                text: group.song.artist ?? ""
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                                color: theme.muted
                                                font.family: "Rubik"
                                                font.pixelSize: 12
                                            }
                                        }

                                        Bars {
                                            id: wave

                                            visible: config.visualizer && active
                                            anchors.verticalCenter: art.verticalCenter
                                            x: groupButtons.x - width - 8
                                            width: 52
                                            height: 20
                                            active: group.current && config.visualizer && (group.player?.isPlaying ?? false)
                                            node: sounds.byApp[group.modelData]?.[0] ?? null
                                            ink: theme.accent
                                        }

                                        MediaButtons {
                                            id: groupButtons

                                            anchors.verticalCenter: art.verticalCenter
                                            x: parent.width - width - 4
                                            player: group.player
                                            theme: theme
                                            all: !group.player
                                        }
                                    }
                                }
                            }
                        }

                        Column {
                            id: menuColumn

                            visible: win.menuOpen && !popup.stack
                            x: 6
                            y: 6
                            width: parent.width - 12

                            Repeater {
                                model: win.menuRows

                                MenuRow {
                                    width: menuColumn.width
                                }
                            }
                        }

                        Column {
                            id: stackView

                            visible: popup.stack
                            x: 6
                            y: 6
                            width: parent.width - 12

                            Text {
                                visible: !stackFiles.count
                                width: parent.width
                                height: 60
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                                text: "Empty"
                                color: theme.muted
                                font.family: "Rubik"
                                font.pixelSize: 13
                            }

                            GridView {
                                id: stackGrid

                                width: parent.width
                                height: Math.min(4, Math.ceil(stackFiles.count / 4)) * cellHeight
                                cellWidth: 100
                                cellHeight: 104
                                clip: true
                                boundsBehavior: Flickable.StopAtBounds
                                delegate: StackItem {}

                                model: FolderListModel {
                                    id: stackFiles

                                    // Newest first
                                    folder: popup.stack ? root.fileUrl(win.stackPath) : ""
                                    sortField: FolderListModel.Time
                                    showDirs: true
                                    nameFilters: ["*"]
                                }
                            }

                            MenuRow {
                                width: parent.width
                                index: -1
                                modelData: ({ text: "Open in File Manager", run: () => root.openFolder(root.fileUrl(win.stackPath)) })
                            }
                        }
                    }
                }
            }
        }
    }

    LazyLoader {
        id: statusLoader

        active: config.clock && root.open

        Status {
            shell: root
            config: config
            theme: theme
            dock: win
            visible: true
        }
    }

    LazyLoader {
        active: root.settingsOpen

        Settings {
            shell: root
            config: config
            theme: theme
            dock: win
            screen: win.screen
            visible: true
            onDismissed: root.settingsOpen = false
        }
    }

    LazyLoader {
        active: root.startOpen

        Start {
            shell: root
            config: config
            theme: theme
            dock: win
            screen: win.screen
            visible: true
            onDismissed: root.startOpen = false
        }
    }

    // A JSON file that may not exist, read again whenever it changes
    component ThemeFile: FileView {
        required property var read
        property bool missing: false
        readonly property bool opened: root.open

        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoadFailed: missing = true
        // A file in a folder that didn't exist either can't be watched, so look again now and then
        onOpenedChanged: if (opened && missing) reload()
        onLoaded: {
            missing = false;
            try {
                read(JSON.parse(text()));
            } catch (e) {
                console.warn(`Ignoring unreadable ${path}:`, e);
            }
        }
    }

    // A live picture of one window; click to go to it
    component PreviewCard: Rectangle {
        id: card

        required property var modelData
        property string app
        property bool live
        property real maxWidth
        readonly property real maxHeight: Math.round(maxWidth * 0.5625)

        // Fitted to the window's shape
        readonly property real ratio: capture.ratio || 16 / 9
        readonly property real thumbWidth: Math.min(maxWidth, maxHeight * ratio)

        width: Math.max(150, thumbWidth) + 20
        height: maxHeight + 44
        radius: 11
        color: Qt.alpha(theme.text, cardHover.hovered ? 0.1 : 0)

        HoverHandler {
            id: cardHover
        }

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.LeftButton | Qt.MiddleButton
            onClicked: mouse => mouse.button === Qt.MiddleButton ? card.modelData.close() : root.focusWindow(card.modelData)
        }

        ClippingRectangle {
            id: thumb

            x: (parent.width - width) / 2
            y: 34 + (card.maxHeight - height) / 2
            width: card.thumbWidth
            height: width / card.ratio
            radius: 8
            color: theme.surface

            Picture {
                id: capture

                desk: root.desk
                source: card.modelData
                live: card.live
                // Drawn large and shrunk with mipmaps, as shrinking in one step leaves text jagged
                limit: Qt.size(card.maxWidth / scale, card.maxHeight / scale)
                width: thumb.width / scale
                height: thumb.height / scale
                scale: 0.5
                transformOrigin: Item.TopLeft
                layer.enabled: true
                layer.mipmap: true
                layer.smooth: true
            }
        }

        // A window that has only just opened can't be pictured yet
        Timer {
            property int tries: 0

            interval: 300
            repeat: true
            running: !capture.hasContent && tries < 8
            onTriggered: {
                tries++;
                capture.retry();
            }
        }

        Image {
            visible: !capture.hasContent
            anchors.centerIn: thumb
            width: 48
            height: 48
            sourceSize: Qt.size(96, 96)
            source: visible && card.app ? root.iconOf(card.app) : ""
        }

        // Its name above, with the button that closes it
        Image {
            id: sign

            visible: status === Image.Ready
            x: 11
            y: 8
            width: 18
            height: 18
            sourceSize: Qt.size(36, 36)
            source: card.app ? root.iconOf(card.app) : ""
        }

        Text {
            x: sign.visible ? 36 : 11
            y: 17 - height / 2
            width: parent.width - x - (cardHover.hovered ? 36 : 12)
            text: card.modelData?.title || root.nameOf(card.app)
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: theme.text
            font.family: "Rubik"
            font.pixelSize: 13
            font.weight: Font.Medium
        }

        Rectangle {
            visible: cardHover.hovered
            x: parent.width - 32
            y: 6
            width: 24
            height: 22
            radius: 7
            color: closeMouse.containsMouse ? theme.badge : "transparent"

            Text {
                anchors.centerIn: parent
                text: "\u2715"
                color: closeMouse.containsMouse ? theme.onBadge : theme.text
                font.pixelSize: 11
            }

            MouseArea {
                id: closeMouse

                anchors.fill: parent
                hoverEnabled: true
                onClicked: card.modelData.close()
            }
        }
    }

    component StackItem: Rectangle {
        id: item

        required property string fileName
        required property string filePath
        required property string fileSuffix
        required property bool fileIsDir

        readonly property bool picture: !fileIsDir && root.isPicture(fileName)

        function open(): void {
            if (fileIsDir) {
                root.openFolder(root.fileUrl(filePath));
            } else {
                Quickshell.execDetached(["xdg-open", filePath]);
                root.hide();
            }
        }

        width: 100
        height: 104
        radius: 10
        color: Qt.alpha(theme.text, itemMouse.containsMouse || root.keys && GridView.isCurrentItem ? 0.12 : 0)

        Image {
            id: preview

            anchors.horizontalCenter: parent.horizontalCenter
            y: 8
            width: 56
            height: 56
            asynchronous: true
            sourceSize: Qt.size(112, 112)
            source: item.picture ? root.fileUrl(item.filePath) : Quickshell.iconPath(item.fileIsDir ? "folder" : root.fileIcon(item.fileName), "text-x-generic")
            fillMode: Image.PreserveAspectFit
        }

        Text {
            y: 68
            x: 6
            width: parent.width - 12
            horizontalAlignment: Text.AlignHCenter
            text: item.fileName
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
            color: theme.text
            font.family: "Rubik"
            font.pixelSize: 11
        }

        MouseArea {
            id: itemMouse

            anchors.fill: parent
            hoverEnabled: true
            onClicked: item.open()
        }
    }

    component MenuRow: Rectangle {
        id: row

        required property var modelData
        required property int index
        readonly property bool divider: !modelData.text

        implicitHeight: divider ? 9 : rowText.lineCount > 1 ? 44 : 30
        radius: 7
        color: Qt.alpha(theme.text, !divider && (rowMouse.containsMouse || win.menuOpen && index >= 0 && win.menuIndex === index) ? 0.11 : 0)

        Loader {
            readonly property var signs: row.modelData.signs ?? root.signsOf(row.modelData.text)

            active: !row.divider && !row.modelData.checked && signs.length > 0
            anchors.verticalCenter: parent.verticalCenter
            x: 10

            sourceComponent: Sign {
                names: row.modelData.signs ?? root.signsOf(row.modelData.text)
                ink: Qt.alpha(theme.text, rowMouse.containsMouse ? 0.95 : 0.7)
            }
        }

        Rectangle {
            visible: row.divider
            anchors.centerIn: parent
            width: parent.width - 16
            height: 1
            color: Qt.alpha(theme.text, 0.1)
        }

        Text {
            visible: row.modelData.checked ?? false
            anchors.verticalCenter: parent.verticalCenter
            x: 12
            text: "\u2713"
            color: theme.accent
            font.pixelSize: 13
        }

        Rectangle {
            visible: !!row.modelData.swatch
            anchors.verticalCenter: parent.verticalCenter
            x: parent.width - width - 10
            width: 16
            height: 16
            radius: 8
            color: row.modelData.swatch ?? "transparent"
            border.width: 1
            border.color: theme.muted
        }

        Text {
            id: rowText

            visible: !row.divider
            anchors.verticalCenter: parent.verticalCenter
            x: 36
            width: parent.width - (row.modelData.swatch ? 72 : 46)
            text: row.modelData.text ?? ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
            // A window's long title gets a second line rather than being cut
            wrapMode: Text.Wrap
            maximumLineCount: 2
            color: theme.text
            font.family: "Rubik"
            font.pixelSize: 13
        }

        MouseArea {
            id: rowMouse

            anchors.fill: parent
            enabled: !row.divider
            hoverEnabled: true
            onClicked: {
                const run = row.modelData.run;
                if (!run())
                    win.closePopup();
            }
        }
    }
}
