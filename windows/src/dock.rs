//! The dock: what is on it, how it is laid out, and what the pointer and the keyboard do.
//!
//! It is laid out as if at the bottom, `x` along the screen's edge and `y` towards it. On the left or
//! right, `to_window` turns that onto its side.

use crate::{
    canvas::{Colour, Picture, Rect},
    config::{self, Config, PRESETS, Pin},
    desktop::{self, App, File, Sheet, Window, Words},
    media::{self, Media, Playing},
    search,
    sound::{self, Sounds},
    status::Status,
    taskbar::{self, Taskbar},
    tray::{self, Tray},
    view::{Do, Geometry, Hits, Slide},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::*, Ole::*, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    App,
    Divider,
    Search,
    Media,
    Folder,
    Drive,
    Bin,
    Answer(String),
    Web(String),
    /// One that was searched for; its path is the app's
    File,
    /// A timer that could be started, in seconds
    Timer(u32),
    /// The one that is running
    Countdown,
    /// One of search::ACTIONS
    Do(usize),
}

#[derive(Clone, Copy)]
pub struct Countdown {
    ends: Instant,
    pub length: u32,
    told: bool,
}

impl Countdown {
    pub fn left(&self) -> f32 {
        self.ends.saturating_duration_since(Instant::now()).as_secs_f32()
    }
}

#[derive(Clone)]
pub struct Item {
    pub kind: Kind,
    pub app: App,
    pub windows: Vec<Window>,
    pub pinned: bool,
}

impl Item {
    fn plain(kind: Kind, name: &str) -> Self {
        Self { kind, app: App { name: name.into(), ..App::default() }, windows: Vec::new(), pinned: false }
    }

    pub fn key(&self) -> String {
        if self.kind == Kind::Media { "&media".into() } else { self.app.program.clone() }
    }

    pub fn hidden(&self) -> bool {
        !self.windows.is_empty() && self.windows.iter().all(|w| unsafe { IsIconic(w.hwnd()).as_bool() })
    }
}

pub struct Row {
    pub text: String,
    pub checked: bool,
    pub swatch: Option<Colour>,
    act: Act,
}

pub enum Popup {
    None,
    Menu { rows: Vec<Row>, along: f32, chosen: Option<usize> },
    Stack { path: String, files: Vec<File>, along: f32, chosen: usize, first: usize },
    Preview { key: String, along: f32 },
}

#[derive(Clone)]
enum Act {
    Nothing,
    Add,
    Flip(fn(&mut Config) -> &mut bool),
    Colours,
    FollowTheme,
    Preset(usize),
    Look(usize),
    Settings,
    Start,
    QuickSettings,
    Notifications,
    Leave,
    OpenBin,
    AskEmpty,
    Empty,
    OpenFolder(String),
    RemoveFolder(String),
    Go(Window),
    New(Item),
    Mute(String),
    Pin(App),
    Unpin(String),
    Login(String),
    Never(String),
    Hide(Vec<Window>),
    Show(Item),
    Quit(Vec<Window>),
    Search,
    Media(u8),
    Player,
    Activate(usize),
    Copy(String),
    MoveMenu(Vec<Window>),
    /// Windows, and where each goes: see desktop::arrange
    Arrange(Vec<(Window, usize)>),
    Eject(String),
    Minute,
}

/// Pictures windows for the previews, on a thread of its own, as a stuck window would hold it up
pub struct Pictures {
    pub now: Arc<Mutex<HashMap<isize, Arc<Picture>>>>,
    want: Sender<(Vec<isize>, usize)>,
}

impl Pictures {
    fn start() -> Self {
        let now: Arc<Mutex<HashMap<isize, Arc<Picture>>>> = Arc::default();
        let (want, wanted) = channel::<(Vec<isize>, usize)>();
        let out = now.clone();
        std::thread::spawn(move || {
            let mut list = (Vec::new(), 0);
            loop {
                let wait = if list.0.is_empty() { Duration::from_secs(3600) } else { Duration::from_millis(160) };
                match wanted.recv_timeout(wait) {
                    Ok(l) => list = l,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => return,
                }
                while let Ok(l) = wanted.try_recv() {
                    list = l;
                }
                for h in &list.0 {
                    if let Some(p) = desktop::picture_window(*h, list.1) {
                        out.lock().unwrap().insert(*h, Arc::new(p));
                    }
                }
                if list.0.is_empty() {
                    out.lock().unwrap().clear();
                }
            }
        });
        Self { now, want }
    }
}

struct Panel {
    hwnd: HWND,
    sheet: Sheet,
    at: (i32, i32),
}

pub struct Dock {
    hwnd: HWND,
    pub config: Config,
    pub scale: f32,
    screen: RECT,
    /// Without the taskbar and room made for the dock itself
    pub work: RECT,
    pub at: POINT,
    pub sheet: Option<Sheet>,
    size: (f32, f32),
    capture: Option<Sheet>,
    capture_status: Option<Sheet>,
    pub words: Words,
    icons: HashMap<String, Option<Rc<Picture>>>,
    pub thumbs: HashMap<String, Option<Rc<Picture>>>,
    pub raw_theme: (bool, u32),

    pins: Vec<App>,
    installed: Vec<App>,
    finding: Option<Receiver<Vec<App>>>,
    windows: Vec<Window>,
    pub items: Vec<Item>,
    pub front: isize,
    bin_full: bool,
    used: HashMap<String, u32>,
    files: Arc<Mutex<Vec<String>>>,
    drives: Arc<Mutex<Vec<(String, String)>>>,
    /// A menu, preview or the like was open when last looked
    raised: bool,
    /// The cover the colours came from, and its hue
    pub cover: RefCell<Option<(Arc<Picture>, Option<f32>)>>,
    pub at_login: bool,
    start_apps: bool,

    media: Media,
    sounds: Sounds,
    pub pictures: Pictures,
    taskbar: Taskbar,
    tray: Option<Tray>,
    pub status: Status,
    hook: Option<HHOOK>,
    hovered: Instant,

    pub open: bool,
    pub slide: f32,
    mag: f32,
    cursor: f32,
    /// In the window
    pub pointer: (f32, f32),
    hovering: bool,
    over_popup: bool,
    rising: bool,
    pub files_over: bool,
    pub keys: bool,
    pub adding: bool,
    pub countdown: Option<Countdown>,
    /// Asked for once; restarting and the like want Enter twice
    sure: Option<usize>,
    asked: Instant,
    focused: bool,
    pub query: String,
    pub popup: Popup,
    pub popup_rect: Option<Rect>,
    pub hits: Hits,
    preview_since: Option<(String, Instant)>,
    at_edge: Option<Instant>,
    away: Option<Instant>,
    peek: Option<Instant>,
    launching: Option<(String, Instant)>,
    press: Option<(Option<usize>, f32, f32, Instant)>,
    handled: bool,
    pub drag: Option<String>,
    resize: Option<(f32, f32)>,
    pub wanting: Vec<isize>,
    wanted_at: Instant,

    panel: Option<Panel>,
    pub panel_pointer: (f32, f32),
    pub panel_hits: Hits,
    sliding: Option<Slide>,
    /// How far down the settings are scrolled
    pub scrolled: f32,
    pub hue: f32,
    pub light: f32,

    last_frame: Instant,
    looked: Instant,
    pictured: Instant,
    pub behind: Option<(Picture, Picture, (f32, f32))>,
    behind_all: bool,
    behind_new: bool,
    /// Whether Windows can leave the dock out of pictures of the screen; from Windows 10 2004
    pub can_hide: bool,
    placed: Vec<(isize, [i32; 4], bool)>,
    /// What the settings file holds, and when it was last looked at
    file: (String, Instant),
    /// The size the pictures of the icons were made for
    pictured_at: f32,
    log: (String, u32),
    stale: bool,
    pub dirty: bool,
    room: (i32, String),
}

/// The files to search have been looked up anew
static FOUND: AtomicBool = AtomicBool::new(false);
/// A drive has been put in or taken out
static PLUGGED: AtomicBool = AtomicBool::new(false);
thread_local!(static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) });

const HOTKEY: i32 = 1;
const TICK: usize = 1;

fn row(text: impl Into<String>, act: Act) -> Row {
    Row { text: text.into(), checked: false, swatch: None, act }
}

fn gap() -> Row {
    row("", Act::Nothing)
}

impl Dock {
    /// As big as asked for, or as fits: a long row on a short side of the screen has to be smaller
    pub fn icon(&self) -> f32 {
        let lines = self.items.iter().filter(|i| i.kind == Kind::Divider).count() as f32;
        let icons = (self.items.len() as f32 - lines).max(1.0);
        let room = self.length() - (self.pad() + self.margin()) * 2.0 - lines * 17.0 * self.scale;
        (self.config.icon_size * self.scale).min(room / icons - 10.0 * self.scale).max(12.0 * self.scale)
    }

    fn cell(&self) -> f32 {
        self.icon() + 10.0 * self.scale
    }

    pub fn pill_height(&self) -> f32 {
        self.icon() + 24.0 * self.scale
    }

    pub fn margin(&self) -> f32 {
        8.0 * self.scale
    }

    pub fn pad(&self) -> f32 {
        8.0 * self.scale
    }

    pub fn sideways(&self) -> bool {
        self.config.position != "bottom"
    }

    pub fn length(&self) -> f32 {
        if self.sideways() { self.size.1 } else { self.size.0 }
    }

    fn depth(&self) -> f32 {
        if self.sideways() { self.size.0 } else { self.size.1 }
    }

    pub fn to_window(&self, r: Rect) -> Rect {
        match self.config.position.as_str() {
            "left" => Rect::new(self.depth() - r.y - r.h, r.x, r.h, r.w),
            "right" => Rect::new(r.y, r.x, r.h, r.w),
            _ => r,
        }
    }

    /// A point in the window, as the dock is laid out
    fn laid(&self, (x, y): (f32, f32)) -> (f32, f32) {
        match self.config.position.as_str() {
            "left" => (y, self.depth() - x),
            "right" => (y, x),
            _ => (x, y),
        }
    }

    fn slot(&self, i: usize) -> f32 {
        if self.items[i].kind == Kind::Divider { 17.0 * self.scale } else { self.cell() }
    }

    pub fn row(&self) -> f32 {
        (0..self.items.len()).map(|i| self.slot(i)).sum::<f32>().max(self.cell() * 2.0)
    }

    pub fn row_left(&self) -> f32 {
        (self.length() - self.row()) / 2.0
    }

    fn slot_at(&self, at: f32) -> Option<usize> {
        let mut x = 0.0;
        (0..self.items.len()).find(|i| {
            let from = x;
            x += self.slot(*i);
            at >= from && at < x
        })
    }

    /// Where the middle of an icon rests, along the edge
    fn middle(&self, i: usize) -> f32 {
        self.row_left() + (0..i).map(|n| self.slot(n)).sum::<f32>() + self.slot(i) / 2.0
    }

    fn engaged(&self) -> bool {
        self.open && (self.hovering || self.files_over || self.keys || self.popup_open())
    }

    fn popup_open(&self) -> bool {
        !matches!(self.popup, Popup::None)
    }

    pub fn hot(&self) -> Option<usize> {
        if !self.engaged() || self.drag.is_some() {
            return None;
        }
        self.slot_at(self.cursor).filter(|i| self.items[*i].kind != Kind::Divider)
    }

    pub fn geometry(&self) -> Geometry {
        let reach = self.cell() * 2.6;
        let gain = (self.config.scale() - 1.0) * self.mag;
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

    /// Where the dock is when nothing is enlarged, as it is laid out
    pub fn resting(&self) -> Rect {
        let h = self.pill_height();
        Rect::new(self.row_left() - self.pad(), self.depth() - self.margin() - h, self.row() + self.pad() * 2.0, h)
    }

    pub fn dragged_out(&self) -> bool {
        self.laid(self.pointer).1 < self.depth() - self.margin() - self.pill_height() * 2.0
    }

    pub fn bounce(&self, item: &Item) -> f32 {
        let wave = |t: f32, long: f32, high: f32| (t / long * std::f32::consts::PI).sin().abs() * high;
        if let Some((p, at)) = &self.launching
            && *p == item.app.path
        {
            return wave(at.elapsed().as_secs_f32(), 0.38, 22.0);
        }
        let t = self.wanted_at.elapsed().as_secs_f32();
        let done = item.kind == Kind::Countdown && self.countdown.is_some_and(|c| c.told);
        if t < 1.8 && done {
            return wave(t, 0.45, 26.0);
        }
        if t < 1.8 && item.windows.iter().any(|w| self.wanting.contains(&w.handle)) {
            return wave(t, 0.45, 26.0);
        }
        0.0
    }

    pub fn playing(&self) -> Option<Playing> {
        self.media.now.lock().unwrap().clone()
    }

    pub fn loudness(&self, item: &Item) -> Option<(f32, bool)> {
        if !self.config.sounds || item.kind != Kind::App {
            return None;
        }
        self.sounds.now.lock().unwrap().get(&item.app.program).map(|(p, m)| ((p.sqrt() * 1.2).min(1.0), *m))
    }

    pub fn master(&self) -> (f32, bool) {
        *self.sounds.master.lock().unwrap()
    }

    pub fn ask_sound(&self, a: sound::Ask) {
        self.sounds.ask(a);
    }

    pub fn name_of(&self, i: usize) -> String {
        match &self.items[i].kind {
            Kind::Media => self.playing().map(|p| p.title).unwrap_or_default(),
            Kind::Countdown => self.countdown.map_or(String::new(), |c| if c.left() > 0.0 { format!("{} left", search::clock(c.left().ceil() as u32)) } else { "Time's up".into() }),
            Kind::Do(n) if self.sure == Some(*n) => format!("Press Enter again to {}", search::ACTIONS[*n].0.to_lowercase()),
            _ => self.items[i].app.name.clone(),
        }
    }

    // ---- Where it goes ----

    fn live(&self) -> bool {
        self.config.glass && self.config.live_glass && self.can_hide
    }

    fn hide_from_pictures(&self, yes: bool) {
        unsafe {
            let _ = SetWindowDisplayAffinity(self.status.hwnd, if yes { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
            let _ = SetWindowDisplayAffinity(self.hwnd, if yes { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
        }
    }

    /// Makes the window fit a screen
    fn place(&mut self, screen: Option<RECT>) {
        self.hide_from_pictures(self.live());
        let wanted = screen.unwrap_or(self.screen);
        let find = || {
            let all = desktop::screens();
            all.iter().find(|s| s.0 == wanted).or(all.first()).copied()
        };
        let Some(found) = find() else { return };
        if found.2 != self.scale {
            self.scale = found.2;
            self.icons.clear();
            self.thumbs.clear();
        }
        if self.screen != found.0 {
            self.give_room_back();
        }
        self.screen = found.0;
        self.make_room();
        self.work = find().map_or(found.1, |f| f.1);
        // Windows has taken the room made for the dock off this too
        match self.config.position.as_str() {
            _ if self.room.0 == 0 => {}
            "left" => self.work.left -= self.room.0,
            "right" => self.work.right += self.room.0,
            _ => self.work.bottom += self.room.0,
        }
        let (ww, wh) = (self.work.right - self.work.left, self.work.bottom - self.work.top);
        let s = |v: f32| (v * self.scale) as i32;
        let (w, h) = if self.sideways() { (s(800.0).min(ww - 40), wh) } else { (ww.min(s(1700.0)), s(800.0).min(wh - 40)) };
        let (w, h) = (w.max(200), h.max(200));
        self.at = match self.config.position.as_str() {
            "left" => POINT { x: self.work.left, y: self.work.top },
            "right" => POINT { x: self.work.right - w, y: self.work.top },
            _ => POINT { x: (self.work.left + self.work.right - w) / 2, y: self.work.bottom - h },
        };
        if self.sheet.as_ref().is_none_or(|k| (k.w, k.h) != (w as usize, h as usize)) {
            self.sheet = Sheet::new(w as usize, h as usize).ok();
        }
        self.size = (w as f32, h as f32);
        self.behind = None;
        self.dirty = true;
    }

    fn give_room_back(&mut self) {
        if self.room.0 > 0 {
            let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, ..Default::default() };
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut bar) };
            self.room = (0, String::new());
        }
    }

    /// An always shown dock is an "app bar", which windows are kept off, like the taskbar
    fn make_room(&mut self) {
        let want = if self.config.auto_hide || !self.config.make_room { 0 } else { (self.pill_height() + self.margin() * 2.0) as i32 };
        let wanted = (want, self.config.position.clone());
        if want == self.room.0 && (want == 0 || wanted == self.room) {
            return;
        }
        self.give_room_back();
        if want == 0 {
            return;
        }
        unsafe {
            let edge = match self.config.position.as_str() {
                "left" => ABE_LEFT,
                "right" => ABE_RIGHT,
                _ => ABE_BOTTOM,
            };
            let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, uEdge: edge, ..Default::default() };
            if SHAppBarMessage(ABM_NEW, &mut bar) == 0 {
                return;
            }
            let narrow = |r: &mut RECT| match edge {
                ABE_LEFT => r.right = r.left + want,
                ABE_RIGHT => r.left = r.right - want,
                _ => r.top = r.bottom - want,
            };
            bar.rc = self.screen;
            narrow(&mut bar.rc);
            SHAppBarMessage(ABM_QUERYPOS, &mut bar);
            narrow(&mut bar.rc);
            SHAppBarMessage(ABM_SETPOS, &mut bar);
            self.room = wanted;
        }
    }

    pub fn present(&self, sheet: &Sheet) {
        present(self.hwnd, sheet, self.at, SIZE { cx: sheet.w as i32, cy: sheet.h as i32 });
    }

    // ---- What is on it ----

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
            if self.config.ignored.contains(&w.program) {
                continue;
            }
            if let Some(i) = items.iter_mut().find(|i| desktop::same(&i.app.program, &w.program)) {
                i.windows.push(w.clone());
                continue;
            }
            // Named as it is in the Start menu, if it's there
            let known = self.installed.iter().find(|a| desktop::same(&a.program, &w.program));
            let app = known.cloned().unwrap_or_else(|| desktop::app_from(&w.path));
            items.push(Item { kind: Kind::App, app: App { program: w.program.clone(), ..app }, windows: vec![w.clone()], pinned: false });
        }
        if pinned > 0 && items.len() > pinned {
            items.insert(pinned, Item::plain(Kind::Divider, ""));
        }
        let mut places = Vec::new();
        if self.config.search {
            places.push(Item::plain(Kind::Search, "Search"));
        }
        if self.countdown.is_some() {
            places.push(Item::plain(Kind::Countdown, ""));
        }
        if self.config.media && self.playing().is_some() {
            places.push(Item::plain(Kind::Media, ""));
        }
        for f in &self.config.folders {
            let name = f.trim_end_matches('\\').rsplit('\\').next().unwrap_or(f);
            let mut i = Item::plain(Kind::Folder, name);
            (i.app.path, i.app.program) = (f.clone(), f.to_lowercase());
            places.push(i);
        }
        if self.config.drives {
            for (root, name) in self.drives.lock().unwrap().iter() {
                let mut i = Item::plain(Kind::Drive, name);
                (i.app.path, i.app.program) = (root.clone(), root.to_lowercase());
                places.push(i);
            }
        }
        if self.config.trash {
            places.push(Item::plain(Kind::Bin, "Recycle Bin"));
        }
        if !items.is_empty() && !places.is_empty() {
            items.push(Item::plain(Kind::Divider, ""));
        }
        items.extend(places);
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
                let score = score + self.used.get(&app.path).copied().unwrap_or(0).min(9) + if windows.is_empty() { 0 } else { 5 };
                found.push((score, Item { kind: Kind::App, app: app.clone(), windows, pinned }));
            }
        };
        self.pins.iter().for_each(|a| consider(a, true));
        self.installed.iter().for_each(|a| consider(a, false));
        self.items.iter().filter(|i| !i.pinned && !i.windows.is_empty()).for_each(|i| consider(&i.app, false));
        found.sort_by_key(|(s, i)| (u32::MAX - s, i.app.name.to_lowercase()));
        let mut items: Vec<Item> = Vec::new();
        let q = self.query.trim();
        if !self.adding
            && let Some(a) = search::answer(q).or_else(|| search::converted(q))
        {
            items.push(Item::plain(Kind::Answer(a.clone()), &format!("{a}  \u{2014}  Enter copies it")));
        }
        if !self.adding
            && let Some(s) = search::timer(q)
        {
            items.push(Item::plain(Kind::Timer(s), &format!("Start a timer for {}", search::say_time(s))));
        }
        // Exactly the word comes first; the start of one after any apps
        let acts = |exact: bool| {
            let some = search::ACTIONS.iter().enumerate().filter(move |(_, a)| a.1.contains(&wanted.as_str()) == exact && (exact || wanted.len() > 2 && a.1.iter().any(|w| w.starts_with(&wanted))));
            some.map(|(n, a)| Item::plain(Kind::Do(n), a.0)).collect::<Vec<_>>()
        };
        let (first, after) = if self.adding { (Vec::new(), Vec::new()) } else { (acts.clone()(true), acts(false)) };
        items.extend(first);
        let apps = found.len().min(7);
        items.extend(found.into_iter().take(7).map(|(_, i)| i));
        if !self.adding && self.config.search_files {
            for path in search::files(&self.files.lock().unwrap(), q, (7 - apps).max(2)) {
                let mut i = Item::plain(Kind::File, path.rsplit('\\').next().unwrap_or(path));
                i.app.path = path.into();
                items.push(i);
            }
        }
        items.extend(after);
        let last = if self.adding { format!("Add \u{201c}{q}\u{201d}") } else { format!("Search the web for \u{201c}{q}\u{201d}") };
        items.push(Item::plain(Kind::Web(q.into()), &last));
        items
    }

    pub fn picture_of(&mut self, item: &Item) -> Option<Rc<Picture>> {
        let key = match &item.kind {
            Kind::App | Kind::Folder | Kind::File | Kind::Drive => item.app.path.clone(),
            Kind::Bin => format!("|bin{}", self.bin_full),
            _ => return None,
        };
        if let Some(p) = self.icons.get(&key) {
            return p.clone();
        }
        let size = (self.icon() * self.config.scale()).ceil() as usize;
        let full = self.bin_full;
        let raw = if item.kind == Kind::Bin { desktop::bin(full) } else { desktop::icon(&key, 256).or_else(|| desktop::icon(&item.app.program, 256)) };
        let p = raw.map(|p| Rc::new(p.trimmed().fitted(size)));
        self.icons.insert(key, p.clone());
        p
    }

    fn save_pins(&mut self) {
        self.config.pinned = self.pins.iter().map(|a| Pin { name: a.name.clone(), path: a.path.clone() }).collect();
        self.changed();
    }

    /// After any setting has changed
    fn changed(&mut self) {
        self.config.save();
        self.refresh_items();
        self.dirty = true;
    }

    // ---- Showing and hiding ----

    fn show(&mut self) {
        self.away = None;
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

    fn close_popup(&mut self) {
        if self.popup_open() {
            self.popup = Popup::None;
            self.popup_rect = None;
            self.hits.clear();
            let _ = self.pictures.want.send((Vec::new(), 0));
            self.dirty = true;
        }
    }

    fn hide(&mut self) {
        self.close_popup();
        self.end_keys();
        self.hovering = false;
    }

    /// The dock's place on a screen, and whether a window is in it, or fills the screen
    fn blocked(&self, screen: &(RECT, RECT, f32)) -> (bool, bool) {
        let r = self.resting();
        let (deep, long) = ((r.h + self.margin()) as i32, r.w as i32);
        let w = &screen.1;
        let (mx, my) = ((w.left + w.right) / 2, (w.top + w.bottom) / 2);
        let area = match self.config.position.as_str() {
            "left" => RECT { left: w.left, right: w.left + deep, top: my - long / 2, bottom: my + long / 2 },
            "right" => RECT { left: w.right - deep, right: w.right, top: my - long / 2, bottom: my + long / 2 },
            _ => RECT { left: mx - long / 2, right: mx + long / 2, top: w.bottom - deep, bottom: w.bottom },
        };
        let windows: Vec<Window> = self.windows.iter().filter(|w| !self.config.ignored.contains(&w.program)).cloned().collect();
        desktop::in_the_way(&windows, &area, &screen.0)
    }

    /// What has changed on the desktop, a few times a second
    fn look(&mut self) {
        self.looked = Instant::now();
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        // With the keyboard, the dock is in front itself; keep to the window before it
        if front != self.hwnd.0 as isize && self.panel.as_ref().is_none_or(|p| p.hwnd.0 as isize != front) && front != self.front {
            self.front = front;
            self.dirty = true;
        }
        self.wanting.retain(|h| *h != self.front);
        if self.taskbar.keep(self.config.replace_taskbar) {
            self.place(None);
        }
        let host = self.config.replace_taskbar && self.config.clock;
        if host != self.tray.is_some() {
            self.tray = host.then(Tray::start);
        }
        self.look_at_status();
        if self.file.1.elapsed() > Duration::from_secs(1) && self.panel.is_none() && self.drag.is_none() && self.resize.is_none() {
            self.file.1 = Instant::now();
            if let Some(c) = self.config.edited(&mut self.file.0) {
                self.pins = c.pinned.iter().map(|p| App { name: p.name.clone(), ..desktop::app_from(&p.path) }).collect();
                self.config = c;
                self.close_popup();
                self.icons.clear();
                self.refresh_items();
                self.place(None);
            }
        }
        if (self.icon() - self.pictured_at).abs() > 0.5 && self.resize.is_none() {
            self.pictured_at = self.icon();
            self.icons.clear();
            self.dirty = true;
        }
        if let Some(c) = self.countdown {
            self.dirty = true;
            if c.left() <= 0.0 && !c.told {
                self.countdown = Some(Countdown { told: true, ..c });
                self.peek = Some(Instant::now());
                self.wanted_at = Instant::now();
                desktop::chime();
            }
        }
        if let Some(all) = self.finding.as_ref().and_then(|f| f.try_recv().ok()) {
            self.installed = all;
            self.finding = None;
            self.refresh_items();
        }
        let now = desktop::windows(&self.windows);
        let music = self.items.iter().any(|i| i.kind == Kind::Media) != (self.config.media && self.playing().is_some());
        if now != self.windows || music {
            self.windows = now;
            if self.query.is_empty() && self.drag.is_none() {
                self.refresh_items();
            }
        }
        if std::mem::take(&mut self.start_apps) {
            for p in self.config.open_at_login.clone() {
                let program = desktop::app_from(&p).program;
                if !self.windows.iter().any(|w| desktop::same(&w.program, &program)) {
                    desktop::open(&p);
                }
            }
        }
        let placed = desktop::placed(&self.windows);
        if placed != self.placed {
            self.placed = placed;
            self.stale = true;
        }
        let full = desktop::bin_count() > 0;
        let theme = desktop::theme();
        if full != self.bin_full || theme != self.raw_theme {
            (self.bin_full, self.raw_theme) = (full, theme);
            self.dirty = true;
        }

        let screens = desktop::screens();
        let here = screens.iter().find(|s| s.0 == self.screen).copied();
        if here.is_none() || here.is_some_and(|h| h.2 != self.scale) {
            self.place(None);
            return;
        }
        let covered = here.is_some_and(|h| self.blocked(&h).1);
        if self.open && !covered {
            self.stay_on_top();
        }
        let using = self.hovering || self.over_popup || self.files_over || self.keys || self.drag.is_some() || self.resize.is_some() || self.at_edge.is_some() || self.panel.is_some() || self.status.hovering;
        let peeking = self.peek.is_some_and(|p| p.elapsed() < Duration::from_millis(2600));
        let resting = if !self.config.auto_hide {
            !covered
        } else if !self.config.show_on_empty {
            false
        } else if here.is_some_and(|h| !self.blocked(&h).0) {
            true
        } else if !using
            && !self.open
            && let Some(free) = screens.iter().find(|s| !self.blocked(s).0)
        {
            self.place(Some(free.0));
            true
        } else {
            false
        };
        let launching = self.launching.as_ref().is_some_and(|l| l.1.elapsed() < Duration::from_millis(600));
        if using || peeking || launching {
            self.away = None;
            if self.keys || peeking || self.panel.is_some() {
                self.show();
            }
        } else {
            let since = *self.away.get_or_insert_with(Instant::now);
            if resting {
                self.show();
                self.away = Some(since);
            }
            if since.elapsed() > Duration::from_millis(250) {
                self.close_popup();
                if !resting && self.open {
                    self.open = false;
                    self.dirty = true;
                }
            }
        }
        self.sounds.active.store((self.config.sounds || self.config.clock) && self.open, Ordering::Relaxed);
        self.note(covered, resting);
    }

    /// Windows, and programs, can put themselves over windows that stay on top
    fn stay_on_top(&self) {
        let r = self.to_window(self.resting());
        let p = POINT { x: self.at.x + (r.x + r.w / 2.0) as i32, y: self.at.y + (r.y + r.h / 2.0) as i32 };
        unsafe {
            let over = GetAncestor(WindowFromPoint(p), GA_ROOT);
            let lost = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0;
            // A menu, or Start, belongs over the dock and is on top itself
            if lost || self.slide >= 1.0 && over != self.hwnd && GetWindowLongPtrW(over, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                let _ = SetWindowPos(self.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }
    }

    /// Keeps a short log of why the dock is where it is, beside the settings, for when something is wrong
    fn note(&mut self, covered: bool, resting: bool) {
        let c = &self.config;
        let r = self.to_window(self.resting());
        let now = format!(
            "{} hiding={} open={} resting={resting} covered={covered} using={} | screen {},{} to {},{} work to {},{} at {:.0}% | dock {:.0}x{:.0} at {:.0},{:.0}, icons {:.0}, visible {} | in front: {}",
            c.position, c.auto_hide, self.open, self.hovering || self.over_popup || self.keys,
            self.screen.left, self.screen.top, self.screen.right, self.screen.bottom, self.work.right, self.work.bottom, self.scale * 100.0,
            r.w, r.h, self.at.x as f32 + r.x, self.at.y as f32 + r.y, self.icon(), unsafe { IsWindowVisible(self.hwnd).as_bool() },
            desktop::describe(HWND(self.front as *mut _)),
        );
        if now == self.log.0 || self.log.1 > 400 {
            return;
        }
        use std::io::Write;
        let file = desktop::config_dir().join("log.txt");
        if self.log.1 == 0 {
            let _ = std::fs::write(&file, format!("lowdock {}\r\n", env!("CARGO_PKG_VERSION")));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&file) {
            let _ = write!(f, "{now}\r\n");
        }
        self.log = (now, self.log.1 + 1);
    }

    fn follow_pointer(&mut self) {
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p) }.is_err() {
            return;
        }
        self.follow_panel(p);
        self.follow_status(p);
        let was = self.pointer;
        self.pointer = ((p.x - self.at.x) as f32, (p.y - self.at.y) as f32);
        let (x, y) = self.laid(self.pointer);
        let moved = (self.pointer.0 - was.0).hypot(self.pointer.1 - was.1) > 0.4;
        if moved {
            let (wx, wy) = self.laid(was);
            let (dx, dy) = (x - wx, y - wy);
            self.rising = dy < -1.0 && -dy > dx.abs() * 0.3;
        }

        self.reach_edge(p);
        let mut area = self.resting();
        if self.hovering {
            let more = self.icon() * (self.config.scale() - 1.0);
            area = Rect::new(area.x, area.y - more, area.w, area.h + more);
        }
        area.h += self.margin(); // down to the edge
        let mine = self.hovering || self.at_edge.is_some() || self.files_over || unsafe { WindowFromPoint(p) } == self.hwnd;
        let over_popup = self.open && self.popup_rect.is_some_and(|r| r.grown(2.0).holds(self.pointer.0, self.pointer.1));
        let holding = self.press.is_some() || self.drag.is_some() || self.resize.is_some();
        let over = self.open && !over_popup && (area.holds(x, y) && mine || holding);
        if over != self.hovering || over_popup != self.over_popup {
            (self.hovering, self.over_popup) = (over, over_popup);
            self.dirty = true;
        }
        if over_popup && moved {
            self.dirty = true;
        }
        let still = matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. }); // while choosing from a menu
        if over && !still && (moved || !self.keys) {
            let cursor = x - self.row_left();
            if (cursor - self.cursor).abs() > 0.4 {
                self.cursor = cursor;
                self.dirty = true;
            }
        }
        if let Some((from, size)) = self.resize {
            let new = (size + (from - y) / self.scale).clamp(28.0, 96.0);
            if (new - self.config.icon_size).abs() > 0.3 {
                self.config.icon_size = new;
                self.icons.clear();
                self.dirty = true;
            }
        } else if let Some((i, px, py, at)) = self.press {
            let far = (self.pointer.0 - px).hypot(self.pointer.1 - py) > 10.0 * self.scale;
            let item = i.and_then(|i| self.items.get(i)).cloned();
            if far && self.drag.is_none() && !still {
                if let Some(item) = item.filter(|i| i.kind == Kind::App && self.query.is_empty()) {
                    self.close_popup();
                    self.drag = Some(item.app.path.clone());
                    self.handled = true;
                }
            } else if !far && !self.handled && !still && at.elapsed() > Duration::from_millis(700) && item.is_some() {
                self.handled = true;
                self.open_menu(i);
            }
        }
        if self.drag.is_some() {
            self.dirty = true;
            self.reorder(x);
        }
    }

    /// Reaching the edge of any screen brings the dock out there, after a short rest
    fn reach_edge(&mut self, p: POINT) {
        let r = self.resting();
        let half = (r.w / 2.0) as i32;
        let found = desktop::screens().into_iter().find(|(s, w, _)| {
            let (mx, my) = ((w.left + w.right) / 2, (w.top + w.bottom) / 2);
            let on = p.x >= s.left && p.x < s.right && p.y >= s.top && p.y < s.bottom;
            on && match self.config.position.as_str() {
                "left" => p.x <= s.left + 1 && (p.y - my).abs() < half,
                "right" => p.x >= s.right - 2 && (p.y - my).abs() < half,
                _ => p.y >= s.bottom - 2 && (p.x - mx).abs() < half,
            }
        });
        let Some(found) = found.filter(|f| !self.open || f.0 != self.screen || self.at_edge.is_some()) else {
            self.at_edge = None;
            return;
        };
        // Longer in a game or a film, where the pointer can end up there by accident
        let rest = Duration::from_millis(if self.blocked(&found).1 { 500 } else { 100 });
        if self.at_edge.get_or_insert_with(Instant::now).elapsed() > rest && (!self.open || found.0 != self.screen) {
            if found.0 != self.screen {
                self.hide();
                self.open = false;
                self.slide = 0.0;
                self.place(Some(found.0));
            }
            self.show();
        }
    }

    /// Moves the dragged icon to where the pointer is. A running app dragged in among the pinned ones is
    /// pinned too.
    fn reorder(&mut self, x: f32) {
        let Some(path) = self.drag.clone() else { return };
        let to = ((x - self.row_left()) / self.cell()).floor().max(0.0) as usize;
        let from = self.pins.iter().position(|a| a.path == path);
        match from {
            Some(from) if from != to.min(self.pins.len() - 1) => {
                let a = self.pins.remove(from);
                self.pins.insert(to.min(self.pins.len()), a);
                self.refresh_items();
            }
            None if to < self.pins.len() && !self.dragged_out() => {
                if let Some(a) = self.items.iter().find(|i| i.app.path == path).map(|i| i.app.clone()) {
                    self.pins.insert(to, a);
                    self.refresh_items();
                }
            }
            _ => {}
        }
    }

    // ---- Previews ----

    fn follow_previews(&mut self) {
        if matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. }) || self.keys || self.files_over || self.press.is_some() || self.drag.is_some() || self.resize.is_some() || !self.open {
            self.preview_since = None;
            if self.drag.is_some() || self.files_over {
                self.close_popup();
            }
            return;
        }
        let now = if let Popup::Preview { key, .. } = &self.popup { key.clone() } else { String::new() };
        let wanted = if self.over_popup {
            now.clone()
        } else {
            let item = self.hot().filter(|_| self.hovering && self.launching.is_none()).map(|i| &self.items[i]);
            item.filter(|i| i.kind == Kind::Media || self.config.previews && !i.windows.is_empty()).map(Item::key).unwrap_or_default()
        };
        if wanted == now {
            self.preview_since = None;
            return;
        }
        let wait = if now.is_empty() { 450 } else if self.hovering && !self.rising { 60 } else { 250 };
        let since = self.preview_since.take().filter(|p| p.0 == wanted).unwrap_or((wanted.clone(), Instant::now()));
        if since.1.elapsed() < Duration::from_millis(wait) {
            self.preview_since = Some(since);
            return;
        }
        self.close_popup();
        if let Some(i) = self.items.iter().position(|i| !wanted.is_empty() && i.key() == wanted) {
            let handles = self.items[i].windows.iter().map(|w| w.handle).collect();
            let _ = self.pictures.want.send((handles, (340.0 * self.scale) as usize));
            self.popup = Popup::Preview { key: wanted, along: self.middle(i) };
            self.dirty = true;
        }
    }

    // ---- Each frame ----

    fn tick(&mut self) {
        let step = self.last_frame.elapsed().as_secs_f32().min(0.1);
        self.last_frame = Instant::now();
        self.follow_pointer();
        if PLUGGED.swap(false, Ordering::Relaxed) {
            self.refresh_items();
            self.dirty = true;
        }
        if FOUND.swap(false, Ordering::Relaxed) && !self.query.is_empty() {
            self.refresh_items();
            self.dirty = true;
        }
        if self.looked.elapsed() > Duration::from_millis(if self.open { 250 } else { 180 }) {
            self.look();
        }
        self.follow_previews();
        if self.popup_open() != self.raised {
            self.raised = self.popup_open();
            // The clock is in the same corner as a menu at the end of the dock, which belongs over it
            if self.raised {
                let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            }
        }
        if self.keys {
            let now = unsafe { GetFocus() } == self.hwnd;
            if !now && (self.focused || self.asked.elapsed() > Duration::from_secs(1)) {
                self.hide();
            }
            self.focused |= now;
        }

        let toward = |v: f32, to: f32, speed: f32| if (to - v).abs() < 0.004 { to } else { v + (to - v) * (1.0 - (-speed * step).exp()) };
        let on = self.engaged() && self.drag.is_none() && self.resize.is_none();
        let (mag, slide) = (toward(self.mag, on as u8 as f32, 18.0), toward(self.slide, self.open as u8 as f32, 14.0));
        let slide_moved = slide != self.slide || !self.status.shown;
        if (mag, slide) != (self.mag, self.slide) {
            (self.mag, self.slide) = (mag, slide);
            self.dirty = true;
        }
        if let Some((_, since)) = &self.launching {
            self.dirty = true;
            if since.elapsed() > Duration::from_millis(760) {
                self.launching = None;
            }
        }
        if self.slide > 0.0 {
            let moving = self.wanting.is_empty() && self.wanted_at.elapsed() < Duration::from_secs(2) || !self.wanting.is_empty() && self.wanted_at.elapsed() < Duration::from_secs(2);
            let loud = self.config.sounds && self.sounds.now.lock().unwrap().values().any(|s| s.0 > 0.0001);
            let watched = matches!(self.popup, Popup::Preview { .. });
            if moving || (loud || watched) && self.pictured.elapsed() > Duration::from_millis(60) {
                self.dirty = true;
            }
            let bigger = !self.behind_all && (self.popup_open() || self.keys);
            let wait = if self.live() || self.behind.is_none() || bigger { 33 } else { 300 };
            if self.config.glass && self.pictured.elapsed() > Duration::from_millis(wait) && (self.live() || self.behind.is_none() || (self.stale || bigger) && self.can_hide) {
                self.look_behind();
            }
            if self.dirty {
                self.draw();
                // It keeps out of the dock's way, so it moves when the dock grows, not once the pointer gets there
                let r = self.resting();
                let grown = self.status.beside != (r.x, r.w, r.h);
                self.status.beside = (r.x, r.w, r.h);
                if slide_moved || self.behind_new || grown {
                    self.behind_new = false;
                    self.draw_status();
                }
                if !self.config.glass {
                    self.pictured = Instant::now();
                }
            }
        } else if self.dirty {
            self.dirty = false;
            self.behind = None;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.draw_status();
        }
        self.listen();
        let next = if self.slide > 0.0 || self.panel.is_some() { 15 } else { 50 };
        unsafe {
            SetTimer(Some(self.hwnd), TICK, next, None);
        }
    }

    /// The glass needs a new picture soon
    pub fn look_again(&mut self) {
        self.stale = true;
    }

    fn look_behind(&mut self) {
        self.pictured = Instant::now();
        self.stale = false;
        let (w, h) = self.size;
        let all = self.popup_open() || self.keys;
        // The strip the dock and names are in, or all of it for popups
        let r = if all {
            Rect::new(0.0, 0.0, w, h)
        } else {
            let deep = (self.pill_height() + self.margin() + self.icon() * (self.config.scale() - 1.0) + 60.0 * self.scale + if self.sideways() { 260.0 * self.scale } else { 0.0 }).min(self.depth());
            let r = self.to_window(Rect::new(0.0, self.depth() - deep, self.length(), deep));
            Rect::new(r.x.floor(), r.y.floor(), r.w.floor(), r.h.floor())
        };
        let on_screen = Rect::new(r.x + self.at.x as f32, r.y + self.at.y as f32, r.w, r.h);
        // Out of sight of pictures only for as long as this one takes
        let step_aside = !self.live() && self.can_hide;
        if step_aside {
            self.hide_from_pictures(true);
            desktop::wait_for_screen();
        }
        let picture = desktop::behind(&mut self.capture, &on_screen);
        let area = self.status.area();
        let corner = (self.status.shown && area.w > 1.0).then(|| desktop::behind(&mut self.capture_status, &area)).flatten();
        if step_aside {
            self.hide_from_pictures(false);
        }
        if let Some(p) = corner {
            let half = p.halved();
            if self.status.behind.as_ref().is_none_or(|b| b.0.px != half.px) {
                let soft = half.blurred((2.0 * self.scale).round().max(1.0) as usize);
                self.status.behind = Some((half, soft, (0.0, 0.0)));
                self.behind_new = true;
                self.dirty = true;
            }
        }
        if let Some(p) = picture {
            let half = p.halved();
            self.behind_all = all;
            // Nothing to draw again if nothing behind has changed
            if self.behind.as_ref().is_some_and(|b| b.0.px == half.px && b.2 == (r.x, r.y)) {
                return;
            }
            let soft = half.blurred((2.0 * self.scale).round().max(1.0) as usize);
            self.behind = Some((half, soft, (r.x, r.y)));
            self.dirty = true;
        }
    }

    // ---- Doing things ----

    fn launch(&mut self, path: &str) {
        desktop::open(path);
        self.launching = Some((path.into(), Instant::now()));
    }

    fn activate(&mut self, i: usize, new: bool) {
        let Some(item) = self.items.get(i).cloned() else { return };
        if self.adding {
            self.add(&item);
            return;
        }
        match &item.kind {
            Kind::Divider => return,
            Kind::Search => {
                self.start_keys();
                return;
            }
            Kind::Media => {
                self.media.ask(media::Ask::Toggle);
                return;
            }
            Kind::Folder => {
                self.open_stack(i);
                return;
            }
            Kind::Timer(s) => self.countdown = Some(Countdown { ends: Instant::now() + Duration::from_secs(*s as u64), length: *s, told: false }),
            Kind::Countdown => {
                self.countdown = None;
                self.refresh_items();
                return;
            }
            Kind::Do(n) => {
                if search::ACTIONS[*n].2 && self.sure != Some(*n) {
                    self.sure = Some(*n);
                    self.dirty = true;
                    return;
                }
                desktop::power(*n);
            }
            Kind::Drive => desktop::open(&item.app.path),
            Kind::Bin => desktop::open("shell:RecycleBinFolder"),
            Kind::Answer(a) => desktop::copy(self.hwnd, a),
            // With Shift+Enter or the middle button, the folder it is in
            Kind::File => desktop::open(if new { item.app.path.rsplit_once('\\').map_or("", |p| p.0) } else { &item.app.path }),
            Kind::Web(q) => {
                let q: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                desktop::open(&format!("https://duckduckgo.com/?q={q}"));
            }
            Kind::App => {
                if self.keys {
                    *self.used.entry(item.app.path.clone()).or_default() += 1;
                    if let Ok(s) = serde_json::to_string(&self.used) {
                        let _ = std::fs::write(desktop::config_dir().join("used.json"), s);
                    }
                }
                if item.windows.is_empty() || new {
                    self.launch(&item.app.path);
                } else {
                    let wanted = self.query.trim().to_lowercase();
                    let titled = item.windows.iter().find(|w| wanted.len() > 1 && w.title.to_lowercase().contains(&wanted));
                    // Clicking the app you are in moves to its next window
                    let active = item.windows.iter().position(|w| w.handle == self.front);
                    desktop::go_to(titled.unwrap_or(&item.windows[active.map_or(0, |a| a + 1) % item.windows.len()]));
                }
            }
        }
        self.hide();
        self.refresh_items();
    }

    /// Puts what was found on the dock instead of opening it
    fn add(&mut self, item: &Item) {
        let path = match &item.kind {
            Kind::App => item.app.path.clone(),
            Kind::Web(q) => {
                let q = q.trim().trim_matches('"').to_string();
                if std::path::Path::new(&q).is_dir() {
                    if !self.config.folders.contains(&q) {
                        self.config.folders.push(q);
                    }
                    self.hide();
                    self.changed();
                    return;
                }
                if !std::path::Path::new(&q).exists() && q.contains('.') && !q.contains([' ', '\\']) && !q.contains("://") { format!("https://{q}") } else { q }
            }
            _ => return,
        };
        let mut app = desktop::app_from(&path);
        if let Kind::App = item.kind {
            app = item.app.clone();
        } else if let Some(site) = path.split("://").nth(1) {
            app.name = site.trim_end_matches('/').to_string();
        }
        self.hide();
        if !self.pins.iter().any(|a| a.path == app.path) {
            self.pins.push(app);
        }
        self.save_pins();
    }

    pub fn dropped(&mut self, files: Vec<String>) {
        let item = self.hot_for_files().and_then(|i| self.items.get(i)).cloned();
        if let Some(item) = item.filter(|_| !files.is_empty()) {
            match item.kind {
                Kind::App => desktop::open_with(&item.app.path, &files),
                Kind::Folder => desktop::move_files(&files, &item.app.path),
                Kind::Bin => desktop::bin_files(&files),
                _ => {}
            }
        }
        self.hide();
    }

    fn hot_for_files(&self) -> Option<usize> {
        self.slot_at(self.laid(self.pointer).0 - self.row_left())
    }

    fn scroll(&mut self, by: isize) {
        if let Popup::Stack { files, first, .. } = &mut self.popup {
            let last = files.len().saturating_sub(13) / 4 * 4;
            *first = (*first as isize + by * 4).clamp(0, last as isize) as usize;
            self.dirty = true;
            return;
        }
        let Some(item) = self.hot().map(|i| self.items[i].clone()) else { return };
        if item.kind == Kind::Media {
            if let Some(p) = self.playing() {
                // "Spotify.exe", or "chrome" in "Chrome.ABC123"
                let name = p.app.rsplit('\\').next().unwrap_or_default().to_lowercase();
                let name = name.split(['.', '!', '_']).next().unwrap_or_default().to_string();
                if !name.is_empty() {
                    self.sounds.ask(sound::Ask::Louder(name, by as f32 * -0.05));
                }
            }
            return;
        }
        let shown: Vec<&Window> = item.windows.iter().filter(|w| !unsafe { IsIconic(w.hwnd()).as_bool() }).collect();
        if !shown.is_empty() {
            let at = shown.iter().position(|w| w.handle == self.front).map_or(-1, |a| a as isize);
            desktop::go_to(shown[(at + by).rem_euclid(shown.len() as isize) as usize]);
        }
    }

    fn open_stack(&mut self, i: usize) {
        let path = self.items[i].app.path.clone();
        self.close_popup();
        self.popup = Popup::Stack { files: desktop::files(&path), path, along: self.middle(i), chosen: 0, first: 0 };
        self.dirty = true;
    }

    // ---- Menus ----

    fn open_menu(&mut self, i: Option<usize>) {
        let rows = self.menu_for(i);
        let along = i.map_or(self.laid(self.pointer).0, |i| self.middle(i));
        self.close_popup();
        let chosen = self.keys.then(|| rows.iter().position(|r| !r.text.is_empty())).flatten();
        self.popup = Popup::Menu { rows, along, chosen };
        self.dirty = true;
    }

    fn colours(&self) -> Vec<Row> {
        let c = &self.config;
        let mut rows = vec![Row { checked: c.colors.is_empty(), ..row("Follow My Theme", Act::FollowTheme) }, gap()];
        for (i, p) in PRESETS.iter().enumerate() {
            let on = c.colors.get("surface").is_some_and(|s| *s == format!("#{:06x}", p.2[0]));
            rows.push(Row { checked: on, swatch: Some(Colour::hex(p.1)), ..row(p.0, Act::Preset(i)) });
        }
        rows.push(gap());
        rows.push(Row { checked: c.look() == 1, ..row("See-Through", Act::Look(if c.look() == 1 { 0 } else { 1 })) });
        rows.push(Row { checked: c.look() == 2, ..row("Liquid Glass", Act::Look(if c.look() == 2 { 0 } else { 2 })) });
        rows.push(row("Choose My Own\u{2026}", Act::Settings));
        rows
    }

    fn menu_for(&self, i: Option<usize>) -> Vec<Row> {
        let c = &self.config;
        let either = |on: bool, name: &str| format!("Turn {name} {}", if on { "Off" } else { "On" });
        let Some(item) = i.and_then(|i| self.items.get(i)).filter(|i| i.kind != Kind::Divider) else {
            let mut m = vec![
                row("Add an App\u{2026}", Act::Add),
                gap(),
                row(either(c.auto_hide, "Hiding"), Act::Flip(|c| &mut c.auto_hide)),
                row(either(c.magnify, "Magnification"), Act::Flip(|c| &mut c.magnify)),
                row(either(c.previews, "Window Previews"), Act::Flip(|c| &mut c.previews)),
                gap(),
                row("Colors\u{2026}", Act::Colours),
                row("Dock Settings\u{2026}", Act::Settings),
                gap(),
            ];
            if c.replace_taskbar {
                m.extend([row("Start", Act::Start), row("Quick Settings", Act::QuickSettings), row("Notifications and Calendar", Act::Notifications), gap()]);
            }
            m.push(row("Quit lowdock", Act::Leave));
            return m;
        };
        match &item.kind {
            Kind::Bin => {
                let mut m = vec![row("Open", Act::OpenBin)];
                if self.bin_full {
                    m.push(row("Empty Recycle Bin\u{2026}", Act::AskEmpty));
                }
                m
            }
            Kind::Folder => vec![row(format!("Open \u{201c}{}\u{201d}", item.app.name), Act::OpenFolder(item.app.path.clone())), gap(), row("Remove from Dock", Act::RemoveFolder(item.app.path.clone()))],
            Kind::Search => vec![row("Search", Act::Search), row("Remove from Dock", Act::Flip(|c| &mut c.search))],
            Kind::Media => {
                let playing = self.playing().is_some_and(|p| p.playing);
                vec![
                    row(if playing { "Pause" } else { "Play" }, Act::Media(1)),
                    row("Next", Act::Media(2)),
                    row("Previous", Act::Media(0)),
                    gap(),
                    row("Go to Player", Act::Player),
                    row("Remove from Dock", Act::Flip(|c| &mut c.media)),
                ]
            }
            Kind::Countdown => vec![row("Stop the Timer", Act::Activate(i.unwrap_or(0))), row("One More Minute", Act::Minute)],
            Kind::Timer(_) | Kind::Do(_) => vec![row(item.app.name.clone(), Act::Activate(i.unwrap_or(0)))],
            Kind::Drive => vec![
                row("Open", Act::Activate(i.unwrap_or(0))),
                row("Eject", Act::Eject(item.app.path.clone())),
                gap(),
                row("Don't Show Drives", Act::Flip(|c| &mut c.drives)),
            ],
            Kind::File => vec![
                row("Open", Act::Activate(i.unwrap_or(0))),
                row("Show in Folder", Act::OpenFolder(item.app.path.rsplit_once('\\').map_or("", |p| p.0).into())),
                row("Copy Path", Act::Copy(item.app.path.clone())),
            ],
            Kind::Answer(_) => vec![row("Copy", Act::Activate(i.unwrap_or(0)))],
            Kind::Web(_) => vec![row("Search", Act::Activate(i.unwrap_or(0)))],
            _ => {
                let mut m: Vec<Row> = Vec::new();
                for w in item.windows.iter().take(10) {
                    m.push(Row { checked: w.handle == self.front, ..row(w.title.clone(), Act::Go(w.clone())) });
                }
                if !m.is_empty() {
                    m.push(gap());
                }
                m.push(row(if item.windows.is_empty() { "Open" } else { "New Window" }, Act::New(item.clone())));
                m.push(gap());
                if let Some((_, muted)) = self.loudness(item) {
                    m.push(Row { checked: muted, ..row("Mute", Act::Mute(item.app.program.clone())) });
                    m.push(gap());
                }
                m.push(if item.pinned { row("Remove from Dock", Act::Unpin(item.app.path.clone())) } else { row("Keep in Dock", Act::Pin(item.app.clone())) });
                m.push(Row { checked: c.open_at_login.contains(&item.app.path), ..row("Open at Login", Act::Login(item.app.path.clone())) });
                m.push(row("Add an App\u{2026}", Act::Add));
                if !item.windows.is_empty() {
                    m.push(row("Never Show in Dock", Act::Never(item.app.program.clone())));
                    m.push(gap());
                    m.push(row("Move Window\u{2026}", Act::MoveMenu(item.windows.clone())));
                    m.push(if item.hidden() { row("Show", Act::Show(item.clone())) } else { row("Hide", Act::Hide(item.windows.clone())) });
                    let n = item.windows.len();
                    m.push(row(if n > 1 { format!("Quit ({n} windows)") } else { "Quit".into() }, Act::Quit(item.windows.clone())));
                }
                m
            }
        }
    }

    /// Shows other rows in the same menu
    /// Where an app's windows could go: the one in use, or the first, and two side by side
    fn moves(&self, all: &[Window]) -> Vec<Row> {
        let Some(w) = all.iter().find(|w| w.handle == self.front).or(all.first()) else { return Vec::new() };
        let to = |text: &str, n: usize| row(text, Act::Arrange(vec![(w.clone(), n)]));
        let mut m = vec![to("Left Half", 0), to("Right Half", 1), to("Fill the Screen", 2)];
        if let [a, b, ..] = all {
            m.extend([gap(), row("Two Side by Side", Act::Arrange(vec![(a.clone(), 0), (b.clone(), 1)]))]);
        }
        if desktop::screens().len() > 1 {
            m.extend([gap(), to("Next Screen", 3)]);
        }
        m
    }

    fn turn_menu(&mut self, new: Vec<Row>) {
        if let Popup::Menu { rows, chosen, .. } = &mut self.popup {
            if chosen.is_some_and(|c| new.get(c).is_none_or(|r| r.text.is_empty())) {
                *chosen = Some(0);
            }
            *rows = new;
        }
        self.dirty = true;
    }

    fn choose_row(&mut self, i: usize) {
        let Popup::Menu { rows, .. } = &self.popup else { return };
        let Some(act) = rows.get(i).map(|r| r.act.clone()) else { return };
        // These keep the menu open, so colours can be tried one after another
        match &act {
            Act::Colours => return self.turn_menu(self.colours()),
            Act::MoveMenu(all) => return self.turn_menu(self.moves(all)),
            Act::AskEmpty => return self.turn_menu(vec![row("Permanently delete everything in it", Act::Empty), row("Cancel", Act::Nothing)]),
            Act::FollowTheme | Act::Preset(_) | Act::Look(_) => {
                match act {
                    Act::Preset(p) => self.config.colors = config::preset(p),
                    Act::Look(l) => self.set_look(l),
                    _ => self.config.colors.clear(),
                }
                self.changed();
                return self.turn_menu(self.colours());
            }
            _ => {}
        }
        self.close_popup();
        self.perform(act);
    }

    fn set_look(&mut self, look: usize) {
        self.config.set_look(look);
        self.hide_from_pictures(self.live());
        self.behind = None;
    }

    fn perform(&mut self, act: Act) {
        match act {
            Act::Add => {
                self.start_keys();
                self.adding = true;
            }
            Act::Flip(f) => self.flip(f),
            Act::Settings => self.open_settings(),
            Act::Start => taskbar::windows_key(None),
            Act::QuickSettings => taskbar::windows_key(Some(VK_A)),
            Act::Notifications => taskbar::windows_key(Some(VK_N)),
            Act::OpenBin => desktop::open("shell:RecycleBinFolder"),
            Act::Empty => unsafe {
                let _ = SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION);
            },
            Act::OpenFolder(p) => desktop::open(&p),
            // Can take a while, and says it itself if it can't
            Act::Eject(p) => drop(std::thread::spawn(move || {
                let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
                desktop::eject(&p);
            })),
            Act::Arrange(all) => all.iter().enumerate().for_each(|(i, (w, to))| desktop::arrange(w, *to, if i > 0 { Some(&all[0].0) } else { None })),
            Act::Copy(p) => desktop::copy(self.hwnd, &p),
            Act::RemoveFolder(p) => {
                self.config.folders.retain(|f| *f != p);
                self.changed();
            }
            Act::Go(w) => {
                desktop::go_to(&w);
                self.hide();
            }
            Act::New(item) => self.launch(&item.app.path),
            Act::Mute(p) => {
                let muted = self.sounds.now.lock().unwrap().get(&p).is_some_and(|s| s.1);
                self.sounds.ask(sound::Ask::Mute(p, !muted));
            }
            Act::Pin(a) => {
                self.pins.push(a);
                self.save_pins();
            }
            Act::Unpin(p) => {
                self.pins.retain(|a| a.path != p);
                self.save_pins();
            }
            Act::Login(p) => {
                if self.config.open_at_login.contains(&p) {
                    self.config.open_at_login.retain(|o| *o != p);
                } else {
                    self.config.open_at_login.push(p);
                    // The dock opens them, so it has to start by itself
                    desktop::start_at_login(true);
                    self.at_login = true;
                }
                self.changed();
            }
            Act::Never(p) => {
                self.pins.retain(|a| a.program != p);
                self.config.ignored.push(p);
                self.save_pins();
            }
            Act::Hide(all) => all.iter().for_each(|w| unsafe {
                let _ = ShowWindowAsync(w.hwnd(), SW_MINIMIZE);
            }),
            Act::Show(item) => item.windows.iter().for_each(desktop::go_to),
            Act::Quit(all) => all.iter().for_each(|w| unsafe {
                let _ = PostMessageW(Some(w.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0));
            }),
            Act::Search => self.start_keys(),
            Act::Media(k) => self.media.ask([media::Ask::Previous, media::Ask::Toggle, media::Ask::Next].into_iter().nth(k as usize).unwrap_or(media::Ask::Toggle)),
            Act::Player => self.go_to_player(),
            Act::Minute => {
                if let Some(c) = &mut self.countdown {
                    let left = c.left() as u32 + 60;
                    *c = Countdown { ends: Instant::now() + Duration::from_secs(left as u64), length: left, told: false };
                }
            }
            Act::Activate(i) => self.activate(i, false),
            Act::Leave => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            _ => {}
        }
    }

    fn go_to_player(&mut self) {
        let Some(p) = self.playing() else { return };
        let id = p.app.to_lowercase();
        let stem = id.rsplit('\\').next().unwrap_or(&id).split(['.', '!', '_']).next().unwrap_or(&id).to_string();
        let w = self.windows.iter().find(|w| w.program.contains(&id)).or_else(|| self.windows.iter().find(|w| w.program.rsplit('\\').next().is_some_and(|n| n.contains(&stem))));
        match w {
            Some(w) => desktop::go_to(w),
            None if id.contains('!') => desktop::open(&format!("shell:AppsFolder\\{}", p.app)),
            None => {}
        }
        self.hide();
    }

    fn flip(&mut self, f: fn(&mut Config) -> &mut bool) {
        let v = f(&mut self.config);
        *v = !*v;
        self.icons.clear();
        self.place(None);
        self.changed();
    }

    // ---- Settings ----

    fn open_settings(&mut self) {
        self.end_keys();
        if self.panel.is_some() {
            return;
        }
        let s = self.scale;
        let Ok(sheet) = Sheet::new((440.0 * s) as usize, 10) else { return };
        unsafe {
            let Ok(instance) = GetModuleHandleW(None) else { return };
            let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let Ok(hwnd) = CreateWindowExW(style, w!("lowdock-settings"), w!("Dock Settings"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None) else { return };
            self.panel = Some(Panel { hwnd, sheet, at: (0, 0) });
            self.scrolled = 0.0;
        }
        self.dirty = true;
        self.show();
        self.draw_panel();
        if let Some(p) = &self.panel {
            unsafe {
                let _ = ShowWindow(p.hwnd, SW_SHOWNOACTIVATE);
                let _ = PostMessageW(Some(self.hwnd), FOCUS_PANEL, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn close_settings(&mut self) {
        if let Some(p) = self.panel.take() {
            unsafe {
                let _ = PostMessageW(Some(p.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            self.config.save();
        }
        self.sliding = None;
    }

    fn draw_panel(&mut self) {
        let Some(mut p) = self.panel.take() else { return };
        // Once to see how tall it is, once to draw it that tall, or as tall as fits, to be scrolled
        let screen = self.screen;
        let room = (screen.bottom - screen.top - 24) as f32;
        let w = p.sheet.w;
        let all = self.draw_settings(&mut crate::canvas::Canvas { w, h: 1, px: &mut vec![[0; 4]; w] }, 1.0);
        let tall = all.min(room).floor();
        self.scrolled = self.scrolled.clamp(0.0, all - tall);
        if p.sheet.h != tall as usize
            && let Ok(new) = Sheet::new(w, tall as usize)
        {
            p.sheet = new;
        }
        let mut c = crate::canvas::Canvas { w, h: p.sheet.h, px: p.sheet.pixels() };
        c.clear();
        self.draw_settings(&mut c, tall);
        p.at = ((screen.left + screen.right - w as i32) / 2, (screen.top + screen.bottom - tall as i32) / 2);
        present(p.hwnd, &p.sheet, POINT { x: p.at.0, y: p.at.1 }, SIZE { cx: w as i32, cy: p.sheet.h as i32 });
        self.panel = Some(p);
    }

    fn follow_panel(&mut self, p: POINT) {
        let Some(panel) = &self.panel else { return };
        let new = ((p.x - panel.at.0) as f32, (p.y - panel.at.1) as f32);
        let moved = new != self.panel_pointer;
        self.panel_pointer = new;
        if let Some(k) = self.sliding {
            if moved {
                self.slide_to(k);
            }
        } else if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0 {
            // Clicking anywhere but the settings and the dock closes them
            let on = unsafe { WindowFromPoint(p) };
            if on != panel.hwnd && on != self.hwnd {
                self.close_settings();
                return;
            }
        }
        if moved || self.dirty {
            self.draw_panel();
        }
    }

    fn slide_to(&mut self, k: Slide) {
        let from = (20.0 + 116.0) * self.scale;
        let at = ((self.panel_pointer.0 - from) / (238.0 * self.scale)).clamp(0.0, 1.0);
        let c = &mut self.config;
        match k {
            Slide::Icon => {
                c.icon_size = (28.0 + 68.0 * at).round();
                self.icons.clear();
            }
            Slide::Magnify => {
                c.magnification = ((1.1 + 1.1 * at) * 10.0).round() / 10.0;
                self.icons.clear();
            }
            Slide::Clear => c.opacity = Some(((0.95 - 0.95 * at) * 100.0).round() / 100.0),
            Slide::Hue | Slide::Light => {
                if k == Slide::Hue {
                    self.hue = at;
                } else {
                    self.light = at;
                }
                c.colors = config::palette(self.hue, 0.04 + self.light * 0.92);
            }
        }
        self.dirty = true;
    }

    fn click_panel(&mut self) {
        let (x, y) = self.panel_pointer;
        let Some(what) = self.panel_hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| h.1.clone()) else { return };
        match what {
            Do::Dismiss => return self.close_settings(),
            Do::Slide(k) => {
                self.sliding = Some(k);
                self.slide_to(k);
            }
            Do::Flip(f) => self.flip(f),
            Do::Login => {
                self.at_login = !self.at_login;
                desktop::start_at_login(self.at_login);
            }
            Do::Look(l) => {
                self.set_look(l);
                self.changed();
            }
            Do::Position(p) => {
                self.close_popup();
                self.config.position = p.into();
                self.place(None);
                self.changed();
            }
            Do::Theme => {
                self.config.colors.clear();
                self.changed();
            }
            Do::Preset(i) => {
                self.config.colors = config::preset(i);
                self.changed();
            }
            Do::Allow(p) => {
                self.config.ignored.retain(|i| *i != p);
                self.changed();
            }
            _ => {}
        }
        self.draw_panel();
    }

    // ---- Popups ----

    fn click_popup(&mut self) {
        let (x, y) = self.pointer;
        let Some(what) = self.hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| (h.0, h.1.clone())) else { return };
        match what.1 {
            Do::Row(i) => self.choose_row(i),
            Do::Go(w) => {
                desktop::go_to(&w);
                self.hide();
            }
            Do::Close(w) => unsafe {
                let _ = PostMessageW(Some(w.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Do::Previous => self.media.ask(media::Ask::Previous),
            Do::Toggle => self.media.ask(media::Ask::Toggle),
            Do::Next => self.media.ask(media::Ask::Next),
            Do::Seek => {
                if let Some(p) = self.playing() {
                    let bar = what.0.grown(-8.0 * self.scale);
                    self.media.ask(media::Ask::Seek(p.length * ((x - bar.x) / bar.w).clamp(0.0, 1.0)));
                }
            }
            Do::Player => self.go_to_player(),
            Do::File(i) => self.open_file(i),
            Do::Folder => {
                if let Popup::Stack { path, .. } = &self.popup {
                    desktop::open(path);
                }
                self.hide();
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn open_file(&mut self, i: usize) {
        if let Popup::Stack { files, .. } = &self.popup
            && let Some(f) = files.get(i)
        {
            desktop::open(&f.path);
        }
        self.hide();
    }

    // ---- Keyboard ----

    /// Hears keys while the pointer rests on the dock, so that typing starts a search without the dock
    /// taking focus until then
    fn listen(&mut self) {
        if !self.hovering {
            self.hovered = Instant::now();
        }
        let resting = self.hovering && self.hovered.elapsed() > Duration::from_millis(150) && !matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. });
        let want = self.config.type_over && (resting && !self.keys || self.keys && !self.focused);
        unsafe {
            if want && self.hook.is_none() {
                self.hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0).ok();
            } else if !want && let Some(h) = self.hook.take() {
                let _ = UnhookWindowsHookEx(h);
            }
        }
    }

    fn heard(&mut self, c: char) {
        if !self.keys {
            self.start_keys();
        }
        self.typed(c);
    }

    /// Clicking the dock never takes focus from the window in use, but search has to
    fn take_focus(&self, yes: bool) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let no = WS_EX_NOACTIVATE.0 as isize;
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if yes { style & !no } else { style | no });
            if yes {
                let _ = PostMessageW(Some(self.hwnd), FOCUS, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn start_keys(&mut self) {
        self.close_settings();
        self.look();
        self.close_popup();
        self.show();
        self.keys = true;
        if self.config.search_files {
            let files = self.files.clone();
            std::thread::spawn(move || {
                let now = desktop::all_files();
                *files.lock().unwrap() = now;
                FOUND.store(true, Ordering::Relaxed);
            });
        }
        (self.asked, self.focused, self.adding) = (Instant::now(), false, false);
        self.take_focus(true);
        let front = self.items.iter().position(|i| i.windows.iter().any(|w| w.handle == self.front));
        self.select(front.unwrap_or(0));
    }

    fn end_keys(&mut self) {
        if self.keys {
            self.keys = false;
            self.adding = false;
            self.take_focus(false);
            self.query.clear();
            self.refresh_items();
        }
    }

    fn select(&mut self, i: usize) {
        if !self.items.is_empty() {
            self.cursor = self.middle(i.min(self.items.len() - 1)) - self.row_left();
        }
        self.dirty = true;
    }

    fn step(&mut self, from: Option<usize>, by: isize) {
        let n = self.items.len() as isize;
        let from = from.map(|i| i as isize).unwrap_or(if by > 0 { -1 } else { n });
        for k in 1..=n {
            let i = (from + by * k).rem_euclid(n) as usize;
            if self.items[i].kind != Kind::Divider {
                return self.select(i);
            }
        }
    }

    fn typed(&mut self, c: char) {
        if self.popup_open() {
            return;
        }
        match c {
            '\u{8}' => {
                self.query.pop();
            }
            '\u{7f}' => self.query.clear(), // Ctrl+Backspace
            c if !c.is_control() && self.query.chars().count() < 200 => self.query.push(c),
            _ => return,
        }
        self.sure = None;
        self.refresh_items();
        self.select(0);
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        self.dirty = true;
        match &mut self.popup {
            Popup::Stack { files, chosen, first, .. } => {
                let n = files.len();
                let to = match k {
                    VK_LEFT => chosen.saturating_sub(1),
                    VK_RIGHT => *chosen + 1,
                    VK_UP => chosen.checked_sub(4).unwrap_or(*chosen),
                    VK_DOWN => *chosen + 4,
                    VK_RETURN => {
                        let i = *chosen;
                        return self.open_file(i);
                    }
                    VK_ESCAPE => return self.close_popup(),
                    _ => return,
                };
                if to < n {
                    *chosen = to;
                    let line = to / 4 * 4;
                    *first = (*first).clamp(line.saturating_sub(12), line);
                }
                return;
            }
            Popup::Menu { rows, chosen, .. } => {
                let n = rows.len() as isize;
                let step = match k {
                    VK_UP => -1,
                    VK_DOWN => 1,
                    VK_TAB => if shift { -1 } else { 1 },
                    VK_RETURN => {
                        if let Some(i) = *chosen {
                            self.choose_row(i);
                        }
                        return;
                    }
                    VK_ESCAPE | VK_LEFT | VK_RIGHT => return self.close_popup(),
                    _ => return,
                };
                let from = chosen.map_or(if step > 0 { -1 } else { n }, |c| c as isize);
                *chosen = (1..=n).map(|j| (from + step * j).rem_euclid(n) as usize).find(|i| !rows[*i].text.is_empty());
                return;
            }
            _ => {}
        }
        let (back, on, away) = match self.config.position.as_str() {
            "left" => (VK_UP, VK_DOWN, VK_RIGHT),
            "right" => (VK_UP, VK_DOWN, VK_LEFT),
            _ => (VK_LEFT, VK_RIGHT, VK_UP),
        };
        match k {
            _ if k == back => self.step(self.hot(), -1),
            _ if k == on => self.step(self.hot(), 1),
            _ if k == away || k == VK_APPS || k == VK_F10 && shift => {
                if let Some(i) = self.hot() {
                    self.open_menu(Some(i));
                }
            }
            VK_TAB => self.step(self.hot(), if shift { -1 } else { 1 }),
            VK_HOME => self.step(None, 1),
            VK_END => self.step(None, -1),
            VK_RETURN => {
                if let Some(i) = self.hot() {
                    self.activate(i, shift);
                }
            }
            VK_ESCAPE if !self.query.is_empty() => {
                self.query.clear();
                self.refresh_items();
                self.select(0);
            }
            VK_ESCAPE => self.hide(),
            _ => {}
        }
    }

    // ---- Mouse ----

    fn pressed(&mut self) {
        self.handled = false;
        if self.over_popup || matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. }) {
            return;
        }
        let at = self.laid(self.pointer);
        let on = self.slot_at(at.0 - self.row_left());
        if on.is_some_and(|i| self.items[i].kind == Kind::Divider) {
            self.resize = Some((at.1, self.config.icon_size));
        } else {
            self.press = Some((on, self.pointer.0, self.pointer.1, Instant::now()));
        }
    }

    fn released(&mut self) {
        let press = self.press.take();
        if self.resize.take().is_some() {
            self.icons.clear();
            self.place(None);
            self.changed();
        } else if let Some(path) = self.drag.take() {
            // Dropped well away from the dock, it comes off
            if self.dragged_out() {
                self.pins.retain(|a| a.path != path);
            }
            self.save_pins();
        } else if self.handled {
        } else if self.over_popup {
            self.click_popup();
        } else if matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. }) {
            self.close_popup();
        } else if let Some(i) = press.and_then(|p| p.0).filter(|i| self.hot() == Some(*i)) {
            self.activate(i, false);
        }
    }

    /// A window that wants to be looked at. A hidden dock comes up for a moment to say so.
    fn flashed(&mut self, h: isize) {
        if h == self.front || self.wanting.contains(&h) || !self.windows.iter().any(|w| w.handle == h) {
            return;
        }
        self.wanting.push(h);
        self.wanted_at = Instant::now();
        self.dirty = true;
        let covered = desktop::screens().iter().find(|s| s.0 == self.screen).is_some_and(|s| self.blocked(s).1);
        if self.config.attention && !self.open && !covered {
            self.peek = Some(Instant::now());
            self.show();
        }
    }
}

pub fn present(hwnd: HWND, sheet: &Sheet, at: POINT, size: SIZE) {
    unsafe {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let _ = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&size), Some(sheet.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
    }
}

pub fn with<R>(f: impl FnOnce(&mut Dock) -> R) -> Option<R> {
    // Windows calls back in while the dock is busy with something it asked for; those can wait
    DOCK.with(|d| d.try_borrow_mut().ok().and_then(|mut d| d.as_mut().map(f)))
}

const FOCUS: u32 = WM_APP + 1;
const FOCUS_PANEL: u32 = WM_APP + 2;
const HEARD: u32 = WM_APP + 3;

/// Takes letters and numbers typed over the dock, and lets every shortcut through
unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == 0 && w.0 as u32 == WM_KEYDOWN {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            let down = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
            if ![VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down) {
                let mut state = [0u8; 256];
                state[VK_SHIFT.0 as usize] = if down(VK_SHIFT) { 0x80 } else { 0 };
                state[VK_CAPITAL.0 as usize] = (GetKeyState(VK_CAPITAL.0 as i32) & 1) as u8;
                let mut out = [0u16; 8];
                let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
                let n = ToUnicodeEx(k.vkCode, k.scanCode, &state, &mut out, 4, Some(layout));
                if let Some(c) = (n > 0).then(|| char::decode_utf16(out).next().and_then(|c| c.ok())).flatten().filter(|c| !c.is_control() && !c.is_whitespace())
                    && let Ok(h) = FindWindowW(w!("lowdock"), None)
                    && PostMessageW(Some(h), HEARD, WPARAM(c as usize), LPARAM(0)).is_ok()
                {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Asked for by message, as Windows calls back into the dock while it happens
fn focus(hwnd: HWND) {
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

unsafe extern "system" fn on_panel(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_LBUTTONDOWN => {
            let _ = unsafe { SetCapture(hwnd) };
            with(Dock::click_panel);
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            with(|d| {
                if d.sliding.take().is_some() {
                    d.place(None);
                    d.changed();
                }
            });
        }
        WM_MOUSEWHEEL => {
            with(|d| {
                d.scrolled -= (w.0 >> 16) as i16 as f32 * 0.6 * d.scale;
                d.draw_panel();
            });
        }
        WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => {
            with(Dock::close_settings);
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

unsafe extern "system" fn on_status(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
            let button = match message {
                WM_LBUTTONUP => tray::Button::Left,
                WM_MBUTTONUP => tray::Button::Middle,
                _ => tray::Button::Right,
            };
            // Busy, it would miss the click, so that comes again
            if with(|d| d.click_status(button)).is_none() {
                let _ = unsafe { PostMessageW(Some(hwnd), message, w, l) };
            }
        }
        WM_MOUSEWHEEL => {
            with(|d| d.scroll_status((w.0 >> 16) as i16 as i32));
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    thread_local!(static SHELL: u32 = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) });
    const FLASH: usize = 0x8006;
    match message {
        WM_TIMER => {
            with(Dock::tick);
        }
        WM_LBUTTONDOWN => {
            let _ = unsafe { SetCapture(hwnd) };
            with(Dock::pressed);
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            with(Dock::released);
        }
        WM_MBUTTONUP => {
            with(|d| {
                if d.over_popup {
                    // On a window's picture, it closes the window
                    let (x, y) = d.pointer;
                    let over = d.hits.iter().find_map(|h| if let Do::Go(w) = &h.1 && h.0.holds(x, y) { Some(w.hwnd()) } else { None });
                    if let Some(w) = over {
                        let _ = unsafe { PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                    }
                } else if let Some(i) = d.hot() {
                    d.activate(i, true);
                }
            });
        }
        WM_RBUTTONUP => {
            with(|d| {
                if d.over_popup || matches!(d.popup, Popup::Menu { .. } | Popup::Stack { .. }) {
                    d.close_popup();
                } else {
                    d.open_menu(d.slot_at(d.laid(d.pointer).0 - d.row_left()));
                }
            });
        }
        WM_MOUSEWHEEL => {
            with(|d| d.scroll(if (w.0 >> 16) as i16 > 0 { -1 } else { 1 }));
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_HOTKEY => {
            with(|d| if d.keys { d.hide() } else { d.start_keys() });
        }
        FOCUS => focus(hwnd),
        HEARD => {
            with(|d| char::from_u32(w.0 as u32).map(|c| d.heard(c)));
        }
        FOCUS_PANEL => {
            if let Some(Some(p)) = with(|d| d.panel.as_ref().map(|p| p.hwnd)) {
                focus(p);
            }
        }
        WM_CHAR => {
            with(|d| d.keys.then(|| char::from_u32(w.0 as u32).map(|c| d.typed(c))));
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            with(|d| d.keys.then(|| d.key(VIRTUAL_KEY(w.0 as u16))));
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            with(|d| d.place(None));
        }
        // Signing out. Windows remembers the taskbar and the icons, so they are given back first.
        WM_ENDSESSION if w.0 != 0 => {
            with(|d| {
                d.config.replace_taskbar = false; // only here, not in the file
                d.taskbar.keep(false);
                d.taskbar.finish();
            });
        }
        WM_DESTROY => {
            with(|d| {
                d.close_settings();
                d.give_room_back();
                d.tray = None;
                d.taskbar.keep(false);
                d.taskbar.finish();
            });
            unsafe {
                let _ = RevokeDragDrop(hwnd);
                PostQuitMessage(0);
            }
        }
        m if m == SHELL.with(|s| *s) => {
            if w.0 == FLASH {
                with(|d| d.flashed(l.0));
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

pub fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let [_, watch, pid, before] = &args[..]
        && watch == "--watch"
    {
        if let (Ok(pid), Ok(before)) = (pid.parse(), before.parse()) {
            taskbar::watcher(pid, before);
        }
        return Ok(());
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(None)?;
        let _one = CreateMutexW(None, true, w!("lowdock"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }

        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance.into(), lpszClassName: w!("lowdock"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_panel), lpszClassName: w!("lowdock-settings"), ..class });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_status), lpszClassName: w!("lowdock-status"), ..class });
        let corner = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let status = CreateWindowExW(corner, w!("lowdock-status"), w!("lowdock clock"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None)?;
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("lowdock"), w!("lowdock"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None)?;
        let can_hide = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok();
        let _ = RegisterHotKey(Some(hwnd), HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'D' as u32);
        let _ = RegisterShellHookWindow(hwnd);
        let target: IDropTarget = crate::drop::Target.into();
        let _ = RegisterDragDrop(hwnd, &target);

        // The Start menu can take seconds to read
        let (send, finding) = channel();
        std::thread::spawn(move || {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            let _ = send.send(desktop::installed());
        });

        let drives: Arc<Mutex<Vec<(String, String)>>> = Default::default();
        let known = drives.clone();
        std::thread::spawn(move || {
            // Without this, Windows asks for a disk to be put in when a reader is empty
            let _ = windows::Win32::System::Diagnostics::Debug::SetThreadErrorMode(windows::Win32::System::Diagnostics::Debug::SEM_FAILCRITICALERRORS, None);
            loop {
                let now = desktop::drives();
                if *known.lock().unwrap() != now {
                    *known.lock().unwrap() = now;
                    PLUGGED.store(true, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });

        let config = Config::load();
        let pins = config.pinned.iter().map(|p| App { name: p.name.clone(), ..desktop::app_from(&p.path) }).collect();
        let used = std::fs::read_to_string(desktop::config_dir().join("used.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let now = Instant::now();
        let mut dock = Dock {
            hwnd,
            config,
            scale: 1.0,
            screen: RECT::default(),
            work: RECT::default(),
            at: POINT::default(),
            sheet: None,
            size: (0.0, 0.0),
            capture: None,
            capture_status: None,
            words: Words::default(),
            icons: HashMap::new(),
            thumbs: HashMap::new(),
            raw_theme: desktop::theme(),
            pins,
            installed: Vec::new(),
            finding: Some(finding),
            windows: Vec::new(),
            items: Vec::new(),
            front: 0,
            bin_full: false,
            used,
            files: Default::default(),
            drives,
            raised: false,
            cover: RefCell::new(None),
            at_login: desktop::starts_at_login(),
            start_apps: args.iter().any(|a| a == "--login"),
            media: Media::start(),
            sounds: Sounds::start(),
            pictures: Pictures::start(),
            taskbar: Taskbar::new(),
            tray: None,
            status: Status::new(status),
            hook: None,
            hovered: now,
            open: false,
            slide: 0.0,
            file: (String::new(), Instant::now()),
            pictured_at: 0.0,
            log: (String::new(), 0),
            mag: 0.0,
            cursor: 0.0,
            pointer: (-1.0, -1.0),
            hovering: false,
            over_popup: false,
            rising: false,
            files_over: false,
            keys: false,
            adding: false,
            countdown: None,
            sure: None,
            asked: now,
            focused: false,
            query: String::new(),
            popup: Popup::None,
            popup_rect: None,
            hits: Vec::new(),
            preview_since: None,
            at_edge: None,
            away: None,
            peek: None,
            launching: None,
            press: None,
            handled: false,
            drag: None,
            resize: None,
            wanting: Vec::new(),
            wanted_at: now - Duration::from_secs(5),
            panel: None,
            panel_pointer: (-1.0, -1.0),
            panel_hits: Vec::new(),
            sliding: None,
            scrolled: 0.0,
            hue: 0.6,
            light: 0.1,
            last_frame: now,
            looked: now,
            pictured: now,
            behind: None,
            behind_all: false,
            behind_new: false,
            can_hide,
            placed: Vec::new(),
            stale: false,
            dirty: true,
            room: (0, String::new()),
        };
        dock.taskbar.keep(dock.config.replace_taskbar);
        dock.place(None);
        dock.refresh_items();
        dock.look();
        dock.tick();
        DOCK.with(|d| *d.borrow_mut() = Some(dock));

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // Everything has been given back by now. Tidying up any further happens while Windows is already
        // closing the program, where it can get stuck, and then the dock couldn't be started again.
        let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0);
        Ok(())
    }
}
