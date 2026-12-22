//! The system tray. Programs send their icons to whichever window is called Shell_TrayWnd, so while the
//! taskbar is away this keeps a window of that name in front of Windows' own. Everything it hears is
//! passed on, so the real taskbar is up to date when it comes back.

use crate::{canvas::Picture, desktop};
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::*},
        UI::{Input::KeyboardAndMouse::GetDoubleClickTime, WindowsAndMessaging::*},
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
/// Does something with the real taskbar as the one that programs find. What an app bar asks for is handed to
/// the program whose taskbar that is, so Windows can't read it when it goes by way of the one here.
pub fn past<T>(f: impl FnOnce() -> T) -> T {
    let mut own = Vec::new();
    unsafe {
        while let Ok(h) = FindWindowExW(None, own.last().copied(), w!("Shell_TrayWnd"), None) {
            if h.is_invalid() || own.len() > 32 {
                break;
            }
            own.push(h);
        }
        own.retain(|h| {
            let mut pid = 0;
            GetWindowThreadProcessId(*h, Some(&mut pid));
            pid == std::process::id()
        });
        let to = |after: HWND| own.iter().for_each(|h| drop(SetWindowPos(*h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)));
        to(HWND_BOTTOM);
        let out = f();
        to(HWND_TOPMOST);
        out
    }
}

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

/// What is sent is laid out as on 32 bit Windows, whatever sent it. `there` is whether Windows' own taskbar
/// has the icon.
fn hear(data: &[u8], there: bool) -> bool {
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
                // Also one from before the dock, whose program doesn't send it again when asked, once it changes
                // and says all that is needed
                None if what == 0 || there && owner != 0 && flags & 3 == 3 => {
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

/// What a program shows on its button on the taskbar: how far something is, and a small picture, such as
/// how many messages are unread
#[derive(Clone, Default)]
pub struct Badge {
    /// None, going on (1), so far (2), gone wrong (4) or paused (8), as in Windows
    pub state: u32,
    /// From 0 to 1
    pub part: f32,
    pub picture: Option<Arc<Picture>>,
}

static BADGES: Mutex<Option<HashMap<isize, Badge>>> = Mutex::new(None);
/// Goes up when a badge changes
pub static CHANGES: AtomicU32 = AtomicU32::new(0);

pub fn badges() -> HashMap<isize, Badge> {
    let mut all = BADGES.lock().unwrap();
    let Some(all) = all.as_mut() else { return HashMap::new() };
    all.retain(|h, _| unsafe { IsWindow(Some(HWND(*h as *mut c_void))).as_bool() });
    all.clone()
}

const PART: u32 = WM_USER + 64;
const STATE: u32 = WM_USER + 65;
const PICTURE: u32 = WM_USER + 79;

/// Programs ask ITaskbarList3 for these, and that sends them to whichever window the taskbar names
fn note(message: u32, owner: isize, value: isize, picture: impl FnOnce() -> Option<Picture>) {
    let mut all = BADGES.lock().unwrap();
    let all = all.get_or_insert_default();
    let b = all.entry(owner).or_default();
    match message {
        PART => {
            b.part = (value as usize & 0xffff) as f32 / 65534.0;
            // As in Windows, saying how far it is means it is going
            if b.state < 2 {
                b.state = 2;
            }
        }
        STATE => {
            b.state = value as u32 & 15;
            if b.state == 0 {
                b.part = 0.0;
            }
        }
        _ => b.picture = picture().map(|p| Arc::new(p.trimmed().fitted(32))),
    }
    if b.state == 0 && b.picture.is_none() {
        all.remove(&owner);
    }
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "system" fn on_band(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if matches!(message, PART | STATE | PICTURE) {
            let icon = HICON(l.0 as *mut c_void);
            note(message, w.0 as isize, l.0, || if icon.is_invalid() { None } else { desktop::from_icon(icon) });
        }
        // So that the taskbar is up to date when it comes back. The rest hold addresses meant for this program.
        if matches!(message, PART | STATE | PICTURE) || message == WM_USER + 60 {
            let real = real(w!("Shell_TrayWnd")).first().map(|h| GetPropW(*h, w!("TaskbandHWND"))).filter(|h| !h.is_invalid());
            if let Some(h) = real {
                let _ = PostMessageW(Some(HWND(h.0)), message, w, l);
            } else if message == PICTURE && l.0 != 0 {
                let _ = DestroyIcon(HICON(l.0 as *mut c_void));
            }
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, message, w, l)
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
                let icon = (c.dwData == 1 && !c.lpData.is_null() && c.cbData >= 32).then(|| std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize));
                let mut heard = icon.is_some_and(|i| hear(i, false));
                let mut answer = 0usize;
                if let Some(h) = real(w!("Shell_TrayWnd")).first() {
                    SendMessageTimeoutW(*h, message, w, l, SMTO_ABORTIFHUNG, 1500, Some(&mut answer));
                }
                if !heard && answer == 1 {
                    heard = icon.is_some_and(|i| hear(i, true));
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
            // Such as to minimise every window, from scripts
            WM_COMMAND => {
                if let Some(h) = real(w!("Shell_TrayWnd")).first() {
                    let _ = PostMessageW(Some(*h), message, w, l);
                }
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
            // Where programs send their badges
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_band), lpszClassName: w!("lowdock-band"), ..class });
            if let Ok(band) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("lowdock-band"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None) {
                for m in [PART, STATE, PICTURE] {
                    let _ = ChangeWindowMessageFilterEx(band, m, MSGFLT_ALLOW, None);
                }
                let _ = SetPropW(hwnd, w!("TaskbandHWND"), Some(HANDLE(band.0)));
            }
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
        *BADGES.lock().unwrap() = None;
        CHANGES.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// The icon that was last clicked, and when
static CLICKED: Mutex<Option<(isize, u32, Instant)>> = Mutex::new(None);

/// Whether a click is the second of a double click. A third starts over.
fn second(last: &mut Option<(isize, u32, Instant)>, now: (isize, u32, Instant), within: Duration) -> bool {
    let yes = last.is_some_and(|l| (l.0, l.1) == (now.0, now.1) && now.2.duration_since(l.2) <= within);
    *last = (!yes).then_some(now);
    yes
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
                let within = Duration::from_millis(GetDoubleClickTime() as u64);
                let twice = second(&mut CLICKED.lock().unwrap(), (i.owner, i.id, Instant::now()), within);
                send(if twice { WM_LBUTTONDBLCLK } else { WM_LBUTTONDOWN });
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_a_double_click() {
        let (mut last, start, within) = (None, Instant::now(), Duration::from_millis(500));
        let mut click = |id, ms| second(&mut last, (7, id, start + Duration::from_millis(ms)), within);
        assert!(!click(1, 0));
        assert!(click(1, 400));
        assert!(!click(1, 600)); // the third of three
        assert!(!click(2, 700)); // another icon
        assert!(!click(1, 800));
        assert!(!click(1, 1301)); // too late
        assert!(click(1, 1801));
    }

    #[test]
    fn takes_an_icon_it_missed() {
        let _ = ICONS.set(Arc::default());
        let has = || ICONS.get().unwrap().lock().unwrap().iter().any(|i| i.owner == 77);
        let say = |what: u32, flags: u32| {
            let mut all = vec![0u8; 8 + 956];
            for (at, v) in [(4, what), (12, 77), (16, 3), (20, flags), (24, 0x8001)] {
                all[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            all
        };
        assert!(!hear(&say(1, 7), false) && !has()); // Windows doesn't have it either
        assert!(!hear(&say(1, 6), true) && !has()); // nothing to send a click with
        assert!(hear(&say(1, 7), true) && has());
        assert!(hear(&say(1, 4), false));
        assert!(hear(&say(2, 0), false) && !has());
        assert!(!hear(&say(1, 7)[..20], true));
    }

    #[test]
    fn badges_come_and_go() {
        let of = |h: isize| BADGES.lock().unwrap().as_ref().and_then(|a| a.get(&h).cloned());
        let none = || None;
        // As sent for 25 of 100
        note(PART, 5, 0x4000, none);
        let b = of(5).unwrap();
        assert!(b.state == 2 && (b.part - 0.25).abs() < 0.01);
        note(STATE, 5, 4, none);
        note(PART, 5, 0xbffe, none);
        let b = of(5).unwrap();
        assert!(b.state == 4 && (b.part - 0.75).abs() < 0.01);
        note(PICTURE, 5, 1, || Some(Picture { w: 16, h: 16, px: vec![[255; 4]; 256] }));
        note(STATE, 5, 0, none);
        assert!(of(5).is_some_and(|b| b.state == 0 && b.picture.is_some()));
        note(PICTURE, 5, 0, none);
        assert!(of(5).is_none());
    }
}
