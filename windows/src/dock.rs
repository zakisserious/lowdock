//! The dock: what is on it, how it is laid out and drawn, and what clicks and keys do.

use crate::{
    canvas::{Canvas, Colour, Picture, Rect},
    desktop::{self, App, Sheet, Window, Words, wide},
    search,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::*, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Stay {
    /// Out until a window is in its way
    Dodge,
    /// Always out, with room made for it
    Always,
    /// Only when asked for
    Hide,
}

#[derive(Clone, Serialize, Deserialize)]
struct Pin {
    name: String,
    path: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    pinned: Vec<Pin>,
    icon_size: f32,
    magnification: f32,
    glass: bool,
    /// Glass that follows every movement behind it. Windows can only allow that by leaving the dock out of
    /// screen sharing, recordings and screenshots as well.
    live_glass: bool,
    /// How strongly the glass is tinted, or how solid the dock is without it
    opacity: f32,
    stay: Stay,
    recycle_bin: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { pinned: Vec::new(), icon_size: 50.0, magnification: 1.6, glass: true, live_glass: false, opacity: 0.25, stay: Stay::Dodge, recycle_bin: true }
    }
}

impl Config {
    fn load() -> Self {
        let file = desktop::config_dir().join("dock.json");
        match std::fs::read_to_string(&file) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                // Keep a file that was edited by hand and has a mistake in it
                let _ = std::fs::copy(&file, file.with_extension("json.broken"));
                eprintln!("lowdock: {}: {e}", file.display());
                Self::default()
            }),
            Err(_) => {
                let c = Self { pinned: desktop::taskbar().into_iter().map(|a| Pin { name: a.name, path: a.path }).collect(), ..Self::default() };
                c.save();
                c
            }
        }
    }

    fn save(&self) {
        let dir = desktop::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let (new, file) = (dir.join("dock.json.new"), dir.join("dock.json"));
        if let Ok(s) = serde_json::to_string_pretty(self)
            && std::fs::write(&new, s).is_ok()
        {
            let _ = std::fs::rename(new, file);
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Kind {
    App,
    Divider,
    Bin,
    Answer(String),
    Web(String),
}

#[derive(Clone)]
struct Item {
    kind: Kind,
    app: App,
    windows: Vec<Window>,
    pinned: bool,
}

impl Item {
    fn plain(kind: Kind, name: &str) -> Self {
        Self { kind, app: App { name: name.into(), ..App::default() }, windows: Vec::new(), pinned: false }
    }
}

enum Act {
    Go(Window),
    Open(String),
    Pin(App),
    Unpin(String),
    Quit(Vec<Window>),
    EmptyBin,
    Set(fn(&mut Config)),
    Login(bool),
    Search,
    Leave,
    Nothing,
}

/// Where things are along the dock, enlarged around the pointer
struct Geometry {
    left: f32,
    width: f32,
    centres: Vec<f32>,
    scales: Vec<f32>,
}

struct Dock {
    hwnd: HWND,
    config: Config,
    scale: f32,
    screen: RECT,
    /// Without the taskbar
    work: RECT,
    /// The dock's window on the screen
    at: RECT,
    sheet: Sheet,
    capture: Option<Sheet>,
    words: Words,
    icons: HashMap<String, Option<Rc<Picture>>>,
    raw_tint: (bool, u32),

    pins: Vec<App>,
    installed: Vec<App>,
    finding: Option<Receiver<Vec<App>>>,
    windows: Vec<Window>,
    items: Vec<Item>,
    front: isize,
    bin_full: bool,

    open: bool,
    slide: f32,
    mag: f32,
    cursor: f32,
    hovering: bool,
    keys: bool,
    /// When the keyboard was asked for, and whether it has come
    asked: Instant,
    focused: bool,
    query: String,
    menu: bool,
    at_edge: Option<Instant>,
    away: Option<Instant>,
    launching: Option<(String, Instant)>,
    press: Option<(usize, i32, i32)>,
    drag: Option<(String, i32, i32)>,

    last_frame: Instant,
    looked: Instant,
    pictured: Instant,
    behind: Option<(Picture, Picture, (f32, f32))>,
    /// Whether Windows can leave the dock out of pictures of the screen; from Windows 10 2004
    can_hide: bool,
    /// Where windows were when last looked at, and whether they have changed since the glass was pictured
    placed: Vec<(isize, [i32; 4], bool)>,
    stale: bool,
    dirty: bool,
    room: i32,
    room_bottom: i32,
}

thread_local!(static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) });

const HOTKEY: i32 = 1;
const TICK: usize = 1;

impl Dock {
    fn icon(&self) -> f32 {
        self.config.icon_size * self.scale
    }

    fn cell(&self) -> f32 {
        self.icon() + 10.0 * self.scale
    }

    fn pill_height(&self) -> f32 {
        self.icon() + 24.0 * self.scale
    }

    fn margin(&self) -> f32 {
        8.0 * self.scale
    }

    fn pad(&self) -> f32 {
        8.0 * self.scale
    }

    fn slot(&self, i: usize) -> f32 {
        if self.items[i].kind == Kind::Divider { 17.0 * self.scale } else { self.cell() }
    }

    fn row(&self) -> f32 {
        (0..self.items.len()).map(|i| self.slot(i)).sum::<f32>().max(self.cell() * 2.0)
    }

    fn row_left(&self) -> f32 {
        (self.sheet.w as f32 - self.row()) / 2.0
    }

    fn slot_at(&self, at: f32) -> Option<usize> {
        let mut x = 0.0;
        (0..self.items.len()).find(|i| {
            let from = x;
            x += self.slot(*i);
            at >= from && at < x
        })
    }

    fn hot(&self) -> Option<usize> {
        if !self.open || !(self.hovering || self.keys || self.menu) || self.drag.is_some() {
            return None;
        }
        self.slot_at(self.cursor).filter(|i| self.items[*i].kind != Kind::Divider)
    }

    fn geometry(&self) -> Geometry {
        let reach = self.cell() * 2.6;
        let gain = (self.config.magnification.clamp(1.0, 2.5) - 1.0) * self.mag;
        let (mut base, mut x, mut anchor) = (0.0, 0.0, self.cursor);
        let (mut centres, mut scales) = (Vec::new(), Vec::new());
        for i in 0..self.items.len() {
            let w = self.slot(i);
            let d = (self.cursor - (base + w / 2.0)).abs();
            let s = if self.items[i].kind == Kind::Divider || d >= reach { 1.0 } else { 1.0 + gain * (d / reach * std::f32::consts::FRAC_PI_2).cos().powi(2) };
            if self.cursor >= base {
                anchor = x + ((self.cursor - base) / w).min(1.0) * w * s + (self.cursor - base - w).max(0.0);
            }
            centres.push(x + w * s / 2.0);
            scales.push(s);
            base += w;
            x += w * s;
        }
        Geometry { left: self.row_left() + self.cursor - anchor, width: x.max(self.row()), centres, scales }
    }

    fn height_wanted(config: &Config, scale: f32) -> i32 {
        ((config.icon_size * config.magnification.max(1.0) + 24.0 + 8.0 + 120.0) * scale) as i32
    }

    fn live(&self) -> bool {
        self.config.glass && self.config.live_glass && self.can_hide
    }

    fn hide_from_pictures(&self, yes: bool) {
        unsafe {
            let _ = SetWindowDisplayAffinity(self.hwnd, if yes { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
        }
    }

    /// Finds the screen and makes the window fit it
    fn place(&mut self) {
        self.hide_from_pictures(self.live());
        unsafe {
            let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return;
            }
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            if dx as f32 / 96.0 != self.scale {
                self.scale = dx as f32 / 96.0;
                self.icons.clear();
            }
            self.screen = info.rcMonitor;
            self.make_room();
            let _ = GetMonitorInfoW(monitor, &mut info);
            self.work = info.rcWork;
            if self.room > 0 {
                self.work.bottom = self.room_bottom; // which leaves out the room made for the dock itself
            }
            let w = (self.work.right - self.work.left).min((1700.0 * self.scale) as i32);
            let h = Self::height_wanted(&self.config, self.scale);
            let x = (self.work.left + self.work.right - w) / 2;
            self.at = RECT { left: x, top: self.work.bottom - h, right: x + w, bottom: self.work.bottom };
            if self.sheet.w != w as usize || self.sheet.h != h as usize {
                if let Ok(s) = Sheet::new(w as usize, h as usize) {
                    self.sheet = s;
                }
            }
            self.behind = None;
            self.dirty = true;
        }
    }

    /// An always shown dock is an "app bar", which windows are kept off, like the taskbar
    fn make_room(&mut self) {
        let want = if self.config.stay == Stay::Always { (self.pill_height() + self.margin() * 2.0) as i32 } else { 0 };
        if want == self.room {
            return;
        }
        unsafe {
            let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, uEdge: ABE_BOTTOM, ..Default::default() };
            if self.room > 0 {
                SHAppBarMessage(ABM_REMOVE, &mut bar);
            }
            self.room = 0;
            if want > 0 && SHAppBarMessage(ABM_NEW, &mut bar) != 0 {
                bar.rc = self.screen;
                bar.rc.top = bar.rc.bottom - want;
                SHAppBarMessage(ABM_QUERYPOS, &mut bar);
                bar.rc.top = bar.rc.bottom - want;
                SHAppBarMessage(ABM_SETPOS, &mut bar);
                self.room = want;
                self.room_bottom = bar.rc.bottom;
            }
        }
    }

    fn refresh_items(&mut self) {
        self.dirty = true;
        if !self.query.trim().is_empty() {
            self.items = self.found();
            return;
        }
        let mut items: Vec<Item> = Vec::new();
        for app in &self.pins {
            items.push(Item { kind: Kind::App, app: app.clone(), windows: Vec::new(), pinned: true });
        }
        let pinned = items.len();
        for w in &self.windows {
            if let Some(i) = items.iter_mut().find(|i| desktop::same(&i.app.program, &w.program)) {
                i.windows.push(w.clone());
                continue;
            }
            // Named as it is in the Start menu, if it's there
            let known = self.installed.iter().find(|a| desktop::same(&a.program, &w.program));
            let app = known.cloned().unwrap_or_else(|| desktop::app_from(&w.path));
            let app = App { program: w.program.clone(), ..app };
            items.push(Item { kind: Kind::App, app, windows: vec![w.clone()], pinned: false });
        }
        if pinned > 0 && items.len() > pinned {
            items.insert(pinned, Item::plain(Kind::Divider, ""));
        }
        if self.config.recycle_bin {
            if !items.is_empty() {
                items.push(Item::plain(Kind::Divider, ""));
            }
            items.push(Item::plain(Kind::Bin, "Recycle Bin"));
        }
        self.items = items;
    }

    fn found(&self) -> Vec<Item> {
        let wanted = self.query.trim().to_lowercase();
        let mut found: Vec<(u32, Item)> = Vec::new();
        let mut consider = |app: &App, pinned: bool| {
            let windows: Vec<Window> = self.windows.iter().filter(|w| desktop::same(&w.program, &app.program)).cloned().collect();
            let titled = wanted.len() > 1 && windows.iter().any(|w| w.title.to_lowercase().contains(&wanted));
            let score = search::score(&app.name, &wanted).max(if titled { 55 } else { 0 });
            if score > 0 && !found.iter().any(|(_, i)| i.app.name.eq_ignore_ascii_case(&app.name)) {
                found.push((score + if windows.is_empty() { 0 } else { 5 }, Item { kind: Kind::App, app: app.clone(), windows, pinned }));
            }
        };
        self.pins.iter().for_each(|a| consider(a, true));
        self.installed.iter().for_each(|a| consider(a, false));
        found.sort_by_key(|(s, i)| (u32::MAX - s, i.app.name.to_lowercase()));
        let mut items: Vec<Item> = Vec::new();
        if let Some(a) = search::answer(&self.query) {
            items.push(Item::plain(Kind::Answer(a.clone()), &format!("{a}  \u{2014}  Enter copies it")));
        }
        items.extend(found.into_iter().take(7).map(|(_, i)| i));
        let q = self.query.trim();
        items.push(Item::plain(Kind::Web(q.into()), &format!("Search the web for \u{201c}{q}\u{201d}")));
        items
    }

    fn picture_of(&mut self, item: &Item) -> Option<Rc<Picture>> {
        let key = match &item.kind {
            Kind::App => item.app.path.clone(),
            Kind::Bin => format!("|bin{}", self.bin_full),
            _ => return None,
        };
        if let Some(p) = self.icons.get(&key) {
            return p.clone();
        }
        let size = (self.icon() * self.config.magnification.max(1.0)).ceil() as usize;
        let full = self.bin_full;
        let raw = if item.kind == Kind::Bin { desktop::bin(full) } else { desktop::icon(&key, 256).or_else(|| desktop::icon(&item.app.program, 256)) };
        let p = raw.map(|p| Rc::new(p.fitted(size)));
        self.icons.insert(key, p.clone());
        p
    }

    fn save_pins(&mut self) {
        self.config.pinned = self.pins.iter().map(|a| Pin { name: a.name.clone(), path: a.path.clone() }).collect();
        self.config.save();
        self.refresh_items();
    }

    /// Where the dock itself is in its window, at rest
    fn resting_area(&self) -> Rect {
        let h = self.pill_height();
        Rect::new(self.row_left() - self.pad(), self.sheet.h as f32 - self.margin() - h, self.row() + self.pad() * 2.0, h)
    }

    fn show(&mut self) {
        if !self.open {
            self.open = true;
            self.behind = None;
            self.dirty = true;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    fn end_keys(&mut self) {
        if self.keys {
            self.keys = false;
            self.take_focus(false);
            self.query.clear();
            self.refresh_items();
        }
    }

    /// Clicking the dock never takes focus from the window in use, but search has to
    fn take_focus(&self, yes: bool) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let no = WS_EX_NOACTIVATE.0 as isize;
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if yes { style & !no } else { style | no });
        }
    }

    fn select(&mut self, i: usize) {
        self.cursor = (0..i.min(self.items.len())).map(|n| self.slot(n)).sum::<f32>() + self.slot(i.min(self.items.len() - 1)) / 2.0;
        self.dirty = true;
    }

    fn step(&mut self, by: isize) {
        let n = self.items.len() as isize;
        let from = self.hot().map(|i| i as isize).unwrap_or(if by > 0 { -1 } else { n });
        for k in 1..=n {
            let i = (from + by * k).rem_euclid(n) as usize;
            if self.items[i].kind != Kind::Divider {
                return self.select(i);
            }
        }
    }

    fn activate(&mut self, i: usize, new: bool) {
        let Some(item) = self.items.get(i).cloned() else { return };
        match &item.kind {
            Kind::Divider => return,
            Kind::Bin => desktop::open("shell:RecycleBinFolder"),
            Kind::Answer(a) => desktop::copy(self.hwnd, a),
            Kind::Web(q) => {
                let q: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                desktop::open(&format!("https://duckduckgo.com/?q={q}"));
            }
            Kind::App if !item.windows.is_empty() && !new => {
                let wanted = self.query.trim().to_lowercase();
                let titled = item.windows.iter().find(|w| wanted.len() > 1 && w.title.to_lowercase().contains(&wanted));
                let active = item.windows.iter().position(|w| w.handle == self.front);
                match (titled, active) {
                    (Some(w), _) => desktop::go_to(w),
                    // As on the taskbar, clicking the app you are in puts its only window away
                    (_, Some(0)) if item.windows.len() == 1 && !self.keys => unsafe {
                        let _ = ShowWindow(item.windows[0].hwnd(), SW_MINIMIZE);
                    },
                    (_, at) => desktop::go_to(&item.windows[at.map_or(0, |a| a + 1) % item.windows.len()]),
                }
            }
            Kind::App => {
                desktop::open(&item.app.path);
                self.launching = Some((item.app.path.clone(), Instant::now()));
            }
        }
        self.end_keys();
        self.dirty = true;
    }

    fn menu_for(&self, i: Option<usize>) -> Vec<(String, bool, Act)> {
        let gap = || (String::new(), false, Act::Nothing);
        let item = i.and_then(|i| self.items.get(i));
        let mut m = Vec::new();
        match item.map(|i| (&i.kind, i)) {
            Some((Kind::App, item)) => {
                for w in item.windows.iter().take(12) {
                    m.push((w.title.chars().take(60).collect(), w.handle == self.front, Act::Go(w.clone())));
                }
                if !m.is_empty() {
                    m.push(gap());
                }
                m.push((if item.windows.is_empty() { "Open" } else { "New Window" }.into(), false, Act::Open(item.app.path.clone())));
                m.push(if item.pinned { ("Remove from Dock".into(), false, Act::Unpin(item.app.path.clone())) } else { ("Keep in Dock".into(), false, Act::Pin(item.app.clone())) });
                if !item.windows.is_empty() {
                    m.push(gap());
                    let n = item.windows.len();
                    m.push((if n > 1 { format!("Quit ({n} windows)") } else { "Quit".into() }, false, Act::Quit(item.windows.clone())));
                }
            }
            Some((Kind::Bin, _)) => {
                m.push(("Open".into(), false, Act::Open("shell:RecycleBinFolder".into())));
                if self.bin_full {
                    m.push(("Empty Recycle Bin\u{2026}".into(), false, Act::EmptyBin));
                }
            }
            Some((Kind::Answer(_) | Kind::Web(_), _)) => {}
            _ => {
                let c = &self.config;
                m.push(("Search\tCtrl+Alt+D".into(), false, Act::Search));
                m.push(gap());
                m.push(("Stay out until a window is in the way".into(), c.stay == Stay::Dodge, Act::Set(|c| c.stay = Stay::Dodge)));
                m.push(("Always stay out".into(), c.stay == Stay::Always, Act::Set(|c| c.stay = Stay::Always)));
                m.push(("Hide until I reach for it".into(), c.stay == Stay::Hide, Act::Set(|c| c.stay = Stay::Hide)));
                m.push(gap());
                m.push(("Liquid Glass".into(), c.glass, Act::Set(|c| (c.glass, c.opacity) = (true, 0.25))));
                if c.glass && self.can_hide {
                    m.push(("Live Glass (hides the dock from screen sharing)".into(), c.live_glass, Act::Set(|c| c.live_glass = !c.live_glass)));
                }
                m.push(("See-Through".into(), !c.glass && c.opacity < 1.0, Act::Set(|c| (c.glass, c.opacity) = (false, 0.65))));
                m.push(("Solid".into(), !c.glass && c.opacity >= 1.0, Act::Set(|c| (c.glass, c.opacity) = (false, 1.0))));
                m.push(gap());
                m.push(("Bigger".into(), false, Act::Set(|c| c.icon_size = (c.icon_size + 6.0).min(96.0))));
                m.push(("Smaller".into(), false, Act::Set(|c| c.icon_size = (c.icon_size - 6.0).max(28.0))));
                m.push(("Magnify".into(), c.magnification > 1.0, Act::Set(|c| c.magnification = if c.magnification > 1.0 { 1.0 } else { 1.6 })));
                m.push(gap());
                m.push(("Show the Recycle Bin".into(), c.recycle_bin, Act::Set(|c| c.recycle_bin = !c.recycle_bin)));
                let login = desktop::starts_at_login();
                m.push(("Start with Windows".into(), login, Act::Login(!login)));
                m.push(gap());
                m.push(("Quit lowdock".into(), false, Act::Leave));
            }
        }
        m
    }

    fn perform(&mut self, act: Act) {
        match act {
            Act::Go(w) => desktop::go_to(&w),
            Act::Open(p) => {
                desktop::open(&p);
                self.launching = Some((p, Instant::now()));
            }
            Act::Pin(a) => {
                self.pins.push(a);
                self.save_pins();
            }
            Act::Unpin(p) => {
                self.pins.retain(|a| a.path != p);
                self.save_pins();
            }
            Act::Quit(all) => all.iter().for_each(|w| unsafe {
                let _ = PostMessageW(Some(w.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0));
            }),
            Act::EmptyBin => unsafe {
                let _ = SHEmptyRecycleBinW(None, None, 0); // asks first
            },
            Act::Set(f) => {
                f(&mut self.config);
                self.config.save();
                self.icons.clear();
                self.place();
                self.refresh_items();
            }
            Act::Login(yes) => desktop::start_at_login(yes),
            Act::Leave => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            Act::Search | Act::Nothing => {}
        }
    }

    /// What has changed on the desktop, a few times a second
    fn look(&mut self) {
        self.looked = Instant::now();
        self.front = unsafe { GetForegroundWindow() }.0 as isize;
        if let Some(all) = self.finding.as_ref().and_then(|f| f.try_recv().ok()) {
            self.installed = all;
            self.finding = None;
            self.refresh_items();
        }
        let now = desktop::windows(&self.windows);
        if now != self.windows {
            self.windows = now;
            if self.query.is_empty() && self.drag.is_none() {
                self.refresh_items();
            }
        }
        let placed = desktop::placed(&self.windows);
        if placed != self.placed {
            self.placed = placed;
            self.stale = true;
        }
        let full = desktop::bin_count() > 0;
        let theme = desktop::theme();
        if full != self.bin_full || theme != self.raw_tint {
            (self.bin_full, self.raw_tint) = (full, theme);
            self.dirty = true;
        }

        let r = self.resting_area();
        let area = RECT {
            left: self.at.left + r.x as i32,
            top: self.at.top + r.y as i32,
            right: self.at.left + (r.x + r.w) as i32,
            bottom: self.at.top + (r.y + r.h) as i32,
        };
        let (over, covered) = desktop::in_the_way(&self.windows, &area, &self.screen);
        let busy = self.hovering || self.keys || self.menu || self.drag.is_some() || self.at_edge.is_some();
        let wanted = !covered && (self.config.stay == Stay::Always || self.config.stay == Stay::Dodge && !over);
        if wanted || self.keys || self.menu {
            self.away = None;
            self.show();
        } else if self.open && !busy {
            // A moment's grace, as when passing over the edge
            let since = *self.away.get_or_insert_with(Instant::now);
            let launching = self.launching.as_ref().is_some_and(|l| l.1.elapsed() < Duration::from_millis(600));
            if since.elapsed() > Duration::from_millis(250) && !launching {
                self.open = false;
                self.dirty = true;
            }
        } else {
            self.away = None;
        }
        if covered {
            self.at_edge = None;
        }
    }

    fn follow_pointer(&mut self) {
        let mut p = POINT::default();
        if self.menu || unsafe { GetCursorPos(&mut p) }.is_err() {
            return;
        }
        let (x, y) = ((p.x - self.at.left) as f32, (p.y - self.at.top) as f32);
        let mut area = self.resting_area();
        // Reaching the edge of the screen brings it out, after a short rest
        let edge = p.y >= self.screen.bottom - 2 && x >= area.x && x < area.x + area.w;
        if edge && !self.open {
            if self.at_edge.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(100) {
                self.show();
            }
        } else if !edge {
            self.at_edge = None;
        }
        if self.hovering {
            let more = self.icon() * (self.config.magnification.max(1.0) - 1.0);
            area = Rect::new(area.x, area.y - more, area.w, area.h + more);
        }
        area.h += self.margin(); // down to the edge
        // Another window may be on top
        let mine = |h: HWND| h == self.hwnd;
        let over = self.open && (edge || area.holds(x, y)) && (self.hovering || edge || mine(unsafe { WindowFromPoint(p) }));
        let cursor = x - self.row_left();
        if over != self.hovering {
            self.hovering = over;
            self.dirty = true;
        }
        if over && !self.keys && (cursor - self.cursor).abs() > 0.4 {
            self.cursor = cursor;
            self.dirty = true;
        }
        if let Some((_, dx, dy)) = &mut self.drag {
            (*dx, *dy) = (x as i32, y as i32);
            self.dirty = true;
            self.reorder(x);
        }
    }

    fn reorder(&mut self, x: f32) {
        let Some((path, ..)) = &self.drag else { return };
        let to = (((x - self.row_left()) / self.cell()).floor().max(0.0) as usize).min(self.pins.len().saturating_sub(1));
        if let Some(from) = self.pins.iter().position(|a| a.path == *path)
            && from != to
        {
            let a = self.pins.remove(from);
            self.pins.insert(to, a);
            self.refresh_items();
        }
    }

    fn tick(&mut self) {
        let step = self.last_frame.elapsed().as_secs_f32().min(0.1);
        self.last_frame = Instant::now();
        self.follow_pointer();
        if self.looked.elapsed() > Duration::from_millis(if self.open { 250 } else { 180 }) {
            self.look();
        }
        if self.keys {
            let now = unsafe { GetFocus() } == self.hwnd;
            if !now && (self.focused || self.asked.elapsed() > Duration::from_secs(1)) {
                self.end_keys();
            }
            self.focused |= now;
        }

        let toward = |v: f32, to: f32, speed: f32| if (to - v).abs() < 0.004 { to } else { v + (to - v) * (1.0 - (-speed * step).exp()) };
        let on = self.open && (self.hovering || self.keys || self.menu) && self.drag.is_none();
        let (mag, slide) = (toward(self.mag, on as u8 as f32, 18.0), toward(self.slide, self.open as u8 as f32, 14.0));
        if (mag, slide) != (self.mag, self.slide) {
            (self.mag, self.slide) = (mag, slide);
            self.dirty = true;
        }
        if let Some((_, since)) = &self.launching {
            self.dirty = true;
            if since.elapsed() > Duration::from_millis(900) {
                self.launching = None;
            }
        }
        if self.slide > 0.0 {
            let wait = if self.live() || self.behind.is_none() { 33 } else { 300 };
            if self.config.glass && self.pictured.elapsed() > Duration::from_millis(wait) && (self.live() || self.behind.is_none() || self.stale && self.can_hide) {
                self.look_behind();
            }
            if self.dirty {
                self.draw();
            }
        } else if self.dirty {
            self.dirty = false;
            self.behind = None;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        let next = if self.slide > 0.0 { 15 } else { 50 };
        unsafe {
            SetTimer(Some(self.hwnd), TICK, next, None);
        }
    }

    fn look_behind(&mut self) {
        self.pictured = Instant::now();
        self.stale = false;
        let busy = self.hot().is_some() || self.keys;
        let g = self.geometry();
        let pill = Rect::new(g.left - self.pad(), self.resting_area().y, g.width + self.pad() * 2.0, self.pill_height());
        let mut r = pill.grown(40.0 * self.scale);
        if busy {
            r = r.joined(&Rect::new(r.x - 80.0 * self.scale, 0.0, r.w + 160.0 * self.scale, self.sheet.h as f32));
        }
        if !self.live() {
            // A picture that is kept has to do for names, search and a wider dock too
            r = Rect::new(0.0, 0.0, self.sheet.w as f32, self.sheet.h as f32);
        }
        let x = r.x.max(0.0).floor();
        let r = Rect::new(x, r.y.max(0.0).floor(), (r.x + r.w).min(self.sheet.w as f32) - x, self.sheet.h as f32 - r.y.max(0.0).floor());
        let on_screen = Rect::new(r.x + self.at.left as f32, r.y + self.at.top as f32, r.w, r.h);
        // Out of sight of pictures only for as long as this one takes
        let step_aside = !self.live() && self.can_hide;
        if step_aside {
            self.hide_from_pictures(true);
            desktop::wait_for_screen();
        }
        let picture = desktop::behind(&mut self.capture, &on_screen);
        if step_aside {
            self.hide_from_pictures(false);
        }
        if let Some(p) = picture {
            let half = p.halved();
            // Nothing to draw again if nothing behind has changed
            if self.behind.as_ref().is_some_and(|b| b.0.px == half.px && b.2 == (r.x, r.y)) {
                return;
            }
            let soft = half.blurred((2.0 * self.scale).round().max(1.0) as usize);
            self.behind = Some((half, soft, (r.x, r.y)));
            self.dirty = true;
        }
    }

    fn draw(&mut self) {
        self.dirty = false;
        let s = self.scale;
        let (light, accent) = self.raw_tint;
        let accent = Colour::hex(accent);
        let (surface, text, muted) = if light { (Colour::hex(0xf5f5f7), Colour::hex(0x1d1d1f), Colour::hex(0x6e6e73)) } else { (Colour::hex(0x18181c), Colour::hex(0xf2f2f4), Colour::hex(0xa0a0a8)) };
        let g = self.geometry();
        let hot = self.hot();
        let (icon, pad, pill_h) = (self.icon(), self.pad(), self.pill_height());
        let down = (1.0 - self.slide) * (pill_h + self.margin() + 32.0 * s); // its shadow goes too
        let pill = Rect::new(g.left - pad, self.resting_area().y + down, g.width + pad * 2.0, pill_h);
        let foot = pill.y + pill.h - 14.0 * s;

        let pictures: Vec<Option<Rc<Picture>>> = self.items.clone().iter().map(|i| self.picture_of(i)).collect();
        let label = hot.map(|i| (self.words.get(&self.items[i].app.name, 13.0 * s, 400), g.left + g.centres[i], foot - icon * g.scales[i] - 10.0 * s));
        let hint = self.query.is_empty();
        let field = self.keys.then(|| self.words.get(if hint { "Type to search" } else { &self.query }, 16.0 * s, 400));
        let symbols: Vec<Option<Rc<Picture>>> = self.items.iter().map(|i| i.kind.clone()).collect::<Vec<_>>().iter().map(|k| match k {
            Kind::Answer(_) => Some(self.words.get("=", icon * 0.9, 600)),
            Kind::Web(_) => Some(self.words.get("?", icon * 0.7, 600)),
            _ => None,
        }).collect();

        let behind = self.behind.take();
        let (w, h) = (self.sheet.w, self.sheet.h);
        let (glass, opacity) = (self.config.glass && behind.is_some(), self.config.opacity.clamp(0.0, 1.0));
        let mut c = Canvas { w, h, px: self.sheet.pixels() };
        c.clear();
        let slab = |c: &mut Canvas, r: Rect, radius: f32, amount: f32| match &behind {
            Some((sharp, soft, from)) if glass => c.glass(r, radius, sharp, soft, *from, surface, amount, s),
            _ => {
                c.shadow(r, radius, 18.0 * s);
                c.round(r, radius, surface.alpha(amount));
                c.outline(r, radius, 1.0, muted.alpha(0.35));
            }
        };
        slab(&mut c, pill, 22.0 * s, if glass || !self.config.glass { opacity } else { 0.8 });

        for (i, item) in self.items.iter().enumerate() {
            let x = g.left + g.centres[i];
            if item.kind == Kind::Divider {
                c.round(Rect::new(x - 0.5 * s, foot - icon, s.max(1.0), icon), 0.0, text.alpha(0.3));
                continue;
            }
            let size = icon * g.scales[i];
            let bounce = self.launching.as_ref().filter(|l| l.0 == item.app.path).map_or(0.0, |l| (l.1.elapsed().as_secs_f32() / 0.45 * std::f32::consts::PI).sin().abs() * 22.0 * s);
            let mut at = Rect::new(x - size / 2.0, foot - size - bounce, size, size);
            let dragged = self.drag.as_ref().filter(|d| d.0 == item.app.path && item.pinned);
            if let Some((_, dx, dy)) = dragged {
                (at.x, at.y) = (*dx as f32 - size / 2.0, (*dy as f32 - size / 2.0).min(foot - size));
            }
            if self.keys && hot == Some(i) {
                let ring = at.grown(6.0 * s);
                c.round(ring, 14.0 * s, text.alpha(0.16));
                c.outline(ring, 14.0 * s, 1.5 * s, accent.alpha(0.9));
            }
            match (&pictures[i], &symbols[i]) {
                (Some(p), _) => c.picture(p, at, if dragged.is_some() { 0.85 } else { 1.0 }),
                (None, Some(ink)) => {
                    c.round(at.grown(-3.0 * s), size * 0.24, accent);
                    c.ink(ink, at.x + (size - ink.w as f32) / 2.0, at.y + (size - ink.h as f32) / 2.0, Colour::hex(0xffffff));
                }
                _ => c.round(at.grown(-3.0 * s), size * 0.24, muted.alpha(0.5)),
            }
            if !item.windows.is_empty() {
                let active = item.windows.iter().any(|w| w.handle == self.front);
                let wide = if active { 14.0 } else { 4.0 } * s;
                c.round(Rect::new(x - wide / 2.0, foot + 5.0 * s, wide, 4.0 * s), 2.0 * s, if active { accent } else { text.alpha(0.75) });
            }
        }

        if let Some((ink, x, y)) = label {
            let (lw, lh) = (ink.w as f32 + 24.0 * s, 30.0 * s);
            let r = Rect::new((x - lw / 2.0).clamp(0.0, (w as f32 - lw).max(0.0)), y - lh + down, lw, lh);
            slab(&mut c, r, 15.0 * s, 0.74);
            c.ink(&ink, r.x + 12.0 * s, r.y + (lh - ink.h as f32) / 2.0, text);
        }
        if let Some(ink) = field {
            let (fw, fh) = ((ink.w as f32 + 40.0 * s).max(180.0 * s), 38.0 * s);
            let r = Rect::new((w as f32 - fw) / 2.0, foot - icon * self.config.magnification.max(1.0) - 54.0 * s - fh, fw, fh);
            slab(&mut c, r, 19.0 * s, 0.76);
            let x = r.x + (fw - ink.w as f32) / 2.0;
            c.ink(&ink, x, r.y + (fh - ink.h as f32) / 2.0, if hint { muted } else { text });
            let caret = if hint { x - 4.0 * s } else { x + ink.w as f32 + 2.0 * s };
            c.round(Rect::new(caret, r.y + 10.0 * s, 1.5 * s, fh - 20.0 * s), 0.0, accent);
        }
        self.behind = behind;

        unsafe {
            let size = SIZE { cx: w as i32, cy: h as i32 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(self.hwnd, None, Some(&POINT { x: self.at.left, y: self.at.top }), Some(&size), Some(self.sheet.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    fn typed(&mut self, c: char) {
        match c {
            '\u{8}' => {
                self.query.pop();
            }
            c if !c.is_control() && self.query.chars().count() < 80 => self.query.push(c),
            _ => return,
        }
        self.refresh_items();
        self.select(0);
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        match k {
            VK_LEFT => self.step(-1),
            VK_RIGHT => self.step(1),
            VK_TAB => self.step(if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 { -1 } else { 1 }),
            VK_RETURN => {
                if let Some(i) = self.hot() {
                    self.activate(i, unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0);
                }
            }
            VK_ESCAPE if !self.query.is_empty() => {
                self.query.clear();
                self.refresh_items();
                self.select(0);
            }
            VK_ESCAPE => self.end_keys(),
            _ => {}
        }
    }

    fn start_keys(&mut self) {
        self.look();
        self.show();
        self.keys = true;
        (self.asked, self.focused) = (Instant::now(), false);
        self.take_focus(true);
        let front = self.items.iter().position(|i| i.windows.iter().any(|w| w.handle == self.front));
        self.select(front.unwrap_or(0));
    }
}

fn with<R>(f: impl FnOnce(&mut Dock) -> R) -> Option<R> {
    // Windows calls back in while the dock is busy with something it asked for; those can wait
    DOCK.with(|d| d.try_borrow_mut().ok().and_then(|mut d| d.as_mut().map(f)))
}

/// Search needs the keyboard, which means being the window in front
fn toggle_keys(hwnd: HWND) {
    if with(|d| d.keys).unwrap_or(false) {
        with(Dock::end_keys);
        return;
    }
    with(Dock::start_keys);
    unsafe {
        if !SetForegroundWindow(hwnd).as_bool() || GetForegroundWindow() != hwnd {
            // Windows gives focus to whoever had the last input, so have some: a mouse that didn't move
            let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
            SendInput(&[nothing], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(hwnd);
        }
        let _ = SetFocus(Some(hwnd));
    }
}

fn menu(hwnd: HWND) {
    let Some(rows) = with(|d| {
        d.menu = true;
        d.menu_for(d.hot())
    }) else {
        return;
    };
    let act = unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        for (i, (text, on, _)) in rows.iter().enumerate() {
            let flags = if text.is_empty() { MF_SEPARATOR } else if *on { MF_STRING | MF_CHECKED } else { MF_STRING };
            let _ = AppendMenuW(m, flags, i + 1, PCWSTR(wide(&text.replace('&', "&&")).as_ptr()));
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let before = GetForegroundWindow();
        let _ = SetForegroundWindow(hwnd); // or the menu doesn't close when clicking away
        let n = TrackPopupMenu(m, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_CENTERALIGN, p.x, p.y - 20, None, hwnd, None);
        let _ = DestroyMenu(m);
        if GetForegroundWindow() == hwnd {
            let _ = SetForegroundWindow(before);
        }
        rows.into_iter().nth((n.0 as usize).wrapping_sub(1)).map(|r| r.2)
    };
    with(|d| (d.menu, d.dirty) = (false, true));
    match act {
        Some(Act::Search) => toggle_keys(hwnd),
        Some(Act::Leave) => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        Some(a) => {
            with(|d| d.perform(a));
        }
        None => {}
    }
}

unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
    match message {
        WM_TIMER => {
            with(Dock::tick);
        }
        WM_LBUTTONDOWN => {
            let _ = unsafe { SetCapture(hwnd) };
            with(|d| d.press = d.hot().map(|i| (i, x, y)));
        }
        WM_MOUSEMOVE => {
            with(|d| {
                if let Some((i, px, py)) = d.press
                    && d.drag.is_none()
                    && (x - px).abs().max((y - py).abs()) > (10.0 * d.scale) as i32
                    && let Some(item) = d.items.get(i).filter(|i| i.pinned && d.query.is_empty())
                {
                    d.drag = Some((item.app.path.clone(), x, y));
                }
            });
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            with(|d| {
                let press = d.press.take();
                if let Some((path, _, dy)) = d.drag.take() {
                    // Dropped well away from the dock, it comes off
                    if (dy as f32) < d.resting_area().y - d.pill_height() {
                        d.pins.retain(|a| a.path != path);
                    }
                    d.save_pins();
                } else if let Some((i, ..)) = press
                    && d.hot() == Some(i)
                {
                    d.activate(i, false);
                }
            });
        }
        WM_MBUTTONUP => {
            with(|d| d.hot().map(|i| d.activate(i, true)));
        }
        WM_RBUTTONUP => menu(hwnd),
        WM_MOUSEWHEEL => {
            // Through the app's windows
            let by = if (w.0 >> 16) as i16 > 0 { -1 } else { 1 };
            with(|d| {
                if let Some(item) = d.hot().and_then(|i| d.items.get(i)).filter(|i| !i.windows.is_empty()) {
                    let n = item.windows.len() as isize;
                    let at = item.windows.iter().position(|w| w.handle == d.front).map_or(if by > 0 { -1 } else { 0 }, |a| a as isize);
                    desktop::go_to(&item.windows[(at + by).rem_euclid(n) as usize]);
                }
            });
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_HOTKEY => toggle_keys(hwnd),
        WM_CHAR => {
            with(|d| d.keys.then(|| char::from_u32(w.0 as u32).map(|c| d.typed(c))));
        }
        WM_KEYDOWN => {
            with(|d| d.keys.then(|| d.key(VIRTUAL_KEY(w.0 as u16))));
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            with(Dock::place);
        }
        WM_DESTROY => {
            with(|d| {
                d.config.stay = Stay::Hide; // gives back the room it made
                d.make_room();
            });
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _one = CreateMutexW(None, true, w!("lowdock"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }

        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance.into(), lpszClassName: w!("lowdock"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("lowdock"), w!("lowdock"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None)?;
        let can_hide = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok();
        let _ = RegisterHotKey(Some(hwnd), HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'D' as u32);

        // The Start menu can take seconds to read
        let (send, finding) = channel();
        std::thread::spawn(move || {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = send.send(desktop::installed());
        });

        let config = Config::load();
        let pins = config.pinned.iter().map(|p| App { name: p.name.clone(), ..desktop::app_from(&p.path) }).collect();
        let now = Instant::now();
        let mut dock = Dock {
            hwnd,
            config,
            scale: 1.0,
            screen: RECT::default(),
            work: RECT::default(),
            at: RECT::default(),
            sheet: Sheet::new(1, 1)?,
            capture: None,
            words: Words::default(),
            icons: HashMap::new(),
            raw_tint: desktop::theme(),
            pins,
            installed: Vec::new(),
            finding: Some(finding),
            windows: Vec::new(),
            items: Vec::new(),
            front: 0,
            bin_full: false,
            open: false,
            slide: 0.0,
            mag: 0.0,
            cursor: 0.0,
            hovering: false,
            keys: false,
            query: String::new(),
            menu: false,
            at_edge: None,
            away: None,
            launching: None,
            press: None,
            drag: None,
            last_frame: now,
            looked: now,
            pictured: now,
            behind: None,
            can_hide,
            placed: Vec::new(),
            stale: false,
            dirty: true,
            room: 0,
            room_bottom: 0,
            asked: now,
            focused: false,
        };
        dock.place();
        dock.refresh_items();
        dock.look();
        dock.tick();
        DOCK.with(|d| *d.borrow_mut() = Some(dock));

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        Ok(())
    }
}
