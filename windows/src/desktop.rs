//! What there is on this computer: installed apps, open windows, icons, and what is behind the dock.

use crate::canvas::{Picture, Rect};
use std::{collections::HashMap, ffi::c_void, path::Path};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::FileSystem::WIN32_FIND_DATAW,
        System::{Com::*, DataExchange::*, Memory::*, Registry::*, Threading::*},
        UI::{Shell::PropertiesSystem::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn text(buffer: &[u16]) -> String {
    String::from_utf16_lossy(&buffer[..buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len())])
}

/// An app that can be opened. `path` is a shortcut, a program, or shell:AppsFolder\<id>.
#[derive(Clone, Debug, Default)]
pub struct App {
    pub name: String,
    pub path: String,
    /// The program behind it, in lower case, to match its windows
    pub program: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub handle: isize,
    pub title: String,
    /// The program, or shell:AppsFolder\<id> for an app from the Store, in lower case
    pub program: String,
    pub path: String,
}

impl Window {
    pub fn hwnd(&self) -> HWND {
        HWND(self.handle as *mut c_void)
    }
}

/// Where a shortcut leads
fn target(link: &str) -> Option<String> {
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = shell.cast().ok()?;
        file.Load(PCWSTR(wide(link).as_ptr()), STGM_READ).ok()?;
        let mut out = [0u16; 1024];
        shell.GetPath(&mut out, std::ptr::null_mut::<WIN32_FIND_DATAW>(), 0).ok()?;
        Some(text(&out)).filter(|t| !t.is_empty())
    }
}

pub fn app_from(path: &str) -> App {
    let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let program = if path.to_lowercase().ends_with(".lnk") { target(path).unwrap_or_default() } else { path.to_string() };
    App { name: stem, path: path.to_string(), program: program.to_lowercase() }
}

/// Whether two programs are the same one. Windows keeps copies of its own in more than one place.
pub fn same(a: &str, b: &str) -> bool {
    let name = |p: &str| p.rsplit('\\').next().unwrap_or_default().to_string();
    let own = |p: &str| p.starts_with("c:\\windows\\");
    !a.is_empty() && (a == b || own(a) && own(b) && name(a) == name(b))
}

fn folder(id: &GUID) -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

fn links(dir: &Path, deep: u32, out: &mut Vec<App>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            if deep > 0 {
                links(&path, deep - 1, out);
            }
        } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            let app = app_from(&path.to_string_lossy());
            let name = app.name.to_lowercase();
            let leaves = ["uninstall", "deinstall", "désinstall", "desinstal", "disinstall", "卸载", "readme", "release notes", "website"].iter().any(|w| name.contains(w));
            // Windows leaves manuals and the like out as well
            let reading = [".html", ".htm", ".chm", ".txt", ".pdf", ".rtf", ".url"].iter().any(|x| app.program.ends_with(x));
            if !leaves && !reading {
                out.push(app);
            }
        }
    }
}

/// What the Start menu has, and apps from the Store
pub fn installed() -> Vec<App> {
    let mut all = Vec::new();
    for id in [&FOLDERID_Programs, &FOLDERID_CommonPrograms] {
        if let Some(dir) = folder(id) {
            links(Path::new(&dir), 4, &mut all);
        }
    }
    unsafe {
        let store = || -> Result<Vec<App>> {
            let item: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
            let list: IEnumShellItems = item.BindToHandler(None, &BHID_EnumItems)?;
            let mut out = Vec::new();
            loop {
                let mut one = [None];
                let mut got = 0;
                if list.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                    break;
                }
                let Some(i) = one[0].take() else { break };
                let get = |kind| -> Result<String> {
                    let p = i.GetDisplayName(kind)?;
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const c_void));
                    Ok(s)
                };
                let (name, id) = (get(SIGDN_NORMALDISPLAY)?, get(SIGDN_PARENTRELATIVEPARSING)?);
                // Store apps are <family>!<app>; the rest are in the Start menu already
                if id.contains('!') {
                    let path = format!("shell:AppsFolder\\{id}");
                    out.push(App { name, program: path.to_lowercase(), path });
                }
            }
            Ok(out)
        };
        all.extend(store().unwrap_or_default());
    }
    all.sort_by_key(|a| (a.name.to_lowercase(), a.path.clone()));
    all.dedup_by_key(|a| a.name.to_lowercase());
    all
}

/// Apps on the taskbar, to start with
pub fn taskbar() -> Vec<App> {
    let mut all = Vec::new();
    if let Some(dir) = folder(&FOLDERID_RoamingAppData) {
        links(&Path::new(&dir).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar"), 0, &mut all);
    }
    let explorer = "C:\\Windows\\explorer.exe";
    if !all.iter().any(|a| a.program.ends_with("explorer.exe")) && Path::new(explorer).exists() {
        all.insert(0, App { name: "File Explorer".into(), ..app_from(explorer) });
    }
    all
}

/// Where Windows keeps what was used lately
pub fn recent() -> std::path::PathBuf {
    folder(&FOLDERID_Recent).unwrap_or_default().into()
}

pub fn config_dir() -> std::path::PathBuf {
    Path::new(&folder(&FOLDERID_RoamingAppData).unwrap_or_else(|| ".".into())).join("lowdock")
}

/// The bounds that are drawn, without the invisible border Windows adds for resizing
pub fn bounds(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, size_of::<RECT>() as u32).is_err() {
            let _ = GetWindowRect(h, &mut r);
        }
    }
    r
}

/// With the taskbar away a maximised window fills the screen too, but it still has its frame, or can at
/// least be resized. What is really fullscreen has neither.
fn framed(h: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32;
    style & WS_THICKFRAME.0 != 0 || style & WS_CAPTION.0 == WS_CAPTION.0
}

/// Lets every click by, as what games and graphics cards draw over the whole screen does
fn ghost(h: HWND) -> bool {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 }
}

/// For the log: a window's kind, program, place and styles, without its title
pub fn describe(h: HWND) -> String {
    let mut class = [0u16; 128];
    unsafe { GetClassNameW(h, &mut class) };
    let program = program_of(h).unwrap_or_default();
    let r = bounds(h);
    let (a, b) = unsafe { (GetWindowLongPtrW(h, GWL_STYLE) as u32, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) };
    format!("{} of {} at {},{} to {},{}, styles {a:x} {b:x}", text(&class), program.rsplit('\\').next().unwrap_or_default(), r.left, r.top, r.right, r.bottom)
}

fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as *mut c_void, 4).is_ok() && c != 0 }
}

fn program_of(h: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut out = [0u16; 1024];
        let mut n = out.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(out.as_mut_ptr()), &mut n);
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(text(&out))
    }
}

/// PKEY_AppUserModel_ID, which says which Store app a window belongs to
fn store_id(h: HWND) -> Option<String> {
    const KEY: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = store.GetValue(&KEY).ok()?;
        Some(v.to_string()).filter(|s| s.contains('!'))
    }
}

/// Open windows that would be on the taskbar, oldest known first
pub fn windows(known: &[Window]) -> Vec<Window> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            let app = style & WS_EX_APPWINDOW.0 != 0;
            if IsWindowVisible(h).as_bool() && (!owned || app) && (style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0 || app) && !cloaked(h) {
                (*(out.0 as *mut Vec<HWND>)).push(h);
            }
        }
        true.into()
    }
    let mut found: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)) };

    let mut all: Vec<Window> = Vec::new();
    for h in found {
        let mut title = [0u16; 512];
        unsafe { GetWindowTextW(h, &mut title) };
        let title = text(&title);
        if title.is_empty() {
            continue;
        }
        // Working out the program is the slow part, and it can't change
        if let Some(w) = known.iter().find(|w| w.handle == h.0 as isize) {
            all.push(Window { title, ..w.clone() });
            continue;
        }
        let Some(mut path) = program_of(h) else { continue };
        if path.to_lowercase().ends_with("applicationframehost.exe") {
            let Some(id) = store_id(h) else { continue };
            path = format!("shell:AppsFolder\\{id}");
        }
        all.push(Window { handle: h.0 as isize, title, program: path.to_lowercase(), path });
    }
    all.sort_by_key(|w| known.iter().position(|k| k.handle == w.handle).unwrap_or(usize::MAX));
    all
}

/// Whether a window in view is over part of the screen, and whether one covers a whole screen
pub fn in_the_way(windows: &[Window], area: &RECT, screen: &RECT) -> (bool, bool) {
    let (mut over, mut full) = (false, false);
    // A film on one screen stays fullscreen while the window in front is on another
    let middle = POINT { x: (screen.left + screen.right) / 2, y: (screen.top + screen.bottom) / 2 };
    let top = unsafe { GetAncestor(WindowFromPoint(middle), GA_ROOT) };
    for w in windows {
        if unsafe { IsIconic(w.hwnd()).as_bool() || !IsWindowVisible(w.hwnd()).as_bool() } || ghost(w.hwnd()) {
            continue;
        }
        let r = bounds(w.hwnd());
        over |= r.left < area.right && r.right > area.left && r.top < area.bottom && r.bottom > area.top;
        let front = top == w.hwnd() || unsafe { GetForegroundWindow() } == w.hwnd();
        full |= front && !framed(w.hwnd()) && r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom;
    }
    (over, full)
}

/// Where windows are, in which order, and whether they are minimised, to notice when that changes
pub fn placed(windows: &[Window]) -> Vec<(isize, [i32; 4], bool)> {
    let front = unsafe { GetForegroundWindow() }.0 as isize;
    let mut all: Vec<_> = windows
        .iter()
        .map(|w| {
            let r = bounds(w.hwnd());
            (w.handle, [r.left, r.top, r.right, r.bottom], unsafe { IsIconic(w.hwnd()).as_bool() })
        })
        .collect();
    all.push((front, [0; 4], false));
    all
}

/// Until what was just asked for has reached the screen
pub fn wait_for_screen() {
    for _ in 0..2 {
        let _ = unsafe { DwmFlush() };
    }
}

fn from_bitmap(bitmap: HBITMAP) -> Option<Picture> {
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut c_void)) == 0 || b.bmWidth <= 0 {
            return None;
        }
        let mut p = Picture::new(b.bmWidth as usize, b.bmHeight.unsigned_abs() as usize);
        let mut info = header(p.w as i32, p.h as i32);
        let dc = GetDC(None);
        let n = GetDIBits(dc, bitmap, 0, p.h as u32, Some(p.px.as_mut_ptr() as *mut c_void), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if n == 0 {
            return None;
        }
        if p.px.iter().all(|c| *c == [0; 4]) {
            return None;
        }
        if p.px.iter().all(|c| c[3] == 0) {
            p.px.iter_mut().for_each(|c| c[3] = 255); // an icon from before there was alpha
        }
        for c in &mut p.px {
            for i in 0..3 {
                c[i] = c[i].min(c[3]);
            }
        }
        Some(p)
    }
}

pub fn icon(path: &str, size: i32) -> Option<Picture> {
    unsafe {
        let item: Result<IShellItemImageFactory> = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None);
        if let Ok(bitmap) = item.and_then(|i| i.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)) {
            let p = from_bitmap(bitmap);
            let _ = DeleteObject(bitmap.into());
            if p.is_some() {
                return p;
            }
        }
        // Out of the program itself, at its largest
        let mut file = [0u16; 260];
        let from = wide(path);
        if from.len() <= file.len() && (path.to_lowercase().ends_with(".exe") || path.to_lowercase().ends_with(".ico")) {
            file[..from.len()].copy_from_slice(&from);
            let mut icons = [HICON::default()];
            let n = PrivateExtractIconsW(&file, 0, size, size, Some(&mut icons), None, 0);
            if n != 0 && n != u32::MAX && !icons[0].is_invalid() {
                let p = from_icon(icons[0]);
                let _ = DestroyIcon(icons[0]);
                if p.is_some() {
                    return p;
                }
            }
        }
        // As a plain icon
        let mut info = SHFILEINFOW::default();
        let got = SHGetFileInfoW(PCWSTR(wide(path).as_ptr()), Default::default(), Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
        if got == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let p = from_icon(info.hIcon);
        let _ = DestroyIcon(info.hIcon);
        p
    }
}

pub fn from_icon(icon: HICON) -> Option<Picture> {
    unsafe {
        let mut i = ICONINFO::default();
        GetIconInfo(icon, &mut i).ok()?;
        let p = from_bitmap(i.hbmColor);
        let _ = DeleteObject(i.hbmColor.into());
        let _ = DeleteObject(i.hbmMask.into());
        p
    }
}

/// The Recycle Bin, empty or full
pub fn bin(full: bool) -> Option<Picture> {
    unsafe {
        let mut info = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
        SHGetStockIconInfo(if full { SIID_RECYCLERFULL } else { SIID_RECYCLER }, SHGSI_ICON | SHGSI_SYSICONINDEX, &mut info).ok()?;
        // The system's own list has it at 256 pixels
        let big: Result<IImageList> = SHGetImageList(SHIL_JUMBO as i32);
        let p = big.and_then(|l| l.GetIcon(info.iSysImageIndex, 0)).ok().and_then(|i| {
            let p = from_icon(i);
            let _ = DestroyIcon(i);
            p
        });
        let p = p.or_else(|| from_icon(info.hIcon));
        let _ = DestroyIcon(info.hIcon);
        p
    }
}

use windows::Win32::UI::Controls::IImageList;

pub fn bin_count() -> i64 {
    let mut q = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut q).map(|_| q.i64NumItems).unwrap_or(0) }
}

pub fn empty_bin() {
    let _ = unsafe { SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION) };
}

pub fn open(path: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(wide(path).as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

/// Windows asks whether it may
pub fn open_as_admin(path: &str) {
    unsafe {
        ShellExecuteW(None, w!("runas"), PCWSTR(wide(path).as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

/// Shows a file where it is kept
pub fn reveal(path: &str) {
    let args = format!("/select,\"{path}\"");
    unsafe {
        ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(wide(&args).as_ptr()), None, SW_SHOWNORMAL);
    }
}

pub fn go_to(w: &Window) {
    unsafe {
        if IsIconic(w.hwnd()).as_bool() {
            let _ = ShowWindow(w.hwnd(), SW_RESTORE);
        }
        let _ = SetForegroundWindow(w.hwnd());
    }
}

/// Puts a window on the left half (0) or the right (1), over the whole screen (2), or on the next one (3).
/// With `beside`, on the screen of that window
pub fn arrange(w: &Window, to: usize, beside: Option<&Window>) {
    let h = w.hwnd();
    let screens = screens();
    unsafe {
        if IsIconic(h).as_bool() || to < 2 && IsZoomed(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_err() || screens.is_empty() {
            return;
        }
        let mut by = r;
        if let Some(b) = beside {
            let _ = GetWindowRect(b.hwnd(), &mut by);
        }
        let (mx, my) = ((by.left + by.right) / 2, (by.top + by.bottom) / 2);
        let here = screens.iter().position(|(s, ..)| mx >= s.left && mx < s.right && my >= s.top && my < s.bottom).unwrap_or(0);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        match to {
            2 => drop(ShowWindow(h, SW_MAXIMIZE)),
            3 => {
                let full = IsZoomed(h).as_bool();
                if full {
                    let _ = ShowWindow(h, SW_RESTORE);
                    let _ = GetWindowRect(h, &mut r);
                }
                let (from, onto) = (screens[here].1, screens[(here + 1) % screens.len()].1);
                let wide = (r.right - r.left).min(onto.right - onto.left);
                let tall = (r.bottom - r.top).min(onto.bottom - onto.top);
                let x = (onto.left + (r.left - from.left).max(0)).min(onto.right - wide);
                let y = (onto.top + (r.top - from.top).max(0)).min(onto.bottom - tall);
                let _ = SetWindowPos(h, None, x, y, wide, tall, flags);
                if full {
                    let _ = ShowWindow(h, SW_MAXIMIZE);
                }
            }
            _ => {
                let work = screens[here].1;
                let half = (work.right - work.left) / 2;
                let left = if to == 0 { work.left } else { work.right - half };
                // Windows have an edge around them that can't be seen, but is part of their size
                let mut seen = r;
                let _ = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as *mut c_void, size_of::<RECT>() as u32);
                let (l, t, rt, b) = (seen.left - r.left, seen.top - r.top, r.right - seen.right, r.bottom - seen.bottom);
                // Those that can't be resized are only moved
                let size = if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 == 0 { SWP_NOSIZE } else { Default::default() };
                let _ = SetWindowPos(h, None, left - l, work.top - t, half + l + rt, work.bottom - work.top + t + b, flags | size);
            }
        }
        let _ = SetForegroundWindow(h);
    }
}

pub fn copy(owner: HWND, s: &str) {
    unsafe {
        let data = wide(s);
        if OpenClipboard(Some(owner)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2) {
            let to = GlobalLock(mem) as *mut u16;
            if !to.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
                let _ = GlobalUnlock(mem);
                const CF_UNICODETEXT: u32 = 13;
                let _ = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

/// The first line of what was copied
pub fn pasted(owner: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let text = (|| {
            let mem = HGLOBAL(GetClipboardData(13).ok()?.0);
            let from = GlobalLock(mem) as *const u16;
            if from.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(from, (GlobalSize(mem) / 2).min(400));
            let end = all.iter().position(|c| matches!(*c, 0 | 10 | 13)).unwrap_or(all.len());
            let text = String::from_utf16_lossy(&all[..end]);
            let _ = GlobalUnlock(mem);
            Some(text)
        })();
        let _ = CloseClipboard();
        text
    }
}

fn registry(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut c_void), Some(&mut n)).is_ok().then_some(v) }
}

/// The picture of whoever is signed in
pub fn face() -> Option<Picture> {
    use windows::Win32::Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        // Aligned as the numbers in it need
        let mut room = [0u64; 32];
        let mut n = 0;
        let got = GetTokenInformation(token, TokenUser, Some(room.as_mut_ptr() as *mut c_void), size_of_val(&room) as u32, &mut n);
        let _ = CloseHandle(token);
        got.ok()?;
        let mut sid = PWSTR::null();
        ConvertSidToStringSidW((*(room.as_ptr() as *const TOKEN_USER)).User.Sid, &mut sid).ok()?;
        let key = wide(&format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{}", sid.to_string().unwrap_or_default()));
        LocalFree(Some(HLOCAL(sid.0 as *mut c_void)));
        let mut path = [0u16; 1024];
        let mut n = size_of_val(&path) as u32;
        RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), w!("Image96"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr() as *mut c_void), Some(&mut n)).ok().ok()?;
        decode(&std::fs::read(text(&path)).ok()?)
    }
}

/// Whether Windows is to remember, and show, which files were open
pub fn shows_recent() -> bool {
    let off = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer");
    registry(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"), w!("Start_TrackDocs")) != Some(0) && registry(off, w!("NoRecentDocsHistory")).unwrap_or(0) == 0
}

/// The files opened last, newest first, from the shortcuts Windows keeps for them. Slow, so not for the dock's
/// own thread. Nothing is returned when Windows is set not to remember them.
pub fn recent_files(most: usize) -> Vec<(String, std::time::SystemTime)> {
    if !shows_recent() {
        return Vec::new();
    }
    let mut links: Vec<(std::time::SystemTime, std::path::PathBuf)> = std::fs::read_dir(recent())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    links.sort_by_key(|l| std::cmp::Reverse(l.0));
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (when, link) in links.into_iter().take(80) {
        if out.len() >= most {
            break;
        }
        let Some(path) = target(&link.to_string_lossy()) else { continue };
        if path.is_empty() || !Path::new(&path).is_file() || !seen.insert(path.to_lowercase()) {
            continue;
        }
        out.push((path, when));
    }
    out
}

/// Whether apps are light, and the accent colour
pub fn theme() -> (bool, u32) {
    let light = registry(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme")) == Some(1);
    // Stored as alpha, blue, green, red
    let a = registry(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).unwrap_or(0xffd47800);
    (light, (a & 0xff) << 16 | a & 0xff00 | a >> 16 & 0xff)
}

/// Opens files with an app, as when they are dropped on it
pub fn open_with(path: &str, files: &[String]) {
    let args = files.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(" ");
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(wide(path).as_ptr()), PCWSTR(wide(&args).as_ptr()), None, SW_SHOWNORMAL);
    }
}

/// One of search::ACTIONS
pub fn power(which: usize) {
    let run = |program: &str, args: &str| unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(wide(program).as_ptr()), PCWSTR(wide(args).as_ptr()), None, SW_HIDE);
    };
    match which {
        0 => run("rundll32.exe", "user32.dll,LockWorkStation"),
        1 => run("rundll32.exe", "powrprof.dll,SetSuspendState 0,1,0"),
        2 => run("shutdown.exe", "/l"),
        3 => run("shutdown.exe", "/r /t 0"),
        _ => run("shutdown.exe", "/s /t 0"),
    }
}

pub fn chime() {
    unsafe {
        let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONINFORMATION);
    }
}

/// Into the Recycle Bin
pub fn bin_files(files: &[String]) {
    let mut from: Vec<u16> = files.iter().flat_map(|f| wide(f)).collect();
    from.push(0);
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION).0 as u16, ..Default::default() };
    unsafe {
        SHFileOperationW(&mut op);
    }
}

/// Into a folder, never over something already there
pub fn move_files(files: &[String], to: &str) {
    for f in files {
        let Some(name) = Path::new(f).file_name() else { continue };
        let new = Path::new(to).join(name);
        if !new.exists() && std::fs::rename(f, &new).is_err() && Path::new(f).is_file() && std::fs::copy(f, &new).is_ok() {
            let _ = std::fs::remove_file(f); // from another drive
        }
    }
}

pub struct File {
    pub name: String,
    pub path: String,
}

/// What a folder holds, newest first
pub fn files(dir: &str) -> Vec<File> {
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            use std::os::windows::fs::MetadataExt;
            let m = e.metadata().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            // Hidden and system files, such as desktop.ini
            (m.file_attributes() & 6 == 0).then(|| (m.modified().ok(), File { name, path: e.path().to_string_lossy().into_owned() }))
        })
        .collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    all.into_iter().map(|f| f.1).collect()
}

/// The files in Documents, Downloads and the like, newest first. Slow, so not for the dock's own thread
pub fn all_files() -> Vec<String> {
    use std::os::windows::fs::MetadataExt;
    let places = [&FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos];
    let mut left: Vec<(std::path::PathBuf, u8)> = places.into_iter().filter_map(folder).map(|p| (p.into(), 5)).collect();
    // Only the newest are kept, a few at a time, so that a great many never take much memory
    let mut all = Vec::new();
    let mut seen = 0;
    let cut = |all: &mut Vec<(std::time::SystemTime, String)>| {
        all.sort_unstable_by(|a, b| b.cmp(a));
        all.dedup();
        all.truncate(10_000);
    };
    while let Some((dir, deep)) = left.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            let name = e.file_name();
            if m.file_attributes() & 6 != 0 || name.to_string_lossy().starts_with('.') || name == "node_modules" || name == "__pycache__" {
                continue;
            }
            // Links aren't followed, as they can go round in circles
            if m.is_dir() && deep > 1 {
                left.push((e.path(), deep - 1));
            } else if m.is_file() {
                all.push((m.modified().unwrap_or(std::time::UNIX_EPOCH), e.path().to_string_lossy().into_owned()));
            }
        }
        seen += 1;
        if all.len() > 15_000 {
            cut(&mut all);
        }
        if seen > 40_000 {
            break;
        }
    }
    cut(&mut all);
    all.into_iter().map(|f| f.1).collect()
}

/// USB sticks and memory cards that are in: "E:\\" and a name. Slow with some card readers
pub fn drives() -> Vec<(String, String)> {
    // Stands in for a stick, for checking
    let pretend = std::env::var("LOWDOCK_DRIVE").unwrap_or_default();
    let all = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
    (2..26u8)
        .filter(|n| all & 1 << n != 0)
        .filter_map(|n| {
            let root = format!("{}:\\", (b'A' + n) as char);
            let at = wide(&root);
            let mut label = [0u16; 64];
            unsafe {
                if windows::Win32::Storage::FileSystem::GetDriveTypeW(PCWSTR(at.as_ptr())) != 2 && root != pretend {
                    return None;
                }
                // Fails for a reader with no card in it
                windows::Win32::Storage::FileSystem::GetVolumeInformationW(PCWSTR(at.as_ptr()), Some(&mut label), None, None, None, None).ok()?;
            }
            let end = label.iter().position(|c| *c == 0).unwrap_or(label.len());
            let name = String::from_utf16_lossy(&label[..end]);
            Some((root.clone(), if name.is_empty() { format!("USB Drive ({}:)", (b'A' + n) as char) } else { name }))
        })
        .collect()
}

/// As Eject in Explorer does, which says so itself if the drive is still being used
pub fn eject(root: &str) {
    let root = wide(root);
    let mut how = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        lpVerb: w!("eject"),
        lpFile: PCWSTR(root.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        let _ = ShellExecuteExW(&mut how);
    }
}

pub fn downloads() -> Option<String> {
    folder(&FOLDERID_Downloads)
}

/// A file as it is shown in Explorer: a picture of it, or its icon
pub fn thumbnail(path: &str, size: i32) -> Option<Picture> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None).ok()?;
        let bitmap = item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT).ok()?;
        let p = from_bitmap(bitmap);
        let _ = DeleteObject(bitmap.into());
        p
    }
}

/// The screen most of a window is on, or would be if it is minimised
pub fn screen_of(w: &Window) -> RECT {
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(w.hwnd(), MONITOR_DEFAULTTONEAREST), &mut info);
        info.rcMonitor
    }
}

/// Every screen: all of it, and what the taskbar leaves
pub fn screens() -> Vec<(RECT, RECT, f32)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let (mut dx, mut dy) = (96, 96);
            let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(m, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            if GetMonitorInfoW(m, &mut info).as_bool() {
                let main = info.dwFlags & 1 != 0;
                let all = &mut *(out.0 as *mut Vec<(RECT, RECT, f32)>);
                all.insert(if main { 0 } else { all.len() }, (info.rcMonitor, info.rcWork, dx as f32 / 96.0));
            }
        }
        true.into()
    }
    let mut all: Vec<(RECT, RECT, f32)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
    }
    // To try the dock as with two screens: the halves of the one there is
    static SPLIT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *SPLIT.get_or_init(|| std::env::var("LOWDOCK_SPLIT").is_ok())
        && let Some(&(s, w, d)) = all.first()
    {
        let mid = (s.left + s.right) / 2;
        all = vec![(RECT { right: mid, ..s }, RECT { right: mid, ..w }, d), (RECT { left: mid, ..s }, RECT { left: mid, ..w }, d)];
    }
    // To try the dock as on a screen set to 150%
    static SCALE: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    if let Some(s) = SCALE.get_or_init(|| std::env::var("LOWDOCK_SCALE").ok()?.parse().ok()) {
        all.iter_mut().for_each(|a: &mut (RECT, RECT, f32)| a.2 = *s);
    }
    all
}

/// The processor time of this program so far, in tenths of a microsecond, and the memory that is only its own
pub fn own_use() -> (u64, usize) {
    use windows::Win32::System::{ProcessStatus::*, Threading::*};
    let (mut none, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    let mut none2 = none;
    unsafe {
        let me = GetCurrentProcess();
        let _ = GetProcessTimes(me, &mut none, &mut none2, &mut kernel, &mut user);
        let _ = K32GetProcessMemoryInfo(me, &mut m as *mut _ as *mut _, size_of_val(&m) as u32);
    }
    let of = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    // Wine doesn't know what is its own
    (of(kernel) + of(user), if m.PrivateUsage > 0 { m.PrivateUsage } else { m.WorkingSetSize })
}

/// Turns the bytes of a picture file into a picture
pub fn decode(bytes: &[u8]) -> Option<Picture> {
    use windows::Win32::Graphics::Imaging::*;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = SHCreateMemStream(Some(bytes))?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        // An icon file has the same one in many sizes
        let size = |f: &IWICBitmapFrameDecode| {
            let (mut w, mut h) = (0, 0);
            f.GetSize(&mut w, &mut h).map_or(0, |_| w as u64 * h as u64)
        };
        let frames = (0..decoder.GetFrameCount().ok()?.min(64)).filter_map(|i| decoder.GetFrame(i).ok());
        let frame = frames.reduce(|a, b| if size(&b) > size(&a) { b } else { a })?;
        let as_bgra = wic.CreateFormatConverter().ok()?;
        as_bgra.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let (mut w, mut h) = (0, 0);
        as_bgra.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 8000 || h > 8000 {
            return None;
        }
        let mut raw = vec![0u8; (w * h * 4) as usize];
        as_bgra.CopyPixels(std::ptr::null(), w * 4, &mut raw).ok()?;
        Some(Picture { w: w as usize, h: h as usize, px: raw.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect() })
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// What Windows starts when you sign in
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AtLogin {
    Nothing,
    /// This very file
    This,
    /// Another copy, or this one from before it was moved
    Another,
}

/// Only looks. What is there is never changed unless somebody asks for it: a program that puts itself there on
/// its own is what Windows, and everybody else, takes for a bad one.
pub fn starts_at_login() -> AtLogin {
    let mut there = [0u16; 1024];
    let mut size = size_of_val(&there) as u32;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("lowdock"), RRF_RT_REG_SZ, None, Some(there.as_mut_ptr() as *mut c_void), Some(&mut size)) };
    if found == ERROR_FILE_NOT_FOUND {
        return AtLogin::Nothing;
    }
    let there = String::from_utf16_lossy(&there[..(size as usize / 2).min(there.len())]);
    match std::env::current_exe() {
        Ok(exe) if names(&there, &exe.to_string_lossy()) => AtLogin::This,
        _ => AtLogin::Another,
    }
}

/// Whether a command starts a program
fn names(command: &str, exe: &str) -> bool {
    let c = command.trim_end_matches('\0').trim();
    let program = c.strip_prefix('"').map_or(c, |c| c.split('"').next().unwrap_or(c));
    program.to_lowercase() == exe.to_lowercase()
}

#[cfg(test)]
#[test]
fn knows_which_copy_starts() {
    assert!(names("\"C:\\My Apps\\Lowdock.exe\" --login\0", "c:\\my apps\\lowdock.exe"));
    assert!(names("C:\\lowdock.exe", "C:\\lowdock.exe"));
    assert!(!names("\"C:\\old\\lowdock.exe\" --login", "C:\\new\\lowdock.exe"));
    assert!(!names("", "C:\\lowdock.exe"));
}

pub fn start_at_login(yes: bool) {
    unsafe {
        if !yes {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("lowdock"));
        } else if let Ok(exe) = std::env::current_exe() {
            let v = wide(&format!("\"{}\" --login", exe.display()));
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("lowdock"), REG_SZ.0, Some(v.as_ptr() as *const c_void), v.len() as u32 * 2);
        }
    }
}

fn header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    }
}

/// A picture that Windows can also draw in
pub struct Sheet {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut [u8; 4],
    pub w: usize,
    pub h: usize,
    /// What has been drawn on, as Canvas keeps it
    pub used: [usize; 4],
}

impl Sheet {
    pub fn new(w: usize, h: usize) -> Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &header(w as i32, h as i32), DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, old, bits: bits as *mut [u8; 4], w, h, used: crate::canvas::UNUSED })
        }
    }

    pub fn pixels(&mut self) -> &mut [[u8; 4]] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.w * self.h)
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// What is on the screen here. The dock asks to be left out of pictures, so it isn't in them.
pub fn behind(sheet: &mut Option<Sheet>, r: &Rect) -> Option<Picture> {
    let (w, h) = (r.w as usize & !1, r.h as usize & !1);
    if sheet.as_ref().is_none_or(|s| s.w != w || s.h != h) {
        *sheet = Sheet::new(w.max(2), h.max(2)).ok();
    }
    let s = sheet.as_mut()?;
    unsafe {
        let screen = GetDC(None);
        let ok = BitBlt(s.dc, 0, 0, w as i32, h as i32, Some(screen), r.x as i32, r.y as i32, SRCCOPY);
        ReleaseDC(None, screen);
        ok.ok()?;
    }
    let mut p = Picture { w, h, px: s.pixels().to_vec() };
    p.px.iter_mut().for_each(|c| c[3] = 255);
    Some(p)
}

/// Whether the desktop is what is on the screen, and not the lock screen or a question from Windows, which are black in pictures
pub fn in_view() -> bool {
    use windows::Win32::System::StationsAndDesktops::*;
    unsafe {
        let Ok(d) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) else { return false };
        let _ = CloseDesktop(d);
    }
    true
}

/// The colours along a strip of the screen, a few of them: enough to notice that something changed
pub fn glance(r: &Rect) -> Vec<[u8; 4]> {
    thread_local! {
        static STRIP: std::cell::RefCell<Option<Sheet>> = const { std::cell::RefCell::new(None) };
    }
    let p = STRIP.with(|s| behind(&mut s.borrow_mut(), r));
    p.map_or(Vec::new(), |p| p.px.iter().step_by(7).copied().collect())
}

/// Whether two glances are of different things, leaving out what can't be seen
pub fn differ(a: &[[u8; 4]], b: &[[u8; 4]]) -> bool {
    let far = |a: &[u8; 4], b: &[u8; 4]| (0..3).map(|i| a[i].abs_diff(b[i]) as u32).sum::<u32>() > 24;
    a.len() != b.len() || a.iter().zip(b).filter(|(a, b)| far(a, b)).count() * 50 > a.len()
}

/// Whether a picture of the screen has a window of the dock in it, which was drawn from `sheet` and whose
/// corner is at `from` in the picture. Only the edges of icons and words count, as plain parts of the dock
/// can look like what is behind it.
pub fn shows(p: &Picture, sheet: &mut Sheet, from: (i32, i32)) -> bool {
    let (w, h, used) = (sheet.w, sheet.h, sheet.used);
    let px = sheet.pixels();
    let near = |a: &[u8; 4], b: &[u8; 4], by: u8| (0..3).all(|i| a[i].abs_diff(b[i]) <= by);
    let (mut edges, mut same) = (0, 0);
    for y in (used[1]..used[3].min(h)).step_by(3) {
        for x in (used[0]..used[2].min(w).saturating_sub(3)).step_by(2) {
            let (a, b) = (&px[y * w + x], &px[y * w + x + 3]);
            if a[3] < 255 || b[3] < 255 || near(a, b, 40) {
                continue;
            }
            let (u, v) = (x as i32 + from.0, y as i32 + from.1);
            if u < 0 || v < 0 || u + 3 >= p.w as i32 || v >= p.h as i32 {
                continue;
            }
            let at = v as usize * p.w + u as usize;
            edges += 1;
            same += (near(a, &p.px[at], 3) && near(b, &p.px[at + 3], 3)) as u32;
        }
    }
    edges >= 24 && same * 2 > edges
}

/// A name on two lines, broken where it fits, without drawing it to find out
pub fn two_lines(name: &str, size: f32, most: f32) -> (String, String) {
    let line: Vec<u16> = name.encode_utf16().filter(|c| *c >= 32).take(200).collect();
    let mut fits = 0;
    let mut all = SIZE::default();
    unsafe {
        let Ok(probe) = Sheet::new(1, 1) else { return (name.into(), String::new()) };
        let font = CreateFontW(-size.round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        let old = SelectObject(probe.dc, font.into());
        let _ = GetTextExtentExPointW(probe.dc, PCWSTR(line.as_ptr()), line.len() as i32, most as i32, Some(&mut fits), None, &mut all);
        SelectObject(probe.dc, old);
        let _ = DeleteObject(font.into());
    }
    if line.is_empty() || all.cx as f32 <= most {
        return (name.into(), String::new());
    }
    let fits = (fits as usize).clamp(1, line.len() - 1);
    let gap = |c: u16| matches!(char::from_u32(c as u32), Some(' ' | '-' | '_' | '.'));
    // After a gap, or at one, as a space at the end takes no room
    let at = (fits / 3 + 1..=fits + 1).rev().find(|i| line.get(i - 1).is_some_and(|c| gap(*c) && (*i <= fits || *c == 32))).unwrap_or(fits);
    // Not through the middle of a sign that takes two
    let at = if at < line.len() && (0xdc00..0xe000).contains(&line[at]) { at - 1 } else { at }.max(1);
    let part = |c: &[u16]| String::from_utf16_lossy(c).trim().to_string();
    (part(&line[..at]), part(&line[at..]))
}

/// In place of a weight, for the font with signs in it that Windows 10 and 11 both have
pub const SIGNS: i32 = 1;

/// Words as pictures of ink, kept as they are needed every frame
#[derive(Default)]
pub struct Words(HashMap<(String, i32, i32, i32), std::rc::Rc<Picture>>);

impl Words {
    /// Lets go of the pictures of words, as when the Start menu closes
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn get(&mut self, s: &str, size: f32, weight: i32) -> std::rc::Rc<Picture> {
        self.within(s, size, weight, 4000.0)
    }

    /// Cut short with an ellipsis past a width
    pub fn within(&mut self, s: &str, size: f32, weight: i32, most: f32) -> std::rc::Rc<Picture> {
        let key = (s.to_string(), size.round() as i32, weight, most as i32);
        if let Some(p) = self.0.get(&key) {
            return p.clone();
        }
        if self.0.len() > 200 {
            self.0.clear();
        }
        let p = std::rc::Rc::new(Self::draw(s, key.1, weight, key.3).unwrap_or_else(|| Picture::new(1, 1)));
        self.0.insert(key, p.clone());
        p
    }

    fn draw(s: &str, size: i32, weight: i32, most: i32) -> Option<Picture> {
        unsafe {
            let (weight, face) = if weight == SIGNS { (400, w!("Segoe MDL2 Assets")) } else { (weight, w!("Segoe UI")) };
            let font = CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, face);
            let mut line: Vec<u16> = s.encode_utf16().filter(|c| *c >= 32).collect();
            if line.is_empty() {
                line.push(32);
            }
            let probe = Sheet::new(1, 1).ok()?;
            let old = SelectObject(probe.dc, font.into());
            let mut r = RECT::default();
            DrawTextW(probe.dc, &mut line, &mut r, DT_CALCRECT | DT_NOPREFIX | DT_SINGLELINE);
            SelectObject(probe.dc, old);
            r.right = r.right.min(most);
            let mut sheet = Sheet::new(r.right.clamp(1, 4000) as usize, r.bottom.clamp(1, 400) as usize).ok()?;
            let old = SelectObject(sheet.dc, font.into());
            SetBkMode(sheet.dc, TRANSPARENT);
            SetTextColor(sheet.dc, COLORREF(0xffffff));
            DrawTextW(sheet.dc, &mut line, &mut r, DT_NOPREFIX | DT_SINGLELINE | DT_END_ELLIPSIS);
            SelectObject(sheet.dc, old);
            let _ = DeleteObject(font.into());
            let mut p = Picture::new(sheet.w, sheet.h);
            for (to, from) in p.px.iter_mut().zip(sheet.pixels().iter()) {
                *to = [from[1]; 4];
            }
            Some(p)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_itself_in_a_picture() {
        let mut s = Sheet::new(80, 40).unwrap();
        s.used = [0, 0, 80, 40];
        for (i, p) in s.pixels().iter_mut().enumerate() {
            *p = if i / 3 % 2 == 0 { [200, 30, 90, 255] } else { [10, 160, 20, 255] };
        }
        let own = s.pixels().to_vec();
        let mut screen = Picture { w: 100, h: 60, px: vec![[120, 120, 120, 255]; 6000] };
        assert!(!shows(&screen, &mut s, (10, 10)));
        for y in 0..40 {
            screen.px[(y + 10) * 100 + 10..(y + 10) * 100 + 90].copy_from_slice(&own[y * 80..(y + 1) * 80]);
        }
        assert!(shows(&screen, &mut s, (10, 10)));
        assert!(!shows(&screen, &mut s, (14, 10)));
        // A plain dock over the same plain colour says nothing
        s.pixels().fill([120, 120, 120, 255]);
        assert!(!shows(&Picture { w: 100, h: 60, px: vec![[120, 120, 120, 255]; 6000] }, &mut s, (10, 10)));
    }

    #[test]
    fn breaks_names() {
        let two = |s: &str| two_lines(s, 12.0, 90.0);
        assert_eq!(two("Steam"), ("Steam".into(), String::new()));
        assert_eq!(two(""), (String::new(), String::new()));
        assert_eq!(two("Visual Studio Installer").1.is_empty(), false);
        assert!(!two("Visual Studio Installer").0.ends_with(' '));
        for odd in ["Averyveryverylongnamewithoutanygapsinit", "\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}"] {
            let (a, b) = two(odd);
            assert!(!a.is_empty() && !b.is_empty() && a + &b == odd);
        }
    }

    #[test]
    fn notices_a_change() {
        let a = vec![[50, 50, 50, 255]; 100];
        let mut b = a.clone();
        b[3] = [255; 4];
        assert!(!differ(&a, &b) && !differ(&a, &a));
        (0..10).for_each(|i| b[i] = [255; 4]);
        assert!(differ(&a, &b) && differ(&a, &[]));
    }
}
