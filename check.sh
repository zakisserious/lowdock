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
    echo '{ "start": true, "clock": true, "pinned": ["app1", "app2", "app3", "app4"], "autoHide": false, "glass": true, "updates": false }' >"$XDG_CONFIG_HOME/lowdock/dock.json"
    if [[ $desktop == sway ]]; then
        printf 'output HEADLESS-1 resolution 1920x1080 bg #405070 solid_color\nseat * hide_cursor 0\nexec %q sway inside\n' "$here/check.sh" >"$out/sway.conf"
        XDG_CURRENT_DESKTOP=sway WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
            timeout 200 sway -c "$out/sway.conf" >"$out/sway.log" 2>&1
    else
        XDG_CURRENT_DESKTOP=KDE KDE_SESSION_VERSION=6 \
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
picture() { # KWin crashes when asked for one without a graphics card
    [[ $desktop != sway ]] || grim "$out/$1.png"
}
dock() { qs -c lowdock ipc call dock "$@"; }
uses() { echo "use: $1, $(awk '/^Pss_Anon:/ { print int($2 / 1024) }' /proc/$pid/smaps_rollup) MB of its own, $(awk '/^Pss:/ { print int($2 / 1024) }' /proc/$pid/smaps_rollup) MB in all"; }
ticks() { awk '{ print $14 + $15 }' "/proc/$pid/stat"; }

# Without a graphics card it starts once more by itself, so its process is another one then
find_dock() {
    for _ in {1..20}; do
        pid=$(qs -c lowdock list 2>/dev/null | sed -n 's/.*Process ID: *//p' | head -1)
        [[ -n $pid ]] && return
        sleep 0.5
    done
}

qs -c lowdock -n --no-color >"$out/dock.log" 2>&1 &
sleep 6
find_dock
expect "the dock starts" kill -0 "$pid"
uses "just started"
if [[ -n ${ONLY_START:-} ]]; then # to compare another version with
    echo finished
    kill "$pid"
    [[ $desktop == sway ]] && swaymsg exit
    exit
fi
[[ $desktop == sway ]] || expect "KWin's helper is running" pgrep -f lowdock-kwin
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
expect "broken settings don't stop it" kill -0 "$pid"
cat "$out/good.json" >"$XDG_CONFIG_HOME/lowdock/dock.json"
sleep 1.5

for look in "false false" "false true" "true true"; do
    read -r hide glass <<<"$look"
    jq ".autoHide = $hide | .glass = $glass | .showOnEmpty = false" "$out/good.json" >"$XDG_CONFIG_HOME/lowdock/dock.json"
    sleep 3
    a=$(ticks)
    sleep 8
    echo "use: hiding $hide, glass $glass, $((($(ticks) - a) * 10 / 8)) hundredths of a second of CPU in 10 s"
    uses "hiding $hide, glass $glass"
done

# A clone updates itself, and says so when it can't
(
    set -e
    cd "$(mktemp -d)"
    export GIT_CONFIG_COUNT=2 GIT_CONFIG_KEY_0=user.name GIT_CONFIG_VALUE_0=check GIT_CONFIG_KEY_1=user.email GIT_CONFIG_VALUE_1=check@localhost
    git init -q from
    cp "$here"/{lowdock,shell.qml} from/
    git -C from add .
    git -C from commit -qm one
    git clone -q from copy
    echo "# newer" >>from/lowdock
    git -C from commit -qam two
    said=$(./copy/lowdock update) && [[ $said == *Updated.* ]]
    grep -q '# newer' copy/lowdock
    said=$(./copy/lowdock update) && [[ $said == *"newest version"* ]]
    echo "# newest" >>from/lowdock
    git -C from commit -qam three
    echo "# mine" >>copy/lowdock
    ! ./copy/lowdock update 2>/dev/null
    grep -q '# mine' copy/lowdock
) && echo "ok    a clone updates itself" || echo "WRONG a clone updates itself"
sleep 4
find_dock
expect "it is still running" kill -0 "$pid"
qs -c lowdock log 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g' >>"$out/dock.log"
kill "$pid"
sleep 1
# Its own files are named in what it says
if grep -E "(WARN|ERROR).*(\.qml|scene)" "$out/dock.log" | grep -v "Cannot open: file://.*\(face\|icons\)\|Failed to deserialize json" | sort | uniq -c | sort -rn | head -30 | tee "$out/warnings.txt" | grep .; then
    echo "WRONG it has something to complain about"
fi
echo finished
[[ $desktop == sway ]] && swaymsg exit
