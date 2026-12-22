//! Keeps the icons on the desktop where they are. Without the taskbar the desktop is a little taller, and
//! Windows would lay them out again to fill it, and once more when the taskbar comes back.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread::{JoinHandle, sleep, spawn},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, Variant::VARIANT},
        UI::{Shell::Common::ITEMIDLIST, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// "Auto arrange icons" and "Align icons to grid". The grid is stretched to the height of the desktop, so
/// with either of them icons can't stay where they were.
const AUTO: u32 = (FWF_AUTOARRANGE.0 | FWF_SNAPTOGRID.0) as u32;

/// Where each icon is, by the name Windows knows it by
#[derive(Default, PartialEq)]
pub struct Icons {
    pub arranged: u32,
    pub at: Vec<(Vec<u8>, POINT)>,
}

fn desktop() -> Result<IFolderView2> {
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut h = 0;
        let found = all.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = found.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()?.cast()
    }
}

fn look(v: &IFolderView2) -> Result<Icons> {
    unsafe {
        let mut at = Vec::new();
        for i in 0..v.ItemCount(SVGIO_ALLVIEW)? {
            let id = v.Item(i)?;
            let p = v.GetItemPosition(id);
            let name = std::slice::from_raw_parts(id as *const u8, ILGetSize(Some(id)) as usize).to_vec();
            CoTaskMemFree(Some(id as *const c_void));
            at.push((name, p?));
        }
        Ok(Icons { arranged: v.GetCurrentFolderFlags()? & AUTO, at })
    }
}

fn put(v: &IFolderView2, icons: &[(Vec<u8>, POINT)]) -> Result<()> {
    if icons.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = icons.iter().map(|i| i.0.as_ptr() as *const ITEMIDLIST).collect();
    let at: Vec<_> = icons.iter().map(|i| i.1).collect();
    unsafe { v.SelectAndPositionItems(ids.len() as u32, ids.as_ptr(), Some(at.as_ptr()), SVSI_POSITIONITEM.0 as u32) }
}

/// Whether what can be seen of an icon's place is clear of the taskbar. The place of one near the right or
/// the bottom of a screen reaches past it, and that is no reason to let go of the icon.
fn clear(p: POINT, size: POINT, screen: RECT, work: RECT) -> bool {
    p.x.max(screen.left) >= work.left && p.y.max(screen.top) >= work.top && (p.x + size.x).min(screen.right) <= work.right && (p.y + size.y).min(screen.bottom) <= work.bottom
}

fn fits(p: POINT, size: POINT) -> bool {
    unsafe {
        let p = POINT { x: p.x + GetSystemMetrics(SM_XVIRTUALSCREEN), y: p.y + GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m);
        clear(p, size, m.rcMonitor, m.rcWork)
    }
}

pub fn now() -> Icons {
    desktop().and_then(|v| look(&v)).unwrap_or_default()
}

/// How many are holding the icons, and whether they are to go on for longer
static HOLDING: AtomicUsize = AtomicUsize::new(0);
static AGAIN: AtomicBool = AtomicBool::new(false);

struct Holding;

impl Drop for Holding {
    fn drop(&mut self) {
        HOLDING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Does something that changes the size of the desktop, and keeps the icons where they are through it
pub fn around(change: impl FnOnce()) {
    if HOLDING.load(Ordering::SeqCst) > 0 {
        // Windows may be moving them right now, so where they were is already known better
        AGAIN.store(true, Ordering::SeqCst);
        return change();
    }
    let icons = now();
    change();
    // Those that Windows arranges are left to it
    if icons.arranged == 0 {
        hold(icons, 0, || true, |_| {});
    }
}

/// Returns once no icons are being held any more, or after `most`
pub fn wait_held(most: Duration) {
    let since = Instant::now();
    while HOLDING.load(Ordering::SeqCst) > 0 && since.elapsed() < most {
        sleep(Duration::from_millis(20));
    }
}

/// Puts icons back as Windows moves them, which it does a moment after the desktop has changed size.
/// Windows' own arranging is off meanwhile. `after` runs last, unless `mine` says that something else has
/// taken over, and gets what turns the arranging on again as `arranged` says.
pub fn hold(icons: Icons, arranged: u32, mine: impl Fn() -> bool + Send + 'static, after: impl FnOnce(&dyn Fn() -> bool) + Send + 'static) -> JoinHandle<()> {
    HOLDING.fetch_add(1, Ordering::SeqCst);
    let holding = Holding;
    spawn(move || unsafe {
        let _holding = holding;
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(v) = desktop() else { return };
        if icons.arranged != 0 {
            let _ = v.SetCurrentFolderFlags(AUTO, 0);
        }
        let mut left = 10;
        while left > 0 {
            left = if AGAIN.swap(false, Ordering::SeqCst) { 10 } else { left - 1 };
            sleep(Duration::from_millis(150));
            if !mine() {
                return;
            }
            let Ok(now) = look(&v) else { break };
            let mut size = POINT::default();
            let _ = v.GetSpacing(&mut size);
            // One that is now under the taskbar stays where Windows moved it
            let moved: Vec<_> = icons.at.iter().filter(|i| fits(i.1, size) && now.at.iter().any(|n| n.0 == i.0 && n.1 != i.1)).cloned().collect();
            let _ = put(&v, &moved);
        }
        after(&|| arranged == 0 || v.SetCurrentFolderFlags(AUTO, arranged).is_ok());
    })
}

/// For check.ps1: says where the icons are, after setting how they are arranged if asked to
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lets_go_only_of_icons_under_the_taskbar() {
        let (size, screen) = (POINT { x: 76, y: 84 }, RECT { left: 1920, top: 0, right: 3840, bottom: 1080 });
        let work = RECT { bottom: 1032, ..screen };
        let at = |x, y, work| clear(POINT { x, y }, size, screen, work);
        assert!(at(2000, 500, work));
        assert!(at(3786, 500, work)); // against the right edge, with its place reaching past it
        assert!(at(3786, 1020, screen)); // and in the corner, with the taskbar away
        assert!(!at(2000, 1000, work)); // under the taskbar
        assert!(!at(3786, 1000, work));
        assert!(!at(1930, 500, RECT { left: 1970, ..screen })); // a taskbar on the left
        assert!(!at(3786, 500, RECT { right: 3790, ..screen })); // and on the right
    }

    #[test]
    #[ignore]
    fn say_icons() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let v = desktop().unwrap();
        if let Ok(a) = std::env::var("ICONS_ARRANGED") {
            unsafe { v.SetCurrentFolderFlags(AUTO, a.parse().unwrap()) }.unwrap();
            sleep(Duration::from_millis(800));
        }
        let mut icons = look(&v).unwrap();
        if std::env::var("ICONS_LOOSE").is_ok() {
            let last = icons.at.last_mut().unwrap();
            last.1 = POINT { x: 600, y: 300 };
            // And one against the right edge of the screens
            let n = icons.at.len();
            icons.at[n - 2].1 = POINT { x: unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) } - 54, y: 400 };
            put(&v, &icons.at[n - 2..]).unwrap();
            sleep(Duration::from_millis(500));
            icons = look(&v).unwrap();
        }
        icons.at.sort_by(|a, b| a.0.cmp(&b.0));
        println!("icons: arranged={} {}", icons.arranged, icons.at.iter().map(|i| format!("{},{}", i.1.x, i.1.y)).collect::<Vec<_>>().join(" "));
    }
}
