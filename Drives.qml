import QtQuick
import Quickshell
import Quickshell.Io

// USB sticks, memory cards and the like. An id is "^" and the device, such as "^/dev/sdb1".
Item {
    id: drives

    property bool on: true
    property var all: ({}) // id -> { name, disk, mount, size }
    property var busy: ({}) // id -> true while it is put away
    readonly property list<string> ids: Object.keys(all)

    signal opened(path: string)

    function open(id: string): void {
        const d = all[id];
        if (d?.mount)
            opened(d.mount);
        else if (d)
            mounter.createObject(drives, { device: id.slice(1) });
    }

    // Everything on the same stick goes, and then its power, so that it can be pulled out
    function eject(id: string): void {
        const d = all[id];
        if (!d || busy[id])
            return;
        busy = Object.assign({}, busy, { [id]: true });
        const mounted = ids.filter(i => all[i].disk === d.disk && all[i].mount).map(i => i.slice(1));
        ejecter.createObject(drives, { drive: id, name: d.name, disk: d.disk, mounted: mounted });
    }

    function read(text: string): void {
        const found = {};
        const list = JSON.parse(text).blockdevices;
        const diskOf = b => b.type === "disk" ? b.path : `/dev/${b.pkname}`;
        // A system that runs from a USB drive isn't one to put away
        const system = list.filter(b => b.mountpoint && !/^\/(run\/media|media|mnt)\//.test(b.mountpoint)).map(diskOf);
        for (const b of list) {
            const disk = diskOf(b);
            const whole = list.find(o => o.path === disk);
            if (!b.fstype || !["part", "disk"].includes(b.type) || !(b.rm || whole?.rm || whole?.tran === "usb") || system.includes(disk) || /swap|LVM|crypto|raid/i.test(b.fstype))
                continue;
            found["^" + b.path] = { name: b.label || `${b.size} drive`, disk: disk, mount: b.mountpoint || "", size: b.size };
        }
        if (JSON.stringify(found) !== JSON.stringify(all))
            all = found;
        const still = {};
        for (const id in busy)
            if (found[id])
                still[id] = true;
        if (Object.keys(still).length !== Object.keys(busy).length)
            busy = still;
    }

    function tell(title: string, text: string): void {
        Quickshell.execDetached(["notify-send", "-a", "lowdock", "-i", "drive-removable-media", "--", title, text]);
    }

    onOnChanged: on ? wait.restart() : all = {}

    // Says something whenever a drive comes, goes or is opened
    Process {
        running: drives.on
        command: ["udisksctl", "monitor"]

        stdout: SplitParser {
            onRead: wait.restart()
        }
    }

    Timer {
        id: wait

        interval: 300
        running: drives.on
        onTriggered: list.running = true
    }

    Process {
        id: list

        command: ["lsblk", "-J", "-o", "PATH,PKNAME,LABEL,MOUNTPOINT,RM,TRAN,FSTYPE,SIZE,TYPE"]

        stdout: StdioCollector {
            onStreamFinished: {
                if (drives.on && text)
                    drives.read(text);
            }
        }
    }

    Component {
        id: mounter

        Process {
            id: mount

            required property string device

            running: true
            command: ["udisksctl", "mount", "-b", device]
            onExited: code => {
                // "Mounted /dev/sdb1 at /run/media/me/STICK"
                const at = / at (\/.*?)\.?\s*$/.exec(said.text)?.[1];
                if (code === 0 && at)
                    drives.opened(at);
                else
                    drives.tell("The drive couldn't be opened", wrong.text.trim());
                mount.destroy();
            }

            stdout: StdioCollector { id: said }
            stderr: StdioCollector { id: wrong }
        }
    }

    Component {
        id: ejecter

        Process {
            id: eject

            required property string drive
            required property string name
            required property string disk
            required property list<string> mounted

            running: true
            command: ["sh", "-c", 'disk=$1; shift; for p; do udisksctl unmount -b "$p" >&2 || exit 1; done; udisksctl power-off -b "$disk" >&2 || udisksctl eject -b "$disk" >&2 || [ $# -gt 0 ]', "sh", disk, ...mounted]
            onExited: code => {
                if (code === 0)
                    drives.tell(`${eject.name} can be taken out`, "");
                else
                    drives.tell(`${eject.name} is still being used`, /busy/i.test(problem.text) ? "Close the files that are open on it, then try again." : problem.text.trim());
                const left = Object.assign({}, drives.busy);
                delete left[eject.drive];
                drives.busy = left;
                wait.restart();
                eject.destroy();
            }

            stderr: StdioCollector { id: problem }
        }
    }
}
