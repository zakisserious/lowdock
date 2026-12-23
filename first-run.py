#!/usr/bin/env python3
"""Writes the dock's first settings to argv[1], pinning the default browser, file manager and terminal."""
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

TERMINALS = {
    "ghostty": "com.mitchellh.ghostty",
    "kitty": "kitty",
    "foot": "foot",
    "alacritty": "Alacritty",
    "wezterm": "org.wezfurlong.wezterm",
    "konsole": "org.kde.konsole",
}


def ask(*command):
    try:
        return subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True).stdout.strip()
    except FileNotFoundError:
        return ""


def file_manager():
    """The default one, unless folders open in something else, such as an editor."""
    data = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local/share")
    roots = [data, *(os.environ.get("XDG_DATA_DIRS") or "/usr/local/share:/usr/share").split(":")]
    found = []
    for root in roots:
        for entry in sorted(Path(root, "applications").glob("*.desktop")):
            lines = entry.read_text(errors="replace").splitlines()
            categories = next((line for line in lines if line.startswith("Categories=")), "")
            if "FileManager" in categories and "NoDisplay=true" not in lines:
                found.append(entry.stem)
    default = ask("xdg-mime", "query", "default", "inode/directory").removesuffix(".desktop")
    return default if default in found else next(iter(found), "")


terminal = next(filter(shutil.which, TERMINALS), "foot")
pins = [
    ask("xdg-settings", "get", "default-web-browser").removesuffix(".desktop"),
    file_manager(),
    TERMINALS[terminal],
]
downloads = ask("xdg-user-dir", "DOWNLOAD")
if downloads in ("", str(Path.home())):  # it answers with the home folder when none is configured
    downloads = str(Path.home() / "Downloads")

path = Path(sys.argv[1])
path.parent.mkdir(parents=True, exist_ok=True)
try:
    with path.open("x") as f:  # never over existing settings
        json.dump({
            "pinned": list(dict.fromkeys(filter(None, pins))),
            "openAtLogin": [],
            "ignored": ["org.quickshell"],
            "terminal": terminal,
            "folders": [downloads],
            "trash": True,
            "start": True,
            "autoHide": True,
            "showOnEmpty": True,
            "iconSize": 52,
            "magnify": True,
            "magnification": 1.6,
            "previews": True,
            "colors": {},
            "opacity": None,
            "glass": True,
        }, f, indent=4)
except FileExistsError:
    pass
