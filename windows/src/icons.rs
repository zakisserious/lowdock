//! Keeps the icons on the desktop where they are. Without the taskbar the desktop is a little taller, and
//! Windows would lay them out again to fill it, and once more when the taskbar comes back.

use std::{
    ffi::c_void,
    thread::{JoinHandle, sleep, spawn},
    time::Duration,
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
#[derive(Default)]
pub struct Icons {
    pub arranged: u32,
    at: Vec<(Vec<u8>, POINT)>,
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

/// Whether an icon is clear of the taskbar
fn fits(p: POINT, size: POINT) -> bool {
    unsafe {
        let p = POINT { x: p.x + GetSystemMetrics(SM_XVIRTUALSCREEN), y: p.y + GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m);
        let w = m.rcWork;
        p.x >= w.left && p.y >= w.top && p.x + size.x <= w.right && p.y + size.y <= w.bottom
    }
}

pub fn now() -> Icons {
    desktop().and_then(|v| look(&v)).unwrap_or_default()
}

/// Puts icons back as Windows moves them, which it does a moment after the desktop has changed size.
/// `arranged` is how to leave Windows' own arranging, which is off meanwhile, and `after` runs last.
pub fn hold(icons: Icons, arranged: u32, after: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
    spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(v) = desktop() else { return };
        if icons.arranged != 0 {
            let _ = v.SetCurrentFolderFlags(AUTO, 0);
        }
        for _ in 0..10 {
            sleep(Duration::from_millis(150));
            let Ok(now) = look(&v) else { break };
            let mut size = POINT::default();
            let _ = v.GetSpacing(&mut size);
            // One that is now under the taskbar stays where Windows moved it
            let moved: Vec<_> = icons.at.iter().filter(|i| fits(i.1, size) && now.at.iter().any(|n| n.0 == i.0 && n.1 != i.1)).cloned().collect();
            let _ = put(&v, &moved);
        }
        if arranged == 0 || v.SetCurrentFolderFlags(AUTO, arranged).is_ok() {
            after();
        }
    })
}

/// For check.ps1: says where the icons are, after setting how they are arranged if asked to
#[cfg(test)]
mod tests {
    use super::*;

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
            put(&v, &icons.at[icons.at.len() - 1..]).unwrap();
            sleep(Duration::from_millis(500));
            icons = look(&v).unwrap();
        }
        icons.at.sort_by(|a, b| a.0.cmp(&b.0));
        println!("icons: arranged={} {}", icons.arranged, icons.at.iter().map(|i| format!("{},{}", i.1.x, i.1.y)).collect::<Vec<_>>().join(" "));
    }
}
