//! Puts the Windows taskbar away while the dock runs, and always gives it back.

use crate::{desktop::wide, icons, tray};
use windows::{
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

fn bars() -> Vec<HWND> {
    // And one for each other screen
    [tray::real(w!("Shell_TrayWnd")), tray::real(w!("Shell_SecondaryTrayWnd"))].concat()
}

fn state(set: Option<u32>) -> u32 {
    unsafe {
        let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
        if let Some(s) = set {
            bar.hWnd = tray::real(w!("Shell_TrayWnd")).first().copied().unwrap_or_default();
            bar.lParam = LPARAM(s as isize);
            SHAppBarMessage(ABM_SETSTATE, &mut bar);
        }
        SHAppBarMessage(ABM_GETSTATE, &mut bar) as u32
    }
}

pub struct Taskbar {
    /// How it was, while it is away
    before: Option<u32>,
    icons: Option<std::thread::JoinHandle<()>>,
    watch: Option<HWINEVENTHOOK>,
}

impl Taskbar {
    pub fn new() -> Self {
        Self { before: None, icons: None, watch: None }
    }

    /// Says whether anything changed. Called often, as Windows brings the taskbar back by itself at times.
    pub fn keep(&mut self, away: bool) -> bool {
        match (away, self.before) {
            (true, None) => {
                self.finish();
                let icons = icons::now();
                // Left from last time if the computer lost power, and then it is what counts
                let (before, _) = saved().unwrap_or_else(|| {
                    let now = (state(None), icons.arranged);
                    let _ = std::fs::create_dir_all(crate::desktop::config_dir());
                    let _ = std::fs::write(file(), format!("{} {}", now.0, now.1));
                    now
                });
                self.before = Some(before);
                watch(before);
                // Hiding itself, it gives its room to windows
                state(Some(ABS_AUTOHIDE));
                hide(true);
                self.icons = Some(icons::hold(icons, 0, || {}));
                let shell = tray::real(w!("Shell_TrayWnd")).first().map_or(0, |h| {
                    let mut pid = 0;
                    unsafe { GetWindowThreadProcessId(*h, Some(&mut pid)) };
                    pid
                });
                let hook = unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_shown), shell, 0, WINEVENT_OUTOFCONTEXT) };
                self.watch = (!hook.is_invalid()).then_some(hook);
                true
            }
            (true, Some(_)) => {
                hide(true);
                false
            }
            (false, Some(before)) => {
                if let Some(w) = self.watch.take() {
                    let _ = unsafe { UnhookWinEvent(w) };
                }
                self.finish();
                self.icons = Some(restore(before));
                self.before = None;
                true
            }
            _ => false,
        }
    }

    /// Waits until the icons on the desktop are back in place
    pub fn finish(&mut self) {
        if let Some(i) = self.icons.take() {
            let _ = i.join();
        }
    }
}

/// Windows brings the taskbar back by itself: for Start, for notifications, for a program that flashes.
/// So besides being hidden it is made see-through and lets clicks by, and then nothing shows in the
/// moment before it is hidden again.
fn hide(yes: bool) {
    const GHOST: isize = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
    for h in bars() {
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if yes {
                if style & GHOST != GHOST {
                    SetWindowLongPtrW(h, GWL_EXSTYLE, style | GHOST);
                    let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
                }
            } else {
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongPtrW(h, GWL_EXSTYLE, style & !GHOST);
            }
            if IsWindowVisible(h).as_bool() == yes {
                let _ = ShowWindow(h, if yes { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
        }
    }
}

/// The moment any window shows, in Windows' own shell
unsafe extern "system" fn on_shown(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != 0 {
        return;
    }
    let mut name = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..n]);
    if name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd" {
        hide(true);
    }
}

/// How the taskbar and the icons on the desktop were, kept until they are given back
fn file() -> std::path::PathBuf {
    crate::desktop::config_dir().join("before")
}

fn saved() -> Option<(u32, u32)> {
    let s = std::fs::read_to_string(file()).ok()?;
    let (a, b) = s.trim().split_once(' ')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn restore(before: u32) -> std::thread::JoinHandle<()> {
    let icons = icons::now();
    let arranged = saved().map_or(0, |s| s.1) | icons.arranged;
    hide(false);
    state(Some(before));
    icons::hold(icons, arranged, || {
        let _ = std::fs::remove_file(file());
    })
}

/// Another copy of this program that waits for this one to end, however that happens
fn watch(before: u32) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(["--watch", &std::process::id().to_string(), &before.to_string()]).spawn();
    }
}

/// What that copy does
pub fn watcher(pid: u32, before: u32) {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, INFINITE);
            let _ = CloseHandle(p);
        }
        // Unless the dock was only restarted
        std::thread::sleep(std::time::Duration::from_millis(400));
        let again = FindWindowW(PCWSTR(wide("lowdock").as_ptr()), None).is_ok_and(|h| !h.is_invalid());
        if !again {
            let _ = restore(before).join();
        }
    }
}

/// Presses the Windows key, with another
pub fn windows_key(with: Option<VIRTUAL_KEY>) {
    let key = |k: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } },
    };
    let mut keys = vec![key(VK_LWIN, false)];
    if let Some(k) = with {
        keys.extend([key(k, false), key(k, true)]);
    }
    keys.push(key(VK_LWIN, true));
    unsafe {
        SendInput(&keys, size_of::<INPUT>() as i32);
    }
}
