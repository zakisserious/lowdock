//! The system tray. Programs send their icons to whichever window is called Shell_TrayWnd, so while the
//! taskbar is away this keeps a window of that name in front of Windows' own. Everything it hears is
//! passed on, so the real taskbar is up to date when it comes back.

use crate::{canvas::Picture, desktop};
use std::{
    ffi::c_void,
    sync::{Arc, Mutex, OnceLock},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::*},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

#[derive(Clone, Default)]
pub struct Icon {
    owner: isize,
    id: u32,
    guid: Option<[u8; 16]>,
    message: u32,
    version: u32,
    hidden: bool,
    pub tip: String,
    pub picture: Option<Arc<Picture>>,
}

static ICONS: OnceLock<Arc<Mutex<Vec<Icon>>>> = OnceLock::new();

pub fn icons() -> Vec<Icon> {
    let Some(all) = ICONS.get() else { return Vec::new() };
    let mut all = all.lock().unwrap();
    // A program that crashed doesn't take its icon back
    all.retain(|i| unsafe { IsWindow(Some(HWND(i.owner as *mut c_void))).as_bool() });
    all.iter().filter(|i| !i.hidden && i.picture.is_some()).cloned().collect()
}

/// Windows' own, not ours of the same name
pub fn real(class: PCWSTR) -> Vec<HWND> {
    let mut all = Vec::new();
    let mut last = None;
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, class, None) {
            if h.is_invalid() || all.len() > 32 {
                break;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid != std::process::id() {
                all.push(h);
            }
            last = Some(h);
        }
    }
    all
}

/// What is sent is laid out as on 32 bit Windows, whatever sent it
fn hear(data: &[u8]) -> bool {
    let n = |at: usize| data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let what = n(4);
    let d = 8; // where the icon's own data starts
    let (owner, id, flags) = (n(d + 4) as i32 as isize, n(d + 8), n(d + 12));
    let guid: Option<[u8; 16]> = (flags & 32 != 0).then(|| data.get(d + 936..d + 952).and_then(|b| b.try_into().ok())).flatten();
    let Some(all) = ICONS.get() else { return false };
    let mut all = all.lock().unwrap();
    let at = all.iter().position(|i| if guid.is_some() { i.guid == guid } else { i.owner == owner && i.id == id });
    match what {
        0 | 1 => {
            let at = match at {
                Some(a) => a,
                None if what == 0 => {
                    all.push(Icon { owner, id, guid, ..Icon::default() });
                    all.len() - 1
                }
                None => return false,
            };
            let i = &mut all[at];
            if owner != 0 {
                i.owner = owner;
            }
            if flags & 1 != 0 {
                i.message = n(d + 16);
            }
            if flags & 2 != 0 {
                let icon = HICON(n(d + 20) as i32 as isize as *mut c_void);
                i.picture = desktop::from_icon(icon).map(|p| Arc::new(p.fitted(48)));
            }
            if flags & 4 != 0 {
                let tip: Vec<u16> = data.get(d + 24..d + 280).unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                i.tip = String::from_utf16_lossy(&tip);
            }
            if flags & 8 != 0 && n(d + 284) & 1 != 0 {
                i.hidden = n(d + 280) & 1 != 0;
            }
            true
        }
        2 => at.map(|a| all.remove(a)).is_some(),
        4 => at.map(|a| all[a].version = n(d + 800)).is_some(),
        _ => false,
    }
}

/// Has every program send its icon, as when the taskbar has restarted
fn ask() {
    unsafe {
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
    }
}

unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_COPYDATA => {
                let c = &*(l.0 as *const COPYDATASTRUCT);
                let mut heard = false;
                if c.dwData == 1 && !c.lpData.is_null() && c.cbData >= 32 {
                    heard = hear(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize));
                }
                let mut answer = 0usize;
                if let Some(h) = real(w!("Shell_TrayWnd")).first() {
                    SendMessageTimeoutW(*h, message, w, l, SMTO_ABORTIFHUNG, 1500, Some(&mut answer));
                }
                LRESULT(if heard { 1 } else { answer as isize })
            }
            WM_TIMER => {
                // Some were busy, or found the real taskbar in front; ask once more
                if w.0 == 2 {
                    let _ = KillTimer(Some(hwnd), 2);
                    ask();
                }
                // Only the first window of this name is found
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                LRESULT(0)
            }
            // Meant for the taskbar
            _ if message >= WM_USER => real(w!("Shell_TrayWnd")).first().map_or(LRESULT(0), |h| {
                let mut answer = 0usize;
                SendMessageTimeoutW(*h, message, w, l, SMTO_ABORTIFHUNG, 1500, Some(&mut answer));
                LRESULT(answer as isize)
            }),
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, w, l),
        }
    }
}

pub struct Tray(isize);

impl Tray {
    /// On a thread of its own, so that no program waits for the dock
    pub fn start() -> Self {
        let _ = ICONS.set(Arc::default());
        let (send, made) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let Ok(instance) = GetModuleHandleW(None) else { return };
            let class = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
            RegisterClassW(&class);
            let Ok(hwnd) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None) else { return };
            // Programs with fewer rights than the dock may send their icons too
            let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            SetTimer(Some(hwnd), 1, 1000, None);
            SetTimer(Some(hwnd), 2, 2500, None);
            let _ = send.send(hwnd.0 as isize);
            ask();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        Self(made.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or(0))
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.0 as *mut c_void)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(i) = ICONS.get() {
            i.lock().unwrap().clear();
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// Passes a click on to the program, as the taskbar would
pub fn click(i: &Icon, button: Button, at: POINT) {
    let owner = HWND(i.owner as *mut c_void);
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(owner, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid); // for its menu
        let send = |m: u32| {
            let (w, l) = if i.version >= 4 {
                (((at.y as u16 as usize) << 16) | at.x as u16 as usize, ((i.id as u16 as isize) << 16) | m as isize)
            } else {
                (i.id as usize, m as isize)
            };
            let _ = PostMessageW(Some(owner), i.message, WPARAM(w), LPARAM(l));
        };
        const SELECT: u32 = 0x400;
        match button {
            Button::Left => {
                send(WM_LBUTTONDOWN);
                send(WM_LBUTTONUP);
                if i.version >= 3 {
                    send(SELECT);
                }
            }
            Button::Middle => {
                send(WM_MBUTTONDOWN);
                send(WM_MBUTTONUP);
            }
            Button::Right => {
                send(WM_RBUTTONDOWN);
                send(WM_RBUTTONUP);
                if i.version >= 3 {
                    send(WM_CONTEXTMENU);
                }
            }
        }
    }
}

