//! The Start menu: a first page of pinned apps, what is used most, recent files and what is playing, every app by
//! letter or kind, folders of pins, a search that shows its best answer large, and the ways to end the day. It is a
//! popup of the dock's, so it looks like the rest and isn't there at all while it's closed.

use super::*;
use crate::{
    apps::{self, Group},
    canvas::Canvas,
    config::Theme,
    view::{Do, Hits, Side},
};
use std::{
    collections::HashSet,
    ops::Range,
    sync::{
        atomic::AtomicU32,
        mpsc::{Receiver, TryRecvError},
    },
    time::SystemTime,
};
use windows::Win32::{
    System::{Com::{CoInitializeEx, COINIT_APARTMENTTHREADED}, Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL}},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Home,
    All,
    Of(Group),
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::All => "All apps",
            Page::Of(g) => g.name(),
        }
    }

    fn glyph(self) -> char {
        match self {
            Page::Home => '\u{e80f}',
            Page::All => '\u{e8fd}',
            Page::Of(g) => g.glyph(),
        }
    }
}

/// How long the pointer rests before the full name shows
pub const TIP: Duration = Duration::from_millis(350);

/// Pictures of all apps, only while it is open
pub type Pictures = HashMap<String, Rc<Picture>>;

/// Folders beside the apps, as Windows and Plasma have them
const PLACES: [(&str, char, &str); 3] = [("Documents", '\u{e8a5}', "shell:Personal"), ("Downloads", '\u{e896}', "shell:Downloads"), ("Pictures", '\u{e91b}', "shell:My Pictures")];

const OPEN: char = '\u{e8a7}';
const ACROSS: usize = 5;
const FOLDER_ACROSS: usize = 4;
const WIDE: f32 = 714.0;
const SIDE: f32 = 168.0;
const VIEW_X: f32 = 206.0;
const TOP: f32 = 72.0;
const FOOT: f32 = 56.0;
const TILE: f32 = 90.0;
const GRID_ICON: f32 = 44.0;
const MAX_PICTURE: f32 = 60.0;

/// How large to keep app pictures, for the sharpest screen there is
pub fn icon_size() -> usize {
    (MAX_PICTURE * desktop::screens().iter().fold(1.0, |most: f32, s| most.max(s.2))).ceil() as usize
}

type Recent = (String, SystemTime);

#[derive(Clone, Debug, PartialEq)]
enum Line {
    /// With something at the other end
    Label(String, String),
    /// Grid of pinned apps or group apps
    Apps(Range<usize>),
    /// The most used ones, 66 tall
    Often(Range<usize>),
    /// Recent files, two beside each other
    Pair(Range<usize>),
    /// On a line of its own
    One(usize),
    /// What is playing
    Media(usize),
    /// Nothing pinned yet
    Hint,
}

impl Line {
    fn tall(&self) -> f32 {
        match self {
            Line::Label(..) => 34.0,
            Line::Apps(_) => TILE,
            Line::Often(_) => 66.0,
            Line::Pair(_) => 46.0,
            Line::One(_) => 38.0,
            Line::Media(_) => 66.0,
            Line::Hint => 50.0,
        }
    }

    fn holds(&self) -> Range<usize> {
        match self {
            Line::Label(..) | Line::Hint => 0..0,
            Line::Apps(r) | Line::Often(r) | Line::Pair(r) => r.clone(),
            Line::One(i) | Line::Media(i) => *i..*i + 1,
        }
    }
}

#[derive(Clone, Debug)]
enum Click {
    Background,
    SearchFocus,
    Open(usize, bool),
    OpenSettings,
    Foot(&'static str),
    Page(Page),
    Place(usize),
    Letter(usize),
    PinToggle(String),
    AllOut(String),
    EditFolder(String),
    CloseFolder,
    Row(usize),
    StartEdit,
    Dismiss,
    Clear,
    Admin(String),
    Reveal(String),
    Dock(App),
    OffDock(String),
    Uninstall,
    More(usize),
}

#[derive(Clone, Debug)]
struct Action {
    text: String,
    sign: char,
    click: Click,
}

#[derive(Clone, Debug)]
struct Rows {
    entries: Vec<(String, Click, char)>,
    at: (f32, f32),
    chosen: i32,
}

#[derive(Clone, Debug)]
struct TilePress {
    id: String,
    within: String,
    from: (f32, f32),
}

#[derive(Clone, Debug)]
struct Drag {
    id: String,
    within: String,
    ids: Vec<String>,
    order: Vec<String>,
    onto: String,
    out: bool,
}

#[derive(Clone, Debug)]
struct GridInfo {
    within: String,
    origin: (f32, f32),
    cell: (f32, f32),
    across: usize,
    ids: Vec<String>,
    rect: Rect,
}

pub struct StartMenu {
    pub query: String,
    pub found: Vec<Item>,
    page: Page,
    pages: Vec<Page>,
    lines: Vec<Line>,
    chosen: usize,
    picked: bool,
    first: usize,
    act: usize,
    foot_at: i32,
    ways: bool,
    folder: String,
    editing: Option<(String, String)>,
    rows: Option<Rows>,
    actions: Vec<Action>,
    clicks: Vec<Click>,
    split: Vec<(String, String)>,
    split_room: f32,
    letters: Vec<(String, usize)>,
    home_pins: Vec<Item>,
    home_ids: Vec<String>,
    home_pinned_count: usize,
    home_tall: f32,
    recent: Vec<Recent>,
    recent_rx: Option<Receiver<Vec<Recent>>>,
    icons: HashMap<String, Rc<Picture>>,
    icon_file: Option<apps::IconReader>,
    seen_icons: HashSet<String>,
    tried: HashSet<String>,
    grid: Vec<GridInfo>,
    tile_press: Option<TilePress>,
    drag: Option<Drag>,
    view_tall: f32,
    best_split: (String, String),
    best_room: f32,
    best_name: String,
    by_key: bool,
}

impl StartMenu {
    fn new() -> Self {
        Self {
            query: String::new(),
            found: Vec::new(),
            page: Page::Home,
            pages: Vec::new(),
            lines: Vec::new(),
            chosen: 0,
            picked: false,
            first: 0,
            act: 0,
            foot_at: -1,
            ways: false,
            folder: String::new(),
            editing: None,
            rows: None,
            actions: Vec::new(),
            clicks: Vec::new(),
            split: Vec::new(),
            split_room: 0.0,
            letters: Vec::new(),
            home_pins: Vec::new(),
            home_ids: Vec::new(),
            home_pinned_count: 0,
            home_tall: 0.0,
            recent: Vec::new(),
            recent_rx: None,
            icons: HashMap::new(),
            icon_file: None,
            seen_icons: HashSet::new(),
            tried: HashSet::new(),
            grid: Vec::new(),
            tile_press: None,
            drag: None,
            view_tall: 300.0,
            best_split: (String::new(), String::new()),
            best_room: 0.0,
            best_name: String::new(),
            by_key: false,
        }
    }
}

/// The letters that names start with, and where each begins
fn letters<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for (i, name) in names.enumerate() {
        let letter = letter_of(name);
        if out.last().is_none_or(|l| l.0 != letter) {
            out.push((letter, i));
        }
    }
    out
}

/// Every app under its letter, and which line each letter is at
fn by_letter(letters: Vec<(String, usize)>, apps: usize) -> (Vec<Line>, Vec<(String, usize)>) {
    let mut lines = Vec::new();
    let mut at = Vec::new();
    for (n, (letter, from)) in letters.iter().enumerate() {
        at.push((letter.clone(), lines.len()));
        lines.push(Line::Label(letter.clone(), String::new()));
        lines.extend((*from..letters.get(n + 1).map_or(apps, |l| l.1)).map(Line::One));
    }
    (lines, at)
}

fn letter_of(name: &str) -> String {
    name.chars().next().filter(|c| c.is_alphabetic()).map_or("#".into(), |c| c.to_uppercase().to_string())
}

/// How long ago something was added
#[allow(dead_code)]
fn since(d: Duration) -> String {
    match d.as_secs() / 86400 {
        0 => "New today".into(),
        1 => "New yesterday".into(),
        n @ 2..14 => format!("New, {n} days ago"),
        _ => "Added recently".into(),
    }
}

/// The one above or below
fn beside(lines: &[Line], chosen: usize, by: isize) -> usize {
    let rows: Vec<Range<usize>> = lines.iter().map(Line::holds).filter(|r| !r.is_empty()).collect();
    let Some(at) = rows.iter().position(|r| r.contains(&chosen)) else { return chosen };
    let Some(to) = at.checked_add_signed(by).and_then(|i| rows.get(i)) else { return chosen };
    (to.start + chosen - rows[at].start).min(to.end - 1)
}

/// The last line that can be at the top, with no room left over under the end
fn lowest(lines: &[Line], tall: f32) -> usize {
    let mut sum = 0.0;
    lines
        .iter()
        .rposition(|l| {
            sum += l.tall();
            sum > tall
        })
        .map_or(0, |i| i + 1)
}

/// Which line has to be at the top for the chosen one to be in sight
fn in_sight(lines: &[Line], first: usize, chosen: usize, tall: f32) -> usize {
    let Some(at) = lines.iter().position(|l| l.holds().contains(&chosen)) else { return first };
    // With the heading over it
    let top = if at > 0 && matches!(lines[at - 1], Line::Label(..)) { at - 1 } else { at };
    let mut first = first.min(top);
    while first < at && lines[first..=at].iter().map(Line::tall).sum::<f32>() > tall {
        first += 1;
    }
    first
}

fn free_name(existing: &[String], name: &str) -> String {
    let mut free = name.to_string();
    for i in 2.. {
        if !existing.iter().any(|id| id.eq_ignore_ascii_case(&format!("/{free}"))) {
            break;
        }
        free = format!("{name} {i}");
    }
    free
}

fn is_picture(path: &str) -> bool {
    let ext = path.rsplit_once('.').map(|p| p.1.to_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "tif" | "tiff" | "heic")
}

fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn parent_name(path: &str) -> String {
    path.rsplit(['\\', '/']).filter(|s| !s.is_empty()).nth(1).unwrap_or("").to_string()
}

fn ago(when: SystemTime) -> String {
    let m = SystemTime::now().duration_since(when).unwrap_or_default().as_secs() / 60;
    if m < 1 {
        "just now".into()
    } else if m < 60 {
        format!("{m} min ago")
    } else if m < 1440 {
        let h = m / 60;
        format!("{h} hour{} ago", if h == 1 { "" } else { "s" })
    } else {
        let d = m / 1440;
        format!("{d} day{} ago", if d == 1 { "" } else { "s" })
    }
}

fn group_of(item: &Item) -> &'static str {
    match &item.kind {
        Kind::Answer(_) => "Answers",
        Kind::Web(_) => "Web",
        Kind::Do(_) | Kind::Timer(_) => "Do",
        Kind::File => "Files",
        Kind::Setting(_) => "Settings",
        _ => "Apps",
    }
}

fn mix(a: Colour, b: Colour, k: f32) -> Colour {
    Colour(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k, 1.0)
}

fn readable(c: Colour, on: Colour, least: f32, text: Colour) -> Colour {
    for i in 0..=10 {
        let now = mix(c, text, i as f32 / 10.0);
        if config::contrast(now, on) >= least {
            return now;
        }
    }
    text
}

fn strong(t: &Theme) -> Colour {
    readable(t.accent, t.raised, 3.2, t.text)
}

fn quiet(t: &Theme) -> Colour {
    readable(t.muted, t.raised, 4.5, t.text)
}

fn foot_keys(ways: bool) -> &'static [&'static str] {
    if ways { &["lock", "sleep", "logout", "restart", "off", "back"] } else { &["settings", "ways"] }
}

fn foot_name(key: &str) -> (&'static str, bool) {
    match key {
        "lock" => ("Lock", true),
        "sleep" => ("Sleep", true),
        "logout" => ("Sign out", true),
        "restart" => ("Restart", true),
        "off" => ("Shut down", true),
        "settings" => ("Dock settings", false),
        "ways" => ("Power", false),
        "back" => ("Back", false),
        _ => ("", false),
    }
}

fn foot_action(key: &str) -> Option<usize> {
    match key {
        "lock" => Some(0),
        "sleep" => Some(1),
        "logout" => Some(2),
        "restart" => Some(3),
        "off" => Some(4),
        _ => None,
    }
}

fn folder_item(id: &str) -> Item {
    let name = id.trim_start_matches('/').to_string();
    Item { kind: Kind::App, app: App { name, path: id.into(), program: id.into() }, windows: Vec::new(), pinned: true }
}

impl Dock {
    /// Opens it, or closes it. From the keyboard, it comes to the screen the pointer is on.
    pub fn toggle_start(&mut self, from_keys: bool) {
        if matches!(self.popup, Popup::Start(_)) {
            return self.leave();
        }
        if from_keys && !self.mirrors.is_empty() {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            if let Some(s) = desktop::screens().into_iter().find(|(s, _, _)| p.x >= s.left && p.x < s.right && p.y >= s.top && p.y < s.bottom) {
                self.come_to(s.0);
            }
        }
        self.start_keys();
        if let Some(i) = self.items.iter().position(|i| i.kind == Kind::Start) {
            self.select(i);
        }
        self.sure = None;
        self.start_icons = Pictures::new();
        self.start_face = desktop::face().map(|p| p.fitted((30.0 * self.scale) as usize * 2));
        let mut m = StartMenu::new();
        m.icon_file = apps::IconReader::open();
        if self.config.start_recent && desktop::shows_recent() {
            let (send, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                let _ = send.send(desktop::recent_files(6));
            });
            m.recent_rx = Some(rx);
        }
        self.fill(&mut m);
        self.popup = Popup::Start(Box::new(m));
        self.dirty = true;
    }

    fn entry_for(&self, id: &str) -> Option<App> {
        if let Some(a) = self.pins.iter().find(|a| a.path.eq_ignore_ascii_case(id)) {
            return Some(a.clone());
        }
        if let Some(a) = self.installed.iter().find(|a| a.path.eq_ignore_ascii_case(id)) {
            return Some(a.clone());
        }
        if let Some(i) = self.items.iter().find(|i| i.kind == Kind::App && i.app.path.eq_ignore_ascii_case(id)) {
            return Some(i.app.clone());
        }
        if id.starts_with("http://") || id.starts_with("https://") || std::path::Path::new(id).is_file() {
            return Some(desktop::app_from(id));
        }
        None
    }

    fn item_for(&self, id: &str) -> Option<Item> {
        let app = self.entry_for(id)?;
        let windows: Vec<Window> = self.windows.iter().filter(|w| desktop::same(&w.program, &app.program)).cloned().collect();
        let pinned = self.pins.iter().any(|p| p.path.eq_ignore_ascii_case(&app.path));
        Some(Item { kind: Kind::App, app, windows, pinned })
    }

    fn in_folder_ids(&self, folder_id: &str) -> Vec<String> {
        let Some(name) = folder_id.strip_prefix('/') else { return Vec::new() };
        self.config
            .start_folders
            .get(name)
            .map(|all| all.iter().filter(|id| !id.starts_with('/') && self.entry_for(id.as_str()).is_some()).cloned().collect())
            .unwrap_or_default()
    }

    fn effective_pinned(&self) -> Vec<String> {
        let source: Vec<String> = if !self.config.start_pinned.is_empty() {
            self.config.start_pinned.clone()
        } else {
            self.pins.iter().map(|a| a.path.clone()).collect()
        };
        source
            .into_iter()
            .filter(|id| if id.starts_with('/') { !self.in_folder_ids(id).is_empty() } else { self.entry_for(id).is_some() })
            .collect()
    }

    fn recommended(&self, pinned: &[String], most: usize) -> Vec<Item> {
        let mut used: Vec<(&String, &u32)> = self.used.iter().filter(|(p, _)| self.entry_for(p).is_some()).collect();
        used.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        let mut ids: Vec<String> = Vec::new();
        let add = |ids: &mut Vec<String>, id: String| {
            if !pinned.iter().any(|p| p.eq_ignore_ascii_case(&id)) && !ids.iter().any(|p| p.eq_ignore_ascii_case(&id)) {
                ids.push(id);
            }
        };
        for (path, _) in used {
            add(&mut ids, path.clone());
        }
        for w in &self.windows {
            let app = self.pins.iter().find(|a| desktop::same(&a.program, &w.program)).or_else(|| self.installed.iter().find(|a| desktop::same(&a.program, &w.program)));
            let id = app.map(|a| a.path.clone()).unwrap_or_else(|| w.path.clone());
            if self.entry_for(&id).is_some() {
                add(&mut ids, id);
            }
        }
        // And recently added apps, as before, when there is room
        if ids.len() < ACROSS {
            let mut fresh: Vec<(SystemTime, &App)> = self
                .installed
                .iter()
                .filter(|a| !search::beside_an_app(&a.name))
                .filter_map(|a| Some((std::fs::metadata(&a.path).ok()?.created().ok()?, a)))
                .collect();
            fresh.sort_by_key(|a| std::cmp::Reverse(a.0));
            for (_, a) in fresh {
                if ids.len() >= ACROSS {
                    break;
                }
                add(&mut ids, a.path.clone());
            }
        }
        ids.truncate(most);
        ids.iter().filter_map(|id| self.item_for(id)).collect()
    }

    fn fill(&mut self, m: &mut StartMenu) {
        (m.chosen, m.first, m.picked) = (0, 0, false);
        m.act = 0;
        m.actions.clear();
        m.letters.clear();
        m.split.clear();
        m.split_room = 0.0;
        m.best_room = 0.0;
        m.home_pins.clear();
        m.home_ids.clear();
        m.home_pinned_count = 0;
        m.grid.clear();
        m.tile_press = None;
        m.drag = None;

        if !m.query.trim().is_empty() {
            m.folder.clear();
            m.editing = None;
            m.rows = None;
            let own = std::mem::replace(&mut self.query, m.query.clone());
            let found = self.found();
            self.query = own;
            m.found = found;
            let mut lines = Vec::new();
            let mut last = "";
            for i in 1..m.found.len() {
                let g = group_of(&m.found[i]);
                if g != last {
                    lines.push(Line::Label(g.into(), String::new()));
                    last = g;
                }
                lines.push(Line::One(i));
            }
            m.lines = lines;
            self.build_actions(m);
            return;
        }

        let groups: Vec<Group> = Group::ALL.into_iter().filter(|g| self.installed.iter().any(|a| apps::group(a) == *g)).collect();
        m.pages = [Page::Home, Page::All].into_iter().chain(groups.into_iter().map(Page::Of)).collect();
        if !m.pages.contains(&m.page) {
            m.page = Page::Home;
        }
        let mut all: Vec<&App> = self.installed.iter().collect();
        all.sort_by_key(|a| (a.name.chars().next().is_some_and(char::is_alphabetic), a.name.to_lowercase()));
        // Pinned, most used, recent files and what is playing on the first page
        let ids = self.effective_pinned();
        let mut home_pins = Vec::new();
        let mut home_ids = Vec::new();
        for id in &ids {
            let item = if id.starts_with('/') {
                if self.in_folder_ids(id).is_empty() {
                    continue;
                }
                folder_item(id)
            } else {
                match self.item_for(id) {
                    Some(i) => i,
                    None => continue,
                }
            };
            home_pins.push(item);
            home_ids.push(id.clone());
        }
        m.home_pinned_count = home_pins.len();
        // A second row of them where there would be nothing under the first, as the pages at the side are taller
        let side = (m.pages.len() + PLACES.len()) as f32 * 35.0 + 29.0;
        let recents = self.config.start_recent && desktop::shows_recent();
        let playing = self.config.media && self.playing().is_some_and(|p| !p.title.is_empty());
        let pins = if home_pins.is_empty() { Line::Hint.tall() } else { home_pins.len().div_ceil(ACROSS) as f32 * TILE };
        let tall = 68.0 + pins + 132.0 + if playing { 66.0 } else { 0.0 };
        let recommended = self.recommended(&home_ids, if !recents && tall <= side { ACROSS * 2 } else { ACROSS });
        let recent: Vec<Item> = if recents {
            m.recent
                .iter()
                .map(|(path, _)| {
                    Item {
                        kind: Kind::File,
                        app: App { name: file_name(path), path: path.clone(), program: path.to_lowercase() },
                        windows: Vec::new(),
                        pinned: false,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

        let mut found: Vec<Item> = Vec::new();
        let mut lines: Vec<Line> = Vec::new();
        if home_pins.is_empty() {
            lines.push(Line::Label("Pinned".into(), String::new()));
            lines.push(Line::Hint);
        } else {
            lines.push(Line::Label("Pinned".into(), String::new()));
            lines.extend((0..home_pins.len()).step_by(ACROSS).map(|i| Line::Apps(i..(i + ACROSS).min(home_pins.len()))));
            found.extend(home_pins.iter().cloned());
        }
        if !recommended.is_empty() {
            let start = found.len();
            let n = recommended.len();
            found.extend(recommended);
            lines.push(Line::Label("Most used".into(), String::new()));
            lines.extend((0..n).step_by(ACROSS).map(|i| Line::Often(start + i..start + (i + ACROSS).min(n))));
        }
        if !recent.is_empty() {
            let start = found.len();
            let n = recent.len();
            found.extend(recent);
            lines.push(Line::Label("Recent files".into(), String::new()));
            lines.extend((0..n).step_by(2).map(|i| Line::Pair(start + i..start + (i + 2).min(n))));
        }
        if playing {
            let i = found.len();
            found.push(Item { kind: Kind::Media, app: App { name: "What's playing".into(), ..Default::default() }, windows: Vec::new(), pinned: false });
            lines.push(Line::Media(i));
        }
        m.home_pins = home_pins;
        m.home_ids = home_ids;
        m.home_tall = lines.iter().map(Line::tall).sum();

        if !m.folder.is_empty() && m.page == Page::Home {
            let ids = self.in_folder_ids(&m.folder.clone());
            if !ids.is_empty() {
                let items: Vec<Item> = ids.iter().filter_map(|id| self.item_for(id)).collect();
                let n = items.len();
                m.found = items;
                m.lines = (0..n).step_by(FOLDER_ACROSS).map(|i| Line::Apps(i..(i + FOLDER_ACROSS).min(n))).collect();
                return;
            }
            m.folder.clear();
        }

        match m.page {
            Page::Home => {
                m.found = found;
                m.lines = lines;
            }
            Page::All => {
                m.found = all.iter().filter_map(|a| self.item_for(&a.path)).collect();
                (m.lines, m.letters) = by_letter(letters(m.found.iter().map(|i| i.app.name.as_str())), m.found.len());
            }
            Page::Of(g) => {
                m.found = all.iter().filter(|a| apps::group(a) == g).filter_map(|a| self.item_for(&a.path)).collect();
                let n = m.found.len();
                let mut l = vec![Line::Label(g.name().into(), format!("{n} app{}", if n == 1 { "" } else { "s" }))];
                l.extend((0..n).step_by(ACROSS).map(|i| Line::Apps(i..(i + ACROSS).min(n))));
                m.lines = l;
            }
        }
    }

    fn build_actions(&mut self, m: &mut StartMenu) {
        let Some(best) = m.found.first().cloned() else { return };
        let go = '\u{e76c}';
        let mut acts = Vec::new();
        {
            let mut push = |text: &str, sign: char, click: Click| acts.push(Action { text: text.into(), sign, click });
            match &best.kind {
            Kind::App if !best.app.path.starts_with('/') => {
                let open_now = !best.windows.is_empty();
                push(if open_now { "Go to it" } else { "Open" }, go, Click::Open(0, false));
                if open_now {
                    push("New window", '\u{e710}', Click::Open(0, true));
                }
                let pinned = self.effective_pinned().iter().any(|id| id.eq_ignore_ascii_case(&best.app.path));
                push(if pinned { "Unpin from Start" } else { "Pin to Start" }, if pinned { '\u{e77a}' } else { '\u{e718}' }, Click::PinToggle(best.app.path.clone()));
            }
            Kind::File => {
                push("Open", go, Click::Open(0, false));
                push("Show in its folder", '\u{e838}', Click::Open(0, true));
            }
            Kind::Answer(_) => push("Copy", '\u{e8c8}', Click::Open(0, false)),
            Kind::Web(_) => push("Search", '\u{e721}', Click::Open(0, false)),
            Kind::Setting(_) => push("Open", go, Click::Open(0, false)),
            Kind::Timer(_) => push("Start timer", '\u{e823}', Click::Open(0, false)),
                Kind::Do(_) => push("Do it", '\u{e7e8}', Click::Open(0, false)),
                _ => push("Open", go, Click::Open(0, false)),
            }
        }
        m.actions = acts;
        m.act = m.act.min(m.actions.len().saturating_sub(1));
    }

    /// The one the pointer moves to is the one Enter opens
    pub fn point_at_start(&mut self) {
        if let Some(i) = self.start_at_pointer()
            && let Popup::Start(m) = &mut self.popup
        {
            if m.chosen != i {
                m.chosen = i;
                m.picked = true;
                m.by_key = false;
                self.coming.look = None;
            }
        }
    }

    pub fn jump_in_start(&mut self, to: usize) {
        self.with_start(|_, m| {
            m.first = to.min(lowest(&m.lines, m.view_tall.max(120.0)));
        });
    }

    /// Another of the pages at the side
    pub fn show_page(&mut self, page: Page) {
        self.with_start(|d, m| {
            m.query.clear();
            m.page = page;
            m.folder.clear();
            m.editing = None;
            m.rows = None;
            m.ways = false;
            m.foot_at = -1;
            d.sure = None;
            d.fill(m);
        });
    }

    pub fn open_place(&mut self, i: usize) {
        self.hide();
        desktop::open(PLACES[i].2);
    }

    /// Changes the open menu, if it is open
    fn with_start(&mut self, f: impl FnOnce(&mut Self, &mut StartMenu)) {
        self.coming.look = None;
        if let Popup::Start(mut m) = std::mem::replace(&mut self.popup, Popup::None) {
            f(self, &mut m);
            self.popup = Popup::Start(m);
            self.dirty = true;
        }
    }

    /// The apps are known a moment after the dock starts, and files a moment after the menu opens
    pub fn refill_start(&mut self) {
        self.with_start(|d, m| {
            let was = (m.chosen, m.first, m.picked, m.act, m.foot_at);
            d.fill(m);
            m.chosen = was.0.min(m.found.len().saturating_sub(1));
            m.first = was.1.min(lowest(&m.lines, m.view_tall.max(120.0)));
            m.picked = was.2 || m.picked;
            m.act = was.3.min(m.actions.len().saturating_sub(1));
            m.foot_at = was.4;
        });
    }

    /// The recent files have come from the helper thread
    pub fn check_start_recent(&mut self) {
        let got = match &mut self.popup {
            Popup::Start(m) => match m.recent_rx.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(list)) => Some(Some(list)),
                Some(Err(TryRecvError::Disconnected)) => Some(None),
                _ => None,
            },
            _ => return,
        };
        let Some(maybe) = got else { return };
        self.with_start(|d, m| {
            m.recent_rx = None;
            if let Some(list) = maybe {
                m.recent = list;
                let was = (m.chosen, m.first, m.picked, m.act, m.foot_at);
                d.fill(m);
                m.chosen = was.0.min(m.found.len().saturating_sub(1));
                m.first = was.1.min(lowest(&m.lines, m.view_tall.max(120.0)));
                m.picked = was.2 || m.picked;
                m.act = was.3.min(m.actions.len().saturating_sub(1));
                m.foot_at = was.4;
            }
        });
    }

    pub fn start_typed(&mut self, c: char) {
        self.coming.look = None;
        let editing = matches!(&self.popup, Popup::Start(m) if m.editing.is_some());
        if editing {
            if let Popup::Start(m) = &mut self.popup
                && let Some((_, text)) = m.editing.as_mut()
            {
                match c {
                    '\u{8}' => {
                        text.pop();
                    }
                    '\u{7f}' => text.clear(),
                    c if !c.is_control() && text.chars().count() < 40 => text.push(c),
                    _ => return,
                }
            }
            self.dirty = true;
            return;
        }
        self.with_start(|d, m| {
            match c {
                '\u{8}' => {
                    m.query.pop();
                }
                '\u{7f}' => m.query.clear(),
                // Ctrl+V
                '\u{16}' => {
                    let Some(text) = desktop::pasted(d.hwnd) else { return };
                    let room = 200usize.saturating_sub(m.query.chars().count());
                    m.query.extend(text.chars().filter(|c| !c.is_control()).take(room));
                }
                c if !c.is_control() && m.query.chars().count() < 200 => m.query.push(c),
                _ => return,
            }
            d.sure = None;
            d.want_files();
            m.rows = None;
            m.foot_at = -1;
            if !m.query.trim().is_empty() {
                m.folder.clear();
                m.editing = None;
                m.ways = false;
            }
            d.fill(m);
        });
    }

    pub fn start_key(&mut self, k: VIRTUAL_KEY, shift: bool) {
        self.coming.look = None;
        let Popup::Start(m) = &mut self.popup else { return };

        // Typing a folder's name
        if m.editing.is_some() {
            match k {
                VK_ESCAPE => {
                    m.editing = None;
                    self.sure = None;
                    self.dirty = true;
                }
                VK_RETURN | VK_DOWN | VK_TAB => {
                    if let Some((id, text)) = m.editing.take() {
                        return self.commit_folder_name(&id, &text);
                    }
                }
                _ => {}
            }
            return;
        }

        // A menu for one app or file
        if m.rows.is_some() {
            let last = m.rows.as_ref().map_or(0, |r| r.entries.len() as i32 - 1);
            match k {
                VK_ESCAPE | VK_LEFT | VK_RIGHT => {
                    m.rows = None;
                    self.dirty = true;
                }
                VK_UP => {
                    if let Some(r) = m.rows.as_mut() {
                        r.chosen = if r.chosen <= 0 { last } else { r.chosen - 1 };
                    }
                    self.dirty = true;
                }
                VK_TAB if shift => {
                    if let Some(r) = m.rows.as_mut() {
                        r.chosen = if r.chosen <= 0 { last } else { r.chosen - 1 };
                    }
                    self.dirty = true;
                }
                VK_DOWN => {
                    if let Some(r) = m.rows.as_mut() {
                        r.chosen = if r.chosen < last { r.chosen + 1 } else { 0 };
                    }
                    self.dirty = true;
                }
                VK_TAB => {
                    if let Some(r) = m.rows.as_mut() {
                        r.chosen = if r.chosen < last { r.chosen + 1 } else { 0 };
                    }
                    self.dirty = true;
                }
                VK_RETURN => {
                    let click = m.rows.as_ref().and_then(|r| {
                        let at = if r.chosen < 0 { 0 } else { r.chosen as usize };
                        r.entries.get(at).map(|e| e.1.clone())
                    });
                    m.rows = None;
                    if let Some(click) = click {
                        return self.start_click(click);
                    }
                    self.dirty = true;
                }
                _ => return,
            }
            return;
        }

        let searching = !m.query.trim().is_empty();
        let keys = foot_keys(m.ways);
        if m.foot_at >= 0 {
            let last = keys.len() as i32 - 1;
            if m.foot_at > last {
                m.foot_at = last;
            }
            match k {
                VK_LEFT => {
                    m.foot_at = (m.foot_at - 1).max(0);
                    self.sure = None;
                    self.dirty = true;
                    return;
                }
                VK_RIGHT => {
                    m.foot_at = (m.foot_at + 1).min(last);
                    self.sure = None;
                    self.dirty = true;
                    return;
                }
                VK_UP => {
                    m.foot_at = -1;
                    self.dirty = true;
                    return;
                }
                VK_DOWN => return,
                VK_RETURN => {
                    let key: &str = keys[m.foot_at as usize];
                    return self.start_foot(key);
                }
                _ => {}
            }
        }

        m.by_key = true;
        let end = m.found.len().saturating_sub(1);
        let grid = !searching && (m.page != Page::All || !m.folder.is_empty());
        let limit = m.view_tall.max(120.0);
        match k {
            VK_ESCAPE => {
                if m.ways {
                    m.ways = false;
                    m.foot_at = m.foot_at.min(1);
                    self.sure = None;
                    self.dirty = true;
                } else if searching {
                    return self.clear_search_start();
                } else if !m.folder.is_empty() {
                    return self.close_folder_start();
                } else {
                    return self.leave();
                }
            }
            VK_DOWN => {
                if searching && m.chosen == 0 {
                    if m.found.len() > 1 {
                        m.chosen = 1;
                        m.first = in_sight(&m.lines, m.first, m.chosen, limit);
                    } else {
                        m.foot_at = keys.len() as i32 - 1;
                    }
                } else {
                    let to = beside(&m.lines, m.chosen, 1);
                    if to == m.chosen {
                        m.foot_at = keys.len() as i32 - 1;
                    } else {
                        m.chosen = to;
                        m.first = in_sight(&m.lines, m.first, m.chosen, limit);
                    }
                }
                self.sure = None;
                self.dirty = true;
            }
            VK_UP => {
                if searching && m.chosen == 1 {
                    m.chosen = 0;
                } else if searching && m.chosen == 0 {
                } else {
                    let to = beside(&m.lines, m.chosen, -1);
                    if to != m.chosen {
                        m.chosen = to;
                        m.first = in_sight(&m.lines, m.first, m.chosen, limit);
                    } else if searching && m.chosen == 1 {
                        m.chosen = 0;
                    }
                }
                self.sure = None;
                self.dirty = true;
            }
            VK_RETURN => {
                if searching && m.chosen == 0 {
                    let click = m.actions.get(m.act).map(|a| a.click.clone());
                    if let Some(click) = click {
                        return self.start_click(click);
                    }
                    let folder = m.found.first().filter(|it| it.kind == Kind::App && it.app.path.starts_with('/')).map(|it| it.app.path.clone());
                    if let Some(path) = folder {
                        return self.open_folder_start(path);
                    }
                }
                let i = m.chosen;
                return self.run_from_start(i, shift);
            }
            VK_TAB => {
                let by = if !shift { 1 } else { -1 };
                if searching {
                    m.chosen = 0;
                    if !m.actions.is_empty() {
                        let n = m.actions.len() as i32;
                        m.act = (m.act as i32 + by).rem_euclid(n) as usize;
                    }
                    m.foot_at = -1;
                    self.sure = None;
                    self.dirty = true;
                    return;
                }
                let at = m.pages.iter().position(|p| *p == m.page).unwrap_or(0) as i32;
                let n = m.pages.len() as i32;
                if n > 0 {
                    let next = m.pages[((at + by).rem_euclid(n)) as usize];
                    return self.show_page(next);
                }
            }
            VK_LEFT | VK_RIGHT => {
                let by = if k == VK_RIGHT { 1 } else { -1 };
                if searching {
                    return;
                }
                if grid {
                    m.chosen = (m.chosen as isize + by as isize).clamp(0, end as isize) as usize;
                    m.first = in_sight(&m.lines, m.first, m.chosen, limit);
                    self.sure = None;
                    self.dirty = true;
                } else if m.page == Page::All && !m.pages.is_empty() {
                    let at = m.pages.iter().position(|p| *p == m.page).unwrap_or(0) as i32;
                    let n = m.pages.len() as i32;
                    let next = m.pages[((at + by).rem_euclid(n)) as usize];
                    return self.show_page(next);
                }
            }
            VK_HOME => {
                m.chosen = 0;
                m.first = 0;
                self.sure = None;
                self.dirty = true;
            }
            VK_END => {
                m.chosen = end;
                m.first = in_sight(&m.lines, m.first, m.chosen, limit);
                self.sure = None;
                self.dirty = true;
            }
            VK_PRIOR | VK_NEXT => {
                let by = if k == VK_NEXT { 1 } else { -1 };
                for _ in 0..4 {
                    let to = beside(&m.lines, m.chosen, by);
                    if to == m.chosen {
                        break;
                    }
                    m.chosen = to;
                }
                m.first = in_sight(&m.lines, m.first, m.chosen, limit);
                self.sure = None;
                self.dirty = true;
            }
            VK_APPS => {
                let i = m.chosen;
                return self.start_context(i);
            }
            _ => {}
        }
    }

    pub fn start_scrolled(&mut self, by: isize) {
        if let Popup::Start(m) = &mut self.popup {
            let last = lowest(&m.lines, m.view_tall.max(120.0));
            m.first = m.first.saturating_add_signed(by).min(last);
            self.dirty = true;
        }
    }

    /// Does what the dock would with one of them, by having it on the dock for that long
    pub fn run_from_start(&mut self, i: usize, new: bool) {
        let Some(item) = (if let Popup::Start(m) = &self.popup { m.found.get(i).cloned() } else { None }) else { return };
        if item.kind == Kind::App && item.app.path.starts_with('/') {
            return self.open_folder_start(item.app.path.clone());
        }
        if item.kind == Kind::Media {
            self.media.ask(media::Ask::Toggle);
            return;
        }
        let mquery = match &self.popup {
            Popup::Start(m) => m.query.clone(),
            _ => return,
        };
        let query = std::mem::replace(&mut self.query, mquery);
        let items = std::mem::replace(&mut self.items, vec![item]);
        self.activate(0, new);
        if self.popup_open() {
            // It asks to be sure first
            (self.items, self.query) = (items, query);
        }
    }

    /// Its menu, in place of the Start menu
    pub fn menu_from_start(&mut self, i: usize) {
        let Popup::Start(m) = &self.popup else { return };
        let Some(item) = m.found.get(i).filter(|i| i.kind == Kind::App).cloned() else { return };
        let items = std::mem::replace(&mut self.items, vec![item]);
        let rows = self.menu_for(Some(0));
        self.items = items;
        self.close_popup();
        let chosen = rows.iter().position(Row::picks);
        self.popup = Popup::Menu { rows, along: self.laid(self.pointer).0, chosen };
        self.dirty = true;
    }

    pub fn power_from_start(&mut self, n: usize) {
        if search::ACTIONS[n].2 && self.sure != Some(n) {
            self.sure = Some(n);
            self.dirty = true;
            return;
        }
        self.hide();
        desktop::power(n);
    }

    fn start_foot(&mut self, key: &str) {
        if key == "settings" {
            self.hide();
            self.open_settings();
            return;
        }
        if key == "ways" || key == "back" {
            self.sure = None;
            self.with_start(|_, m| {
                m.ways = key == "ways";
                if m.foot_at >= 0 {
                    m.foot_at = if m.ways { 0 } else { 1 };
                }
                m.rows = None;
            });
            return;
        }
        if let Some(n) = foot_action(key) {
            self.power_from_start(n);
        }
    }

    fn clear_search_start(&mut self) {
        self.with_start(|d, m| {
            m.query.clear();
            (m.chosen, m.first, m.picked) = (0, 0, false);
            m.act = 0;
            m.foot_at = -1;
            m.rows = None;
            d.sure = None;
            d.fill(m);
        });
    }

    fn open_folder_start(&mut self, id: String) {
        self.with_start(|d, m| {
            m.folder = id;
            m.editing = None;
            m.rows = None;
            m.ways = false;
            m.foot_at = -1;
            (m.chosen, m.first, m.picked) = (0, 0, false);
            d.fill(m);
        });
    }

    fn close_folder_start(&mut self) {
        self.with_start(|d, m| {
            let at = m.folder.clone();
            m.folder.clear();
            m.editing = None;
            m.rows = None;
            m.foot_at = -1;
            (m.chosen, m.first, m.picked) = (0, 0, false);
            d.fill(m);
            if let Some(i) = m.found.iter().position(|it| it.app.path.eq_ignore_ascii_case(&at)) {
                m.chosen = i;
                m.picked = true;
                m.first = in_sight(&m.lines, m.first, m.chosen, m.view_tall.max(120.0));
            }
        });
    }

    fn keep_start(&mut self, list: Vec<String>, folders: HashMap<String, Vec<String>>, focus: Option<&str>) {
        self.with_start(|d, m| {
            d.config.start_pinned = list;
            d.config.start_folders = folders;
            d.changed();
            (m.chosen, m.first, m.picked) = (0, 0, false);
            m.editing = None;
            m.rows = None;
            d.fill(m);
            if let Some(id) = focus
                && let Some(i) = m.found.iter().position(|it| it.app.path.eq_ignore_ascii_case(id))
            {
                m.chosen = i;
                m.picked = true;
                m.first = in_sight(&m.lines, m.first, m.chosen, m.view_tall.max(120.0));
            }
        });
    }

    fn commit_folder_name(&mut self, old_id: &str, text: &str) {
        let name = text.trim();
        if name.is_empty() || format!("/{name}").eq_ignore_ascii_case(old_id) {
            self.with_start(|_, m| {
                m.editing = None;
                m.rows = None;
            });
            return;
        }
        let pinned = self.effective_pinned();
        if !pinned.iter().any(|i| i.eq_ignore_ascii_case(old_id)) {
            self.with_start(|_, m| {
                m.editing = None;
            });
            return;
        }
        let free = free_name(&pinned, name);
        let new_id = format!("/{free}");
        let mut folders = self.config.start_folders.clone();
        let was = self.in_folder_ids(old_id);
        folders.remove(old_id.trim_start_matches('/'));
        folders.insert(free, was);
        let list: Vec<String> = pinned.into_iter().map(|i| if i.eq_ignore_ascii_case(old_id) { new_id.clone() } else { i }).collect();
        let open_was = matches!(&self.popup, Popup::Start(m) if m.folder.eq_ignore_ascii_case(old_id));
        self.with_start(|d, m| {
            d.config.start_pinned = list;
            d.config.start_folders = folders;
            d.changed();
            m.editing = None;
            m.rows = None;
            if m.folder.eq_ignore_ascii_case(old_id) {
                m.folder = new_id.clone();
            }
            (m.chosen, m.first, m.picked) = (0, 0, false);
            d.fill(m);
            let target = if open_was { m.folder.clone() } else { new_id.clone() };
            if !open_was && let Some(i) = m.found.iter().position(|it| it.app.path.eq_ignore_ascii_case(&target)) {
                m.chosen = i;
                m.picked = true;
            }
        });
    }

    fn take_out_start(&mut self, id: &str, within: &str) {
        let pinned = self.effective_pinned();
        let mut folders = self.config.start_folders.clone();
        let mut left = self.in_folder_ids(within);
        left.retain(|i| !i.eq_ignore_ascii_case(id));
        if left.len() > 1 {
            folders.insert(within.trim_start_matches('/').to_string(), left.clone());
        } else {
            folders.remove(within.trim_start_matches('/'));
        }
        let list: Vec<String> = pinned
            .iter()
            .flat_map(|i| {
                if i.eq_ignore_ascii_case(within) {
                    if left.len() > 1 {
                        vec![i.clone(), id.to_string()]
                    } else {
                        let mut v = left.clone();
                        v.push(id.to_string());
                        v
                    }
                } else {
                    vec![i.clone()]
                }
            })
            .collect();
        self.with_start(|d, m| {
            m.folder.clear();
            m.editing = None;
            m.rows = None;
            (m.chosen, m.first, m.picked) = (0, 0, false);
            d.config.start_pinned = list;
            d.config.start_folders = folders;
            d.changed();
            d.fill(m);
            if let Some(i) = m.found.iter().position(|it| it.app.path.eq_ignore_ascii_case(id)) {
                m.chosen = i;
                m.picked = true;
            }
        });
    }

    fn join_start(&mut self, id: &str, onto: &str) {
        let pinned = self.effective_pinned();
        let mut folders = self.config.start_folders.clone();
        let to = if onto.starts_with('/') {
            let name = onto.trim_start_matches('/').to_string();
            let mut list = self.in_folder_ids(onto);
            if !list.iter().any(|i| i.eq_ignore_ascii_case(id)) {
                list.push(id.to_string());
            }
            folders.insert(name, list);
            onto.to_string()
        } else {
            let a = self.entry_for(onto);
            let b = self.entry_for(id);
            let group = a.as_ref().zip(b.as_ref()).map(|(a, _)| apps::group(a)).filter(|g| *g != Group::Other && b.as_ref().is_some_and(|b| apps::group(b) == *g));
            let base = group.map_or("Folder", |g| g.name());
            let name = free_name(&pinned, base);
            folders.insert(name.clone(), vec![onto.to_string(), id.to_string()]);
            format!("/{name}")
        };
        let list: Vec<String> =
            pinned.into_iter().filter(|i| !i.eq_ignore_ascii_case(id)).map(|i| if i.eq_ignore_ascii_case(onto) { to.clone() } else { i }).collect();
        self.keep_start(list, folders, Some(&to));
    }

    fn set_order_start(&mut self, order: Vec<String>, within: &str, focus: Option<&str>) {
        if within.is_empty() {
            let folders = self.config.start_folders.clone();
            self.keep_start(order, folders, focus);
        } else {
            let pinned = self.effective_pinned();
            let mut folders = self.config.start_folders.clone();
            folders.insert(within.trim_start_matches('/').to_string(), order);
            self.keep_start(pinned, folders, focus.or(Some(within)));
        }
    }

    fn pin_toggle_start(&mut self, id: &str) {
        let pinned = self.effective_pinned();
        let list: Vec<String> = if pinned.iter().any(|i| i.eq_ignore_ascii_case(id)) {
            pinned.into_iter().filter(|i| !i.eq_ignore_ascii_case(id)).collect()
        } else {
            let mut v = pinned;
            v.push(id.to_string());
            v
        };
        let folders = self.config.start_folders.clone();
        self.keep_start(list, folders, Some(id));
    }

    fn all_out_start(&mut self, folder_id: &str) {
        let pinned = self.effective_pinned();
        let all = self.in_folder_ids(folder_id);
        let first = all.first().cloned();
        let mut folders = self.config.start_folders.clone();
        folders.remove(folder_id.trim_start_matches('/'));
        let list: Vec<String> =
            pinned.iter().flat_map(|i| if i.eq_ignore_ascii_case(folder_id) { all.clone() } else { vec![i.clone()] }).collect();
        self.with_start(|d, m| {
            m.folder.clear();
            m.editing = None;
            m.rows = None;
            (m.chosen, m.first, m.picked) = (0, 0, false);
            d.config.start_pinned = list;
            d.config.start_folders = folders;
            d.changed();
            d.fill(m);
            if let Some(id) = first.as_ref()
                && let Some(i) = m.found.iter().position(|it| it.app.path.eq_ignore_ascii_case(id))
            {
                m.chosen = i;
                m.picked = true;
            }
        });
    }

    pub fn start_pressed(&mut self) {
        let from = self.pointer;
        let hit = self.hits.iter().rev().find(|h| h.0.holds(from.0, from.1)).map(|h| h.1.clone());
        let Some(Do::App(i)) = hit else { return };
        let Popup::Start(m) = &mut self.popup else { return };
        let id = match m.found.get(i) {
            Some(item) => item.app.path.clone(),
            None => return,
        };
        let within = if !m.folder.is_empty() {
            m.folder.clone()
        } else if m.page == Page::Home && m.query.trim().is_empty() && i < m.home_pinned_count {
            String::new()
        } else {
            return;
        };
        m.tile_press = Some(TilePress { id, within, from });
        m.drag = None;
    }

    pub fn start_moved(&mut self, moved: bool) {
        let has = matches!(&self.popup, Popup::Start(m) if m.tile_press.is_some() || m.drag.is_some());
        if !has {
            return;
        }
        if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } >= 0 {
            return;
        }
        let pointer = self.pointer;
        let scale = self.scale;
        let dirty = match &mut self.popup {
            Popup::Start(m) => {
                if let Some(press) = m.tile_press.clone() {
                    let grid = m.grid.iter().find(|g| g.within.eq_ignore_ascii_case(&press.within)).cloned();
                    if moved
                        && (pointer.0 - press.from.0).hypot(pointer.1 - press.from.1) > 8.0 * scale
                        && let Some(grid) = grid
                        && grid.ids.iter().any(|id| id.eq_ignore_ascii_case(&press.id))
                    {
                        m.drag = Some(Drag {
                            id: press.id.clone(),
                            within: press.within.clone(),
                            ids: grid.ids.clone(),
                            order: grid.ids.clone(),
                            onto: String::new(),
                            out: false,
                        });
                        m.tile_press = None;
                    }
                }
                if m.drag.is_some() {
                    update_drag(m, pointer, scale) || moved
                } else {
                    false
                }
            }
            _ => false,
        };
        if dirty {
            self.dirty = true;
        }
    }

    pub fn start_released(&mut self) -> bool {
        let (press, drag) = if let Popup::Start(m) = &mut self.popup { (m.tile_press.take(), m.drag.take()) } else { return false };
        if press.is_none() && drag.is_none() {
            return false;
        }
        if let Some(drag) = drag {
            if drag.out && !drag.within.is_empty() {
                self.take_out_start(&drag.id, &drag.within);
            } else if !drag.onto.is_empty() {
                self.join_start(&drag.id, &drag.onto);
            } else if drag.order != drag.ids {
                self.set_order_start(drag.order, &drag.within, Some(&drag.id));
            } else {
                self.dirty = true;
            }
            return true;
        }
        if self.over_popup {
            self.click_popup();
        } else {
            self.hide();
        }
        true
    }

    pub fn right_click_start(&mut self) {
        if let Some(i) = self.start_at_pointer() {
            let plain = if let Popup::Start(m) = &self.popup {
                m.found.get(i).is_some_and(|it| it.kind == Kind::App && !it.app.path.starts_with('/'))
            } else {
                false
            };
            let _ = plain;
            self.start_context(i);
        } else {
            self.with_start(|_, m| {
                m.rows = None;
            });
        }
    }

    fn start_context(&mut self, i: usize) {
        let Some(item) = (if let Popup::Start(m) = &self.popup { m.found.get(i).cloned() } else { None }) else { return };
        let mut entries = Vec::new();
        if item.kind == Kind::App && item.app.path.starts_with('/') {
            let id = item.app.path.clone();
            entries.push(("Open".to_string(), Click::Open(i, false), OPEN));
            entries.push(("Rename".to_string(), Click::EditFolder(id.clone()), '\u{e8ac}'));
            entries.push(("Take all out".to_string(), Click::AllOut(id), '\u{e77a}'));
        } else if item.kind == Kind::File {
            entries.push(("Open".to_string(), Click::Open(i, false), OPEN));
            entries.push(("Show in its folder".to_string(), Click::Open(i, true), '\u{e838}'));
        } else if item.kind == Kind::App {
            let app = &item.app;
            let mut add = |text: &str, click: Click, sign: char| entries.push((text.to_string(), click, sign));
            if item.windows.is_empty() {
                add("Open", Click::Open(i, false), OPEN);
            } else {
                add("Go to it", Click::Open(i, false), OPEN);
                add("New window", Click::Open(i, true), '\u{e710}');
            }
            let program = std::path::Path::new(&app.program);
            let here = program.is_absolute() && program.is_file();
            if here && app.program.to_lowercase().ends_with(".exe") {
                add("Run as administrator", Click::Admin(app.path.clone()), '\u{e7ef}');
            }
            let pinned = self.effective_pinned().iter().any(|id| id.eq_ignore_ascii_case(&app.path));
            add(if pinned { "Unpin from Start" } else { "Pin to Start" }, Click::PinToggle(app.path.clone()), if pinned { '\u{e77a}' } else { '\u{e718}' });
            match self.pins.iter().find(|p| p.path.eq_ignore_ascii_case(&app.path) || desktop::same(&p.program, &app.program)) {
                Some(p) => add("Remove from dock", Click::OffDock(p.path.clone()), '\u{e738}'),
                None => add("Keep in dock", Click::Dock(app.clone()), '\u{e840}'),
            }
            if here {
                add("Show in its folder", Click::Reveal(app.program.clone()), '\u{e838}');
            }
            add("Uninstall in Settings", Click::Uninstall, '\u{e74d}');
            add("More\u{2026}", Click::More(i), '\u{e712}');
        } else {
            entries.push(("Open".to_string(), Click::Open(i, false), OPEN));
        }
        // From the keyboard, at what is chosen
        let keyed = matches!(&self.popup, Popup::Start(m) if m.by_key);
        let spot = self.hits.iter().find(|h| matches!(h.1, Do::App(n) if n == i)).map(|h| (h.0.x + h.0.w / 2.0, h.0.y + h.0.h / 2.0));
        let at = spot.filter(|_| keyed).unwrap_or(self.pointer);
        self.with_start(|_, m| {
            m.chosen = i;
            m.rows = Some(Rows { entries, at, chosen: if keyed { 0 } else { -1 } });
        });
    }

    pub fn start_clicked(&mut self, idx: usize) {
        self.coming.look = None;
        let click = if let Popup::Start(m) = &self.popup { m.clicks.get(idx).cloned() } else { None };
        if let Some(click) = click {
            self.start_click(click);
        }
    }

    fn start_click(&mut self, click: Click) {
        match click {
            Click::Background | Click::SearchFocus => {
                let edit = if let Popup::Start(m) = &mut self.popup {
                    m.rows = None;
                    m.editing.take()
                } else {
                    None
                };
                if let Some((id, text)) = edit {
                    self.commit_folder_name(&id, &text);
                } else {
                    self.dirty = true;
                }
            }
            Click::Open(i, new) => self.run_from_start(i, new),
            Click::OpenSettings => {
                self.hide();
                self.open_settings();
            }
            Click::Foot(key) => self.start_foot(key),
            Click::Page(p) => self.show_page(p),
            Click::Place(i) => self.open_place(i),
            Click::Letter(n) => self.jump_in_start(n),
            Click::PinToggle(id) => self.pin_toggle_start(&id),
            Click::AllOut(id) => self.all_out_start(&id),
            Click::EditFolder(id) => {
                let name = id.trim_start_matches('/').to_string();
                self.with_start(|d, m| {
                    m.folder = id.clone();
                    m.rows = None;
                    m.ways = false;
                    m.foot_at = -1;
                    (m.chosen, m.first, m.picked) = (0, 0, false);
                    d.fill(m);
                    m.editing = Some((id, name));
                });
            }
            Click::CloseFolder => self.close_folder_start(),
            Click::Row(i) => {
                let inner = if let Popup::Start(m) = &mut self.popup {
                    let click = m.rows.as_ref().and_then(|r| r.entries.get(i).map(|e| e.1.clone()));
                    m.rows = None;
                    click
                } else {
                    None
                };
                if let Some(inner) = inner {
                    self.start_click(inner);
                } else {
                    self.dirty = true;
                }
            }
            Click::StartEdit => {
                self.with_start(|_, m| {
                    if m.editing.is_none() && !m.folder.is_empty() {
                        let name = m.folder.trim_start_matches('/').to_string();
                        let id = m.folder.clone();
                        m.editing = Some((id, name));
                    }
                });
            }
            Click::Dismiss => self.leave(),
            Click::Clear => self.clear_search_start(),
            Click::Admin(path) => {
                self.hide();
                desktop::open_as_admin(&path);
            }
            Click::Reveal(path) => {
                self.hide();
                desktop::reveal(&path);
            }
            Click::Dock(app) => {
                self.perform(Act::Pin(app));
                self.refill_start();
            }
            Click::OffDock(path) => {
                self.perform(Act::Unpin(path));
                self.refill_start();
            }
            Click::Uninstall => {
                self.hide();
                desktop::open("ms-settings:appsfeatures");
            }
            Click::More(i) => self.menu_from_start(i),
        }
    }

    /// The one under the pointer
    pub fn start_at_pointer(&self) -> Option<usize> {
        self.hits.iter().rev().find(|h| h.0.holds(self.pointer.0, self.pointer.1)).and_then(|h| if let Do::App(i) = h.1 { Some(i) } else { None })
    }

    /// Pictures of apps that aren't on the dock aren't worth keeping many of
    pub fn drop_start_icons(&mut self) {
        self.start_icons = Pictures::new();
        self.start_face = None;
        let on: std::collections::HashSet<&String> = self.items.iter().map(|i| &i.app.path).chain(self.pins.iter().map(|p| &p.path)).chain(self.windows.iter().map(|w| &w.path)).collect();
        self.icons.retain(|k, _| k.starts_with('|') || k.rsplit_once('\n').is_some_and(|(k, _)| on.iter().any(|o| *o == k)));
        self.thumbs.clear();
        self.pictures.tidy();
        self.words.clear();
    }

    fn item_name(&self, item: &Item) -> String {
        match &item.kind {
            Kind::Answer(a) => a.clone(),
            Kind::Do(n) if self.sure == Some(*n) => format!("Press Enter again to {}", search::ACTIONS[*n].0.to_lowercase()),
            Kind::Do(n) => search::ACTIONS[*n].0.to_string(),
            Kind::Timer(s) => format!("Start a timer for {}", search::say_time(*s)),
            Kind::Web(q) => format!("Search the web for \u{201c}{q}\u{201d}"),
            _ => item.app.name.clone(),
        }
    }

    fn item_note(&self, item: &Item, searching: bool, query: &str) -> String {
        match &item.kind {
            Kind::Answer(_) => "Answer".into(),
            Kind::Web(_) => "Web".into(),
            Kind::Setting(_) => "Setting".into(),
            Kind::File => parent_name(&item.app.path),
            Kind::App if searching => {
                let wanted = query.trim().to_lowercase();
                if wanted.chars().count() > 1
                    && let Some(w) = item.windows.iter().find(|w| w.title.to_lowercase().contains(&wanted))
                {
                    return w.title.clone();
                }
                if item.windows.is_empty() { "App".into() } else { "Open now".into() }
            }
            Kind::App if !item.windows.is_empty() => "Open now".into(),
            _ => String::new(),
        }
    }

    fn ensure_split(&mut self, m: &mut StartMenu, room: f32) {
        if m.split.len() == m.found.len() && (m.split_room - room).abs() < 1.0 {
            return;
        }
        m.split_room = room;
        m.split = m.found.iter().map(|i| desktop::two_lines(&i.app.name, 12.0 * self.scale, room)).collect();
    }

    fn icon_picture(&mut self, m: &mut StartMenu, path: &str, until: Instant, waiting: &mut bool) -> Option<Rc<Picture>> {
        if let Some(p) = m.icons.get(path) {
            m.seen_icons.insert(path.to_string());
            return Some(p.clone());
        }
        if Instant::now() > until {
            *waiting = true;
            return None;
        }
        let pic = if m.icon_file.is_some() { m.icon_file.as_mut().and_then(|r| r.picture(path)) } else { None };
        if let Some(pic) = pic {
            let p = Rc::new(pic);
            if m.icons.len() > 220 {
                m.icons.clear();
            }
            m.icons.insert(path.to_string(), p.clone());
            m.seen_icons.insert(path.to_string());
            return Some(p);
        }
        // Not in the picture file: ask Windows for its icon once
        if let Some(p) = self.thumbs.get(path) {
            return p.clone();
        }
        // The dock has those that are on it already
        if let Some(item) = self.items.iter().find(|i| i.kind == Kind::App && i.app.path == path).cloned()
            && let Some(p) = self.picture_of(&item).filter(|p| p.w as f32 >= GRID_ICON * self.scale)
        {
            return Some(p);
        }
        if m.tried.insert(path.to_string()) {
            return self.thumb(path);
        }
        None
    }

    fn file_picture(&mut self, m: &mut StartMenu, path: &str) -> Option<Rc<Picture>> {
        if let Some(p) = self.thumbs.get(path) {
            return p.clone();
        }
        if m.tried.insert(path.to_string()) {
            self.thumb(path);
        }
        None
    }

    fn draw_start_icon(&mut self, c: &mut Canvas, m: &mut StartMenu, item: &Item, at: Rect, t: &Theme, until: Instant, waiting: &mut bool) {
        let s = self.scale;
        match &item.kind {
            Kind::App if !item.app.path.starts_with('/') => {
                if let Some(p) = self.icon_picture(m, &item.app.path, until, waiting) {
                    c.picture(&p, at, 1.0);
                } else {
                    c.round(at.grown(-2.0 * s), 9.0 * s, t.text.alpha(0.08));
                }
            }
            Kind::File => {
                let path = &item.app.path;
                if let Some(p) = self.file_picture(m, path) {
                    if is_picture(path) {
                        c.framed(&p, at, 7.0 * s, 1.0);
                    } else {
                        c.picture(&p, at, 1.0);
                    }
                } else {
                    c.round(at.grown(-2.0 * s), 8.0 * s, t.text.alpha(0.08));
                }
            }
            Kind::App => {
                c.round(at.grown(-2.0 * s), 9.0 * s, t.text.alpha(0.08));
            }
            _ => self.sign(c, &item.kind, at, t),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tile(
        &mut self,
        c: &mut Canvas,
        m: &mut StartMenu,
        item: &Item,
        i: usize,
        at: Rect,
        on: bool,
        t: &Theme,
        until: Instant,
        waiting: &mut bool,
        tip: &mut Option<(Rect, String)>,
    ) {
        let s = self.scale;
        let cell = at.w;
        let back = at.grown(-2.0 * s);
        if on {
            c.round_between(back, 11.0 * s, t.accent.alpha(0.24), t.accent2.alpha(0.15));
            c.outline(back, 11.0 * s, 1.0, t.accent.alpha(0.3));
        }
        if m.drag.as_ref().is_some_and(|d| d.within.is_empty() && d.onto.eq_ignore_ascii_case(&item.app.path)) {
            let over = Rect::new(at.x + (cell - 56.0 * s) / 2.0, at.y + 4.0 * s, 56.0 * s, 52.0 * s);
            c.round_between(over, 15.0 * s, t.accent.alpha(0.22), t.accent2.alpha(0.14));
            c.outline(over, 15.0 * s, 1.5 * s, strong(t));
        }
        let folder = item.app.path.starts_with('/');
        if folder {
            let rect = Rect::new(at.x + (cell - 42.0 * s) / 2.0, at.y + 9.0 * s, 42.0 * s, 42.0 * s);
            c.round(rect, 12.0 * s, t.text.alpha(0.09));
            c.outline(rect, 12.0 * s, 1.0, t.text.alpha(0.1));
            let ids = self.in_folder_ids(&item.app.path);
            for (k, id) in ids.iter().take(4).enumerate() {
                if let Some(child) = self.item_for(id) {
                    let icon = Rect::new(rect.x + (5.0 + (k % 2) as f32 * 17.0) * s, rect.y + (5.0 + (k / 2) as f32 * 17.0) * s, 15.0 * s, 15.0 * s);
                    self.draw_start_icon(c, m, &child, icon, t, until, waiting);
                }
            }
        } else {
            let size = GRID_ICON * s;
            let icon = Rect::new(at.x + (cell - size) / 2.0, at.y + 7.0 * s, size, size);
            self.draw_start_icon(c, m, item, icon, t, until, waiting);
            if !item.windows.is_empty() {
                c.round(Rect::new(at.x + (cell - 14.0 * s) / 2.0, at.y + 53.0 * s, 14.0 * s, 3.0 * s), 1.5 * s, strong(t));
            }
        }
        let name = &item.app.name;
        let (one, two) = m.split.get(i).cloned().unwrap_or_else(|| (name.clone(), String::new()));
        let room = (cell - 8.0 * s).max(10.0);
        let cut = self.words.get(&two, 12.0 * s, 400).w as f32 > room || two.is_empty() && self.words.get(&one, 12.0 * s, 400).w as f32 > room;
        self.say(c, &one, at.x + cell / 2.0, at.y + 68.0 * s, 12.0, 400, t.text, room, Side::Middle);
        if !two.is_empty() {
            self.say(c, &two, at.x + cell / 2.0, at.y + 83.0 * s, 12.0, 400, t.text, room, Side::Middle);
        }
        if (self.over(&at) || (m.by_key && on)) && cut {
            *tip = Some((at, name.clone()));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_line(
        &mut self,
        c: &mut Canvas,
        m: &mut StartMenu,
        item: &Item,
        at: Rect,
        on: bool,
        t: &Theme,
        until: Instant,
        waiting: &mut bool,
        tip: &mut Option<(Rect, String)>,
    ) {
        let s = self.scale;
        let back = at.grown(-2.0 * s);
        if on {
            c.round_between(back, 10.0 * s, t.accent.alpha(0.24), t.accent2.alpha(0.15));
            c.outline(back, 10.0 * s, 1.0, t.accent.alpha(0.3));
        }
        let size = 24.0 * s;
        let icon = Rect::new(at.x + 10.0 * s, at.y + (at.h - size) / 2.0, size, size);
        self.draw_start_icon(c, m, item, icon, t, until, waiting);
        let name = self.item_name(item);
        let note = self.item_note(item, !m.query.trim().is_empty(), &m.query);
        let note_ink = self.words.within(&note, 11.0 * s, 400, 170.0 * s);
        let note_w = note_ink.w as f32;
        if !note.is_empty() {
            let nx = at.x + at.w - 12.0 * s - note_w;
            c.ink(&note_ink, nx, at.y + (at.h - note_ink.h as f32) / 2.0, quiet(t));
        }
        let from = at.x + 48.0 * s;
        let pad = if note.is_empty() { 12.0 } else { note_w + 24.0 };
        let room = (at.w - 48.0 * s - pad * s).max(10.0);
        let cut = self.words.get(&name, 13.0 * s, 400).w as f32 > room;
        self.say(c, &name, from, at.y + at.h / 2.0, 13.0, 400, t.text, room, Side::Left);
        if (self.over(&at) || (m.by_key && on)) && cut {
            *tip = Some((at, name));
        }
    }

    pub fn draw_start(&mut self, c: &mut Canvas, m: &mut StartMenu, foot: f32, t: &Theme, hits: &mut Hits) -> Rect {
        let s = self.scale;
        m.clicks.clear();
        m.seen_icons.clear();
        m.grid.clear();
        let mut waiting = false;
        let middle = self.row_left() + self.row() / 2.0;
        let max_h = ((foot - self.icon() * self.config.scale() - 6.0 * s) / s).clamp(180.0, 690.0);
        let side_h = TOP + (m.pages.len() + PLACES.len()) as f32 * 35.0 + 13.0 + FOOT + 14.0;
        let desired = (TOP + m.home_tall + 10.0 + FOOT).max(side_h).max(if self.sideways() { 620.0 } else { 230.0 });
        let h_log = desired.min(max_h);
        let room = if self.sideways() { foot - self.icon() * self.config.scale() - 6.0 * s } else { self.size.0 - 16.0 * s };
        let across = (WIDE * s).min(room.max(240.0 * s));
        let r = self.popup_at(across, h_log * s, foot, middle);
        self.slab(c, r, 18.0, t.raised, 0.86, 0.985);
        // Once the glass is there, which can take as long
        let until = Instant::now() + Duration::from_millis(8);

        let searching = !m.query.trim().is_empty();
        let mut tip: Option<(Rect, String)> = None;

        // Anything not on something of its own: closes a small menu, or finishes a folder's name
        let bg = m.clicks.len();
        m.clicks.push(Click::Background);
        hits.push((r, Do::Start(bg)));

        // ---- Search ----
        let field = Rect::new(r.x + 18.0 * s, r.y + 16.0 * s, r.w - 36.0 * s, 40.0 * s);
        c.round(field, 20.0 * s, t.text.alpha(0.07));
        c.outline(field, 20.0 * s, if searching { 1.5 * s } else { s.max(1.0) }, if searching { strong(t) } else { t.text.alpha(0.14) });
        let mid = field.y + 20.0 * s;
        self.glyph(c, '\u{e721}', field.x + 22.0 * s, mid, 15.0, quiet(t));
        let hint = m.query.is_empty();
        let words = if hint { "Search apps, files and the web" } else { m.query.as_str() };
        let from = field.x + 42.0 * s;
        let wide = self.say(c, words, from, mid, 14.5, 400, if hint { quiet(t) } else { t.text }, field.w - 66.0 * s, Side::Left);
        if m.editing.is_none() {
            let caret = if hint { from - 3.0 * s } else { from + wide + 2.0 * s };
            c.round(Rect::new(caret, mid - 9.0 * s, 1.5 * s, 18.0 * s), 0.0, strong(t));
        }
        let sf = m.clicks.len();
        m.clicks.push(Click::SearchFocus);
        hits.push((field, Do::Start(sf)));
        if searching {
            let at = Rect::new(field.x + field.w - 36.0 * s, mid - 14.0 * s, 28.0 * s, 28.0 * s);
            let over = self.over(&at);
            if over {
                c.round(at, 14.0 * s, t.text.alpha(0.12));
            }
            self.glyph(c, '\u{e711}', at.x + 14.0 * s, mid, 11.0, if over { t.text } else { quiet(t) });
            hits.push((at, Do::Start(m.clicks.len())));
            m.clicks.push(Click::Clear);
        }

        // ---- Pages at the side, then folders ----
        let side_x = r.x + 18.0 * s;
        let side_y = r.y + TOP * s;
        let mut y = side_y;
        let sx = strong(t);
        let pages = m.pages.clone();
        for page in pages.iter() {
            let at = Rect::new(side_x, y, SIDE * s, 34.0 * s);
            let on = !searching && *page == m.page;
            let over = self.over(&at);
            if on {
                c.round_between(at, 8.0 * s, t.accent.alpha(0.28), t.accent2.alpha(0.12));
                c.round(Rect::new(at.x, at.y + 9.0 * s, 3.0 * s, 16.0 * s), 1.5 * s, sx);
            } else if over {
                c.round(at, 8.0 * s, t.text.alpha(0.08));
            }
            self.glyph(c, page.glyph(), at.x + 20.0 * s, at.y + 17.0 * s, 15.0, if on { sx } else { t.text.alpha(if over { 1.0 } else { 0.8 }) });
            self.say(c, page.name(), at.x + 42.0 * s, at.y + 17.0 * s, 13.0, if on { 600 } else { 400 }, t.text.alpha(if on || over { 1.0 } else { 0.85 }), SIDE * s - 46.0 * s, Side::Left);
            hits.push((at, Do::Page(*page)));
            y += 35.0 * s;
        }
        c.round(Rect::new(side_x + 10.0 * s, y + 6.0 * s, (SIDE - 20.0) * s, s.max(1.0)), 0.0, t.text.alpha(0.09));
        y += 13.0 * s;
        for (i, p) in PLACES.iter().enumerate() {
            let at = Rect::new(side_x, y, SIDE * s, 34.0 * s);
            let over = self.over(&at);
            if over {
                c.round(at, 8.0 * s, t.text.alpha(0.08));
            }
            self.glyph(c, p.1, at.x + 20.0 * s, at.y + 17.0 * s, 15.0, t.text.alpha(if over { 1.0 } else { 0.8 }));
            self.say(c, p.0, at.x + 42.0 * s, at.y + 17.0 * s, 13.0, 400, t.text.alpha(0.85), SIDE * s - 46.0 * s, Side::Left);
            hits.push((at, Do::Place(i)));
            y += 35.0 * s;
        }

        // ---- What is on the page ----
        let top = r.y + TOP * s;
        let foot_y = r.y + r.h - FOOT * s;
        let view_x = r.x + VIEW_X * s;
        let view_w = (r.w - (VIEW_X + 14.0) * s).max(80.0 * s);
        let view_h = (foot_y - top - 8.0 * s).max(60.0 * s);
        let view = Rect::new(view_x, top, view_w, view_h);
        c.round(Rect::new(view_x - 9.0 * s, top, s.max(1.0), view_h), 0.0, t.text.alpha(0.07));

        if searching {
            self.draw_found(c, m, t, view, &mut tip, hits, until, &mut waiting);
        } else if !m.folder.is_empty() {
            self.draw_folder(c, m, t, view, &mut tip, hits, until, &mut waiting);
        } else {
            m.view_tall = (view_h / s).max(80.0);
            match m.page {
                Page::Home => self.draw_home(c, m, t, view, &mut tip, hits, until, &mut waiting),
                Page::All => self.draw_all(c, m, t, view, &mut tip, hits, until, &mut waiting),
                Page::Of(_) => self.draw_group(c, m, t, view, &mut tip, hits, until, &mut waiting),
            }
        }

        // ---- The person, the settings and the way out ----
        c.round(Rect::new(r.x + s, foot_y, r.w - 2.0 * s, s.max(1.0)), 0.0, t.text.alpha(0.08));
        let fmid = foot_y + FOOT * s / 2.0;
        let keys = foot_keys(m.ways);
        let mut buttons: Vec<(&'static str, &'static str, bool, Option<usize>, bool, f32)> = Vec::new();
        let mut total = 0.0;
        for (i, key) in keys.iter().enumerate() {
            let key: &'static str = *key;
            let (name, named) = foot_name(key);
            let n = foot_action(key);
            let asking = n.is_some() && self.sure == n && !searching;
            let width = if asking {
                self.words.get(&format!("{name}?"), 12.5 * s, 600).w as f32 + 24.0 * s
            } else if named {
                self.words.get(name, 12.5 * s, 400).w as f32 + 40.0 * s
            } else {
                36.0 * s
            };
            total += width + if i + 1 < keys.len() { 4.0 * s } else { 0.0 };
            buttons.push((key, name, named, n, asking, width));
        }
        let right = r.x + r.w - 16.0 * s;
        let bx = right - total;
        let row_left = bx;
        let mut fx = bx;
        for (i, (key, name, named, n, asking, width)) in buttons.into_iter().enumerate() {
            let at = Rect::new(fx, fmid - 17.0 * s, width, 34.0 * s);
            let over = self.over(&at);
            let on = m.foot_at == i as i32;
            if asking {
                c.round(at, 17.0 * s, t.badge.alpha(0.95));
                self.say(c, &format!("{name}?"), at.x + at.w / 2.0, fmid, 12.5, 600, Colour::hex(0x1d1d1f), at.w - 8.0 * s, Side::Middle);
            } else {
                if on || over {
                    c.round(at, 8.0 * s, t.text.alpha(0.12));
                }
                let sign = match key {
                    "settings" => '\u{e713}',
                    "ways" => '\u{e7e8}',
                    "back" => '\u{e72b}',
                    "lock" => '\u{e72e}',
                    "sleep" => '\u{e708}',
                    "logout" => '\u{e7b3}',
                    "restart" => '\u{e72c}',
                    _ => '\u{e7e8}',
                };
                if named {
                    self.glyph(c, sign, at.x + 18.0 * s, fmid, 15.0, t.text);
                    self.say(c, name, at.x + 32.0 * s, fmid, 12.5, 400, t.text, at.w - 36.0 * s, Side::Left);
                } else {
                    self.glyph(c, sign, at.x + at.w / 2.0, fmid, 16.0, t.text.alpha(if over || on { 1.0 } else { 0.85 }));
                    if over {
                        tip = Some((at, name.to_string()));
                    }
                }
            }
            let ci = m.clicks.len();
            m.clicks.push(Click::Foot(key));
            hits.push((at, Do::Start(ci)));
            fx += width + 4.0 * s;
            let _ = n;
        }
        // Face and name, if there is room
        let name_x = r.x + 22.0 * s;
        let left_room = row_left - (name_x + 46.0 * s) - 8.0 * s;
        let face = Rect::new(name_x, fmid - 15.0 * s, 30.0 * s, 30.0 * s);
        match &self.start_face {
            Some(p) => c.framed(p, face, 15.0 * s, 1.0),
            None => {
                c.round(face, 15.0 * s, t.accent.alpha(0.25));
                let user = std::env::var("USERNAME").unwrap_or_default();
                let initial = user.chars().next().unwrap_or('?').to_uppercase().to_string();
                self.say(c, &initial, face.x + 15.0 * s, fmid, 13.5, 600, t.text, 26.0 * s, Side::Middle);
            }
        }
        let user = std::env::var("USERNAME").unwrap_or_default();
        if left_room > 50.0 * s {
            let narrow = self.say(c, &user, name_x + 46.0 * s, fmid, 13.5, 600, t.text, left_room, Side::Left);
            if let Some(says) = self.updates.label() {
                let ink = self.words.get(&says, 12.0 * s, 600);
                let at = Rect::new(name_x + 58.0 * s + narrow, fmid - 13.0 * s, ink.w as f32 + 24.0 * s, 26.0 * s);
                if at.x + at.w < row_left - 6.0 * s {
                    c.round(at, 13.0 * s, t.accent.alpha(if self.over(&at) { 0.4 } else { 0.24 }));
                    c.ink(&ink, at.x + 12.0 * s, fmid - ink.h as f32 / 2.0, t.text);
                    hits.push((at, Do::Update));
                }
            }
        }

        // ---- A small menu for a folder or a file ----
        let rows = m.rows.clone();
        if let Some(rows) = rows {
            let width = 220.0 * s;
            let height = rows.entries.len() as f32 * 30.0 * s + 12.0 * s;
            let x = rows.at.0.min(r.x + r.w - width - 8.0 * s).max(r.x + 8.0 * s);
            let y = rows.at.1.min(r.y + r.h - height - 8.0 * s).max(r.y + 8.0 * s);
            let cr = Rect::new(x, y, width, height);
            c.shadow(cr, 12.0 * s, 10.0 * s);
            c.round(cr, 12.0 * s, mix(t.raised, t.text, 0.04));
            c.outline(cr, 12.0 * s, 1.0, t.text.alpha(0.2));
            for (k, (text, _, sign)) in rows.entries.iter().enumerate() {
                let at = Rect::new(x + 6.0 * s, y + 6.0 * s + k as f32 * 30.0 * s, width - 12.0 * s, 30.0 * s);
                if rows.chosen == k as i32 || self.over(&at) {
                    c.round(at, 7.0 * s, t.text.alpha(0.11));
                }
                self.glyph(c, *sign, at.x + 17.0 * s, at.y + 15.0 * s, 14.0, t.text.alpha(0.75));
                self.say(c, text, at.x + 36.0 * s, at.y + 15.0 * s, 13.0, 400, t.text, at.w - 44.0 * s, Side::Left);
                let ci = m.clicks.len();
                m.clicks.push(Click::Row(k));
                hits.push((at, Do::Start(ci)));
            }
        }

        // What is dragged follows the pointer
        if let Some(drag) = m.drag.clone() {
            let item = if drag.id.starts_with('/') {
                self.in_folder_ids(&drag.id).first().and_then(|id| self.item_for(id))
            } else {
                m.found.iter().find(|it| it.app.path.eq_ignore_ascii_case(&drag.id)).cloned().or_else(|| self.item_for(&drag.id))
            };
            if let Some(item) = item {
                let at = Rect::new(self.pointer.0 - 24.0 * s, self.pointer.1 - 24.0 * s, 48.0 * s, 48.0 * s);
                c.round(at.grown(2.0 * s), 12.0 * s, t.raised.alpha(0.92));
                self.draw_start_icon(c, m, &item, at, t, until, &mut waiting);
            }
        }

        let has_rows = m.rows.is_some();
        if has_rows {
            self.tell_name(c, &r, None, t);
        } else {
            self.tell_name(c, &r, tip, t);
        }
        let seen = std::mem::take(&mut m.seen_icons);
        m.icons.retain(|k, _| seen.contains(k));
        m.seen_icons = seen;
        self.start_waits = waiting;
        r
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_home(&mut self, c: &mut Canvas, m: &mut StartMenu, t: &Theme, view: Rect, tip: &mut Option<(Rect, String)>, hits: &mut Hits, until: Instant, waiting: &mut bool) {
        let s = self.scale;
        let lines = m.lines.clone();
        if lines.is_empty() {
            return;
        }
        let cell = view.w / ACROSS as f32;
        self.ensure_split(m, cell - 8.0 * s);
        let bottom = view.y + view.h;
        let mut y = view.y;
        let mut grid_done = false;
        for (at_line, line) in lines.iter().enumerate().skip(m.first) {
            let tall = line.tall() * s;
            let after = if matches!(line, Line::Label(..)) { lines.get(at_line + 1).map_or(0.0, |l| l.tall() * s) } else { 0.0 };
            if y + tall + after > bottom + 0.5 && at_line > m.first {
                break;
            }
            match line {
                Line::Label(name, note) => {
                    let shade = quiet(t);
                    self.say(c, name, view.x + 8.0 * s, y + 17.0 * s, 13.0, 600, t.text.alpha(0.9), view.w - 16.0 * s, Side::Left);
                    if !note.is_empty() {
                        let ink = self.words.get(note, 11.5 * s, 400);
                        c.ink(&ink, view.x + view.w - ink.w as f32 - 10.0 * s, y + 17.0 * s - ink.h as f32 / 2.0, shade);
                    }
                    y += tall;
                }
                Line::Hint => {
                    self.say(c, "Right-click an app to pin it here.", view.x + 8.0 * s, y + 25.0 * s, 13.0, 400, quiet(t), view.w - 16.0 * s, Side::Left);
                    y += tall;
                }
                Line::Apps(range) => {
                    let pinned_line = range.end <= m.home_pinned_count;
                    if pinned_line && !grid_done {
                        let row = range.start / ACROSS;
                        let ids = m.home_ids.clone();
                        m.grid.push(GridInfo {
                            within: String::new(),
                            origin: (view.x, y - row as f32 * tall),
                            cell: (cell, tall),
                            across: ACROSS,
                            ids,
                            rect: view,
                        });
                        grid_done = true;
                    }
                    let ids: Vec<(usize, String)> = if pinned_line
                        && let Some(drag) = m.drag.as_ref().filter(|d| d.within.is_empty())
                    {
                        range
                            .clone()
                            .filter_map(|pos| drag.order.get(pos).map(|id| (pos, id.clone())))
                            .filter_map(|(_, id)| m.found.iter().position(|it| it.app.path.eq_ignore_ascii_case(&id)).map(|i| (i, id)))
                            .collect()
                    } else {
                        range.clone().filter_map(|i| m.found.get(i).map(|it| (i, it.app.path.clone()))).collect()
                    };
                    let mut cell_x = view.x;
                    for (i, _) in ids.into_iter() {
                        let at = Rect::new(cell_x, y, cell, tall);
                        let item = m.found.get(i).cloned();
                        if let Some(item) = item {
                            let on = m.chosen == i && m.foot_at < 0 && m.rows.is_none();
                            self.draw_tile(c, m, &item, i, at, on, t, until, waiting, tip);
                            hits.push((at, Do::App(i)));
                        }
                        cell_x += cell;
                    }
                    y += tall;
                }
                Line::Often(range) => {
                    let mut x = view.x;
                    for i in range.clone() {
                        let at = Rect::new(x, y, cell, tall);
                        if let Some(item) = m.found.get(i).cloned() {
                            let on = m.chosen == i && m.foot_at < 0 && m.rows.is_none();
                            let back = at.grown(-2.0 * s);
                            if on {
                                c.round_between(back, 11.0 * s, t.accent.alpha(0.24), t.accent2.alpha(0.15));
                                c.outline(back, 11.0 * s, 1.0, t.accent.alpha(0.3));
                            }
                            let size = 32.0 * s;
                            let icon = Rect::new(at.x + (cell - size) / 2.0, at.y + 8.0 * s, size, size);
                            self.draw_start_icon(c, m, &item, icon, t, until, waiting);
                            if !item.windows.is_empty() {
                                let dot = Rect::new(icon.x + size - 7.0 * s, icon.y + size - 8.0 * s, 10.0 * s, 10.0 * s);
                                c.round(dot, 5.0 * s, t.raised);
                                c.round(dot.grown(-2.0 * s), 3.0 * s, strong(t));
                            }
                            let room = (cell - 8.0 * s).max(10.0);
                            let name = self.item_name(&item);
                            let cut = self.words.get(&name, 12.0 * s, 400).w as f32 > room;
                            self.say(c, &name, at.x + cell / 2.0, at.y + 49.0 * s, 12.0, 400, t.text, room, Side::Middle);
                            if (self.over(&at) || (m.by_key && on)) && cut {
                                *tip = Some((at, name));
                            }
                            hits.push((at, Do::App(i)));
                        }
                        x += cell;
                    }
                    y += tall;
                }
                Line::Pair(range) => {
                    let half = view.w / 2.0;
                    let mut x = view.x;
                    for i in range.clone() {
                        let at = Rect::new(x, y, half, tall);
                        if let Some(item) = m.found.get(i).cloned() {
                            let on = m.chosen == i && m.foot_at < 0 && m.rows.is_none();
                            let back = at.grown(-2.0 * s);
                            if on {
                                c.round_between(back, 10.0 * s, t.accent.alpha(0.24), t.accent2.alpha(0.15));
                                c.outline(back, 10.0 * s, 1.0, t.accent.alpha(0.3));
                            }
                            let path = item.app.path.clone();
                            let picture = self.file_picture(m, &path);
                            let center = at.y + tall / 2.0;
                            if let Some(p) = picture {
                                if is_picture(&path) {
                                    c.framed(&p, Rect::new(at.x + 8.0 * s, center - 17.0 * s, 34.0 * s, 34.0 * s), 7.0 * s, 1.0);
                                } else {
                                    c.picture(&p, Rect::new(at.x + 10.0 * s, center - 15.0 * s, 30.0 * s, 30.0 * s), 1.0);
                                }
                            } else {
                                c.round(Rect::new(at.x + 10.0 * s, center - 15.0 * s, 30.0 * s, 30.0 * s), 7.0 * s, t.text.alpha(0.08));
                            }
                            let room = (half - 60.0 * s).max(10.0);
                            let name = item.app.name.clone();
                            let cut = self.words.get(&name, 13.0 * s, 400).w as f32 > room;
                            self.say(c, &name, at.x + 52.0 * s, at.y + 15.0 * s, 13.0, 400, t.text, room, Side::Left);
                            let mut note = parent_name(&path);
                            if let Some((_, when)) = m.recent.iter().find(|(p, _)| p.eq_ignore_ascii_case(&path)) {
                                let a = ago(*when);
                                if !a.is_empty() {
                                    if !note.is_empty() {
                                        note.push_str(", ");
                                    }
                                    note.push_str(&a);
                                }
                            }
                            self.say(c, &note, at.x + 52.0 * s, at.y + 33.0 * s, 11.0, 400, quiet(t), room, Side::Left);
                            if (self.over(&at) || (m.by_key && on)) && cut {
                                *tip = Some((at, name));
                            }
                            hits.push((at, Do::App(i)));
                        }
                        x += half;
                    }
                    y += tall;
                }
                Line::Media(i) => {
                    let i = *i;
                    let spot = Rect::new(view.x, y + 10.0 * s, view.w, 54.0 * s);
                    let on = m.chosen == i && m.foot_at < 0 && m.rows.is_none();
                    c.round(spot, 11.0 * s, t.text.alpha(0.05));
                    if on {
                        c.round_between(spot, 11.0 * s, t.accent.alpha(0.24), t.accent2.alpha(0.15));
                        c.outline(spot, 11.0 * s, 1.0, t.accent.alpha(0.3));
                    }
                    hits.push((spot, Do::App(i)));
                    if let Some(p) = self.playing().filter(|_| self.config.media) {
                        let art = Rect::new(spot.x + 8.0 * s, spot.y + (spot.h - 38.0 * s) / 2.0, 38.0 * s, 38.0 * s);
                        match &p.art {
                            Some(a) => c.framed(a, art, 8.0 * s, 1.0),
                            None => {
                                c.round(art, 8.0 * s, t.text.alpha(0.08));
                                let ink = self.words.get("\u{266a}", 18.0 * s, 400);
                                c.ink(&ink, art.x + (art.w - ink.w as f32) / 2.0, art.y + (art.h - ink.h as f32) / 2.0, quiet(t));
                            }
                        }
                        let mut fx = spot.x + spot.w - 10.0 * s;
                        let button_y = spot.y + (spot.h - 28.0 * s) / 2.0;
                        for k in (0..3).rev() {
                            fx -= 34.0 * s;
                            let b = Rect::new(fx, button_y, 34.0 * s, 28.0 * s);
                            self.control(c, b, k, p.playing, p.can[k], t);
                            if p.can[k] {
                                hits.push((b, match k { 0 => Do::Previous, 1 => Do::Toggle, _ => Do::Next }));
                            }
                            fx -= 2.0 * s;
                        }
                        let text_x = spot.x + 58.0 * s;
                        let text_w = (fx - text_x - 8.0 * s).max(20.0 * s);
                        self.say(c, &p.title, text_x, spot.y + 11.0 * s, 12.5, 600, t.text, text_w, Side::Left);
                        let under = if !p.artist.is_empty() { p.artist.clone() } else { p.app.rsplit('\\').next().unwrap_or("").to_string() };
                        self.say(c, &under, text_x, spot.y + 29.0 * s, 11.0, 400, quiet(t), text_w, Side::Left);
                    }
                    y += tall;
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_group(&mut self, c: &mut Canvas, m: &mut StartMenu, t: &Theme, view: Rect, tip: &mut Option<(Rect, String)>, hits: &mut Hits, until: Instant, waiting: &mut bool) {
        let s = self.scale;
        let lines = m.lines.clone();
        let cell = view.w / ACROSS as f32;
        self.ensure_split(m, cell - 8.0 * s);
        let bottom = view.y + view.h;
        let mut y = view.y;
        for (at_line, line) in lines.iter().enumerate().skip(m.first) {
            let tall = line.tall() * s;
            let after = if matches!(line, Line::Label(..)) { lines.get(at_line + 1).map_or(0.0, |l| l.tall() * s) } else { 0.0 };
            if y + tall + after > bottom + 0.5 && at_line > m.first {
                break;
            }
            match line {
                Line::Label(name, note) => {
                    self.say(c, name, view.x + 8.0 * s, y + 17.0 * s, 13.0, 600, t.text.alpha(0.9), view.w - 16.0 * s, Side::Left);
                    if !note.is_empty() {
                        let ink = self.words.get(note, 11.5 * s, 400);
                        c.ink(&ink, view.x + view.w - ink.w as f32 - 10.0 * s, y + 17.0 * s - ink.h as f32 / 2.0, quiet(t));
                    }
                }
                Line::Apps(range) => {
                    let mut cell_x = view.x;
                    for i in range.clone() {
                        let at = Rect::new(cell_x, y, cell, tall);
                        if let Some(item) = m.found.get(i).cloned() {
                            let on = m.chosen == i && m.foot_at < 0 && m.rows.is_none();
                            self.draw_tile(c, m, &item, i, at, on, t, until, waiting, tip);
                            hits.push((at, Do::App(i)));
                        }
                        cell_x += cell;
                    }
                }
                _ => {}
            }
            y += tall;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_all(&mut self, c: &mut Canvas, m: &mut StartMenu, t: &Theme, view: Rect, tip: &mut Option<(Rect, String)>, hits: &mut Hits, until: Instant, waiting: &mut bool) {
        let s = self.scale;
        let lines = m.lines.clone();
        let rail = if m.letters.is_empty() { 0.0 } else { 24.0 * s };
        let row_w = (view.w - 28.0 * s - rail).max(80.0 * s);
        let bottom = view.y + view.h;
        let mut y = view.y;
        let mut here = String::new();
        for (at_line, line) in lines.iter().enumerate().skip(m.first) {
            let tall = line.tall() * s;
            let after = if matches!(line, Line::Label(..)) { lines.get(at_line + 1).map_or(0.0, |l| l.tall() * s) } else { 0.0 };
            if y + tall + after > bottom + 0.5 && at_line > m.first {
                break;
            }
            if let Line::Label(letter, _) = line {
                self.say(c, letter, view.x + 12.0 * s, y + 19.0 * s, 13.0, 700, strong(t), row_w, Side::Left);
                y += tall;
            }
            if let Line::One(i) = line {
                let i = *i;
                if here.is_empty() && let Some(it) = m.found.get(i) {
                    here = letter_of(&it.app.name);
                }
                let at = Rect::new(view.x, y, row_w, tall);
                if let Some(item) = m.found.get(i).cloned() {
                    let on = m.chosen == i && m.foot_at < 0 && m.rows.is_none();
                    self.draw_line(c, m, &item, at, on, t, until, waiting, tip);
                    hits.push((at, Do::App(i)));
                }
                y += tall;
            }
        }
        if !m.letters.is_empty() {
            let (lx, lw) = (view.x + view.w - 24.0 * s, 24.0 * s);
            let step = ((view.h / s / m.letters.len() as f32).min(19.0) * s).max(1.0);
            let last = lowest(&lines, m.view_tall.max(120.0));
            for (i, (letter, to)) in m.letters.clone().into_iter().enumerate() {
                let at = Rect::new(lx, view.y + 2.0 * s + i as f32 * step, lw, step);
                let over = self.over(&at);
                if over {
                    c.round(at.grown(-2.0 * s), 5.0 * s, t.text.alpha(0.12));
                }
                let colour = if letter == here { strong(t) } else if over { t.text } else { quiet(t) };
                self.say(c, &letter, at.x + lw / 2.0, at.y + step / 2.0, 10.0, if letter == here { 700 } else { 400 }, colour, lw, Side::Middle);
                hits.push((at, Do::Letter(to.min(last))));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_found(&mut self, c: &mut Canvas, m: &mut StartMenu, t: &Theme, view: Rect, tip: &mut Option<(Rect, String)>, hits: &mut Hits, until: Instant, waiting: &mut bool) {
        let s = self.scale;
        let best = m.found.first().cloned();
        if best.is_none() {
            self.glyph(c, '\u{e721}', view.x + view.w / 2.0, view.y + 150.0 * s, 34.0, t.muted.alpha(0.6));
            self.say(c, "Nothing found", view.x + view.w / 2.0, view.y + 192.0 * s, 14.0, 400, quiet(t), view.w, Side::Middle);
            m.view_tall = (view.h / s).max(80.0);
            return;
        }
        let best = best.unwrap();
        let i = 0;
        let best_h = (100.0_f32).max(16.0 + m.actions.len() as f32 * 30.0) * s;
        let best_rect = Rect::new(view.x, view.y + 4.0 * s, view.w, best_h);
        let on = m.chosen == 0 && m.foot_at < 0 && m.rows.is_none();
        c.round(best_rect, 11.0 * s, t.text.alpha(0.04));
        if on {
            c.round_between(best_rect, 11.0 * s, t.accent.alpha(0.24), t.accent2.alpha(0.15));
            c.outline(best_rect, 11.0 * s, 1.0, t.accent.alpha(0.3));
        }
        let acts_w = if view.w >= 420.0 * s { 172.0 * s } else { (view.w * 0.42).min(172.0 * s).max(90.0 * s) };
        let acts_x = best_rect.x + best_rect.w - acts_w - 8.0 * s;
        let icon_size = if view.w >= 380.0 * s { 60.0 * s } else { 44.0 * s };
        let icon = Rect::new(best_rect.x + 18.0 * s, best_rect.y + (best_rect.h - icon_size) / 2.0, icon_size, icon_size);
        self.draw_start_icon(c, m, &best, icon, t, until, waiting);
        let text_x = icon.x + icon_size + 16.0 * s;
        let text_w = (acts_x - text_x - 12.0 * s).max(10.0);
        let name = self.item_name(&best);
        if (m.best_room - text_w).abs() > 1.0 || m.best_name != name {
            m.best_room = text_w;
            m.best_name = name.clone();
            m.best_split = desktop::two_lines(&name, 18.0 * s, text_w);
        }
        let (one, two) = m.best_split.clone();
        let mut parts: Vec<(String, f32, i32, Colour)> = Vec::new();
        parts.push((one, 18.0, 600, t.text));
        if !two.is_empty() {
            parts.push((two, 18.0, 600, t.text));
        }
        let note = self.item_note(&best, true, &m.query);
        if !note.is_empty() {
            parts.push((note, 12.0, 400, quiet(t)));
        }
        let heights: Vec<f32> = parts.iter().map(|(text, size, weight, _)| self.words.get(text, *size * s, *weight).h as f32).collect();
        let total: f32 = heights.iter().map(|h| *h).sum::<f32>() + parts.len().saturating_sub(1) as f32 * 4.0 * s;
        let mut py = best_rect.y + (best_rect.h - total) / 2.0;
        for ((text, size, weight, colour), h) in parts.iter().zip(heights.iter()) {
            self.say(c, text, text_x, py + *h / 2.0, *size, *weight, *colour, text_w, Side::Left);
            py += *h + 4.0 * s;
        }
        hits.push((best_rect, Do::App(i)));
        let actions = m.actions.clone();
        let col_h = actions.len() as f32 * 30.0 * s;
        let ay = best_rect.y + (best_rect.h - col_h) / 2.0;
        for (k, act) in actions.into_iter().enumerate() {
            let at = Rect::new(acts_x, ay + k as f32 * 30.0 * s, acts_w, 30.0 * s);
            let on = m.chosen == 0 && m.act == k && m.foot_at < 0 && m.rows.is_none();
            let over = self.over(&at);
            if on {
                c.round_between(at, 8.0 * s, t.accent.alpha(0.28), t.accent2.alpha(0.14));
                c.outline(at, 8.0 * s, 1.0, t.accent.alpha(0.25));
            } else if over {
                c.round(at, 8.0 * s, t.text.alpha(0.08));
            }
            self.glyph(c, act.sign, at.x + 18.0 * s, at.y + 15.0 * s, 15.0, if on { strong(t) } else { t.text });
            self.say(c, &act.text, at.x + 36.0 * s, at.y + 15.0 * s, 13.0, 400, t.text, at.w - 44.0 * s, Side::Left);
            let ci = m.clicks.len();
            m.clicks.push(act.click);
            hits.push((at, Do::Start(ci)));
        }
        let rest_y = best_rect.y + best_rect.h + 8.0 * s;
        m.view_tall = ((view.y + view.h - rest_y) / s).max(80.0);
        let lines = m.lines.clone();
        let mut y = rest_y;
        let bottom = view.y + view.h;
        for (at_line, line) in lines.iter().enumerate().skip(m.first) {
            let tall = line.tall() * s;
            // No heading with nothing under it
            let after = if matches!(line, Line::Label(..)) { lines.get(at_line + 1).map_or(0.0, |l| l.tall() * s) } else { 0.0 };
            if y + tall + after > bottom + 0.5 && at_line > m.first {
                break;
            }
            match line {
                Line::Label(name, _) => {
                    self.say(c, name, view.x + 8.0 * s, y + 16.0 * s, 12.0, 600, quiet(t), view.w - 16.0 * s, Side::Left);
                    y += tall;
                }
                Line::One(i) => {
                    let i = *i;
                    let at = Rect::new(view.x, y, view.w, tall);
                    if let Some(item) = m.found.get(i).cloned() {
                        let on = m.chosen == i && m.foot_at < 0 && m.rows.is_none();
                        self.draw_line(c, m, &item, at, on, t, until, waiting, tip);
                        hits.push((at, Do::App(i)));
                    }
                    y += tall;
                }
                _ => y += tall,
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_folder(&mut self, c: &mut Canvas, m: &mut StartMenu, t: &Theme, view: Rect, tip: &mut Option<(Rect, String)>, hits: &mut Hits, until: Instant, waiting: &mut bool) {
        let s = self.scale;
        c.round(view, 14.0 * s, t.raised.alpha(0.72));
        let close = m.clicks.len();
        m.clicks.push(Click::CloseFolder);
        hits.push((view, Do::Start(close)));

        let rows = m.lines.len();
        let ideal = (56.0 + rows as f32 * TILE + 10.0) * s;
        let dlg_w = (428.0 * s).min(view.w - 12.0 * s).max(180.0 * s);
        let dlg_h = ideal.min(view.h - 12.0 * s).max(110.0 * s);
        let dlg = Rect::new(view.x + (view.w - dlg_w) / 2.0, view.y + (view.h - dlg_h) / 2.0, dlg_w, dlg_h);
        c.shadow(dlg, 18.0 * s, 12.0 * s);
        c.round(dlg, 18.0 * s, mix(t.raised, t.text, 0.05).alpha(1.0));
        c.outline(dlg, 18.0 * s, 1.0, t.text.alpha(0.14));
        let panel = m.clicks.len();
        m.clicks.push(Click::Background);
        hits.push((dlg, Do::Start(panel)));

        let td = Rect::new(dlg.x + 12.0 * s, dlg.y + 10.0 * s, dlg.w - 24.0 * s, 34.0 * s);
        let editing = m.editing.as_ref().is_some_and(|(id, _)| id.eq_ignore_ascii_case(&m.folder));
        c.round(td, 9.0 * s, t.text.alpha(if editing { 0.08 } else { 0.0 }));
        let title = if editing {
            m.editing.as_ref().map_or(String::new(), |(_, text)| text.clone())
        } else {
            m.folder.trim_start_matches('/').to_string()
        };
        let title_w = self.say(c, &title, td.x + 8.0 * s, td.y + td.h / 2.0, 15.0, 600, t.text, td.w - 16.0 * s, Side::Left);
        if editing {
            c.round(Rect::new(td.x + 8.0 * s + title_w + 2.0 * s, td.y + 8.0 * s, 1.5 * s, 18.0 * s), 0.0, strong(t));
        }
        let title_click = m.clicks.len();
        m.clicks.push(Click::StartEdit);
        hits.push((td, Do::Start(title_click)));

        let gx = dlg.x + 10.0 * s;
        let gy = dlg.y + 52.0 * s;
        let gw = dlg.w - 20.0 * s;
        let gh = (dlg.h - 52.0 * s - 6.0 * s).max(20.0 * s);
        let cell = gw / FOLDER_ACROSS as f32;
        self.ensure_split(m, cell - 8.0 * s);
        m.view_tall = (gh / s).max(80.0);
        let lines = m.lines.clone();
        let row_h = TILE * s;
        let bottom = gy + gh;
        let mut y = gy;
        let mut grid_done = false;
        for (line_idx, line) in lines.iter().enumerate().skip(m.first) {
            let tall = row_h;
            if y + tall > bottom + 0.5 && line_idx > m.first {
                break;
            }
            if let Line::Apps(range) = line {
                let original: Vec<String> = m.found.iter().map(|it| it.app.path.clone()).collect();
                if !grid_done {
                    let origin_y = y - line_idx as f32 * row_h;
                    let within = m.folder.clone();
                    m.grid.push(GridInfo {
                        within,
                        origin: (gx, origin_y),
                        cell: (cell, row_h),
                        across: FOLDER_ACROSS,
                        ids: original.clone(),
                        rect: Rect::new(gx, origin_y, gw, rows as f32 * row_h),
                    });
                    grid_done = true;
                }
                let drag_order = m.drag.as_ref().filter(|d| d.within.eq_ignore_ascii_case(&m.folder)).map(|d| d.order.clone());
                let mut cell_x = gx;
                for pos in range.clone() {
                    let wanted_id = drag_order.as_ref().and_then(|o| o.get(pos)).cloned();
                    let found_i = match wanted_id {
                        Some(id) => m.found.iter().position(|it| it.app.path.eq_ignore_ascii_case(&id)),
                        None => Some(pos),
                    };
                    let at = Rect::new(cell_x, y, cell, tall);
                    if let Some(i) = found_i {
                        if let Some(item) = m.found.get(i).cloned() {
                            let on = m.chosen == pos && m.foot_at < 0 && m.rows.is_none() && m.drag.is_none();
                            let dim = m.drag.is_some() && m.drag.as_ref().is_some_and(|d| d.id.eq_ignore_ascii_case(&item.app.path));
                            if !dim {
                                self.draw_tile(c, m, &item, i, at, on, t, until, waiting, tip);
                            }
                            hits.push((at, Do::App(i)));
                        }
                    }
                    cell_x += cell;
                }
            }
            y += tall;
        }
    }

    /// Says a name in full by what it belongs to, after a moment, so that it doesn't flicker along with the
    /// pointer. `r` is the popup it has to stay in.
    pub fn tell_name(&mut self, c: &mut Canvas, r: &Rect, tip: Option<(Rect, String)>, t: &Theme) {
        let s = self.scale;
        match (tip, &mut self.resting_on) {
            (None, was) => *was = None,
            (Some((at, name)), Some(was)) if was.0 == name => {
                if was.1.elapsed() >= TIP {
                    was.2 = true;
                    let ink = self.words.within(&name, 12.5 * s, 400, r.w - 40.0 * s);
                    let (lw, lh) = (ink.w as f32 + 22.0 * s, 28.0 * s);
                    // Under it, or over it at the end
                    let y = if at.y + at.h + lh + 4.0 * s > r.y + r.h { at.y - lh - 2.0 * s } else { at.y + at.h - 2.0 * s };
                    let from = r.x + 8.0 * s;
                    let l = Rect::new((at.x + at.w / 2.0 - lw / 2.0).clamp(from, (r.x + r.w - lw - 8.0 * s).max(from)), y, lw, lh);
                    self.tip(c, l, &ink, t);
                }
            }
            (Some((_, name)), was) => *was = Some((name, Instant::now(), false)),
        }
    }

    /// One of the signs in the font Windows has for them
    pub fn glyph(&mut self, c: &mut Canvas, sign: char, x: f32, y: f32, size: f32, ink: Colour) {
        let p = self.words.get(&sign.to_string(), size * self.scale, desktop::SIGNS);
        c.ink(&p, x - p.w as f32 / 2.0, y - p.h as f32 / 2.0, ink);
    }
}

fn update_drag(m: &mut StartMenu, pointer: (f32, f32), scale: f32) -> bool {
    let within = m.drag.as_ref().map(|d| d.within.clone()).unwrap_or_default();
    let Some(grid) = m.grid.iter().find(|g| g.within.eq_ignore_ascii_case(&within)).cloned() else { return false };
    let Some(drag) = m.drag.as_mut() else { return false };
    let before = (drag.onto.clone(), drag.order.clone(), drag.out);
    let x = pointer.0 - grid.origin.0;
    let y = pointer.1 - grid.origin.1;
    let cell_w = grid.cell.0.max(1.0);
    let cell_h = grid.cell.1.max(1.0);
    let out = !drag.within.is_empty()
        && (pointer.0 < grid.rect.x - 20.0 * scale
            || pointer.1 < grid.rect.y - 40.0 * scale
            || pointer.0 > grid.rect.x + grid.rect.w + 20.0 * scale
            || pointer.1 > grid.rect.y + grid.rect.h + 30.0 * scale);
    if out {
        drag.out = true;
        drag.onto.clear();
        drag.order = drag.ids.clone();
    } else {
        drag.out = false;
        let col = ((x / cell_w).floor() as isize).clamp(0, grid.across as isize - 1) as usize;
        let row = (y / cell_h).floor().max(0.0) as usize;
        let index = row * grid.across + col;
        let target = grid.ids.get(index).cloned();
        let beside = x - (col as f32 + 0.5) * cell_w;
        let odd = target.as_ref().is_some_and(|t| !t.eq_ignore_ascii_case(&drag.id));
        if odd && drag.within.is_empty() && !drag.id.starts_with('/') && beside.abs() < cell_w * 0.27 {
            drag.onto = target.unwrap_or_default();
        } else {
            drag.onto.clear();
            if !target.as_ref().is_some_and(|t| t.eq_ignore_ascii_case(&drag.id)) {
                let mut others: Vec<String> = grid.ids.iter().filter(|v| !v.eq_ignore_ascii_case(&drag.id)).cloned().collect();
                if let Some(t) = target.as_ref() {
                    let pos = grid.ids.iter().position(|v| v.eq_ignore_ascii_case(t)).unwrap_or(0);
                    let before_count = grid.ids[..pos].iter().filter(|v| !v.eq_ignore_ascii_case(&drag.id)).count();
                    let insert = (before_count + if beside > 0.0 { 1 } else { 0 }).min(others.len());
                    others.insert(insert, drag.id.clone());
                } else {
                    others.push(drag.id.clone());
                }
                drag.order = others;
            }
        }
    }
    (drag.onto.clone(), drag.order.clone(), drag.out) != before
}

// ---- The Windows key ----

/// The thread that listens for it, or 0
static LISTENING: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicBool = AtomicBool::new(false);
/// Nothing else was pressed since
static ALONE: AtomicBool = AtomicBool::new(false);

/// Whether the Windows key opens this menu. It has a thread of its own, so that keys never wait for the dock
/// to draw. It goes before anything else, as a game that takes all of the processor would else wait for its own keys.
pub fn listen_for_key(yes: bool) {
    let now = LISTENING.load(Ordering::Relaxed);
    if yes == (now != 0) {
        return;
    }
    if !yes {
        LISTENING.store(0, Ordering::Relaxed);
        let _ = unsafe { PostThreadMessageW(now, WM_QUIT, WPARAM(0), LPARAM(0)) };
        return;
    }
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let mut m = MSG::default();
        // So that it can be sent messages before anyone knows its number
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_win), None, 0);
        let _ = tell.send(if hook.is_ok() { GetCurrentThreadId() } else { 0 });
        if let Ok(hook) = hook {
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {}
            let _ = UnhookWindowsHookEx(hook);
        }
    });
    HELD.store(false, Ordering::Relaxed);
    ALONE.store(false, Ordering::Relaxed);
    LISTENING.store(told.recv().unwrap_or(0), Ordering::Relaxed);
}

unsafe extern "system" fn on_win(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if code == 0 && k.dwExtraInfo != taskbar::OWN {
            let key = VIRTUAL_KEY(k.vkCode as u16);
            let win = key == VK_LWIN || key == VK_RWIN;
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if win && down {
                // Let go of on the lock screen, it wasn't heard, but then Windows says it is up
                if !HELD.swap(true, Ordering::Relaxed) || GetAsyncKeyState(key.0 as i32) >= 0 {
                    let with = [VK_CONTROL, VK_MENU, VK_SHIFT].into_iter().any(|v| GetAsyncKeyState(v.0 as i32) < 0);
                    ALONE.store(!with, Ordering::Relaxed);
                }
            } else if down {
                ALONE.store(false, Ordering::Relaxed);
            } else if win {
                HELD.store(false, Ordering::Relaxed);
                if ALONE.swap(false, Ordering::Relaxed)
                    && let Ok(h) = FindWindowW(w!("lowdock"), None)
                    && PostMessageW(Some(h), TOLD, WPARAM(3), LPARAM(0)).is_ok()
                {
                    // Windows opens its own Start unless another key was pressed meanwhile, so one that does
                    // nothing is, and then this one goes up after it
                    let press = |k: VIRTUAL_KEY, up: bool| INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, dwExtraInfo: taskbar::OWN, ..Default::default() } },
                    };
                    let none = VIRTUAL_KEY(0xe8);
                    let mut up = press(key, true);
                    up.Anonymous.ki.dwFlags |= KEYEVENTF_EXTENDEDKEY;
                    if SendInput(&[press(none, false), press(none, true), up], size_of::<INPUT>() as i32) == 3 {
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four pinned, then ten more
    fn some() -> Vec<Line> {
        [grid("Pinned", "", 0..4, ACROSS), grid("Used most", "", 4..4, ACROSS), grid("Recently added", "", 4..14, ACROSS)].concat()
    }

    fn grid(name: &str, side: &str, r: Range<usize>, across: usize) -> Vec<Line> {
        if r.is_empty() {
            return Vec::new();
        }
        let rows = r.clone().step_by(across).map(|i| i..(i + across).min(r.end)).map(Line::Apps);
        std::iter::once(Line::Label(name.into(), side.into())).chain(rows).collect()
    }

    #[test]
    fn moves_through_the_apps() {
        let l = some();
        assert_eq!(l, [Line::Label("Pinned".into(), String::new()), Line::Apps(0..4), Line::Label("Recently added".into(), String::new()), Line::Apps(4..9), Line::Apps(9..14)]);
        assert_eq!(beside(&l, 2, 1), 6);
        assert_eq!(beside(&l, 8, -1), 3); // there are only four above
        assert_eq!(beside(&l, 1, -1), 1);
        assert_eq!(beside(&l, 8, 1), 13);
        assert_eq!(beside(&l, 12, 1), 12);
        assert_eq!(beside(&[], 0, 1), 0);
    }

    #[test]
    fn finds_the_letters() {
        let l = letters(["7-Zip", "Access", "atlas", "Brave"].into_iter());
        assert_eq!(l, [("#".to_string(), 0), ("A".into(), 1), ("B".into(), 3)]);
        assert!(letters([].into_iter()).is_empty());
    }

    #[test]
    fn puts_every_app_under_its_letter() {
        let names = ["7-Zip", "Audacity", "Aseprite", "Brave"];
        let (lines, at) = by_letter(letters(names.into_iter()), names.len());
        assert_eq!(lines.iter().map(Line::holds).filter(|r| !r.is_empty()).count(), 4);
        assert_eq!(at, [("#".to_string(), 0), ("A".to_string(), 2), ("B".to_string(), 5)]);
        // Down goes over the headings
        assert_eq!((beside(&lines, 0, 1), beside(&lines, 2, 1), beside(&lines, 3, -1)), (1, 3, 2));
    }

    #[test]
    fn moves_between_two_columns() {
        let l = [grid("Pinned", "", 0..7, ACROSS), grid("Recommended", "", 7..12, 2)].concat();
        assert_eq!(l[4..], [Line::Apps(7..9), Line::Apps(9..11), Line::Apps(11..12)]);
        assert_eq!(beside(&l, 6, 1), 8);
        assert_eq!(beside(&l, 10, 1), 11);
        assert_eq!(since(Duration::from_secs(3 * 86400)), "New, 3 days ago");
    }

    #[test]
    fn keeps_the_chosen_one_in_sight() {
        let l: Vec<Line> = std::iter::once(Line::Label("All".into(), String::new())).chain((0..126).map(Line::One)).collect();
        assert_eq!(in_sight(&l, 0, 0, 464.0), 0);
        let end = in_sight(&l, 0, 125, 464.0);
        assert_eq!(end, lowest(&l, 464.0));
        assert!(l[end..].iter().map(Line::tall).sum::<f32>() <= 464.0);
        assert_eq!(in_sight(&l, end, 0, 464.0), 0);
        assert_eq!(lowest(&some()[..2], 464.0), 0);
    }

    #[test]
    fn names_folders_apart() {
        let all = ["/Games".to_string(), "/Games 2".to_string()];
        assert_eq!(free_name(&all[..1], "Games"), "Games 2");
        assert_eq!(free_name(&all, "Games"), "Games 3");
        assert_eq!(free_name(&all, "Folder"), "Folder");
    }
}
