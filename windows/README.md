# lowdock for Windows

The same dock as on Linux, written from scratch in Rust, as Quickshell doesn't run on Windows. One small program,
nothing to install.

**[Download lowdock.exe](https://github.com/zakisserious/lowdock/releases/download/windows-v0.4.0/lowdock.exe)**, put it somewhere it can stay and run it. It isn't signed, so Windows
may warn about an unknown app; **More info**, then **Run anyway** gets past that.

![The dock and the clock, in place of the taskbar](../assets/windows-pointer.png)
![Finding an app by typing over the dock](../assets/windows-search.png)

**An early version.** It is checked on Windows Server 2025 by GitHub with every change, but few people have lived with
it on a PC yet. Please [report](https://github.com/zakisserious/lowdock/issues) what's wrong.

## The taskbar

While lowdock runs, the Windows taskbar steps aside. It comes back when lowdock closes, even if it crashes. A small bar
in the corner has your tray icons, the network, sound, battery, time and date:

| On it | Action |
|---|---|
| The arrow | Your tray icons, to click and right-click as usual |
| Network or battery | Quick Settings |
| Sound | Scroll to change the volume, middle click to mute |
| The time | Notifications and the calendar |

The Windows key still opens Start, and right-clicking a divider has Start, Quick Settings and Notifications too. To keep
the taskbar, switch off **Replace the Windows taskbar while it runs** in the settings.

Your desktop icons stay where they are. For that, Windows' **Auto arrange icons** and **Align icons to grid** are off while
lowdock replaces the taskbar, and go back to how you had them when it closes.

If the dock hides, or doesn't, when it shouldn't, `%APPDATA%\lowdock\log.txt` says why. It has the names of programs but not
the titles of windows, and it stays on your computer unless you [send it](https://github.com/zakisserious/lowdock/issues).

## What it does

![A window preview](../assets/windows-preview.png)

Everything in [the main README](../README.md#use): previews, folders, music, sound marks, search, menus, colours, any
edge, more than one screen, and dropping files. The shortcut is **Ctrl+Alt+D**. Right-click a divider for its settings,
kept in `%APPDATA%\lowdock\dock.json` under the same names as on Linux.

![The settings](../assets/windows-settings.png)

What differs:

- Unread counts and download progress aren't there, as Windows shows those only to its own taskbar, and nor are an app's
  own extra menu entries.
- The glass picks up what is behind it as windows change. There is a fully live setting too, but Windows then leaves the
  dock out of screen sharing, recordings and screenshots.

## Build

```
cargo build --release
```
