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
import threading
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urljoin, urlsplit
from urllib.request import Request, urlopen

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


class Icons(HTMLParser):
    """The icons a page names, each with how good it is."""

    def __init__(self):
        super().__init__()
        self.found = []

    def handle_starttag(self, tag, attrs):
        a = {k: v or "" for k, v in attrs}
        rel = a.get("rel", "").lower().split()
        touch = any(r.startswith("apple-touch-icon") for r in rel)
        if tag != "link" or not a.get("href") or a["href"].startswith("data:") or not (touch or "icon" in rel):
            return
        sizes = [int(n) for n in re.findall(r"(\d{1,4})x\d", a.get("sizes", "").lower())]
        vector = "svg" in a.get("type", "") or urlsplit(a["href"]).path.endswith(".svg")
        size = 200 if vector else max(sizes, default=180 if touch else 32)
        self.found.append((size if size <= 256 else 190, a["href"]))


def get(url):
    """What is at a web address, and where that was in the end."""
    if urlsplit(url).scheme not in ("http", "https"):
        raise ValueError(url)
    with urlopen(Request(url, headers={"User-Agent": "Mozilla/5.0 (compatible; lowdock)"}), timeout=6) as r:
        return r.read(2 << 20), r.url


def kind_of(data):
    """The ending for a picture, or None if it isn't one."""
    for start, ending in ((b"\x89PNG\r\n", "png"), (b"\0\0\1\0", "ico"), (b"\xff\xd8\xff", "jpg"), (b"GIF8", "gif")):
        if data.startswith(start):
            return ending
    if data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return "webp"
    return "svg" if b"<svg" in data[:1000] and b"<html" not in data[:1000].lower() else None


def site_icon(url):
    """(picture, its ending) from the website itself, or None."""
    def bare(u):
        return (urlsplit(u).hostname or "").removeprefix("www.")

    tries = []
    at = url
    try:
        page, at = get(url)
        icons = Icons()
        icons.feed(page.decode("utf-8", "replace"))
        tries = [urljoin(at, href) for _, href in sorted(icons.found, key=lambda i: -i[0])[:4]]
    except Exception:  # whatever a site does, there is still a plain icon
        pass
    own = urljoin(url, "/favicon.ico")
    # Sent elsewhere, such as to sign in, the icons there are of something else
    tries.insert(len(tries) if bare(at) == bare(url) else 0, own)
    for address in tries:
        try:
            data, _ = get(address)
            if kind_of(data):
                return data, kind_of(data)
        except Exception:
            continue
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
    # Fetched while the name is typed
    icon = []
    url = None if Path(text).expanduser().exists() else as_url(text)
    fetching = threading.Thread(target=lambda: icon.append(site_icon(url)), daemon=True)
    if url:
        fetching.start()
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
    if url:
        fetching.join(10)
    if icon and icon[0]:
        picture = APPS / f"{app_id}.{icon[0][1]}"
        picture.write_bytes(icon[0][0])
        shown = str(picture)
    else:
        shown = find_icon(name, *guesses) or fallback
    lines = [
        "[Desktop Entry]",
        "Type=Application",
        "Name=" + name.replace("\\", "\\\\"),
        f'Exec=sh "{script}"',
        f"Icon={shown}",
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
