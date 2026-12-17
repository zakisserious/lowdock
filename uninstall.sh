#!/usr/bin/env bash
# Removes the dock. Keeps dock.json and apps you added, unless run with --purge.
set -euo pipefail

config=${XDG_CONFIG_HOME:-$HOME/.config}
data=${XDG_DATA_HOME:-$HOME/.local/share}
dest=$config/quickshell/dock

if [[ -e $dest/shell.qml ]] && ! grep -q 'quickshell-dock' "$dest/shell.qml"; then
    echo "$dest holds a different Quickshell config; not touching it." >&2
    exit 1
fi

qs -c dock kill >/dev/null 2>&1 || true
rm -f "$dest"/{shell.qml,Settings.qml,Glass.qml,glass.frag.qsb,trash.svg,trash-full.svg,add-app.py,matugen.json,uninstall.sh}
if grep -qs 'quickshell/dock' "$HOME/.local/bin/lowdock"; then
    rm -f "$HOME/.local/bin/lowdock"
fi
if [[ ${1:-} == --purge ]]; then
    for script in "$dest"/apps/dock-*.sh; do
        [[ -e $script ]] || continue
        rm -f "$data/applications/$(basename "$script" .sh).desktop" "$script"
    done
    rm -f "$dest"/{dock,colors}.json
    rmdir "$dest/apps" 2>/dev/null || true
fi
rmdir "$dest" 2>/dev/null || true

for f in "$config"/caelestia/hypr-user.{lua,conf} "$config"/hypr/hyprland.{lua,conf}; do
    [[ -e $f ]] || continue
    if grep -q '>>> lowdock >>>' "$f"; then
        sed -i '/>>> lowdock >>>/,/<<< lowdock <<</d' "$f"
        echo "Removed the dock from $f"
    elif grep -q 'qs -c dock' "$f"; then
        echo "Remove the lines mentioning the dock from $f yourself; they weren't added by install.sh."
    fi
done
echo "Done."
