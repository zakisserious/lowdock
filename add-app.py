#!/usr/bin/env python3
"""Picker behind the dock's "Add an app" menu item.

argv[1] is a JSON list of installed apps ({id, name, icon}). Prints the app id to pin, "@/path" for
a folder, or nothing if cancelled. Anything else typed (a command, script, file or web address)
becomes a normal launcher entry in ~/.local/share/applications/dock-*.desktop, which runs
a small script in ~/.config/lowdock/apps. Edit either one to change the command, name or icon.
"""
import json
import os
import re
import shlex
import subprocess
import sys
from pathlib import Path
from urllib.parse import urlsplit

DATA = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
APPS = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "lowdock/apps"


def icon_dirs():
    """App icon folders of the current icon theme, then the hicolor fallback."""
    try:
        r = subprocess.run(["gsettings", "get", "org.gnome.desktop.interface", "icon-theme"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        theme = r.stdout.decode().strip().strip("'")
    except FileNotFoundError:
        theme = ""
    roots = [DATA, *map(Path, (os.environ.get("XDG_DATA_DIRS") or "/usr/local/share:/usr/share").split(":"))]
    for name in filter(None, (theme, "hicolor")):
        for root in roots:
            # Themes use either <size>/apps or apps/<size>
            yield from (root / "icons" / name).glob("*/apps")
            yield from (root / "icons" / name).glob("apps/*")


def fuzzel(*args, lines=b""):
    r = subprocess.run(["fuzzel", "--dmenu", *args], input=lines, stdout=subprocess.PIPE)
    return r.stdout.decode().strip() if r.returncode == 0 else ""


def as_url(text):
    if re.match(r"[a-z][a-z0-9+.-]*://", text, re.I):
        return text
    # "youtube.com/feed" is a site, unless it is really a file or command
    if re.fullmatch(r"([a-z0-9-]+\.)+[a-z]{2,}(/\S*)?", text, re.I) and not Path(text).expanduser().exists():
        return "https://" + text
    return None


def find_icon(*names):
    dirs = list(icon_dirs())
    for n in names:
        n = re.sub(r"\s+", "-", n.strip().lower())
        if n and "/" not in n and any((d / f"{n}{ext}").exists() for d in dirs for ext in (".svg", ".png")):
            return n
    return None


def describe(text):
    """Return (shell command, suggested name, icon guesses, fallback icon, window class)."""
    path = Path(text).expanduser()
    url = as_url(text)
    if url:
        host = (urlsplit(url).hostname or "").removeprefix("www.")
        site = host.split(".")[-2] if host.count(".") else host
        return f"xdg-open {shlex.quote(url)}", site.capitalize(), [site], "web-browser", ""
    if path.exists():
        quoted = shlex.quote(str(path.absolute()))
        if os.access(path, os.X_OK):
            return quoted, path.stem, [path.stem], "application-x-executable", path.stem
        return f"xdg-open {quoted}", path.stem, [], "text-x-generic", ""
    prog = os.path.basename(text.split()[0])
    return text, prog.capitalize(), [prog], "application-x-executable", prog


def create(text):
    folder = Path(text).expanduser()
    if folder.is_dir():
        return f"@{folder.absolute()}"
    command, suggestion, guesses, fallback, wm_class = describe(text)
    name = fuzzel("--prompt", "Name: ", "--lines", "1", lines=suggestion.encode())
    if not name:
        return ""
    name = " ".join(name.split())

    folder = DATA / "applications"
    folder.mkdir(parents=True, exist_ok=True)
    slug = "dock-" + (re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-") or "app")
    app_id, n = slug, 2
    while (folder / f"{app_id}.desktop").exists():
        app_id, n = f"{slug}-{n}", n + 1

    # A script file sidesteps Exec= quoting, which launchers disagree on (notably for "%")
    script = APPS / f"{app_id}.sh"
    APPS.mkdir(parents=True, exist_ok=True)
    script.write_text(command + "\n")
    lines = [
        "[Desktop Entry]",
        "Type=Application",
        "Name=" + name.replace("\\", "\\\\"),
        f'Exec=sh "{script}"',
        f"Icon={find_icon(name, *guesses) or fallback}",
        "Comment=Added from the dock",
    ]
    if wm_class:
        lines.append(f"StartupWMClass={wm_class}")
    (folder / f"{app_id}.desktop").write_text("\n".join(lines) + "\n")
    return app_id


def main():
    labels = {}
    for app in sorted(json.loads(sys.argv[1]), key=lambda a: a["name"].lower()):
        label = app["name"] if app["name"] not in labels else f'{app["name"]} ({app["id"]})'
        labels[label] = app
    rows = b"".join(f"{label}\0icon\x1f{a['icon']}\n".encode() for label, a in labels.items())
    choice = fuzzel("--prompt", "Add to dock: ",
                    "--placeholder", "app, website, folder or command", lines=rows)
    if choice:
        print(labels[choice]["id"] if choice in labels else create(choice))


main()
