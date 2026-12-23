//! lowdock for Windows: the same dock, drawn from scratch as there is no Quickshell there.
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod aside;
mod canvas;
mod dance;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod dock;
#[cfg(windows)]
mod drop;
#[cfg(windows)]
mod icons;
mod links;
mod lyrics;
#[cfg(windows)]
mod media;
mod mirror;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod status;
#[cfg(windows)]
mod taskbar;
mod tasks;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod updates;
#[cfg(windows)]
mod view;
mod wave;
mod search;
mod settings;
mod sites;
mod thumbs;

fn main() {
    #[cfg(windows)]
    if let Err(e) = dock::run() {
        eprintln!("lowdock: {e}");
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    eprintln!("This is the Windows version; on Linux use the dock in the folder above.");
}
