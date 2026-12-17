# lowdock

A macOS-style dock for Hyprland that follows your [Caelestia](https://github.com/caelestia-dots/shell) theme.
It stays hidden until you rest the pointer on the bottom edge of the screen.

![The dock with an icon magnified](assets/dock.png)

- **Follows your theme.** Uses Caelestia's live colours and transparency, and recolours as they change.
- **Out of the way.** Reserves no screen space and never takes keyboard focus.
- **Magnification, labels, running dots, unread badges and a launch bounce.**
- **Right-click menu.** Open windows, the app's own actions, Keep in Dock, Open at Login, Hide and Quit.
- **Folders and Trash.** Click a folder to see its newest files. Drop files on a folder, the Trash or an app.
- **Add anything.** Installed apps, websites, folders, scripts or commands.

It is its own small [Quickshell](https://quickshell.org) config, so Caelestia updates don't affect it.

## Install

You need Hyprland, Quickshell, Python 3, fuzzel and xdg-utils. A Caelestia setup normally has all of them.

```sh
git clone https://github.com/zakisserious/lowdock
cd lowdock
./install.sh
```

The installer copies the dock to `~/.config/quickshell/dock`, pins your default browser, file manager and
terminal, and adds a few lines to your Hyprland config so it starts at login (a backup is made first).

To update, run `git pull && ./install.sh`. Your settings are kept.

To remove it, run `./uninstall.sh`. Add `--purge` to also delete your settings and the apps you added.

## Use

| Input | Action |
|---|---|
| Rest the pointer on the bottom edge | Show the dock |
| Left click | Open the app or switch to it; click again to cycle its windows |
| Middle click | Open a new window |
| Drag an icon | Reorder; drag a running app in among the pinned ones to keep it there |
| Right click, or press and hold | Menu |
| Drag an icon off the dock | Remove it |
| Drag a divider up or down | Resize the icons |
| Right click a divider | Hiding, magnification and settings |
| Drop files on an icon | Open them with that app, move them to that folder, or trash them |

![The right-click menu](assets/menu.png)

![A folder's contents](assets/folder.png)

**Add an App…** lists your installed apps. You can also type something that isn't there: `youtube.com`,
a script or any command, which then appears in your normal launcher too. A folder such as `~/Documents` goes
next to the Trash.

**Hide** parks an app's windows on a hidden workspace, as Hyprland has no minimise. Click the icon to bring them
back.

## Settings

Edit `~/.config/quickshell/dock/dock.json`. Changes apply when you save.

| Key | Meaning |
|---|---|
| `pinned` | Apps in order, by desktop file name without `.desktop` |
| `openAtLogin` | Apps to start at login |
| `ignored` | Window classes to leave out |
| `terminal` | Terminal for command-line apps, run as `<terminal> -e <command>` |
| `folders` | Folders shown next to the Trash |
| `trash` | Show the Trash |
| `autoHide` | `false` keeps the dock on screen and makes room for it |
| `iconSize` | Icon size in pixels |
| `magnify`, `magnification` | Whether icons grow under the pointer, and by how much |

## Good to know

- Tested on Hyprland 0.57 (Lua config) with Quickshell 0.3.2, on a single monitor.
- With an older `hyprland.conf` setup, the installer adds autostart but not background blur, because the layer
  rule syntax differs between versions. To get blur, add rules for the `quickshell-dock` namespace.
- Without Caelestia the dock still runs, in a default colour scheme.
- Unread badges need an app that sends the Unity launcher signal. Many Linux apps don't.
- The bottom edge also reveals the dock over fullscreen windows.

## Licence

[MIT](LICENSE). Not affiliated with Apple or the Caelestia project.
