//! The dock on the other screens.
//!
//! There is one pointer, so only one dock has to be alive. Every other screen has a still picture of it,
//! which costs next to nothing, and as the pointer comes near one the dock itself takes its place.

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

    /// Changes places with a mirror while `f` runs, at rest and with nothing open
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
        }
        m.status.same_as(&self.status);
        swap(self, m);
        let popup = std::mem::replace(&mut self.popup, Popup::None);
        let (rect, hits, bars_at, query) = (self.popup_rect.take(), std::mem::take(&mut self.hits), self.bars_at.take(), std::mem::take(&mut self.query));
        let (drag, press, launching) = (self.drag.take(), self.press.take(), self.launching.take());
        let was = (self.keys, self.hovering, self.over_popup, self.files_over, self.open, self.slide, self.mag, self.pointer, self.wanted_at, self.dirty, self.stale, self.pictured, self.behind_all, self.behind_new, self.behind_moved);
        (self.keys, self.hovering, self.over_popup, self.files_over, self.open, self.slide, self.mag, self.pointer) = (false, false, false, false, true, 1.0, 0.0, (-1.0, -1.0));
        self.wanted_at = Instant::now() - Duration::from_secs(5);
        // Lightly only the dock itself dances
        let dances = self.dance.amount;
        if self.effects.light {
            self.dance.amount = 0.0;
        }
        // What there is to tell is told once, where the dock itself is
        let told = std::mem::replace(&mut self.told, crate::dock::told::Told::new());
        // Nor do the small movements start again because another screen is drawn
        let small = (std::mem::take(&mut self.coming), std::mem::take(&mut self.turn), std::mem::take(&mut self.spots), self.popping.take(), std::mem::take(&mut self.row), std::mem::take(&mut self.label), self.going.take());
        f(self);
        (self.coming, self.turn, self.spots, self.popping, self.row, self.label, self.going) = small;
        self.told = told;
        self.dance.amount = dances;
        (self.keys, self.hovering, self.over_popup, self.files_over, self.open, self.slide, self.mag, self.pointer, self.wanted_at, self.dirty, self.stale, self.pictured, self.behind_all, self.behind_new, self.behind_moved) = was;
        (self.drag, self.press, self.launching) = (drag, press, launching);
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
            if m.screen == self.screen || !self.rests_on(s) {
                self.put_away(m);
            } else if !m.shown || m.key != state && m.looked.elapsed() > Duration::from_millis(500) {
                self.draw_mirror(m, s, true);
                m.key = state;
            } else if self.glassy() && !self.filled {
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
        (icon + 70.0 * self.scale + if self.config.dance { icon * 0.8 * crate::dance::MOST } else { 0.0 }) as i32
    }

    /// Only the dock itself, as the rest is as it was
    pub fn dance_mirrors(&mut self) {
        let mut all = std::mem::take(&mut self.mirrors);
        for m in all.iter_mut().filter(|m| m.shown && m.sheet.is_some()) {
            self.stage(m, |d| d.draw());
        }
        self.mirrors = all;
    }

    fn put_away(&self, m: &mut Mirror) {
        if std::mem::take(&mut m.shown) {
            m.status.shown = false;
            unsafe {
                let _ = ShowWindow(m.hwnd, SW_HIDE);
                let _ = ShowWindow(m.status.hwnd, SW_HIDE);
            }
        }
    }

    fn draw_mirror(&mut self, m: &mut Mirror, s: &Screen, look: bool) {
        m.looked = Instant::now();
        if m.scale != s.2 {
            m.icons.clear();
        }
        m.scale = s.2;
        m.work = m.room.without(s.1, s.0, &self.config.position);
        let mut zones = [Rect::new(0.0, 0.0, 0.0, 0.0); 2];
        self.stage(m, |d| {
            d.kept.take();
            let (at, w, h) = d.window_in(d.work, d.scale, Some(d.mirror_deep()));
            d.at = at;
            d.size = (w as f32, h as f32);
            if d.sheet.as_ref().is_none_or(|k| (k.w, k.h) != (w as usize, h as usize)) {
                d.sheet = Sheet::new(w as usize, h as usize).ok();
                d.shown_at = None;
                d.behind = None;
            }
            d.refresh_items();
            if d.glassy() && (look || d.behind.is_none()) {
                d.look_behind();
            }
            d.draw();
            d.draw_status();
            let r = d.to_window(d.resting());
            zones = [Rect::new(r.x + d.at.x as f32, r.y + d.at.y as f32, r.w, r.h), d.status.bar()];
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
        let to = self.mirrors.iter().find(|m| m.shown && m.zones.iter().any(|z| z.w > 0.0 && z.grown(near).holds(x, y)));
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
            && self.open
            && self.rests_on(s)
        {
            let (at, _, _) = self.window_in(self.work, self.scale, Some(self.mirror_deep()));
            if self.behind.is_some() {
                m.behind = moved(self.behind.take(), self.at, at);
            }
            m.status.behind = self.status.behind.take();
            self.draw_mirror(m, s, false);
            m.key = 0;
        }
        let shown = all.iter().any(|m| m.screen == screen && m.shown);
        self.mirrors = all;
        (self.open, self.slide, self.mag, self.restless) = (shown, shown as u8 as f32, 0.0, 0);
        self.place(Some(screen)); // which also forgets the glass of the screen before
        self.refresh_items();
        let mut all = std::mem::take(&mut self.mirrors);
        if let Some(m) = all.iter_mut().find(|m| m.screen == screen) {
            if shown {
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
