#!/usr/bin/env python3
"""Exports the dock's preferences and imports them again, checking every value.

Settings that belong to this computer or person (apps, folders, terminal, ignored windows and
the weather place) are left out of an export and kept as they are on import.
"""
import json
import math
import os
import re
import shutil
import sys
from pathlib import Path

VERSION = 1
MAX_FILE = 1024 * 1024

# Not exported, and never imported from a file
PERSONAL = {
    "pinned", "groups", "ignored", "openAtLogin", "terminal", "folders",
    "startPinned", "startFolders", "weatherPlace",
}

BOOLS = {
    "trash": True, "drives": True, "musicColors": False, "search": True, "start": False,
    "startRecent": True, "searchFiles": True, "media": True, "visualizer": True,
    "dayNight": False, "dance": False, "danceIcons": True, "lively": True, "live": True, "liveVolume": False,
    "lyrics": False, "lyricsDrop": False, "sounds": True, "typeOver": True, "shelf": False,
    "clipboard": False, "clipboardPaused": False, "weather": False,
    "weatherFahrenheit": False, "stats": False, "clock": False, "attention": True,
    "updates": True, "autoHide": True, "makeRoom": False, "everyScreen": True,
    "ownWindows": True, "showOnEmpty": True, "magnify": True, "previews": True,
    "glass": False, "pet": False, "petPixels": False, "weatherGlass": False,
}
ENUMS = {
    "position": ({"bottom", "left", "right"}, "bottom"),
    "lyricsSide": ({"left", "right", "both", "above"}, "left"),
    "petKind": ({"cat", "dog", "bunny", "penguin", "duck", "slime"}, "cat"),
    "effects": ({"auto", "full", "light"}, "auto"),
    "startIcon": ({"dock", "orb", "dots", "tiles", "petals"}, "dock"),
}
INTS = {"iconSize": (28, 96, 52)}
REALS = {"magnification": (1.0, 3.0, 1.6)}
COLORS = {
    "surface", "raised", "text", "muted", "line", "accent", "accent2", "badge", "onBadge",
}
COLOR_RE = re.compile(r"^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$")

PALETTES = {"colors", "dayColors", "nightColors"}

KEYS = set(BOOLS) | set(ENUMS) | set(INTS) | set(REALS) | PALETTES | {"opacity"}


def fail(message):
    print(message, file=sys.stderr)
    return 1


def config_path():
    base = os.environ.get("XDG_CONFIG_HOME") or str(Path.home() / ".config")
    return Path(base) / "lowdock" / "dock.json"


def check(key, value):
    if key in BOOLS:
        if type(value) is not bool:
            raise ValueError(f"{key} must be true or false")
        return value
    if key in ENUMS:
        allowed, _ = ENUMS[key]
        if not isinstance(value, str) or value not in allowed:
            raise ValueError(f"{key} must be one of {', '.join(sorted(allowed))}")
        return value
    if key in INTS:
        low, high, _ = INTS[key]
        if type(value) is float and value.is_integer():
            value = int(value)  # Windows writes 52.0
        if type(value) is not int or not low <= value <= high:
            raise ValueError(f"{key} must be a whole number from {low} to {high}")
        return value
    if key in REALS:
        low, high, _ = REALS[key]
        if type(value) not in (int, float) or not math.isfinite(value) or not low <= value <= high:
            raise ValueError(f"{key} must be a number from {low} to {high}")
        return float(value)
    if key == "opacity":
        if value is None:
            return None
        if type(value) not in (int, float) or not math.isfinite(value) or not 0 <= value <= 1:
            raise ValueError("opacity must be null or a number from 0 to 1")
        return float(value)
    if key in PALETTES:
        if not isinstance(value, dict) or len(value) > len(COLORS):
            raise ValueError(f"{key} must be an object of colour names and values")
        out = {}
        for name, colour in value.items():
            if name not in COLORS:
                raise ValueError(f"{key} has an unknown name: {name}")
            if not isinstance(colour, str) or not COLOR_RE.match(colour):
                raise ValueError(f"{key}.{name} must be a colour like #rrggbb")
            out[name] = colour
        return out
    raise ValueError(f"unknown setting: {key}")


def default(key):
    if key in BOOLS:
        return BOOLS[key]
    if key in ENUMS:
        return ENUMS[key][1]
    if key in INTS:
        return INTS[key][2]
    if key in REALS:
        return REALS[key][2]
    return {} if key in PALETTES else None


def read_config(path):
    if not path.exists():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError("it is not a JSON object")
    return data


def export_settings(file):
    path = config_path()
    try:
        current = read_config(path)
    except (OSError, ValueError) as e:
        return fail(f"Can't read {path}: {e}")
    settings = {}
    for key in sorted(KEYS):
        value = current.get(key, default(key))
        try:
            settings[key] = check(key, value)
        except ValueError:
            if key == "startIcon" and isinstance(value, str):
                continue  # a picture of their own stays on this computer
            settings[key] = default(key)
    out = {"lowdock": VERSION, "from": "linux", "settings": settings}
    target = Path(file).expanduser()
    try:
        target.write_text(json.dumps(out, indent=4) + "\n", encoding="utf-8")
    except OSError as e:
        return fail(f"Can't write {target}: {e}")
    print(f"Exported {len(settings)} settings to {target}")
    return 0


def import_settings(file):
    source = Path(file).expanduser()
    try:
        if source.stat().st_size > MAX_FILE:
            return fail(f"{source} is too big for a settings file")
        data = json.loads(source.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        return fail(f"Can't read {source}: {e}")
    if not isinstance(data, dict) or set(data) != {"lowdock", "from", "settings"}:
        return fail("Not a lowdock settings file")
    if type(data["lowdock"]) is not int or data["lowdock"] != VERSION:
        return fail(f"Unsupported lowdock settings version: {data['lowdock']!r}")
    if not isinstance(data["from"], str) or not re.match(r"^[a-z]{3,16}$", data["from"]):
        return fail("The file doesn't say which system it is from")
    if not isinstance(data["settings"], dict):
        return fail("The settings in the file are not an object")

    checked = {}
    for key, value in data["settings"].items():
        if key not in KEYS:
            continue  # personal, or something only the other system or a newer version has
        try:
            checked[key] = check(key, value)
        except ValueError as e:
            return fail(f"{key}: {e}")

    path = config_path()
    try:
        current = read_config(path)
    except (OSError, ValueError) as e:
        return fail(f"Can't read {path}; nothing was changed: {e}")

    backup = None
    if path.exists():
        backup = path.with_name(path.name + ".bak")
        n = 1
        while backup.exists():
            backup = path.with_name(f"{path.name}.bak.{n}")
            n += 1
        try:
            shutil.copy2(path, backup)
        except OSError as e:
            return fail(f"Can't keep a backup of {path}; nothing was changed: {e}")

    current.update(checked)
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(current, indent=4) + "\n", encoding="utf-8")
    except OSError as e:
        return fail(f"Can't write {path}: {e}")
    print(f"Imported {len(checked)} settings into {path}")
    if backup:
        print(f"Kept a backup at {backup}")
    return 0


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("export", "import"):
        print("Usage: transfer.py export|import FILE", file=sys.stderr)
        return 2
    return export_settings(sys.argv[2]) if sys.argv[1] == "export" else import_settings(sys.argv[2])


if __name__ == "__main__":
    sys.exit(main())
