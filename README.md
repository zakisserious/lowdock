# lowdock

A macOS-style dock for Hyprland that takes its colours from your theme.
It stays out while the desktop is empty, and once a window opens it hides until you rest the pointer on the edge
of the screen. It goes at the bottom, left or right.

![The dock appearing, magnifying icons, previewing windows and changing colour](assets/demo.gif)

- **Follows your theme.** Works with [Caelestia](https://github.com/caelestia-dots/shell), matugen, pywal or your
  own colours, and recolours as they change.
- **Liquid glass.** An optional look that bends what's behind the dock like a lens, live, so video and scrolling
  show through. Solid and see-through too.
- **A settings popup.** Sliders, switches and colours that change the dock as you move them. No files to edit.
- **Window previews.** Rest on a running app to see its windows live, then click one to go to it or close it.
- **Out of the way.** Reserves no screen space and only takes keyboard focus when you ask it to.
- **Keyboard control.** Super+Alt+D opens it on the app you're in. Arrows, Enter, a letter to jump to an app.
- **Bottom, left or right.** Icons, names, menus and previews stay upright on the side.
- **Magnification, labels, running dots, unread badges and a launch bounce.**
- **Right-click menu.** Open windows, the app's own actions, Keep in Dock, Open at Login, Hide and Quit.
- **Folders and Trash.** Click a folder to see its newest files. Drop files on a folder, the Trash or an app.
- **Add anything.** Installed apps, websites, folders, scripts or commands.
- **Multiple screens.** The dock opens on whichever screen you reach for.

It is its own small [Quickshell](https://quickshell.org) config, so it runs beside any bar or shell.

## Install

**Arch**, as a normal package:

```sh
mkdir lowdock && cd lowdock
curl -O https://raw.githubusercontent.com/zakisserious/lowdock/main/arch/PKGBUILD
makepkg -si
lowdock enable
```

[`PKGBUILD`](arch/PKGBUILD) is a short file you can read first. It installs what the dock needs along with it.

**Anywhere else**, with Hyprland, Quickshell 0.3 or newer, Python 3, fuzzel and xdg-utils installed:

```sh
git clone https://github.com/zakisserious/lowdock ~/.config/quickshell/lowdock
~/.config/quickshell/lowdock/lowdock enable
```

`enable` starts the dock and adds a few lines to your Hyprland config so it starts at login, after making a
backup. The first time, your default browser, file manager and terminal are pinned.

| Command | What it does |
|---|---|
| `lowdock enable` | Start the dock now and at every login |
| `lowdock disable` | Stop it, and don't start it at login |
| `lowdock settings` | Open the settings popup |
| `lowdock restart`, `start`, `stop` | Control the running dock |

**To update**, run the `curl` and `makepkg` lines again, or `git pull` in the folder you cloned.

**To remove it**, run `lowdock disable`, then `sudo pacman -R lowdock` or delete the folder you cloned. Your settings stay
in `~/.config/lowdock`; delete that too if you don't want them.

## Use

| Input | Action |
|---|---|
| Rest the pointer on the dock's edge of the screen | Show the dock |
| Rest on a running app | Preview its windows |
| Left click | Open the app or switch to it; click again to cycle its windows |
| Middle click | Open a new window |
| Drag an icon | Reorder; drag a running app in among the pinned ones to keep it there |
| Right click, or press and hold | Menu |
| Drag an icon off the dock | Remove it |
| Drag a divider towards or away from the edge | Resize the icons |
| Right click a divider | Hiding, magnification, previews, colours and **Dock Settings** |
| Drop files on an icon | Open them with that app, move them to that folder, or trash them |

![The right-click menu](assets/menu.png)

![A folder's contents](assets/folder.png)

**Add an App…** lists your installed apps. You can also type something that isn't there: `youtube.com`,
a script or any command, which then appears in your normal launcher too. A folder such as `~/Documents` goes
next to the Trash.

### From the keyboard

Press **Super+Alt+D** (added by `lowdock enable`; change it there), or run `lowdock keys`. The dock opens on the
app you're in.

| Key | Action |
|---|---|
| Left and Right (Up and Down on the side), Tab | Move along the dock |
| A letter | Jump to the next app whose name starts with it |
| Enter, Space | Open or switch to it; Shift+Enter opens a new window |
| Up (away from the edge on the side), Menu | Its menu; then Up, Down and Enter |
| Escape, or the shortcut again | Close |

The pointer still works alongside, and clicking anywhere else closes the dock.

**Hide** parks an app's windows on a hidden workspace, as Hyprland has no minimise. Click the icon to bring them
back.

## Settings

![The settings popup and the liquid glass look](assets/settings.png)

Right-click a divider and choose **Dock Settings**, or run `lowdock settings`. Changes apply straight away.

They are kept in `~/.config/lowdock/dock.json`, which you can also edit yourself:

| Key | Meaning |
|---|---|
| `pinned` | Apps in order, by desktop file name without `.desktop` |
| `openAtLogin` | Apps to start at login |
| `ignored` | Window classes to leave out |
| `terminal` | Terminal for command-line apps, run as `<terminal> -e <command>` |
| `folders` | Folders shown next to the Trash |
| `trash` | Show the Trash |
| `position` | `"bottom"`, `"left"` or `"right"` |
| `autoHide` | `false` keeps the dock on screen and makes room for it |
| `showOnEmpty` | Stay on screen while no windows are open there, if `autoHide` is on |
| `iconSize` | Icon size in pixels |
| `magnify`, `magnification` | Whether icons grow under the pointer, and by how much |
| `previews` | Show an app's windows when you rest on it |
| `colors` | Your own colours; see below |
| `opacity` | From 0 to 1. `null` matches Caelestia, or is solid without it. With glass, how strongly it is tinted |
| `glass` | The liquid glass look |

## Colours

Pick them in the settings popup, or leave the dock following your theme.

Each colour comes from the first of these that has it:

1. `colors` in `dock.json`
2. `colors.json` beside it, which matugen or any other tool can write
3. Caelestia's current scheme
4. pywal (`~/.cache/wal/colors.json`)
5. A built-in dark theme

With Caelestia or pywal there is nothing to set up. For **matugen**, add this to `~/.config/matugen/config.toml`:

```toml
[templates.lowdock]
input_path = '/etc/xdg/quickshell/lowdock/matugen.json'
output_path = '~/.config/lowdock/colors.json'
```

If you cloned the dock, `input_path` is `~/.config/quickshell/lowdock/matugen.json`.

To choose your own, set any of these in `dock.json`:

```json
"colors": {
    "surface": "#1e1e2e",
    "raised": "#313244",
    "text": "#cdd6f4",
    "muted": "#7f849c",
    "line": "#45475a",
    "accent": "#89b4fa",
    "badge": "#f38ba8",
    "onBadge": "#1e1e2e"
}
```

`surface` is the dock, `raised` its menus and labels, `accent` the mark under the active app, `muted` the one
under other running apps, and `line` the borders and dividers.

## Good to know

- Tested on Hyprland 0.57 (Lua config) with Quickshell 0.3.2. Multiple screens were tested with virtual ones.
- With an older `hyprland.conf` setup, `lowdock enable` adds autostart but not background blur, because the layer
  rule syntax differs between versions. To get blur, add rules for the `quickshell-dock` namespace.
- It needs Hyprland: other compositors aren't supported yet.
- Liquid glass shows windows behind it live, about 20 times a second, and the rest of the screen (wallpaper, bars)
  as it was when the dock opened.
- It uses about 60 MB of memory, and no CPU while hidden or resting. Moving along the dock takes around 15% of one
  core, and live glass over a changing window about 2% more.
- Unread badges need an app that sends the Unity launcher signal. Many Linux apps don't.
- The edge also reveals the dock over fullscreen windows.
- On an empty workspace, launchers open over the dock. Clicking in the part that covers it, such as the search bar
  of Caelestia's, closes the launcher. Typing works as usual.

## Licence

[MIT](LICENSE). Not affiliated with Apple, Hyprland or Caelestia.
