#!/usr/bin/env bash
# Installs or updates the dock. Safe to re-run: your dock.json is never overwritten.
#   ./install.sh [--no-start]
# or, without downloading anything first:
#   curl -fsSL https://raw.githubusercontent.com/zakisserious/lowdock/main/install.sh | bash
set -euo pipefail

self=${BASH_SOURCE[0]:-} # empty when piped from curl

# In a function, so a download that is cut short runs nothing
main() {
config=${XDG_CONFIG_HOME:-$HOME/.config}
dest=$config/quickshell/dock
bin=$HOME/.local/bin

if [[ -n $self ]]; then
    src=$(cd "$(dirname "$self")" && pwd)
else
    src=$(mktemp -d)
    trap 'rm -rf "$src"' EXIT
    curl -fsSL https://github.com/zakisserious/lowdock/archive/refs/heads/main.tar.gz | tar xz -C "$src" --strip-components=1
fi

missing=()
for cmd in qs python3 fuzzel xdg-open; do
    command -v "$cmd" >/dev/null || missing+=("$cmd")
done
if ((${#missing[@]})); then
    echo "Missing: ${missing[*]}" >&2
    echo "On Arch: sudo pacman -S --needed quickshell python fuzzel xdg-utils" >&2
    exit 1
fi

for cmd in gio gtk-launch busctl; do
    command -v "$cmd" >/dev/null || echo "Note: without $cmd, $(case $cmd in
        gio) echo "the Trash won't work" ;;
        gtk-launch) echo "dropping files on apps won't work" ;;
        busctl) echo "there are no unread badges" ;;
    esac)."
done

if [[ -e $dest/shell.qml ]] && ! grep -q 'quickshell-dock' "$dest/shell.qml"; then
    echo "$dest already holds a different Quickshell config; not touching it." >&2
    exit 1
fi

mkdir -p "$dest"
install -m 644 "$src"/{shell.qml,Settings.qml,Glass.qml,glass.frag.qsb,trash.svg,trash-full.svg,matugen.json} "$dest/"
install -m 755 "$src/add-app.py" "$dest/add-app.py"
install -m 755 "$src/uninstall.sh" "$dest/uninstall.sh"
if [[ -e $bin/lowdock ]] && ! grep -q 'quickshell/dock' "$bin/lowdock"; then
    echo "$bin/lowdock is a different program; leaving it alone, so there's no lowdock command."
else
    install -D -m 755 "$src/lowdock" "$bin/lowdock"
    [[ :$PATH: == *":$bin:"* ]] || echo "Note: add $bin to your PATH to use the lowdock command."
fi

# First install: start with the default browser, file manager and terminal
if [[ ! -e $dest/dock.json ]]; then
    browser=$(xdg-settings get default-web-browser 2>/dev/null || true)
    files=$(xdg-mime query default inode/directory 2>/dev/null || true)
    term=foot term_id=foot
    for pair in ghostty:com.mitchellh.ghostty kitty:kitty foot:foot alacritty:Alacritty \
        wezterm:org.wezfurlong.wezterm konsole:org.kde.konsole; do
        if command -v "${pair%%:*}" >/dev/null; then
            term=${pair%%:*} term_id=${pair#*:}
            break
        fi
    done
    downloads=$(xdg-user-dir DOWNLOAD 2>/dev/null || true)
    # xdg-user-dir answers with the home folder when none is configured
    [[ -n $downloads && $downloads != "$HOME" ]] || downloads=$HOME/Downloads
    python3 - "$dest/dock.json" "$downloads" "$term" "${browser%.desktop}" "${files%.desktop}" "$term_id" <<'PY'
import json, sys
path, downloads, terminal, *pins = sys.argv[1:]
json.dump({
    "pinned": list(dict.fromkeys(p for p in pins if p)),
    "openAtLogin": [],
    "ignored": ["org.quickshell"],
    "terminal": terminal,
    "folders": [downloads],
    "trash": True,
    "autoHide": True,
    "iconSize": 52,
    "magnify": True,
    "magnification": 1.6,
    "previews": True,
    "colors": {},
    "opacity": None,
    "glass": False,
}, open(path, "w"), indent=4)
PY
fi

# Start with Hyprland. Caelestia's user files come first, as its updates leave them alone.
start='qs -c dock -d -n && qs -c dock ipc call dock login'
hypr=
for f in "$config"/caelestia/hypr-user.lua "$config"/hypr/hyprland.lua \
    "$config"/caelestia/hypr-user.conf "$config"/hypr/hyprland.conf; do
    if [[ -e $f ]]; then
        hypr=$f
        break
    fi
done
if [[ -z $hypr ]]; then
    echo "No Hyprland config found. Run this when your session starts:  $start"
elif grep -q 'qs -c dock' "$hypr"; then
    echo "Already set to start from $hypr"
else
    cp "$hypr" "$hypr.bak-dock"
    if [[ $hypr == *.lua ]]; then
        cat >>"$hypr" <<LUA

-- >>> lowdock >>>
hl.on("hyprland.start", function()
    hl.exec_cmd("$start")
end)
hl.layer_rule({ match = { namespace = "quickshell-dock" }, no_anim = true, blur = true, ignore_alpha = 0.5 })
-- <<< lowdock <<<
LUA
    else
        cat >>"$hypr" <<CONF

# >>> lowdock >>>
exec-once = $start
# <<< lowdock <<<
CONF
    fi
    echo "Added to $hypr (backup: $hypr.bak-dock)"
fi

if [[ ${1:-} != --no-start ]]; then
    # Until the old one is gone, as a second copy won't start
    for _ in {1..30}; do
        qs -c dock kill >/dev/null 2>&1 || break
        sleep 0.1
    done
    qs -c dock -d -n >/dev/null
fi
echo "Done. Rest your pointer on the bottom edge of the screen."
}

main "$@"
