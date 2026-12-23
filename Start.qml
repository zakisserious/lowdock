pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import Quickshell.Widgets

// The Start menu: a first page, all apps by letter or by kind, a search, and the way out. Only there while it is open.
PanelWindow {
    id: menu

    required property var shell
    required property var config
    required property var theme
    required property var dock // the dock's window, which it opens beside

    property bool wanted: true // false while it goes back into the button

    signal dismissed
    signal gone // back in the button

    property string page: "home" // or "all", or one of the groups
    property string folder: "" // the one that is open on the first page: "/" and its name
    property int chosen: 0 // in `order`
    property int act: 0 // what to do with the best answer
    property int footAt: -1 // on the row at the bottom, or -1 if the choice isn't there
    property bool ways: false // the row with sleep and the like is out
    property bool byKey: false // chosen with the arrow keys last
    property var dirs: [] // Documents, Downloads and Pictures
    property string sure: "" // asked for once; restarting and the like want a second click
    readonly property bool searching: field.text.trim() !== ""
    readonly property bool calm: shell.light || shell.still.wanted
    readonly property Item body: content
    readonly property int across: 5

    readonly property var groups: [
        { name: "Games", signs: ["applications-games-symbolic", "input-gaming-symbolic"], kinds: ["Game"] },
        { name: "Internet", signs: ["applications-internet-symbolic", "web-browser-symbolic", "internet-web-browser-symbolic"], kinds: ["Network"] },
        { name: "Media and design", signs: ["applications-multimedia-symbolic", "applications-graphics-symbolic"], kinds: ["AudioVideo", "Audio", "Video", "Graphics"] },
        { name: "Office", signs: ["applications-office-symbolic", "x-office-document-symbolic"], kinds: ["Office", "Education", "Science"] },
        { name: "Coding", signs: ["applications-development-symbolic", "applications-engineering-symbolic", "text-x-script-symbolic"], kinds: ["Development"] },
        { name: "System", signs: ["applications-system-symbolic", "preferences-system-symbolic"], kinds: ["System", "Settings", "Utility"] },
        { name: "Other", signs: ["applications-other-symbolic", "view-app-grid-symbolic"], kinds: [] }
    ]

    // Every app once, by name
    readonly property var apps: DesktopEntries.applications.values.filter(e => !e.noDisplay).sort((a, b) => a.name.localeCompare(b.name))

    // An app says what it is in several words. A game that is also for the network is a game
    readonly property var kinds: {
        const map = {};
        const first = ["Games", "Coding", "Office", "Media and design", "Internet", "System"].map(n => groups.find(g => g.name === n));
        for (const e of apps) {
            const g = first.find(g => g.kinds.some(k => (e.categories ?? []).includes(k)))?.name ?? "Other";
            map[g] = [...(map[g] ?? []), e.id];
        }
        return map;
    }

    readonly property var pinned: (config.startPinned.length ? config.startPinned : config.pinned).filter(id => id[0] === "/" ? inFolder(id).length : shell.entryFor(id))
    readonly property var files: latest.item?.files ?? []
    readonly property bool playing: (shell.player?.trackTitle ?? "") !== ""

    LazyLoader {
        id: latest

        active: menu.config.startRecent

        Recent { shell: menu.shell }
    }

    // ---- Colours that can be read on this theme ----

    readonly property color strong: readable(theme.accent, 3.2)
    readonly property color quiet: readable(theme.muted, 4.5)

    function light(c: color): real {
        const [r, g, b] = [c.r, c.g, c.b].map(v => v <= 0.04 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
        return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    }

    // The colour, with as much of the text's in it as it takes
    function readable(c: color, least: real): color {
        const under = light(theme.raised);
        for (let mix = 0; mix < 1; mix += 0.1) {
            const now = Qt.tint(c, Qt.alpha(theme.text, mix)), over = light(now);
            if ((Math.max(under, over) + 0.05) / (Math.min(under, over) + 0.05) >= least)
                return now;
        }
        return theme.text;
    }

    // ---- Folders ----

    function inFolder(app: string): var {
        return (config.startFolders[app.slice(1)] ?? []).filter(id => shell.entryFor(id));
    }

    function keep(list: var, folders: var): void {
        shell.set("startFolders", folders);
        shell.set("startPinned", list);
    }

    function setOrder(ids: var, within: string): void {
        if (within)
            keep(pinned, Object.assign({}, config.startFolders, { [within.slice(1)]: ids }));
        else
            keep(ids, config.startFolders);
    }

    // One app was dropped on another, or on a folder
    function join(id: string, onto: string): void {
        const folders = Object.assign({}, config.startFolders);
        let to = onto;
        if (onto[0] === "/") {
            folders[onto.slice(1)] = [...inFolder(onto), id];
        } else {
            to = "/" + freeName(Object.keys(kinds).find(k => k !== "Other" && kinds[k].includes(onto) && kinds[k].includes(id)) ?? "Folder");
            folders[to.slice(1)] = [onto, id];
        }
        keep(pinned.filter(i => i !== id).map(i => i === onto ? to : i), folders);
    }

    function freeName(name: string): string {
        let free = name;
        for (let i = 2; pinned.includes("/" + free); i++)
            free = `${name} ${i}`;
        return free;
    }

    // Out of its folder and beside it. One app left alone in there comes out too
    function takeOut(id: string, within: string): void {
        const folders = Object.assign({}, config.startFolders);
        const left = inFolder(within).filter(i => i !== id);
        if (left.length > 1)
            folders[within.slice(1)] = left;
        else
            delete folders[within.slice(1)];
        const list = [].concat(...pinned.map(i => i !== within ? [i] : left.length > 1 ? [i, id] : [...left, id]));
        closeFolder();
        keep(list, folders);
    }

    function rename(app: string, to: string): void {
        const name = to.trim();
        if (!name || "/" + name === app || !pinned.includes(app))
            return;
        const folders = Object.assign({}, config.startFolders), free = freeName(name), was = inFolder(app);
        delete folders[app.slice(1)];
        folders[free] = was;
        const open = folder === app;
        keep(pinned.map(i => i === app ? "/" + free : i), folders);
        if (open)
            folder = "/" + free;
    }

    function closeFolder(): void {
        const at = pinned.indexOf(folder);
        folder = "";
        chosen = Math.max(0, at);
        listen();
    }

    function listen(): void {
        field.forceActiveFocus();
    }

    // What is being dragged follows the pointer
    function carrying(app: string, x: real, y: real): void {
        ghost.app = app;
        ghost.x = x - ghost.width / 2;
        ghost.y = y - ghost.height / 2;
    }

    // What is used most from here and from the dock, then what is open
    readonly property var recommended: {
        const used = Object.keys(finder.used).filter(id => shell.entryFor(id)).sort((a, b) => finder.used[b] - finder.used[a]);
        const open = Object.keys(shell.windowsByApp).filter(id => shell.entryFor(id));
        return [...new Set([...used, ...open])].filter(id => !pinned.includes(id)).slice(0, across);
    }

    // What the arrow keys go through, in the order it is on the page
    readonly property var order: searching ? finder.results : folder ? inFolder(folder) : page === "home" ? [...pinned, ...recommended, ...files.map(f => "%" + f.path), ...playing ? ["&media"] : []] : page === "all" ? apps.map(e => e.id) : kinds[page] ?? []

    // The same by lines, for up and down
    readonly property var lines: {
        const by = (from, count, wide) => Array.from({ length: Math.ceil(count / wide) }, (_, i) => ({ from: from + i * wide, count: Math.min(wide, count - i * wide), wide }));
        if (searching || page === "all" && !folder)
            return by(0, order.length, 1);
        if (folder)
            return by(0, order.length, 4);
        if (page !== "home")
            return by(0, order.length, across);
        const used = pinned.length, latest = used + recommended.length;
        return [...by(0, used, across), ...by(used, recommended.length, across), ...by(latest, files.length, 2), ...playing ? by(latest + files.length, 1, 1) : []];
    }

    onOrderChanged: {
        chosen = searching ? 0 : Math.max(0, Math.min(chosen, order.length - 1));
        act = 0;
    }
    onSearchingChanged: {
        folder = "";
        chosen = 0;
        footAt = -1;
        ways = false;
    }
    onPageChanged: {
        chosen = 0;
        sure = "";
        tip.over = null;
    }

    function letterOf(name: string): string {
        const c = name.normalize("NFD")[0]?.toUpperCase() ?? "#";
        return c.toLowerCase() !== c ? c : "#";
    }

    function nameOf(id: string): string {
        return id[0] === "/" ? id.slice(1) : id[0] === "!" ? finder.sayAction(id) : id[0] === "?" ? `Search the web for \u201c${id.slice(1)}\u201d` : id[0] === "=" ? id.slice(1) : shell.nameOf(id);
    }

    function noteOf(id: string): string {
        if (id[0] === "%")
            return id.split("/").slice(-2, -1)[0] ?? "";
        const window = searching ? finder.titled(id) : null;
        return ({ "=": "Answer", "?": "Web", "!": "" })[id[0]] ?? window?.title ?? (shell.windowsByApp[id] ? "Open now" : searching ? "App" : "");
    }

    function groupOf(id: string): string {
        return ({ "=": "Answers", "?": "Web", "!": "Do", "%": "Files" })[id[0]] ?? "Apps";
    }

    function ago(when: real): string {
        return latest.item?.ago(when) ?? "";
    }

    function open(id: string, fresh: bool): void {
        if (!id)
            return;
        if (id[0] === "/") {
            folder = id;
            chosen = 0;
            return;
        }
        if (id === "&media") {
            shell.activate(id, false);
            return;
        }
        if (id[0] === "!") {
            if (finder.act(id))
                dismissed();
            return;
        }
        const window = searching && !fresh && shell.entryFor(id) ? finder.titled(id) : null;
        dismissed();
        if (window) {
            shell.focusWindow(window);
        } else if (shell.entryFor(id)) {
            shell.count(id);
            shell.launch(id);
            shell.hide();
        } else {
            shell.activate(id, fresh);
        }
    }

    // What can be done with the best answer
    readonly property var acts: {
        const id = searching ? order[0] ?? "" : "";
        const first = (text, signs) => ({ text, signs, run: () => menu.open(id, false) });
        const go = ["go-next-symbolic", "arrow-right-symbolic"];
        if (!id)
            return [];
        if (id[0] === "%")
            return [first("Open", go), { text: "Show in its folder", signs: ["folder-open-symbolic", "folder-symbolic"], run: () => menu.open(id, true) }];
        if (!shell.entryFor(id))
            return [first(id[0] === "=" ? "Copy" : id[0] === "?" ? "Search" : "Do it", id[0] === "=" ? ["edit-copy-symbolic"] : go)];
        const list = [first(finder.titled(id) || shell.windowsByApp[id] ? "Go to it" : "Open", go)];
        if (shell.windowsByApp[id])
            list[0].run = () => {
                const window = finder.titled(id) ?? shell.windowsByApp[id][0];
                menu.dismissed();
                menu.shell.focusWindow(window);
            }, list.push({ text: "New window", signs: ["window-new-symbolic", "list-add-symbolic"], run: () => menu.open(id, true) });
        list.push({ text: pinned.includes(id) ? "Unpin from Start" : "Pin to Start", signs: ["view-pin-symbolic", "pin-symbolic", "starred-symbolic"], run: () => pin(id) });
        return list;
    }

    function pin(id: string): void {
        keep(pinned.includes(id) ? pinned.filter(p => p !== id) : [...pinned, id], config.startFolders);
    }

    function doIt(name: string): void {
        const a = finder.actions[name];
        if (a.twice && sure !== name) {
            sure = name;
            tip.over = null;
            return;
        }
        dismissed();
        Quickshell.execDetached(a.run);
    }

    function choose(at: int): void {
        byKey = false;
        footAt = -1;
        chosen = at;
    }

    // Something became the choice. It is brought in view, but not from under the pointer
    function arrived(item: Item): void {
        if (byKey)
            (folder ? inside.item : view.item)?.reveal?.(item);
    }

    function tell(item: Item, words: string): void {
        tip.tell(item, words);
    }

    function hush(item: Item): void {
        tip.done(item);
    }

    function openRows(app: string, within: string, at: point): void {
        rows.at = at;
        rows.within = within;
        rows.app = rowsFor(app, within).length ? app : "";
    }

    // The rows a click with the right button on an app gives, as the dock's menus have them
    function rowsFor(id: string, within: string): var {
        if (id[0] === "/")
            return [
                { text: "Open", run: () => menu.open(id, false) },
                { text: "Rename", run: () => {
                    menu.open(id, false);
                    inside.item.rename();
                } },
                { text: "Take all out", run: () => {
                    const folders = Object.assign({}, config.startFolders), all = inFolder(id), list = [].concat(...pinned.map(i => i === id ? all : [i]));
                    delete folders[id.slice(1)];
                    keep(list, folders);
                } }
            ];
        if (id[0] === "%")
            return [
                { text: "Open", run: () => menu.open(id, false) },
                { text: "Show in its folder", run: () => menu.open(id, true) }
            ];
        const entry = shell.entryFor(id);
        if (!entry)
            return [];
        return [
            { text: "Open", run: () => menu.open(id, false) },
            ...entry.actions.map(a => ({
                        text: a.name,
                        run: () => {
                            menu.shell.execute(a);
                            menu.dismissed();
                            menu.shell.hide();
                        }
                    })),
            {},
            within ? { text: "Take out of the folder", run: () => takeOut(id, within) } : { text: pinned.includes(id) ? "Unpin from Start" : "Pin to Start", run: () => pin(id) },
            { text: config.pinned.includes(id) ? "Remove from Dock" : "Keep in Dock", run: () => shell.togglePin(id) }
        ];
    }

    // To the line above or below, at about the same place across
    function move(by: int): void {
        const at = lines.findIndex(l => chosen < l.from + l.count);
        const from = lines[at], to = lines[at + by];
        if (!to) {
            if (by > 0)
                footAt = foot.last;
            return;
        }
        chosen = to.from + Math.min(to.count - 1, Math.floor((chosen - from.from + 0.5) / from.wide * to.wide));
    }

    function key(event: var): void {
        const k = event.key;
        const grid = !searching && (page !== "all" || folder !== "");
        event.accepted = true;
        byKey = true;
        if (k === Qt.Key_Escape)
            rows.app ? rows.app = "" : ways ? ways = false : searching ? field.text = "" : folder ? closeFolder() : dismissed();
        else if (footAt >= 0 && (k === Qt.Key_Left || k === Qt.Key_Right))
            footAt = Math.max(0, Math.min(foot.last, footAt + (k === Qt.Key_Right ? 1 : -1)));
        else if (footAt >= 0 && k === Qt.Key_Up)
            footAt = -1;
        else if (footAt >= 0 && (k === Qt.Key_Return || k === Qt.Key_Enter))
            foot.press(footAt);
        else if (k === Qt.Key_Down)
            footAt < 0 && move(1);
        else if (k === Qt.Key_Up)
            move(-1);
        else if (k === Qt.Key_Return || k === Qt.Key_Enter)
            searching && chosen === 0 ? acts[act]?.run() : open(order[chosen], (event.modifiers & Qt.ShiftModifier) !== 0);
        else if (k === Qt.Key_Tab || k === Qt.Key_Backtab) {
            const by = k === Qt.Key_Tab && !(event.modifiers & Qt.ShiftModifier) ? 1 : -1;
            if (searching) {
                chosen = 0;
                act = (act + by + acts.length) % Math.max(1, acts.length);
                return;
            }
            const all = ["home", "all", ...groups.map(g => g.name).filter(g => kinds[g])];
            go(all[(all.indexOf(page) + by + all.length) % all.length]);
        } else if (grid && (k === Qt.Key_Left || k === Qt.Key_Right))
            chosen = Math.max(0, Math.min(order.length - 1, chosen + (k === Qt.Key_Right ? 1 : -1)));
        else
            event.accepted = false;
    }

    color: "transparent"
    implicitWidth: 714
    implicitHeight: Math.min(690, (screen?.height ?? 1080) - 40)
    exclusionMode: ExclusionMode.Ignore
    // Over the dock's Start button, or beside a dock on the side
    readonly property var reserved: shell.reservedOn(screen)
    readonly property real away: dock.margin + dock.pillHeight + 10
    anchors.bottom: config.position === "bottom"
    anchors.left: config.position === "left" || config.position === "bottom"
    anchors.right: config.position === "right"
    margins.bottom: config.position === "bottom" ? away : 0
    margins.left: config.position === "left" ? away : config.position === "bottom" ? Math.max(8, Math.min((screen?.width ?? 1920) - implicitWidth - 8, reserved[0] + dock.rowLeft - dock.pad)) : 0
    margins.right: config.position === "right" ? away : 0
    WlrLayershell.namespace: "quickshell-dock-start"
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.keyboardFocus: wanted ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.None
    mask: Region {
        item: menu.wanted ? sheet : null
    }

    // ---- Out of the button, and back ----

    readonly property bool out: wanted && ready
    property real grown: 0
    // Where the button is, in this window
    readonly property point from: config.position === "bottom" ? Qt.point(Math.max(30, reserved[0] + dock.rowLeft + dock.cell / 2 - margins.left), height) : Qt.point(config.position === "left" ? 0 : width, height / 2)

    onOutChanged: {
        grow.stop();
        if (calm) {
            grown = out ? 1 : 0;
            if (!wanted)
                gone();
            return;
        }
        grow.to = out ? 1 : 0;
        grow.duration = out ? 260 : 150;
        grow.easing.type = out ? Easing.OutQuint : Easing.InCubic;
        grow.start();
    }

    NumberAnimation {
        id: grow

        target: menu
        property: "grown"
        onFinished: if (!menu.wanted) menu.gone()
    }

    // The screen as it is before the menu shows, for the glass to bend. The menu waits for it, but not for long
    property bool ready: !shell.glassy

    Component.onCompleted: if (shell.glassy) shot.source = screen

    Timer {
        interval: 250
        running: !menu.ready
        onTriggered: menu.ready = true
    }

    Item {
        id: scene

        // Lined up with the screen
        x: menu.config.position === "right" ? menu.width + menu.margins.right - width : -menu.margins.left
        y: menu.config.position === "bottom" ? menu.height + menu.margins.bottom - height : (menu.height - height) / 2
        width: menu.screen?.width ?? 0
        height: menu.screen?.height ?? 0
        visible: menu.shell.glassy

        Picture {
            id: shot

            anchors.fill: parent
            desk: menu.shell.desk
            onHasContentChanged: if (hasContent) menu.ready = true
        }
    }

    // At half the size, which the blur hides
    ShaderEffectSource {
        id: backdrop

        width: scene.width
        height: scene.height
        textureSize: Qt.size(Math.max(1, width / 2), Math.max(1, height / 2))
        visible: false
        live: false
        sourceItem: shot.hasContent ? scene : null
        onSourceItemChanged: if (sourceItem) scheduleUpdate()
        hideSource: true
        mipmap: true
    }

    // Clicking anywhere else closes it
    Grab {
        active: menu.wanted
        onCleared: menu.dismissed()
    }

    Search {
        id: finder

        shell: menu.shell
        lookForFiles: menu.config.searchFiles
        used: menu.shell.used
        query: field.text
        onTimed: seconds => menu.shell.startTimer(seconds)
        Component.onCompleted: look()
    }

    Process {
        running: true
        command: ["sh", "-c", "for d in DOCUMENTS DOWNLOAD PICTURES; do xdg-user-dir $d; done"]

        stdout: StdioCollector {
            onStreamFinished: {
                // It answers with the home folder for one that isn't there
                const names = ["Documents", "Downloads", "Pictures"];
                const signs = ["folder-documents-symbolic", "folder-download-symbolic", "folder-pictures-symbolic"];
                menu.dirs = text.trim().split("\n").map((path, i) => ({ name: names[i], path: path, signs: [signs[i], "folder-symbolic"] })).filter(d => d.path && d.path !== menu.shell.home);
            }
        }
    }

    Rectangle {
        id: sheet

        readonly property bool glass: menu.shell.glassy && shot.hasContent

        // As tall as the first page needs, and the same for the others
        property real tall: Math.min(menu.height, Math.max(side.y + side.height + foot.height + 14, 70 + homeTall + 10 + foot.height))
        property real homeTall: 0
        readonly property real full: menu.config.position === "bottom" ? menu.height - tall : (menu.height - tall) / 2

        Behavior on tall {
            enabled: menu.grown === 1 && !menu.calm

            NumberAnimation { duration: 160; easing.type: Easing.OutCubic }
        }

        x: menu.from.x * (1 - menu.grown)
        y: menu.from.y + (full - menu.from.y) * menu.grown
        width: Math.max(1, menu.width * menu.grown)
        height: Math.max(1, tall * menu.grown)
        opacity: Math.min(1, menu.grown * 5)
        radius: 20
        color: glass ? "transparent" : Qt.alpha(menu.theme.raised, 0.98)
        border.width: glass ? 0 : 1
        border.color: Qt.alpha(menu.theme.text, 0.13)
        focus: true

        Glass {
            visible: sheet.glass
            backdrop: backdrop
            picture: scene
            watch: [sheet.x, sheet.y, sheet.width, sheet.height, scene.x, scene.y]
            tint: menu.theme.raised
            tintAmount: 0.82
            blur: 18
            room: Qt.vector2d(0, 0)
        }

        // All that is on it stays where it will be, and shows once there is room for it
        Item {
        id: content

        x: -sheet.x
        y: sheet.full - sheet.y
        width: menu.width
        height: sheet.tall
        opacity: Math.max(0, menu.grown * 2 - 1)

        // Anything not on something of its own
        MouseArea {
            anchors.fill: parent
            onClicked: rows.app = ""
        }

        // ---- Search ----

        Rectangle {
            id: searchBox

            x: 18
            y: 16
            width: parent.width - 36
            height: 40
            radius: 20
            color: Qt.alpha(menu.theme.text, 0.07)
            border.width: menu.searching ? 1.5 : 1
            border.color: menu.searching ? menu.theme.accent : Qt.alpha(menu.theme.text, 0.14)

            Sign {
                x: 14
                anchors.verticalCenter: parent.verticalCenter
                names: ["system-search-symbolic", "edit-find-symbolic"]
                ink: menu.quiet
            }

            TextInput {
                id: field

                anchors.verticalCenter: parent.verticalCenter
                x: 42
                width: parent.width - 60
                clip: true
                focus: true
                color: menu.theme.text
                selectionColor: Qt.alpha(menu.theme.accent, 0.5)
                font.family: "Rubik"
                font.pixelSize: 15
                Keys.priority: Keys.BeforeItem
                Keys.onPressed: event => menu.key(event)
                Component.onCompleted: forceActiveFocus()
            }

            Words {
                visible: !field.text
                anchors.verticalCenter: parent.verticalCenter
                x: 44
                text: "Search apps, files and the web"
                color: menu.quiet
                font.pixelSize: 15
            }
        }

        // ---- Pages ----

        Column {
            id: side

            x: 18
            y: 72
            width: 168
            spacing: 1

            PageRow {
                name: "Home"
                signs: ["go-home-symbolic", "user-home-symbolic"]
                current: !menu.searching && menu.page === "home"
                onClicked: menu.go("home")
            }

            PageRow {
                name: "All apps"
                signs: ["view-list-symbolic", "view-app-grid-symbolic"]
                current: !menu.searching && menu.page === "all"
                onClicked: menu.go("all")
            }

            Repeater {
                model: menu.groups.filter(g => menu.kinds[g.name])

                PageRow {
                    required property var modelData

                    name: modelData.name
                    signs: modelData.signs
                    current: !menu.searching && menu.page === modelData.name
                    onClicked: menu.go(modelData.name)
                }
            }

            Item {
                visible: menu.dirs.length > 0
                width: parent.width
                height: 13

                Rectangle {
                    anchors.centerIn: parent
                    width: parent.width - 20
                    height: 1
                    color: Qt.alpha(menu.theme.text, 0.1)
                }
            }

            Repeater {
                model: menu.dirs

                PageRow {
                    required property var modelData

                    name: modelData.name
                    signs: modelData.signs
                    onClicked: {
                        menu.dismissed();
                        menu.shell.openFolder(menu.shell.fileUrl(modelData.path));
                    }
                }
            }
        }

        Rectangle {
            x: 195
            y: 72
            width: 1
            height: foot.y - y - 10
            color: Qt.alpha(menu.theme.text, 0.1)
        }

        Loader {
            id: view

            x: 206
            y: 70
            width: parent.width - x - 14
            height: foot.y - y - 8
            sourceComponent: menu.searching ? foundPage : menu.page === "home" ? homePage : menu.page === "all" ? allPage : groupPage
        }

        Loader {
            id: inside

            anchors.fill: view
            active: menu.folder !== ""

            sourceComponent: StartFolder {
                menu: menu
                app: menu.folder
            }
        }

        // ---- The person, and the way out ----

        Item {
            id: foot

            y: parent.height - height
            width: parent.width
            height: 56

            Rectangle {
                width: parent.width
                height: 1
                color: Qt.alpha(menu.theme.text, 0.1)
            }

            ClippingRectangle {
                x: 22
                anchors.verticalCenter: parent.verticalCenter
                width: 30
                height: 30
                radius: 15
                color: Qt.alpha(menu.theme.accent, 0.25)

                Words {
                    visible: face.status !== Image.Ready
                    anchors.centerIn: parent
                    text: (Quickshell.env("USER") ?? "?")[0].toUpperCase()
                    font.weight: Font.DemiBold
                }

                Image {
                    id: face

                    anchors.fill: parent
                    asynchronous: true
                    sourceSize: Qt.size(60, 60)
                    fillMode: Image.PreserveAspectCrop
                    source: `file://${menu.shell.home}/.face`
                    onStatusChanged: if (status === Image.Error && !/AccountsService/.test(source)) source = `file:///var/lib/AccountsService/icons/${Quickshell.env("USER")}`
                }
            }

            Words {
                x: 62
                anchors.verticalCenter: parent.verticalCenter
                text: Quickshell.env("USER") ?? ""
                font.weight: Font.DemiBold
            }

            readonly property var keys: menu.ways ? ["lock", "sleep", "logout", "restart", "off", "back"] : ["settings", "ways"]
            readonly property int last: keys.length - 1

            function press(at: int): void {
                const key = keys[at];
                if (key === "settings") {
                    menu.dismissed();
                    menu.shell.openSettings();
                } else if (key === "ways" || key === "back") {
                    menu.sure = "";
                    menu.ways = key === "ways";
                    if (menu.footAt >= 0)
                        menu.footAt = menu.ways ? 0 : 1;
                } else {
                    menu.doIt(key);
                }
            }

            Row {
                anchors.right: parent.right
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                Repeater {
                    model: foot.keys

                    Way {
                        required property string modelData
                        required property int index
                        readonly property var does: finder.actions[modelData] ?? null

                        name: does?.name ?? ({ settings: "Dock settings", ways: "Power", back: "Back" })[modelData]
                        named: does !== null
                        signs: does ? [does.icon + "-symbolic", does.icon] : ({ settings: ["preferences-system-symbolic", "emblem-system-symbolic", "configure-symbolic"], ways: ["system-shutdown-symbolic", "system-shutdown"], back: ["window-close-symbolic", "go-next-symbolic"] })[modelData]
                        asking: menu.sure === modelData
                        on: menu.footAt === index
                        onClicked: foot.press(index)
                    }
                }
            }
        }

        // ---- A menu for one app ----

        Rectangle {
            id: rows

            property string app: ""
            property string within: ""
            property point at

            visible: app !== ""
            x: Math.min(at.x, parent.width - width - 8)
            y: Math.min(at.y, parent.height - height - 8)
            width: 220
            height: list.height + 12
            radius: 12
            color: menu.theme.raised
            border.width: 1
            border.color: Qt.alpha(menu.theme.text, 0.2)

            Column {
                id: list

                x: 6
                y: 6
                width: parent.width - 12

                Repeater {
                    model: rows.app ? menu.rowsFor(rows.app, rows.within) : []

                    Rectangle {
                        id: row

                        required property var modelData

                        width: list.width
                        height: modelData.text ? 30 : 9
                        radius: 7
                        color: Qt.alpha(menu.theme.text, modelData.text && over.containsMouse ? 0.11 : 0)

                        Rectangle {
                            visible: !row.modelData.text
                            anchors.centerIn: parent
                            width: parent.width - 16
                            height: 1
                            color: Qt.alpha(menu.theme.text, 0.1)
                        }

                        Words {
                            x: 12
                            width: parent.width - 24
                            anchors.verticalCenter: parent.verticalCenter
                            elide: Text.ElideRight
                            text: row.modelData.text ?? ""
                        }

                        MouseArea {
                            id: over

                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                if (!row.modelData.text)
                                    return;
                                const run = row.modelData.run;
                                rows.app = "";
                                run();
                            }
                        }
                    }
                }
            }
        }

        // ---- The whole of a name that is cut short ----

        Rectangle {
            id: tip

            property Item over: null
            property string text: ""

            function tell(item: Item, words: string): void {
                over = item;
                text = words;
                shown = false;
            }

            function done(item: Item): void {
                if (over === item)
                    over = null;
            }

            property bool shown: false
            readonly property point at: over ? over.mapToItem(content, over.width / 2, over.height) : Qt.point(0, 0)

            visible: shown && over !== null && !rows.visible
            x: Math.max(8, Math.min(parent.width - width - 8, at.x - width / 2))
            // Over the last rows it goes above them
            y: at.y + height + 8 > parent.height ? at.y - (over?.height ?? 0) - height - 4 : at.y + 2
            width: Math.min(420, tipText.implicitWidth + 22)
            height: tipText.height + 12
            radius: 9
            color: Qt.tint(menu.theme.raised, Qt.alpha(menu.theme.text, 0.07))
            border.width: 1
            border.color: Qt.alpha(menu.theme.text, 0.18)

            Words {
                id: tipText

                anchors.centerIn: parent
                width: Math.min(implicitWidth, 398)
                wrapMode: Text.Wrap
                text: tip.text
            }

            Timer {
                interval: 350
                running: tip.over !== null && !tip.shown
                onTriggered: tip.shown = true
            }
        }

        // What is dragged
        Item {
            id: ghost

            property string app: ""

            visible: app !== ""
            width: 48
            height: 48

            StartIcon {
                size: 48
                menu: menu
                app: ghost.app[0] === "/" ? menu.inFolder(ghost.app)[0] ?? "" : ghost.app
            }
        }
        }
    }

    function go(to: string): void {
        rows.app = "";
        folder = "";
        footAt = -1;
        field.text = "";
        page = to;
    }

    // ---- What is on each page ----

    Component {
        id: homePage

        StartHome {
            menu: menu
            onTallChanged: sheet.homeTall = tall
            Component.onCompleted: sheet.homeTall = tall
        }
    }

    Component {
        id: groupPage

        Flickable {
            id: groupView

            readonly property var ids: menu.kinds[menu.page] ?? []

            function reveal(item: Item): void {
                const y = item.mapToItem(contentItem, 0, 0).y;
                contentY = Math.max(0, Math.min(y < 60 ? 0 : y, Math.max(contentY, y + item.height - height)));
            }

            contentHeight: 36 + group.height
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Heading {
                text: menu.page
                note: `${groupView.ids.length} app${groupView.ids.length === 1 ? "" : "s"}`
            }

            StartPins {
                id: group

                y: 36
                width: parent.width
                menu: menu
                ids: groupView.ids
                across: menu.across
                fixed: true
            }
        }
    }

    Component {
        id: allPage

        Item {
            id: all

            readonly property var firsts: {
                const map = {};
                menu.apps.forEach((e, i) => {
                    const c = menu.letterOf(e.name);
                    map[c] = map[c] ?? i;
                });
                return map;
            }
            readonly property string here: menu.letterOf(menu.apps[Math.max(0, apps.indexAt(4, apps.contentY + 6))]?.name ?? "")

            ListView {
                id: apps

                width: parent.width - 28
                height: parent.height
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                currentIndex: menu.chosen
                highlightMoveDuration: 0
                model: menu.apps.map(e => e.id)

                reuseItems: true

                delegate: StartLine {
                    required property string modelData
                    required property int index

                    width: ListView.view?.width ?? 0
                    menu: menu
                    app: modelData
                    at: index
                }
            }

            Column {
                anchors.right: parent.right
                y: 2

                Repeater {
                    model: Object.keys(all.firsts)

                    Words {
                        id: letter

                        required property string modelData

                        width: 24
                        height: Math.min(18, (all.height - 4) / Object.keys(all.firsts).length)
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        font.pixelSize: 10
                        font.weight: Font.DemiBold
                        color: all.here === modelData ? menu.strong : over.containsMouse ? menu.theme.text : menu.quiet
                        text: modelData

                        MouseArea {
                            id: over

                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: apps.positionViewAtIndex(all.firsts[letter.modelData], ListView.Beginning)
                        }
                    }
                }
            }
        }
    }

    Component {
        id: foundPage

        StartFound { menu: menu }
    }

    // ---- Pieces ----

    component Words: Text {
        color: menu.theme.text
        textFormat: Text.PlainText
        font.family: "Rubik"
        font.pixelSize: 13
    }

    component Heading: Item {
        property alias text: words.text
        property alias note: more.text

        width: parent?.width ?? 0
        height: 36

        Words {
            id: words

            x: 8
            anchors.verticalCenter: parent.verticalCenter
            font.weight: Font.DemiBold
        }

        Words {
            id: more

            anchors.right: parent.right
            anchors.rightMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            color: menu.quiet
            font.pixelSize: 11
        }
    }

    component PageRow: Rectangle {
        id: pageRow

        property string name
        property var signs: []
        property bool current: false

        signal clicked

        width: parent?.width ?? 0
        height: 34
        radius: 8
        color: Qt.alpha(menu.theme.text, !current && pageMouse.containsMouse ? 0.08 : 0)

        Rectangle {
            anchors.fill: parent
            visible: pageRow.current
            radius: parent.radius
            gradient: Gradient {
                orientation: Gradient.Horizontal

                GradientStop { position: 0; color: Qt.alpha(menu.theme.accent, 0.28) }
                GradientStop { position: 1; color: Qt.alpha(menu.theme.accent2, 0.12) }
            }
        }

        Rectangle {
            visible: pageRow.current
            y: 9
            width: 3
            height: 16
            radius: 1.5
            color: menu.strong
        }

        Sign {
            x: 14
            anchors.verticalCenter: parent.verticalCenter
            names: pageRow.signs
            ink: pageRow.current ? menu.strong : menu.theme.text
        }

        Words {
            x: 42
            anchors.verticalCenter: parent.verticalCenter
            font.weight: pageRow.current ? Font.DemiBold : Font.Normal
            text: pageRow.name
        }

        MouseArea {
            id: pageMouse

            anchors.fill: parent
            hoverEnabled: true
            onClicked: pageRow.clicked()
        }
    }

    component Way: Rectangle {
        id: way

        property string name
        property var signs: []
        property bool asking: false
        property bool named: false
        property bool on: false // chosen with the keys

        signal clicked

        width: asking ? sureText.implicitWidth + 24 : named ? wayName.implicitWidth + 44 : 36
        height: 34
        radius: asking ? 17 : 8
        color: asking ? menu.theme.badge : Qt.alpha(menu.theme.text, on || wayMouse.containsMouse ? 0.12 : 0)

        Sign {
            visible: !way.asking
            x: 10
            anchors.verticalCenter: parent.verticalCenter
            names: way.signs
            ink: menu.theme.text
        }

        Words {
            id: wayName

            visible: way.named && !way.asking
            x: 33
            anchors.verticalCenter: parent.verticalCenter
            text: way.name
        }

        Words {
            id: sureText

            visible: way.asking
            anchors.centerIn: parent
            color: menu.theme.onBadge
            font.weight: Font.DemiBold
            text: `${way.name}?`
        }

        MouseArea {
            id: wayMouse

            anchors.fill: parent
            hoverEnabled: true
            onContainsMouseChanged: {
                if (containsMouse && !way.named) {
                    tip.tell(way, way.name);
                } else {
                    tip.done(way);
                    if (way.asking)
                        menu.sure = "";
                }
            }
            onClicked: way.clicked()
        }
    }
}
