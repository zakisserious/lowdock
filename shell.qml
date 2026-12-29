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

    // The dock in use. With one on every screen, that is where the pointer last was
    property var taken: null
    readonly property var win: config.everyScreen ? taken ?? mainDock : mainDock

    property bool open: false
    readonly property bool shown: mainDock.out || others.instances.some(d => d.out)
    property var edgeScreen: null // screen whose reveal strip the pointer is on
    readonly property bool atEdge: edgeScreen !== null
    readonly property string version: "1.8.4"
    readonly property alias updater: updates
    property bool settingsOpen: false
    property bool startOpen: false
    property bool startThere: false // also while it goes back into its button
    onStartOpenChanged: if (startOpen) startThere = true
    readonly property bool panelOpen: settingsOpen || startOpen
    readonly property var used: finder.used // app id -> times opened, for the Start menu
    property bool keys: false // being used from the keyboard, after `lowdock keys`
    property string launching: ""
    property var dragOrder: null // pinned apps as they'd be if the dragged icon were dropped now
    property string dragNear: "" // app or folder it is over
    property string dragOnto: "" // that, once it is held there for a moment: it would go into a folder with it
    property var badges: ({}) // app id -> unread count
    // The dock takes focus only for the keyboard or its settings. Some desktops then call no window
    // active, so keep to the last one meanwhile.
    readonly property var activeWindow: desk.activeWindow ?? (win.typing || win.givingBack ? lastActive : null)
    property var lastActive: null
    readonly property string home: Quickshell.env("HOME")
    readonly property string configDir: `${Quickshell.env("XDG_CONFIG_HOME") || home + "/.config"}/lowdock`
    readonly property string trashDir: `${Quickshell.env("XDG_DATA_HOME") || home + "/.local/share"}/Trash`

    // The desktop this runs on; see desktops/
    readonly property var desk: deskLoader.item ?? noDesk

    Connections {
        target: root.desk

        function onActiveWindowChanged(): void {
            if (root.desk.activeWindow || !win.typing && !win.givingBack)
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

        function isOn(window: var, screen: var): bool {
            return true;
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
        value: root.shown && root.glassy || !config.autoHide || config.showOnEmpty
    }

    Binding {
        target: root.desk
        property: "near"
        value: root.shown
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

    // Those the dock on a screen shows. An app that is kept on it still goes to its windows on another
    // screen if it has none here.
    function windowsOn(screen: var): var {
        if (!config.everyScreen || !config.ownWindows || !screen || Quickshell.screens.length < 2)
            return windowsByApp;
        const map = {};
        for (const id in windowsByApp) {
            const here = windowsByApp[id].filter(w => desk.isOn(w, screen));
            if (here.length || config.pinned.includes(id))
                map[id] = here.length ? here : windowsByApp[id];
        }
        return map;
    }

    // An app's windows for the dock in use. The Start menu and search have apps that aren't on it.
    function windowsOf(id: string): var {
        return win.windowsByApp[id] ?? windowsByApp[id] ?? [];
    }

    // ---- Folders of pinned apps ----
    // "groups" names each folder and lists its apps; "pinned" stays the flat list of every app
    function arrayOf(value: var): var {
        return Array.isArray(value) ? value : value && typeof value.length === "number" ? Array.from(value) : [];
    }

    function groupsList(): var {
        return arrayOf(config.groups).filter(g => g && typeof g.name === "string" && g.name && g.apps !== undefined).map(g => ({ name: g.name, apps: arrayOf(g.apps) }));
    }

    function isGroup(id: string): bool {
        return id[0] === "/" && groupsList().some(g => "/" + g.name === id);
    }

    function groupFor(id: string): var {
        return groupsList().find(g => "/" + g.name === id) ?? null;
    }

    function groupApps(id: string): var {
        return groupFor(id)?.apps ?? [];
    }

    function groupOf(app: string): var {
        return groupsList().find(g => g.apps.includes(app)) ?? null;
    }

    function freeGroupName(name: string, except: string): string {
        let free = name;
        for (let i = 2; groupsList().some(g => g.name === free && "/" + g.name !== except); i++)
            free = `${name} ${i}`;
        return free;
    }

    // Where the pinned apps go, each group in the place of its first app
    function pinnedSlots(base: var): var {
        const out = [];
        for (const id of base) {
            const g = groupOf(id);
            if (g) {
                const gid = "/" + g.name;
                if (!out.includes(gid))
                    out.push(gid);
            } else {
                out.push(id);
            }
        }
        return out;
    }

    function joinGroup(id: string, onto: string): void {
        if (!config.pinned.includes(id) || id === onto)
            return;
        const groups = groupsList().map(g => ({ name: g.name, apps: [...g.apps] }));
        const target = groups.find(g => "/" + g.name === onto);
        if (target) {
            if (!target.apps.includes(id))
                target.apps.push(id);
        } else if (config.pinned.includes(onto)) {
            const at = groups.find(g => g.apps.includes(onto));
            if (at && !at.apps.includes(id))
                at.apps.push(id);
            else if (!at)
                groups.push({ name: freeGroupName("Folder", ""), apps: [onto, id] });
        } else {
            return;
        }
        set("groups", groups);
    }

    // Out of its folder. One app left alone comes out too; pinned keeps it
    function takeOutOfGroup(app: string, id: string): void {
        const g = groupFor(id);
        if (!g || !g.apps.includes(app))
            return;
        const left = g.apps.filter(a => a !== app);
        const groups = groupsList().filter(x => x.name !== g.name).map(x => ({ name: x.name, apps: [...x.apps] }));
        if (left.length > 1)
            groups.push({ name: g.name, apps: left });
        set("groups", groups);
    }

    function takeAllOutOfGroup(id: string): void {
        const g = groupFor(id);
        if (g)
            set("groups", groupsList().filter(x => x.name !== g.name));
    }

    function renameGroup(id: string, to: string): string {
        const g = groupFor(id), name = to.trim();
        if (!g || !name || "/" + name === id)
            return id;
        const free = freeGroupName(name, id);
        set("groups", groupsList().map(x => x.name === g.name ? { name: free, apps: [...x.apps] } : x));
        return "/" + free;
    }

    // What the dock shows, left to right: pinned apps, other running apps, then folders ("@/path")
    // and the Trash ("@trash"). Ids starting with "|" are dividers, "&media" is what's playing, "&search" opens search, and
    // while searching there are answers ("=42") and web searches ("?words"). App folders on the dock are "/Name".
    readonly property list<string> slots: {
        return finder.query ? finder.results : slotsFor(win.windowsByApp);
    }

    function slotsFor(windows: var): var {
        const flat = config.pinned.filter(id => entryFor(id) || windows[id]);
        const pinned = dragOrder ?? pinnedSlots(flat);
        const running = Object.keys(windows).filter(id => !pinned.some(p => p === id || isGroup(p) && groupApps(p).includes(id)));
        const places = [...tools.ids, ...config.folders.map(f => "@" + f.replace(/^~(?=\/|$)/, home))];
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
        if (isGroup(id))
            return groupFor(id)?.name ?? id.slice(1);
        if (tools.has(id))
            return tools.nameOf(id);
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
        return isPlace(id) ? id.split("/").pop() || "/" : entryFor(id)?.name ?? (id.startsWith("steam_app_") && windowsByApp[id]?.[0]?.title || id);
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

    // The dock's own things are drawn in the theme's colours, from a picture that has only their shape
    function shapeOf(id: string): string {
        const name = !shaders ? "" : id === "@trash" ? trashFiles.count ? "trash-full" : "trash" : id === "&shelf" ? tools.iconOf(id).includes("full") ? "shelf-full" : "shelf" : id === "&clipboard" ? "clipboard" : isPlace(id) ? /download/i.test(nameOf(id)) ? "downloads" : "folder" : "";
        return name && Qt.resolvedUrl(`own-${name}.svg`).toString();
    }

    function iconOf(id: string): string {
        if (tools.has(id))
            return tools.iconOf(id);
        if (id[0] === "!" || id === "&timer")
            return Quickshell.iconPath(finder.actionIcon(id), "preferences-system");
        if (id === "&search")
            return Qt.resolvedUrl("search.svg").toString();
        if (id === "&start")
            return Qt.resolvedUrl("start.svg").toString();
        if (id === "&media")
            return player?.trackArtUrl || Quickshell.iconPath(entryOfPlayer(player)?.icon ?? "multimedia-player", "audio-x-generic");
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
        if (isGame(id) && !entryFor(id))
            return Quickshell.iconPath(id.replace("app", "icon"), true) || (gameIcons[id] ? fileUrl(gameIcons[id]) : Quickshell.iconPath("applications-games", "application-x-executable"));
        return Quickshell.iconPath(entryFor(id)?.icon ?? id, "application-x-executable");
    }

    // Windows games that run with Proton are only known by a number, or as "default" outside of Steam. Their
    // icon is in the game itself; see game-icon.py.
    property var gameIcons: ({}) // app id -> path, or "" if there is none
    readonly property string games: Object.keys(windowsByApp).filter(id => isGame(id) && !entryFor(id)).join(" ")
    onGamesChanged: {
        // "default" may be another game next time
        const open = games.split(" ");
        const kept = {};
        for (const id in gameIcons)
            if (open.includes(id))
                kept[id] = gameIcons[id];
        gameIcons = kept;
        findGames();
    }

    function isGame(id: string): bool {
        return /^steam_app_\w+$/.test(id);
    }

    function findGames(): void {
        const wanted = games.split(" ").filter(id => id && gameIcons[id] === undefined);
        if (gameFinder.running || !wanted.length)
            return;
        gameFinder.command = ["python3", `${Quickshell.shellDir}/game-icon.py`, ...wanted];
        gameFinder.running = true;
    }

    Process {
        id: gameFinder

        stdout: StdioCollector {
            onStreamFinished: {
                const found = Object.assign({}, root.gameIcons);
                for (const id of gameFinder.command.slice(2))
                    found[id] = "";
                for (const line of text.split("\n")) {
                    const [id, path] = line.split("\t");
                    if (path)
                        found[id] = path;
                }
                root.gameIcons = found;
                moreGames.restart();
            }
        }
    }

    // Another may have been opened meanwhile
    Timer {
        id: moreGames

        interval: 100
        onTriggered: root.findGames()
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

    // The shelf, clipboard, weather and system stats
    readonly property Tools tools: Tools {
        shell: root
        config: root.settings
        seen: mainDock.visible || others.instances.some(d => d.visible)
    }
    readonly property var settings: config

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
        interval: root.shown ? 250 : Math.max(50, timers.ends - Date.now())
        repeat: true
        running: timers.running && timers.left > 0
        onTriggered: {
            timers.left = Math.max(0, Math.ceil((timers.ends - Date.now()) / 1000));
            if (timers.left)
                return;
            Quickshell.execDetached(["notify-send", "-a", "lowdock", "-i", "alarm-symbolic", "Time's up", `Your ${timers.say(timers.length)} timer has finished`]);
            root.live.note(["alarm-symbolic", "appointment-soon-symbolic"], "Time's up", `Your ${timers.say(timers.length)} timer`, 8000);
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
        active: (config.sounds || win.engaged) && root.shown
    }

    readonly property Beat beat: Beat {
        // Without shaders only the icons can move
        active: config.dance && root.shown && (config.danceIcons || root.shaders) && (root.player?.isPlaying ?? false)
        light: root.light
    }

    readonly property bool light: effects.light
    readonly property bool glassy: config.glass && !light
    readonly property bool shaders: Quickshell.env("QT_QUICK_BACKEND") !== "software"

    Effects {
        id: effects

        wanted: config.effects
        moving: root.beat.active || win.slide > 0 && win.slide < 1
        busy: loginTimer.running
    }

    readonly property Still still: Still {
        desk: root.desk.name
        asking: root.settingsOpen
    }

    function isKept(id: string): bool {
        return config.pinned.includes(id);
    }

    readonly property Live live: Live {
        shell: root
        active: config.live && root.shown
        volumes: config.liveVolume
        singing: config.lyrics && config.lyricsDrop && root.shown && root.lyrics.found === "found" && (root.player?.isPlaying ?? false)
    }

    readonly property Lyrics lyrics: Lyrics {
        plain: root.light
        player: root.player
        active: config.lyrics
        always: config.lyricsDrop && root.shown && (root.player?.isPlaying ?? false)
    }

    readonly property Floater floater: Floater {
        shell: root
        config: config
        theme: theme
        lyrics: root.lyrics
    }

    function soundOf(player: var): var {
        return sounds.byApp[appOfPlayer(player)]?.[0] ?? null;
    }

    function timeOf(seconds: int): string {
        return timers.say(seconds);
    }

    // The one playing, or else the one that last was
    property var lastPlayer: null
    readonly property var player: {
        const all = Mpris.players.values.filter(p => p.trackTitle);
        return all.find(p => p.isPlaying) ?? (all.includes(lastPlayer) ? lastPlayer : null) ?? all[0] ?? null;
    }
    onPlayerChanged: if (player?.isPlaying) lastPlayer = player

    // A browser started by another app can say it is that app, so its own name counts for more
    function entryOfPlayer(p: var): DesktopEntry {
        const find = name => name ? DesktopEntries.heuristicLookup(name) : null;
        const name = (p?.identity ?? "").toLowerCase();
        const said = find(p?.desktopEntry);
        if (said?.name.toLowerCase() === name)
            return said;
        return DesktopEntries.applications.values.find(e => name && e.name.toLowerCase() === name) ?? said ?? find(name);
    }

    function appOfPlayer(p: var): string {
        return entryOfPlayer(p)?.id ?? "";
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
        running: root.shown && config.media && (root.player?.isPlaying ?? false)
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
        let ready = false;
        if (config.everyScreen) {
            if (!mainDock.home)
                mainDock.place(screen);
            const dock = dockOn(screen);
            ready = dock !== win && dock.out && dock.visible; // it has its picture already
            win.closePopup();
            taken = dock;
        } else {
            mainDock.place(screen);
        }
        win.hovering = false;
        win.closePopup();
        closeTimer.stop();
        launching = "";
        if (!ready)
            win.arrive();
        open = true;
    }

    function dockOn(screen: var): var {
        return config.everyScreen ? others.instances.find(d => d.home === screen) ?? mainDock : mainDock;
    }

    // With a dock on every screen, the pointer has come to another one. While something is open on the
    // last, that takes a click.
    function take(dock: var, clicked: bool): void {
        if (!config.everyScreen || dock === win || !clicked && (keys || panelOpen || win.popupOpen || win.holding))
            return;
        keys = false;
        settingsOpen = false;
        startOpen = false;
        summoned = false;
        win.closePopup();
        taken = dock;
        open = true;
    }

    // Whether a dock that isn't in use is out on this screen
    function restsOn(screen: var): bool {
        return !config.autoHide || config.showOnEmpty && !blocked(screen);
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
        const dock = dockOn(screen);
        const placed = desk.covered(screen) ? null : desk.placedOn(screen);
        if (!placed)
            return true;
        const r = desk.reservedOn(screen);
        const deep = r[dock.edge] + 8 + dock.pillHeight;
        const long = dock.rowWidth + dock.pad * 2;
        const w = screen.width, h = screen.height;
        const x = dock.edge === 0 ? 0 : dock.edge === 2 ? w - deep : (w + r[0] - r[2] - long) / 2;
        const y = dock.sideways ? (h + r[1] - r[3] - long) / 2 : h - deep;
        const right = x + (dock.sideways ? deep : long), bottom = y + (dock.sideways ? long : deep);
        return placed.some(p => !config.ignored.includes(p.appId) && (!p.known || p.fullscreen || p.x < right && p.x + p.width > x && p.y < bottom && p.y + p.height > y));
    }

    // A screen where nothing is in the dock's way, so it stays out
    readonly property ShellScreen restScreen: {
        if (!config.autoHide || !config.showOnEmpty)
            return null;
        if (config.everyScreen)
            return win.home && !blocked(win.home) ? win.home : null;
        const free = Quickshell.screens.filter(s => !blocked(s));
        return free.find(s => open && s === win.screen) ?? free.find(s => s === desk.focusedScreen) ?? free[0] ?? null;
    }
    readonly property bool resting: open && restScreen !== null && win.screen === restScreen

    // Brought out in front of a fullscreen window by holding the pointer at the edge, with hiding off
    property bool summoned: false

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
        if (config.everyScreen && !mainDock.home)
            mainDock.place(focusedScreen());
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
            if (!screens.length)
                return;
            if (config.everyScreen) {
                if (!screens.includes(mainDock.home))
                    mainDock.place(screens[0]);
                if (config.autoHide || root.open)
                    return;
            } else if (screens.includes(win.screen)) {
                return;
            }
            root.open = false;
            root.keys = false;
            root.settingsOpen = false;
            root.startOpen = false;
            root.summoned = false;
            win.closePopup();
            mainDock.place(screens[0]);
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
        if (isGroup(id)) {
            win.openGroup(id);
            return;
        }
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
        if (tools.has(id)) {
            win.openTool(id);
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
        const windows = windowsOf(id);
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
{
                const to = Math.max(0, Math.min(1, player.volume - step * 0.05));
                player.volume = to;
                live.volume(to, false);
            }
            return;
        }
        const windows = windowsOf(id).filter(w => !isHidden(w));
        if (windows.length)
            windows[((windows.indexOf(activeWindow) + step) % windows.length + windows.length) % windows.length].activate();
    }

    // In a menu: a slider for how loud an app is, and to mute it
    function volumeRows(app: string): var {
        return [{ text: "Volume", app, turn: by => sounds.change(app, by), run: () => { sounds.toggle(app); return true; } }, { text: "Mute", checked: sounds.muted(app), run: () => sounds.toggle(app) }];
    }

    // With Ctrl held it is how loud that app is, and nothing else
    function turn(id: string, step: int): void {
        const app = id === "&media" ? appOfPlayer(player) : id;
        if (sounds.byApp[app]) {
            sounds.change(app, -step * 0.05);
            live.volumeOf(app, sounds.loudness(app), sounds.muted(app));
        } else if (id === "&media") {
            scroll(id, step);
        }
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
            execute(entry);
    }

    // An app or one of its actions, without what is set only for the dock
    function execute(what: var): void {
        const environment = { MALLOC_CONF: null };
        if (Quickshell.env("LOWDOCK_AGAIN")) {
            environment.QT_QUICK_BACKEND = null;
            environment.LOWDOCK_AGAIN = null;
        }
        Quickshell.execDetached({ command: what.command, workingDirectory: what.workingDirectory ?? "", environment });
    }

    function isHidden(window: var): bool {
        return desk.isHidden(window);
    }

    function hideApp(id: string): void {
        for (const w of windowsOf(id))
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
        if (id === "&shelf" && tools.shelf) {
            tools.shelf.add(files);
            return;
        }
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
        const active = slots.findIndex(id => win.windowsByApp[id]?.includes(activeWindow));
        win.select(active >= 0 ? active : win.nextSlot(-1, 1));
    }

    // Solid, see-through or liquid glass
    function setLook(look: int): void {
        set("glass", look === 2);
        set("opacity", [1, 0.65, null][look]);
    }

    function usePreset(p: var): void {
        set(theme.own, coloursOf(p));
    }

    function coloursOf(p: var): var {
        return { surface: p.surface, raised: p.raised, text: p.text, muted: p.muted, line: p.line, accent: p.accent, accent2: p.accent2 };
    }

    // The first time, the colours in use stay for the half of the day that they suit, and the other half gets a preset
    function setDayNight(on: bool): void {
        if (on && !Object.keys(config.dayColors).length && !Object.keys(config.nightColors).length) {
            const light = theme.surface.hslLightness > 0.55;
            const preset = name => coloursOf(theme.presets.find(p => p.name === name));
            const now = config.colors;
            config.dayColors = light ? now : preset("White");
            config.nightColors = light ? preset("Black") : now;
        }
        set("dayNight", on);
    }

    // Stays open, so colours can be tried one after another. Takes the opacity because config still
    // reads back the old one just after it is set to null.
    function colourMenu(opacity: var): var {
        const again = alpha => {
            win.menuRows = colourMenu(alpha);
            return true;
        };
        const current = config[theme.own].surface ?? "";
        const seeThrough = !config.glass && (opacity ?? theme.caelestiaAlpha) < 1;
        return [
            {
                text: "Follow My Theme",
                checked: !Object.keys(config[theme.own]).length,
                run: () => {
                    set(theme.own, {});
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
        const windows = windowsOf(id);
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

        if (isGroup(id))
            return [
                { text: "Open", run: () => {
                    win.openGroup(id);
                    return true;
                } },
                { text: "Rename", run: () => {
                    win.openGroup(id, true);
                    return true;
                } },
                { text: "Take all out", run: () => takeAllOutOfGroup(id) }
            ];
        if (tools.has(id))
            return tools.menuFor(id);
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
        if (id === "&media") {
            const app = appOfPlayer(player);
            return [
                { text: player?.isPlaying ? "Pause" : "Play", run: () => player?.togglePlaying() },
                { text: "Next", run: () => player?.next() },
                { text: "Previous", run: () => player?.previous() },
                {},
                ...(sounds.byApp[app] ? [...volumeRows(app), {}] : []),
                { text: floater.open ? "Put the Player Away" : "Float the Player", signs: ["window-new-symbolic", "window-restore-symbolic"], run: () => floater.toggle() },
                { text: `Go to ${player?.identity ?? "Player"}`, run: () => raisePlayer() },
                { text: "Remove from Dock", run: () => set("media", false) }
            ];
        }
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
        const windows = windowsOf(id);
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
                    execute(a);
                    hide();
                }
            });
        if (entry)
            rows.push({});

        if (sounds.byApp[id])
            rows.push(...volumeRows(id), {});

        rows.push({ text: config.pinned.includes(id) ? "Remove from Dock" : "Keep in Dock", run: () => togglePin(id) });
        if (entry)
            rows.push({ text: "Open at Login", checked: config.openAtLogin.includes(id), run: () => toggleLogin(id) });
        rows.push(add);
        if (windows.length)
            rows.push({
                text: "Never Show in Dock",
                run: () => {
                    removeFromGroup(id);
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
                    for (const w of [...windowsOf(id)])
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

    function reloadSettings(): void {
        configFile.reload();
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
        property bool asked: false // with the button in the settings, which also works when it isn't told by itself
        property bool failed: false
        readonly property bool checking: asking.running && asked
        readonly property string says: newer ? `Version ${newest} is out` : checking ? "Checking\u2026" : !asked ? "" : failed ? "Couldn't reach GitHub" : "This is the newest version"
        readonly property bool newer: {
            const a = newest.split(".").map(Number), b = root.version.split(".").map(Number);
            const i = a.findIndex((n, i) => n !== b[i]);
            return (config.updates || asked) && /^\d+\.\d+\.\d+$/.test(newest) && i >= 0 && a[i] > b[i];
        }
        readonly property var rows: !newer ? [] : [working ? { text: "Updating lowdock\u2026", run: () => {} } : { text: `Update to lowdock ${newest}`, run: () => go() }, {}]

        function check(): void {
            if (asking.running)
                return;
            asked = true;
            asking.now = "now";
            asking.running = true;
        }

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
            if (asking.running)
                return;
            asking.now = "";
            asking.running = true;
        }
    }

    Process {
        id: asking

        property string now // or else it is asked at most once a day

        command: ["sh", "-c", 'c=$1/lowdock; [ -x "$c" ] || c=lowdock; exec "$c" newest $2', "sh", Quickshell.shellDir, now]

        stdout: StdioCollector {
            onStreamFinished: {
                updates.failed = !text.trim();
                updates.newest = text.trim() || updates.newest;
            }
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
    // ones becomes pinned, unless it is dragged back out before being dropped. Held still over another
    // pinned app or folder, letting go puts it in a folder with it.
    // Dragged up and away (`out`), it leaves the dock.
    function dragTo(id: string, cursor: real, out: bool): void {
        const order = dragOrder ?? slots.filter(p => config.pinned.includes(p) || isGroup(p));
        const others = order.filter(p => p !== id);
        const near = dragNear;
        dragNear = "";
        if (out) {
            dragOnto = "";
            if (others.join() !== order.join() || !dragOrder)
                dragOrder = others;
            return;
        }
        const index = Math.max(0, Math.min(order.length, Math.floor(cursor / win.cell) - (config.start ? 1 : 0)));
        const over = order[index] ?? "";
        const beside = cursor - (index + (config.start ? 1 : 0) + 0.5) * win.cell;
        if (over && over !== id && Math.abs(beside) < win.cell * 0.27 && config.pinned.includes(id) && (config.pinned.includes(over) || isGroup(over))) {
            dragNear = over;
            if (near !== over) {
                dragOnto = "";
                holdOn.restart();
            }
            if (!dragOrder)
                dragOrder = order;
            return;
        }
        dragOnto = "";
        if (over === id) {
            if (!dragOrder)
                dragOrder = order;
            return;
        }
        let at = over ? others.indexOf(over) + (beside > 0 ? 1 : 0) : others.length;
        if (at < 0)
            at = others.length;
        if (config.pinned.includes(id) || index < order.length)
            others.splice(Math.max(0, Math.min(others.length, at)), 0, id);
        if (others.join() !== order.join() || !dragOrder)
            dragOrder = others;
    }

    Timer {
        id: holdOn

        interval: 450
        onTriggered: root.dragOnto = root.dragNear
    }

    function endDrag(save: bool): void {
        const id = win.dragId;
        if (dragNear && !dragOnto && dragOrder) { // only passing by, so it takes that place
            const others = dragOrder.filter(p => p !== id);
            others.splice(dragOrder.indexOf(dragNear), 0, id);
            dragOrder = others;
        }
        if (save && dragOnto && id)
            joinGroup(id, dragOnto);
        else if (save && dragOrder) {
            const flat = [];
            for (const p of dragOrder) {
                if (isGroup(p))
                    flat.push(...groupApps(p));
                else
                    flat.push(p);
            }
            // Pins for apps that aren't installed right now aren't shown; keep them at the end
            const unseen = config.pinned.filter(p => !flat.includes(p) && p !== id);
            set("pinned", [...flat, ...unseen]);
        }
        dragOrder = null;
        dragNear = "";
        dragOnto = "";
        holdOn.stop();
        win.dragId = "";
        win.dragOut = false;
    }

    function removeFromGroup(id: string): void {
        const g = groupOf(id);
        if (!g)
            return;
        const left = g.apps.filter(a => a !== id);
        const groups = groupsList().filter(x => x.name !== g.name).map(x => ({ name: x.name, apps: [...x.apps] }));
        if (left.length > 1)
            groups.push({ name: g.name, apps: left });
        set("groups", groups);
    }

    function togglePin(id: string): void {
        if (config.pinned.includes(id)) {
            removeFromGroup(id);
            set("pinned", config.pinned.filter(p => p !== id));
        } else {
            set("pinned", [...config.pinned, id]);
        }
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
        interval: config.clock ? 700 : 300 // time to get from the dock to the clock
        running: root.open && (win.popupOpen || (config.autoHide ? !root.resting : root.summoned)) && !root.panelOpen && !root.keys && !peek.running && !win.pointed && !root.atEdge && !win.dragId && !closeTimer.running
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
            visible: (config.autoHide || !config.everyScreen && win.screen !== modelData || fullscreen) && !win.remaking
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
            property var groups: [] // app folders: [{ name, apps }], beside the flat pinned list
            property list<string> ignored: ["org.quickshell"]
            property list<string> openAtLogin: []
            property string terminal: "foot" // for apps that run in a terminal
            property list<string> folders: ["~/Downloads"]
            property bool trash: true
            property bool drives: true // USB sticks and the like, while they are in
            property bool musicColors: false // takes the colours of what's playing from its cover
            property bool search: true // a button for it, beside the folders
            property bool start: false // a button for the Start menu, before the apps
            property string startIcon: "dock" // or one of the others in Mark.qml, or the path of a picture
            property list<string> startPinned: [] // on its first page; those on the dock if there are none
            property var startFolders: ({}) // the apps in each of its folders. "/Name" in startPinned is where one is
            property bool startRecent: true // the files opened last, on its first page
            property bool searchFiles: true // in Documents, Downloads and the like
            property bool media: true // what's playing, beside the folders
            property bool visualizer: true // bars that move with the sound, in the preview of what plays it
            property bool dance: false // the dock's upper edge moves with the music
            property bool danceIcons: true // ...and the icons with it
            property bool lively: true // icons spring when clicked, and make room when one is dragged
            property bool pet: false // a small pet that walks, naps and dances on the dock's upper edge
            property string petKind: "cat" // cat, dog, bunny, penguin, duck or slime
            property bool petPixels: false // made of squares, as in old games
            property bool live: true // tells about the next song, calls, downloads and the like on a drop
            property bool liveVolume: false // ...and about the volume, which most desktops do themselves
            property bool lyrics: false // the words of the song in the player; asks lrclib.net, so it is told what plays
            property bool lyricsDrop: false // ...and on the dock, for as long as it plays
            property string lyricsSide: "left" // on a longer end of it: "left", "right" or "both", or "above" it
            property bool sounds: true // mark apps playing sound
            property bool typeOver: true // typing with the pointer on the dock starts a search
            property bool shelf: false // keeps files at hand
            property bool clipboard: false // what was copied, in memory only
            property bool clipboardPaused: false
            property bool weather: false // from Open-Meteo, for the place below
            property var weatherPlace: null // { name, latitude, longitude }, chosen in the settings
            property bool weatherFahrenheit: false
            property bool weatherGlass: false // rain, snow or sunlight on the dock, from the weather above
            property bool stats: false // processor, memory, temperature and network
            property bool clock: false // the time and the system tray, for a desktop without a bar
            property bool attention: true // come up when an app wants to be looked at
            property bool updates: true // say in the menu when there is a newer version
            property bool autoHide: true
            property bool makeRoom: false // with hiding off, keep windows off the dock instead of floating over them
            property string position: "bottom" // or "left" or "right"
            property bool everyScreen: true // not only where the pointer was last
            property bool ownWindows: true // apps that aren't kept in the dock are only on the screen their windows are on
            property bool showOnEmpty: true // stay out while no windows are in view
            property int iconSize: 52
            property bool magnify: true
            property real magnification: 1.6
            property bool previews: true
            property var colors: ({}) // overrides for any of theme.defaults
            property bool dayNight: false // two sets instead: by day and by night, as the desktop is light or dark
            property var dayColors: ({})
            property var nightColors: ({})
            property var opacity: null // 0 to 1, or null to match Caelestia
            property bool glass: false
            property string effects: "auto" // or "full", or "light" for a slow computer

            onAutoHideChanged: {
                if (!autoHide)
                    root.show(win.screen ?? Quickshell.screens[0]);
                else
                    root.desk.refreshScreens();
            }

            onEveryScreenChanged: {
                if (everyScreen && !mainDock.home)
                    mainDock.place(root.focusedScreen());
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
            { name: "Black", swatch: "#000000", surface: "#000000", raised: "#1a1a1a", text: "#f2f2f2", muted: "#8a8a8a", line: "#3a3a3a", accent: "#ffffff", accent2: "#8ab4ff" },
            { name: "White", swatch: "#f5f5f7", surface: "#f5f5f7", raised: "#ffffff", text: "#1d1d1f", muted: "#86868b", line: "#c7c7cc", accent: "#0071e3", accent2: "#a044ff" },
            { name: "Blue", surface: "#14233c", raised: "#203354", text: "#dbe6f8", muted: "#8296b8", line: "#34496e", accent: "#7db4ff", accent2: "#5ff0e0" },
            { name: "Purple", surface: "#251a3a", raised: "#362750", text: "#e8def8", muted: "#9d8cba", line: "#4c3b69", accent: "#c8a6ff", accent2: "#ff8ad8" },
            { name: "Pink", surface: "#3a1728", raised: "#52243a", text: "#fbdde9", muted: "#bd8aa2", line: "#6c3750", accent: "#ff9ac4", accent2: "#ffb38a" },
            { name: "Red", surface: "#3b1515", raised: "#532222", text: "#fbdedc", muted: "#bd8a87", line: "#6d3533", accent: "#ff9a92", accent2: "#ffc46b" },
            { name: "Green", surface: "#142a1e", raised: "#203d2d", text: "#d8f0e0", muted: "#84a892", line: "#345542", accent: "#86dba6", accent2: "#d3f06b" },
            { name: "Aurora", surface: "#0b1626", raised: "#15263c", text: "#e2f4f3", muted: "#7d9cac", line: "#28425a", accent: "#4ff0b7", accent2: "#a57bff" },
            { name: "Sunset", surface: "#2a1220", raised: "#412034", text: "#ffe9dd", muted: "#c08c92", line: "#63344a", accent: "#ff9f5a", accent2: "#ff4f8b" },
            { name: "Ocean", surface: "#06212b", raised: "#0f3440", text: "#ddf5fa", muted: "#76a2ae", line: "#1f505f", accent: "#3fd5ff", accent2: "#4b7bff" },
            { name: "Neon", surface: "#100a1f", raised: "#1f1538", text: "#f4eaff", muted: "#9184b5", line: "#3b2b63", accent: "#ff3fc8", accent2: "#29e7ff" },
            { name: "Gold", surface: "#1c1710", raised: "#2f271b", text: "#faf0dc", muted: "#a8977a", line: "#4f4330", accent: "#ffcf5c", accent2: "#ff8f4a" },
            { name: "Coffee", surface: "#211813", raised: "#35281f", text: "#f6e9de", muted: "#a98f7e", line: "#543f31", accent: "#e8b48a", accent2: "#f28f79" }
        ]
        readonly property bool day: Application.styleHints.colorScheme === Qt.ColorScheme.Light
        // Which of the settings has the colours in use
        readonly property string own: !config.dayNight ? "colors" : day ? "dayColors" : "nightColors"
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
        // A second one beside it, for what shines. Unless it is given, a little further round the wheel
        property color accent2: pick("accent2")
        // The light of a dock that dances has the colours of the cover, also where the dock itself doesn't
        property color glow: music?.accent ?? accent
        property color glow2: music?.accent2 ?? accent2
        property color badge: pick("badge")
        property color onBadge: pick("onBadge")

        // First source that has a usable value for this colour
        function pick(name: string): color {
            for (const source of [config.musicColors ? music : null, config[own], file, caelestia, pywal]) {
                const value = source?.[name] ?? (name === "accent2" && source?.accent ? beside(source.accent) : null);
                try {
                    if (value)
                        return Qt.color(String(value));
                } catch (e) {
                    console.warn(`Ignoring colour "${name}":`, value);
                }
            }
            return name === "accent2" ? beside(defaults.accent) : Qt.color(defaults[name]);
        }

        function beside(value: var): color {
            const c = Qt.color(String(value));
            return c.hslSaturation < 0.05 ? c : Qt.hsla((c.hslHue + 0.89) % 1, c.hslSaturation, c.hslLightness, 1);
        }

        function fromCaelestia(c: var): var {
            const names = {
                surface: "surface",
                raised: "surfaceContainerHigh",
                text: "onSurface",
                muted: "outline",
                line: "outlineVariant",
                accent: "primary",
                accent2: "tertiary",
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
            const vivid = c => c.hslSaturation * (1 - Math.abs(c.hslLightness * 2 - 1));
            const all = [...found].sort((a, b) => vivid(b) - vivid(a));
            const best = all[0];
            if (!best)
                return null;
            const strength = vivid(best);
            const grey = strength < 0.08; // black and white covers
            const shade = (most, light) => Qt.hsla(Math.max(0, best.hslHue), grey ? 0 : Math.min(most, best.hslSaturation), light, 1);
            // Another that is clearly not the same, if the cover has one
            const apart = c => Math.min(Math.abs(c.hslHue - best.hslHue), 1 - Math.abs(c.hslHue - best.hslHue));
            const other = all.find(c => vivid(c) > Math.max(0.1, strength * 0.3) && apart(c) > 0.07);
            const bright = c => Qt.hsla(Math.max(0, c.hslHue), Math.max(0.65, Math.min(0.95, c.hslSaturation * 1.25)), 0.7, 1);
            const accent = grey ? shade(0, 0.85) : bright(best);
            return {
                surface: shade(0.5, 0.11),
                raised: shade(0.42, 0.18),
                text: shade(0.5, 0.94),
                muted: shade(0.25, 0.65),
                line: shade(0.35, 0.31),
                accent,
                accent2: other ? bright(other) : beside(accent)
            };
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
        Behavior on accent2 { ColorAnimation { duration: 300 } }
        Behavior on glow { ColorAnimation { duration: 500 } }
        Behavior on glow2 { ColorAnimation { duration: 500 } }
    }

    ColorQuantizer {
        id: quantizer

        readonly property string art: (config.musicColors || config.dance) && root.player?.isPlaying ? root.player.trackArtUrl ?? "" : ""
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
        onTriggered: {
            for (const dock of [mainDock, ...others.instances])
                if (dock.out)
                    dock.shoot();
        }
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

    // The one dock, which goes from screen to screen, or with one on every screen the first of them
    Dock {
        id: mainDock

        root: root
        config: config
        theme: theme
        finder: finder
        timers: timers
        sounds: sounds
        focusTimer: focusTimer
    }

    Variants {
        id: others

        model: config.everyScreen && mainDock.home ? Quickshell.screens.filter(s => s !== mainDock.home) : []

        Dock {
            required property ShellScreen modelData

            root: mainDock.root
            config: mainDock.config
            theme: mainDock.theme
            finder: mainDock.finder
            timers: mainDock.timers
            sounds: mainDock.sounds
            focusTimer: mainDock.focusTimer
            screen: modelData
            home: modelData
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
        active: root.startThere

        Start {
            wanted: root.startOpen
            shell: root
            config: config
            theme: theme
            dock: win
            screen: win.screen
            visible: true
            onDismissed: root.startOpen = false
            onGone: if (!root.startOpen) root.startThere = false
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

}
