#!/usr/bin/env python3
"""Finds the icons of Windows games that Proton runs, which have no desktop file to name one.

Usage: game-icon.py steam_app_<number> ...   Prints a line for each: the same, a tab, and the path if there is one.

The icon comes from the game's own program, as on Windows. Failing that, Steam keeps a small one of each game.
"""
import hashlib
import mmap
import os
import re
import struct
import sys
from pathlib import Path

HOME = Path.home()
CACHE = Path(os.environ.get("XDG_CACHE_HOME") or HOME / ".cache") / "lowdock/games"
STEAM = [Path(os.environ.get("XDG_DATA_HOME") or HOME / ".local/share") / "Steam", HOME / ".steam/steam", HOME / ".var/app/com.valvesoftware.Steam/.local/share/Steam"]
ICON, GROUP = 3, 14  # kinds of resources


def programs(number):
    """The .exe files that run as this game, the first started first"""
    found = []
    for proc in sorted((p for p in Path("/proc").iterdir() if p.name.isdigit()), key=lambda p: int(p.name)):
        try:
            environ = (proc / "environ").read_bytes().split(b"\0")
            if not any(name + number.encode() in environ for name in (b"SteamAppId=", b"STEAM_COMPAT_APP_ID=", b"SteamGameId=")):
                continue
            args = (proc / "cmdline").read_bytes().split(b"\0")
        except OSError:
            continue
        for arg in args:
            path = os.fsdecode(arg)
            if path.startswith("/") and path.lower().endswith(".exe") and path not in found and os.path.isfile(path):
                found.append(path)
    return found


def largest_icon(path):
    """The best icon in a Windows program, as (bytes, "png" or "ico"), or None"""
    with open(path, "rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as d:
        u16 = lambda at: struct.unpack_from("<H", d, at)[0]
        u32 = lambda at: struct.unpack_from("<I", d, at)[0]
        pe = u32(0x3C)
        if d[:2] != b"MZ" or d[pe:pe + 4] != b"PE\0\0":
            return None
        optional = pe + 24
        tables = optional + (112 if u16(optional) == 0x20B else 96)
        resources = u32(tables + 2 * 8)
        first = optional + u16(pe + 20)
        sections = [struct.unpack_from("<4I", d, first + 40 * i + 8) for i in range(u16(pe + 6))]

        def offset(address):
            for size, start, raw_size, raw in sections:
                if start <= address < start + max(size, raw_size):
                    return raw + address - start
            raise ValueError("outside of the file")

        if not resources:
            return None
        root = offset(resources)

        def entries(at):
            count = u16(at + 12) + u16(at + 14)
            return [struct.unpack_from("<2I", d, at + 16 + 8 * i) for i in range(min(count, 4096))]

        def below(at, wanted=None):
            """The data of the first (or the wanted) entry, in its first language"""
            for name, to in entries(at):
                if wanted is None or name == wanted:
                    while to & 0x80000000:
                        to = entries(root + (to & 0x7FFFFFFF))[0][1]
                    address, size = struct.unpack_from("<2I", d, root + to)
                    start = offset(address)
                    return d[start:start + size]
            return None

        kinds = {name: root + (to & 0x7FFFFFFF) for name, to in entries(root)}
        if ICON not in kinds or GROUP not in kinds:
            return None
        group = below(kinds[GROUP])
        icons = [struct.unpack_from("<4B2HIH", group, 6 + 14 * i) for i in range(struct.unpack_from("<H", group, 4)[0])]
        # A width of 0 stands for 256
        best = max(icons, key=lambda i: (i[0] or 256, i[5]))
        data = below(kinds[ICON], best[7])
        if not data:
            return None
        if data.startswith(b"\x89PNG"):
            return data, "png"
        return struct.pack("<3H", 0, 1, 1) + struct.pack("<4B2H2I", *best[:6], len(data), 22) + data, "ico"


def own_icon(path):
    stat = os.stat(path)
    name = hashlib.sha256(f"{path}\0{stat.st_mtime_ns}\0{stat.st_size}".encode("utf-8", "surrogateescape")).hexdigest()[:32]
    for kept in CACHE.glob(name + ".*"):
        if kept.suffix in (".png", ".ico"):
            return kept
    icon = largest_icon(path)
    if not icon:
        return None
    CACHE.mkdir(parents=True, exist_ok=True)
    new = CACHE / f"{name}.{os.getpid()}.new"
    new.write_bytes(icon[0])
    return new.replace(CACHE / f"{name}.{icon[1]}")


def steams_icon(number):
    for steam in STEAM:
        folder = steam / "appcache/librarycache" / number
        if folder.is_dir():
            for file in sorted(folder.iterdir()):
                if re.fullmatch(r"[0-9a-f]{40}\.jpg", file.name):
                    return file
    return None


def find(number):
    for path in programs(number):
        try:
            icon = own_icon(path)
        except (OSError, ValueError, IndexError, struct.error) as e:
            print(f"{path}: {e}", file=sys.stderr)
            continue
        if icon:
            return icon
    return steams_icon(number)


for app in sys.argv[1:]:
    match = re.fullmatch(r"steam_app_(\w+)", app)
    print(app, (match and find(match[1])) or "", sep="\t")
