# lowdock for Windows

The same dock, written from scratch in Rust, as Quickshell doesn't run on Windows. One small program, no installer.

**An early version.** It has been run in Wine and not yet lived with on a real Windows PC.

- Liquid glass, live: Windows 10 (2004) and later can leave the dock out of its own picture of the screen
- Starts with the apps on your taskbar; drag to reorder, drag off to remove
- Stays out until a window is in the way, always, or only when you reach for the edge
- Ctrl+Alt+D and type: apps, open windows, sums, the web
- Recycle Bin, running marks, scrolling through an app's windows

Right-click a divider for its settings. They are kept in `%APPDATA%\lowdock\dock.json`.

Not there yet: window previews, music and sound, the left and right edges, and more than one screen.

## Build

```
cargo build --release
```

or take `lowdock.exe` from the latest [Windows run](https://github.com/zakisserious/lowdock/actions/workflows/windows.yml).
