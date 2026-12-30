//! The dock on the other screens.
//!
//! There is one pointer, so only one dock has to be alive. Every other screen has a picture of it, which only
//! moves when something on it does and else costs next to nothing. As the pointer comes near one, the dock itself
//! takes its place, and what still moves on either goes on there.

use crate::{
    canvas::{Picture, Rect},
    desktop::{self, Sheet},
    dock::{Dock, Item, Popup, Room},
    status::Status,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*},
    core::*,
};

type Screen = (RECT, RECT, f32);

/// What moves on a dock. Each screen has its own.
#[derive(Default)]
struct Moves {
    row: crate::moves::Row,
    label: crate::moves::Label,
    coming: crate::lively::Rising,
    turn: crate::live::Spring,
    spots: Vec<(Item, Rect)>,
    popping: Option<(Item, Rect, Instant)>,
    going: Option<crate::moves::Going>,
    views: crate::thumbs::Thumbs,
    launching: Option<(String, Instant)>,
    sprung: Option<(String, Instant)>,
    pet: crate::dock::pet::Pet,
    cursor: f32,
    mag: f32,
    slide: f32,
    slide_speed: f32,
    open: bool,
}

/// What the dock is on a screen. While that one is drawn, all of this changes places with the dock's own.
pub struct Mirror {
    hwnd: HWND,
    screen: RECT,
    scale: f32,
    work: RECT,
    at: POINT,
    size: (f32, f32),
    sheet: Option<Sheet>,
    shown_at: Option<POINT>,
    /// Its empty dock as last drawn
    kept: RefCell<Vec<crate::view::Layer>>,
    behind: Option<(Picture, Picture, (f32, f32))>,
    items: Vec<Item>,
    icons: HashMap<String, Option<Rc<Picture>>>,
    status: Status,
    seen: ([Vec<[u8; 4]>; 2], Instant),
    restless: u32,

    now: Moves,
    /// Whether something on it moves
    on: bool,
    /// Whether its window is as deep as the dock's own, for a popup that still goes
    deep: bool,

    pub room: Room,
    pub shown: bool,
    /// What it was drawn with
    key: u64,
    looked: Instant,
    /// Where the dock and the clock are, on the screen
    zones: [Rect; 2],
}

/// The same picture of what is behind, for a window that is somewhere else
fn moved(b: Option<(Picture, Picture, (f32, f32))>, from: POINT, to: POINT) -> Option<(Picture, Picture, (f32, f32))> {
    b.map(|(sharp, soft, (x, y))| (sharp, soft, (x + (from.x - to.x) as f32, y + (from.y - to.y) as f32)))
}

fn window(class: PCWSTR) -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!("lowdock"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None).ok()
    }
}

impl Mirror {
    pub fn is_on(&self, screen: &RECT) -> bool {
        self.screen == *screen
    }

    pub fn make_room(&mut self, want: i32, position: &str) {
        self.room.make(self.hwnd, self.screen, want, position);
    }
}

impl Dock {
    /// Tells whether there are other mirrors than before
    pub fn which_mirrors(&self) -> Vec<isize> {
        self.mirrors.iter().map(|m| m.hwnd.0 as isize).collect()
    }

    /// Has them all drawn anew
    pub fn redo_mirrors(&mut self) {
        self.mirrors.iter_mut().for_each(|m| m.key = 0);
    }

    pub fn forget_mirror_icons(&mut self) {
        self.mirrors.iter_mut().for_each(|m| m.icons.clear());
    }

    /// Has their glass looked at anew, or left out
    pub fn forget_mirror_glass(&mut self) {
        for m in &mut self.mirrors {
            (m.behind, m.status.behind, m.key) = (None, None, 0);
        }
    }

    /// After sleep or a change of screens: draw every mirror anew at once
    pub fn reset_mirrors(&mut self) {
        for m in &mut self.mirrors {
            m.icons.clear();
            (m.behind, m.status.behind, m.key) = (None, None, 0);
            m.looked = Instant::now() - Duration::from_secs(5);
        }
    }

    pub fn share_with_mirrors(&mut self, name: &str, p: &Option<Rc<Picture>>) {
        self.mirrors.iter_mut().filter(|m| m.scale != self.scale).for_each(|m| {
            m.icons.insert(name.into(), p.clone());
        });
    }

    pub fn every(&self) -> bool {
        self.config.every_screen
    }

    fn trade(&mut self, m: &mut Moves) {
        use std::mem::swap;
        swap(&mut self.row, &mut m.row);
        swap(&mut self.label, &mut m.label);
        swap(&mut self.coming, &mut m.coming);
        swap(&mut self.turn, &mut m.turn);
        swap(&mut self.spots, &mut m.spots);
        swap(&mut self.popping, &mut m.popping);
        swap(&mut self.going, &mut m.going);
        swap(&mut self.views, &mut m.views);
        swap(&mut self.launching, &mut m.launching);
        swap(&mut self.sprung, &mut m.sprung);
        swap(&mut self.pet, &mut m.pet);
        swap(&mut self.cursor, &mut m.cursor);
        swap(&mut self.mag, &mut m.mag);
        swap(&mut self.slide, &mut m.slide);
        swap(&mut self.slide_speed, &mut m.slide_speed);
        swap(&mut self.open, &mut m.open);
    }

    /// Changes places with a mirror while `f` runs, with nothing open
    fn stage(&mut self, m: &mut Mirror, f: impl FnOnce(&mut Self)) {
        fn swap(d: &mut Dock, m: &mut Mirror) {
            // Icons are kept at the size they are drawn
            if d.scale != m.scale {
                std::mem::swap(&mut d.icons, &mut m.icons);
            }
            std::mem::swap(&mut d.hwnd, &mut m.hwnd);
            std::mem::swap(&mut d.screen, &mut m.screen);
            std::mem::swap(&mut d.scale, &mut m.scale);
            std::mem::swap(&mut d.work, &mut m.work);
            std::mem::swap(&mut d.at, &mut m.at);
            std::mem::swap(&mut d.size, &mut m.size);
            std::mem::swap(&mut d.sheet, &mut m.sheet);
            std::mem::swap(&mut d.shown_at, &mut m.shown_at);
            std::mem::swap(&mut d.kept, &mut m.kept);
            std::mem::swap(&mut d.behind, &mut m.behind);
            std::mem::swap(&mut d.items, &mut m.items);
            std::mem::swap(&mut d.status, &mut m.status);
            std::mem::swap(&mut d.seen, &mut m.seen);
            std::mem::swap(&mut d.restless, &mut m.restless);
            d.trade(&mut m.now);
        }
        m.status.same_as(&self.status);
        swap(self, m);
        let popup = std::mem::replace(&mut self.popup, Popup::None);
        let (rect, hits, bars_at, query) = (self.popup_rect.take(), std::mem::take(&mut self.hits), self.bars_at.take(), std::mem::take(&mut self.query));
        let (drag, press) = (self.drag.take(), self.press.take());
        let was = (self.keys, self.hovering, self.over_popup, self.files_over, self.pointer, self.dirty, self.stale, self.pictured, self.behind_all, self.behind_new, self.behind_moved);
        (self.keys, self.hovering, self.over_popup, self.files_over, self.pointer) = (false, false, false, false, (-1.0, -1.0));
        self.staged = true;
        // Lightly only the dock itself dances
        let dances = self.dance.amount;
        if self.effects.light {
            self.dance.amount = 0.0;
        }
        // What there is to tell is told once, where the dock itself is
        let told = std::mem::replace(&mut self.told, crate::dock::told::Told::new());
        f(self);
        self.staged = false;
        self.told = told;
        self.dance.amount = dances;
        (self.keys, self.hovering, self.over_popup, self.files_over, self.pointer, self.dirty, self.stale, self.pictured, self.behind_all, self.behind_new, self.behind_moved) = was;
        (self.drag, self.press) = (drag, press);
        (self.popup_rect, self.hits, self.bars_at, self.query) = (rect, hits, bars_at, query);
        self.popup = popup;
        swap(self, m);
    }

    /// Whether the dock belongs on a screen where the pointer isn't
    fn rests_on(&self, s: &Screen) -> bool {
        let (over, full) = self.blocked(s);
        !full && (!self.config.auto_hide || self.config.show_on_empty && !over)
    }

    /// One mirror for each screen, also for the one the dock is on, as that also keeps its room there
    fn have_mirrors(&mut self, screens: &[Screen]) {
        let wanted = self.every() && screens.len() > 1;
        let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.mirrors).into_iter().partition(|m| wanted && screens.iter().any(|s| s.0 == m.screen));
        self.mirrors = keep;
        for mut m in gone {
            m.room.give_back(m.hwnd);
            self.all.retain(|h| *h != m.hwnd && *h != m.status.hwnd);
            unsafe {
                let _ = DestroyWindow(m.hwnd);
                let _ = DestroyWindow(m.status.hwnd);
            }
        }
        if !wanted {
            return;
        }
        for s in screens {
            if self.mirrors.iter().any(|m| m.screen == s.0) {
                continue;
            }
            let (Some(hwnd), Some(status)) = (window(w!("lowdock-mirror")), window(w!("lowdock-mirror"))) else { return };
            self.all.extend([hwnd, status]);
            self.mirrors.push(Mirror {
                hwnd,
                screen: s.0,
                scale: s.2,
                work: s.1,
                at: POINT::default(),
                size: (0.0, 0.0),
                sheet: None,
                shown_at: None,
                kept: Default::default(),
                behind: None,
                items: Vec::new(),
                icons: HashMap::new(),
                status: Status::plain(status),
                seen: (Default::default(), Instant::now()),
                restless: 0,
                now: Moves::default(),
                on: false,
                deep: false,
                room: Room::default(),
                shown: false,
                key: 0,
                looked: Instant::now(),
                zones: [Rect::new(0.0, 0.0, 0.0, 0.0); 2],
            });
        }
    }

    /// Everything that shows on a mirror
    fn state(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.placed.hash(&mut h);
        self.windows.iter().for_each(|w| (w.handle, &w.program).hash(&mut h));
        self.pins.iter().for_each(|p| p.path.hash(&mut h));
        serde_json::to_string(&self.config).unwrap_or_default().hash(&mut h);
        (self.front, self.bin_full, self.raw_theme, &self.wanting, self.installed.len()).hash(&mut h);
        self.badges_seen.hash(&mut h);
        self.config.found_colors.values().for_each(|c| c.hash(&mut h));
        self.drives.lock().unwrap().hash(&mut h);
        (self.countdown.map(|c| c.left().ceil() as u32), self.playing().map(|p| (p.title, p.playing))).hash(&mut h);
        self.status.hash(&mut h);
        let (loud, muted) = self.master();
        ((loud * 100.0) as u32, muted).hash(&mut h);
        h.finish()
    }

    /// Keeps what the other screens show up to date. Called a few times a second, and mostly has nothing to do.
    pub fn look_at_mirrors(&mut self, screens: &[Screen]) {
        self.have_mirrors(screens);
        if self.mirrors.is_empty() {
            return;
        }
        let state = self.state();
        let mut all = std::mem::take(&mut self.mirrors);
        for m in &mut all {
            let Some(s) = screens.iter().find(|s| s.0 == m.screen) else { continue };
            if m.screen == self.screen || m.shown && !self.animates() && !self.rests_on(s) || self.blocked(s).1 {
                self.put_away(m);
            } else if !self.rests_on(s) {
                // Down behind the edge
                m.on |= m.shown;
                m.now.open = false;
            } else if !m.shown || !m.now.open || m.key != state && m.looked.elapsed() > Duration::from_millis(200) && (m.key != 0 || !m.on) {
                // Its glass is looked at before it comes up or once it stands still, or it would stop on its way
                let look = m.key == 0 && !m.on || !m.shown;
                if !std::mem::replace(&mut m.now.open, true) {
                    if !self.animates() {
                        m.now.slide = 1.0;
                    } else if m.now.slide < 0.4 {
                        m.now.row.arrive(0.0);
                    }
                }
                self.draw_mirror(m, s, look);
                (m.key, m.on) = (state, true);
            } else if self.glassy() && !self.filled && !m.on {
                // Something may have changed behind it, and then only its glass is drawn again
                let mut changed = m.looked.elapsed() > Duration::from_secs(5);
                let looked = m.looked;
                self.stage(m, |d| {
                    (d.stale, d.pictured) = (false, looked);
                    d.glance();
                    changed |= d.stale;
                });
                if changed {
                    self.draw_mirror(m, s, true);
                }
            }
            if m.shown {
                self.keep_over(m.hwnd, &m.zones[0]);
            }
        }
        self.mirrors = all;
    }

    /// How deep the window of a mirror is: the dock with its shadow, and room to dance
    fn mirror_deep(&self) -> i32 {
        let icon = self.config.icon_size * self.scale;
        (icon + 70.0 * self.scale + if self.config.pet { icon } else { 0.0 } + if self.config.dance { icon * 0.8 * crate::dance::MOST } else { 0.0 }) as i32
    }

    /// Only the dock itself, as the rest is as it was
    pub fn dance_mirrors(&mut self) {
        self.danced = true;
        let mut all = std::mem::take(&mut self.mirrors);
        for m in all.iter_mut().filter(|m| m.shown && m.sheet.is_some()) {
            self.stage(m, |d| d.draw());
        }
        self.mirrors = all;
    }

    /// The pets on the other screens, each when it is time for its next step
    pub fn follow_mirror_pets(&mut self) {
        // Where it dances, all of it was just drawn, and the step is seen the next time
        let danced = std::mem::take(&mut self.danced);
        let (light, on) = (self.effects.light, self.config.pet);
        let due = |m: &Mirror| m.shown && m.now.open && if on { m.now.pet.is_due(light) } else { m.now.pet.is_there() };
        if !self.mirrors.iter().any(due) {
            return;
        }
        let since = Instant::now();
        let mut all = std::mem::take(&mut self.mirrors);
        for m in all.iter_mut().filter(|m| due(m)) {
            self.stage(m, |d| {
                d.dirty = false;
                let part = d.follow_pet();
                if danced {
                } else if d.dirty {
                    d.draw();
                } else if let Some(part) = part {
                    d.draw_part(part);
                }
            });
        }
        self.mirrors = all;
        self.spent += since.elapsed();
    }

    /// Milliseconds until one of them has its next step
    pub fn mirror_pets_wait(&self) -> u64 {
        self.mirrors.iter().filter(|m| m.shown && m.now.open).map(|m| m.now.pet.wait(self.effects.light)).min().unwrap_or(u64::MAX)
    }

    fn put_away(&self, m: &mut Mirror) {
        if std::mem::take(&mut m.shown) {
            m.status.shown = false;
            unsafe {
                let _ = ShowWindow(m.hwnd, SW_HIDE);
                let _ = ShowWindow(m.status.hwnd, SW_HIDE);
            }
        }
        // It starts from there the next time
        m.now = Moves { row: std::mem::take(&mut m.now.row), pet: std::mem::take(&mut m.now.pet), ..Default::default() };
        m.now.row.rest();
        (m.on, m.deep) = (false, false);
    }

    /// Everything that still moves on the other screens. Says whether something does.
    pub fn move_mirrors(&mut self, step: f32) -> bool {
        let every = self.fade.on() || self.wanted_at.elapsed() < Duration::from_millis(1900);
        if !self.mirrors.iter().any(|m| m.shown && (m.on || every)) {
            return false;
        }
        let since = Instant::now();
        let mut all = std::mem::take(&mut self.mirrors);
        for m in all.iter_mut().filter(|m| m.shown && (m.on || every)) {
            let (mut on, mut zones) = (false, m.zones);
            self.stage(m, |d| {
                let was = d.slide;
                on = d.settle(step);
                d.draw();
                if d.slide != was {
                    d.draw_status();
                }
                zones = d.zones();
            });
            (m.on, m.zones) = (on, zones);
            if !m.now.open && m.now.slide <= 0.0 {
                self.put_away(m);
            } else if !on && std::mem::take(&mut m.deep)
                && let Some(s) = self.screens.iter().find(|s| s.0 == m.screen).copied()
            {
                self.draw_mirror(m, &s, false);
            }
        }
        self.spent += since.elapsed();
        let on = all.iter().any(|m| m.on);
        self.mirrors = all;
        on || every
    }

    /// Where the dock and the clock are, on the screen
    fn zones(&self) -> [Rect; 2] {
        let r = self.to_window(self.resting());
        [Rect::new(r.x + self.at.x as f32, r.y + self.at.y as f32, r.w, r.h), self.status.bar()]
    }

    fn draw_mirror(&mut self, m: &mut Mirror, s: &Screen, look: bool) {
        m.looked = Instant::now();
        if m.scale != s.2 {
            m.icons.clear();
        }
        m.scale = s.2;
        m.work = m.room.without(s.1, s.0, &self.config.position);
        let mut zones = m.zones;
        let deep = m.deep;
        self.stage(m, |d| {
            d.kept.take();
            let (at, w, h) = d.window_in(d.work, d.scale, (!deep).then(|| d.mirror_deep()));
            let was = std::mem::replace(&mut d.at, at);
            d.size = (w as f32, h as f32);
            if d.sheet.as_ref().is_none_or(|k| (k.w, k.h) != (w as usize, h as usize)) {
                d.sheet = Sheet::new(w as usize, h as usize).ok();
                d.shown_at = None;
                d.behind = moved(d.behind.take(), was, at);
            }
            d.refresh_items();
            if d.glassy() && (look || d.behind.is_none()) {
                d.look_behind();
            }
            d.draw();
            // Before it comes up there is nothing of it, and its glass would be forgotten
            if d.slide > 0.0 {
                d.draw_status();
            }
            zones = d.zones();
        });
        m.zones = zones;
        if !m.shown {
            m.shown = true;
            unsafe {
                let _ = ShowWindow(m.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(m.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// The dock takes the place of a mirror that the pointer gets near
    pub fn follow_to_mirror(&mut self, p: POINT) {
        if self.mirrors.is_empty() || self.keys || self.drag.is_some() || self.resize.is_some() || self.press.is_some() || self.panel.is_some() || self.holds_player() {
            return;
        }
        let (x, y) = (p.x as f32, p.y as f32);
        let near = 40.0 * self.scale;
        let to = self.mirrors.iter().find(|m| m.shown && m.now.open && m.zones.iter().any(|z| z.w > 0.0 && z.grown(near).holds(x, y)));
        if let Some(to) = to.map(|m| m.screen) {
            self.come_to(to);
        }
    }

    /// Whether the dock on another screen is there
    pub fn over_mirror(&self, p: POINT) -> bool {
        self.mirrors.iter().any(|m| m.shown && m.zones[0].holds(p.x as f32, p.y as f32))
    }

    /// Moves the dock to another screen, and leaves a mirror where it was
    pub fn come_to(&mut self, screen: RECT) {
        if screen == self.screen {
            return;
        }
        self.hide();
        let screens = desktop::screens();
        let mut all = std::mem::take(&mut self.mirrors);
        // What is behind each is known already, so there is nothing to wait for
        if let (Some(m), Some(s)) = (all.iter_mut().find(|m| m.screen == self.screen), screens.iter().find(|s| s.0 == self.screen))
            && self.slide > 0.0
            && !self.blocked(s).1
            && (self.animates() || self.open && self.rests_on(s))
        {
            // It goes on there as it was, and down if it has no place there
            let rests = self.rests_on(s);
            m.deep = self.going.is_some();
            let (at, _, _) = self.window_in(self.work, self.scale, (!m.deep).then(|| self.mirror_deep()));
            if self.behind.is_some() {
                m.behind = moved(self.behind.take(), self.at, at);
            }
            m.status.behind = self.status.behind.take();
            m.now = Moves::default();
            self.trade(&mut m.now);
            m.now.open = rests;
            m.now.pet.moved_window();
            self.draw_mirror(m, s, false);
            (m.key, m.on) = (0, true);
        }
        let mut shown = false;
        let mut now = Moves::default();
        if let Some(m) = all.iter_mut().find(|m| m.screen == screen) {
            shown = m.shown;
            now = std::mem::take(&mut m.now);
        }
        // On its way down there, it comes up again like one that was away
        let again = shown && !now.open && now.slide < 0.4 && self.animates();
        self.trade(&mut now);
        self.pet.moved_window();
        // The one there stays there, also where nothing of the dock does
        if now.pet.is_there()
            && let Some(m) = all.iter_mut().find(|m| m.screen == self.screen)
        {
            m.now.pet = now.pet;
        }
        self.mirrors = all;
        (self.open, self.restless) = (shown, 0);
        if !shown {
            self.slide = 0.0;
        }
        self.place(Some(screen)); // which also forgets the glass of the screen before
        self.refresh_items();
        if again {
            self.row.arrive(self.cursor - self.row() / 2.0);
        }
        let mut all = std::mem::take(&mut self.mirrors);
        if let Some(m) = all.iter_mut().find(|m| m.screen == screen) {
            if !shown {
                // Or its window would show up where it was, with what was on it there
                self.draw();
            } else {
                self.behind = moved(m.behind.take(), m.at, self.at);
                self.status.behind = m.status.behind.take();
                self.status.shut();
                self.draw();
                self.draw_status();
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
                self.look_again();
            }
            self.put_away(m);
        }
        self.mirrors = all;
    }

    pub fn give_mirrors_back(&mut self) {
        for m in &mut self.mirrors {
            m.room.give_back(m.hwnd);
        }
    }
}

/// A click that was faster than the dock: it comes, and gets the click
pub unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP | WM_MOUSEWHEEL => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                crate::dock::with(|d| d.follow_pointer()); // which also tells it where the click is
                let now = GetAncestor(WindowFromPoint(p), GA_ROOT);
                if now != hwnd && crate::dock::with(|d| now == d.hwnd || now == d.status.hwnd) == Some(true) {
                    let _ = PostMessageW(Some(now), message, w, l);
                }
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            _ => DefWindowProcW(hwnd, message, w, l),
        }
    }
}
