pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import Quickshell.Widgets

// The Start menu: pinned apps, all of them by letter or by kind, a search, and the way out. Only there while it is open.
PanelWindow {
    id: menu

    required property var shell
    required property var config
    required property var theme
    required property var dock // the dock's window, which it opens beside

    signal dismissed

    property string page: "pinned" // or "all", or one of the groups
    property int chosen: 0 // in `order`
    property var dirs: [] // Documents, Downloads and Pictures
    property string sure: "" // asked for once; restarting and the like want a second click
    readonly property bool searching: field.text.trim() !== ""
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

    readonly property var pinned: (config.startPinned.length ? config.startPinned : config.pinned).filter(id => shell.entryFor(id))

    // What is used most from here and from the dock, then what is open
    readonly property var recommended: {
        const used = Object.keys(finder.used).filter(id => shell.entryFor(id)).sort((a, b) => finder.used[b] - finder.used[a]);
        const open = Object.keys(shell.windowsByApp).filter(id => shell.entryFor(id));
        return [...new Set([...used, ...open])].filter(id => !pinned.includes(id)).slice(0, 6);
    }

    // What the arrow keys go through, in the order it is on the page
    readonly property var order: searching ? finder.results : page === "pinned" ? [...pinned, ...recommended] : page === "all" ? apps.map(e => e.id) : kinds[page] ?? []

    onOrderChanged: chosen = 0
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
        return id[0] === "!" ? finder.sayAction(id) : id[0] === "?" ? `Search the web for \u201c${id.slice(1)}\u201d` : id[0] === "=" ? id.slice(1) : shell.nameOf(id);
    }

    function noteOf(id: string): string {
        if (id[0] === "%")
            return id.split("/").slice(-2, -1)[0] ?? "";
        const window = searching ? finder.titled(id) : null;
        return ({ "=": "Copy", "?": "", "!": "" })[id[0]] ?? window?.title ?? (shell.windowsByApp[id] ? "Open now" : page === "pinned" && finder.used[id] ? "Used often" : searching ? "App" : "");
    }

    function open(id: string): void {
        if (!id)
            return;
        if (id[0] === "!") {
            if (finder.act(id))
                dismissed();
            return;
        }
        const window = searching && shell.entryFor(id) ? finder.titled(id) : null;
        dismissed();
        if (window) {
            shell.focusWindow(window);
        } else if (shell.entryFor(id)) {
            shell.count(id);
            shell.launch(id);
            shell.hide();
        } else {
            shell.activate(id, false);
        }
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

    // The rows a click with the right button on an app gives, as the dock's menus have them
    function rowsFor(id: string): var {
        const entry = shell.entryFor(id);
        const flip = (key, list) => shell.set(key, list.includes(id) ? list.filter(p => p !== id) : [...list, id]);
        return [
            { text: "Open", run: () => menu.open(id) },
            ...entry.actions.map(a => ({
                        text: a.name,
                        run: () => {
                            a.execute();
                            menu.dismissed();
                            menu.shell.hide();
                        }
                    })),
            {},
            { text: pinned.includes(id) ? "Unpin from Start" : "Pin to Start", run: () => flip("startPinned", pinned) },
            { text: config.pinned.includes(id) ? "Remove from Dock" : "Keep in Dock", run: () => shell.togglePin(id) }
        ];
    }

    function step(by: int): void {
        chosen = Math.max(0, Math.min(order.length - 1, chosen + by));
    }

    function key(event: var): void {
        const k = event.key;
        const grid = !searching && page !== "all";
        // Below the pinned apps are the others, two to a row
        const low = page === "pinned" && chosen >= pinned.length;
        event.accepted = true;
        if (k === Qt.Key_Escape)
            rows.app ? rows.app = "" : searching ? field.text = "" : dismissed();
        else if (k === Qt.Key_Down)
            step(!grid ? 1 : low ? 2 : page === "pinned" && chosen + across >= pinned.length ? pinned.length - chosen : across);
        else if (k === Qt.Key_Up)
            step(!grid ? -1 : low ? (chosen - pinned.length < 2 ? pinned.length - 1 - chosen : -2) : -across);
        else if (k === Qt.Key_Return || k === Qt.Key_Enter)
            open(order[chosen]);
        else if (k === Qt.Key_Tab || k === Qt.Key_Backtab) {
            const all = ["pinned", "all", ...groups.map(g => g.name).filter(g => kinds[g])];
            field.text = "";
            page = all[(all.indexOf(page) + (k === Qt.Key_Tab && !(event.modifiers & Qt.ShiftModifier) ? 1 : -1) + all.length) % all.length];
        } else if (grid && k === Qt.Key_Left)
            step(-1);
        else if (grid && k === Qt.Key_Right)
            step(1);
        else
            event.accepted = false;
    }

    color: "transparent"
    implicitWidth: 714
    implicitHeight: Math.min(596, (screen?.height ?? 1080) - 40)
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
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

    // The screen as it is before the menu shows, for the glass to bend. The menu waits for it, but not for long
    property bool ready: !config.glass

    Component.onCompleted: if (config.glass) shot.source = screen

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
        visible: menu.config.glass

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
        active: menu.visible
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

        readonly property bool glass: menu.config.glass && shot.hasContent

        anchors.fill: parent
        opacity: menu.ready ? 1 : 0
        radius: 20
        color: glass ? "transparent" : Qt.alpha(menu.theme.raised, 0.98)
        border.width: glass ? 0 : 1
        border.color: Qt.alpha(menu.theme.text, 0.13)
        focus: true

        Glass {
            visible: sheet.glass
            backdrop: backdrop
            picture: scene
            watch: [menu.width, menu.height, scene.x, scene.y]
            tint: menu.theme.raised
            tintAmount: 0.82
            blur: 18
        }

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
                ink: menu.theme.muted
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
                color: menu.theme.muted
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
                name: "Pinned"
                signs: ["view-pin-symbolic", "pin-symbolic", "starred-symbolic"]
                current: !menu.searching && menu.page === "pinned"
                onClicked: menu.go("pinned")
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
            sourceComponent: menu.searching ? foundPage : menu.page === "pinned" ? pinnedPage : menu.page === "all" ? allPage : groupPage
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

            Row {
                anchors.right: parent.right
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                Way {
                    name: "Dock settings"
                    signs: ["preferences-system-symbolic", "emblem-system-symbolic", "configure-symbolic"]
                    onClicked: {
                        menu.dismissed();
                        menu.shell.openSettings();
                    }
                }

                Repeater {
                    model: ["lock", "sleep", "logout", "restart", "off"]

                    Way {
                        required property string modelData

                        name: finder.actions[modelData].name
                        signs: [finder.actions[modelData].icon + "-symbolic", finder.actions[modelData].icon]
                        asking: menu.sure === modelData
                        onClicked: menu.doIt(modelData)
                    }
                }
            }
        }

        // ---- A menu for one app ----

        Rectangle {
            id: rows

            property string app: ""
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
                    model: rows.app ? menu.rowsFor(rows.app) : []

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
            readonly property point at: over ? over.mapToItem(sheet, over.width / 2, over.height) : Qt.point(0, 0)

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
    }

    function go(to: string): void {
        rows.app = "";
        field.text = "";
        page = to;
    }

    // ---- What is on each page ----

    Component {
        id: pinnedPage

        Flickable {
            contentHeight: both.height
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Column {
                id: both

                width: parent.width

                Heading { text: "Pinned" }

                Tiles { ids: menu.pinned }

                Words {
                    visible: !menu.pinned.length
                    x: 8
                    height: 50
                    verticalAlignment: Text.AlignVCenter
                    color: menu.theme.muted
                    text: "Right-click an app to pin it here."
                }

                Heading {
                    visible: menu.recommended.length > 0
                    text: "Recommended"
                }

                Grid {
                    id: pairs

                    width: parent.width
                    columns: 2

                    Repeater {
                        model: menu.recommended

                        Spot {
                            id: pair

                            required property string modelData
                            required property int index

                            app: modelData
                            at: menu.pinned.length + index
                            width: pairs.width / 2
                            height: 52
                            cut: pairName.truncated

                            Icon {
                                x: 8
                                anchors.verticalCenter: parent.verticalCenter
                                size: 32
                                app: pair.modelData
                            }

                            Words {
                                id: pairName

                                x: 52
                                y: 9
                                width: parent.width - 60
                                elide: Text.ElideRight
                                text: menu.nameOf(pair.modelData)
                            }

                            Words {
                                x: 52
                                y: 27
                                color: menu.theme.muted
                                font.pixelSize: 11
                                text: menu.noteOf(pair.modelData)
                            }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: groupPage

        Flickable {
            id: groupView

            readonly property var ids: menu.kinds[menu.page] ?? []
            readonly property real wanted: 36 + Math.floor(menu.chosen / menu.across) * 98

            contentHeight: 36 + Math.ceil(ids.length / menu.across) * 98
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            onWantedChanged: contentY = Math.max(0, Math.min(wanted, Math.max(contentY, wanted + 98 - height)))

            Heading {
                text: menu.page
                note: `${groupView.ids.length} app${groupView.ids.length === 1 ? "" : "s"}`
            }

            Tiles {
                y: 36
                ids: groupView.ids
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

                delegate: Line {}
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
                        color: all.here === modelData ? menu.theme.accent : over.containsMouse ? menu.theme.text : menu.theme.muted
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

        ListView {
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            currentIndex: menu.chosen
            highlightMoveDuration: 0
            model: finder.results

            delegate: Column {
                id: result

                required property string modelData
                required property int index

                width: ListView.view.width

                Heading {
                    visible: result.index < 2
                    text: result.index ? "More" : "Best match"
                }

                Line {
                    modelData: result.modelData
                    index: result.index
                    width: parent.width
                    height: index ? 38 : 68
                    size: index ? 24 : 40
                }
            }
        }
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
            color: menu.theme.muted
            font.pixelSize: 11
        }
    }

    component Icon: Image {
        property string app
        property real size: 40

        width: size
        height: size
        asynchronous: true
        sourceSize: Qt.size(size * 2, size * 2)
        source: app[0] === "!" ? Quickshell.iconPath(finder.actionIcon(app), "preferences-system") : menu.shell.iconOf(app)
        fillMode: Image.PreserveAspectFit
        mipmap: true
    }

    // Something that opens an app. The pointer and the arrow keys share one choice
    component Spot: Rectangle {
        id: spot

        property string app
        property int at
        property bool cut: false
        readonly property bool on: menu.chosen === at

        radius: 10
        color: Qt.alpha(menu.theme.text, on ? 0.1 : 0)
        border.width: on ? 1 : 0
        border.color: Qt.alpha(menu.theme.text, 0.12)

        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            // Not on entering, as a list that scrolls under a resting pointer would take the choice
            onPositionChanged: menu.chosen = spot.at
            onContainsMouseChanged: containsMouse && spot.cut ? tip.tell(spot, menu.nameOf(spot.app)) : tip.done(spot)
            onClicked: mouse => {
                if (mouse.button === Qt.LeftButton) {
                    menu.open(spot.app);
                } else if (menu.shell.entryFor(spot.app)) {
                    rows.at = mapToItem(sheet, mouse.x, mouse.y);
                    rows.app = spot.app;
                }
            }
        }
    }

    component Tiles: Grid {
        id: tiles

        property var ids: []

        width: parent?.width ?? 0
        columns: menu.across

        Repeater {
            model: tiles.ids

            Spot {
                id: tile

                required property string modelData
                required property int index

                app: modelData
                at: index
                width: tiles.width / menu.across
                height: 98
                cut: tileName.truncated

                Icon {
                    x: (parent.width - width) / 2
                    y: 10
                    app: tile.modelData
                }

                // Open now
                Rectangle {
                    visible: (menu.shell.windowsByApp[tile.modelData]?.length ?? 0) > 0
                    x: (parent.width - width) / 2
                    y: 53
                    width: 14
                    height: 3
                    radius: 1.5
                    color: menu.theme.accent
                }

                Words {
                    id: tileName

                    x: 4
                    y: 60
                    width: parent.width - 8
                    height: 32
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                    font.pixelSize: 12
                    text: menu.nameOf(tile.modelData)
                }
            }
        }
    }

    component Line: Spot {
        id: line

        required property string modelData
        required property int index
        property real size: 24

        app: modelData
        at: index
        width: ListView.view?.width ?? 0
        height: 38
        cut: lineName.truncated

        Icon {
            x: 10
            anchors.verticalCenter: parent.verticalCenter
            size: line.size
            app: line.modelData
        }

        Words {
            id: lineName

            x: line.size + 24
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - x - lineNote.width - 24
            elide: Text.ElideRight
            font.pixelSize: line.size > 30 ? 16 : 13
            font.weight: line.size > 30 ? Font.DemiBold : Font.Normal
            text: menu.nameOf(line.modelData)
        }

        Words {
            id: lineNote

            anchors.right: parent.right
            anchors.rightMargin: 12
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, 170)
            elide: Text.ElideRight
            color: menu.theme.muted
            font.pixelSize: 11
            text: menu.noteOf(line.modelData)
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
        color: current ? Qt.alpha(menu.theme.accent, 0.2) : Qt.alpha(menu.theme.text, pageMouse.containsMouse ? 0.08 : 0)

        Rectangle {
            visible: pageRow.current
            y: 9
            width: 3
            height: 16
            radius: 1.5
            color: menu.theme.accent
        }

        Sign {
            x: 14
            anchors.verticalCenter: parent.verticalCenter
            names: pageRow.signs
            ink: pageRow.current ? menu.theme.accent : menu.theme.text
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

        signal clicked

        width: asking ? sureText.implicitWidth + 24 : 36
        height: 34
        radius: asking ? 17 : 8
        color: asking ? menu.theme.badge : Qt.alpha(menu.theme.text, wayMouse.containsMouse ? 0.12 : 0)

        Sign {
            visible: !way.asking
            anchors.centerIn: parent
            names: way.signs
            ink: menu.theme.text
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
                if (containsMouse) {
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
