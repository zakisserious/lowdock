pragma ComponentBehavior: Bound

import QtQuick
import Qt.labs.folderlistmodel
import Quickshell
import Quickshell.Wayland
import Quickshell.Widgets

// The dock on one screen, with its menus and previews. What it shows and does is in shell.qml, shared by
// the docks on all screens; only one of them, the current one, is used at a time.
PanelWindow {
    id: win

    required property var root
    required property var config
    required property var theme
    required property var finder
    required property var timers
    required property var sounds
    required property var focusTimer

    property ShellScreen home: null // `screen` can't be used to say whether it is visible
    readonly property bool current: root.win === win

    // The others rest: out where nothing is in their way, until the pointer comes to them
    readonly property bool out: current ? root.open : rests
    property bool rests: false
    readonly property bool restWanted: config.everyScreen && home !== null && root.restsOn(home)
    readonly property bool resting: current ? root.resting : out
    readonly property var windowsByApp: current && finder.query ? root.windowsByApp : root.windowsOn(home)
    readonly property list<string> slots: current ? root.slots : root.slotsFor(windowsByApp)
    readonly property bool keys: current && root.keys
    readonly property bool panelOpen: current && root.panelOpen
    readonly property bool startOpen: current && root.startOpen
    readonly property bool summoned: current && root.summoned
    readonly property bool atEdge: current ? root.atEdge : root.edgeScreen === home

    // Out with nobody using it: at rest, or with hiding off. Not in front of a fullscreen window, or where
    // there is no telling.
    readonly property bool settled: config.autoHide ? resting : out && !(root.fullscreenOn(screen) ?? true)

    readonly property bool givingBack: giveBack.running
    readonly property bool pointed: hovering || popupHover.hovered || dropHover.hovered || (statusLoader.item?.hovered ?? false) || root.floater.pulling || root.floater.returning || pouring || current && root.tools.dragging

    function place(to: ShellScreen): void {
        screen = to;
        home = to;
    }

    // Coming out
    function arrive(): void {
        shoot();
        settleShot.restart();
        if (root.glassy)
            root.desk.refresh();
    }

    // The current one is told by show()
    onOutChanged: if (out && !current) arrive()
    Component.onCompleted: {
        rests = restWanted;
        sung = winged;
    }

    Timer {
        interval: 300 // not for a workspace that is only passed through
        running: win.rests !== win.restWanted
        onTriggered: win.rests = win.restWanted
    }

    Component.onDestruction: if (root.taken === win) root.taken = null

    // Liquid glass bends a picture of the screen taken just before the dock slides in. The dock
    // waits for it, but not for long.
    readonly property bool glass: root.glassy && shot.hasContent
    property bool shooting: false

    // Whether windows are kept off it, as a bar does. Otherwise it floats over them.
    readonly property bool reserves: !config.autoHide && config.makeRoom

    function shoot(): void {
        if (!root.glassy)
            return;
        shooting = true;
        shot.source = null;
        shotDelay.restart();
        shotLimit.restart();
    }

    Timer {
        id: shotDelay

        interval: root.desk.name === "plasma" ? 200 : 35 // let the empty window reach the screen first
        onTriggered: {
            win.pictured = win.behind(root.desk.placedOn(win.screen) ?? []);
            shot.source = win.screen;
        }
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
            if (!root.shown)
                root.desk.tidy?.();
        }
    }

    Connections {
        target: config

        function onGlassChanged(): void {
            if (win.out)
                win.shoot();
        }
    }

    // Always shown, the dock is there when windows make room for it at login, so the first picture
    // can catch them on the way. It's taken again once they have settled.
    Timer {
        id: settleShot

        interval: 700
        onTriggered: {
            if (!win.out || !win.reserves)
                return;
            root.desk.refreshScreens(); // the picture is lined up by the space bars reserve
            root.desk.refresh(); // and windows have moved to make room
            settledShot.restart();
        }
    }

    Timer {
        id: settledShot

        interval: 200
        onTriggered: if (win.out && win.reserves) win.shoot()
    }

    // Menus, previews and names open over windows, which change while an always-shown dock waits.
    // They get a fresh picture each time the pointer arrives, taken before any of them show.
    property bool aboveShooting: false

    onEngagedChanged: {
        if (!engaged || !win.reserves || !root.glassy)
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
        const items = [pill, label, popup, field, drop].filter(i => i.visible);
        const left = Math.min(...items.map(i => i.x)) - 24;
        const right = Math.max(...items.map(i => i.x + i.width)) + 24;
        const top = Math.min(...items.map(i => i.y)) - 24;
        const bottom = Math.max(...items.map(i => i.y + i.height)) + 24;
        const r = toWindow(Qt.rect(left, top + dock.y, right - left, bottom - top));
        return Qt.rect(r.x - scene.x, r.y - scene.y, r.width, r.height);
    }

    // Windows behind the glass, drawn live through it
    readonly property var placed: glass && win.out && visible ? root.desk.placedOn(screen) ?? [] : []
    readonly property var liveWindows: behind(placed).map(p => p.window)

    function behind(all: var): var {
        const a = glassArea;
        return all.filter(p => p.window && p.known && p.x < a.x + a.width && p.x + p.width > a.x && p.y < a.y + a.height && p.y + p.height > a.y);
    }

    // A window in the still picture that has since gone, or moved off a part of it, would haunt the glass
    // of a dock that stays out
    property var pictured: []

    onPlacedChanged: {
        if (!glass || shooting || !win.out)
            return;
        if (pictured.some(was => {
            const now = placed.find(p => p.window === was.window);
            return !now || now.x > was.x || now.y > was.y || now.x + now.width < was.x + was.width || now.y + now.height < was.y + was.height;
        }))
            hauntTimer.restart();
    }

    Timer {
        id: hauntTimer

        interval: 450
        onTriggered: if (win.out) win.shoot()
    }

    // About 20 pictures a second is plenty behind blurred glass, and far cheaper than every frame.
    // Windows can move without Hyprland saying so, as when tiles make room, so where they are is
    // asked again each second.
    signal liveTick

    Timer {
        property int ticks: 0

        // KWin sends each picture the long way round, at a cost, so they come fast only while the dock is looked at
        interval: root.desk.name === "plasma" ? win.engaged ? 120 : 500 : 50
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

        visible: root.glassy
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
        sourceItem: root.glassy && win.visible ? scene : null
        hideSource: true
        mipmap: true
    }


    // As big as asked for, or as fits: a long row on a short side of the screen has to be smaller
    readonly property real icon: {
        const lines = win.slots.filter(id => root.isDivider(id)).length;
        const room = length - 32 - lines * 17;
        return Math.max(12, Math.min(config.iconSize, room / Math.max(1, win.slots.length - lines) - 10));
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

    // Whether a place on the screen is on the dock, or where that comes out
    function holds(at: point): bool {
        const r = toWindow(Qt.rect(rowLeft - pad - 12, depth - margin - pillHeight - 12, rowWidth + pad * 2 + 24, margin + pillHeight + 12));
        return at.x >= r.x - scene.x && at.x <= r.x - scene.x + r.width && at.y >= r.y - scene.y && at.y <= r.y - scene.y + r.height;
    }

    // The player is dragged off the dock, from its preview or from the drop
    function pull(at: point, from: point, seed: rect): void {
        const p = scene.mapFromItem(null, at.x, at.y);
        root.floater.pull(Qt.point(screen.x + p.x, screen.y + p.y), from, win, seed);
    }

    // And the other way round: from the screen to this layout
    function fromScreen(r: rect): rect {
        const x = r.x + scene.x, y = r.y + scene.y;
        if (turn === 90)
            return Qt.rect(y, depth - x - r.width, r.height, r.width);
        if (turn === -90)
            return Qt.rect(y, x, r.height, r.width);
        return Qt.rect(x, y, r.width, r.height);
    }

    function onScreen(r: rect): rect {
        const at = toWindow(r);
        return Qt.rect(at.x - scene.x, at.y - scene.y, at.width, at.height);
    }

    // For the player, which comes out of the dock and goes back in: where that and the cover on it are
    readonly property rect slabThere: onScreen(Qt.rect(pill.x, pill.y, pill.width, pill.height))
    readonly property rect coverThere: {
        const i = win.slots.indexOf("&media");
        const size = (i < 0 ? 28 : win.icon * (win.geometry.scales[i] ?? 1)) * 0.88;
        const x = i < 0 ? pill.x + pill.width / 2 : win.geometry.left + win.geometry.centres[i];
        return onScreen(i < 0 ? Qt.rect(x - size / 2, pill.y + pill.height / 2 - size / 2, size, size) : Qt.rect(x - size / 2, pill.y + pill.height - 14 - size * 1.068, size, size));
    }
    readonly property bool pouring: root.floater.poured && root.floater.host === win
    // How much of the cover is on the dock, and not on the drop
    readonly property real coverHere: pouring && root.floater.morph.on ? Math.max(0, Math.min(1, root.floater.morph.grown)) : 1

    function pulled(): void {
        if (!root.floater.pulling)
            return;
        root.floater.letGo();
        previewId = "";
        drop.open = false;
        drop.taken = false;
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
    property string groupId: "" // app folder on the dock whose apps are showing
    property bool groupRename: false // focus its name when it opens
    property bool groupDragging: false // an app is being dragged out of that folder
    property string tool: "" // tool whose popup is open; see Tools.qml
    readonly property bool popupOpen: menuOpen || stackPath !== "" || groupId !== "" || tool !== ""
    property string previewId: "" // app whose windows are showing
    property Item previewGroup: null // the cards for that app

    property string pressedId: "" // icon the left button went down on
    property real pressedAt: 0
    property real pressedY: 0
    property string dragId: "" // icon being dragged
    property bool dragOut: false // ...far enough from the dock to remove it
    property point dragPos
    property var resizeFrom: null // { y, size } while the divider is being dragged

    readonly property bool engaged: win.out && (hovering || win.keys || popupOpen || previewId !== "" || dragId !== "")
    property real mag: engaged && !dragId && !resizeFrom ? 1 : 0
    property real slide: win.out && !away && !(shooting && config.autoHide) ? 1 : 0

    function slotWidth(i: int): real {
        return root.isDivider(win.slots[i]) ? 17 : win.slots[i] === "&shelf" ? cell + shelfRoom : cell;
    }

    // Easy to hit with files in hand: up to twice as wide, if there is room
    readonly property real shelfRoom: fileDrop.containsDrag && win.slots.includes("&shelf") ? Math.max(0, Math.min(cell, length - 32 - win.slots.reduce((sum, id) => sum + (root.isDivider(id) ? 17 : cell), 0))) : 0

    // Index of the slot at a point along the unmagnified row, or -1
    function slotAt(at: real): int {
        let x = 0;
        for (let i = 0; i < win.slots.length; i++) {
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
        groupId = "";
        groupRename = false;
        tool = "";
        previewId = "";
    }

    function openTool(id: string): void {
        popupX = geometry.left + (geometry.centres[hot] ?? 0);
        tool = id;
    }

    function openMenu(at: real): void {
        const i = slotAt(cursor);
        menuRows = root.menuFor(i >= 0 ? win.slots[i] : "");
        popupX = at;
        menuOpen = true;
    }

    function openStack(path: string): void {
        popupX = geometry.left + (geometry.centres[hot] ?? 0);
        stackPath = path;
        stackGrid.currentIndex = 0;
    }

    function openGroup(id: string, rename: bool): void {
        const i = win.slots.indexOf(id);
        const at = i >= 0 ? i : hot;
        popupX = geometry.left + (geometry.centres[at] ?? 0);
        menuOpen = false;
        stackPath = "";
        tool = "";
        groupId = id;
        groupRename = rename;
    }

    // ---- Keyboard ----
    // The chosen icon is the one under `cursor`, as if the pointer rested on it, so it magnifies
    // and shows its name the same way.

    property int menuIndex: -1 // menu row chosen from the keyboard

    function select(i: int): void {
        if (i >= 0)
            cursor = win.slots.slice(0, i).reduce((sum, _, n) => sum + slotWidth(n), 0) + slotWidth(i) / 2;
    }

    // The next icon along, skipping dividers and wrapping round
    function nextSlot(from: int, step: int): int {
        const n = win.slots.length;
        if (from < 0)
            from = step > 0 ? -1 : n;
        for (let k = 1; k <= n; k++) {
            const i = ((from + step * k) % n + n) % n;
            if (!root.isDivider(win.slots[i]))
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
    onMenuRowsChanged: if (!menuRows[menuIndex]?.text) menuIndex = win.keys ? nextRow(-1, 1) : -1
    onMenuOpenChanged: menuIndex = menuOpen && win.keys ? nextRow(-1, 1) : -1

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

        if (tool) {
            if (k === Qt.Key_Escape)
                closePopup();
            else
                event.accepted = toolView.item?.key(event) ?? false;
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
            } else if (menuRows[menuIndex]?.turn && (k === Qt.Key_Left || k === Qt.Key_Right))
                menuRows[menuIndex].turn(k === Qt.Key_Right ? 0.05 : -0.05);
            else if (k === Qt.Key_Escape || k === Qt.Key_Left || k === Qt.Key_Right)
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
        else if (enter && hot >= 0 && !(k === Qt.Key_Space && finder.query)) {
            feel.click(win.slots[hot], (geometry.centres[hot] + pad + wingLeft) / pill.width);
            root.activate(win.slots[hot], shift);
        } else if ((k === away || k === Qt.Key_Menu || k === Qt.Key_F10 && shift) && hot >= 0)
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

    // The player is held, to be pulled off the dock
    readonly property bool playerHeld: mediaCard.pressed || face.held || mouseArea.onCover || win.current && root.floater.pulling

    // Not while the player is held: Hyprland lets go of the mouse button when the dock asks for the keyboard
    Timer {
        interval: win.listening ? 1 : 150
        running: !win.playerHeld && win.listening !== (win.current && config.typeOver && win.hovering && !win.chosen && win.out && !win.keys && !win.popupOpen && (win.listening || !win.holding) && !fileDrop.containsDrag && !win.panelOpen)
        onTriggered: win.listening = !win.listening
    }

    // Not every desktop gives the keyboard back to the window that had it
    readonly property bool typing: listening || win.keys || win.panelOpen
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
        if (win.keys) {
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
    WlrLayershell.keyboardFocus: listening || win.keys ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.None

    // Clicking anywhere else ends it
    Grab {
        active: win.keys && win.visible
        onCleared: root.keys = false
    }

    // The grab is behind a fullscreen window, so there the dock catches the clicks beside it as well
    readonly property bool catching: win.keys && root.fullscreenOn(win.home) === true

    Item {
        focus: true
        Keys.onPressed: event => win.heard(event)
    }

    // Previews follow the pointer from app to app and, unlike the menu, never get in the way of
    // a click on the dock
    readonly property bool previewsAllowed: win.current && config.previews && win.out && !win.keys && !popupOpen && !holding && !fileDrop.containsDrag && root.launching === "" && !root.live.notice?.app
    readonly property string previewWanted: {
        if (!previewsAllowed)
            return "";
        if (root.floater.pulling || mediaCard.pressed) // it may be pulled out of it, so it has to stay
            return previewId;
        const id = popupHover.hovered ? previewId : hovering && hot >= 0 ? win.slots[hot] : "";
        return id === "&media" || root.desk.pictures && win.windowsByApp[id]?.length ? id : "";
    }

    // Recent pointer movement, and whether it is heading up towards the previews
    property point drift
    readonly property bool rising: drift.y < -2 && -drift.y > Math.abs(drift.x) * 0.3

    function applyPreview(): void {
        previewTimer.stop();
        const id = previewWanted;
        if (id && id !== previewId) {
            // Centred on where the icon rests, which doesn't move as the pointer does
            const i = win.slots.indexOf(id);
            popupX = rowLeft + win.slots.slice(0, i).reduce((sum, _, n) => sum + slotWidth(n), 0) + slotWidth(i) / 2;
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
        running: win.visible && win.current && win.out && config.previews && !win.picturing
        onTriggered: win.picturing = true
    }

    Timer {
        id: previewTimer

        interval: !win.previewId ? 450 : win.hovering && !win.rising ? 60 : 250
        onTriggered: win.applyPreview()
    }

    readonly property real rowWidth: Math.max(cell * 2, win.slots.reduce((sum, _, i) => sum + slotWidth(i), 0)) // never too thin to right-click
    readonly property real rowLeft: (length - rowWidth) / 2
    // Width for a row of previews: the window's, or beside a dock on the side
    readonly property real previewRoom: (sideways ? width - margin - pillHeight - overflow - 20 : width) - 12

    readonly property int hot: {
        const i = engaged ? slotAt(cursor) : -1;
        return i >= 0 && !root.isDivider(win.slots[i]) ? i : -1;
    }

    readonly property var geometry: {
        const reach = cell * 2.6;
        const gain = (maxScale - 1) * mag;
        const centres = [];
        const scales = [];
        let base = 0;
        let x = 0;
        let anchor = cursor; // magnified position of the cursor's point in the row
        for (let i = 0; i < win.slots.length; i++) {
            const w = slotWidth(i);
            const d = Math.abs(cursor - (base + w / 2));
            const s = root.isDivider(win.slots[i]) || d >= reach ? 1 : 1 + gain * Math.cos(d / reach * Math.PI / 2) ** 2;
            if (cursor >= base)
                anchor = x + Math.min(1, (cursor - base) / w) * w * s + Math.max(0, cursor - base - w);
            centres.push(x + w * s / 2);
            scales.push(s);
            base += w;
            x += w * s;
        }
        return { centres, scales, width: Math.max(x, rowWidth), left: rowLeft + cursor - anchor };
    }

    // While a song is sung the dock is longer at one end, with the line of now over the next one, or at both, with
    // one on each. It stays as long for the whole song, and no icon ever moves for it. Without enough room there,
    // or on a side of the screen, the words are on the drop instead.
    readonly property string wingSide: ["left", "right", "both"].includes(config.lyricsSide) ? config.lyricsSide : ""
    readonly property real wingRoom: sideways || !wingSide ? 0 : Math.min(wingSide === "both" ? 290 : 330, (length - rowWidth) / 2 - pad - 16 - (config.clock && wingSide !== "left" ? 236 : 0))
    readonly property real wingLeft: wingSide !== "right" ? wing : 0
    readonly property real wingRight: wingSide !== "left" ? wing : 0
    readonly property bool winged: root.live.singing && wingRoom >= 150
    property bool sung: false // a moment longer, so that it doesn't close between two songs
    property real wing: sung && out ? wingRoom : 0

    onWingedChanged: {
        if (winged)
            sung = true;
    }

    Timer {
        interval: 2500
        running: win.sung && !win.winged
        onTriggered: win.sung = false
    }

    Behavior on wing { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }

    // With the music, its upper edge moves and the icons ride on that. They are found by where they
    // are along the dock, so they are as easy to hit. A smooth wave over 16 places; edge.frag and glass.frag draw the same.
    property real dancing: root.beat.active && win.out ? 1 : 0
    readonly property real leap: icon * 0.8
    readonly property real swell: root.beat.poked === win ? 1 : dancing // also for the ripple of a click
    readonly property var wave: root.beat.levels.map(v => v * leap * swell)

    function waveAt(part: real): real {
        const at = part * 17 - 1;
        let sum = 0;
        for (let i = Math.max(0, Math.floor(at) - 1); i <= Math.min(wave.length - 1, Math.floor(at) + 2); i++) {
            const t = Math.abs(at - i);
            sum += wave[i] * (t < 1 ? 2 / 3 - t * t + t * t * t / 2 : t < 2 ? (2 - t) ** 3 / 6 : 0);
        }
        return sum;
    }

    Behavior on dancing { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }
    Behavior on mag { NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
    Behavior on slide { NumberAnimation { duration: 260; easing.type: win.out ? Easing.OutCubic : Easing.InCubic } }

    // Hyprland doesn't place a window again when it starts or stops reserving space, so the dock's
    // window is made afresh whenever hiding is turned on or off, or the dock moves to another edge
    property bool remaking: false

    // With hiding off, gone while something is fullscreen. Only being behind it isn't enough: a window
    // that can't be seen isn't drawn, and then can't change its layer to come out again either.
    readonly property bool away: !config.autoHide && !win.summoned && !win.keys && !win.panelOpen && root.fullscreenOn(win.home) === true

    Timer {
        id: remake

        interval: 60
        onTriggered: {
            win.remaking = false;
            if (win.out) {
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
            if (config.autoHide)
                aboveShot.source = null;
            win.remaking = true;
            remake.restart();
        }

        function onPositionChanged(): void {
            win.closePopup();
            win.remaking = true;
            remake.restart();
        }
    }

    visible: !remaking && (win.out && !away || slide > 0)
    color: "transparent"
    // Room for a tall menu, or wide previews on the side
    // Up to the other side of the screen, as the player can only be pulled as far as this window goes
    implicitHeight: (screen?.height ?? 1080) - scene.reserved[1] - scene.reserved[3]
    implicitWidth: (screen?.width ?? 1920) - scene.reserved[0] - scene.reserved[2]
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
    WlrLayershell.layer: (low || !config.autoHide && !win.settled && !win.summoned) && !win.keys && !win.panelOpen ? WlrLayer.Top : WlrLayer.Overlay

    property bool low: false
    readonly property bool lowWanted: win.settled && !win.atEdge && !cover.touched && !engaged && !popupHover.hovered && !dropHover.hovered && !(statusLoader.item?.hovered ?? false)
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
    readonly property bool holding: pressedId !== "" || dragId !== "" || resizeFrom !== null || groupDragging

    mask: Region {
        readonly property real tall: win.margin + win.pillHeight + (win.engaged ? win.overflow : 0)
        readonly property rect area: win.toWindow(win.holding || win.catching || win.playerHeld ? Qt.rect(0, 0, win.length, win.depth) : Qt.rect(win.rowLeft - win.pad - win.wingLeft, win.depth - tall, win.rowWidth + win.pad * 2 + win.wingLeft + win.wingRight, tall))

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

        Region {
            readonly property var pet: petLoader.item
            readonly property rect area: pet?.visible ? win.toWindow(Qt.rect(pet.x, pet.y + dock.y, pet.width, pet.height)) : Qt.rect(0, 0, 0, 0)

            x: area.x
            y: area.y
            width: area.width
            height: area.height
        }

        Region {
            readonly property rect area: drop.shown ? win.toWindow(Qt.rect(drop.x, drop.y + dock.y, drop.width, drop.height + drop.gap)) : Qt.rect(0, 0, 0, 0)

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
                if (root.tools.dragging) { // from the shelf itself, which has to stay
                    drag.accepted = false;
                    return;
                }
                root.take(win, true);
                win.closePopup();
                win.cursor = drag.x - win.rowLeft;
                win.hovering = true;
            }
            onPositionChanged: drag => win.cursor = drag.x - win.rowLeft
            onExited: win.hovering = false
            onDropped: drop => {
                const id = root.tools.target(win.slots[win.hot] ?? "");
                if (id)
                    root.dropOn(id, drop.urls);
                drop.accept();
                win.hovering = false;
            }
        }

        MouseArea {
            id: mouseArea

            property bool onCover: false // it may be pulled off the dock
            property bool pulls: false
            property bool handled: false // this press became a drag, resize or menu, not a click
            property point last

            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
            cursorShape: win.resizeFrom || (win.hovering && win.hot < 0 && root.isDivider(win.slots[win.slotAt(win.cursor)] ?? "")) ? (win.sideways ? Qt.SizeHorCursor : Qt.SizeVerCursor) : Qt.ArrowCursor
            onEntered: {
                root.take(win, false);
                last = Qt.point(mouseX, mouseY);
                win.drift = Qt.point(0, 0);
                // Bringing the dock forward can report the pointer entering without it moving, which
                // shouldn't take the icon chosen from the keyboard
                if (!win.popupOpen && !win.keys)
                    win.cursor = mouseX - win.rowLeft;
                win.hovering = true;
            }
            onPressed: mouse => {
                root.take(win, true);
                handled = false;
                win.pressedId = "";
                onCover = pulls = false;
                if (win.catching && (mouse.y < win.depth - win.margin - win.pillHeight - win.overflow || mouse.x < win.rowLeft - win.pad || mouse.x > win.rowLeft + win.rowWidth + win.pad)) {
                    handled = true;
                    root.hide();
                    return;
                }
                if (mouse.button !== Qt.LeftButton || win.popupOpen)
                    return;
                const id = win.slots[win.slotAt(win.cursor)] ?? "";
                if (root.isDivider(id))
                    win.resizeFrom = { y: mouse.y, size: config.iconSize };
                else if (id && !/^[@&=?!%^/]/.test(id))
                    win.pressedId = id;
                onCover = id === "&media" && root.player !== null && mouse.y > height - win.margin - win.pillHeight - win.overflow;
                win.pressedAt = mouse.x;
                win.pressedY = mouse.y;
            }
            onPressAndHold: mouse => {
                if (mouse.button !== Qt.LeftButton || win.popupOpen || win.dragId || win.hot < 0 || pulls)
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
                if (onCover && !pulls && Math.hypot(mouse.x - win.pressedAt, mouse.y - win.pressedY) > 10)
                    pulls = handled = true;
                if (pulls)
                    win.hovering = false; // it is out of the dock
                if (pulls) { // by its middle
                    const size = root.floater.size;
                    win.pull(mouseArea.mapToItem(null, mouse.x, mouse.y), Qt.point(size.width / 2 - 4, size.height / 2 - 2), win.coverThere);
                    return;
                }
                root.take(win, false);
                const moved = mouse.x !== last.x || mouse.y !== last.y;
                win.drift = Qt.point(win.drift.x * 0.7 + mouse.x - last.x, win.drift.y * 0.7 + mouse.y - last.y);
                last = Qt.point(mouse.x, mouse.y);
                if (!win.popupOpen && (moved || !win.keys)) // hold still while choosing from a menu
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
                if (pulls) {
                    onCover = pulls = false;
                    win.hovering = false;
                    win.pulled();
                    return;
                }
                onCover = false;
                win.listening = false; // not before, as a drag ends when the keyboard goes to another window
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
                if (pulls)
                    win.pulled();
                onCover = pulls = false;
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
                if (win.hot >= 0 && !win.popupOpen) {
                    if (wheel.modifiers & Qt.ControlModifier)
                        root.turn(win.slots[win.hot], wheeled > 0 ? -1 : 1);
                    else
                        root.scroll(win.slots[win.hot], wheeled > 0 ? -1 : 1);
                }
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
                    feel.click(win.slots[win.hot], (win.geometry.centres[win.hot] + win.pad + win.wingLeft) / pill.width);
                    root.activate(win.slots[win.hot], mouse.button === Qt.MiddleButton);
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

                x: win.geometry.left - win.pad - win.wingLeft
                y: parent.height - win.margin - height
                width: win.geometry.width + win.pad * 2 + win.wingLeft + win.wingRight
                height: win.pillHeight
                readonly property color fill: Qt.alpha(theme.surface, config.glass ? 0.9 : theme.alpha)
                readonly property color line: Qt.alpha(theme.text, 0.13)
                readonly property matrix4x4 waves: Qt.matrix4x4(...win.wave.map((_, i) => win.wave[i % 4 * 4 + (i >> 2)])) // by columns
                readonly property color glow: Qt.alpha(theme.glow, win.dancing * (0.3 + 0.7 * win.root.beat.glow))
                readonly property real above: Math.max(win.swell > 0 ? win.leap * 1.25 : 0, drop.visible ? pill.y - drop.y + 14 : 0)
                readonly property real beside: drop.visible ? Math.max(0, pill.x - drop.x, drop.x + drop.width - pill.x - pill.width) + 14 : 0
                readonly property vector4d drop_: Qt.vector4d(drop.x + drop.width / 2 - pill.x - pill.width / 2, drop.y + drop.height / 2 - pill.y - pill.height / 2, drop.width / 2, drop.height / 2)
                // Once out it lets go of a dancing dock, whose waves would keep sticking to it and tearing off
                readonly property real goo: drop.visible ? Math.max(0.01, 30 * Math.min(1, drop.rise * 2) * (1 - win.dancing * Math.max(0, Math.min(1, (drop.rise - 0.6) / 0.35)))) : 0

                readonly property color rim: Qt.alpha(theme.accent, 0.5)
                property real lamp: win.mag
                readonly property vector2d spot: Qt.vector2d(win.rowLeft + win.cursor - x - width / 2, lamp)
                readonly property vector2d room: Qt.vector2d(1000, win.margin + (win.slide - 1) * (win.pillHeight + win.margin + 2))
                readonly property bool shaded: GraphicsInfo.api !== GraphicsInfo.Software

                radius: Math.min(28, height * 0.38)
                color: win.glass || ripple.visible ? "transparent" : fill
                border.width: win.glass || ripple.visible ? 0 : 1
                border.color: line

                ShaderEffect {
                    id: ripple

                    readonly property real radius: pill.radius
                    readonly property real above: pill.above
                    readonly property real beside: pill.beside
                    readonly property vector4d drop: pill.drop_
                    readonly property real goo: pill.goo
                    readonly property color rim: pill.rim
                    readonly property vector2d spot: pill.spot
                    readonly property vector2d room: pill.room
                    readonly property real peak: win.leap * 1.25
                    readonly property color glow2: theme.glow2
                    readonly property size size: Qt.size(width, height)
                    readonly property color fill: pill.fill
                    readonly property color line: pill.line
                    readonly property matrix4x4 waves: pill.waves
                    readonly property color glow: pill.glow

                    readonly property real margin: 16

                    visible: !win.glass && pill.shaded
                    x: -beside - margin
                    y: -above - margin
                    width: parent.width + beside * 2 + margin * 2
                    height: parent.height + above + margin * 2
                    fragmentShader: Qt.resolvedUrl("edge.frag.qsb")
                }

                Glass {
                    visible: win.glass
                    backdrop: backdrop
                    picture: scene
                    watch: [pill.x, pill.y, dock.y, scene.x, scene.y, win.turn, win.width, win.height]
                    tint: theme.surface
                    tintAmount: config.opacity ?? 0.3
                    above: pill.above
                    beside: pill.beside
                    drop: pill.drop_
                    goo: pill.goo
                    rim: pill.rim
                    spot: pill.spot
                    room: pill.room
                    peak: win.leap * 1.25
                    glow2: theme.glow2
                    waves: pill.waves
                    glow: pill.glow
                }

                Loader {
                    anchors.fill: parent
                    active: config.weatherGlass && win.out && win.visible && (root.tools.weather?.now ? root.tools.weather.sky(root.tools.weather.now.code, root.tools.weather.now.day) !== "" : false)

                    sourceComponent: WeatherGlass {
                        width: pill.width
                        height: pill.height
                        weather: root.tools.weather
                        theme: win.theme
                        calm: root.light
                    }
                }
            }

            Repeater {
                model: ScriptModel {
                    values: win.slots
                }

                Item {
                    id: slot

                    required property string modelData
                    required property int index

                    readonly property bool media: modelData === "&media"
                    readonly property bool timing: modelData === "&timer"
                    readonly property string shape: root.shapeOf(modelData)
                    readonly property bool marked: modelData === "&start" || modelData === "&search" // drawn here, in the theme's colours
                    readonly property bool working: timing ? true : media ? (root.player?.lengthSupported ?? false) && root.player.length > 0 : badge?.working ?? false
                    readonly property real progress: timing ? timers.left / timers.length : media ? (root.player?.position ?? 0) / Math.max(1, root.player?.length ?? 1) : badge?.progress ?? 0
                    readonly property bool wanted: root.wanting.includes(modelData)
                    readonly property bool separator: root.isDivider(modelData)
                    readonly property bool group: root.isGroup(modelData)
                    readonly property var windows: win.windowsByApp[modelData] ?? []
                    readonly property real size: win.icon * (win.geometry.scales[index] ?? 1)
                    readonly property bool hiddenApp: windows.length > 0 && windows.every(root.isHidden)
                    readonly property var badge: root.badges[modelData] ?? null
                    readonly property bool dragged: !win.dragOut && win.dragId !== "" && win.dragId === modelData
                    property real bounce: 0
                    // On the wave it rides up, and leans as that does
                    readonly property bool riding: win.dancing > 0 && config.danceIcons && !separator && !dragged
                    readonly property real part: (x - pill.x) / pill.width
                    property real loose: win.hot === index && (win.popupOpen || win.previewId !== "") ? 0 : 1 // not up behind its own menu

                    Behavior on loose { NumberAnimation { duration: 160 } }

                    readonly property real lean: riding ? Math.atan((win.waveAt(part - 0.02) - win.waveAt(part + 0.02)) / (pill.width * 0.04)) * 40 : 0
                    readonly property real up: bounce + (riding ? win.waveAt(part) * 0.85 * loose : 0)

                    x: dragged ? win.rowLeft + Math.max(0, Math.min(win.rowWidth, win.cursor)) : win.geometry.left + (win.geometry.centres[index] ?? 0) + (feel.giving ? feel.aside(win.geometry.left + (win.geometry.centres[index] ?? 0) - win.rowLeft - win.cursor) : 0)
                    y: pill.y + pill.height - (dragged ? 24 : 14)
                    z: dragged ? 1 : 0
                    scale: dragged ? 1.15 : arrived ? 1 : 0.4
                    opacity: arrived ? 1 : 0
                    transform: Scale {
                        yScale: feel.pressed === slot.modelData ? 1 - feel.squash : 1
                        xScale: 2 - yScale
                    }

                    // New icons grow into place
                    property bool arrived: false
                    Component.onCompleted: arrived = true
                    Behavior on scale { NumberAnimation { duration: 180; easing.type: Easing.OutBack } }
                    Behavior on opacity { NumberAnimation { duration: 120 } }

                    Behavior on x {
                        enabled: (win.dragId !== "" || feel.giving > 0) && !slot.dragged // then it also glides to its place
                        NumberAnimation { duration: 160; easing.type: Easing.OutCubic }
                    }

                    // The app in use, and the icon under the pointer where nothing is magnified
                    Rectangle {
                        id: tile

                        readonly property bool under: win.hot === slot.index && !config.magnify && !win.keys
                        readonly property bool inUse: slot.windows.includes(root.activeWindow) || slot.modelData === "&start" && win.startOpen

                        visible: !slot.separator && !slot.dragged && (under || inUse)
                        x: -width / 2
                        y: -slot.size - 4 - slot.up
                        width: slot.size + 8
                        height: slot.size + 8
                        radius: 10 + slot.size * 0.06
                        gradient: Gradient {
                            GradientStop { position: 0; color: Qt.alpha(theme.accent, tile.under ? 0.26 : 0.2) }
                            GradientStop { position: 1; color: Qt.alpha(theme.accent2, tile.under ? 0.16 : 0.08) }
                        }
                        border.width: 1
                        border.color: Qt.alpha(theme.accent, 0.22)
                    }

                    // It would go into a folder with this one
                    Rectangle {
                        visible: root.dragOnto === slot.modelData
                        x: -width / 2
                        y: -slot.size - 4 - slot.up
                        width: slot.size + 8
                        height: slot.size + 8
                        radius: 10 + slot.size * 0.06
                        color: Qt.alpha(theme.accent, 0.22)
                        border.width: 1.5
                        border.color: theme.accent
                    }

                    // Where files can be dropped to have them at hand
                    Rectangle {
                        visible: slot.modelData === "&shelf" && fileDrop.containsDrag
                        x: -width / 2
                        y: -height + 6
                        width: (win.cell + win.shelfRoom) * (win.geometry.scales[slot.index] ?? 1) - 4
                        height: slot.size + 12
                        radius: 12
                        color: Qt.alpha(theme.accent, root.tools.target(win.slots[win.hot] ?? "") === "&shelf" ? 0.35 : 0.12)
                        border.width: 1.5
                        border.color: theme.accent
                    }

                    // The icon chosen from the keyboard, which may not be magnified
                    Rectangle {
                        visible: win.keys && win.hot === slot.index
                        x: -width / 2
                        y: -slot.size - 6 - slot.up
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
                        y: -win.icon / 2 - height / 2
                        width: 1.5
                        height: win.icon * 0.72
                        radius: 1
                        // The line colour vanishes against a see-through dock
                        gradient: Gradient {
                            GradientStop { position: 0; color: Qt.alpha(theme.text, 0) }
                            GradientStop { position: 0.5; color: Qt.alpha(theme.text, 0.34) }
                            GradientStop { position: 1; color: Qt.alpha(theme.text, 0) }
                        }
                    }

                    Image {
                        id: iconImage

                        visible: !slot.separator && !slot.marked && !slot.group && !(slot.media && root.player?.trackArtUrl) && !faceLoader.active && !slot.shape
                        x: -width / 2
                        y: -height - slot.up
                        width: slot.size
                        height: slot.size
                        rotation: slot.lean
                        transform: [ // upright on a dock turned onto its side
                            Scale { origin.x: iconImage.width / 2; origin.y: iconImage.height / 2; yScale: win.flipped ? -1 : 1 },
                            Rotation { origin.x: iconImage.width / 2; origin.y: iconImage.height / 2; angle: -win.turn }
                        ]
                        opacity: slot.hiddenApp ? 0.65 : 1
                        // Rendered once at full size, so magnifying never re-rasterises
                        sourceSize: Qt.size(win.icon * win.maxScale, win.icon * win.maxScale)
                        source: slot.separator || slot.marked || slot.shape ? "" : root.iconOf(slot.modelData)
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

                                readonly property color ink: slot.wanted ? theme.badge : used === index ? theme.accent : win.glass ? theme.text : theme.muted

                                width: used === index ? 18 : 4
                                height: 4
                                radius: 2
                                gradient: Gradient {
                                    orientation: Gradient.Horizontal

                                    GradientStop { position: 0; color: ink }
                                    GradientStop { position: 1; color: used === index && !slot.wanted ? theme.accent2 : ink }
                                }

                                Behavior on width { NumberAnimation { duration: 120 } }
                            }
                        }
                    }

                    // The icon's square, upright, for what goes on its corners
                    Item {
                        id: iconSquare

                        x: -slot.size / 2
                        y: -slot.size - slot.up
                        width: slot.size
                        height: slot.size
                        rotation: slot.lean
                        transform: [
                            Scale { origin.x: iconSquare.width / 2; origin.y: iconSquare.height / 2; yScale: win.flipped ? -1 : 1 },
                            Rotation { origin.x: iconSquare.width / 2; origin.y: iconSquare.height / 2; angle: -win.turn }
                        ]

                        Loader {
                            active: slot.shape !== ""

                            sourceComponent: Sign {
                                width: win.icon
                                height: win.icon
                                scale: slot.size / win.icon
                                transformOrigin: Item.TopLeft
                                dots: Math.ceil(win.icon * win.maxScale)
                                file: slot.shape
                                weight: win.glass ? 0.45 : 0.8
                                // Glass takes the colour of what is behind it, so there they are nearer to the text's
                                ink: Qt.tint(theme.accent, Qt.alpha(theme.text, win.glass ? 0.45 : 0))
                                ink2: Qt.tint(theme.accent2, Qt.alpha(theme.text, win.glass ? 0.3 : 0))
                            }
                        }

                        Loader {
                            anchors.fill: parent
                            active: slot.group
                            sourceComponent: DockGroupIcon {
                                shell: root
                                theme: win.theme
                                groupId: slot.modelData
                            }
                        }

                        Loader {
                            anchors.fill: parent
                            active: slot.marked

                            sourceComponent: Mark {
                                theme: win.theme
                                search: slot.modelData === "&search"
                                shape: config.startIcon
                                home: root.home
                                lit: win.hot === slot.index && win.engaged
                                open: !search && win.startOpen
                            }
                        }

                        ClippingRectangle {
                            visible: slot.media && !!root.player?.trackArtUrl
                            anchors.fill: parent
                            anchors.margins: parent.width * 0.06
                            radius: width * 0.22
                            color: theme.raised
                            opacity: win.coverHere * (root.player?.isPlaying ? 1 : 0.6)

                            Image {
                                anchors.fill: parent
                                asynchronous: true
                                source: slot.media ? root.player?.trackArtUrl ?? "" : ""
                                sourceSize: Qt.size(win.icon * win.maxScale, win.icon * win.maxScale)
                                fillMode: Image.PreserveAspectCrop
                            }
                        }

                        Loader {
                            id: faceLoader

                            active: root.tools.hasFace(slot.modelData)
                            sourceComponent: ToolFace {
                                tools: root.tools
                                theme: win.theme
                                tool: slot.modelData
                                width: win.icon
                                height: win.icon
                                scale: slot.size / win.icon
                                transformOrigin: Item.TopLeft
                            }
                        }

                        // How far a download, or the song, has got
                        Rectangle {
                            visible: slot.working
                            opacity: slot.media ? win.coverHere : 1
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
                            muted: config.sounds && sounds.muted(slot.modelData)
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

            Loader {
                id: petLoader

                active: config.pet

                sourceComponent: Pet {
                    dock: win
                    kind: config.petKind
                    pixels: config.petPixels
                    playing: root.player?.isPlaying ?? false
                    still: root.still.wanted
                    calm: root.light
                }
            }

            Rectangle {
                id: label

                readonly property string appId: win.hot >= 0 ? win.slots[win.hot] ?? "" : ""

                visible: appId !== "" && !popup.visible && !win.dragId && !win.aboveShooting
                x: win.geometry.left + (win.geometry.centres[win.hot] ?? 0) - width / 2
                y: pill.y + pill.height - 14 - win.icon * (win.geometry.scales[win.hot] ?? 1) - height - 10 - (win.dancing > 0 && config.danceIcons ? win.waveAt((x + width / 2 - pill.x) / pill.width) * 0.85 : 0)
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

            // The words of the song, at the ends
            Repeater {
                model: win.wing > 0 ? win.wingSide === "both" ? ["left", "right"] : [win.wingSide] : []

                Item {
                    id: end

                    required property string modelData
                    readonly property bool later: modelData === "right"

                    x: later ? pill.x + pill.width - win.wing : pill.x
                    y: pill.y
                    width: win.wing
                    height: pill.height
                    clip: true

                    LyricLine {
                        x: end.later ? 14 : end.width - width - 14
                        width: win.wingRoom - 32
                        height: parent.height
                        size: 15
                        next: end.later && win.wingSide === "both"
                        more: win.wingSide !== "both"
                        fit: true
                        lyrics: root.lyrics
                        theme: win.theme
                        on: win.sung && win.out
                        opacity: Math.max(0, win.wing / Math.max(1, win.wingRoom) * 2 - 1)
                    }

                    Rectangle {
                        x: end.later ? 0 : end.width - 1
                        anchors.verticalCenter: parent.verticalCenter
                        width: 1
                        height: parent.height * 0.42
                        color: Qt.alpha(theme.text, 0.16)
                    }

                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: drop.open = true
                    }
                }
            }

            // The player, on its way out or back in
            Loader {
                active: win.pouring

                sourceComponent: Liquid {
                    morph: root.floater.morph
                    theme: win.theme
                    pill: pill
                    laid: r => win.fromScreen(r)
                    glass: win.glass
                    backdrop: win.glass ? backdrop : null
                    picture: scene
                    watch: [dock.y, scene.x, scene.y, win.turn, win.width, win.height]
                    waves: pill.waves
                    fill: win.glass ? Qt.alpha(theme.surface, config.opacity ?? 0.3) : pill.fill
                }
            }

            // What the dock tells about, on a drop that comes out of it
            Item {
                id: drop

                property bool open: false // to the whole player
                property bool taken: false // it was pulled off, and is the player's own drop now
                readonly property string kind: open ? "player" : root.live.kind === "lyrics" && win.wingRoom >= 150 ? "" : root.live.kind
                readonly property bool shown: kind !== "" && win.out && !popup.visible && !field.visible && !win.dragId && !win.resizeFrom && !win.panelOpen && !win.aboveShooting && !root.floater.pulling && !win.pouring
                property real rise: shown ? 1 : 0
                property real across: face.wanted.width
                property real tall: face.wanted.height
                // Out of the way of what the pointer is on
                property real gap: 9 + (win.engaged && !dropHover.hovered ? win.overflow * win.mag + (label.visible ? 34 : 0) : 0)
                readonly property real grown: Math.max(0.05, Math.min(1.12, 0.25 + 0.75 * rise))
                readonly property string slotId: face.kind === "volume" ? face.notice?.app ?? "&media" : /^(song|player|lyrics)$/.test(face.kind) ? "&media" : ""
                readonly property real from: {
                    const i = win.slots.indexOf(slotId);
                    return i < 0 || !slotId ? pill.x + pill.width / 2 : win.geometry.left + win.geometry.centres[i];
                }
                readonly property real fullWidth: win.sideways ? tall : across
                readonly property real fullHeight: win.sideways ? across : tall
                readonly property real middle: fullWidth + 28 > pill.width ? pill.x + pill.width / 2 : Math.max(pill.x + 14 + fullWidth / 2, Math.min(pill.x + pill.width - 14 - fullWidth / 2, from))
                // It floats on the highest wave below it, up with a beat and slowly down, as words that jump can't be read
                readonly property real under: visible && win.dancing > 0 ? Math.max(0, ...[-0.4, -0.2, 0, 0.2, 0.4].map(k => win.waveAt((middle + k * width - pill.x) / pill.width))) : 0
                property real ride: 0
                property real rode: 0
                readonly property real waves: (ride * 0.55 + win.leap * 0.5) * win.dancing

                onUnderChanged: {
                    const now = Date.now(), time = Math.min(100, now - rode);
                    rode = now;
                    ride += (under - ride) * (1 - Math.exp(-time / (under > ride ? 180 : 1400)));
                }

                visible: rise > 0.01 || open && root.floater.pulling // which it has to be to keep the pointer
                width: fullWidth * grown
                height: fullHeight * grown
                x: middle - width / 2
                y: pill.y + pill.height / 2 - height / 2 - (pill.height / 2 + gap + waves + fullHeight / 2) * Math.max(0, rise)
                onShownChanged: if (!shown && !root.floater.pulling) open = false

                Behavior on rise { enabled: !drop.taken; SpringAnimation { spring: 3.6; damping: 0.3; epsilon: 0.003 } }
                Behavior on across { enabled: drop.visible; SpringAnimation { spring: 4; damping: 0.36; epsilon: 0.2 } }
                Behavior on tall { enabled: drop.visible; SpringAnimation { spring: 4; damping: 0.36; epsilon: 0.2 } }
                Behavior on gap { SpringAnimation { spring: 4; damping: 0.4; epsilon: 0.2 } }

                Connections {
                    target: root.live

                    function onPulsed(): void {
                        bump.restart();
                    }
                }

                SequentialAnimation {
                    id: bump

                    NumberAnimation { target: faceHolder; property: "scale"; to: 1.06; duration: 90; easing.type: Easing.OutCubic }
                    NumberAnimation { target: faceHolder; property: "scale"; to: 1; duration: 260; easing.type: Easing.OutBack }
                }

                HoverHandler {
                    id: dropHover

                    enabled: drop.shown
                    onHoveredChanged: {
                        root.live.held = hovered;
                        if (hovered)
                            root.take(win, false);
                    }
                }

                Timer {
                    interval: 700
                    running: drop.open && !dropHover.hovered && !face.held && !root.floater.pulling
                    onTriggered: drop.open = false
                }

                Item {
                    id: faceHolder

                    anchors.centerIn: parent
                    width: drop.across
                    height: drop.tall
                    opacity: Math.max(0, Math.min(1, (drop.rise - 0.55) / 0.35))
                    transform: [
                        Scale { origin.x: faceHolder.width / 2; origin.y: faceHolder.height / 2; yScale: win.flipped ? -1 : 1 },
                        Rotation { origin.x: faceHolder.width / 2; origin.y: faceHolder.height / 2; angle: -win.turn }
                    ]

                    DropFace {
                        id: face

                        // What it was while it goes back in
                        readonly property string now: drop.kind
                        readonly property var latest: root.live.notice

                        anchors.fill: parent
                        live: root.live
                        shell: root
                        theme: win.theme
                        bars: config.visualizer
                        node: kind === "player" ? sounds.byApp[root.appOfPlayer(root.player)]?.[0] ?? null : null
                        onNowChanged: if (now) kind = now
                        onLatestChanged: if (latest) notice = latest
                        Component.onCompleted: if (now) kind = now
                        onPressed: {
                            if (kind === "song" || kind === "lyrics")
                                drop.open = true;
                            else if (kind === "note")
                                root.live.dismiss();
                        }
                        onPulled: (at, from) => {
                            const seed = win.onScreen(Qt.rect(drop.x, drop.y, drop.width, drop.height));
                            drop.taken = root.floater.liquid;
                            win.pull(at, from, seed);
                        }
                        onDropped: win.pulled()
                    }
                }
            }

            // What is being typed
            Rectangle {
                id: field

                readonly property real across: Math.max(170, fieldRow.width + 36)

                visible: win.keys && !popup.visible && !win.aboveShooting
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

            Feel {
                id: feel

                anchors.fill: parent
                dock: win
                shell: root
                active: config.lively && !root.still.wanted
            }

            // What is on the drop. Over everything, as it is what the pointer has
            Loader {
                id: pouredFace

                readonly property rect at: win.pouring ? win.fromScreen(root.floater.morph.body) : Qt.rect(0, 0, 0, 0)

                active: win.pouring
                x: at.x + (at.width - width) / 2
                y: at.y + (at.height - height) / 2
                width: win.sideways ? at.height : at.width
                height: win.sideways ? at.width : at.height
                transform: [
                    Scale { origin.x: pouredFace.width / 2; origin.y: pouredFace.height / 2; yScale: win.flipped ? -1 : 1 },
                    Rotation { origin.x: pouredFace.width / 2; origin.y: pouredFace.height / 2; angle: -win.turn }
                ]

                sourceComponent: PlayerFace {
                    enabled: false // the pointer is somebody else's
                    player: root.player
                    theme: win.theme
                    lyrics: root.lyrics
                    cover: root.floater.morph.cover
                    round: root.floater.morph.round
                    grown: Math.max(0, Math.min(1, root.floater.morph.grown))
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
                readonly property bool tool: win.tool !== ""
                readonly property bool preview: !win.popupOpen && win.previewId !== ""

                visible: (win.popupOpen || preview) && !win.aboveShooting
                opacity: root.floater.pulling || win.pouring ? 0 : 1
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
                readonly property real across: groupId !== "" ? (groupView.item?.implicitWidth ?? 264) + 12 : preview ? (win.previewGroup?.width ?? 0) + 12 : tool ? (toolView.item?.implicitWidth ?? 0) + 12 : stack ? 412 : 264
                readonly property real tall: (groupId !== "" ? groupView.item?.implicitHeight ?? 0 : preview ? win.previewGroup?.height ?? 0 : tool ? toolView.item?.implicitHeight ?? 0 : stack ? stackView.height : menuColumn.implicitHeight) + 12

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
                        id: mediaCard

                        anchors.horizontalCenter: parent.horizontalCenter
                        z: current ? 1 : 0
                        player: config.media ? root.player : null
                        theme: win.theme
                        current: win.previewId === "&media"
                        showBars: config.visualizer
                        node: current ? sounds.byApp[root.appOfPlayer(player)]?.[0] ?? null : null
                        lyrics: root.lyrics
                        movable: true
                        onPulled: (at, from) => win.pull(at, from, win.onScreen(Qt.rect(popup.x, popup.y, popup.width, popup.height)))
                        onDropped: win.pulled()
                        onCurrentChanged: if (current) win.previewGroup = this
                        onRaised: root.raisePlayer()
                    }

                    // One row of cards per app, so the next app's can fade in over the last one's
                        Repeater {
                            model: ScriptModel {
                                values: win.picturing && config.previews ? Object.keys(win.windowsByApp) : []
                            }

                            Column {
                                id: group

                                required property string modelData

                                // As many as fit, shrinking to make room; the menu lists the rest
                                readonly property var windows: (win.windowsByApp[modelData] ?? []).slice(0, Math.floor(win.previewRoom / 176))
                                readonly property real cardWidth: Math.min(340, win.previewRoom / Math.max(1, windows.length) - 20)
                                readonly property bool current: win.previewId === modelData
                                readonly property var player: root.playerOf(modelData)
                                readonly property var heard: sounds.byWindow(modelData, win.windowsByApp[modelData] ?? [])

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

                                        Column {
                                            id: cell

                                            required property var modelData
                                            readonly property var streams: group.heard.of[group.windows.indexOf(modelData)] ?? []

                                            PreviewCard {
                                                id: card

                                                modelData: cell.modelData
                                                app: group.modelData
                                                enabled: group.current
                                                live: group.visible
                                                maxWidth: group.cardWidth
                                            }

                                            VolumeRow {
                                                visible: cell.streams.length > 0
                                                enabled: group.current
                                                width: card.width
                                                height: 30
                                                sounds: win.sounds
                                                of: cell.streams
                                                theme: win.theme
                                            }
                                        }
                                    }
                                }

                                // What can't be told to be from one of the windows
                                VolumeRow {
                                    visible: group.heard.rest.length > 0
                                    enabled: group.current
                                    width: cards.width
                                    height: 30
                                    sounds: win.sounds
                                    of: group.heard.rest
                                    theme: win.theme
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

                                        visible: songCover.status === Image.Ready
                                        x: 8
                                        y: 9
                                        width: 36
                                        height: 36
                                        radius: 6
                                        color: "transparent"

                                        Image {
                                            id: songCover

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
                                        theme: win.theme
                                        all: !group.player
                                    }
                                }
                            }
                        }
                    }

                    Loader {
                        id: toolView

                        x: 6
                        y: 6
                        width: parent.width - 12
                        height: parent.height - 12

                        Connections {
                            target: win

                            function onToolChanged(): void {
                                if (win.tool)
                                    toolView.setSource(root.tools.viewOf(win.tool), { win: win, shell: root, tools: root.tools, theme: win.theme });
                                else
                                    toolView.source = "";
                            }
                        }
                    }

                    Loader {
                        id: groupView

                        active: win.groupId !== ""
                        visible: active
                        x: 6
                        y: 6
                        width: parent.width - 12
                        height: parent.height - 12

                        sourceComponent: DockFolder {
                            win: win
                            shell: root
                            theme: win.theme
                            groupId: win.groupId
                        }
                    }

                    Column {
                        id: menuColumn

                        visible: win.menuOpen && !popup.stack && win.groupId === ""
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

    // Panels above a resting dock may take the pointer there, as Caelestia does around the edges of an
    // empty workspace. This covers the dock, and touching it brings the dock to the front. It then closes,
    // which makes Hyprland look again at what is under the pointer.
    readonly property bool covered: cover.visible

    function touch(): void {
        cover.touch();
    }

    Scope {
        PanelWindow {
            id: cover

            property bool touched: false

            readonly property real length: win.rowWidth + win.pad * 2
            readonly property real depth: win.margin + win.pillHeight

            visible: (win.low && win.settled || coverTimer.running) && !win.remaking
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
    }

    LazyLoader {
        id: statusLoader

        active: win.config.clock && win.visible // until it has gone, with the dock

        Status {
            shell: win.root
            config: win.config
            theme: win.theme
            dock: win
            visible: true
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
    color: Qt.alpha(theme.text, itemMouse.containsMouse || win.keys && GridView.isCurrentItem ? 0.12 : 0)

    Image {
        id: preview

        anchors.horizontalCenter: parent.horizontalCenter
        y: 8
        width: 56
        height: 56
        asynchronous: item.picture // not for icons: see StartIcon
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

        visible: !row.divider && !row.modelData.turn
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

    // How loud an app is
    Loader {
        active: !!row.modelData.turn
        anchors.fill: parent

        sourceComponent: VolumeRow {
            sounds: win.sounds
            of: row.modelData.app
            theme: win.theme
        }
    }
}
}
