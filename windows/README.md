# lowdock for Windows

The same dock, written from scratch in Rust, as Quickshell doesn't run on Windows. One small program, no installer.

**[Download lowdock.exe](https://github.com/zakisserious/lowdock/releases/download/windows-v0.1.1/lowdock.exe)**, put it somewhere it can stay and run it. It isn't signed, so Windows
may warn about an unknown app; **More info**, then **Run anyway** gets past that.

**An early version.** It is checked on Windows Server 2025 by GitHub, but nobody has lived with it on a PC yet.

![The dock on Windows, with an icon under the pointer](../assets/windows-pointer.png)
![Working out a sum](../assets/windows-search.png)

- Liquid glass that picks up what is behind it as windows change. There is a fully live setting too, but Windows then
  leaves the dock out of screen sharing, recordings and screenshots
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
