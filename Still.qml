import QtQuick
import Quickshell
import Quickshell.Io

// Whether the desktop is told to leave out animations. Plasma keeps that in a file, which is watched; the
// others are asked when the dock starts and when its settings are opened.
Scope {
    id: still

    required property string desk
    required property bool asking
    property bool wanted: false

    onAskingChanged: if (asking && desk !== "plasma") question.running = true
    onDeskChanged: if (desk && desk !== "plasma") question.running = true

    FileView {
        path: still.desk === "plasma" ? `${Quickshell.env("XDG_CONFIG_HOME") || Quickshell.env("HOME") + "/.config"}/kdeglobals` : ""
        printErrors: false
        watchChanges: true
        onFileChanged: reload()
        onLoadFailed: if (still.desk === "plasma") still.wanted = false
        onLoaded: {
            const speed = text().match(/^AnimationDurationFactor=(.*)$/m);
            still.wanted = speed !== null && Number(speed[1]) === 0;
        }
    }

    Process {
        id: question

        command: ["sh", "-c", still.desk === "hyprland" ? "hyprctl getoption animations:enabled | grep -Eq '(int: 0|bool: false)' && echo false" : "gsettings get org.gnome.desktop.interface enable-animations 2>/dev/null"]

        stdout: StdioCollector {
            onStreamFinished: still.wanted = text.trim() === "false"
        }
    }
}
