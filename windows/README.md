# lowdock for Windows

The same dock as on Linux, written from scratch in Rust, as Quickshell doesn't run on Windows. One small program,
nothing to install.

**[Download lowdock.exe](https://github.com/zakisserious/lowdock/releases/download/windows-v0.8.3/lowdock.exe)**, put it somewhere it can stay and run it. It isn't signed, so Windows
may warn about an unknown app; **More info**, then **Run anyway** gets past that. The first time, it asks
whether to start when you sign in; **Start with Windows** in the settings changes that later. If you move the program or
replace it, open it once from its new place and Windows will start it from there.

![Finding Windows settings from the Start menu](../assets/windows-start.gif)
![Finding an app by typing over the dock](../assets/windows-search.png)

**An early version.** It is checked on Windows Server 2025 by GitHub with every change, but few people have lived with
it on a PC yet. Please [report](https://github.com/zakisserious/lowdock/issues) what's wrong.

## The taskbar

While lowdock runs, the Windows taskbar steps aside. It comes back when lowdock closes, even if it crashes. A small bar
in the corner has your tray icons, the network, Bluetooth, sound, battery, time and date:

| On it | Action |
|---|---|
| The arrow | Your tray icons, to click and right-click as usual |
| Network or battery | Quick Settings. The icon shows a cable, Wi-Fi or no connection, and has a dot with a VPN |
| Bluetooth | Its settings, and the names of what is connected with the pointer on it. Only there when Bluetooth is on |
| Sound | Scroll to change the volume, middle click to mute |
| The time | Notifications and the calendar |

### The Start menu

The Start button and the Windows key open lowdock's own Start menu, on the screen the pointer is on. Its first page has
your pinned apps in a grid (drag one onto another to make a folder, and right-click a folder to rename it), then what you
use most, the files opened last with a small picture for photos, and what is playing. Empty parts are left out. On the
left are Home, all apps, groups such as Games, Internet and Coding, then Documents, Downloads and Pictures. At the bottom
are the dock's settings and one power button: Lock, Sleep, Sign out, Restart and Shut Down, with Restart and Shut Down
asking again. Rest on a name that is cut short to see all of it, and click a letter at the side of all apps to go there.
Type to search apps, files and the web: the best match is shown large with what can be done with it, other matches below
in groups, and one wrong letter is forgiven. Tab goes from group to group, or between the actions of the best match, and
Shift+Tab goes back. Ctrl+V pastes into the search. Right-click an app to run it as administrator, pin it to Start or the
dock, or show its folder; that menu's **More…** has the rest. Recent files can be switched off with **Show recent files on the Start menu** (`startRecent` in
`dock.json`); the pinned grid is `startPinned` and its folders `startFolders`. The Windows key opens it over
a fullscreen window too, and Windows' own with **Open it with the Windows key** or the menu itself switched off in the settings
(`startKey` and `startMenu` in `dock.json`). Right-click the button for the desktop, Task View, Task Manager, Settings
and Run. Its own look is chosen in
the settings or with `startIcon`: `dock`, `orb`, `dots`, `tiles`, `petals`, or the path of a picture.

### On the icons

Hold Ctrl and scroll on an app that plays sound to change the volume of only that app. Right-click it or what's
playing, or rest on its preview, for a slider for its volume; click the speaker to mute it.

A dot stands for each window, up to three, and a longer mark for the app you are in. Clicking that app goes to its next
window, or puts it away if it has only one. Unread counts and download progress show on the icons of apps that put them on the taskbar, and an app's own menu entries, such as a new private
window, are in its menu, with the files it had open last. Those are left out where Windows is set not to remember them.

To keep the taskbar, switch off **Replace the Windows taskbar while it runs** in the settings.

### App folders

Drag a pinned app onto another one to make a folder with both. Drag an app onto a folder to add it there, or
drag it away to take it off the dock. Click a folder to see its apps and open one. Right-click an app in the folder
to take it out or remove it from the dock, or right-click the folder to take all of them out. In `dock.json` the
folders are in `groups`, as `{"name": "Games", "apps": ["C:\\..."]}`, beside the flat `pinned` list it leaves as it was.

### More than one screen

Every screen has the dock and the clock, with the apps you keep in the dock and those with a window on that screen. Only
the one by the pointer is live; the others are still pictures of it, so more screens cost next to nothing. **Show it on
every screen** and **Only show apps on the screen they are on** in the settings turn this off (`everyScreen` and
`ownWindows` in `dock.json`). After sleep, or when you plug in, unplug or rescale a screen, it comes back at once.

Your desktop icons stay where they are. For that, Windows' **Auto arrange icons** and **Align icons to grid** are off while
lowdock replaces the taskbar, and go back to how you had them when it closes.

If the dock hides, or doesn't, when it shouldn't, `%APPDATA%\lowdock\log.txt` says why. It has the names of programs but not
the titles of windows, and it stays on your computer unless you [send it](https://github.com/zakisserious/lowdock/issues).

## What it does

![A live window preview, pausing the song from it and going on to the next](../assets/windows-previews.gif)

Everything in [the main README](../README.md#use): previews, folders, music, sound marks, search, menus, colours, any
edge, and dropping files. The shortcut is **Ctrl+Alt+D**. Right-click a divider for Task Manager and the settings,
kept in `%APPDATA%\lowdock\dock.json` under the same names as on Linux.

![The settings](../assets/windows-settings.png)

### Newer versions

Once a day, lowdock asks GitHub which version is the newest, and says so in the Start menu and in the menu of a divider.
Click **Update to lowdock** there and it gets the new version, checks that it is the file that was published, takes its
place and starts again with your settings. It does so only when you click, and sends nothing but its own name.
**Check for updates** in the settings, under More, asks right away.
**Say when there is a newer version** in the settings (`updates` in `dock.json`) turns that off.

### The floating player

Point at the song on the dock and drag the player that comes up away from it, or drag the cover itself, and it becomes a
small window of its own that stays on top where you leave it, lit like the dock and with the colours of the cover. The cover
comes out of the dock as a drop, on a neck that thins and snaps, and then opens into the player. Near the dock it closes into
a drop again, which the dock swallows. **Pop Out Player** in the song's
menu does the same. Drop it back on the dock or click its cross to put it away. Where it was is kept in
`%APPDATA%\lowdock\dock.json` under `floater` (`open`, `x` and `y`), so it comes back there after a restart. With
**Show lyrics** on, the line that is sung shows below the controls, lit word by word.

### Lyrics

**Show lyrics** in the settings (`lyrics` in `dock.json`, off to begin with) puts the words of the song above the player
that opens on what's playing, line by line as they are sung. When you open that player, lowdock asks
[lrclib.net](https://lrclib.net) for the title and artist of the song, once for each song, and sends nothing else. Without a
title, an artist and a length of 30 seconds to 20 minutes it doesn't ask. The words of the last twelve songs are kept in memory
and never written to the disk.

**Keep lyrics on the dock** (`lyricsDrop`) shows them there without the player open, each word lit as it is sung. The dock gets
longer for them on its left end, its right end or both, or they are on a drop above it (`lyricsSide`: `left`, `right`, `both`
or `above`). Click them for the player. When each word is sung is a guess from how long the line is.

### A pet

![The six pets, dancing](../assets/pets.webp)

**A little pet** in the settings (`pet`, off to begin with) walks along the dock's upper edge from end to end, sits, naps,
runs to the pointer when that is on the dock, and dances while music plays. Click it, it likes that. There are six (`petKind`):
`cat`, `dog`, `bunny`, `penguin`, `duck` and `slime`, smooth or **Made of pixels** (`petPixels`). It holds still while a menu
is open.

### File shelf

**Show the file shelf** in the settings (`shelf` in `dock.json`, off to begin with) puts a shelf on the dock. Drop files on
its icon to keep them at hand: only where they are is kept, up to 100, and the oldest makes room for a new one. Nothing
moves or deletes them. Click one to open it, or the small cross to take it off. The list is in
`%APPDATA%\lowdock\shelf.json`. Drag a file out of the shelf to another app to copy or link it; it is never moved
or deleted.

### Clipboard

**Keep a clipboard history** in the settings (`clipboard` in `dock.json`, off to begin with) keeps the last 50 texts you
copied (up to 512 KB in all), in memory only, and forgets them when the dock stops or you sign out. It leaves out what password managers mark
as private (`ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`, or the Windows history flags set to
zero). Images are left out. **Pause the clipboard** (`clipboardPaused`) keeps nothing for now.

### Weather

**Show the weather** in the settings (`weather` in `dock.json`, off to begin with) puts the weather for a town on the
dock. Type a town in the settings and press Enter: only then is Open-Meteo sent the name you typed. Choose one of what
it finds and `weatherPlace` holds its name and coordinates, which are what is sent, rounded to about a kilometre, every
30 minutes at most while the dock is on screen. It is tried again after 5 minutes if it couldn't be reached. Like any
website it sees your IP address. The dock never works out where you are. **In Fahrenheit** (`weatherFahrenheit`) is set
when you choose a town in the United States.

**Weather on the dock** in the settings (`weatherGlass` in `dock.json`, off to begin with) draws rain, snow or sunlight
on the dock's glass from the weather it already fetched, with nothing more sent. Sunlight stands still; rain and snow
move at ten frames a second, only while the dock is on screen and not in Light effects.

### System stats

**Show system stats** in the settings (`stats` in `dock.json`, off to begin with) puts the processor and memory on the
dock. Click it for a minute of the processor, how much memory is in use, how much the network sends and receives, and
the processor's temperature when Windows tells it without administrator rights (otherwise that line is left out).
Nothing is read while the dock is hidden.

### Colours

Every set of colours has a second accent (`accent2` in `colors` and `colors.json`), for the light at both ends of the dock's
edge while it dances. If you don't give one, it is a little further round the colour wheel than `accent`. While music plays that
light has the colours of its cover; **Take colors from the music** gives those to all of the dock.

**Day and night** (`dayNight`) keeps one set of colours for when Windows is light and one for when it is dark (`dayColors` and
`nightColors`). What you choose is for the one it is now.

### Sharing your settings

**Export** and **Import** in the settings, or `lowdock export FILE` and `lowdock import FILE`, save how your dock looks and works
as a file, which also works between Windows and Linux. Your apps, folders, files and town are not in it. Importing keeps a copy
of what you had in `dock.json.bak`.

### Websites and Windows' settings

Type an address in the search and pin it, and it shows the website's own icon. lowdock gets that from the website itself,
once, and keeps it in `%APPDATA%\lowdock\sites`. Typing also finds the pages of Windows' settings, such as "bluetooth" or
"restore point", by their English names.

### What differs from Linux

- The glass picks up what is behind it as windows change, and within a second or two of a film or a page moving behind it.
  There is a fully live setting too, but Windows then leaves the dock out of screen sharing, recordings and screenshots.
- `colors.json` beside `dock.json` works as on Linux, but there is no Caelestia or pywal to take colours from.

### Slow computers

**Effects** in the settings (`effects` in `dock.json`) is on Automatic. That leaves out the bent glass and the glow, and
moves at 30 updates a second instead of 60, on a computer with few cores or little memory, on battery saver, in a remote
session, when animations are switched off in Windows, and when drawing turns out to take long. **Full** and **Light**
choose for yourself. While something fills the screen, such as a game, the dock only looks twice a second where the
pointer is.

### What it uses

Version 0.6.1 on a PC with two screens: about 17 MB of memory, a little more while the Start menu is open, and 2 more for the
small helper that brings the taskbar back after a crash. At rest it takes 0.2 to 0.3% of one core.

Version 0.7.1 on GitHub's Windows computers, with one screen: about 13 MB of memory, up to 20 with the Start menu open.

| | Of one core |
|---|---|
| At rest | 0.2 to 0.6% |
| Dancing to the music, with the icons | 8 to 10% |
| The same with light effects | 5 to 8% |
| A pet that walks (measured under Wine) | about 2% |
| Rain or snow on the dock (under Wine) | about 1% |
| Lyrics on the dock (under Wine) | about 9% |

Large, scaled and extra screens take more, as there is more to draw.

The settings mark these, and say what the dock uses right now under **More**.

## Commands

Run these with `lowdock.exe` from a shortcut or a script, while the dock runs:

| Command | What it does |
|---|---|
| `lowdock app 1` | Opens or switches to the first app in the dock, and so on |
| `lowdock keys` | The dock from the keyboard, like Ctrl+Alt+D |
| `lowdock menu` | The Start menu |
| `lowdock settings` | The settings |
| `lowdock restart`, `lowdock stop` | Starts it again, or closes it |

## Build

With [Rust](https://rustup.rs) installed, in this folder:

```
cargo build --release
```

The program is then `target\release\lowdock.exe`.
