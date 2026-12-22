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
    /// The line at the top
    first: usize,
}

/// Pictures of all apps, only while it is open
pub type Pictures = HashMap<String, Rc<Picture>>;

/// Folders beside the apps, as Windows and Plasma have them
const PLACES: [(&str, char, &str); 3] = [("Documents", '\u{e8a5}', "shell:Personal"), ("Downloads", '\u{e896}', "shell:Downloads"), ("Pictures", '\u{e91b}', "shell:My Pictures")];

const ACROSS: usize = 5;
/// Of the part that scrolls, before scaling
const TALL: f32 = 462.0;
/// Of the pages at the side
const SIDE: f32 = 172.0;
/// How large pictures are in the grid
const ICON: f32 = 42.0;

/// How large to keep them, for the sharpest screen there is
pub fn icon_size() -> usize {
    (ICON * desktop::screens().iter().fold(1.0, |most: f32, s| most.max(s.2))).ceil() as usize
}

#[derive(Clone, Debug, PartialEq)]
enum Line {
    Label(String),
    /// Side by side
    Apps(Range<usize>),
    /// On a line of its own
    One(usize),
}

impl Line {
    fn tall(&self) -> f32 {
        match self {
            Line::Label(_) => 30.0,
            Line::Apps(_) => 92.0,
            Line::One(_) => 40.0,
        }
    }

    fn holds(&self) -> Range<usize> {
        match self {
            Line::Label(_) => 0..0,
            Line::Apps(r) => r.clone(),
            Line::One(i) => *i..*i + 1,
        }
    }
}

fn grid(name: &str, r: Range<usize>) -> Vec<Line> {
    if r.is_empty() {
        return Vec::new();
    }
    let rows = r.clone().step_by(ACROSS).map(|i| Line::Apps(i..(i + ACROSS).min(r.end)));
    std::iter::once(Line::Label(name.into())).chain(rows).collect()
}

/// One below another, under the letters they start with
fn by_letter<'a>(names: impl Iterator<Item = &'a str>) -> Vec<Line> {
    let mut out = Vec::new();
    let mut last = None;
    for (i, name) in names.enumerate() {
        let letter = name.chars().next().filter(|c| c.is_alphabetic()).map_or("#".into(), |c| c.to_uppercase().to_string());
        if last.as_ref() != Some(&letter) {
            out.push(Line::Label(letter.clone()));
            last = Some(letter);
        }
        out.push(Line::One(i));
    }
    out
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
    let top = if at > 0 && matches!(lines[at - 1], Line::Label(_)) { at - 1 } else { at };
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
        let mut m = StartMenu { query: String::new(), found: Vec::new(), page: Page::Pinned, pages: Vec::new(), lines: Vec::new(), chosen: 0, first: 0 };
        self.fill(&mut m);
        self.popup = Popup::Start(Box::new(m));
        self.dirty = true;
    }

    fn fill(&mut self, m: &mut StartMenu) {
        (m.chosen, m.first) = (0, 0);
        if !m.query.trim().is_empty() {
            let own = std::mem::replace(&mut self.query, m.query.clone());
            m.found = self.found();
            self.query = own;
            m.lines = (0..m.found.len()).map(Line::One).collect();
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
            m.lines = by_letter(m.found.iter().map(|i| i.app.name.as_str()));
            return;
        }
        let mut shown: Vec<&App> = self.pins.iter().collect();
        let pinned = shown.len();
        let new = |shown: &[&App], a: &App| !shown.iter().any(|s| desktop::same(&s.program, &a.program) || s.name.eq_ignore_ascii_case(&a.name));
        let mut often: Vec<(&App, u32)> = all.iter().filter_map(|a| self.used.get(&a.0.path).map(|n| (a.0, *n))).collect();
        often.sort_by_key(|a| u32::MAX - a.1);
        for (a, _) in often {
            if shown.len() < pinned + ACROSS && new(&shown, a) {
                shown.push(a);
            }
        }
        let used = shown.len();
        let mut fresh: Vec<_> = all.iter().filter_map(|a| Some((std::fs::metadata(&a.0.path).ok()?.created().ok()?, a.0))).collect();
        fresh.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, a) in fresh {
            if shown.len() < used + ACROSS && new(&shown, a) {
                shown.push(a);
            }
        }
        m.lines = [grid("Pinned", 0..pinned), grid("Used most", pinned..used), grid("Recently added", used..shown.len())].concat();
        m.found = shown.into_iter().map(item).collect();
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
            let was = (m.chosen, m.first);
            d.fill(m);
            (m.chosen, m.first) = (was.0.min(m.found.len().saturating_sub(1)), was.1);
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
        let chosen = rows.iter().position(|r| !r.text.is_empty());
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
        let on: std::collections::HashSet<&String> = self.items.iter().map(|i| &i.app.path).chain(self.pins.iter().map(|p| &p.path)).chain(self.windows.iter().map(|w| &w.path)).collect();
        self.icons.retain(|k, _| k.starts_with('|') || k.rsplit_once('\n').is_some_and(|(k, _)| on.iter().any(|o| *o == k)));
    }

    pub fn draw_start(&mut self, c: &mut Canvas, m: &StartMenu, foot: f32, t: &Theme, hits: &mut Hits) -> Rect {
        let s = self.scale;
        let middle = self.row_left() + self.row() / 2.0;
        let r = self.popup_at(700.0 * s, (TALL + 134.0) * s, foot, middle);
        self.slab(c, r, 20.0, t.raised, 0.78, 0.98);
        let (x, w) = (r.x + 18.0 * s, r.w - 36.0 * s);

        // What to look for
        let field = Rect::new(x, r.y + 16.0 * s, w, 40.0 * s);
        c.round(field, 12.0 * s, t.text.alpha(0.08));
        c.outline(field, 12.0 * s, 1.0, t.text.alpha(0.12));
        magnify(c, Rect::new(field.x + 12.0 * s, field.y + 12.0 * s, 16.0 * s, 16.0 * s), t.muted, s);
        let (hint, mid) = (m.query.is_empty(), field.y + 20.0 * s);
        let from = field.x + 40.0 * s;
        let words = if hint { "Search apps, files and the web" } else { m.query.as_str() };
        let wide = self.say(c, words, from, mid, 15.0, 400, if hint { t.muted } else { t.text }, w - 60.0 * s, Side::Left);
        c.round(Rect::new(if hint { from - 3.0 * s } else { from + wide + 2.0 * s }, mid - 9.0 * s, 1.5 * s, 18.0 * s), 0.0, t.accent);

        // Pictures are looked up a few at a time, so that it opens at once
        let until = Instant::now() + Duration::from_millis(12);
        let searching = !m.query.trim().is_empty();
        let all = &m.lines;
        let top = r.y + 68.0 * s;
        let end = top + TALL * s;
        let (left, across) = (x, w);

        // The pages at the side, then folders
        let mut y = top + 4.0 * s;
        let rows = m.pages.iter().map(|p| (p.name(), p.glyph(), Do::Page(*p), *p == m.page && !searching));
        let places = PLACES.iter().enumerate().map(|(i, p)| (p.0, p.1, Do::Place(i), false));
        for (i, (name, glyph, what, on)) in rows.chain(places).enumerate() {
            if i == m.pages.len() {
                c.round(Rect::new(x + 8.0 * s, y + 5.0 * s, (SIDE - 16.0) * s, s.max(1.0)), 0.0, t.line.alpha(0.7));
                y += 11.0 * s;
            }
            let at = Rect::new(x, y, SIDE * s, 34.0 * s);
            if on {
                c.round(at, 9.0 * s, t.text.alpha(0.12));
                c.round(Rect::new(at.x, at.y + 9.0 * s, 3.0 * s, 16.0 * s), 1.5 * s, t.accent);
            } else if self.over(&at) {
                c.round(at, 9.0 * s, t.text.alpha(0.07));
            }
            self.glyph(c, glyph, at.x + 22.0 * s, at.y + 17.0 * s, 16.0, t.text);
            self.say(c, name, at.x + 42.0 * s, at.y + 17.0 * s, 13.5, if on { 600 } else { 400 }, t.text, at.w - 48.0 * s, Side::Left);
            hits.push((at, what));
            y += 35.0 * s;
        }
        let (x, w) = (x + (SIDE + 14.0) * s, w - (SIDE + 14.0) * s);
        c.round(Rect::new(x - 8.0 * s, top, s.max(1.0), TALL * s), 0.0, t.line.alpha(0.5));
        if m.found.is_empty() {
            self.say(c, if searching { "Nothing found" } else { "Looking for your apps\u{2026}" }, x + w / 2.0, top + 60.0 * s, 14.0, 400, t.muted, w, Side::Middle);
        }
        let mut y = top;
        let mut waiting = false;
        for (n, line) in all.iter().enumerate().skip(m.first) {
            let tall = line.tall() * s;
            // A heading isn't left on its own at the end
            let after = if matches!(line, Line::Label(_)) { all.get(n + 1).map_or(0.0, Line::tall) * s } else { 0.0 };
            if y + tall + after > end + 0.5 {
                break;
            }
            match line {
                Line::Label(name) => {
                    self.say(c, name, x + 6.0 * s, y + 17.0 * s, 12.0, 600, t.muted, w, Side::Left);
                }
                Line::Apps(row) => {
                    let cell = w / ACROSS as f32;
                    for (k, i) in row.clone().enumerate() {
                        let at = Rect::new(x + k as f32 * cell, y, cell, tall);
                        self.back(c, &at, i == m.chosen, t);
                        let item = &m.found[i];
                        let size = ICON * s;
                        waiting |= !self.start_icon(c, item, Rect::new(at.x + (cell - size) / 2.0, y + 10.0 * s, size, size), t, until);
                        if !item.windows.is_empty() {
                            c.round(Rect::new(at.x + cell / 2.0 - 2.0 * s, y + 83.0 * s, 4.0 * s, 4.0 * s), 2.0 * s, t.accent);
                        }
                        self.say(c, &item.app.name, at.x + cell / 2.0, y + 68.0 * s, 12.0, 400, t.text, cell - 12.0 * s, Side::Middle);
                        hits.push((at, Do::App(i)));
                    }
                }
                Line::One(i) => {
                    let at = Rect::new(x, y, w, tall);
                    self.back(c, &at, *i == m.chosen, t);
                    let item = &m.found[*i];
                    waiting |= !self.start_icon(c, item, Rect::new(at.x + 10.0 * s, y + 6.0 * s, 28.0 * s, 28.0 * s), t, until);
                    let (name, kind) = match &item.kind {
                        Kind::Do(n) if self.sure == Some(*n) => (format!("Press Enter again to {}", search::ACTIONS[*n].0.to_lowercase()), ""),
                        Kind::App if item.windows.is_empty() => (item.app.name.clone(), if searching { "App" } else { "" }),
                        Kind::App => (item.app.name.clone(), "Open now"),
                        Kind::File => (item.app.name.clone(), "File"),
                        _ => (item.app.name.clone(), ""),
                    };
                    let side = if kind.is_empty() { 0.0 } else { 80.0 * s };
                    self.say(c, &name, at.x + 50.0 * s, y + tall / 2.0, 14.0, 400, t.text, w - 66.0 * s - side, Side::Left);
                    if side > 0.0 {
                        self.say(c, kind, at.x + w - 74.0 * s, y + tall / 2.0, 12.0, 400, t.muted, side, Side::Left);
                    }
                    hits.push((at, Do::App(*i)));
                }
            }
            y += tall;
        }
        let last = lowest(all);
        if last > 0 {
            // How far down it is
            let (track, size) = (TALL * s, (TALL * s * TALL / all.iter().map(Line::tall).sum::<f32>()).max(24.0 * s));
            c.round(Rect::new(r.x + r.w - 9.0 * s, top + (track - size) * m.first.min(last) as f32 / last as f32, 3.0 * s, size), 1.5 * s, t.text.alpha(0.25));
        }

        // Who it is, and the ways out
        let (x, w) = (left, across);
        let y = end + 10.0 * s;
        c.round(Rect::new(x, y - 2.0 * s, w, s.max(1.0)), 0.0, t.line.alpha(0.7));
        let name = std::env::var("USERNAME").unwrap_or_default();
        let face = Rect::new(x + 8.0 * s, y + 9.0 * s, 28.0 * s, 28.0 * s);
        c.round(face, 14.0 * s, t.accent.alpha(0.35));
        self.glyph(c, '\u{e77b}', face.x + 14.0 * s, face.y + 14.0 * s, 14.0, t.text);
        self.say(c, &name, x + 46.0 * s, y + 23.0 * s, 13.5, 600, t.text, 130.0 * s, Side::Left);
        let mut right = x + w;
        for (n, name, glyph) in [(Some(4), "Shut down", '\u{e7e8}'), (Some(3), "Restart", '\u{e72c}'), (Some(1), "Sleep", '\u{e708}'), (Some(0), "Lock", '\u{e72e}'), (None, "Settings", '\u{e713}')] {
            let sure = n.is_some() && n == self.sure && !searching;
            let name = if sure { "Sure?" } else { name };
            let wide = self.words.get(name, 13.0 * s, 400).w as f32 + 44.0 * s;
            right -= wide;
            let at = Rect::new(right, y + 6.0 * s, wide, 34.0 * s);
            if sure || self.over(&at) {
                c.round(at, 9.0 * s, if sure { t.badge.alpha(0.9) } else { t.text.alpha(0.12) });
            }
            let ink = if sure { Colour::hex(0x1d1d1f) } else { t.text };
            self.glyph(c, glyph, at.x + 18.0 * s, at.y + at.h / 2.0, 15.0, ink);
            self.say(c, name, at.x + 32.0 * s, at.y + at.h / 2.0, 13.0, 400, ink, wide, Side::Left);
            hits.push((at, n.map_or(Do::PcSettings, Do::Power)));
            right -= 2.0 * s;
        }
        self.start_waits = waiting;
        r
    }

    /// One of the signs in the font Windows has for them
    fn glyph(&mut self, c: &mut Canvas, sign: char, x: f32, y: f32, size: f32, ink: Colour) {
        let p = self.words.get(&sign.to_string(), size * self.scale, desktop::SIGNS);
        c.ink(&p, x - p.w as f32 / 2.0, y - p.h as f32 / 2.0, ink);
    }

    fn back(&self, c: &mut Canvas, at: &Rect, chosen: bool, t: &Theme) {
        let r = at.grown(-2.0 * self.scale);
        if chosen {
            c.round(r, 12.0 * self.scale, t.accent.alpha(0.28));
        } else if self.over(at) {
            c.round(r, 12.0 * self.scale, t.text.alpha(0.1));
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

fn magnify(c: &mut Canvas, r: Rect, ink: Colour, s: f32) {
    c.outline(Rect::new(r.x, r.y, r.w * 0.75, r.w * 0.75), r.w * 0.375, 1.8 * s, ink);
    c.line((r.x + r.w * 0.66, r.y + r.w * 0.66), (r.x + r.w * 0.95, r.y + r.w * 0.95), 1.8 * s, ink);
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
        [grid("Pinned", 0..4), grid("Used most", 4..4), grid("Recently added", 4..14)].concat()
    }

    #[test]
    fn moves_through_the_apps() {
        let l = some();
        assert_eq!(l, [Line::Label("Pinned".into()), Line::Apps(0..4), Line::Label("Recently added".into()), Line::Apps(4..9), Line::Apps(9..14)]);
        assert_eq!(beside(&l, 2, 1), 6);
        assert_eq!(beside(&l, 8, -1), 3); // there are only four above
        assert_eq!(beside(&l, 1, -1), 1);
        assert_eq!(beside(&l, 8, 1), 13);
        assert_eq!(beside(&l, 12, 1), 12);
        assert_eq!(beside(&[], 0, 1), 0);
    }

    #[test]
    fn lists_by_letter() {
        let l = by_letter(["7-Zip", "Access", "atlas", "Brave"].into_iter());
        let label = |s: &str| Line::Label(s.into());
        assert_eq!(l, [label("#"), Line::One(0), label("A"), Line::One(1), Line::One(2), label("B"), Line::One(3)]);
        assert_eq!(beside(&l, 0, 1), 1);
    }

    #[test]
    fn keeps_the_chosen_one_in_sight() {
        let names: Vec<String> = (0..126).map(|i| format!("{}{i}", (b'a' + i / 5) as char)).collect();
        let l = by_letter(names.iter().map(String::as_str));
        assert_eq!(in_sight(&l, 0, 0), 0);
        let end = in_sight(&l, 0, 125);
        assert_eq!(end, lowest(&l));
        assert!(l[end..].iter().map(Line::tall).sum::<f32>() <= TALL);
        assert_eq!(in_sight(&l, end, 0), 0);
        assert_eq!(lowest(&some()[..2]), 0);
    }
}
