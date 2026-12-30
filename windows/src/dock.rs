//! The dock: what is on it, how it is laid out, and what the pointer and the keyboard do.
//!
//! It is laid out as if at the bottom, `x` along the screen's edge and `y` towards it. On the left or
//! right, `to_window` turns that onto its side.

#[path = "pet.rs"]
pub mod pet;
#[path = "start.rs"]
pub mod start;
#[path = "sung.rs"]
pub mod sung;
#[path = "told.rs"]
pub mod told;

use crate::{
    aside,
    tools::{Action, Tool},
    canvas::{Canvas, Colour, Picture, Rect, UNUSED},
    config::{self, Config, PRESETS, Pin},
    desktop::{self, App, File, Sheet, Window, Words},
    icons, lyrics,
    media::{self, Media, Playing},
    mirror::Mirror,
    pictures::{Pictures, What},
    search,
    sound::{self, Sounds},
    status::Status,
    taskbar::{self, Taskbar},
    tasks::{self, Task},
    tray::{self, Tray},
    updates::Updates,
    view::{Do, Geometry, Hits, Slide},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::*, Ole::*, Memory::{GetProcessHeap, HEAP_FLAGS, HeapCompact}, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    App,
    Divider,
    /// The Start button
    Start,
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
    /// One of settings::PAGES
    Setting(usize),
    /// A folder of pinned apps, by name
    Group(String),
    /// One of the everyday tools
    Tool(Tool),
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
        match &self.kind {
            Kind::Media => "&media".into(),
            Kind::Group(name) => format!("/{name}"),
            Kind::Tool(t) => t.key().into(),
            _ => self.app.program.clone(),
        }
    }

    pub fn hidden(&self) -> bool {
        !self.windows.is_empty() && self.windows.iter().all(|w| unsafe { IsIconic(w.hwnd()).as_bool() })
    }
}

fn own_path() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Tells an icon from the others, also those that have no app
pub fn row_key(item: &Item) -> String {
    let key = item.key();
    if key.is_empty() { format!("{:?}", item.kind) } else { key }
}

pub struct Row {
    pub text: String,
    pub checked: bool,
    pub swatch: Option<Colour>,
    /// Over what follows, and not to be chosen
    pub heading: bool,
    /// The program whose volume this row's slider is for
    pub volume: Option<String>,
    act: Act,
}

impl Row {
    pub fn picks(&self) -> bool {
        !self.text.is_empty() && !self.heading
    }

    pub fn tall(&self) -> f32 {
        if self.text.is_empty() { 9.0 } else if self.heading { 26.0 } else { 30.0 }
    }

    /// In the font Windows has for signs
    pub fn sign(&self) -> Option<char> {
        Some(match &self.act {
            Act::Add => '\u{e710}',
            Act::Flip(_) if self.text.starts_with("Remove") => '\u{e77a}',
            Act::Colours => '\u{e790}',
            Act::Settings => '\u{e713}',
            Act::TaskManager => '\u{e9d9}',
            Act::Start => '\u{e80f}',
            Act::Keys(VK_D) => '\u{e7f4}',
            Act::Keys(VK_TAB) => '\u{e7c4}',
            Act::Keys(VK_I) => '\u{e713}',
            Act::Keys(VK_R) => '\u{e756}',
            Act::Keys(VK_X) => '\u{e90f}',
            Act::Task(t) if t.is_file() => '\u{e8a5}',
            Act::QuickSettings => '\u{e9e9}',
            Act::Notifications => '\u{e787}',
            Act::Leave | Act::Quit(_) => '\u{e711}',
            Act::OpenBin | Act::New(_) | Act::Activate(_) => '\u{e8a7}',
            Act::AskEmpty | Act::Empty => '\u{e74d}',
            Act::OpenFolder(_) => '\u{e838}',
            Act::RemoveFolder(_) | Act::Unpin(_) => '\u{e77a}',
            Act::Pin(_) => '\u{e718}',
            Act::Mute(_) => '\u{e74f}',
            Act::Login(_) => '\u{e7e8}',
            Act::AtLogin(yes) => if *yes { '\u{e73e}' } else { '\u{e711}' },
            Act::Never(_) => '\u{e8f8}',
            Act::Hide(_) => '\u{e921}',
            Act::Show(_) => '\u{e7b3}',
            Act::Search => '\u{e721}',
            Act::Media(0) => '\u{e892}',
            Act::Media(1) => if self.text == "Pause" { '\u{e769}' } else { '\u{e768}' },
            Act::Media(_) => '\u{e893}',
            Act::Player => '\u{e8d6}',
            Act::PopOut(out) => if *out { '\u{e73f}' } else { '\u{e8a7}' },
            Act::Copy(_) => '\u{e8c8}',
            Act::MoveMenu(_) => '\u{e7c2}',
            Act::Minute => '\u{e916}',
            Act::Update => '\u{e896}',
            _ => return None,
        })
    }
}

pub enum Popup {
    None,
    Menu { rows: Vec<Row>, along: f32, chosen: Option<usize> },
    Stack { path: String, files: Vec<File>, along: f32, chosen: usize, first: usize },
    Preview { key: String, along: f32 },
    Start(Box<start::StartMenu>),
    Group { name: String, along: f32, chosen: Option<usize>, first: usize },
    Tool { id: Tool, along: f32, chosen: usize, first: usize },
}

#[derive(Clone)]
enum Act {
    Nothing,
    Add,
    Flip(fn(&mut Config) -> &mut bool),
    TaskManager,
    Colours,
    FollowTheme,
    Preset(usize),
    Look(usize),
    Settings,
    Start,
    /// The Windows key, with another
    Keys(VIRTUAL_KEY),
    Task(Task),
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
    /// Open an app that is kept in a folder
    GroupApp(String),
    /// An app out of a folder, with the folder's name
    TakeOut(String, String),
    /// Take every app out of a folder
    Ungroup(String),
    Login(String),
    /// The answer to whether the dock itself starts with Windows
    AtLogin(bool),
    Never(String),
    Hide(Vec<Window>),
    Show(Item),
    Quit(Vec<Window>),
    Search,
    Media(u8),
    Player,
    /// Off the dock, or back onto it if it is out already
    PopOut(bool),
    Activate(usize),
    Copy(String),
    MoveMenu(Vec<Window>),
    /// Windows, and where each goes: see desktop::arrange
    Arrange(Vec<(Window, usize)>),
    Eject(String),
    Minute,
    Update,
    Tool(Action),
}

/// Room on a screen that windows are kept off: how much, on which edge and of which screen
#[derive(Default)]
pub struct Room(i32, String, RECT);

impl Room {
    pub fn give_back(&mut self, hwnd: HWND) {
        if self.0 > 0 {
            let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() };
            icons::around(|| unsafe {
                tray::past(|| SHAppBarMessage(ABM_REMOVE, &mut bar));
            });
            *self = Self::default();
        }
    }

    pub fn make(&mut self, hwnd: HWND, screen: RECT, want: i32, position: &str) {
        if want == self.0 && (want == 0 || (position, screen) == (self.1.as_str(), self.2)) {
            return;
        }
        self.give_back(hwnd);
        if want == 0 {
            return;
        }
        unsafe {
            let edge = match position {
                "left" => ABE_LEFT,
                "right" => ABE_RIGHT,
                _ => ABE_BOTTOM,
            };
            let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uEdge: edge, ..Default::default() };
            if tray::past(|| SHAppBarMessage(ABM_NEW, &mut bar)) == 0 {
                return;
            }
            let narrow = |r: &mut RECT| match edge {
                ABE_LEFT => r.right = r.left + want,
                ABE_RIGHT => r.left = r.right - want,
                _ => r.top = r.bottom - want,
            };
            bar.rc = screen;
            narrow(&mut bar.rc);
            tray::past(|| SHAppBarMessage(ABM_QUERYPOS, &mut bar));
            narrow(&mut bar.rc);
            icons::around(|| {
                tray::past(|| SHAppBarMessage(ABM_SETPOS, &mut bar));
            });
            *self = Self(want, position.into(), screen);
        }
    }

    /// Windows takes the room off what it says is free, or is about to. This is that without it.
    pub fn without(&self, work: RECT, screen: RECT, position: &str) -> RECT {
        match position {
            _ if self.0 == 0 => work,
            "left" => RECT { left: (work.left - self.0).max(screen.left), ..work },
            "right" => RECT { right: (work.right + self.0).min(screen.right), ..work },
            _ => RECT { bottom: (work.bottom + self.0).min(screen.bottom), ..work },
        }
    }
}

pub struct Panel {
    hwnd: HWND,
    sheet: Sheet,
    at: (i32, i32),
}

pub struct Dock {
    pub hwnd: HWND,
    pub config: Config,
    /// The sound of the preview with this key, and when its bars last moved
    wave: Option<(String, crate::wave::Wave, Instant)>,
    pub bars: [f32; crate::wave::BARS],
    /// Where the bars are, and what is behind them
    pub bars_at: Option<(Rect, (usize, usize, Picture), Colour)>,
    pub dance: crate::dance::Dance,
    pub effects: crate::effects::Effects,
    pub sky: crate::sky::Sky,
    /// How long the docks on other screens took this time
    pub spent: Duration,
    /// Something fullscreen is on the screen the dock is on
    covered: bool,
    /// Every screen, as of a moment ago
    pub screens: Vec<(RECT, RECT, f32)>,
    /// Something fills a screen: a game, or a film
    pub filled: bool,
    /// That, and there is no dock to be seen
    asleep: bool,
    /// Icons that are being looked up
    pictures: Pictures,
    /// All that plays, while it dances
    music: Option<crate::wave::Wave>,
    pub told: told::Told,
    pub sung: sung::Sung,
    pub pet: pet::Pet,
    pub pet_look: Option<std::rc::Rc<pet::Look>>,
    /// Whether the other screens were just drawn for the music
    pub danced: bool,
    /// When it was last looked at what the dock uses and the processor time by then, and that in words
    pub usage: (Option<(Instant, u64)>, String),
    pub float: crate::float::Float,
    /// The icon that was clicked last, and when
    pub sprung: Option<(String, Instant)>,
    pub coming: crate::lively::Rising,
    /// The Start button: 0 closed, 1 open
    pub turn: crate::live::Spring,
    /// The icons as last drawn, and one that was taken away since: where it was, and since when
    pub spots: Vec<(Item, Rect)>,
    pub popping: Option<(Item, Rect, Instant)>,
    /// How the icons get to their places, the name over one, a popup that goes, and colours that change
    pub row: crate::moves::Row,
    pub label: crate::moves::Label,
    pub going: Option<crate::moves::Going>,
    pub fade: crate::moves::Fade,
    pub knobs: crate::moves::Knobs,
    /// How fast the dock comes up or goes
    pub slide_speed: f32,
    /// While it is drawn for another screen
    pub staged: bool,
    /// How long the last frame took
    step: f32,
    pub scale: f32,
    pub screen: RECT,
    /// Without the taskbar and room made for the dock itself
    pub work: RECT,
    pub at: POINT,
    pub sheet: Option<Sheet>,
    /// Where the window was when all of it was last shown
    pub shown_at: Option<POINT>,
    /// The empty dock as last drawn, and what it was drawn with
    pub kept: RefCell<Vec<crate::view::Layer>>,
    /// The dock's own marks and icons, drawn once and kept
    pub own: RefCell<crate::marks::Cache>,
    pub size: (f32, f32),
    capture: Option<Sheet>,
    capture_status: Option<Sheet>,
    pub words: Words,
    pub lyrics: lyrics::Lyrics,
    pub icons: HashMap<String, Option<Rc<Picture>>>,
    pub thumbs: HashMap<String, Option<Rc<Picture>>>,
    pub raw_theme: (bool, u32),

    pub pins: Vec<App>,
    pub installed: Vec<App>,
    finding: Option<Receiver<Vec<App>>>,
    pub windows: Vec<Window>,
    pub items: Vec<Item>,
    pub front: isize,
    pub bin_full: bool,
    used: HashMap<String, u32>,
    files: Arc<Mutex<Vec<String>>>,
    pub drives: Arc<Mutex<Vec<(String, String)>>>,
    /// A menu, preview or the like was open when last looked
    raised: bool,
    /// The cover the colours came from, and those
    pub cover: RefCell<Option<(Arc<Picture>, config::Cover)>>,
    pub at_login: bool,
    /// Until when to wait with asking about that, if it's still to be asked
    ask_login: Option<Instant>,
    /// Websites whose icon has been asked for
    sites_asked: std::collections::HashSet<String>,
    start_apps: bool,

    media: Media,
    sounds: Sounds,
    pub views: crate::thumbs::Thumbs,
    taskbar: Taskbar,
    tray: Option<Tray>,
    pub status: Status,
    hook: Option<HHOOK>,
    hovered: Instant,

    pub open: bool,
    pub slide: f32,
    pub mag: f32,
    pub cursor: f32,
    /// In the window
    pub pointer: (f32, f32),
    pub hovering: bool,
    pub over_popup: bool,
    rising: bool,
    pub files_over: bool,
    pub keys: bool,
    pub adding: bool,
    pub countdown: Option<Countdown>,
    /// Asked for once; restarting and the like want Enter twice
    sure: Option<usize>,
    asked: Instant,
    files_asked: bool,
    focused: bool,
    pub query: String,
    pub popup: Popup,
    pub popup_rect: Option<Rect>,
    pub hits: Hits,
    preview_since: Option<(String, Instant)>,
    at_edge: Option<Instant>,
    away: Option<Instant>,
    peek: Option<Instant>,
    pub launching: Option<(String, Instant)>,
    pub press: Option<(Option<usize>, f32, f32, Instant)>,
    /// A shelf file whose press may become an OLE drag out of the shelf
    shelf_press: Option<(usize, f32, f32)>,
    /// An app's volume slider being dragged: which program, its track, and the last value sent
    volume_drag: Option<(String, Rect, f32)>,
    /// Where the player beside the dock was pressed, which may become pulling it off
    pub player_press: Option<(f32, f32)>,
    /// How far the song is dragged to: the place of its line, and 0 to 1
    pub seeking: Option<(Rect, f32)>,
    /// Where the card of that player was drawn
    pub card_at: (f32, f32),
    /// The whole of what that was on, in the window, for as long as it is pulled
    pub float_from: Option<Rect>,
    handled: bool,
    pub drag: Option<String>,
    /// The app or folder that the dragged one would join
    pub drag_onto: Option<String>,
    /// What the dragged icon is over, and since when. Held there for a moment it would go into a folder with it
    drag_near: Option<(String, Instant)>,
    pub resize: Option<(f32, f32)>,
    pub wanting: Vec<isize>,
    pub wanted_at: Instant,
    began: Instant,

    pub panel: Option<Panel>,
    pub panel_pointer: (f32, f32),
    /// The weather town field in the settings has the keyboard
    pub place_focus: bool,
    pub panel_hits: Hits,
    sliding: Option<(Slide, Rect)>,
    /// Since when no button is down although it is still dragged
    slid: Option<Instant>,
    /// Which page of the settings is open, one of view::SETTINGS_PAGES
    pub page: usize,
    /// How far down the page of the settings is scrolled
    pub scrolled: f32,
    pub hue: f32,
    pub light: f32,

    pub last_frame: Instant,
    looked: Instant,
    pub pictured: Instant,
    /// The sound marks as last drawn, and when something that moves by itself was
    marks: Vec<(usize, u8, bool)>,
    moved: Instant,
    pub behind: Option<(Picture, Picture, (f32, f32))>,
    pub behind_all: bool,
    pub behind_new: bool,
    pub behind_moved: Instant,
    /// Whether Windows can leave the dock out of pictures of the screen; from Windows 10 2004
    pub can_hide: bool,
    pub placed: Vec<(isize, [i32; 4], bool)>,
    /// What the settings file holds
    file: String,
    /// The size the pictures of the icons were made for
    pictured_at: f32,
    log: (String, u32),
    pub stale: bool,
    pub dirty: bool,
    room: Room,
    pub mirrors: Vec<Mirror>,
    /// Every window of the dock's, to keep out of the pictures it takes
    pub all: Vec<HWND>,
    /// Which screen each window is on
    homes: Vec<(isize, i32, i32)>,
    /// The Start menu has pictures left to look up
    pub start_waits: bool,
    start_icons: start::Pictures,
    /// Of whoever is signed in, while the menu is open
    start_face: Option<Picture>,
    /// What the pointer rests on in a popup, whose name is cut short: that, since when, and whether it was shown
    pub resting_on: Option<(String, Instant, bool)>,
    pub updates: Updates,
    pub tools: crate::tools::Tools,
    /// When the stats and weather were last looked at
    tool_looked: Instant,
    /// Escape comes here
    escape: bool,
    /// What was beside the glass when it was last looked at, and how many times in a row that had changed
    pub seen: ([Vec<[u8; 4]>; 2], Instant),
    pub restless: u32,
    /// The last picture of what is behind didn't work out, and how many in a row
    missed: bool,
    misses: u32,
    /// How long the last one took
    glass_took: Duration,
    /// Since a window moved, or went away or came
    settling: Option<Instant>,
    /// What the bar in the corner was drawn with
    coloured: [f32; 20],
    /// Seconds left on the timer, as shown
    counted: i64,
    /// What programs put on their buttons, by window, and tray::CHANGES when that was looked up
    pub badges: HashMap<isize, tray::Badge>,
    pub badges_seen: u32,
    one_screen: bool,
}

/// The files to search have been looked up anew
static FOUND: AtomicBool = AtomicBool::new(false);
/// A drive has been put in or taken out
static PLUGGED: AtomicBool = AtomicBool::new(false);
thread_local!(static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) });

const HOTKEY: i32 = 1;
/// Escape, while a menu is open that was reached with the mouse
const ESCAPE: i32 = 2;
/// How tall a menu gets before it leaves out recent files
const MENU: f32 = 640.0;
const TICK: usize = 1;

fn row(text: impl Into<String>, act: Act) -> Row {
    Row { text: text.into(), checked: false, swatch: None, heading: false, volume: None, act }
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

    pub fn depth(&self) -> f32 {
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
    pub fn laid(&self, (x, y): (f32, f32)) -> (f32, f32) {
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
        if !self.engaged() || self.drag.is_some() || self.float.pulling {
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
        // On their way from where they were, on a dock that is still as wide as it was or a bit more
        let wide = self.row.wide.at;
        for i in 0..centres.len() {
            centres[i] += self.row.off(i) + wide / 2.0;
            scales[i] *= self.row.size(i);
        }
        Geometry { left: self.row_left() + self.cursor - anchor - wide / 2.0, width: x.max(self.row()) + wide, centres, scales }
    }

    /// Where the dock is when nothing is enlarged, as it is laid out
    pub fn resting(&self) -> Rect {
        let h = self.pill_height();
        Rect::new(self.row_left() - self.pad(), self.depth() - self.margin() - h, self.row() + self.pad() * 2.0, h)
    }

    pub fn dragged_out(&self) -> bool {
        self.laid(self.pointer).1 < self.depth() - self.margin() - self.pill_height() * 2.0
    }

    /// How high an icon is that hops, and how flat it is
    pub fn bounce(&self, item: &Item) -> (f32, f32) {
        use crate::moves::{CALLS, STARTS, hop};
        if let Some((p, at)) = &self.launching
            && *p == item.app.path
        {
            return hop(at.elapsed().as_secs_f32(), &STARTS);
        }
        let t = self.wanted_at.elapsed().as_secs_f32();
        let done = item.kind == Kind::Countdown && self.countdown.is_some_and(|c| c.told);
        if t < 1.8 && (done || item.windows.iter().any(|w| self.wanting.contains(&w.handle))) {
            return hop(t, &CALLS);
        }
        (0.0, 0.0)
    }

    /// Tells the icons where they belong now
    fn arrange(&mut self) {
        let mut dividers = self.items.iter().filter(|i| i.kind == Kind::Divider).count();
        let spots = (0..self.items.len())
            .map(|i| {
                let item = &self.items[i];
                let key = if item.kind == Kind::Divider {
                    dividers -= 1; // from the end, as the last one is always there
                    format!("|{dividers}")
                } else {
                    row_key(item)
                };
                (key, self.middle(i), self.in_use(item))
            })
            .collect();
        let glides = self.animates() && self.open && !self.pins_loading();
        self.row.set(spots, self.row(), [self.cell(), self.length(), self.scale], glides, !self.query.trim().is_empty());
    }

    /// The first moments, in which the icons are only found
    fn pins_loading(&self) -> bool {
        self.began.elapsed() < Duration::from_secs(3)
    }

    pub fn in_use(&self, item: &Item) -> bool {
        item.windows.iter().any(|w| w.handle == self.front)
    }

    /// How high the edge gets when it dances
    pub fn leap(&self) -> f32 {
        self.icon() * 0.8
    }

    /// How far that lifts an icon
    pub fn ride(&self, g: &Geometry, i: usize) -> f32 {
        let (left, right) = self.wings();
        // Not up behind its own menu
        if self.dance.amount <= 0.0 || !self.config.dance_icons || self.popup_open() && self.hot() == Some(i) {
            return 0.0;
        }
        self.dance.at((g.centres[i] + self.pad() + left) / (g.width + self.pad() * 2.0 + left + right)) * self.leap() * 0.85
    }

    /// What the weather has the glass show now
    fn sky_kind(&self) -> &'static str {
        if !self.config.weather_glass || !self.open || self.effects.light {
            return "";
        }
        if let Some(k) = self.sky.pretend {
            return k;
        }
        self.tools.weather.now.as_ref().map_or("", |n| crate::weather::sky(n.code, n.day))
    }

    /// Only moves the weather on the glass, and only when nothing else is over the dock or moving it
    fn follow_sky(&mut self, now: Instant) -> Option<[usize; 4]> {
        let kind = self.sky_kind();
        if kind.is_empty() {
            if !self.sky.kind().is_empty() {
                self.sky.stop();
                self.dirty = true;
            }
            return None;
        }
        if kind == "sun" && self.sky.kind() == "sun" {
            return None;
        }
        let r = self.sky_pill();
        let free = !self.popup_open() && !self.keys && self.drag.is_none() && self.resize.is_none() && !self.told.blob.out();
        match self.sky.follow(kind, r, self.scale, now, free) {
            crate::sky::Moved::None => None,
            crate::sky::Moved::Whole => {
                self.dirty = true;
                None
            }
            crate::sky::Moved::Part(part) => Some(part),
        }
    }

    /// Only while the page of the settings that shows it is open
    fn follow_usage(&mut self) {
        if self.panel.is_none() || self.page != 5 {
            self.usage.0 = None;
            return;
        }
        if self.usage.0.is_some_and(|u| u.0.elapsed() < Duration::from_secs(2)) {
            return;
        }
        let (spent, bytes) = desktop::own_use();
        let now = Instant::now();
        if let Some((at, before)) = self.usage.0.replace((now, spent)) {
            let part = (spent - before) as f64 / 1e7 / now.duration_since(at).as_secs_f64() * 100.0;
            self.usage.1 = format!("{part:.1}% of one core, {} MB", bytes >> 20);
            self.draw_panel();
        }
    }

    /// Listens while something plays and the dock is in sight. Without that it settles.
    fn follow_music(&mut self, step: f32) {
        // Lightly the other screens stand still, and nobody looks at the one over a game. Beside a game they do.
        let seen = self.open && !self.covered || !self.effects.light && self.mirrors.iter().any(|m| m.shown);
        let on = self.config.dance && seen && (self.playing().is_some_and(|p| p.playing) || crate::wave::pretend());
        if on != self.music.is_some() {
            if on && (self.dance.amount <= 0.0 || self.dance.poked) {
                self.dance = Default::default();
            }
            self.music = on.then(|| crate::wave::Wave::of(None));
        }
        if !on && self.dance.amount <= 0.0 {
            return;
        }
        let to = on as u8 as f32;
        self.dance.amount += (to - self.dance.amount) * (1.0 - (-10.0 * step).exp());
        if (to - self.dance.amount).abs() < 0.004 {
            self.dance.amount = to;
        }
        let now = self.music.as_ref().map_or([0.0; crate::wave::BARS], |w| *w.now.lock().unwrap());
        self.dance.hear(&now, step.max(0.001));
        self.dance.go(step.max(0.001));
        // Also the last time, to draw it flat
        let high = self.leap();
        if self.dance.moved(high) {
            self.dirty |= self.slide > 0.0;
            if !self.effects.light && !self.dance.poked {
                // The other screens just as often, as half of it looks like it stutters. If that takes long, all go slower.
                let since = Instant::now();
                self.dance_mirrors();
                self.spent = since.elapsed();
            }
        }
    }

    pub fn playing(&self) -> Option<Playing> {
        self.told.song.clone().or_else(|| self.media.now.lock().unwrap().clone())
    }

    /// What the app with this key plays, or has paused
    pub fn media_of(&self, key: &str) -> Option<Playing> {
        let program = &self.items.iter().find(|i| i.kind == Kind::App && i.key() == key)?.app.program;
        self.media.of(program).filter(|p| p.can[1])
    }

    pub fn loudness(&self, item: &Item) -> Option<(f32, bool)> {
        if !self.config.sounds || item.kind != Kind::App {
            return None;
        }
        self.sounds.now.lock().unwrap().get(&item.app.program).map(|(p, _, m)| ((p.sqrt() * 1.2).min(1.0), *m))
    }

    /// How loud an app is and whether it is muted, if it has a sound stream
    pub fn app_volume(&self, program: &str) -> Option<(f32, bool)> {
        self.sounds.now.lock().unwrap().get(program).map(|(_, v, m)| (*v, *m))
    }

    /// The program that plays what Windows says is playing
    pub fn playing_program(&self) -> Option<String> {
        let p = self.playing()?;
        let id = p.app.to_lowercase();
        let found = self.sounds.now.lock().unwrap().keys().find(|k| media::plays(&id, k)).cloned();
        if found.is_some() {
            return found;
        }
        self.windows.iter().find(|w| media::plays(&id, &w.program)).map(|w| w.program.clone())
    }

    /// Which icons have a sound mark, and how high its bars are, to the nearest pixel or so
    fn marks(&self) -> Vec<(usize, u8, bool)> {
        let one = |(i, item)| self.loudness(item).filter(|l| l.1 || l.0 > 0.01).map(|(loud, muted)| (i, if muted { 0 } else { (loud * 9.0).round() as u8 }, muted));
        let mut all: Vec<_> = self.items.iter().enumerate().filter_map(one).collect();
        // The buttons of what the preview is of
        if let Popup::Preview { key, .. } = &self.popup {
            if key == "&media" {
                all.extend(self.playing().map(|p| (p.now() as usize, 0, p.playing)));
                if let Some(p) = self.playing().filter(|_| self.config.lyrics) {
                    self.lyrics.want(&p);
                    all.extend(self.words_now(&p).map(|w| (w.1.map_or(0, |i| i + 1), 1, true)));
                }
            }
            all.extend(self.media_of(key).map(|p| (usize::MAX, p.can.iter().fold(0, |n, c| n * 2 + *c as u8), p.playing)));
            let program = if key.as_str() == "&media" { self.playing_program() } else { self.items.iter().find(|i| i.key() == key.as_str()).map(|i| i.app.program.clone()) };
            if let Some(program) = program.filter(|p| self.config.sounds && self.app_volume(p).is_some()) {
                let (v, m) = self.app_volume(&program).unwrap_or((0.0, false));
                all.push((usize::MAX - 1, (v * 100.0).round() as u8, m));
            }
        }
        if let Popup::Menu { rows, .. } = &self.popup {
            for row in rows {
                if let Some(program) = &row.volume {
                    let (v, m) = self.app_volume(program).unwrap_or((0.0, false));
                    all.push((usize::MAX - 2, (v * 100.0).round() as u8, m));
                }
            }
        }
        all.extend(self.items.iter().enumerate().filter_map(|(i, item)| Some((i, (self.turned(item)? * 100.0) as u8, true))));
        all.extend(self.told.marks(self.playing()));
        // And how far what's playing is
        all.extend(self.playing().filter(|_| self.config.media).map(|p| (p.title.len(), (p.now() / p.length.max(1.0) * 40.0) as u8, p.playing)));
        all
    }

    /// How loud an app is, for a moment after it was made louder or softer by itself
    pub fn turned(&self, item: &Item) -> Option<f32> {
        let last = self.sounds.turned.lock().unwrap();
        last.as_ref().filter(|t| item.kind == Kind::App && t.0 == item.app.program && t.2.elapsed() < Duration::from_millis(1500)).map(|t| t.1)
    }

    /// The words of what plays, and which line of them is sung now
    pub fn words_now(&self, p: &Playing) -> Option<(Arc<Vec<lyrics::Line>>, Option<usize>)> {
        let lines = if self.config.lyrics { self.lyrics.of(p)? } else { return None };
        let at = lyrics::at(&lines, p.now() + 0.15);
        Some((lines, at))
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
            Kind::Tool(t) => self.tools.name_of(*t, &self.config),
            Kind::Countdown => self.countdown.map_or(String::new(), |c| if c.left() > 0.0 { format!("{} left", search::clock(c.left().ceil() as u32)) } else { "Time's up".into() }),
            Kind::Do(n) if self.sure == Some(*n) => format!("Press Enter again to {}", search::ACTIONS[*n].0.to_lowercase()),
            _ => match self.turned(&self.items[i]) {
                Some(v) => format!("{}  {:.0}%", self.items[i].app.name, v * 100.0),
                None => self.items[i].app.name.clone(),
            },
        }
    }

    // ---- Where it goes ----

    fn live(&self) -> bool {
        self.glassy() && self.config.live_glass && self.can_hide
    }

    /// Nothing has moved behind the live glass for a while, so it looks less often
    fn calm(&self) -> bool {
        self.live() && !self.stale && self.behind.is_some() && self.behind_moved.elapsed() > Duration::from_secs(1)
    }

    /// Whether what is behind shows bent. Lightly the dock is only see-through, for which no pictures are taken.
    pub fn glassy(&self) -> bool {
        self.config.glass && !self.effects.light
    }

    fn effects_changed(&mut self) {
        (self.behind, self.status.behind, self.capture, self.capture_status) = (None, None, None, None);
        (self.behind_all, self.missed, self.misses) = (false, false, 0);
        self.hide_from_pictures(self.live());
        self.kept.take();
        self.forget_mirror_glass();
        self.status.beside = (f32::NAN, 0.0, 0.0);
        (self.stale, self.dirty) = (true, true);
    }

    /// Something happened to a window, so a game may have ended
    fn wake(&mut self) {
        if std::mem::take(&mut self.asleep) {
            aside::rest(false);
            self.media.ask(media::Ask::Wake);
            self.looked = self.looked.checked_sub(Duration::from_secs(5)).unwrap_or(self.looked);
            unsafe {
                SetTimer(Some(self.hwnd), TICK, 15, None);
            }
        }
    }

    /// Windows slept, or the screens changed: forget old pictures, find screens and taskbar again, and draw at once
    fn came_back(&mut self) {
        self.last_frame = Instant::now();
        (self.behind, self.status.behind, self.capture, self.capture_status) = (None, None, None, None);
        self.kept.take();
        self.status.beside = (f32::NAN, 0.0, 0.0);
        self.place(None);
        self.reset_mirrors();
        self.wake();
        self.look();
        self.refresh_items();
        self.media.ask(media::Ask::Wake);
        self.sounds.ask(sound::Ask::Wake);
        self.stale = true;
        self.dirty = true;
        unsafe {
            SetTimer(Some(self.hwnd), TICK, 15, None);
        }
    }

    fn hide_from_pictures(&self, yes: bool) {
        unsafe {
            for h in self.all.iter().copied().chain(self.views.windows()) {
                let _ = SetWindowDisplayAffinity(h, if yes { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
            }
        }
    }

    /// Makes the window fit a screen
    pub fn place(&mut self, screen: Option<RECT>) {
        self.hide_from_pictures(self.live());
        let wanted = screen.unwrap_or(self.screen);
        self.screens = desktop::screens();
        let find = || {
            let all = desktop::screens();
            all.iter().find(|s| s.0 == wanted).or(all.first()).copied()
        };
        let Some(found) = find() else { return };
        let was = (self.screen, self.scale, self.at, self.size);
        if found.2 != self.scale {
            self.scale = found.2;
            self.icons.clear();
            self.thumbs.clear();
        }
        if self.screen != found.0 {
            self.room.give_back(self.hwnd);
        }
        self.screen = found.0;
        self.make_room();
        self.work = find().map_or(found.1, |f| f.1);
        let room = self.mirrors.iter().find(|m| m.is_on(&self.screen)).map_or(&self.room, |m| &m.room);
        self.work = room.without(self.work, self.screen, &self.config.position);
        let (at, w, h) = self.window_in(self.work, self.scale, None);
        self.at = at;
        if self.sheet.as_ref().is_none_or(|k| (k.w, k.h) != (w as usize, h as usize)) {
            self.sheet = Sheet::new(w as usize, h as usize).ok();
            self.shown_at = None;
        }
        self.size = (w as f32, h as f32);
        // Windows says for all kinds of settings that they changed, and then what it had will do until it looks again
        if was != (self.screen, self.scale, self.at, self.size) {
            self.behind = None;
            self.behind_all = false;
        }
        self.stale = true;
        self.kept.take();
        self.status.beside = (f32::NAN, 0.0, 0.0);
        self.dirty = true;
    }

    fn wants_room(&self) -> bool {
        self.config.make_room && !self.config.auto_hide
    }

    /// An always shown dock is an "app bar", which windows are kept off, like the taskbar. With one on every
    /// screen, each keeps its own room.
    fn make_room(&mut self) {
        let want = if !self.wants_room() { 0 } else { ((self.config.icon_size + 24.0) * self.scale + self.margin() * 2.0) as i32 };
        let place = self.config.position.clone();
        if self.mirrors.is_empty() {
            return self.room.make(self.hwnd, self.screen, want, &place);
        }
        self.room.give_back(self.hwnd);
        for m in &mut self.mirrors {
            m.make_room(want, &place);
        }
    }

    /// Where the window goes so that the dock is on the edge, and its size. It is as deep as popups need,
    /// if nothing else is asked for.
    pub fn window_in(&self, work: RECT, scale: f32, deep: Option<i32>) -> (POINT, i32, i32) {
        let (ww, wh) = (work.right - work.left, work.bottom - work.top);
        let s = |v: f32| (v * scale) as i32;
        let deep = deep.unwrap_or(s(800.0));
        let (w, h) = if self.sideways() { (deep.min(ww - 40), wh) } else { (ww.min(s(1700.0)), deep.min(wh - 40)) };
        let (w, h) = (w.max(60), h.max(60));
        let at = match self.config.position.as_str() {
            "left" => POINT { x: work.left, y: work.top },
            "right" => POINT { x: work.right - w, y: work.top },
            _ => POINT { x: (work.left + work.right - w) / 2, y: work.bottom - h },
        };
        (at, w, h)
    }

    // ---- What is on it ----

    fn has_start(&self) -> bool {
        self.config.start && self.config.replace_taskbar
    }

    /// Only this one dock, on one screen
    fn mirrors_off(&self) -> bool {
        !self.every() || self.one_screen
    }

    pub fn refresh_items(&mut self) {
        self.dirty = true;
        if !self.query.trim().is_empty() {
            self.items = self.found();
            self.arrange();
            return;
        }
        let mut items: Vec<Item> = Vec::new();
        let mut shown_groups: Vec<String> = Vec::new();
        for app in &self.pins {
            if let Some(g) = self.config.groups.iter().find(|g| g.apps.iter().any(|p| *p == app.path)) {
                if !shown_groups.iter().any(|n| *n == g.name) {
                    shown_groups.push(g.name.clone());
                    let mut i = Item::plain(Kind::Group(g.name.clone()), &g.name);
                    i.pinned = true;
                    items.push(i);
                }
                continue;
            }
            items.push(Item { kind: Kind::App, app: app.clone(), windows: Vec::new(), pinned: true });
        }
        let first = self.has_start() as usize;
        if first > 0 {
            items.insert(0, Item::plain(Kind::Start, "Start"));
        }
        let pinned = items.len();
        let own = !self.mirrors_off() && self.config.own_windows;
        let here = |w: &Window| self.homes.iter().find(|h| h.0 == w.handle).is_none_or(|h| (h.1, h.2) == (self.screen.left, self.screen.top));
        for w in &self.windows {
            if self.config.ignored.contains(&w.program) {
                continue;
            }
            let kept = self.pins.iter().any(|a| desktop::same(&a.program, &w.program));
            if own && !here(w) {
                // One that is kept on the dock still goes to its windows on another screen if it has none here
                if !kept || self.windows.iter().any(|o| desktop::same(&o.program, &w.program) && here(o)) {
                    continue;
                }
            }
            let group = self.pins.iter().find(|a| desktop::same(&a.program, &w.program))
                .and_then(|a| self.config.groups.iter().find(|g| g.apps.iter().any(|p| *p == a.path)).map(|g| g.name.clone()));
            if let Some(name) = group
                && let Some(i) = items.iter_mut().find(|i| matches!(&i.kind, Kind::Group(n) if *n == name))
            {
                i.windows.push(w.clone());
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
        if pinned > first && items.len() > pinned {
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
        for tool in crate::tools::Tools::ids(&self.config) {
            let name = self.tools.name_of(tool, &self.config);
            places.push(Item::plain(Kind::Tool(tool), &name));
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
        self.arrange();
    }

    fn found(&self) -> Vec<Item> {
        let wanted = self.query.trim().to_lowercase();
        let mut found: Vec<(u32, Item)> = Vec::new();
        let mut consider = |app: &App, pinned: bool| {
            let windows: Vec<Window> = self.windows.iter().filter(|w| desktop::same(&w.program, &app.program)).cloned().collect();
            let titled = wanted.len() > 1 && windows.iter().any(|w| w.title.to_lowercase().contains(&wanted));
            let score = search::score(&app.name, &wanted).max(if titled { 55 } else { 0 });
            // After the apps themselves, unless that is what was asked for
            let score = if score < 120 && !wanted.contains(' ') && search::beside_an_app(&app.name) { score / 4 } else { score };
            if score > 0 && !found.iter().any(|(_, i)| i.app.name.eq_ignore_ascii_case(&app.name)) {
                let score = score + self.used.get(&app.path).copied().unwrap_or(0).min(9) + if windows.is_empty() { 0 } else { 5 };
                found.push((score, Item { kind: Kind::App, app: app.clone(), windows, pinned }));
            }
        };
        self.pins.iter().for_each(|a| consider(a, true));
        self.installed.iter().for_each(|a| consider(a, false));
        self.items.iter().filter(|i| !i.pinned && !i.windows.is_empty()).for_each(|i| consider(&i.app, false));
        // Nothing close enough: perhaps one letter was wrong
        if wanted.chars().count() > 3 && !found.iter().any(|(s, _)| *s >= 60) {
            let slipped = |name: &str| name.to_lowercase().split([' ', '-', '_', '.']).any(|w| search::slipped(w, &wanted));
            let mut try_one = |app: &App, pinned: bool| {
                if found.iter().any(|(_, i)| i.app.name.eq_ignore_ascii_case(&app.name)) || !slipped(&app.name) {
                    return;
                }
                let windows: Vec<Window> = self.windows.iter().filter(|w| desktop::same(&w.program, &app.program)).cloned().collect();
                let score = 45 + self.used.get(&app.path).copied().unwrap_or(0).min(9);
                found.push((score, Item { kind: Kind::App, app: app.clone(), windows, pinned }));
            };
            self.pins.iter().for_each(|a| try_one(a, true));
            self.installed.iter().for_each(|a| try_one(a, false));
        }
        if !self.adding {
            found.extend(crate::settings::find(&wanted).into_iter().map(|(score, n)| (score, Item::plain(Kind::Setting(n), crate::settings::PAGES[n].0))));
        }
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
        let names: Vec<String> = found.iter().map(|(_, i)| i.app.name.to_lowercase()).collect();
        items.extend(found.into_iter().take(7).map(|(_, i)| i));
        if !self.adding && self.config.search_files {
            for path in search::files(&self.files.lock().unwrap(), q, (7 - apps).max(2)) {
                let name = path.rsplit('\\').next().unwrap_or(path);
                // A shortcut goes by its own name, and one to an app that was found already isn't worth showing
                let name = name.strip_suffix(".lnk").or(name.strip_suffix(".url")).unwrap_or(name);
                if names.contains(&name.to_lowercase()) {
                    continue;
                }
                let mut i = Item::plain(Kind::File, name);
                i.app.path = path.into();
                items.push(i);
            }
        }
        items.extend(after);
        let last = if self.adding { format!("Add \u{201c}{q}\u{201d}") } else { format!("Search the web for \u{201c}{q}\u{201d}") };
        items.push(Item::plain(Kind::Web(q.into()), &last));
        items
    }

    fn picture_size(&self) -> usize {
        (self.icon() * self.config.scale()).ceil() as usize
    }

    pub fn has_picture(&self, item: &Item) -> bool {
        self.icons.contains_key(&format!("{}\n{}", item.app.path, self.picture_size()))
    }

    pub fn picture_of(&mut self, item: &Item) -> Option<Rc<Picture>> {
        let key = match &item.kind {
            Kind::App | Kind::Folder | Kind::File | Kind::Drive => item.app.path.clone(),
            Kind::Bin => format!("|bin{}", self.bin_full),
            _ => return None,
        };
        let size = self.picture_size();
        let sized = format!("{key}\n{size}");
        if let Some(p) = self.icons.get(&sized) {
            return p.clone();
        }
        let what = if item.kind == Kind::Bin { What::Bin(self.bin_full) } else { What::App(key.clone(), item.app.program.clone()) };
        self.pictures.ask(&key, size, what);
        self.pictures.before(&key)
    }

    /// The pinned apps of a folder, in the order the folder lists them
    pub fn group_apps(&self, name: &str) -> Vec<App> {
        self.config
            .groups
            .iter()
            .find(|g| g.name == name)
            .map(|g| g.apps.iter().filter_map(|p| self.pins.iter().find(|a| a.path == *p).cloned()).collect())
            .unwrap_or_default()
    }

    /// A picture of an app kept in a folder, at the size icons are drawn
    pub fn picture_for(&mut self, path: &str, program: &str) -> Option<Rc<Picture>> {
        let size = self.picture_size();
        let sized = format!("{path}\n{size}");
        if let Some(p) = self.icons.get(&sized) {
            return p.clone();
        }
        self.pictures.ask(path, size, What::App(path.into(), program.into()));
        self.pictures.before(path)
    }

    /// Takes an app out of every folder. One app left alone comes out too, as on Linux; `pinned` keeps it.
    fn remove_from_groups(&mut self, path: &str) {
        let mut empty = Vec::new();
        for (i, g) in self.config.groups.iter_mut().enumerate() {
            if g.apps.iter().any(|a| a == path) {
                g.apps.retain(|a| a != path);
                if g.apps.len() <= 1 {
                    empty.push(i);
                }
            }
        }
        for i in empty.into_iter().rev() {
            self.config.groups.remove(i);
        }
    }

    /// Puts a pinned app into a folder, or into a new one with another pinned app at `target`.
    fn join_group(&mut self, path: &str, target: &str) {
        if path == target || !self.pins.iter().any(|a| a.path == path) {
            return;
        }
        if let Some(name) = target.strip_prefix('/') {
            if !self.config.groups.iter().any(|g| g.name == name) {
                return;
            }
            if self.config.groups.iter().any(|g| g.name == name && g.apps.iter().any(|a| a == path)) {
                return;
            }
            self.remove_from_groups(path);
            if let Some(g) = self.config.groups.iter_mut().find(|g| g.name == name) {
                g.apps.push(path.to_string());
            }
        } else if self.pins.iter().any(|a| a.path == target) {
            let existing = self.config.groups.iter().find(|g| g.apps.iter().any(|a| a == target)).map(|g| g.name.clone());
            if existing.as_ref().is_some_and(|name| self.config.groups.iter().any(|g| g.name == *name && g.apps.iter().any(|a| a == path))) {
                return;
            }
            self.remove_from_groups(path);
            if let Some(name) = existing {
                if let Some(g) = self.config.groups.iter_mut().find(|g| g.name == name) {
                    g.apps.push(path.to_string());
                }
            } else {
                let mut name = "Folder".to_string();
                let mut n = 2;
                while self.config.groups.iter().any(|g| g.name == name) {
                    name = format!("Folder {n}");
                    n += 1;
                }
                self.config.groups.push(config::Group { name, apps: vec![target.to_string(), path.to_string()] });
            }
        }
    }

    fn take_out_of_group(&mut self, group: &str, path: &str) {
        if let Some(g) = self.config.groups.iter_mut().find(|g| g.name == group) {
            g.apps.retain(|a| a != path);
        }
        if self.config.groups.iter().any(|g| g.name == group && g.apps.len() <= 1) {
            self.config.groups.retain(|g| g.name != group);
        }
    }

    /// Icons and the like that have been found
    fn take_pictures(&mut self) {
        let all = self.pictures.come();
        if all.is_empty() {
            return;
        }
        for f in all {
            // Once, while the dock runs. Until it's there, and if there is none, it's the browser's.
            if let Some(address) = f.site.filter(|a| self.sites_asked.insert(a.clone())) {
                crate::sites::ask(&address);
            }
            if let Some(path) = f.key.strip_prefix("|file") {
                if matches!(self.popup, Popup::Stack { .. } | Popup::Start(_) | Popup::Tool { .. }) {
                    if self.thumbs.len() >= 32 && !matches!(self.popup, Popup::Start(_)) {
                        self.thumbs.clear();
                    }
                    self.thumbs.insert(path.into(), f.picture);
                }
                continue;
            }
            // Other screens can have another size
            let sized = format!("{}\n{}", f.key, f.size);
            self.share_with_mirrors(&sized, &f.picture);
            self.icons.insert(sized, f.picture);
        }
        self.dirty = true;
        if !self.pictures.waits() {
            self.pictures.tidy();
            self.redo_mirrors();
        }
    }

    /// The small picture of a file, once it has been found
    pub fn thumb(&mut self, path: &str) -> Option<Rc<Picture>> {
        if let Some(p) = self.thumbs.get(path) {
            return p.clone();
        }
        self.pictures.ask(&format!("|file{path}"), (56.0 * self.scale) as usize * 2, What::File(path.into()));
        None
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

    pub fn show(&mut self) {
        self.away = None;
        if !self.open {
            self.open = true;
            if self.slide <= 0.0 {
                // What is behind it is looked at before it moves, as it would stand still for that halfway up
                (self.behind, self.behind_all) = (None, false);
                if self.glassy() {
                    self.look_behind();
                }
                self.last_frame = Instant::now();
            } else {
                self.stale = true;
            }
            self.dirty = true;
            if self.slide < 0.4 && self.animates() {
                self.row.arrive(self.cursor - self.row() / 2.0);
            }
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    fn close_popup(&mut self) {
        if self.popup_open() {
            if matches!(self.popup, Popup::Start(_)) {
                self.drop_start_icons();
                self.start_waits = false;
            }
            self.keep_going();
            self.popup = Popup::None;
            self.popup_rect = None;
            self.shelf_press = None;
            self.volume_drag = None;
            self.player_press = None;
            self.resting_on = None;
            self.behind_all = false; // the next one may be over something else
            self.hits.clear();
            if self.going.is_some() { self.views.leave() } else { self.views.clear() }
            self.thumbs.clear();
            self.dirty = true;
        }
    }

    /// Keeps how the popup looks, for the moment in which it goes back to the dock
    fn keep_going(&mut self) {
        self.going = None;
        if !self.animates() || !self.open || self.keys && !matches!(self.popup, Popup::Start(_)) {
            return;
        }
        let (Some(r), s) = (self.popup_rect, self.scale) else { return };
        let Some(sheet) = self.sheet.as_mut() else { return };
        // With its shadow, but without the dock
        let (g, n) = (18.0 * s, 4.0 * s);
        let (l, b, rt) = match self.config.position.as_str() {
            "left" => (n, g, g),
            "right" => (g, g, n),
            _ => (g, n, g),
        };
        let (w, h) = (sheet.w, sheet.h);
        let (x, y, look) = Canvas::new(w, h, sheet.pixels(), UNUSED).copy(&Rect::new(r.x - l, r.y - g, r.w + l + rt, r.h + g + b));
        let pour = crate::lively::Pour { r, icon: self.coming.icon, down: self.down() };
        let at = Rect::new(x as f32, y as f32, look.w as f32, look.h as f32);
        self.going = Some(crate::moves::Going { look, at, pour, since: Instant::now(), shrinks: !matches!(self.popup, Popup::Preview { .. }) });
    }

    /// All the small movements of the dock itself. Says whether something moved
    fn move_things(&mut self, step: f32) -> bool {
        if !self.animates() {
            self.going = None;
            self.views.fade(1.0, 0.0);
            self.label.still();
            self.row.rest();
            if self.dirty {
                self.fade.set(self.plain_theme(), false, self.last_frame);
            }
            return false;
        }
        let near = 0.12;
        let pressed = self.press.as_ref().and_then(|p| p.0).filter(|_| self.drag.is_none());
        let mut row = std::mem::take(&mut self.row);
        let mut on = row.go(|i| self.items.get(i).is_some_and(|i| self.in_use(i)), pressed, near, step, Instant::now());
        self.row = row;
        on |= self.label.go(0.4, step);
        // One more time once it is gone
        on |= self.going.is_some();
        self.going.take_if(|g| g.now().is_none());
        if self.dirty || self.fade.on() {
            on |= self.fade.set(self.plain_theme(), self.open && self.sliding.is_none(), self.last_frame);
        }
        let here = if matches!(self.popup, Popup::Preview { .. }) { self.coming.shown(self.last_frame) } else { 1.0 };
        self.views.fade(here, self.going.as_ref().and_then(|g| g.now()).map_or(0.0, |g| g.1));
        on
    }

    /// One step of all that moves on a dock that nobody is at. Says whether it has yet to settle
    pub fn settle(&mut self, step: f32) -> bool {
        self.dirty = false;
        let mut on = self.squash_now() | self.popping.is_some() | self.move_things(step);
        self.launching.take_if(|l| l.1.elapsed() > Duration::from_millis(880));
        on |= self.launching.is_some();
        let to = self.open as u8 as f32;
        if !self.animates() {
            (self.turn, self.mag, self.slide, self.slide_speed) = (Default::default(), 0.0, to, 0.0);
            return false;
        }
        on |= self.turn.go(0.0, 260.0, 17.0, 0.004, step);
        on |= self.mag != 0.0;
        self.mag = if self.mag < 0.004 { 0.0 } else { self.mag * (-18.0 * step).exp() };
        on | self.slide_on(step)
    }

    /// Up with a little swing, and away without. Says whether it moved
    fn slide_on(&mut self, step: f32) -> bool {
        let step = step.min(crate::moves::LATE);
        let mut to = crate::live::Spring { at: self.slide, speed: self.slide_speed };
        let on = to.go(self.open as u8 as f32, if self.open { 300.0 } else { 260.0 }, if self.open { 26.0 } else { 34.0 }, 0.003, step);
        (self.slide, self.slide_speed) = (to.at.max(0.0), to.speed);
        on
    }

    /// Closes it with nothing chosen, so the window that was in front goes on
    pub fn leave(&mut self) {
        self.hide();
        let _ = unsafe { PostMessageW(Some(self.hwnd), FOCUS, WPARAM(self.front as usize), LPARAM(0)) };
    }

    pub fn hide(&mut self) {
        self.close_popup();
        self.end_keys();
        self.hovering = false;
    }

    /// All that the look of the glass depends on
    fn tones(&self) -> [f32; 20] {
        let t = self.theme();
        let mut out = [0.0; 20];
        for (i, c) in [t.surface, t.raised, t.text, t.muted, t.accent, t.badge].into_iter().enumerate() {
            out[i * 3..i * 3 + 3].copy_from_slice(&[c.0, c.1, c.2]);
        }
        (out[18], out[19]) = (self.config.alpha(), self.config.glass as u8 as f32);
        out
    }

    /// The dock's place on a screen, and whether a window is in it, or fills the screen
    pub fn blocked(&self, screen: &(RECT, RECT, f32)) -> (bool, bool) {
        let r = self.resting();
        let k = screen.2 / self.scale; // about as large as it would be there
        let (deep, long) = (((r.h + self.margin()) * k) as i32, (r.w * k) as i32);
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
        if !self.open {
            self.tools.stats.forget();
        }
        if self.effects.look(&self.config.effects, self.looked, crate::effects::Computer::now) {
            self.effects_changed();
        }
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        // With the keyboard, the dock is in front itself; keep to the window before it
        if front != self.hwnd.0 as isize && self.panel.as_ref().is_none_or(|p| p.hwnd.0 as isize != front) && front != self.front {
            self.front = front;
            self.dirty = true;
        }
        self.wanting.retain(|h| *h != self.front);
        let mut moved = self.taskbar.keep(self.config.replace_taskbar, self.wants_room());
        if self.taskbar.explorer_restarted() {
            // With it went the room that was made for the dock
            self.room = Room::default();
            self.mirrors.iter_mut().for_each(|m| m.room = Room::default());
            moved = true;
        }
        if moved {
            self.place(None);
        }
        let near = self.open && (self.hovering || matches!(self.popup, Popup::Preview { .. }));
        self.media.want(self.config.media || near && self.config.previews || self.config.live && self.open);
        self.media.look_closer(near && self.config.previews);
        let host = self.config.replace_taskbar;
        if host != self.tray.is_some() {
            self.tray = host.then(Tray::start);
        }
        self.look_at_status();
        let n = tray::CHANGES.load(Ordering::Relaxed);
        if n != self.badges_seen || !self.badges.is_empty() {
            let new = tray::badges();
            if n != self.badges_seen || new.len() != self.badges.len() {
                self.badges = new;
                self.badges_seen = n;
                self.dirty = true;
            }
        }
        if self.panel.is_none()
            && self.drag.is_none()
            && self.resize.is_none()
            && let Some([settings, colours]) = aside::files()
        {
            let found = config::found_colors(&colours);
            if found != self.config.found_colors {
                self.config.found_colors = found;
                self.kept.take();
                self.dirty = true;
            }
            if let Some(c) = self.config.edited(settings, &mut self.file) {
                self.pins = c.pinned.iter().map(|p| App { name: p.name.clone(), ..desktop::app_from(&p.path) }).collect();
                self.config = c;
                self.tools.weather.forget();
                self.close_popup();
                self.icons.clear();
                self.refresh_items();
                self.place(None);
            }
        }
        if (self.icon() - self.pictured_at).abs() > 0.5 && self.resize.is_none() {
            self.pictured_at = self.icon();
            self.icons.clear();
            self.forget_mirror_icons();
            self.dirty = true;
        }
        if let Some(c) = self.countdown {
            let left = c.left().ceil() as i64;
            self.dirty |= std::mem::replace(&mut self.counted, left) != left;
            if c.left() <= 0.0 && !c.told {
                self.countdown = Some(Countdown { told: true, ..c });
                self.dirty = true;
                self.peek = Some(Instant::now());
                self.wanted_at = Instant::now();
                desktop::chime();
                self.show();
                self.tell(crate::live::Notice::Note(crate::live::Sign::Timer, "Time's up".into(), format!("Your {} timer", search::clock(c.length))), 8000);
            }
        }
        if let Some(all) = self.finding.as_ref().and_then(|f| f.try_recv().ok()) {
            self.installed = all;
            self.finding = None;
            self.refresh_items();
            self.refill_start();
        }
        let now = desktop::windows(&self.windows);
        let music = self.items.iter().any(|i| i.kind == Kind::Media) != (self.config.media && self.playing().is_some());
        if now != self.windows || music {
            self.windows = now;
            if self.query.is_empty() && self.drag.is_none() {
                self.refresh_items();
            }
            if music {
                self.refill_start();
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
        self.look_live();
        self.ask_login();
        let placed = desktop::placed(&self.windows);
        let screens = desktop::screens();
        self.one_screen = screens.len() < 2;
        if placed != self.placed {
            self.placed = placed;
            self.stale = true;
            self.settling = Some(Instant::now());
            let homes: Vec<_> = self.windows.iter().map(|w| (w.handle, desktop::screen_of(w))).map(|(h, r)| (h, r.left, r.top)).collect();
            if homes != self.homes {
                self.homes = homes;
                if self.query.is_empty() && self.drag.is_none() {
                    self.refresh_items();
                }
            }
        }
        let full = aside::bin_full();
        self.updates.look(self.config.updates);
        let theme = desktop::theme();
        if full != self.bin_full || theme != self.raw_theme {
            (self.bin_full, self.raw_theme) = (full, theme);
            self.dirty = true;
        }

        let here = screens.iter().find(|s| s.0 == self.screen).copied();
        if here.is_none() || here.is_some_and(|h| h.2 != self.scale) {
            self.place(None);
            return;
        }
        let ours = self.has_start() && self.config.start_menu && self.config.start_key;
        self.filled = screens.iter().any(|s| self.blocked(s).1);
        self.screens = screens.clone();
        start::listen_for_key(ours);
        let rooms = self.which_mirrors();
        self.look_at_mirrors(&screens);
        if rooms != self.which_mirrors() {
            self.place(None); // each has to have room made for it
        }
        let covered = here.is_some_and(|h| self.blocked(&h).1);
        self.covered = covered;
        if self.open && !covered && !self.hovering && !self.popup_open() && !self.keys {
            self.glance();
        }
        if self.open && !covered {
            self.stay_on_top();
        }
        let using = self.hovering || self.told.over || self.over_popup || self.files_over || self.keys || self.drag.is_some() || self.resize.is_some() || self.at_edge.is_some() || self.panel.is_some() || self.status.hovering || self.volume_drag.is_some() || self.holds_player();
        // The dock opened this one, so the pointer needn't be near
        let using = using || !covered && self.asking_login();
        let peeking = self.peek.is_some_and(|p| p.elapsed() < Duration::from_millis(2600));
        let resting = if !self.config.auto_hide {
            !covered
        } else if !self.config.show_on_empty {
            false
        } else if here.is_some_and(|h| !self.blocked(&h).0) {
            true
        } else if !using
            && self.mirrors.is_empty()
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
        self.sounds.listen((self.config.sounds || self.config.clock || self.config.live && self.config.live_volume) && self.open);
        let asleep = self.filled && !self.open && self.slide <= 0.0 && !self.mirrors.iter().any(|m| m.shown);
        if !asleep {
            self.wake();
        } else if !self.asleep {
            self.asleep = true;
            aside::rest(true);
        }
        self.note(covered, resting);
    }

    /// Windows, and programs, can put themselves over windows that stay on top
    fn stay_on_top(&self) {
        let r = self.to_window(self.resting());
        self.keep_over(self.hwnd, &Rect::new(r.x + self.at.x as f32, r.y + self.at.y as f32, r.w, r.h));
    }

    /// `r` is where to look for what is over it, on the screen
    pub fn keep_over(&self, hwnd: HWND, r: &Rect) {
        let p = POINT { x: (r.x + r.w / 2.0) as i32, y: (r.y + r.h / 2.0) as i32 };
        unsafe {
            let over = GetAncestor(WindowFromPoint(p), GA_ROOT);
            let lost = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0;
            // A menu, or Start, belongs over the dock and is on top itself
            if lost || self.slide >= 1.0 && over != hwnd && GetWindowLongPtrW(over, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }
    }

    /// Keeps a short log of why the dock is where it is, beside the settings, for when something is wrong
    fn note(&mut self, covered: bool, resting: bool) {
        let c = &self.config;
        let r = self.to_window(self.resting());
        let now = format!(
            "{} hiding={} open={} resting={resting} covered={covered} using={} | screen {},{} to {},{} work to {},{} at {:.0}% | dock {:.0}x{:.0} at {:.0},{:.0}, icons {:.0}, visible {}, glass taken again {}, effects {} | in front: {}",
            c.position, c.auto_hide, self.open, self.hovering || self.over_popup || self.keys,
            self.screen.left, self.screen.top, self.screen.right, self.screen.bottom, self.work.right, self.work.bottom, self.scale * 100.0,
            r.w, r.h, self.at.x as f32 + r.x, self.at.y as f32 + r.y, self.icon(), unsafe { IsWindowVisible(self.hwnd).as_bool() }, SEEN_ITSELF.load(Ordering::Relaxed), self.effects.why.map_or("full".into(), |w| format!("light, as {w}")),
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

    pub fn follow_pointer(&mut self) {
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p) }.is_err() {
            return;
        }
        self.follow_to_mirror(p);
        self.follow_panel(p);
        self.follow_status(p);
        self.follow_float_pointer(p);
        let was = self.pointer;
        self.pointer = ((p.x - self.at.x) as f32, (p.y - self.at.y) as f32);
        let (x, y) = self.laid(self.pointer);
        let moved = (self.pointer.0 - was.0).hypot(self.pointer.1 - was.1) > 0.4;
        if moved {
            let (wx, wy) = self.laid(was);
            let (dx, dy) = (x - wx, y - wy);
            self.rising = dy < -1.0 && -dy > dx.abs() * 0.3;
        }
        if moved
            && let Some((program, track, was)) = self.volume_drag.clone()
        {
            let v = ((self.pointer.0 - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
            if (v - was).abs() > 0.004 {
                self.volume_drag = Some((program.clone(), track, v));
                self.sounds.ask(sound::Ask::SetApp(program, v));
                self.dirty = true;
            }
        }
        // Not when that is on the player in its own window, which has its own places
        if !self.float.pressed() {
            self.seek_along(self.pointer.0);
        }
        if let Some((px, py)) = self.player_press
            && (self.pointer.0 - px).hypot(self.pointer.1 - py) > 16.0 * self.scale
        {
            // The hold is where the card was, not where the pointer has got to
            let grab = crate::float::on_body((px - self.card_at.0, py - self.card_at.1), self.scale);
            self.float_from = self.popup_rect;
            self.close_popup();
            self.pull_float(p, grab);
            self.float_from = None;
        }
        if let Some((i, px, py)) = self.shelf_press {
            if (self.pointer.0 - px).hypot(self.pointer.1 - py) > 10.0 * self.scale {
                self.shelf_press = None;
                self.handled = true;
                if let Some(path) = self.tools.shelf.files.get(i).cloned() {
                    let _ = unsafe { ReleaseCapture() };
                    crate::shelf::drag(&path);
                    self.dirty = true;
                }
            }
        }
        // The player on the drop is dragged away to be its own window
        if let Some((px, py)) = self.told.press {
            let down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
            let far = (self.pointer.0 - px).hypot(self.pointer.1 - py) > 16.0 * self.scale;
            if !down {
                self.told.press = None;
            } else if far && self.told.blob.kind == crate::live::Kind::Player && !self.float.pulling
                && let Some(r) = self.told.rect
            {
                self.told.press = None;
                let body_x = self.at.x as f32 + r.x;
                let body_y = self.at.y as f32 + r.y;
                self.pull_float(p, (p.x as f32 - body_x, p.y as f32 - body_y));
            }
        }
        if self.float.pulling && self.float.from_dock {
            self.drag_float_to(p);
        }

        // Not to another screen with the player in hand, as the button is held on this one
        if !self.float.pulling {
            self.reach_edge(p);
        }
        self.start_moved(moved);
        let mut area = self.stretched();
        if self.hovering {
            let more = self.icon() * (self.config.scale() - 1.0);
            area = Rect::new(area.x, area.y - more, area.w, area.h + more);
        }
        area.h += self.margin(); // down to the edge
        let mine = self.hovering || self.at_edge.is_some() || self.files_over || unsafe { WindowFromPoint(p) } == self.hwnd;
        let held = self.player_press.is_some() || self.seeking.is_some();
        let over_popup = self.open && self.popup_rect.is_some_and(|r| held && self.over_popup || r.grown(2.0).holds(self.pointer.0, self.pointer.1));
        let holding = self.press.is_some() || self.drag.is_some() || self.resize.is_some() || self.shelf_press.is_some() || self.volume_drag.is_some();
        let over_drop = self.open && !over_popup && !holding && (held && self.told.over || self.told.holds(self.pointer));
        if over_drop != self.told.over || over_drop && self.told.on(was) != self.told.on(self.pointer) {
            self.told.over = over_drop;
            self.dirty = true;
        }
        let over = self.open && !over_popup && !over_drop && (area.holds(x, y) && mine || holding);
        if over != self.hovering || over_popup != self.over_popup {
            (self.hovering, self.over_popup) = (over, over_popup);
            self.dirty = true;
        }
        if !over_popup && self.asking_login() && Self::pressed_anywhere() {
            self.close_popup();
        }
        // On a preview nothing changes until the pointer gets to something else
        let on = |p: (f32, f32)| self.hits.iter().rposition(|h| h.0.holds(p.0, p.1));
        if over_popup && moved && (!matches!(self.popup, Popup::Preview { .. }) || on(was) != on(self.pointer)) {
            self.dirty = true;
            self.point_at_start();
            // One thing lit, whether the pointer or a key got there
            let at = self.hits.iter().rev().find(|h| h.0.holds(self.pointer.0, self.pointer.1)).and_then(|h| if let Do::Row(i) = h.1 { Some(i) } else { None });
            if let (Popup::Menu { chosen, .. }, Some(i)) = (&mut self.popup, at) {
                *chosen = Some(i);
            }
        }
        let still = matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. } | Popup::Start(_) | Popup::Group { .. } | Popup::Tool { .. }); // while choosing from a menu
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
            if far && !still && item.as_ref().is_some_and(|i| i.kind == Kind::Media) && self.query.is_empty() {
                // The cover on the dock comes off as the whole player
                if (self.pointer.0 - px).hypot(self.pointer.1 - py) > 16.0 * self.scale {
                    self.press = None;
                    self.handled = false;
                    self.close_popup();
                    self.pull_float(p, crate::float::on_body((crate::float::COVER * self.scale, crate::float::COVER * self.scale), self.scale));
                }
            } else if far && self.drag.is_none() && !still {
                if let Some(item) = item.filter(|i| i.kind == Kind::App && self.query.is_empty()) {
                    self.close_popup();
                    self.drag = Some(item.app.path.clone());
                    self.drag_onto = None;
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
        let found = self.screens.iter().copied().find(|(s, w, scale)| {
            let half = (r.w * scale / self.scale / 2.0) as i32;
            at_edge(p, s, w, half, &self.config.position, self.config.replace_taskbar)
        });
        let Some(found) = found.filter(|f| !self.open || f.0 != self.screen || self.at_edge.is_some()) else {
            self.at_edge = None;
            return;
        };
        // Longer in a game or a film, where the pointer can end up there by accident
        let rest = Duration::from_millis(if self.blocked(&found).1 { 500 } else { 100 });
        if self.at_edge.get_or_insert_with(Instant::now).elapsed() > rest && (!self.open || found.0 != self.screen) {
            if found.0 != self.screen {
                self.come_to(found.0);
            }
            self.show();
            let half = (self.resting().w / 2.0) as i32;
            if !at_edge(p, &found.0, &found.1, half, &self.config.position, false) {
                self.peek = Some(Instant::now()); // it takes a moment to get to it from there
            }
        }
    }

    /// Out for a while, for someone who looks for it
    fn come_out(&mut self) {
        self.wake();
        self.peek = Some(Instant::now() + Duration::from_secs(3)); // that much longer than a glance
        self.show();
    }

    /// Where it has gone, once it is set up and about to hide for the first time
    fn say_where(&mut self) {
        if self.config.auto_hide {
            self.come_out();
            let edge = match self.config.position.as_str() {
                "left" => "left",
                "right" => "right",
                _ => "bottom",
            };
            self.tell(crate::live::Notice::Note(crate::live::Sign::Hint, "The dock hides".into(), format!("Touch the {edge} edge")), 5500);
        }
    }

    /// Moves the dragged icon to where the pointer is. A running app dragged in among the pinned ones is
    /// pinned too. Held over the middle of another pinned app or folder, it joins it instead.
    fn reorder(&mut self, x: f32) {
        let Some(path) = self.drag.clone() else { return };
        let from = self.pins.iter().position(|a| a.path == path);
        let at = x - self.row_left();
        let target = self.slot_at(at);
        let mut join = None;
        if let Some(ti) = target
            && !self.dragged_out()
        {
            let start = (0..ti).map(|n| self.slot(n)).sum::<f32>();
            let middle = start + self.slot(ti) / 2.0;
            let item = &self.items[ti];
            let same = item.kind == Kind::App && item.app.path == path;
            if from.is_some() && item.pinned && !same && matches!(&item.kind, Kind::App | Kind::Group(_)) && (at - middle).abs() < self.cell() * 0.32 {
                join = Some(match &item.kind {
                    Kind::Group(name) => format!("/{name}"),
                    _ => item.app.path.clone(),
                });
            }
        }
        if let Some(onto) = join {
            if self.drag_near.as_ref().is_none_or(|n| n.0 != onto) {
                self.drag_onto = None;
                self.drag_near = Some((onto, Instant::now()));
            } else if self.drag_near.as_ref().is_some_and(|n| n.1.elapsed() > Duration::from_millis(450)) {
                self.drag_onto = Some(onto);
            }
            return;
        }
        self.drag_onto = None;
        self.drag_near = None;
        // Before what it is on or after it, by the half it is over
        let to = if let Some(ti) = target {
            let kind = self.items[ti].kind.clone();
            let path_at = self.items[ti].app.path.clone();
            let pinned = self.items[ti].pinned;
            match kind {
                Kind::Start => 0,
                Kind::Group(name) => {
                    let (first, last) = self.config.groups.iter().find(|g| g.name == name).map_or((0, 0), |g| {
                        let first = self.pins.iter().position(|a| g.apps.iter().any(|p| *p == a.path)).unwrap_or(0);
                        let last = self.pins.iter().rposition(|a| g.apps.iter().any(|p| *p == a.path)).unwrap_or(first);
                        (first, last)
                    });
                    let centre = (0..ti).map(|n| self.slot(n)).sum::<f32>() + self.slot(ti) / 2.0;
                    if at < centre { first } else { last + 1 }
                }
                Kind::App if path_at == path => return,
                Kind::App if pinned => {
                    let centre = (0..ti).map(|n| self.slot(n)).sum::<f32>() + self.slot(ti) / 2.0;
                    self.pins.iter().position(|a| a.path == path_at).map_or(self.pins.len(), |n| n + (at >= centre) as usize)
                }
                _ => self.pins.len(),
            }
        } else {
            self.pins.len()
        };
        match from {
            Some(from) if !self.pins.is_empty() => {
                let to = (to - (to > from) as usize).min(self.pins.len() - 1);
                if from != to {
                    let a = self.pins.remove(from);
                    self.pins.insert(to, a);
                    self.refresh_items();
                }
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

    /// Whether a button is held on the player, or it is being pulled off the dock
    pub fn holds_player(&self) -> bool {
        self.player_press.is_some() || self.seeking.is_some() || self.float.pulling || self.float.morph.is_some()
    }

    /// The line of the song at the pointer is taken hold of, if it is that
    pub fn start_seeking(&mut self, hit: Option<(Rect, Do)>, x: f32) -> bool {
        let Some((r, Do::Seek)) = hit else { return false };
        self.seeking = Some((r.grown(-8.0 * self.scale), -1.0));
        self.seek_along(x);
        true
    }

    pub fn seek_along(&mut self, x: f32) {
        if let Some((bar, at)) = &mut self.seeking {
            let new = ((x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
            if new != *at {
                *at = new;
                self.dirty = true;
            }
        }
    }

    /// Lets go of it, and says whether it was held
    pub fn stop_seeking(&mut self) -> bool {
        let Some((_, at)) = self.seeking.take() else { return false };
        if let Some(p) = self.playing() {
            self.media.ask(media::Ask::Seek(p.length * at));
        }
        self.dirty = true;
        true
    }

    fn follow_previews(&mut self) {
        if matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. } | Popup::Start(_) | Popup::Group { .. } | Popup::Tool { .. }) || self.keys || self.files_over || self.press.is_some() || self.drag.is_some() || self.resize.is_some() || self.volume_drag.is_some() || self.holds_player() || !self.open {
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
            self.popup = Popup::Preview { key: wanted, along: self.middle(i) };
            self.dirty = true;
        }
    }

    // ---- Each frame ----

    fn tick(&mut self) {
        let step = self.last_frame.elapsed().as_secs_f32().min(0.05); // late, it goes on from there instead of jumping ahead
        self.last_frame = Instant::now();
        // It may have been busy when they left
        self.files_over &= crate::drop::OVER.load(Ordering::Relaxed);
        self.notice_let_go();
        self.follow_pointer();
        self.take_pictures();
        if self.open {
            if self.tools.weather.poll() {
                self.dirty = true;
            }
            self.look_at_tools();
        }
        if PLUGGED.swap(false, Ordering::Relaxed) {
            self.refresh_items();
            self.dirty = true;
        }
        if FOUND.swap(false, Ordering::Relaxed) {
            if !self.keys {
                *self.files.lock().unwrap() = Default::default(); // it was closed by then
            }
            if !self.query.is_empty() {
                self.refresh_items();
                self.dirty = true;
            }
            self.refill_start();
        }
        self.check_start_recent();
        // More of its pictures
        self.dirty |= std::mem::take(&mut self.start_waits);
        self.dirty |= self.resting_on.as_ref().is_some_and(|r| !r.2 && r.1.elapsed() >= start::TIP);
        if self.looked.elapsed() > Duration::from_millis(if self.asleep { 990 } else if self.open { 250 } else { 180 }) {
            let since = Instant::now();
            self.look();
            aside::tell_slow("looking at the desktop", since);
        }
        self.follow_previews();
        if self.popup_open() != self.raised {
            self.raised = self.popup_open();
            self.misses = 0; // this one can be worth another try
            // The clock is in the same corner as a menu at the end of the dock, which belongs over it
            if self.raised {
                let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            }
        }
        // A menu doesn't take the keyboard, so without this Escape would go to the app behind it
        let menu = !self.keys && matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. } | Popup::Group { .. } | Popup::Tool { .. });
        if menu != self.escape {
            self.escape = menu;
            unsafe {
                let _ = if menu { RegisterHotKey(Some(self.hwnd), ESCAPE, MOD_NOREPEAT, VK_ESCAPE.0 as u32) } else { UnregisterHotKey(Some(self.hwnd), ESCAPE) };
            }
        }
        if self.keys {
            let now = unsafe { GetFocus() } == self.hwnd;
            if !now && (self.focused || self.asked.elapsed() > Duration::from_secs(1)) {
                self.hide();
            }
            self.focused |= now;
        }

        self.follow_music(step);
        self.follow_words(step);
        let pet_part = self.follow_pet();
        self.follow_mirror_pets();
        self.follow_usage();
        self.follow_live(step);
        let sky_part = self.follow_sky(self.last_frame);
        let part = [pet_part, sky_part].into_iter().flatten().reduce(crate::canvas::both);
        self.follow_float(step);
        self.dirty |= self.squash_now() | self.coming.moving(Instant::now()) | self.popping.is_some();
        let moving = self.move_things(step);
        let moves = moving;
        self.dirty |= moving;
        self.step = step;
        let to = matches!(self.popup, Popup::Start(_)) as u8 as f32;
        if self.animates() {
            self.dirty |= self.turn.go(to, 260.0, 17.0, 0.004, step);
        } else {
            self.turn = crate::live::Spring::still(to);
        }
        let toward = |v: f32, to: f32, speed: f32| if (to - v).abs() < 0.004 { to } else { v + (to - v) * (1.0 - (-speed * step).exp()) };
        // The icons grow once it is up
        let on = self.engaged() && self.drag.is_none() && self.resize.is_none() && (self.slide > 0.7 || self.mag > 0.0);
        let mag = toward(self.mag, on as u8 as f32, 18.0);
        let slid = self.slide;
        let slide = if self.animates() {
            self.slide_on(step);
            std::mem::replace(&mut self.slide, slid)
        } else {
            toward(self.slide, self.open as u8 as f32, 14.0)
        };
        let slide_moved = slide != self.slide || !self.status.shown;
        if (mag, slide) != (self.mag, self.slide) {
            (self.mag, self.slide) = (mag, slide);
            self.dirty = true;
        }
        if let Some((_, since)) = &self.launching {
            self.dirty = true;
            if since.elapsed() > Duration::from_millis(880) {
                self.launching = None;
            }
        }
        if self.slide > 0.0 {
            let moving = self.wanting.is_empty() && self.wanted_at.elapsed() < Duration::from_secs(2) || !self.wanting.is_empty() && self.wanted_at.elapsed() < Duration::from_secs(2);
            if moving {
                self.dirty = true;
            } else if self.moved.elapsed() > Duration::from_millis(if self.effects.light { 250 } else { 80 }) {
                self.moved = Instant::now();
                // Only when a mark would look different: something plays most of the time
                let marks = self.marks();
                if marks != self.marks {
                    self.marks = marks;
                    self.dirty = true;
                }
            }
            let bigger = !self.behind_all && (self.popup_open() || self.keys || (self.told.blob.out() || self.float.morph.is_some()) && !self.told.deep);
            if self.settling.is_some_and(|t| t.elapsed() > Duration::from_millis(450)) {
                // Windows are where they belong before they look it, as they get there bit by bit
                self.settling = None;
                self.stale = true;
                self.redo_mirrors();
            }
            // Where that takes long or never works, it mostly leaves it be, as the dock stands still meanwhile
            let wait = if self.calm() { Duration::from_millis(100) } else if self.live() || (self.behind.is_none() || bigger) && !self.missed { Duration::from_millis(33) } else { aside::glass_wait(self.misses, self.glass_took) };
            // Not while something moves, as that would stand still meanwhile
            let later = self.animates() && self.behind.is_some() && !bigger && (moves || self.slide != self.open as u8 as f32 || self.mag > 0.0 && self.mag < 1.0) && self.pictured.elapsed() < Duration::from_secs(3);
            if self.glassy() && !later && self.pictured.elapsed() > wait && (self.live() || self.behind.is_none() || (self.stale || bigger) && self.can_hide) {
                let since = Instant::now();
                self.look_behind();
                self.glass_took = since.elapsed();
                self.pictured = Instant::now();
                aside::tell_slow("the picture for the glass", since);
            }
            if self.dirty {
                let since = Instant::now();
                self.draw();
                self.effects.pace.took(since.elapsed() + std::mem::take(&mut self.spent), Instant::now());
                aside::tell_slow("drawing", since);
                if self.views.place(self.at, self.coming.large.map(|k| (k, self.coming.icon))) && self.live() {
                    self.hide_from_pictures(true);
                }
                // It keeps out of the dock's way, so it moves when the dock grows, not once the pointer gets there
                let r = self.resting(); // the words of a song leave it room
                let grown = self.status.beside != (r.x, r.w, r.h);
                self.status.beside = (r.x, r.w, r.h);
                let look = self.tones();
                let other = std::mem::replace(&mut self.coloured, look) != look;
                if slide_moved || self.behind_new || grown || other {
                    self.behind_new = false;
                    self.draw_status();
                }
                if !self.glassy() {
                    self.pictured = Instant::now();
                }
            } else if let Some(part) = part {
                let since = Instant::now();
                self.draw_part(part);
                self.effects.pace.took(since.elapsed(), Instant::now());
                aside::tell_slow("drawing", since);
            }
        } else if self.dirty && !self.open {
            self.dirty = false;
            self.behind = None;
            self.kept.take();
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.draw_status();
        }
        let others = self.move_mirrors(step);
        self.empty_float();
        self.follow_wave();
        self.listen();
        let still = self.slide == self.open as u8 as f32 && self.mag == self.engaged() as u8 as f32;
        let busy = moving || others || self.popping.is_some() || self.engaged() || self.status.hovering || self.press.is_some() || self.shelf_press.is_some() || self.volume_drag.is_some() || self.at_edge.is_some() || self.launching.is_some() || self.wanted_at.elapsed() < Duration::from_secs(2) || self.live() && self.open && !self.calm() || self.told.moving || self.told.over || self.sung.moving || self.sprung.is_some() || self.float.pulling || self.float.moving || self.float.morph.is_some() || self.wave.as_ref().is_some_and(|w| w.0 == "&float");
        // Nothing to follow closely while it only sits there
        let next = if self.float.morph.is_some() {
            15 // for as long as it takes, also lightly
        } else if !still || busy || self.music.is_some() || self.dance.amount > 0.0 || self.dirty || self.panel.is_some() {
            self.effects.between(still && !busy && self.panel.is_none())
        } else if self.asleep {
            // Often enough to hold the pointer at the edge for the dock
            500
        } else {
            self.pet_wait().min(self.mirror_pets_wait()).min(50) as u32
        };
        unsafe {
            SetTimer(Some(self.hwnd), TICK, next, None);
        }
    }

    /// The glass needs a new picture soon
    pub fn look_again(&mut self) {
        self.stale = true;
    }

    /// A thin line of the screen that the dock doesn't cover, beside what its glass shows
    fn strip(&self) -> Rect {
        let r = self.resting();
        // Clear of where it dances, or it would see itself
        let over = 26.0 * self.scale + if self.config.dance { self.leap() * crate::dance::MOST } else { 0.0 } + if self.float.morph.is_some() { 420.0 * self.scale } else if self.told.blob.out() { (if self.sideways() { 400.0 } else { 170.0 }) * self.scale } else { 0.0 };
        let r = self.to_window(Rect::new(r.x, r.y - over, r.w, 2.0));
        Rect::new((r.x + self.at.x as f32).floor(), (r.y + self.at.y as f32).floor(), r.w.max(2.0).floor(), r.h.max(2.0).floor())
    }

    /// The colours along the dock and along the bar in the corner, as either can have something else behind it
    fn beside(&self) -> [Vec<[u8; 4]>; 2] {
        let bar = self.status.bar();
        let above = Rect::new(bar.x, bar.y - 26.0 * self.scale, bar.w, 2.0);
        [desktop::glance(&self.strip()), if self.status.shown && bar.w > 1.0 { desktop::glance(&above) } else { Vec::new() }]
    }

    /// Windows says when a window moves but not when a page is scrolled or a film goes on behind the glass.
    /// So now and then this looks at a line next to it, less often while that keeps changing.
    pub fn glance(&mut self) {
        let wait = Duration::from_millis(500 << self.restless.min(2));
        if !self.glassy() || self.live() || !self.can_hide || self.stale || self.filled || self.seen.1.elapsed() < wait {
            return;
        }
        // And all the same after a while, for what changed only behind the glass
        if self.pictured.elapsed() > Duration::from_secs(5) {
            self.stale = true;
        }
        let now = self.beside();
        if (0..2).any(|i| desktop::differ(&now[i], &self.seen.0[i])) {
            self.stale = true;
            self.restless += 1;
        } else {
            self.restless = 0;
        }
        self.seen = (now, Instant::now());
    }

    pub fn look_behind(&mut self) {
        self.pictured = Instant::now();
        self.missed = !desktop::in_view();
        if self.missed {
            self.stale = true;
            return;
        }
        self.stale = false;
        let (w, h) = self.size;
        let all = self.popup_open() || self.keys;
        // The strip the dock and names are in, or all of it for popups
        // And as far as the drop comes out
        let pulled = self.float.morph.is_some();
        let out = self.told.blob.out() || pulled;
        let r = if all {
            Rect::new(0.0, 0.0, w, h)
        } else {
            let deep = (self.pill_height() + self.margin() + self.icon() * (self.config.scale() - 1.0) + 60.0 * self.scale + if self.sideways() { 260.0 * self.scale } else { 0.0 } + if pulled { 320.0 * self.scale } else if out { 170.0 * self.scale } else { 0.0 }).min(self.depth());
            let r = self.to_window(Rect::new(0.0, self.depth() - deep, self.length(), deep));
            Rect::new(r.x.floor(), r.y.floor(), r.w.floor(), r.h.floor())
        };
        let on_screen = Rect::new(r.x + self.at.x as f32, r.y + self.at.y as f32, r.w, r.h);
        // Out of sight of pictures only for as long as this one takes
        // There is nothing of it yet before it comes up, unless another window of it is there
        let away = self.slide <= 0.0;
        let there = |h: HWND| {
            let mut r = RECT::default();
            let seen = unsafe { IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() };
            let [left, top, right, bottom] = [r.left, r.top, r.right, r.bottom].map(|v| v as f32);
            seen && left < on_screen.x + on_screen.w && right > on_screen.x && top < on_screen.y + on_screen.h && bottom > on_screen.y
        };
        let clear = away && !self.all.iter().any(|&h| h != self.hwnd && h != self.status.hwnd && there(h));
        let step_aside = !self.live() && self.can_hide && !clear;
        if step_aside {
            self.hide_from_pictures(true);
            desktop::wait_for_screen();
        }
        let area = self.status_area();
        let (mut tries, since) = (0, Instant::now());
        let (picture, corner) = loop {
            let picture = desktop::behind(&mut self.capture, &on_screen);
            let corner = area.and_then(|a| desktop::behind(&mut self.capture_status, &a));
            // Now and then Windows is late to leave it out. Glass that shows itself gets stranger each time.
            let main = !away && picture.as_ref().zip(self.sheet.as_mut()).is_some_and(|(p, s)| desktop::shows(p, s, (-(r.x as i32), -(r.y as i32))));
            let small = area == Some(self.status.area()) && self.status.shown && corner.as_ref().is_some_and(|p| self.status.is_in(p));
            if !main && !small {
                break (picture, corner);
            }
            SEEN_ITSELF.fetch_add(1, Ordering::Relaxed);
            tries += 1;
            if tries > 3 || !self.can_hide || since.elapsed() > Duration::from_millis(150) {
                // What it had is better, until the next time
                self.stale = true;
                break (None, None);
            }
            desktop::wait_for_screen();
        };
        if step_aside {
            self.hide_from_pictures(false);
        }
        self.seen = (self.beside(), Instant::now());
        self.missed = picture.is_none();
        self.misses = if self.missed { self.misses + 1 } else { 0 };
        if let Some((p, a)) = corner.zip(area) {
            let half = p.halved();
            if self.status.behind.as_ref().is_none_or(|b| b.2 != (a.x, a.y) || b.0.px != half.px) {
                let soft = half.blurred((2.0 * self.scale).round().max(1.0) as usize);
                self.status.behind = Some((half, soft, (a.x, a.y)));
                self.behind_new = true;
                self.dirty = true;
            }
        }
        if let Some(p) = picture {
            let half = p.halved();
            (self.behind_all, self.told.deep) = (all, all || out);
            // Nothing to draw again if nothing behind has changed
            if self.behind.as_ref().is_some_and(|b| b.0.px == half.px && b.2 == (r.x, r.y)) {
                return;
            }
            let soft = half.blurred((2.0 * self.scale).round().max(1.0) as usize);
            self.behind = Some((half, soft, (r.x, r.y)));
            self.behind_moved = Instant::now();
            self.kept.take();
            self.dirty = true;
        }
    }

    // ---- Doing things ----

    fn launch(&mut self, path: &str) {
        desktop::open(path);
        self.launching = Some((path.into(), Instant::now()));
        if self.animates()
            && let Some(i) = self.items.iter().find(|i| i.app.path == path)
        {
            self.row.hops(row_key(i), Instant::now() + Duration::from_secs_f32(crate::moves::STARTS[0].0));
        }
    }

    /// The edge ripples from an icon
    fn poke(&mut self, i: usize) {
        let g = self.geometry();
        let Some(at) = g.centres.get(i) else { return };
        let (left, right) = self.wings();
        self.dance.poke((at + self.pad() + left) / (g.width + self.pad() * 2.0 + left + right));
    }

    /// After drawing: pops the icon that is no longer there, and ripples where one came
    pub fn compare_icons(&mut self, was: Vec<(Item, Rect)>) {
        // Not while searching, or for one that is dragged out and not yet let go
        if !self.animates() || !self.open || self.keys || !self.query.is_empty() || self.drag.is_some() || was.is_empty() {
            return;
        }
        let real = |i: &Item| !matches!(i.kind, Kind::Divider);
        let mut gone = was.iter().filter(|w| real(&w.0) && !self.spots.iter().any(|n| n.0.key() == w.0.key()));
        let mut come = (0..self.items.len()).filter(|&i| real(&self.items[i]) && !was.iter().any(|w| w.0.key() == self.items[i].key()));
        match (gone.next(), gone.next(), come.next(), come.next()) {
            (Some(g), None, None, _) => self.popping = Some((g.0.clone(), g.1, Instant::now())),
            (None, _, Some(i), None) if !self.staged => self.poke(i),
            _ => {}
        }
    }

    /// Whether the small movements are wanted
    pub fn animates(&self) -> bool {
        self.config.lively && !self.effects.light
    }

    /// How flat the icon that was clicked is
    pub fn squash(&self, item: &Item) -> f32 {
        let Some((_, at)) = self.sprung.as_ref().filter(|s| s.0 == item.key()) else { return 0.0 };
        let t = at.elapsed().as_secs_f32();
        let ease = |t: f32, a: f32, b: f32| a + (b - a) * (0.5 - (t.clamp(0.0, 1.0) * std::f32::consts::PI).cos() / 2.0);
        if t < 0.06 { ease(t / 0.06, 0.0, 0.15) } else if t < 0.16 { ease((t - 0.06) / 0.1, 0.15, -0.07) } else { ease((t - 0.16) / 0.11, -0.07, 0.0) }
    }

    /// Whether one still springs
    fn squash_now(&mut self) -> bool {
        let on = self.sprung.is_some();
        self.sprung.take_if(|s| s.1.elapsed() > Duration::from_millis(280));
        on
    }

    /// How far an icon moves aside for one that is dragged, which is `far` from it
    pub fn aside(&self, far: f32) -> f32 {
        if self.drag.is_none() || !self.config.lively || self.effects.light || self.dragged_out() {
            return 0.0;
        }
        let d = far.abs() / self.cell();
        if d < 2.2 { far.signum() * self.cell() * 0.13 * (1.0 - d / 2.2) * (d * 3.0).min(1.0) } else { 0.0 }
    }

    fn activate(&mut self, i: usize, new: bool) {
        let Some(item) = self.items.get(i).cloned() else { return };
        if self.config.lively && !self.effects.light && item.kind != Kind::Divider {
            self.sprung = Some((item.key(), Instant::now()));
            self.poke(i);
        }
        if self.adding {
            self.add(&item);
            return;
        }
        match &item.kind {
            Kind::Divider => return,
            Kind::Start => {
                if self.config.start_menu {
                    return self.toggle_start(false);
                }
                taskbar::windows_key(None);
            }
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
            Kind::Group(_) => {
                self.open_group(i);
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
            Kind::Setting(n) => desktop::open(&crate::settings::path(*n)),
            Kind::Tool(t) => return self.open_tool(*t, i),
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
                    if active.is_some() && item.windows.len() == 1 && titled.is_none() && !self.keys {
                        // As the taskbar does with the only one
                        let _ = unsafe { ShowWindow(item.windows[0].hwnd(), SW_MINIMIZE) };
                        return self.hide();
                    }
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
        if !files.is_empty() {
            let takes_nothing = item.as_ref().is_none_or(|i| {
                matches!(
                    i.kind,
                    Kind::Tool(_) | Kind::Search | Kind::Media | Kind::Start | Kind::Divider | Kind::Timer(_) | Kind::Countdown | Kind::Do(_) | Kind::Setting(_) | Kind::Web(_) | Kind::Answer(_)
                )
            });
            if self.config.shelf && (takes_nothing || item.as_ref().is_some_and(|i| i.kind == Kind::Tool(Tool::Shelf))) {
                if self.tools.shelf.add(&files) {
                    self.shelf_changed();
                }
            } else if let Some(item) = item {
                match item.kind {
                    Kind::App => desktop::open_with(&item.app.path, &files),
                    Kind::Folder => desktop::move_files(&files, &item.app.path),
                    Kind::Bin => desktop::bin_files(&files),
                    _ => {}
                }
            }
        }
        self.hide();
    }

    fn hot_for_files(&self) -> Option<usize> {
        self.slot_at(self.laid(self.pointer).0 - self.row_left())
    }

    fn scroll(&mut self, by: isize) {
        if self.told.over {
            return self.sounds.ask(sound::Ask::Master(by as f32 * -0.04));
        }
        if self.over_popup {
            let (x, y) = self.pointer;
            let hit = self.hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| h.1.clone());
            if let Some(Do::Volume(program, _)) = hit {
                self.sounds.ask(sound::Ask::App(program, by as f32 * -0.05));
                self.dirty = true;
                return;
            }
        }
        if let Popup::Tool { id, first, .. } = &mut self.popup {
            match id {
                Tool::Weather => {
                    let last = self.tools.weather.ahead().len().saturating_sub(8);
                    *first = (*first as isize + by).clamp(0, last as isize) as usize;
                }
                Tool::Shelf => {
                    let last = self.tools.shelf.files.len().saturating_sub(16);
                    *first = (*first as isize + by * 4).clamp(0, last as isize) as usize;
                }
                Tool::Stats => {}
                Tool::Clipboard => {
                    let last = self.tools.clips.items.len().saturating_sub(10);
                    *first = (*first as isize + by * 3).clamp(0, last as isize) as usize;
                }
            }
            self.dirty = true;
            return;
        }
        if matches!(self.popup, Popup::Start(_)) {
            return self.start_scrolled(by);
        }
        if let Popup::Group { name, .. } = &self.popup {
            let name = name.clone();
            let rows = self.group_apps(&name).len().div_ceil(3);
            let last = rows.saturating_sub(3);
            if let Popup::Group { first, .. } = &mut self.popup {
                *first = (*first as isize + by).clamp(0, last as isize) as usize;
            }
            self.dirty = true;
            return;
        }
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

    /// With Ctrl, only the app that the pointer is on gets louder or softer
    fn scroll_app(&mut self, by: isize) {
        let app = self.hot().map(|i| &self.items[i]).filter(|i| i.kind == Kind::App);
        match app {
            Some(i) if !matches!(self.popup, Popup::Start(_) | Popup::Stack { .. }) => self.sounds.ask(sound::Ask::App(i.app.program.clone(), by as f32 * -0.05)),
            _ => self.scroll(by),
        }
    }

    fn open_stack(&mut self, i: usize) {
        let path = self.items[i].app.path.clone();
        self.close_popup();
        self.popup = Popup::Stack { files: desktop::files(&path), path, along: self.middle(i), chosen: 0, first: 0 };
        self.dirty = true;
    }

    fn open_group(&mut self, i: usize) {
        let name = self.items[i].app.name.clone();
        let along = self.middle(i);
        self.close_popup();
        self.popup = Popup::Group { name, along, chosen: None, first: 0 };
        self.dirty = true;
    }

    /// Opens or goes to an app that is kept in a folder
    fn open_group_app(&mut self, path: &str, new: bool) {
        self.close_popup();
        let Some(app) = self.pins.iter().find(|a| a.path == path).cloned() else { return };
        let windows: Vec<Window> = self.windows.iter().filter(|w| desktop::same(&w.program, &app.program)).cloned().collect();
        if windows.is_empty() || new {
            self.launch(&app.path);
        } else {
            let active = windows.iter().position(|w| w.handle == self.front);
            desktop::go_to(&windows[active.map_or(0, |a| (a + 1) % windows.len())]);
        }
        self.hide();
        self.refresh_items();
    }

    // ---- Menus ----

    fn asking_login(&self) -> bool {
        matches!(&self.popup, Popup::Menu { rows, .. } if rows.iter().any(|r| matches!(r.act, Act::AtLogin(_))))
    }

    /// Pressed now, or since this was last asked
    fn pressed_anywhere() -> bool {
        [VK_LBUTTON, VK_RBUTTON].map(|k| unsafe { GetAsyncKeyState(k.0 as i32) } != 0).contains(&true)
    }

    /// Asks once whether to start with Windows, as otherwise the dock is gone after a restart and nothing says why.
    /// Not over a game or a film, nor while the dock is in use. Closed without an answer, it's asked at the next start.
    fn ask_login(&mut self) {
        if self.ask_login.is_none_or(|t| Instant::now() < t) || self.popup_open() || self.keys || self.panel.is_some() || self.hovering || self.press.is_some() || self.drag.is_some() {
            return;
        }
        if desktop::screens().iter().any(|s| s.0 == self.screen && self.blocked(s).1) {
            return;
        }
        self.ask_login = None;
        Self::pressed_anywhere(); // what was pressed before it is there doesn't close it
        self.show();
        let r = self.resting();
        let asks = if desktop::starts_at_login() == desktop::AtLogin::Another { "Start this copy when you sign in?" } else { "Start lowdock when you sign in?" };
        let rows = vec![Row { heading: true, ..row(asks, Act::Nothing) }, row("Yes", Act::AtLogin(true)), row("Not Now", Act::AtLogin(false))];
        self.popup = Popup::Menu { rows, along: r.x + r.w / 2.0, chosen: None };
        self.dirty = true;
    }

    fn open_menu(&mut self, i: Option<usize>) {
        let rows = self.menu_for(i);
        let along = i.map_or(self.laid(self.pointer).0, |i| self.middle(i));
        self.close_popup();
        let chosen = self.keys.then(|| rows.iter().position(Row::picks)).flatten();
        self.popup = Popup::Menu { rows, along, chosen };
        self.dirty = true;
    }

    fn colours(&self) -> Vec<Row> {
        let (c, light) = (&self.config, self.raw_theme.0);
        let mut rows = vec![Row { checked: c.own(light).is_empty(), ..row("Follow My Theme", Act::FollowTheme) }, gap()];
        for (i, p) in PRESETS.iter().enumerate() {
            let on = c.own(light).get("surface").is_some_and(|s| *s == format!("#{:06x}", p.2[0]));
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
                row("Task Manager", Act::TaskManager),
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
            if let Some(label) = self.updates.label() {
                m.extend([row(label, Act::Update), gap()]);
            }
            m.push(row("Quit lowdock", Act::Leave));
            return m;
        };
        match &item.kind {
            Kind::Tool(Tool::Shelf) => {
                let mut m = vec![row("Open", Act::Activate(i.unwrap_or(0)))];
                if !self.tools.shelf.files.is_empty() {
                    m.push(row("Take Everything Off", Act::Tool(Action::ClearShelf)));
                }
                m.extend([gap(), row("Remove from Dock", Act::Flip(|c| &mut c.shelf))]);
                m
            }
            Kind::Tool(Tool::Weather) => vec![
                row("Open", Act::Activate(i.unwrap_or(0))),
                row("Choose the Place\u{2026}", Act::Tool(Action::OpenSettings)),
                gap(),
                row("Remove from Dock", Act::Flip(|c| &mut c.weather)),
            ],
            Kind::Tool(Tool::Stats) => vec![
                row("Open", Act::Activate(i.unwrap_or(0))),
                row("Task Manager", Act::TaskManager),
                gap(),
                row("Remove from Dock", Act::Flip(|c| &mut c.stats)),
            ],
            Kind::Tool(Tool::Clipboard) => {
                let mut m = vec![row("Open", Act::Activate(i.unwrap_or(0))), Row { checked: c.clipboard_paused, ..row("Pause", Act::Flip(|c| &mut c.clipboard_paused)) }];
                if !self.tools.clips.items.is_empty() {
                    m.push(row("Clear", Act::Tool(Action::ClearClips)));
                }
                m.extend([gap(), row("Remove from Dock", Act::Flip(|c| &mut c.clipboard))]);
                m
            }
            Kind::Bin => {
                let mut m = vec![row("Open", Act::OpenBin)];
                if self.bin_full {
                    m.push(row("Empty Recycle Bin\u{2026}", Act::AskEmpty));
                }
                m
            }
            Kind::Folder => vec![row(format!("Open \u{201c}{}\u{201d}", item.app.name), Act::OpenFolder(item.app.path.clone())), gap(), row("Remove from Dock", Act::RemoveFolder(item.app.path.clone()))],
            Kind::Group(_) => vec![row("Open", Act::Activate(i.unwrap_or(0))), row("Take All Out of the Folder", Act::Ungroup(item.app.name.clone()))],
            Kind::Start => vec![
                row("Show the Desktop", Act::Keys(VK_D)),
                row("Task View", Act::Keys(VK_TAB)),
                row("Task Manager", Act::TaskManager),
                gap(),
                row("Settings", Act::Keys(VK_I)),
                row("Run\u{2026}", Act::Keys(VK_R)),
                row("Computer Tools\u{2026}", Act::Keys(VK_X)),
                gap(),
                row("Windows' Own Start", Act::Start),
                row("Remove from Dock", Act::Flip(|c| &mut c.start)),
            ],
            Kind::Search => vec![row("Search", Act::Search), row("Remove from Dock", Act::Flip(|c| &mut c.search))],
            Kind::Media => {
                let playing = self.playing().is_some_and(|p| p.playing);
                let mut m = vec![
                    row(if playing { "Pause" } else { "Play" }, Act::Media(1)),
                    row("Next", Act::Media(2)),
                    row("Previous", Act::Media(0)),
                ];
                if self.config.sounds
                    && let Some(program) = self.playing_program().filter(|p| self.app_volume(p).is_some())
                {
                    m.push(gap());
                    m.push(Row { volume: Some(program), ..row("Volume", Act::Nothing) });
                }
                m.extend([gap(), row("Go to Player", Act::Player), row(if self.config.floater.open { "Put Player Back" } else { "Pop Out Player" }, Act::PopOut(self.config.floater.open)), row("Remove from Dock", Act::Flip(|c| &mut c.media))]);
                m
            }
            Kind::Countdown => vec![row("Stop the Timer", Act::Activate(i.unwrap_or(0))), row("One More Minute", Act::Minute)],
            Kind::Timer(_) | Kind::Do(_) | Kind::Setting(_) => vec![row(item.app.name.clone(), Act::Activate(i.unwrap_or(0)))],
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
                // What the app itself offers, which often has a new window already
                let own = tasks::of(&item.app, item.windows.first().map(|w| w.hwnd()));
                if item.windows.is_empty() {
                    m.push(row("Open", Act::New(item.clone())));
                } else if !own.tasks.iter().any(|t| t.name.to_lowercase().contains("new window")) {
                    m.push(row("New Window", Act::New(item.clone())));
                }
                m.extend(own.tasks.into_iter().map(|t| row(t.name.clone(), Act::Task(t))));
                m.push(gap());
                let recent = m.len();
                if let Some((_, muted)) = self.loudness(item) {
                    m.push(Row { volume: Some(item.app.program.clone()), ..row("Volume", Act::Nothing) });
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
                // As many as there is room for
                let free = ((MENU - m.iter().map(Row::tall).sum::<f32>()) / 30.0).max(0.0) as usize;
                if !own.recent.is_empty() && free > 1 {
                    let list = own.recent.into_iter().take(free - 1).map(|t| row(t.name.clone(), Act::Task(t)));
                    let all: Vec<Row> = std::iter::once(Row { heading: true, ..row(own.heading, Act::Nothing) }).chain(list).chain([gap()]).collect();
                    m.splice(recent..recent, all);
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
            if chosen.is_some_and(|c| new.get(c).is_none_or(|r| !r.picks())) {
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
                    Act::Preset(p) => *self.config.own_mut(self.raw_theme.0) = config::preset(p),
                    Act::Look(l) => self.set_look(l),
                    _ => self.config.own_mut(self.raw_theme.0).clear(),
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
            Act::TaskManager => {
                self.hide();
                desktop::open("taskmgr.exe");
            }
            Act::Start => {
                self.hide();
                taskbar::windows_key(None);
            }
            Act::Keys(k) => {
                self.hide();
                taskbar::windows_key(Some(k));
            }
            Act::Task(t) => {
                self.hide();
                tasks::run(&t);
            }
            Act::QuickSettings => taskbar::windows_key(Some(VK_A)),
            Act::Notifications => taskbar::windows_key(Some(VK_N)),
            Act::OpenBin => desktop::open("shell:RecycleBinFolder"),
            Act::Update => self.updates.go(),
            Act::Tool(a) => self.do_tool(a),
            Act::Empty => aside::empty_bin(),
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
                let muted = self.sounds.now.lock().unwrap().get(&p).is_some_and(|s| s.2);
                self.sounds.ask(sound::Ask::Mute(p, !muted));
            }
            Act::Pin(a) => {
                self.pins.push(a);
                self.save_pins();
            }
            Act::Unpin(p) => {
                self.pins.retain(|a| a.path != p);
                self.remove_from_groups(&p);
                self.save_pins();
            }
            Act::GroupApp(p) => self.open_group_app(&p, false),
            Act::TakeOut(group, path) => {
                self.take_out_of_group(&group, &path);
                self.changed();
            }
            Act::Ungroup(name) => {
                self.config.groups.retain(|g| g.name != name);
                self.changed();
            }
            Act::Login(p) => {
                if self.config.open_at_login.contains(&p) {
                    self.config.open_at_login.retain(|o| *o != p);
                } else {
                    self.config.open_at_login.push(p);
                    // The dock opens them, so it has to start by itself
                    if !self.at_login {
                        desktop::start_at_login(true);
                    }
                    self.at_login = true;
                }
                self.changed();
            }
            Act::AtLogin(yes) => {
                if yes {
                    desktop::start_at_login(true);
                    self.at_login = true;
                }
                self.config.not_at_login = if yes { String::new() } else { own_path() };
                self.config.asked_login = true;
                self.changed();
                self.say_where();
            }
            Act::Never(p) => {
                let gone: Vec<String> = self.pins.iter().filter(|a| a.program == p).map(|a| a.path.clone()).collect();
                for path in gone {
                    self.remove_from_groups(&path);
                }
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
            Act::PopOut(_) => self.toggle_float(),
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

    /// Stats and the weather are only read while the dock is on screen
    fn look_at_tools(&mut self) {
        if self.tool_looked.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.tool_looked = Instant::now();
        if self.config.stats && self.tools.stats.look() {
            self.dirty = true;
        }
        if self.config.weather {
            if let Some(place) = self.config.weather_place.clone()
                && self.tools.weather.due()
                && !self.tools.weather.busy()
            {
                self.tools.weather.ask(&place);
            }
        } else {
            self.tools.weather.forget();
        }
    }

    /// Stores the shelf's list, and says how many are on it
    fn shelf_changed(&mut self) {
        self.tools.shelf.look();
        self.tools.shelf.save(&desktop::config_dir().join("shelf.json"));
        self.refresh_items();
        self.dirty = true;
    }

    fn open_tool(&mut self, tool: Tool, i: usize) {
        self.close_popup();
        if tool == Tool::Shelf {
            self.tools.shelf.look();
        }
        let along = self.middle(i);
        self.popup = Popup::Tool { id: tool, along, chosen: 0, first: 0 };
        self.dirty = true;
    }

    fn do_tool(&mut self, action: Action) {
        match action {
            Action::Clip(i) => {
                if let Some(text) = self.tools.clips.items.get(i).cloned() {
                    desktop::copy(self.hwnd, &text);
                    self.tools.clips.seen = unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() };
                    self.hide();
                }
            }
            Action::RemoveClip(i) => {
                self.tools.clips.remove(i);
                if let Popup::Tool { chosen, first, .. } = &mut self.popup {
                    *chosen = (*chosen).min(self.tools.clips.items.len().saturating_sub(1));
                    *first = (*first).min(self.tools.clips.items.len().saturating_sub(10));
                }
                self.dirty = true;
            }
            Action::ClearClips => {
                self.tools.clips.clear();
                if let Popup::Tool { chosen, first, .. } = &mut self.popup {
                    *chosen = 0;
                    *first = 0;
                }
                self.dirty = true;
            }
            Action::PauseClips => {
                self.config.clipboard_paused = !self.config.clipboard_paused;
                self.changed();
            }
            Action::StatsTaskManager => {
                self.hide();
                desktop::open("taskmgr.exe");
            }
            Action::OpenSettings => {
                self.close_popup();
                self.open_settings();
            }
            Action::PlaceField => {
                self.place_focus = true;
                if let Some(p) = &self.panel {
                    focus(p.hwnd);
                }
            }
            Action::ChoosePlace(i) => {
                if let Some(f) = self.tools.place.found.get(i).cloned() {
                    self.config.weather_fahrenheit = f.country.eq_ignore_ascii_case("US");
                    self.config.weather_place = Some(f.place);
                    self.tools.weather.forget();
                    self.tools.place.forget();
                    self.place_focus = false;
                    self.changed();
                }
            }
            Action::ShelfFile(i) => {
                if self.tools.shelf.kind(i) != crate::shelf::Kind::Gone
                    && let Some(path) = self.tools.shelf.files.get(i).cloned()
                {
                    desktop::open(&path);
                    self.hide();
                }
            }
            Action::RemoveShelf(i) => {
                self.tools.shelf.remove(i);
                self.shelf_changed();
                if let Popup::Tool { chosen, first, .. } = &mut self.popup {
                    let n = self.tools.shelf.files.len();
                    *chosen = (*chosen).min(n.saturating_sub(1));
                    *first = (*first).min(n.saturating_sub(16));
                }
            }
            Action::ClearShelf => {
                self.tools.shelf.clear();
                self.shelf_changed();
                if let Popup::Tool { chosen, first, .. } = &mut self.popup {
                    *chosen = 0;
                    *first = 0;
                }
            }
        }
    }

    /// Windows says when the clipboard changes
    pub fn clipboard_changed(&mut self) {
        let seq = unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() };
        if seq == self.tools.clips.seen {
            return;
        }
        self.tools.clips.seen = seq;
        if !self.config.clipboard || self.config.clipboard_paused {
            return;
        }
        if let Some(text) = crate::clips::capture(self.hwnd) {
            self.tools.clips.add(text);
            if matches!(self.popup, Popup::Tool { id: Tool::Clipboard, .. }) {
                self.dirty = true;
            }
        }
    }

    /// Starts and stops listening, and moves the bars. The rest of the dock is left as it is for that.
    fn follow_wave(&mut self) {
        let key = match &self.popup {
            Popup::Preview { key, .. } if self.config.visualizer && self.bars_at.is_some() => key.clone(),
            // Or the player on the drop
            _ if self.config.visualizer && self.bars_at.is_some() && self.told.has_player() => "&media".into(),
            // Or the one in its own window, but not under a game
            _ if self.config.visualizer && self.float.bars_at.is_some() && !self.float.in_dock && !self.filled => "&float".into(),
            _ => {
                self.wave = None;
                self.bars = Default::default();
                return;
            }
        };
        if key == "&float" && self.music.is_some() {
            // It is listened to already, for the dance
            self.wave = None;
            let now = self.music.as_ref().map(|w| *w.now.lock().unwrap());
            if let Some(now) = now.filter(|n| *n != self.bars) {
                self.bars = now;
                self.move_float_bars();
            }
            return;
        }
        if self.wave.as_ref().is_none_or(|w| w.0 != key) {
            let w = if key != "&media" && key != "&float" {
                self.items.iter().find(|i| i.key() == key).and_then(|i| i.windows.first())
            } else {
                self.playing().and_then(|p| self.windows.iter().find(|w| media::plays(&p.app.to_lowercase(), &w.program)))
            };
            let pid = w.and_then(|w| {
                let mut pid = 0;
                unsafe { GetWindowThreadProcessId(w.hwnd(), Some(&mut pid)) };
                (pid != 0).then_some(pid)
            });
            self.wave = Some((key, crate::wave::Wave::of(pid), Instant::now()));
        }
        let Some(wave) = self.wave.as_mut().filter(|w| w.2.elapsed() > Duration::from_millis(30)) else { return };
        wave.2 = Instant::now();
        let now = *wave.1.now.lock().unwrap();
        if now == self.bars {
            return;
        }
        self.bars = now;
        self.move_bars();
        if !self.filled {
            self.move_float_bars();
        }
    }

    fn go_to_player(&mut self) {
        let Some(p) = self.playing() else { return };
        let id = p.app.to_lowercase();
        let w = self.windows.iter().find(|w| media::plays(&id, &w.program));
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
        let Ok(sheet) = Sheet::new((580.0 * s) as usize, 10) else { return };
        unsafe {
            let Ok(instance) = GetModuleHandleW(None) else { return };
            let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let Ok(hwnd) = CreateWindowExW(style, w!("lowdock-settings"), w!("Dock Settings"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None) else { return };
            self.panel = Some(Panel { hwnd, sheet, at: (0, 0) });
            self.page = 0;
            self.scrolled = 0.0;
            self.knobs = Default::default();
        }
        self.find_colours();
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

    fn place_typed(&mut self, c: Option<char>) {
        if !self.place_focus {
            return;
        }
        let Some(c) = c else { return };
        match c {
            '\r' | '\n' => {
                let text = self.tools.place.text.trim().to_string();
                if text.chars().count() < 2 {
                    self.tools.place.said = "Type at least two letters".into();
                    self.tools.place.found.clear();
                } else {
                    self.tools.place.ask();
                }
            }
            '\u{8}' => {
                self.tools.place.text.pop();
                self.tools.place.cancel();
            }
            '\u{7f}' => {
                self.tools.place.text.clear();
                self.tools.place.cancel();
            }
            c if !c.is_control() && self.tools.place.text.chars().count() < 80 => {
                self.tools.place.text.push(c);
                self.tools.place.cancel();
            }
            _ => {}
        }
        self.draw_panel();
    }

    fn close_settings(&mut self) {
        if let Some(p) = self.panel.take() {
            unsafe {
                let _ = PostMessageW(Some(p.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            self.config.save();
            self.stale = true; // it may have been behind the glass
        }
        self.sliding = None;
        self.place_focus = false;
        self.tools.place.forget();
    }

    fn draw_panel(&mut self) {
        let Some(mut p) = self.panel.take() else { return };
        // Once to see how tall it is, once to draw it that tall, or as tall as fits, to be scrolled
        let screen = self.screen;
        let room = (screen.bottom - screen.top - 24) as f32;
        let w = p.sheet.w;
        let all = self.draw_settings(&mut Canvas::new(w, 1, &mut vec![[0; 4]; w], UNUSED), 1.0);
        let tall = (500.0 * self.scale).min(room).floor();
        self.scrolled = self.scrolled.clamp(0.0, (all - tall).max(0.0));
        if p.sheet.h != tall as usize
            && let Ok(new) = Sheet::new(w, tall as usize)
        {
            p.sheet = new;
        }
        let (h, was) = (p.sheet.h, p.sheet.used);
        let mut c = Canvas::new(w, h, p.sheet.pixels(), was);
        self.draw_settings(&mut c, tall);
        p.sheet.used = c.used;
        p.at = ((screen.left + screen.right - w as i32) / 2, (screen.top + screen.bottom - tall as i32) / 2);
        present(p.hwnd, &p.sheet, POINT { x: p.at.0, y: p.at.1 }, None);
        self.panel = Some(p);
    }

    fn follow_panel(&mut self, p: POINT) {
        if self.tools.place.poll() {
            self.dirty = true;
        }
        let Some(panel) = &self.panel else { return };
        let new = ((p.x - panel.at.0) as f32, (p.y - panel.at.1) as f32);
        let moved = new != self.panel_pointer;
        self.panel_pointer = new;
        if let Some((k, track)) = self.sliding {
            // Windows doesn't always say that the button was let go of, and either can be the main one
            if ![VK_LBUTTON, VK_RBUTTON].iter().any(|b| unsafe { GetAsyncKeyState(b.0 as i32) } < 0) {
                // Mostly it only hasn't been told yet, which comes with where that was
                if self.slid.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(150) {
                    self.stop_sliding(None);
                }
            } else if moved {
                self.slid = None;
                self.slide_to(k, track);
            }
        } else if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0 {
            // Clicking anywhere but the settings and the dock closes them
            let on = unsafe { WindowFromPoint(p) };
            if on != panel.hwnd && on != self.hwnd {
                self.close_settings();
                return;
            }
        }
        let (page, moves, step) = (self.page, self.animates(), self.step);
        if self.knobs.go(page, moves, step) || moved || self.dirty {
            self.draw_panel();
        }
    }

    /// The sliders for the colours start at those in use
    fn find_colours(&mut self) {
        let (hue, light) = config::palette_of(&config::theme(&self.config, self.raw_theme));
        self.hue = hue.unwrap_or(self.hue);
        self.light = ((light - 0.04) / 0.92).clamp(0.0, 1.0);
    }

    /// `x` is where the button was let go of, which can be further than was looked at last
    fn stop_sliding(&mut self, x: Option<f32>) {
        self.slid = None;
        if let Some((k, track)) = self.sliding.take() {
            if let Some(x) = x {
                self.panel_pointer.0 = x;
                self.slide_to(k, track);
            }
            self.place(None);
            self.changed();
        }
    }

    fn slide_to(&mut self, k: Slide, track: Rect) {
        let at = crate::view::along(&track, self.panel_pointer.0);
        let c = &mut self.config;
        let was = (c.icon_size, c.magnification);
        match k {
            Slide::Icon => {
                c.icon_size = (28.0 + 68.0 * at).round();
            }
            Slide::Magnify => {
                c.magnification = ((1.1 + 1.1 * at) * 10.0).round() / 10.0;
            }
            Slide::Clear => c.opacity = Some(((0.95 - 0.95 * at) * 100.0).round() / 100.0),
            Slide::Hue | Slide::Light => {
                if k == Slide::Hue {
                    self.hue = at;
                } else {
                    self.light = at;
                }
                *c.own_mut(self.raw_theme.0) = config::palette(self.hue, 0.04 + self.light * 0.92);
            }
        }
        if was != (self.config.icon_size, self.config.magnification) {
            self.icons.clear();
        }
        self.dirty = true;
    }

    fn click_panel(&mut self) {
        // It may have come here faster than the dock looks where it is
        let mut p = POINT::default();
        if let (Some(panel), Ok(())) = (&self.panel, unsafe { GetCursorPos(&mut p) }) {
            self.panel_pointer = ((p.x - panel.at.0) as f32, (p.y - panel.at.1) as f32);
        }
        let (x, y) = self.panel_pointer;
        let Some(what) = self.panel_hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| h.1.clone()) else { return };
        if !matches!(what, Do::Tool(Action::PlaceField)) {
            self.place_focus = false;
        }
        match what {
            Do::Dismiss => return self.close_settings(),
            Do::Tab(i) => {
                if i != self.page {
                    self.knobs.turned = Some(Instant::now());
                }
                self.page = i.min(crate::view::SETTINGS_PAGES.len() - 1);
                self.scrolled = 0.0;
            }
            Do::DockMode(m) => {
                self.config.auto_hide = m == 0;
                self.config.make_room = m == 2;
                self.place(None);
                self.changed();
            }
            Do::Slide(k, track) => {
                self.sliding = Some((k, track));
                self.slide_to(k, track);
            }
            Do::Flip(f) => self.flip(f),
            Do::CheckUpdates => self.updates.check(),
            Do::Update => self.updates.go(),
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
            Do::Effects(e) => {
                self.config.effects = e.into();
                self.changed();
            }
            Do::DayNight => {
                self.config.flip_day_night(self.raw_theme.0);
                self.find_colours();
                self.changed();
            }
            Do::PetKind(kind) => {
                self.config.pet_kind = kind.into();
                self.changed();
            }
            Do::LyricsSide(side) => {
                self.config.lyrics_side = side.into();
                self.changed();
            }
            Do::Share(saving) => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg(if saving { "export" } else { "import" }).spawn();
                }
            }
            Do::Theme => {
                self.config.own_mut(self.raw_theme.0).clear();
                self.find_colours();
                self.changed();
            }
            Do::Preset(i) => {
                *self.config.own_mut(self.raw_theme.0) = config::preset(i);
                self.find_colours();
                self.changed();
            }
            Do::Allow(p) => {
                self.config.ignored.retain(|i| *i != p);
                self.changed();
            }
            Do::StartIcon(shape) => {
                self.config.start_icon = shape.into();
                self.changed();
            }
            Do::Tool(a) => self.do_tool(a),
            _ => {}
        }
        self.draw_panel();
    }

    // ---- Popups ----

    fn click_popup(&mut self) {
        let (x, y) = self.pointer;
        let Some(what) = self.hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| (h.0, h.1.clone())) else { return };
        self.click_on(what);
    }

    pub(crate) fn click_on(&mut self, what: (Rect, Do)) {
        let x = self.pointer.0;
        match what.1 {
            Do::Row(i) => self.choose_row(i),
            Do::Go(w) => {
                desktop::go_to(&w);
                self.hide();
            }
            Do::Close(w) => unsafe {
                let _ = PostMessageW(Some(w.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Do::Play(app, k) => {
                let a = [media::Ask::Previous, media::Ask::Toggle, media::Ask::Next].into_iter().nth(k).unwrap_or(media::Ask::Toggle);
                self.media.ask_of(app, a);
            }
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
            Do::GroupApp(p) => self.open_group_app(&p, false),
            Do::Microphone => self.mute_microphone(),
            Do::File(i) => self.open_file(i),
            Do::App(i) => self.run_from_start(i, false),
            Do::Start(i) => self.start_clicked(i),
            Do::Power(n) => self.power_from_start(n),
            Do::Page(p) => self.show_page(p),
            Do::Letter(n) => self.jump_in_start(n),
            Do::Update => {
                self.hide();
                self.updates.go();
            }
            Do::Place(i) => self.open_place(i),
            Do::PcSettings => {
                self.hide();
                desktop::open("ms-settings:");
            }
            Do::Folder => {
                if let Popup::Stack { path, .. } = &self.popup {
                    desktop::open(path);
                }
                self.hide();
            }
            Do::Tool(a) => self.do_tool(a),
            Do::VolumeMute(program) => {
                let muted = self.sounds.now.lock().unwrap().get(&program).is_some_and(|s| s.2);
                self.sounds.ask(sound::Ask::Mute(program, !muted));
            }
            Do::Volume(..) => {}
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
        let resting = self.hovering && self.hovered.elapsed() > Duration::from_millis(150) && !matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. } | Popup::Start(_) | Popup::Group { .. } | Popup::Tool { .. });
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
        self.keys = true; // first, as the glass is looked at for all of the menu then
        self.show();
        self.files_asked = false;
        (self.asked, self.focused, self.adding) = (Instant::now(), false, false);
        self.take_focus(true);
        let front = self.items.iter().position(|i| i.windows.iter().any(|w| w.handle == self.front));
        self.select(front.unwrap_or(0));
    }

    /// Reads which files there are, which waits until something is typed, as it takes memory
    pub fn want_files(&mut self) {
        if !self.config.search_files || std::mem::replace(&mut self.files_asked, true) {
            return;
        }
        let files = self.files.clone();
        std::thread::spawn(move || {
            let now = desktop::all_files();
            *files.lock().unwrap() = now;
            FOUND.store(true, Ordering::Relaxed);
        });
    }

    fn end_keys(&mut self) {
        if self.keys {
            self.keys = false;
            self.adding = false;
            self.take_focus(false);
            self.query.clear();
            self.refresh_items();
            // What it read to search in is read again the next time, so it doesn't have to be kept
            *self.files.lock().unwrap() = Default::default();
            unsafe {
                if let Ok(heap) = GetProcessHeap() {
                    HeapCompact(heap, HEAP_FLAGS(0));
                }
            }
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
        if matches!(self.popup, Popup::Start(_)) {
            return self.start_typed(c);
        }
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
        self.want_files();
        self.refresh_items();
        self.select(0);
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        self.dirty = true;
        if matches!(self.popup, Popup::Start(_)) {
            return self.start_key(k, shift);
        }
        let group = match &self.popup {
            Popup::Group { name, chosen, first, .. } => Some((name.clone(), *chosen, *first)),
            _ => None,
        };
        if let Some((name, mut chosen, mut first)) = group {
            let apps = self.group_apps(&name);
            let n = apps.len();
            let to = match k {
                VK_LEFT => chosen.map_or(0, |c| c.saturating_sub(1)),
                VK_RIGHT => chosen.map_or(0, |c| (c + 1).min(n.saturating_sub(1))),
                VK_UP => chosen.map_or(0, |c| c.saturating_sub(3)),
                VK_DOWN => chosen.map_or(0, |c| (c + 3).min(n.saturating_sub(1))),
                VK_RETURN => {
                    if let Some(c) = chosen
                        && let Some(app) = apps.get(c)
                    {
                        let path = app.path.clone();
                        self.open_group_app(&path, shift);
                    }
                    return;
                }
                VK_ESCAPE => {
                    self.close_popup();
                    return;
                }
                _ => return,
            };
            if n > 0 {
                chosen = Some(to.min(n - 1));
                let row = chosen.unwrap_or(0) / 3;
                if row < first {
                    first = row;
                }
                if row >= first + 3 {
                    first = row + 1 - 3;
                }
            }
            if let Popup::Group { chosen: c, first: f, .. } = &mut self.popup {
                *c = chosen;
                *f = first;
            }
            return;
        }
        if let Popup::Tool { id, chosen, first, .. } = &mut self.popup {
            match id {
                Tool::Shelf => {
                    let n = self.tools.shelf.files.len();
                    let to = match k {
                        VK_LEFT => chosen.checked_sub(1),
                        VK_RIGHT => Some((*chosen + 1).min(n.saturating_sub(1))),
                        VK_UP => Some(chosen.saturating_sub(4)),
                        VK_DOWN => Some((*chosen + 4).min(n.saturating_sub(1))),
                        VK_RETURN => {
                            let i = *chosen;
                            if i < n {
                                return self.do_tool(Action::ShelfFile(i));
                            }
                            return;
                        }
                        VK_DELETE if *chosen < n => {
                            let i = *chosen;
                            return self.do_tool(Action::RemoveShelf(i));
                        }
                        VK_ESCAPE => return self.close_popup(),
                        _ => return,
                    };
                    if let Some(to) = to {
                        *chosen = to;
                        let line = to / 4 * 4;
                        *first = (*first).clamp(line.saturating_sub(12), line);
                    }
                    return;
                }
                Tool::Weather => {
                    let last = self.tools.weather.ahead().len().saturating_sub(8);
                    match k {
                        VK_LEFT => *first = first.saturating_sub(1),
                        VK_RIGHT => *first = (*first + 1).min(last),
                        VK_ESCAPE => return self.close_popup(),
                        _ => {}
                    }
                    return;
                }
                Tool::Stats => {
                    if k == VK_ESCAPE {
                        return self.close_popup();
                    }
                    return;
                }
                Tool::Clipboard => {
                    let n = self.tools.clips.items.len();
                    let to = match k {
                        VK_UP => chosen.checked_sub(1),
                        VK_DOWN => Some((*chosen + 1).min(n.saturating_sub(1))),
                        VK_RETURN => {
                            let i = *chosen;
                            if i < n {
                                return self.do_tool(Action::Clip(i));
                            }
                            return;
                        }
                        VK_DELETE if *chosen < n => {
                            let i = *chosen;
                            return self.do_tool(Action::RemoveClip(i));
                        }
                        VK_ESCAPE => return self.close_popup(),
                        _ => return,
                    };
                    if let Some(to) = to {
                        *chosen = to;
                        if to < *first {
                            *first = to;
                        } else if to >= *first + 10 {
                            *first = to - 9;
                        }
                    }
                    return;
                }
            }
        }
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
                if let Some(program) = chosen.and_then(|i| rows.get(i)).and_then(|r| r.volume.clone()) {
                    match k {
                        VK_LEFT | VK_RIGHT => {
                            self.sounds.ask(sound::Ask::App(program, if k == VK_RIGHT { 0.05 } else { -0.05 }));
                            return;
                        }
                        VK_RETURN => {
                            let muted = self.sounds.now.lock().unwrap().get(&program).is_some_and(|s| s.2);
                            self.sounds.ask(sound::Ask::Mute(program, !muted));
                            return;
                        }
                        _ => {}
                    }
                }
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
                *chosen = (1..=n).map(|j| (from + step * j).rem_euclid(n) as usize).find(|i| rows[*i].picks());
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
            VK_ESCAPE => self.leave(),
            _ => {}
        }
    }

    // ---- Mouse ----

    fn pressed(&mut self) {
        self.handled = false;
        self.shelf_press = None;
        if self.told.over {
            let hit = self.told.on(self.pointer).map(|i| self.told.hits[i].clone());
            if !self.start_seeking(hit, self.pointer.0) && self.told.blob.kind == crate::live::Kind::Player {
                self.told.press = Some(self.pointer);
            }
            return;
        }
        if self.over_popup || matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. } | Popup::Start(_) | Popup::Group { .. } | Popup::Tool { .. }) {
            if matches!(self.popup, Popup::Start(_)) {
                self.start_pressed();
            } else if self.over_popup {
                let (x, y) = self.pointer;
                let hit = self.hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| h.1.clone());
                if let Some(Do::Volume(program, track)) = hit {
                    let v = ((self.pointer.0 - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
                    self.sounds.ask(sound::Ask::SetApp(program.clone(), v));
                    self.volume_drag = Some((program, track, v));
                    self.handled = true;
                    self.dirty = true;
                } else if matches!(self.popup, Popup::Tool { id: Tool::Shelf, .. })
                    && let Some(Do::Tool(Action::ShelfFile(i))) = hit
                    && self.tools.shelf.kind(i) != crate::shelf::Kind::Gone
                {
                    self.shelf_press = Some((i, self.pointer.0, self.pointer.1));
                } else if matches!(&self.popup, Popup::Preview { key, .. } if key == "&media") {
                    let hit = self.hits.iter().rev().find(|h| h.0.holds(x, y)).cloned();
                    if !self.start_seeking(hit, x) {
                        self.player_press = Some((x, y));
                    }
                }
            }
            return;
        }
        if self.click_pet() {
            self.handled = true;
            return;
        }
        let at = self.laid(self.pointer);
        // The shadow of what is above the dock is no part of it
        let on = self.slot_at(at.0 - self.row_left()).filter(|_| self.hovering);
        if on.is_some_and(|i| self.items[i].kind == Kind::Divider) {
            self.resize = Some((at.1, self.config.icon_size));
        } else {
            self.press = Some((on, self.pointer.0, self.pointer.1, Instant::now()));
        }
    }

    fn released(&mut self) {
        let press = self.press.take();
        self.shelf_press = None;
        if self.volume_drag.take().is_some() {
            self.handled = false;
            return;
        }
        self.told.press = None;
        self.player_press = None;
        if self.stop_seeking() {
            self.handled = false;
            return;
        }
        if self.resize.take().is_some() {
            self.icons.clear();
            self.place(None);
            self.changed();
        } else if self.float.pulling {
            self.let_go_float();
        } else if let Some(path) = self.drag.take() {
            let onto = self.drag_onto.take();
            // Only passing by, so it takes that place
            if let Some((near, _)) = self.drag_near.take().filter(|_| onto.is_none())
                && let (Some(from), Some(to)) = (self.pins.iter().position(|a| a.path == path), self.pins.iter().position(|a| a.path == near))
            {
                let a = self.pins.remove(from);
                self.pins.insert(to, a);
            }
            if let Some(target) = onto {
                self.join_group(&path, &target);
            } else if self.dragged_out() {
                // Dropped well away from the dock, it comes off
                self.pins.retain(|a| a.path != path);
                self.remove_from_groups(&path);
            }
            self.save_pins();
        } else if self.handled {
        } else if self.told.over {
            self.click_drop();
        } else if matches!(self.popup, Popup::Start(_)) {
            if !self.start_released() {
                if self.over_popup {
                    self.click_popup();
                } else {
                    self.hide();
                }
            }
        } else if self.over_popup {
            self.click_popup();
        } else if matches!(self.popup, Popup::Menu { .. } | Popup::Stack { .. } | Popup::Group { .. } | Popup::Tool { .. }) {
            self.close_popup();
        } else if let Some(i) = press.and_then(|p| p.0).filter(|i| self.hot() == Some(*i)) {
            self.activate(i, false);
        } else if press.is_some_and(|p| p.0.is_none()) && self.on_wing() {
            self.told.open_player();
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

/// Shows a sheet as a window: all of it, or only the part that has changed
pub fn present(hwnd: HWND, sheet: &Sheet, at: POINT, part: Option<[usize; 4]>) {
    if part.is_some_and(|p| p[0] >= p[2] || p[1] >= p[3]) {
        return;
    }
    let size = SIZE { cx: sheet.w as i32, cy: sheet.h as i32 };
    unsafe {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let from = POINT::default();
        let part = part.map(|p| RECT { left: p[0] as i32, top: p[1] as i32, right: p[2].min(sheet.w) as i32, bottom: p[3].min(sheet.h) as i32 });
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &at,
            psize: &size,
            hdcSrc: sheet.dc,
            pptSrc: &from,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: part.as_ref().map_or(std::ptr::null(), |p| p),
            ..Default::default()
        };
        let _ = UpdateLayeredWindowIndirect(hwnd, &info);
    }
}

/// Whether the pointer is at the edge the dock comes out of. In place of the taskbar that is all of the bottom one,
/// as it is with Windows' own; elsewhere there are scroll bars, and it is only as long as the dock.
fn at_edge(p: POINT, s: &RECT, w: &RECT, half: i32, position: &str, whole: bool) -> bool {
    let (mx, my) = ((w.left + w.right) / 2, (w.top + w.bottom) / 2);
    let on = p.x >= s.left && p.x < s.right && p.y >= s.top && p.y < s.bottom;
    on && match position {
        "left" => p.x <= s.left + 1 && (p.y - my).abs() < half,
        "right" => p.x >= s.right - 2 && (p.y - my).abs() < half,
        _ => p.y >= s.bottom - 2 && (whole || (p.x - mx).abs() < half),
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    #[test]
    fn comes_out_along_the_whole_bottom() {
        let s = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let at = |x, y, position, whole| at_edge(POINT { x, y }, &s, &s, 150, position, whole);
        assert!(at(960, 1079, "bottom", false) && at(960, 1079, "bottom", true));
        assert!(at(20, 1079, "bottom", true) && at(1900, 1079, "bottom", true));
        assert!(!at(20, 1079, "bottom", false)); // the taskbar is there
        assert!(!at(20, 1000, "bottom", true) && !at(-5, 1079, "bottom", true));
        assert!(at(0, 540, "left", true) && !at(0, 20, "left", true));
        assert!(at(1919, 540, "right", true) && !at(1919, 20, "right", true));
    }
}

pub fn with<R>(f: impl FnOnce(&mut Dock) -> R) -> Option<R> {
    // Windows calls back in while the dock is busy with something it asked for; those can wait
    DOCK.with(|d| d.try_borrow_mut().ok().and_then(|mut d| d.as_mut().map(f)))
}

const FOCUS: u32 = WM_APP + 1;
const FOCUS_PANEL: u32 = WM_APP + 2;
const HEARD: u32 = WM_APP + 3;
/// From `lowdock app 1` and the like, which run beside the dock
const TOLD: u32 = WM_APP + 4;
/// How often the dock was in its own picture of the screen
pub static SEEN_ITSELF: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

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
            with(|d| d.stop_sliding(Some((l.0 & 0xffff) as i16 as f32)));
        }
        WM_MOUSEWHEEL => {
            with(|d| {
                d.scrolled -= (w.0 >> 16) as i16 as f32 * 0.6 * d.scale;
                d.draw_panel();
            });
        }
        WM_CHAR => {
            with(|d| d.place_typed(char::from_u32(w.0 as u32)));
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
        WM_CLIPBOARDUPDATE => {
            with(Dock::clipboard_changed);
        }
        WM_LBUTTONDOWN => {
            let _ = unsafe { SetCapture(hwnd) };
            // It may have come here faster than the dock looks where it is
            with(Dock::follow_pointer);
            with(Dock::pressed);
        }
        WM_MOUSEMOVE => {
            // Pulled off the dock it keeps up with the pointer, and not with the next drawing
            with(Dock::pull_along);
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            with(Dock::released);
        }
        WM_MBUTTONUP => {
            with(|d| {
                d.follow_pointer();
                if let Some(i) = d.start_at_pointer().filter(|_| d.over_popup) {
                    d.run_from_start(i, true);
                } else if d.over_popup {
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
                d.follow_pointer();
                if d.over_popup && matches!(d.popup, Popup::Start(_)) {
                    d.right_click_start();
                } else if d.over_popup && matches!(d.popup, Popup::Group { .. }) {
                    let name = if let Popup::Group { name, .. } = &d.popup { Some(name.clone()) } else { None };
                    let (x, y) = d.pointer;
                    let path = d.hits.iter().rev().find(|h| h.0.holds(x, y)).and_then(|h| if let Do::GroupApp(p) = &h.1 { Some(p.clone()) } else { None });
                    if let (Some(name), Some(path)) = (name, path) {
                        let rows = vec![
                            row("Open", Act::GroupApp(path.clone())),
                            row("Take Out of the Folder", Act::TakeOut(name, path.clone())),
                            row("Remove from Dock", Act::Unpin(path)),
                        ];
                        let along = d.laid(d.pointer).0;
                        d.close_popup();
                        d.popup = Popup::Menu { rows, along, chosen: None };
                        d.dirty = true;
                    } else {
                        d.close_popup();
                    }
                } else if d.told.over {
                    d.wipe_drop();
                } else if d.over_popup || matches!(d.popup, Popup::Menu { .. } | Popup::Stack { .. } | Popup::Start(_) | Popup::Group { .. } | Popup::Tool { .. }) {
                    d.close_popup();
                } else {
                    d.open_menu(d.slot_at(d.laid(d.pointer).0 - d.row_left()));
                }
            });
        }
        WM_MOUSEWHEEL => {
            const CTRL: usize = 8;
            let by = if (w.0 >> 16) as i16 > 0 { -1 } else { 1 };
            with(|d| if w.0 & CTRL != 0 { d.scroll_app(by) } else { d.scroll(by) });
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_HOTKEY if w.0 as i32 == ESCAPE => {
            with(|d| {
                d.close_popup();
                d.dirty = true;
            });
        }
        WM_HOTKEY => {
            with(|d| if d.keys { d.leave() } else { d.start_keys() });
        }
        FOCUS if w.0 == 0 => focus(hwnd),
        FOCUS => unsafe {
            let front = HWND(w.0 as *mut _);
            if GetForegroundWindow() == hwnd && IsWindowVisible(front).as_bool() && !IsIconic(front).as_bool() {
                let _ = SetForegroundWindow(front);
            }
        },
        HEARD => {
            with(|d| char::from_u32(w.0 as u32).map(|c| d.heard(c)));
        }
        TOLD => {
            with(|d| match w.0 {
                0 => d.open_settings(),
                3 => d.toggle_start(true),
                6 => d.pretend(l.0),
                // An update has come to nothing. With one that works the dock is restarted.
                5 => d.updates.state = crate::updates::State::Failed,
                // Whether there is a newer version is known now
                7 => {
                    d.updates.answered(l.0 != 0);
                    d.draw_panel();
                }
                // Opened again while it runs. Up to 0.8.0 that only looked for icons, which does no harm.
                4 if l.0 == 1 => d.come_out(),
                // A website's icon has come
                4 => {
                    d.icons.clear();
                    d.dirty = true;
                }
                1 => {
                    if d.keys { d.leave() } else { d.start_keys() }
                }
                _ => {
                    // The first app is 1. The Start button, folders and the like aren't counted.
                    let i = d.items.iter().enumerate().filter(|i| i.1.kind == Kind::App).nth((l.0 - 1).max(0) as usize).map(|i| i.0);
                    if let Some(i) = i.filter(|_| d.query.is_empty()) {
                        d.activate(i, false);
                    }
                }
            });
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
        WM_POWERBROADCAST => {
            if matches!(w.0 as u32, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL) {
                with(Dock::came_back);
            }
            return LRESULT(1);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            with(Dock::came_back);
        }
        WM_SETTINGCHANGE => {
            with(|d| d.place(None));
        }
        // Signing out. Windows remembers the taskbar and the icons, so they are given back first.
        WM_ENDSESSION if w.0 != 0 => {
            with(|d| {
                (d.config.replace_taskbar, d.config.make_room) = (false, false); // only here, not in the file
                d.taskbar.keep(false, false);
                d.room.give_back(d.hwnd);
                d.give_mirrors_back();
                d.taskbar.finish();
            });
        }
        WM_DESTROY => {
            with(|d| {
                start::listen_for_key(false);
                d.close_settings();
                d.float_shutdown();
                d.tray = None;
                // First, as it notes where the icons are
                d.taskbar.keep(false, false);
                d.room.give_back(d.hwnd);
                d.give_mirrors_back();
                d.taskbar.finish();
                crate::icons::wait_held(Duration::from_secs(3));
            });
            unsafe {
                let _ = windows::Win32::System::DataExchange::RemoveClipboardFormatListener(hwnd);
                let _ = RevokeDragDrop(hwnd);
                PostQuitMessage(0);
            }
        }
        m if m == SHELL.with(|s| *s) => {
            with(|d| {
                d.wake();
                if w.0 == FLASH {
                    d.flashed(l.0);
                }
            });
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

pub fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // For the copy that watches too, as it asks where screens and icons are
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if let [_, watch, pid, before] = &args[..]
        && watch == "--start-watch"
    {
        std::process::exit(taskbar::start_watcher(pid, before));
    }
    if let [_, watch, pid, before] = &args[..]
        && watch == "--watch"
    {
        if let (Ok(pid), Ok(before)) = (pid.parse(), before.parse()) {
            taskbar::watcher(pid, before);
        }
        return Ok(());
    }
    if let Some(what) = args.get(1).filter(|a| !a.starts_with('-')) {
        let there = || unsafe { FindWindowW(w!("lowdock"), None).ok().filter(|h| !h.is_invalid()) };
        let tell = |message: u32, w: usize, l: isize| {
            if let Some(h) = there() {
                unsafe {
                    let mut pid = 0;
                    GetWindowThreadProcessId(h, Some(&mut pid));
                    let _ = AllowSetForegroundWindow(pid);
                    let _ = PostMessageW(Some(h), message, WPARAM(w), LPARAM(l));
                }
            }
        };
        match what.as_str() {
            // Beside the dock, for a moment, so that what Windows loads for it goes away again
            "icons" => {
                let _ = unsafe { OleInitialize(None) };
                crate::apps::save_icons(args.get(2).and_then(|n| n.parse().ok()).unwrap_or(42).clamp(16, 256));
            }
            "newest" => tell(TOLD, 7, crate::updates::ask() as isize),
            "site" => {
                let _ = unsafe { OleInitialize(None) };
                if args.get(2).is_some_and(|a| crate::sites::fetch(a)) {
                    tell(TOLD, 4, 0);
                }
            }
            // Its answer goes to the dock that started it
            "lyrics" => {
                if let [_, _, title, artist, length] = &args[..] {
                    lyrics::fetch(title, artist, length.parse().unwrap_or(0.0));
                }
            }
            "weather" => {
                if args.get(2).zip(args.get(3)).is_none_or(|(lat, lon)| !crate::weather::fetch(lat, lon)) {
                    std::process::exit(2);
                }
            }
            "geocode" => {
                if args.get(2).is_none_or(|name| !crate::weather::geocode(name)) {
                    std::process::exit(2);
                }
            }
            "export" => crate::share::run(true, args.get(2)),
            "import" => crate::share::run(false, args.get(2)),
            "update" => {
                // The dock that is open may be another copy
                let mine = || {
                    let mut pid = 0;
                    unsafe { GetWindowThreadProcessId(there()?, Some(&mut pid)) };
                    let exe = std::env::current_exe().ok()?.to_string_lossy().to_lowercase();
                    Some(sound::program(pid)? == exe)
                };
                let (mine, exe) = (mine() == Some(true), std::env::current_exe());
                if !crate::updates::update() {
                    tell(TOLD, 5, 0);
                } else if let Ok(exe) = exe.as_ref().map_err(|_| ()).and_then(|e| if mine { Ok(e) } else { Err(()) }) {
                    let _ = std::process::Command::new(exe).arg("restart").spawn();
                }
            }
            "settings" => tell(TOLD, 0, 0),
            "keys" => tell(TOLD, 1, 0),
            "menu" => tell(TOLD, 3, 0),
            "app" => tell(TOLD, 2, args.get(2).and_then(|n| n.parse().ok()).unwrap_or(1)),
            // Something that didn't happen, for check.ps1
            "pretend" => tell(TOLD, 6, args.get(2).and_then(|n| n.parse().ok()).unwrap_or(0)),
            "stop" | "restart" => tell(WM_CLOSE, 0, 0),
            _ => {}
        }
        if what != "restart" && what != "start" {
            return Ok(());
        }
        // Until the one before has given everything back
        for _ in 0..80 {
            if what == "start" || there().is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    unsafe {
        OleInitialize(None)?;
        // One that was just stopped takes a moment to give everything back
        let since = Instant::now();
        let mut asked = args.len() > 1; // only for someone who opens it
        let _one = loop {
            let one = CreateMutexW(None, true, w!("lowdock"))?;
            if GetLastError() != ERROR_ALREADY_EXISTS {
                break one;
            }
            let _ = CloseHandle(one);
            if !std::mem::replace(&mut asked, true)
                && let Ok(h) = FindWindowW(w!("lowdock"), None)
            {
                let _ = PostMessageW(Some(h), TOLD, WPARAM(4), LPARAM(1));
            }
            if since.elapsed() > Duration::from_secs(5) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        };

        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance.into(), lpszClassName: w!("lowdock"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_panel), lpszClassName: w!("lowdock-settings"), ..class });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_status), lpszClassName: w!("lowdock-status"), ..class });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(crate::float::on_message), lpszClassName: w!("lowdock-float"), ..class });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(crate::mirror::on_message), lpszClassName: w!("lowdock-mirror"), ..class });
        let corner = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let status = CreateWindowExW(corner, w!("lowdock-status"), w!("lowdock clock"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None)?;
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("lowdock"), w!("lowdock"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None)?;
        let can_hide = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok() && {
            // Before 2020, Windows took it for being black in pictures instead
            let mut now = 0;
            GetWindowDisplayAffinity(hwnd, &mut now).is_ok() && now == WDA_EXCLUDEFROMCAPTURE.0
        };
        let _ = RegisterHotKey(Some(hwnd), HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'D' as u32);
        let _ = RegisterShellHookWindow(hwnd);
        let target: IDropTarget = crate::drop::Target.into();
        let _ = RegisterDragDrop(hwnd, &target);
        let _ = windows::Win32::System::DataExchange::AddClipboardFormatListener(hwnd);

        // The Start menu can take seconds to read
        let (send, finding) = channel();
        std::thread::spawn(move || {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            let all = desktop::installed();
            let _ = send.send(all.clone());
            crate::apps::keep_icons(&all, start::icon_size());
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
                std::thread::sleep(Duration::from_secs(if aside::resting() { 10 } else { 2 }));
            }
        });

        // What it held before that, so that an edit in the first moments counts too
        let file = std::fs::read_to_string(desktop::config_dir().join(config::FILE)).unwrap_or_default();
        let config = Config::load();
        let pins = config.pinned.iter().map(|p| App { name: p.name.clone(), ..desktop::app_from(&p.path) }).collect();
        let used = std::fs::read_to_string(desktop::config_dir().join("used.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let now = Instant::now();
        // Another copy may start, or this one from where it was before. That stays so unless they want it otherwise
        let login = desktop::starts_at_login();
        let at_login = login == desktop::AtLogin::This;
        let ask = match login {
            desktop::AtLogin::Nothing => !config.asked_login,
            desktop::AtLogin::This => false,
            desktop::AtLogin::Another => config.not_at_login != own_path(),
        };
        let mut dock = Dock {
            hwnd,
            sites_asked: Default::default(),
            ask_login: ask.then_some(now + Duration::from_secs(2)),
            config,
            wave: None,
            bars: Default::default(),
            bars_at: None,
            dance: Default::default(),
            effects: Default::default(),
            sky: Default::default(),
            spent: Duration::ZERO,
            covered: false,
            screens: Vec::new(),
            filled: false,
            asleep: false,
            pictures: Default::default(),
            music: None,
            told: told::Told::new(),
            sung: Default::default(),
            pet: Default::default(),
            pet_look: None,
            danced: false,
            usage: (None, "\u{2026}".into()),
            float: Default::default(),
            sprung: None,
            coming: Default::default(),
            turn: Default::default(),
            spots: Vec::new(),
            popping: None,
            row: Default::default(),
            label: Default::default(),
            going: None,
            fade: Default::default(),
            knobs: Default::default(),
            slide_speed: 0.0,
            staged: false,
            step: 0.0,
            scale: 1.0,
            screen: RECT::default(),
            work: RECT::default(),
            at: POINT::default(),
            sheet: None,
            shown_at: None,
            kept: Default::default(),
            own: Default::default(),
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
            at_login,
            start_apps: args.iter().any(|a| a == "--login"),
            media: Media::start(),
            lyrics: Default::default(),
            sounds: Sounds::start(),
            views: Default::default(),
            taskbar: Taskbar::new(),
            tray: None,
            status: Status::new(status),
            hook: None,
            hovered: now,
            open: false,
            slide: 0.0,
            file,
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
            files_asked: false,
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
            shelf_press: None,
            volume_drag: None,
            player_press: None,
            seeking: None,
            card_at: (0.0, 0.0),
            float_from: None,
            handled: false,
            drag: None,
            drag_onto: None,
            drag_near: None,
            resize: None,
            wanting: Vec::new(),
            wanted_at: now - Duration::from_secs(5),
            began: now,
            panel: None,
            panel_pointer: (-1.0, -1.0),
            place_focus: false,
            panel_hits: Vec::new(),
            sliding: None,
            slid: None,
            page: 0,
            scrolled: 0.0,
            hue: 0.6,
            light: 0.1,
            last_frame: now,
            looked: now,
            pictured: now,
            marks: Vec::new(),
            moved: now,
            behind: None,
            behind_all: false,
            behind_new: false,
            behind_moved: Instant::now(),
            can_hide,
            placed: Vec::new(),
            stale: false,
            dirty: true,
            room: Room::default(),
            mirrors: Vec::new(),
            all: vec![hwnd, status],
            homes: Vec::new(),
            start_waits: false,
            start_icons: Default::default(),
            start_face: None,
            resting_on: None,
            updates: Updates::default(),
            tools: Default::default(),
            tool_looked: now - Duration::from_secs(3),
            escape: false,
            seen: (Default::default(), Instant::now()),
            restless: 0,
            missed: false,
            misses: 0,
            glass_took: Duration::ZERO,
            settling: None,
            coloured: [0.0; 20],
            counted: -1,
            badges: HashMap::new(),
            badges_seen: 0,
            one_screen: true,
        };
        dock.tools.shelf = crate::shelf::Shelf::load(&desktop::config_dir().join("shelf.json"));
        dock.taskbar.keep(dock.config.replace_taskbar, dock.wants_room());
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
