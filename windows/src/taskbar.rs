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
    /// The copy that gives everything back if this one can't, and whether it was told of room for the dock
    guard: Option<HANDLE>,
    room: bool,
    /// Windows' taskbar, and the program it is of
    shell: (HWND, u32),
    /// How many more times to try to have a new one hide itself, as it is busy when it has just started
    tries: u32,
}

impl Taskbar {
    pub fn new() -> Self {
        Self { before: None, icons: None, watch: None, guard: None, room: false, shell: shell(), tries: 0 }
    }

    /// Says whether anything changed. Called often, as Windows brings the taskbar back by itself at times.
    /// `room` is whether windows are kept off the dock, as Windows moves the icons when that ends.
    pub fn keep(&mut self, away: bool, room: bool) -> bool {
        match (away, self.before) {
            (true, None) => {
                self.finish();
                self.shell = shell();
                if self.shell.0.is_invalid() {
                    return false; // not there yet, so how it was can't be known
                }
                alone(|| {
                    let icons = icons::now();
                    // Left from last time if the computer lost power, and then it is what counts
                    let (before, arranged) = saved().map_or_else(|| (state(None), icons.arranged), |s| (s.0, s.1));
                    let _ = std::fs::create_dir_all(crate::desktop::config_dir());
                    let _ = std::fs::write(file(), format!("{before} {arranged} {}", std::process::id()));
                    self.before = Some(before);
                    self.watch_over(before, room);
                    // Hiding itself, it gives its room to windows
                    state(Some(ABS_AUTOHIDE));
                    hide(true);
                    self.icons = Some(icons::hold(icons, 0, || true, |_| {}));
                });
                self.listen();
                true
            }
            (true, Some(before)) => {
                if room != self.room {
                    self.watch_over(before, room);
                }
                hide(true);
                false
            }
            (false, Some(before)) => {
                self.deafen();
                self.finish();
                self.icons = Some(restore(before, icons::now(), || true));
                self.before = None;
                true
            }
            _ => {
                if self.icons.as_ref().is_some_and(|i| i.is_finished()) {
                    self.finish();
                }
                false
            }
        }
    }

    /// Waits until the icons on the desktop are back in place
    pub fn finish(&mut self) {
        if let Some(i) = self.icons.take() {
            let _ = i.join();
        }
        // With all given back there is nothing left to watch over. If it couldn't be, that copy tries again.
        if self.before.is_none()
            && saved().is_none()
            && let Some(g) = self.guard.take()
        {
            end(g);
        }
    }

    /// True once after Windows' taskbar has been replaced by another, as when Explorer has restarted
    pub fn explorer_restarted(&mut self) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(self.shell.0, Some(&mut pid)) };
        if pid != 0 && pid == self.shell.1 {
            if self.tries > 0 {
                self.tries = if self.before.is_none() || state(Some(ABS_AUTOHIDE)) & ABS_AUTOHIDE != 0 { 0 } else { self.tries - 1 };
            }
            return false;
        }
        let new = shell();
        if new.0.is_invalid() {
            return false;
        }
        self.shell = new;
        if self.before.is_some() {
            hide(true);
            self.deafen();
            self.listen();
            self.tries = 5;
        }
        true
    }

    /// Hears when Windows shows its taskbar
    fn listen(&mut self) {
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_shown), self.shell.1, 0, WINEVENT_OUTOFCONTEXT) };
        self.watch = (!hook.is_invalid()).then_some(hook);
    }

    fn deafen(&mut self) {
        if let Some(w) = self.watch.take() {
            let _ = unsafe { UnhookWinEvent(w) };
        }
    }

    /// Has a copy of this program watch, in place of the one before, which only ends once there is another
    fn watch_over(&mut self, before: u32, room: bool) {
        self.room = room;
        if let Some(new) = watch(before, room)
            && let Some(old) = self.guard.replace(new)
        {
            end(old);
        }
    }
}

fn end(copy: HANDLE) {
    unsafe {
        let _ = TerminateProcess(copy, 0);
        WaitForSingleObject(copy, 2000);
        let _ = CloseHandle(copy);
    }
}

/// Windows' taskbar and the program it is of, if there is one
fn shell() -> (HWND, u32) {
    let h = tray::real(w!("Shell_TrayWnd")).first().copied().unwrap_or_default();
    let mut pid = 0;
    if !h.is_invalid() {
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    }
    (h, pid)
}

/// Taking the taskbar away and giving it back are never done by two copies at the same time
fn alone<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let one = CreateMutexW(None, false, w!("lowdock-taskbar")).ok();
        if let Some(m) = one {
            WaitForSingleObject(m, 5000);
        }
        let out = f();
        if let Some(m) = one {
            let _ = ReleaseMutex(m);
            let _ = CloseHandle(m);
        }
        out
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

/// How the taskbar and the icons on the desktop were, kept until they are given back, and for which copy of
/// the dock
fn file() -> std::path::PathBuf {
    crate::desktop::config_dir().join("before")
}

fn saved() -> Option<(u32, u32, u32)> {
    parse(&std::fs::read_to_string(file()).ok()?)
}

/// Up to 0.4 it didn't say for which copy
fn parse(s: &str) -> Option<(u32, u32, u32)> {
    let mut all = s.split_whitespace().map(|n| n.parse().ok());
    Some((all.next()??, all.next()??, all.next().flatten().unwrap_or(0)))
}

/// `mine` is whether it is still for this copy to give back
fn restore(before: u32, icons: icons::Icons, mine: impl Fn() -> bool + Copy + Send + 'static) -> std::thread::JoinHandle<()> {
    let arranged = saved().map_or(0, |s| s.1) | icons.arranged;
    alone(|| {
        if mine() {
            hide(false);
            state(Some(before));
        }
    });
    icons::hold(icons, arranged, mine, move |arrange| {
        alone(|| {
            if mine() && arrange() {
                let _ = std::fs::remove_file(file());
            }
        });
    })
}

/// Set for that copy when room is made for the dock
const ROOM: &str = "LOWDOCK_ROOM";

/// Another copy of this program that waits for this one to end, however that happens. One in between starts it
/// and is gone again, as ending a program along with all it has started would otherwise end both.
fn watch(before: u32, room: bool) -> Option<HANDLE> {
    let exe = std::env::current_exe().ok()?;
    let args = [&std::process::id().to_string(), &before.to_string()];
    let between = std::process::Command::new(exe).arg("--start-watch").args(args).env(ROOM, if room { "1" } else { "0" }).status().ok()?;
    let pid = between.code().filter(|c| *c != 0)? as u32;
    unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid).ok() }
}

/// What the one in between does. It ends with the number of the one it started, or 0.
pub fn start_watcher(pid: &str, before: &str) -> i32 {
    let copy = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(["--watch", pid, before]).spawn());
    copy.map_or(0, |c| c.id() as i32)
}

/// What that copy does
pub fn watcher(pid: u32, before: u32) {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        // Windows takes back the room made for the dock soon after it is gone, and moves the icons. So where
        // they were has to be known from before, unless the room is still as it was. Asking that takes Windows
        // some work, so it isn't done without such room.
        let roomy = std::env::var(ROOM).is_ok_and(|v| v == "1");
        let mut wait = if roomy { 3000 } else { INFINITE };
        let room = || crate::desktop::screens().iter().map(|s| s.1).collect::<Vec<_>>();
        let mut icons = roomy.then(|| (icons::now(), room())).filter(|i| !i.0.at.is_empty());
        let mut last = None;
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            while WaitForSingleObject(p, wait) == WAIT_TIMEOUT {
                let new = (icons::now(), room());
                // Only what stays so for a moment, as Windows may have just moved them and the dock not have
                // put them back yet. And not from while it ended.
                let known = icons.as_ref() == Some(&new);
                wait = 3000;
                if !known && last.as_ref() != Some(&new) {
                    (last, wait) = (Some(new), 400);
                } else if !known && WaitForSingleObject(p, 0) == WAIT_TIMEOUT && !new.0.at.is_empty() {
                    icons = Some(new);
                }
            }
            let now = icons::now();
            if !now.at.is_empty() && icons.as_ref().is_some_and(|i| i.1 == room()) {
                icons = Some((now, Vec::new()));
            }
            let _ = CloseHandle(p);
        }
        // Unless the dock was only restarted, and has taken this over. One that has just started gets a while
        // for that, as it may also be set to leave the taskbar alone.
        let mine = move || saved().is_none_or(|s| s.2 == pid);
        for n in 1.. {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let again = FindWindowW(PCWSTR(wide("lowdock").as_ptr()), None).is_ok_and(|h| !h.is_invalid());
            if !mine() || again && saved().is_none() {
                return;
            }
            if !again || n == 8 {
                break;
            }
        }
        let _ = restore(before, icons.map_or_else(icons::now, |i| i.0), mine).join();
    }
}

/// On keys that the dock presses itself, to tell them from others
pub const OWN: usize = 0x10d0c;

/// Presses the Windows key, with another
pub fn windows_key(with: Option<VIRTUAL_KEY>) {
    let key = |k: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, dwExtraInfo: OWN, ..Default::default() } },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_how_it_was() {
        assert_eq!(parse("2 5 1234"), Some((2, 5, 1234)));
        assert_eq!(parse("1 0\r\n"), Some((1, 0, 0))); // as written up to 0.4
        assert_eq!(parse(""), None);
        assert_eq!(parse("1"), None);
        assert_eq!(parse("a 0 1"), None);
    }

    #[test]
    fn waits_for_its_turn() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static IN: AtomicU32 = AtomicU32::new(0);
        let all: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    alone(|| {
                        assert_eq!(IN.fetch_add(1, Ordering::SeqCst), 0);
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        IN.fetch_sub(1, Ordering::SeqCst);
                    })
                })
            })
            .collect();
        all.into_iter().for_each(|t| t.join().unwrap());
    }
}
