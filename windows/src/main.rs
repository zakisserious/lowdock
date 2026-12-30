//! lowdock for Windows: the same dock, drawn from scratch as there is no Quickshell there.
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod aside;
#[cfg(windows)]
mod calls;
mod canvas;
mod clips;
mod dance;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod dock;
#[cfg(windows)]
mod drop;
mod effects;
#[cfg(windows)]
mod icons;
mod links;
mod lively;
mod live;
mod lyrics;
#[cfg(windows)]
mod marks;
#[cfg(windows)]
mod media;
mod mirror;
#[cfg(any(windows, test))]
mod morph;
mod moves;
#[cfg(windows)]
mod pictures;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod float;
#[cfg(windows)]
mod status;
#[cfg(windows)]
mod taskbar;
mod tasks;
#[cfg(windows)]
mod tools;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod updates;
#[cfg(windows)]
mod view;
mod wave;
mod search;
mod settings;
mod share;
mod shelf;
mod sites;
#[cfg(windows)]
mod sky;
mod stats;
mod weather;
mod thumbs;
#[cfg(all(test, windows))]
mod times;

fn main() {
    #[cfg(windows)]
    if let Err(e) = dock::run() {
        eprintln!("lowdock: {e}");
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    eprintln!("This is the Windows version; on Linux use the dock in the folder above.");
}
