#!/usr/bin/env bash
# Runs the dock on a desktop without a screen, uses it, and says what went wrong. For GitHub; see
# .github/workflows/linux.yml. Usage: check.sh sway|kwin
set -uo pipefail

desktop=$1
here=$(cd "$(dirname "$0")" && pwd)
out=$here/check-out
export XDG_CONFIG_HOME=$HOME/.config LIBGL_ALWAYS_SOFTWARE=1 QT_QPA_PLATFORM=wayland QS_ICON_THEME=breeze-dark

if [[ ${2:-} != inside ]]; then
    mkdir -p "$out" "$XDG_CONFIG_HOME/quickshell" "$XDG_CONFIG_HOME/lowdock" ~/.local/share/applications ~/Downloads ~/Documents
    ln -sfn "$here" "$XDG_CONFIG_HOME/quickshell/lowdock"
    echo hello >~/Documents/"letter to nobody.txt"
    i=0
    for name in "Anvil:Development" "Bramble:Game" "Cinder:Network" "Dovetail, an app with a name too long for its place:Game" \
        "Ember:AudioVideo" "Fathom:Office" "Gable:System" "Harrow:Graphics"; do
        i=$((i + 1))
        printf '[Desktop Entry]\nType=Application\nName=%s\nExec=foot -a app%s -T "%s"\nIcon=applications-other\nCategories=%s;\n' \
            "${name%:*}" $i "${name%:*}" "${name#*:}" >~/.local/share/applications/app$i.desktop
    done
    echo '{ "start": true, "clock": true, "pinned": ["app1", "app2", "app3", "app4"], "autoHide": false }' >"$XDG_CONFIG_HOME/lowdock/dock.json"
    if [[ $desktop == sway ]]; then
        printf 'output HEADLESS-1 resolution 1920x1080 bg #405070 solid_color\nseat * hide_cursor 0\nexec %q sway inside\n' "$here/check.sh" >"$out/sway.conf"
        XDG_CURRENT_DESKTOP=sway WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
            timeout 200 sway -c "$out/sway.conf" >"$out/sway.log" 2>&1
    else
        XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 \
            timeout 200 kwin_wayland --virtual --width 1920 --height 1080 --no-lockscreen --exit-with-session "$here/check.sh kwin inside" >"$out/kwin.log" 2>&1
    fi
    cat "$out/results.txt" || { tail -40 "$out/$desktop.log"; exit 1; }
    grep -q '^WRONG' "$out/results.txt" && exit 1
    grep -q '^finished' "$out/results.txt"
    exit
fi

exec >"$out/results.txt" 2>&1
expect() { # what, then the command that should work
    local what=$1
    shift
    if "$@" >/dev/null 2>&1; then echo "ok    $what"; else echo "WRONG $what"; fi
}
picture() {
    if [[ $desktop == sway ]]; then
        grim "$out/$1.png"
    else
        python3 - "$out/$1.png" <<'PY'
import os, sys, tempfile
import gi
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import Gio, GLib, GdkPixbuf
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
f = tempfile.TemporaryFile()
fds = Gio.UnixFDList.new()
i = fds.append(f.fileno())
r, _ = bus.call_with_unix_fd_list_sync("org.kde.KWin", "/org/kde/KWin/ScreenShot2", "org.kde.KWin.ScreenShot2", "CaptureWorkspace",
                                       GLib.Variant("(a{sv}h)", ({}, i)), None, 0, 10000, fds, None)
import time
m = r.unpack()[0]
size = m["stride"] * m["height"]
for _ in range(50):
    if os.fstat(f.fileno()).st_size >= size:
        break
    time.sleep(0.1)
f.seek(0)
d = bytearray(f.read(size))
d[0::4], d[2::4] = d[2::4], d[0::4]
GdkPixbuf.Pixbuf.new_from_bytes(GLib.Bytes.new(bytes(d)), GdkPixbuf.Colorspace.RGB, True, 8, m["width"], m["height"], m["stride"]).savev(sys.argv[1], "png", [], [])
PY
    fi
}
dock() { qs -c lowdock ipc call dock "$@"; }
ticks() { awk '{ print $14 + $15 }' "/proc/$pid/stat"; }

qs -c lowdock -n --no-color >"$out/dock.log" 2>&1 &
pid=$!
sleep 5
expect "the dock starts" kill -0 $pid
picture 1-rest
for i in 1 1 2 5; do
    foot -a app$i -T "Window of $i" >/dev/null 2>&1 &
    sleep 0.4
done
sleep 2
picture 2-windows
expect "the Start menu opens" dock menu
sleep 1.5
picture 3-start
expect "and closes" dock menu
sleep 1
picture 4-closed
expect "it can be used from the keyboard" dock keys
sleep 1.5
picture 5-keys
dock keys
sleep 1
expect "the settings open" dock settings
sleep 1.5
picture 6-settings
expect "Start opens over them" dock menu
sleep 1.5
picture 7-start-again
dock menu
sleep 1
expect "the colours can be read again" dock refresh
sleep 1

# Broken settings are kept, and don't stop it
cp "$XDG_CONFIG_HOME/lowdock/dock.json" "$out/good.json"
echo '{ "start": tru' >"$XDG_CONFIG_HOME/lowdock/dock.json"
sleep 1.5
expect "broken settings don't stop it" kill -0 $pid
cat "$out/good.json" >"$XDG_CONFIG_HOME/lowdock/dock.json"
sleep 1.5

for hide in false true; do
    jq ".autoHide = $hide | .showOnEmpty = false" "$out/good.json" >"$XDG_CONFIG_HOME/lowdock/dock.json"
    sleep 3
    a=$(ticks)
    sleep 10
    echo "use: hiding $hide, $(($(ticks) - a)) hundredths of a second of CPU in 10 s, $(awk '/^Pss:/ { print int($2 / 1024) }' /proc/$pid/smaps_rollup) MB"
done
expect "it is still running" kill -0 $pid
kill $pid
sleep 1
# Its own files are named in what it says
if grep -E "(WARN|ERROR).*(\.qml|scene)" "$out/dock.log" | grep -v "Cannot open: file://.*\(face\|icons\)" | sort | uniq -c | sort -rn | head -30 | tee "$out/warnings.txt" | grep .; then
    echo "WRONG it has something to complain about"
fi
echo finished
[[ $desktop == sway ]] && swaymsg exit
