//! lowdock for Windows: the same dock, drawn from scratch as there is no Quickshell there.
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod canvas;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod dock;
mod search;

fn main() {
    #[cfg(windows)]
    if let Err(e) = dock::run() {
        eprintln!("lowdock: {e}");
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    eprintln!("This is the Windows version; on Linux use the dock in the folder above.");
}
