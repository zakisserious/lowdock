//! The Start menu: every app, a search, and the ways to end the day. It is a popup of the dock's, so it looks
//! like the rest and isn't there at all while it's closed.

use super::*;
use crate::{
    apps::{self, Group},
    canvas::{Canvas, Rect},
    config::Theme,
    view::{Do, Hits, Side},
};
use std::{ops::Range, sync::atomic::AtomicU32};
use windows::Win32::System::Threading::GetCurrentThreadId;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Pinned,
    All,
    Of(Group),
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Page::Pinned => "Pinned",
            Page::All => "All apps",
            Page::Of(g) => g.name(),
        }
    }

    fn glyph(self) -> char {
        match self {
            Page::Pinned => '\u{e718}',
            Page::All => '\u{e8fd}',
            Page::Of(g) => g.glyph(),
        }
    }
}

pub struct StartMenu {
    pub query: String,
    pub found: Vec<Item>,
    page: Page,
    /// Those that have anything in them
    pages: Vec<Page>,
    lines: Vec<Line>,
    chosen: usize,
    /// Whether to show that, which isn't so until the pointer or a key picks one
    picked: bool,
    /// The line at the top
    first: usize,
    /// With each of those found: its name on two lines in the grid, and what is under it
    split: Vec<(String, String)>,
    notes: Vec<String>,
    /// To jump to in the list of all, and at which line each starts
    letters: Vec<(String, usize)>,
}

/// How long the pointer rests before the full name shows
pub const TIP: Duration = Duration::from_millis(350);

/// Pictures of all apps, only while it is open
pub type Pictures = HashMap<String, Rc<Picture>>;

/// Folders beside the apps, as Windows and Plasma have them
const PLACES: [(&str, char, &str); 3] = [("Documents", '\u{e8a5}', "shell:Personal"), ("Downloads", '\u{e896}', "shell:Downloads"), ("Pictures", '\u{e91b}', "shell:My Pictures")];

const ACROSS: usize = 5;
/// Of the part that scrolls, before scaling
const TALL: f32 = 464.0;
/// Of the pages at the side
const SIDE: f32 = 178.0;
const WIDE: f32 = 714.0;
/// How large pictures are in the grid
const ICON: f32 = 40.0;

/// How large to keep them, for the sharpest screen there is
pub fn icon_size() -> usize {
    (ICON * desktop::screens().iter().fold(1.0, |most: f32, s| most.max(s.2))).ceil() as usize
}

#[derive(Clone, Debug, PartialEq)]
enum Line {
    /// With something at the other end
    Label(String, String),
    /// Side by side
    Apps(Range<usize>),
    /// Two beside each other, with something under each name
    Pair(Range<usize>),
    /// On a line of its own
    One(usize),
    /// The same, larger
    Best(usize),
}

impl Line {
    fn tall(&self) -> f32 {
        match self {
            Line::Label(..) => 32.0,
            Line::Apps(_) => 98.0,
            Line::Pair(_) => 52.0,
            Line::One(_) => 38.0,
            Line::Best(_) => 72.0,
        }
    }

    fn holds(&self) -> Range<usize> {
        match self {
            Line::Label(..) => 0..0,
            Line::Apps(r) | Line::Pair(r) => r.clone(),
            Line::One(i) | Line::Best(i) => *i..*i + 1,
        }
    }
}

/// Under a heading, in rows of so many
fn grid(name: &str, side: &str, r: Range<usize>, across: usize) -> Vec<Line> {
    if r.is_empty() {
        return Vec::new();
    }
    let rows = r.clone().step_by(across).map(|i| i..(i + across).min(r.end)).map(|r| if across == ACROSS { Line::Apps(r) } else { Line::Pair(r) });
    std::iter::once(Line::Label(name.into(), side.into())).chain(rows).collect()
}

/// The letters that names start with, and where each begins
fn letters<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for (i, name) in names.enumerate() {
        let letter = name.chars().next().filter(|c| c.is_alphabetic()).map_or("#".into(), |c| c.to_uppercase().to_string());
        if out.last().is_none_or(|l| l.0 != letter) {
            out.push((letter, i));
        }
    }
    out
}

/// How long ago something was added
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
fn lowest(lines: &[Line]) -> usize {
    let mut tall = 0.0;
    lines.iter().rposition(|l| {
        tall += l.tall();
        tall > TALL
    }).map_or(0, |i| i + 1)
}

/// Which line has to be at the top for the chosen one to be in sight
fn in_sight(lines: &[Line], first: usize, chosen: usize) -> usize {
    let Some(at) = lines.iter().position(|l| l.holds().contains(&chosen)) else { return first };
    // With the heading over it
    let top = if at > 0 && matches!(lines[at - 1], Line::Label(..)) { at - 1 } else { at };
    let mut first = first.min(top);
    while first < at && lines[first..=at].iter().map(Line::tall).sum::<f32>() > TALL {
        first += 1;
    }
    first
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
        self.start_icons = apps::load_icons();
        self.start_face = desktop::face().map(|p| p.fitted((30.0 * self.scale) as usize * 2));
        let mut m = StartMenu { query: String::new(), found: Vec::new(), page: Page::Pinned, pages: Vec::new(), lines: Vec::new(), chosen: 0, picked: false, first: 0, split: Vec::new(), notes: Vec::new(), letters: Vec::new() };
        self.fill(&mut m);
        self.popup = Popup::Start(Box::new(m));
        self.dirty = true;
    }

    fn fill(&mut self, m: &mut StartMenu) {
        (m.chosen, m.first, m.picked) = (0, 0, false);
        (m.split, m.notes, m.letters) = Default::default();
        if !m.query.trim().is_empty() {
            let own = std::mem::replace(&mut self.query, m.query.clone());
            m.found = self.found();
            self.query = own;
            m.picked = true;
            if !m.found.is_empty() {
                m.lines = vec![Line::Label("Best match".into(), String::new()), Line::Best(0)];
            }
            if m.found.len() > 1 {
                m.lines.push(Line::Label("More".into(), String::new()));
                m.lines.extend((1..m.found.len()).map(Line::One));
            }
            return;
        }
        let item = |a: &App| {
            let windows = self.windows.iter().filter(|w| desktop::same(&w.program, &a.program)).cloned().collect();
            Item { kind: Kind::App, app: a.clone(), windows, pinned: self.pins.iter().any(|p| desktop::same(&p.program, &a.program)) }
        };
        let mut all: Vec<(&App, Group)> = self.installed.iter().map(|a| (a, apps::group(a))).collect();
        // Names that start with a digit or a sign go first, together
        all.sort_by_key(|a| (a.0.name.chars().next().is_some_and(char::is_alphabetic), a.0.name.to_lowercase()));
        m.pages = [Page::Pinned, Page::All].into_iter().chain(Group::ALL.into_iter().filter(|g| all.iter().any(|a| a.1 == *g)).map(Page::Of)).collect();
        if !m.pages.contains(&m.page) {
            m.page = Page::Pinned;
        }
        if m.page != Page::Pinned {
            m.found = all.iter().filter(|a| m.page == Page::All || m.page == Page::Of(a.1)).map(|a| item(a.0)).collect();
            if m.page == Page::All {
                m.lines = (0..m.found.len()).map(Line::One).collect();
                m.letters = letters(m.found.iter().map(|i| i.app.name.as_str()));
            } else {
                let n = m.found.len();
                m.lines = grid(m.page.name(), &format!("{n} app{}", if n == 1 { "" } else { "s" }), 0..n, ACROSS);
                self.split_names(m);
            }
            return;
        }
        let mut shown: Vec<&App> = self.pins.iter().collect();
        let pinned = shown.len();
        let new = |shown: &[&App], a: &App| !shown.iter().any(|s| desktop::same(&s.program, &a.program) || s.name.eq_ignore_ascii_case(&a.name));
        let mut often: Vec<(&App, u32)> = all.iter().filter_map(|a| self.used.get(&a.0.path).map(|n| (a.0, *n))).collect();
        often.sort_by_key(|a| u32::MAX - a.1);
        let mut notes = vec![String::new(); pinned];
        for (a, _) in often {
            if shown.len() < pinned + 3 && new(&shown, a) {
                shown.push(a);
                notes.push("Used often".to_string());
            }
        }
        let mut fresh: Vec<_> = all.iter().filter(|a| !search::beside_an_app(&a.0.name)).filter_map(|a| Some((std::fs::metadata(&a.0.path).ok()?.created().ok()?, a.0))).collect();
        fresh.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (at, a) in fresh {
            if shown.len() < pinned + 6 && new(&shown, a) {
                shown.push(a);
                notes.push(since(at.elapsed().unwrap_or_default()));
            }
        }
        m.lines = [grid("Pinned", "", 0..pinned, ACROSS), grid("Recommended", "", pinned..shown.len(), 2)].concat();
        m.found = shown.into_iter().map(item).collect();
        for (n, i) in notes.iter_mut().zip(&m.found) {
            if !i.windows.is_empty() {
                *n = "Open now".into();
            }
        }
        m.notes = notes;
        self.split_names(m);
    }

    fn split_names(&self, m: &mut StartMenu) {
        let cell = (WIDE - 36.0 - SIDE - 18.0) / ACROSS as f32 - 8.0;
        m.split = m.found.iter().map(|i| desktop::two_lines(&i.app.name, 12.0 * self.scale, cell * self.scale)).collect();
    }

    /// The one the pointer moves to is the one that Enter opens
    pub fn point_at_start(&mut self) {
        if let Some(i) = self.start_at_pointer()
            && let Popup::Start(m) = &mut self.popup
        {
            (m.chosen, m.picked) = (i, true);
        }
    }

    pub fn jump_in_start(&mut self, to: usize) {
        self.with_start(|_, m| m.first = to);
    }

    /// Another of the pages at the side
    pub fn show_page(&mut self, page: Page) {
        self.with_start(|d, m| {
            m.query.clear();
            m.page = page;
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
        if let Popup::Start(mut m) = std::mem::replace(&mut self.popup, Popup::None) {
            f(self, &mut m);
            self.popup = Popup::Start(m);
            self.dirty = true;
        }
    }

    /// The apps are known a moment after the dock starts, and files a moment after the menu opens
    pub fn refill_start(&mut self) {
        self.with_start(|d, m| {
            let was = (m.chosen, m.first, m.picked);
            d.fill(m);
            (m.chosen, m.first, m.picked) = (was.0.min(m.found.len().saturating_sub(1)), was.1.min(lowest(&m.lines)), was.2 || m.picked);
        });
    }

    pub fn start_typed(&mut self, c: char) {
        self.with_start(|d, m| {
            match c {
                '\u{8}' => drop(m.query.pop()),
                '\u{7f}' => m.query.clear(), // Ctrl+Backspace
                c if !c.is_control() && m.query.chars().count() < 200 => m.query.push(c),
                _ => return,
            }
            d.sure = None;
            d.want_files();
            d.fill(m);
        });
    }

    pub fn start_key(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let Popup::Start(m) = &mut self.popup else { return };
        let searching = !m.query.trim().is_empty();
        let listed = matches!(m.lines.last(), Some(Line::One(_)));
        let turn = |by: usize| {
            let at = m.pages.iter().position(|p| *p == m.page).unwrap_or(0);
            m.pages[(at + by) % m.pages.len().max(1)]
        };
        let all = &m.lines;
        let end = m.found.len().saturating_sub(1);
        if !m.picked && matches!(k, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_RETURN | VK_APPS) && !(listed && matches!(k, VK_LEFT | VK_RIGHT)) {
            // The first press only shows where it is
            m.picked = !m.found.is_empty();
            m.first = in_sight(&m.lines, m.first, m.chosen);
            return;
        }
        m.chosen = match k {
            // Sideways, or with Tab, to the page before or after
            VK_TAB | VK_LEFT | VK_RIGHT if !searching && !m.pages.is_empty() && (listed || k == VK_TAB) => {
                let page = turn(if k == VK_LEFT || k == VK_TAB && shift { m.pages.len() - 1 } else { 1 });
                return self.show_page(page);
            }
            VK_LEFT => m.chosen.saturating_sub(1),
            VK_RIGHT => (m.chosen + 1).min(end),
            VK_TAB if shift => m.chosen.checked_sub(1).unwrap_or(end),
            VK_TAB => if m.chosen < end { m.chosen + 1 } else { 0 },
            VK_UP => beside(all, m.chosen, -1),
            VK_DOWN => beside(all, m.chosen, 1),
            VK_PRIOR => (0..4).fold(m.chosen, |c, _| beside(all, c, -1)),
            VK_NEXT => (0..4).fold(m.chosen, |c, _| beside(all, c, 1)),
            VK_HOME => 0,
            VK_END => end,
            VK_RETURN => {
                let i = m.chosen;
                return self.run_from_start(i, shift);
            }
            VK_APPS => {
                let i = m.chosen;
                return self.menu_from_start(i);
            }
            VK_ESCAPE if !m.query.is_empty() => {
                m.query.clear();
                return self.refill_start();
            }
            VK_ESCAPE => return self.leave(),
            _ => return,
        };
        m.first = in_sight(all, m.first, m.chosen);
        m.picked = true;
        self.sure = None;
    }

    pub fn start_scrolled(&mut self, by: isize) {
        if let Popup::Start(m) = &mut self.popup {
            let last = lowest(&m.lines);
            m.first = m.first.saturating_add_signed(by).min(last);
            self.dirty = true;
        }
    }

    /// Does what the dock would with one of them, by having it on the dock for that long
    pub fn run_from_start(&mut self, i: usize, new: bool) {
        let Popup::Start(m) = &self.popup else { return };
        let Some(item) = m.found.get(i).cloned() else { return };
        let query = std::mem::replace(&mut self.query, m.query.clone());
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
    }

    /// What goes with a name in a list, and what is behind it in full
    fn about(&self, item: &Item, searching: bool) -> (String, Option<String>) {
        match &item.kind {
            Kind::App if !item.windows.is_empty() => ("Open now".into(), None),
            Kind::App => (if searching { "App" } else { "" }.into(), None),
            Kind::File => (item.app.path.rsplit('\\').nth(1).unwrap_or("File").into(), Some(item.app.path.clone())),
            Kind::Web(_) => ("Web".into(), None),
            Kind::Setting(_) => ("Setting".into(), None),
            _ => Default::default(),
        }
    }

    pub fn draw_start(&mut self, c: &mut Canvas, m: &StartMenu, foot: f32, t: &Theme, hits: &mut Hits) -> Rect {
        let s = self.scale;
        let middle = self.row_left() + self.row() / 2.0;
        let r = self.popup_at(WIDE * s, (TALL + 134.0) * s, foot, middle);
        self.slab(c, r, 18.0, t.raised, 0.86, 0.985);
        let (x, w) = (r.x + 18.0 * s, r.w - 36.0 * s);
        // The full name of what is under the pointer or chosen, if it doesn't show already
        let mut tip: Option<(Rect, String)> = None;

        // What to look for
        let searching = !m.query.trim().is_empty();
        let field = Rect::new(x, r.y + 16.0 * s, w, 40.0 * s);
        c.round(field, 20.0 * s, t.text.alpha(0.07));
        c.outline(field, 20.0 * s, if searching { 1.5 * s } else { 1.0 }, if searching { t.accent.alpha(0.8) } else { t.text.alpha(0.12) });
        self.glyph(c, '\u{e721}', field.x + 22.0 * s, field.y + 20.0 * s, 15.0, if searching { t.accent } else { t.muted });
        let (hint, mid) = (m.query.is_empty(), field.y + 20.0 * s);
        let from = field.x + 42.0 * s;
        let words = if hint { "Search apps, files and the web" } else { m.query.as_str() };
        let wide = self.say(c, words, from, mid, 14.5, 400, if hint { t.muted } else { t.text }, w - 66.0 * s, Side::Left);
        c.round(Rect::new(if hint { from - 3.0 * s } else { from + wide + 2.0 * s }, mid - 9.0 * s, 1.5 * s, 18.0 * s), 0.0, t.accent);

        // Pictures are looked up a few at a time, so that it opens at once
        let until = Instant::now() + Duration::from_millis(12);
        let all = &m.lines;
        let top = r.y + 70.0 * s;
        let end = top + TALL * s;
        let (left, across) = (x, w);

        // The pages at the side, then folders
        let mut y = top;
        let rows = m.pages.iter().map(|p| (p.name(), p.glyph(), Do::Page(*p), *p == m.page && !searching));
        let places = PLACES.iter().enumerate().map(|(i, p)| (p.0, p.1, Do::Place(i), false));
        for (i, (name, glyph, what, on)) in rows.chain(places).enumerate() {
            if i == m.pages.len() {
                c.round(Rect::new(x + 10.0 * s, y + 6.0 * s, (SIDE - 20.0) * s, s.max(1.0)), 0.0, t.text.alpha(0.09));
                y += 13.0 * s;
            }
            let at = Rect::new(x, y, SIDE * s, 34.0 * s);
            let over = self.over(&at);
            if on {
                c.round(at, 9.0 * s, t.accent.alpha(0.17));
                c.round(Rect::new(at.x, at.y + 9.0 * s, 3.0 * s, 16.0 * s), 1.5 * s, t.accent);
            } else if over {
                c.round(at, 9.0 * s, t.text.alpha(0.06));
            }
            self.glyph(c, glyph, at.x + 22.0 * s, at.y + 17.0 * s, 16.0, if on { t.accent } else { t.text.alpha(if over { 1.0 } else { 0.8 }) });
            self.say(c, name, at.x + 43.0 * s, at.y + 17.0 * s, 13.0, if on { 600 } else { 400 }, t.text.alpha(if on || over { 1.0 } else { 0.85 }), at.w - 48.0 * s, Side::Left);
            hits.push((at, what));
            y += 35.0 * s;
        }

        let rail = if m.letters.len() > 1 { 24.0 } else { 0.0 };
        let (x, w) = (x + (SIDE + 18.0) * s, w - (SIDE + 18.0 + rail) * s);
        c.round(Rect::new(x - 9.0 * s, top, s.max(1.0), TALL * s), 0.0, t.text.alpha(0.07));
        if m.found.is_empty() {
            let (glyph, what) = if searching { ('\u{e721}', "Nothing found") } else { ('\u{e823}', "Looking for your apps\u{2026}") };
            self.glyph(c, glyph, x + w / 2.0, top + 150.0 * s, 34.0, t.muted.alpha(0.6));
            self.say(c, what, x + w / 2.0, top + 192.0 * s, 14.0, 400, t.muted, w, Side::Middle);
        }
        let mut y = top;
        let mut waiting = false;
        for (n, line) in all.iter().enumerate().skip(m.first) {
            let tall = line.tall() * s;
            // A heading isn't left on its own at the end
            let after = if matches!(line, Line::Label(..)) { all.get(n + 1).map_or(0.0, Line::tall) * s } else { 0.0 };
            if y + tall + after > end + 0.5 {
                break;
            }
            for i in line.holds() {
                let (item, picked) = (&m.found[i], m.picked && i == m.chosen);
                let k = (i - line.holds().start) as f32;
                let cell = match line {
                    Line::Apps(_) => w / ACROSS as f32,
                    Line::Pair(_) => w / 2.0,
                    _ => w,
                };
                let at = Rect::new(x + k * cell, y, cell, tall);
                self.back(c, &at, picked, t);
                let (kind, whole) = self.about(item, searching);
                let sure = matches!(&item.kind, Kind::Do(n) if self.sure == Some(*n));
                let name = if let (Kind::Do(n), true) = (&item.kind, sure) { format!("Press Enter again to {}", search::ACTIONS[*n].0.to_lowercase()) } else { item.app.name.clone() };
                let mut cut = false;
                match line {
                    Line::Apps(_) => {
                        let size = ICON * s;
                        waiting |= !self.start_icon(c, item, Rect::new(at.x + (cell - size) / 2.0, y + 11.0 * s, size, size), t, until);
                        if !item.windows.is_empty() {
                            c.round(Rect::new(at.x + (cell - 14.0 * s) / 2.0, y + 57.0 * s, 14.0 * s, 3.0 * s), 1.5 * s, t.accent);
                        }
                        // Two lines, so that few names have to be cut short
                        let room = cell - 8.0 * s;
                        let (one, two) = m.split.get(i).cloned().unwrap_or((name.clone(), String::new()));
                        cut = self.words.get(&two, 12.0 * s, 400).w as f32 > room || two.is_empty() && self.words.get(&one, 12.0 * s, 400).w as f32 > room;
                        self.say(c, &one, at.x + cell / 2.0, y + 71.0 * s, 12.0, 400, t.text, room, Side::Middle);
                        self.say(c, &two, at.x + cell / 2.0, y + 86.0 * s, 12.0, 400, t.text, room, Side::Middle);
                    }
                    Line::Label(..) => {}
                    _ => {
                        let best = matches!(line, Line::Best(_));
                        let (size, big) = if best { (44.0, 16.0) } else if matches!(line, Line::Pair(_)) { (32.0, 13.0) } else { (26.0, 13.5) };
                        waiting |= !self.start_icon(c, item, Rect::new(at.x + 12.0 * s, y + tall / 2.0 - size / 2.0 * s, size * s, size * s), t, until);
                        let from = at.x + (24.0 + size) * s;
                        let under = match line {
                            Line::Pair(_) => m.notes.get(i).cloned().unwrap_or_default(),
                            Line::Best(_) => if item.kind == Kind::File { item.app.path.clone() } else { kind.clone() },
                            _ => String::new(),
                        };
                        let tag = if under.is_empty() && !kind.is_empty() { self.words.within(&kind, 11.5 * s, 400, 130.0 * s) } else { self.words.get("", 11.5 * s, 400) };
                        let room = at.x + at.w - from - if under.is_empty() && !kind.is_empty() { tag.w as f32 + 26.0 * s } else { 10.0 * s };
                        let mid = y + tall / 2.0;
                        let up = if under.is_empty() { 0.0 } else if best { 10.0 } else { 8.0 };
                        cut |= self.words.get(&name, big * s, if best { 600 } else { 400 }).w as f32 > room;
                        self.say(c, &name, from, mid - up * s, big, if best { 600 } else { 400 }, t.text, room, Side::Left);
                        if !under.is_empty() {
                            self.say(c, &under, from, mid + (up + 1.0) * s, if best { 12.0 } else { 11.5 }, 400, t.muted, room, Side::Left);
                        } else if !kind.is_empty() {
                            c.ink(&tag, at.x + at.w - tag.w as f32 - 14.0 * s, mid - tag.h as f32 / 2.0, t.muted);
                        }
                    }
                }
                if self.over(&at) || picked && !self.over_popup {
                    tip = whole.or(cut.then_some(name)).map(|n| (at, n));
                }
                hits.push((at, Do::App(i)));
            }
            if let Line::Label(name, side) = line {
                self.say(c, name, x + 8.0 * s, y + 16.0 * s, 13.0, 600, t.text.alpha(0.9), w, Side::Left);
                let ink = self.words.get(side, 12.0 * s, 400);
                c.ink(&ink, x + w - ink.w as f32 - 10.0 * s, y + 16.0 * s - ink.h as f32 / 2.0, t.muted);
            }
            y += tall;
        }
        let last = lowest(all);
        if rail > 0.0 {
            // The letters, to jump to
            let step = (TALL / m.letters.len() as f32).min(19.0) * s;
            let now = m.letters.iter().rposition(|l| l.1 <= m.first).unwrap_or(0);
            for (i, (letter, to)) in m.letters.iter().enumerate() {
                let at = Rect::new(r.x + r.w - 34.0 * s, top + i as f32 * step, 24.0 * s, step);
                let on = self.over(&at);
                if on {
                    c.round(Rect::new(at.x + 2.0 * s, at.y + step / 2.0 - 9.0 * s, 20.0 * s, 18.0 * s), 6.0 * s, t.text.alpha(0.12));
                }
                self.say(c, letter, at.x + 12.0 * s, at.y + step / 2.0, 11.0, if i == now { 700 } else { 400 }, if i == now { t.accent } else if on { t.text } else { t.muted }, 24.0 * s, Side::Middle);
                hits.push((at, Do::Letter((*to).min(last))));
            }
        } else if last > 0 {
            // How far down it is
            let (track, size) = (TALL * s, (TALL * s * TALL / all.iter().map(Line::tall).sum::<f32>()).max(24.0 * s));
            c.round(Rect::new(r.x + r.w - 9.0 * s, top + (track - size) * m.first.min(last) as f32 / last as f32, 3.0 * s, size), 1.5 * s, t.text.alpha(0.25));
        }

        // Who it is, and the ways out
        let (x, w) = (left, across);
        let y = end + 8.0 * s;
        c.round(Rect::new(r.x + s, y, r.w - 2.0 * s, s.max(1.0)), 0.0, t.text.alpha(0.08));
        let name = std::env::var("USERNAME").unwrap_or_default();
        let mid = y + (r.y + r.h - y) / 2.0;
        let face = Rect::new(x + 6.0 * s, mid - 15.0 * s, 30.0 * s, 30.0 * s);
        match &self.start_face {
            Some(p) => c.framed(p, face, 15.0 * s, 1.0),
            None => {
                c.round(face, 15.0 * s, t.accent.alpha(0.3));
                self.glyph(c, '\u{e77b}', face.x + 15.0 * s, mid, 14.0, t.text);
            }
        }
        let wide = self.say(c, &name, x + 46.0 * s, mid, 13.5, 600, t.text, 150.0 * s, Side::Left);
        if let Some(says) = self.updates.label() {
            let ink = self.words.get(&says, 12.0 * s, 600);
            let at = Rect::new(x + 60.0 * s + wide, mid - 13.0 * s, ink.w as f32 + 24.0 * s, 26.0 * s);
            c.round(at, 13.0 * s, t.accent.alpha(if self.over(&at) { 0.4 } else { 0.24 }));
            c.ink(&ink, at.x + 12.0 * s, mid - ink.h as f32 / 2.0, t.text);
            hits.push((at, Do::Update));
        }
        let mut right = x + w;
        for (n, name, glyph) in [(Some(4), "Shut down", '\u{e7e8}'), (Some(3), "Restart", '\u{e72c}'), (Some(1), "Sleep", '\u{e708}'), (Some(0), "Lock", '\u{e72e}'), (None, "Settings", '\u{e713}')] {
            let sure = n.is_some() && n == self.sure && !searching;
            let says = format!("{name}?");
            let wide = if sure { self.words.get(&says, 13.0 * s, 600).w as f32 + 50.0 * s } else { 38.0 * s };
            right -= wide;
            let at = Rect::new(right, mid - 17.0 * s, wide, 34.0 * s);
            let over = self.over(&at);
            if sure || over {
                c.round(at, 10.0 * s, if sure { t.badge.alpha(0.95) } else { t.text.alpha(0.1) });
            }
            let ink = if sure { Colour::hex(0x1d1d1f) } else { t.text.alpha(if over { 1.0 } else { 0.85 }) };
            self.glyph(c, glyph, at.x + 19.0 * s, mid, 16.0, ink);
            if sure {
                self.say(c, &says, at.x + 36.0 * s, mid, 13.0, 600, ink, wide, Side::Left);
            } else if over {
                tip = Some((at, name.into()));
            }
            hits.push((at, n.map_or(Do::PcSettings, Do::Power)));
            right -= 4.0 * s;
        }
        self.start_waits = waiting;

        self.tell_name(c, &r, tip, t);
        r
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

    fn back(&self, c: &mut Canvas, at: &Rect, chosen: bool, t: &Theme) {
        let r = at.grown(-2.0 * self.scale);
        if chosen {
            c.round(r, 10.0 * self.scale, t.text.alpha(0.1));
            c.outline(r, 10.0 * self.scale, 1.0, t.text.alpha(0.1));
        } else if self.over(at) {
            c.round(r, 10.0 * self.scale, t.text.alpha(0.07));
        }
    }

    /// Says whether it had the picture, or there is none
    fn start_icon(&mut self, c: &mut Canvas, item: &Item, at: Rect, t: &Theme, until: Instant) -> bool {
        match &item.kind {
            Kind::App if let Some(p) = self.start_icons.get(&item.app.path) => c.picture(p, at, 1.0),
            Kind::App | Kind::File => {
                if !self.has_picture(item) && Instant::now() > until {
                    c.round(at.grown(-3.0 * self.scale), 9.0 * self.scale, t.text.alpha(0.08));
                    return false;
                }
                match self.picture_of(item) {
                    Some(p) => c.picture(&p, at, 1.0),
                    None => c.round(at.grown(-3.0 * self.scale), 9.0 * self.scale, t.muted.alpha(0.5)),
                }
            }
            _ => self.sign(c, &item.kind, at, t),
        }
        true
    }
}

// ---- The Windows key ----

/// The thread that listens for it, or 0
static LISTENING: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicBool = AtomicBool::new(false);
/// Nothing else was pressed since
static ALONE: AtomicBool = AtomicBool::new(false);

/// Whether the Windows key opens this menu. It has a thread of its own, so that keys never wait for the dock
/// to draw, and it's off while anything is fullscreen, so games don't have anything between them and the keyboard.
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
    fn moves_between_two_columns() {
        let l = [grid("Pinned", "", 0..7, ACROSS), grid("Recommended", "", 7..12, 2)].concat();
        assert_eq!(l[4..], [Line::Pair(7..9), Line::Pair(9..11), Line::Pair(11..12)]);
        assert_eq!(beside(&l, 6, 1), 8);
        assert_eq!(beside(&l, 10, 1), 11);
        assert_eq!(since(Duration::from_secs(3 * 86400)), "New, 3 days ago");
    }

    #[test]
    fn keeps_the_chosen_one_in_sight() {
        let l: Vec<Line> = std::iter::once(Line::Label("All".into(), String::new())).chain((0..126).map(Line::One)).collect();
        assert_eq!(in_sight(&l, 0, 0), 0);
        let end = in_sight(&l, 0, 125);
        assert_eq!(end, lowest(&l));
        assert!(l[end..].iter().map(Line::tall).sum::<f32>() <= TALL);
        assert_eq!(in_sight(&l, end, 0), 0);
        assert_eq!(lowest(&some()[..2]), 0);
    }
}
