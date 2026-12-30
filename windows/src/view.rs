//! Drawing the dock, its popups and its settings, and noting what each spot does when clicked.

use crate::{
    canvas::{Canvas, Colour, Picture, Rect, Wave, both, pour::Pour},
    config::{self, PRESETS, Theme},
    stats::Stats,
    desktop::Window,
    dock::{Dock, Item, Kind, Popup, present},
    search, tray,
};

/// Glass as it was drawn, for as long as it stays the same
pub struct Layer {
    key: [f32; 22],
    used: bool,
    at: (i32, i32),
    look: Picture,
}

/// What a click on part of a popup does
#[derive(Clone)]
pub enum Do {
    Row(usize),
    Go(Window),
    Close(Window),
    Previous,
    Toggle,
    Next,
    /// Previous, play or pause, or next, for the player with this name
    Play(String, usize),
    Seek,
    Player,
    /// Mutes the microphone, or no longer
    Microphone,
    File(usize),
    Folder,
    /// One of those in the Start menu
    App(usize),
    /// One of the Start menu's own buttons, rows and answers
    Start(usize),
    Page(crate::dock::start::Page),
    Place(usize),
    /// One of search::ACTIONS
    Power(usize),
    PcSettings,
    /// To a line of the list in the Start menu
    Letter(usize),
    CheckUpdates,
    /// The page of a newer version
    Update,
    Flip(fn(&mut config::Config) -> &mut bool),
    Login,
    /// A slider of the settings, and its track
    Slide(Slide, Rect),
    Look(usize),
    Position(&'static str),
    Effects(&'static str),
    Theme,
    Preset(usize),
    StartIcon(&'static str),
    Allow(String),
    /// A tab of the settings
    Tab(usize),
    /// How the dock stays when windows are open: Hide, Float over, Keep room
    DockMode(u8),
    DayNight,
    LyricsSide(&'static str),
    PetKind(&'static str),
    /// The settings to a file, or from one
    Share(bool),
    /// An app kept in a folder
    GroupApp(String),
    Tool(crate::tools::Action),
    /// Dragging an app's volume slider: program and track
    Volume(String, Rect),
    /// Muting an app from its volume row
    VolumeMute(String),
    Dismiss,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Slide {
    Icon,
    Magnify,
    Clear,
    Hue,
    Light,
}

/// How far along a slider's track the pointer is, 0 to 1
pub fn along(track: &Rect, x: f32) -> f32 {
    ((x - track.x) / track.w.max(1.0)).clamp(0.0, 1.0)
}

/// The pages of the dock settings, short like the Linux ones
pub const SETTINGS_PAGES: [(&str, char); 6] = [
    ("Look", '\u{e790}'),
    ("Dock", '\u{e7c2}'),
    ("Start and search", '\u{e721}'),
    ("Music", '\u{e8d6}'),
    ("Tools", '\u{e9d9}'),
    ("More", '\u{e712}'),
];

pub type Hits = Vec<(Rect, Do)>;

/// Where things are along the dock, enlarged around the pointer
pub struct Geometry {
    pub left: f32,
    pub width: f32,
    pub centres: Vec<f32>,
    pub scales: Vec<f32>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Middle,
}

impl Dock {
    /// The colours as they are now, which may be on their way to others
    pub fn theme(&self) -> Theme {
        self.fade.over(self.plain_theme(), self.last_frame)
    }

    pub fn plain_theme(&self) -> Theme {
        let mut t = config::theme(&self.config, self.raw_theme);
        if (self.config.music_colors || self.config.dance)
            && let Some(art) = self.playing().filter(|p| p.playing).and_then(|p| p.art)
        {
            // Worked out once for each cover, which is kept so that another can't take its place in memory
            let mut last = self.cover.borrow_mut();
            if !last.as_ref().is_some_and(|l| std::sync::Arc::ptr_eq(&l.0, &art)) {
                let found = config::Cover::of(&art.px);
                *last = Some((art, found));
            }
            if let Some((_, found)) = last.as_ref() {
                found.onto(&mut t, self.config.music_colors);
            }
        }
        t
    }

    #[allow(clippy::too_many_arguments)]
    /// What stands for something that isn't an app
    pub fn sign(&mut self, c: &mut Canvas, kind: &Kind, at: Rect, t: &Theme) {
        match kind {
            Kind::Timer(_) => dial(c, at, 1.0, t),
            Kind::Do(_) => power(c, at, t),
            Kind::Setting(_) => self.gear(c, at, t),
            Kind::Answer(_) => {
                c.round(at.grown(-2.0 * self.scale), at.w * 0.24, t.accent);
                let on = if t.accent.lightness() > 0.6 { Colour::hex(0x111114) } else { Colour::hex(0xffffff) };
                self.say(c, "=", at.x + at.w / 2.0, at.y + at.h / 2.0, at.w * 0.6 / self.scale, 600, on, at.w, Side::Middle);
            }
            _ => magnifier(c, at, t.muted),
        }
    }

    fn gear(&mut self, c: &mut Canvas, at: Rect, t: &Theme) {
        c.round(at.grown(-2.0 * self.scale), at.w * 0.24, t.text.alpha(0.12));
        self.glyph(c, '\u{e713}', at.x + at.w / 2.0, at.y + at.h / 2.0, at.w * 0.52 / self.scale, t.text);
    }

    pub fn say(&mut self, c: &mut Canvas, s: &str, x: f32, y: f32, size: f32, weight: i32, colour: Colour, most: f32, side: Side) -> f32 {
        let ink = self.words.within(s, size * self.scale, weight, most);
        let left = if side == Side::Middle { x - ink.w as f32 / 2.0 } else { x };
        c.ink(&ink, left, y - ink.h as f32 / 2.0, colour);
        ink.w as f32
    }

    /// Glass, or a plain panel, in window coordinates
    /// Bending what is behind is most of the work of drawing, and what comes out seldom changes, so it is kept
    pub fn slab(&self, c: &mut Canvas, r: Rect, radius: f32, tint: Colour, amount: f32, solid: f32) {
        self.slab_as(r, radius, tint, amount, solid, "bottom", |look, (x, y)| c.lay(look, x, y));
    }

    fn slab_as(&self, r: Rect, radius: f32, tint: Colour, amount: f32, solid: f32, position: &str, lay: impl FnOnce(&Picture, (i32, i32))) {
        let glass = self.glassy() && self.behind.is_some();
        let t = self.theme();
        let face = |p: &str| -> f32 {
            match p {
                "left" => 0.0,
                "right" => 1.0,
                _ => 2.0,
            }
        };
        let key = [
            r.x, r.y, r.w, r.h, radius, tint.0, tint.1, tint.2, amount, solid, self.scale, glass as u8 as f32, t.accent.0, t.accent.1, t.accent.2, t.accent2.0, t.accent2.1, t.accent2.2, t.text.0, t.text.1,
            t.text.2, face(position),
        ];
        let mut kept = self.kept.borrow_mut();
        if !kept.iter().any(|k| k.key == key) {
            let all = r.grown(23.0 * self.scale);
            let (x, y) = (all.x.floor(), all.y.floor());
            let mut look = Picture::new((all.x + all.w - x).ceil() as usize, (all.y + all.h - y).ceil() as usize);
            let (w, h) = (look.w, look.h);
            self.fresh_slab(&mut Canvas::new(w, h, &mut look.px, crate::canvas::UNUSED), Rect::new(r.x - x, r.y - y, r.w, r.h), (x, y), radius, tint, amount, solid, &t, position);
            kept.push(Layer { key, used: true, at: (x as i32, y as i32), look });
        }
        if let Some(k) = kept.iter_mut().find(|k| k.key == key) {
            k.used = true;
            lay(&k.look, k.at);
        }
    }

    /// `corner` is where the canvas is in the window
    #[allow(clippy::too_many_arguments)]
    fn fresh_slab(&self, c: &mut Canvas, r: Rect, corner: (f32, f32), radius: f32, tint: Colour, amount: f32, solid: f32, t: &Theme, position: &str) {
        let s = self.scale;
        match &self.behind {
            Some((sharp, soft, from)) if self.glassy() => c.glass(r, radius * s, sharp, soft, (from.0 - corner.0, from.1 - corner.1), tint, amount, s),
            _ => {
                c.shadow(r, radius * s, 18.0 * s);
                c.lit_slab(r, radius * s, tint.alpha(solid), t.text.alpha(0.13), t.accent.alpha(0.5), t.accent2, position, s);
            }
        }
    }

    /// The way the dock's own axes lie on the screen
    pub fn down(&self) -> (f32, f32) {
        match self.config.position.as_str() {
            "left" => (-1.0, 0.0),
            "right" => (1.0, 0.0),
            _ => (0.0, 1.0),
        }
    }

    fn along(&self) -> (f32, f32) {
        if self.sideways() { (0.0, 1.0) } else { (1.0, 0.0) }
    }

    /// The name of something, over everything else
    pub fn tip(&self, c: &mut Canvas, r: Rect, ink: &Picture, t: &Theme) {
        let s = self.scale;
        c.shadow(r, 9.0 * s, 10.0 * s);
        // Apart from the menus it can be on
        c.round(r, 9.0 * s, t.raised.alpha(0.98));
        c.round(r, 9.0 * s, t.text.alpha(0.07));
        c.outline(r, 9.0 * s, 1.0, t.text.alpha(0.18));
        c.ink(ink, r.x + (r.w - ink.w as f32) / 2.0, r.y + (r.h - ink.h as f32) / 2.0, t.text);
    }

    /// Only the bars, over what was behind them
    pub fn move_bars(&mut self) {
        let (Some(at), Some(mut sheet)) = (self.bars_at.take(), self.sheet.take()) else { return };
        let (w, h) = (sheet.w, sheet.h);
        let mut c = Canvas::new(w, h, sheet.pixels(), crate::canvas::UNUSED);
        c.paste(&at.1);
        self.paint_bars(&mut c, &at.0, &self.bars, at.2);
        let used = c.used;
        present(self.hwnd, &sheet, self.at, Some(used));
        (self.bars_at, self.sheet) = (Some(at), Some(sheet));
    }

    pub fn paint_bars(&self, c: &mut Canvas, r: &Rect, bars: &[f32; crate::wave::BARS], ink: Colour) {
        let n = bars.len() as f32;
        let each = r.w / n;
        let wide = (each * 0.62).max(1.5);
        for (i, v) in bars.iter().enumerate() {
            let tall = (r.h * v).max(wide.min(3.0 * self.scale));
            c.round(Rect::new(r.x + each * i as f32 + (each - wide) / 2.0, r.y + r.h - tall, wide, tall), wide / 2.0, ink.alpha(0.55 + 0.45 * v));
        }
    }

    /// Bars that move with what is heard, from when they are drawn until the popup goes
    fn wave(&mut self, c: &mut Canvas, r: Rect, t: &Theme) {
        self.bars_at = Some((r, c.copy(&r.grown(1.0)), t.accent));
        self.paint_bars(c, &r, &self.bars, t.accent);
    }

    /// Previous, play or pause, and next
    pub fn control(&self, c: &mut Canvas, b: Rect, k: usize, playing: bool, can: bool, t: &Theme) {
        let s = self.scale;
        if can && self.over(&b) {
            c.round(b, 9.0 * s, t.text.alpha(0.14));
        }
        self.mark(c, b, k, playing, t.text.alpha(if can { 1.0 } else { 0.35 }));
    }

    fn mark(&self, c: &mut Canvas, b: Rect, k: usize, playing: bool, ink: Colour) {
        let s = self.scale;
        let (mx, my) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
        match k {
            0 => {
                c.arrow(mx + 6.0 * s, my - 6.0 * s, -10.0 * s, 12.0 * s, ink);
                c.round(Rect::new(mx - 7.0 * s, my - 6.0 * s, 2.6 * s, 12.0 * s), 0.0, ink);
            }
            1 if playing => {
                c.round(Rect::new(mx - 5.0 * s, my - 6.0 * s, 3.6 * s, 12.0 * s), 0.0, ink);
                c.round(Rect::new(mx + 1.4 * s, my - 6.0 * s, 3.6 * s, 12.0 * s), 0.0, ink);
            }
            1 => c.arrow(mx - 4.0 * s, my - 6.0 * s, 11.0 * s, 12.0 * s, ink),
            _ => {
                c.arrow(mx - 6.0 * s, my - 6.0 * s, 10.0 * s, 12.0 * s, ink);
                c.round(Rect::new(mx + 4.4 * s, my - 6.0 * s, 2.6 * s, 12.0 * s), 0.0, ink);
            }
        }
    }

    pub fn draw(&mut self) {
        self.dirty = false;
        self.bars_at = None;
        self.views.places.clear();
        let Some(mut sheet) = self.sheet.take() else { return };
        let (w, h) = (sheet.w, sheet.h);
        let was = sheet.used;
        let mut c = Canvas::new(w, h, sheet.pixels(), was);
        self.paint(&mut c);
        if self.open {
            // Windows lets clicks through where nothing is drawn, and the dock reaches down to the edge
            let r = self.stretched();
            c.touchable(self.to_window(Rect::new(r.x, r.y, r.w, r.h + self.margin())));
        }
        let used = c.used;
        sheet.used = used;
        // Only what may look different goes to Windows, as the window is much larger than the dock
        let all = std::mem::replace(&mut self.shown_at, Some(self.at)) != Some(self.at);
        present(self.hwnd, &sheet, self.at, (!all).then(|| both(was, used)));
        self.sheet = Some(sheet);
    }

    /// Only the part of the dock that the weather or the pet changed is drawn and shown again
    pub fn draw_part(&mut self, part: [usize; 4]) {
        let Some(mut sheet) = self.sheet.take() else { return };
        let (w, h) = (sheet.w, sheet.h);
        let (x0, y0, x1, y1) = (part[0].min(w), part[1].min(h), part[2].min(w), part[3].min(h));
        if x0 >= x1 || y0 >= y1 {
            self.sheet = Some(sheet);
            return;
        }
        let r = Rect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32);
        let mut c = Canvas::new(w, h, sheet.pixels(), crate::canvas::UNUSED);
        c.set_clip(&r);
        c.wipe(&r);
        self.paint(&mut c);
        if self.open {
            let q = self.stretched();
            c.touchable(self.to_window(Rect::new(q.x, q.y, q.w, q.h + self.margin())));
        }
        let used = c.used;
        sheet.used = both(sheet.used, used); // for the next time all of it is drawn
        present(self.hwnd, &sheet, self.at, Some(both(used, [x0, y0, x1, y1])));
        self.sheet = Some(sheet);
    }

    /// The dock's rounded slab as it is now, and in the window
    pub fn pill_of(&self, g: &Geometry) -> (Rect, Rect) {
        let pill_h = self.pill_height();
        let down = (1.0 - self.slide) * (pill_h + self.margin() + 32.0 * self.scale);
        let (wl, wr) = self.wings();
        let pill = Rect::new(g.left - self.pad() - wl, self.resting().y + down, g.width + self.pad() * 2.0 + wl + wr, pill_h);
        (pill, self.to_window(pill))
    }

    pub fn sky_pill(&self) -> Rect {
        self.pill_of(&self.geometry()).1
    }

    fn paint(&mut self, c: &mut Canvas) {
        let s = self.scale;
        let t = self.theme();
        let g = self.geometry();
        let hot = self.hot();
        let icon = self.icon();
        let (pill, r) = self.pill_of(&g);
        let foot = pill.y + pill.h - 14.0 * s;
        let glass = self.config.glass;
        let solid = if glass { 0.8 } else { self.config.alpha() };
        let along_center = if self.sideways() { r.y + r.h / 2.0 } else { r.x + r.w / 2.0 };
        let lamp = self.row_left() + self.cursor - along_center;
        let drop = self.place_drop(&pill, &g);
        self.kept.get_mut().iter_mut().for_each(|k| k.used = false);
        {
            let glow = t.glow.alpha(if self.effects.light { 0.0 } else { self.dance.amount * (0.3 + 0.7 * self.dance.glow) });
            let high = |part: f32| self.dance.at(part) * self.leap();
            let wave = Wave { position: &self.config.position, high: &high, most: self.leap() * crate::dance::MOST, glow, glow2: t.glow2, scale: s };
            let wave = (self.dance.amount > 0.0).then_some(&wave);
            match wave {
                Some(w) => self.slab_as(r, 22.0, t.surface, self.config.alpha(), solid, &self.config.position, |look, (x, y)| c.lay_wave(look, x, y, r, 22.0 * s, w)),
                None => self.slab_as(r, 22.0, t.surface, self.config.alpha(), solid, &self.config.position, |look, (x, y)| c.lay(look, x, y)),
            }
            if let Some(d) = drop {
                self.pour(c, r, d, &t, solid, wave);
            }
            self.pour_float(c, r, &t, solid, wave);
        }
        if !self.effects.light {
            c.lamp(r, 22.0 * s, lamp, self.mag, t.accent, self.sideways(), s);
        }
        if !self.sky.kind().is_empty() {
            self.sky.draw(c, r, 22.0 * s, &t, s);
        }

        self.hits.clear();
        let was = std::mem::take(&mut self.spots);
        self.draw_mark(c, &g, foot, &t);
        for (i, item) in self.items.clone().iter().enumerate() {
            self.draw_item(c, i, item, &g, foot, hot, &t);
        }
        self.compare_icons(was);
        if let Some((item, at, since)) = self.popping.take() {
            let part = since.elapsed().as_secs_f32() / 0.4;
            if part < 1.0 {
                // It bursts into drops
                let (mx, my, out) = (at.x + at.w / 2.0, at.y + at.h / 2.0, 1.0 - (1.0 - part).powi(3));
                for n in 0..10 {
                    let (sin, cos) = (n as f32 * 0.628 + 0.3).sin_cos();
                    let far = at.w * (0.3 + out * if n % 2 == 0 { 0.95 } else { 0.6 });
                    let d = at.w * if n % 2 == 0 { 0.24 } else { 0.16 } * (1.0 - part);
                    let drop = Rect::new(mx + cos * far - d / 2.0, my + sin * far + at.w * 0.3 * part * part - d / 2.0, d, d);
                    c.round(drop, d / 2.0, if n % 2 == 0 { t.accent } else { t.accent2 }.alpha(0.9));
                }
                let part = (part / 0.55).min(1.0);
                let left = 1.0 - part;
                let size = at.w * (0.9 + 0.5 * (1.0 - left.powi(3)));
                if let Some(p) = self.picture_of(&item) {
                    c.picture(&p, Rect::new(at.x + (at.w - size) / 2.0, at.y + (at.h - size) / 2.0, size, size), 0.8 * left * left);
                }
                self.popping = Some((item, at, since));
            }
        }
        self.draw_wings(c, &pill, &t);
        self.draw_pet(c, &pill);
        self.draw_drop(c, &t);
        self.draw_float_here(c, &t);

        if self.drag.is_none() {
            self.row.held = None;
        }
        if let Some(g) = &self.going
            && let Some((part, k)) = g.now()
        {
            if g.shrinks { g.pour.back(c, &g.look, &g.at, part, k) } else { c.picture(&g.look, g.at, k) }
        }

        let popup = !matches!(self.popup, Popup::None);
        let named = hot.filter(|_| !popup && self.drag.is_none() && self.slide > 0.8);
        match named {
            Some(i) => {
                let name = self.name_of(i);
                let r = &g;
                let up = self.bounce(&self.items[i]).0 * s + self.ride(r, i) + self.row.up(i);
                self.label.set(Some(name), r.left + r.centres[i], foot - icon * r.scales[i] - up);
            }
            None => self.label.set(None, 0.0, 0.0),
        }
        if !self.animates() || popup {
            self.label.still();
        }
        if self.label.shown.at > 0.0 {
            let name = self.label.name.clone();
            let k = self.label.shown.at.min(1.0);
            let ink = self.words.within(&name, 13.0 * s, 400, 420.0 * s);
            let (lw, lh) = (ink.w as f32 + 24.0 * s, 30.0 * s);
            let (fw, fh) = if self.sideways() { (lh, lw) } else { (lw, lh) };
            let r = self.to_window(Rect::new(self.label.at() - fw / 2.0, self.label.foot - fh - (10.0 - 5.0 * (1.0 - k)) * s, fw, fh));
            let r = Rect::new(r.x.clamp(0.0, (c.w as f32 - r.w).max(0.0)), r.y, r.w, r.h);
            if k >= 1.0 {
                self.tip(c, r, &ink, &t);
            } else {
                // Drawn aside, as only some of it is there
                let (gx, gy) = ((r.x - 12.0 * s).floor(), (r.y - 12.0 * s).floor());
                let mut look = Picture::new((r.w + 25.0 * s) as usize, (r.h + 25.0 * s) as usize);
                let (lw, lh) = (look.w, look.h);
                self.tip(&mut Canvas::new(lw, lh, &mut look.px, crate::canvas::UNUSED), Rect::new(r.x - gx, r.y - gy, r.w, r.h), &ink, &t);
                c.picture(&look, Rect::new(gx, gy, lw as f32, lh as f32), k);
            }
        }
        if self.keys && !popup {
            self.draw_field(c, foot, &t);
        }
        let now = std::time::Instant::now();
        let (what, along) = match &self.popup {
            Popup::None => ("", 0.0),
            Popup::Start(_) => ("start", 0.0),
            Popup::Preview { along, .. } => ("preview", *along),
            Popup::Menu { along, .. } => ("menu", *along),
            Popup::Stack { along, .. } => ("stack", *along),
            Popup::Group { along, .. } => ("group", *along),
            Popup::Tool { along, .. } => ("tool", *along),
            #[allow(unreachable_patterns)]
            _ => ("other", 0.0),
        };
        self.coming.set(what, along, what == "preview", now);
        // Where the dock will be, or all of it would be drawn anew for each step the dock comes up
        let rest = self.resting();
        let foot = rest.y + rest.h - 14.0 * s;
        let coming = self.coming.time(now).filter(|_| what == "start" && self.animates());
        if coming.is_none() {
            self.coming.look = None;
        }
        if let Some(time) = coming {
            let k = self.coming.shown(now);
            self.coming.large = None;
            if self.coming.look.as_ref().is_none_or(|l| l.again) {
                self.coming.look = Some(self.look_of_popup(c.w, c.h, foot, &t));
            }
            let r = self.popup_rect.unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
            let along = g.left + g.centres.first().copied().unwrap_or(0.0);
            let from = self.to_window(Rect::new(along, foot - icon, 0.0, 0.0));
            let from = if self.sideways() { (from.x, from.y.clamp(r.y, r.y + r.h)) } else { (from.x.clamp(r.x, r.x + r.w), from.y) };
            self.coming.icon = from;
            let pour = crate::lively::Pour { r, icon: from, down: self.down() };
            if let Some(l) = &self.coming.look {
                let at = Rect::new(l.at.0, l.at.1, l.look.w as f32, l.look.h as f32);
                pour.lay(c, &l.look, &at, ((time / 0.24).min(1.0), crate::moves::swell(time, 0.2)), k);
                self.hits = l.hits.clone();
                for kept in self.kept.get_mut().iter_mut().filter(|k| l.slabs.contains(&k.key)) {
                    kept.used = true;
                }
            }
        } else if popup && self.animates() {
            let at = self.coming.along(now);
            let (k, time) = (self.coming.shown(now), self.coming.time(now));
            if let Popup::Preview { along, .. } = &mut self.popup {
                *along = at;
            }
            let before = time.map(|_| c.copy(&Rect::new(0.0, 0.0, c.w as f32, c.h as f32)).2);
            let before = before.zip(time);
            self.coming.large = None;
            self.draw_popup(c, foot, &t);
            if let Popup::Preview { along: a, .. } = &mut self.popup {
                *a = along;
            }
            {
                let r = (self.popup_rect.unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0)));
                // Out of the icon it belongs to
                let along = if what == "start" { g.left + g.centres.first().copied().unwrap_or(0.0) } else { at };
                let from = self.to_window(Rect::new(along, foot - icon, 0.0, 0.0));
                let from = if self.sideways() { (from.x, from.y.clamp(r.y, r.y + r.h)) } else { (from.x.clamp(r.x, r.x + r.w), from.y) };
                self.coming.icon = from;
                let area = r.grown(44.0 * s);
                match before {
                    // Windows draws the pictures in the previews itself, on top, and can only make them larger
                    Some((before, time)) if what == "preview" => {
                        let large = crate::moves::swell(time, 0.72);
                        self.coming.large = Some(large);
                        crate::lively::come(c, &before, &area, k, (0.0, 0.0), large, from);
                    }
                    Some((before, time)) => {
                        let pour = crate::lively::Pour { r, icon: from, down: self.down() };
                        crate::lively::through(c, &before, &area, k, pour.source((time / 0.24).min(1.0), crate::moves::swell(time, 0.2)));
                    }
                    None => {}
                }
            }
        } else if popup {
            self.draw_popup(c, foot, &t);
        }
        self.kept.get_mut().retain(|k| k.used);
    }

    /// The popup by itself, to be moved as a picture
    fn look_of_popup(&mut self, w: usize, h: usize, foot: f32, t: &Theme) -> crate::lively::Look {
        let before: Vec<[f32; 22]> = self.kept.borrow().iter().filter(|k| k.used).map(|k| k.key).collect();
        let mut all = Picture::new(w, h);
        let mut c = Canvas::new(w, h, &mut all.px, crate::canvas::UNUSED);
        self.start_waits = false;
        self.draw_popup(&mut c, foot, t);
        let r = self.popup_rect.unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0)).grown(44.0 * self.scale);
        let (x, y, look) = c.copy(&r);
        let slabs = self.kept.borrow().iter().filter(|k| k.used && !before.contains(&k.key)).map(|k| k.key).collect();
        crate::lively::Look { at: (x as f32, y as f32), look, hits: self.hits.clone(), slabs, again: self.start_waits }
    }

    /// The drop that comes out of the dock's glass. Once it rests it is kept too
    fn pour(&self, c: &mut Canvas, slab: Rect, drop: Rect, t: &Theme, solid: f32, wave: Option<&Wave>) {
        let s = self.scale;
        let behind = self.behind.as_ref().filter(|_| self.glassy()).map(|b| (&b.0, &b.1, b.2));
        let packed = [t.surface.0, t.surface.1, t.surface.2].iter().fold(0.0, |n, v| n * 256.0 + (v * 255.0).round());
        let mut key = [0.0; 22];
        key[..12].copy_from_slice(&[if behind.is_some() { -2.0 } else { -1.0 }, slab.x, slab.y, slab.w, slab.h, drop.x, drop.y, drop.w, drop.h, packed, self.config.alpha(), solid]);
        let rests = wave.is_none() && !self.told.moving;
        if rests && let Some(k) = self.kept.borrow_mut().iter_mut().find(|k| k.key == key) {
            k.used = true;
            c.put(&k.look, k.at.0 as usize, k.at.1 as usize);
            return;
        }
        let p = Pour {
            slab,
            radius: 22.0 * s,
            drop,
            round: (24.0 * s).min(drop.w.min(drop.h) / 2.0),
            goo: self.told.blob.goo(self.dance.amount) * s,
            behind,
            tint: t.surface,
            amount: self.config.alpha(),
            solid,
            line: t.text.alpha(0.13),
            wave,
            scale: s,
            neck: &[],
            into: None,
            lit: None,
        };
        c.pour(&p);
        if rests {
            let (x, y, look) = c.copy(&p.area());
            self.kept.borrow_mut().push(Layer { key, used: true, at: (x as i32, y as i32), look });
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// The tile behind the app in use, and the bar under it, which go over from the one before
    fn draw_mark(&mut self, c: &mut Canvas, g: &Geometry, foot: f32, t: &Theme) {
        let icon = self.icon();
        let on = self.items.iter().enumerate().find(|(_, item)| self.in_use(item) && !(item.pinned && self.drag.as_ref().is_some_and(|d| *d == item.app.path)));
        let Some((i, item)) = on.map(|(i, item)| (i, item.clone())) else {
            self.row.mark.set(None);
            return self.draw_mark_at(c, foot, icon, 0.0, 0, t);
        };
        let x = g.left + g.centres[i];
        let x = x + self.aside(x - self.row_left() - self.cursor);
        self.row.mark.set(Some((&crate::dock::row_key(&item), x)));
        if !self.animates() {
            self.row.mark.still();
        }
        // It stays on the dock when its icon hops
        let up = self.ride(g, i);
        self.draw_mark_at(c, foot, icon * g.scales[i], up, item.windows.len().min(3), t);
    }

    fn draw_mark_at(&mut self, c: &mut Canvas, foot: f32, size: f32, up: f32, windows: usize, t: &Theme) {
        let (s, k) = (self.scale, self.row.mark.shown.at.clamp(0.0, 1.0));
        if k < 0.01 || size < 2.0 {
            return;
        }
        let (x, w) = self.row.mark.span(size + 8.0 * s);
        // As something that is stretched, it is thinner meanwhile
        let thin = ((w / (size + 8.0 * s) - 1.0).max(0.0) * 0.16).min(0.3) * size;
        let tile = self.to_window(Rect::new(x, foot - size - up - 4.0 * s + thin / 2.0, w, size + 8.0 * s - thin));
        let radius = (self.icon() * 0.24).max(8.0 * s);
        c.round_linear(tile, radius, t.accent.alpha(k * 0.2), t.accent2.alpha(k * 0.08), self.down());
        c.outline(tile, radius, s.max(1.0), t.accent.alpha(k * 0.22));
        let (x, w) = self.row.mark.span(16.0 * s * k);
        // The dots of its other windows are beside it
        let x = x - windows.saturating_sub(1) as f32 * 3.5 * s;
        c.round_linear(self.to_window(Rect::new(x, foot + 6.0 * s, w, 4.0 * s)), 2.0 * s, t.accent.alpha(k), t.accent2.alpha(k), self.along());
    }

    fn draw_item(&mut self, c: &mut Canvas, i: usize, item: &Item, g: &Geometry, foot: f32, hot: Option<usize>, t: &Theme) {
        let (s, icon) = (self.scale, self.icon());
        let x = g.left + g.centres[i];
        let mut x = x + self.aside(x - self.row_left() - self.cursor);
        if item.kind == Kind::Divider {
            let w = (1.5 * s).max(1.0);
            let h = icon * 0.72;
            let top = foot - icon / 2.0 - h / 2.0;
            let r = self.to_window(Rect::new(x - w / 2.0, top, w, h));
            c.fade(r, w / 2.0, t.text.alpha(0.34), !self.sideways());
            return;
        }
        let dragged = item.pinned && self.drag.as_ref().is_some_and(|d| *d == item.app.path);
        let size = icon * g.scales[i] * if dragged { 1.0 + 0.1 * self.row.grip.at } else { 1.0 };
        if !dragged && self.row.held.is_some() {
            let was = self.row.off(i);
            self.row.let_go(i, &crate::dock::row_key(item), (x, foot - size / 2.0));
            x += self.row.off(i) - was;
        }
        let (high, landed) = self.bounce(item);
        let bounce = high * s + self.ride(g, i) + self.row.up(i);
        let flat = self.squash(item) + landed;
        // Up from behind the edge while the dock comes up
        let sunk = (1.0 - self.row.here(i)).max(0.0) * icon * 0.35;
        // Wider as it is flatter, as there is as much of it
        let broad = size * (1.0 + flat * 0.6);
        let mut at = self.to_window(Rect::new(x - broad / 2.0, foot - size * (1.0 - flat) - bounce + sunk, broad, size * (1.0 - flat)));
        if self.animates()
            && let Some((p, since)) = &self.launching
            && *p == item.app.path
        {
            // Rings go out from one that starts
            for wait in [0.0, 0.16] {
                let part = (since.elapsed().as_secs_f32() - wait) / 0.55;
                if (0.0..1.0).contains(&part) {
                    let out = 1.0 - (1.0 - part).powi(3);
                    let ring = self.to_window(Rect::new(x - size / 2.0, foot - size, size, size)).grown(26.0 * s * out);
                    c.outline(ring, icon * 0.24 + 24.0 * s * out, (4.0 * (1.0 - part)).max(0.6) * s, t.accent.alpha(0.85 * (1.0 - part)));
                }
            }
        }
        if drop_target(self, item) {
            c.round(at.grown(6.0 * s), 14.0 * s, t.accent.alpha(0.22));
            c.outline(at.grown(6.0 * s), 14.0 * s, 1.5 * s, t.accent);
        }
        let active = self.in_use(item);
        let lit = self.row.lit(i).filter(|_| self.animates()).unwrap_or(active as u8 as f32);
        // A tile behind what the pointer is on where that doesn't grow
        let pointed = hot == Some(i) && !self.config.magnify && !self.keys && self.drag.is_none();
        if pointed {
            let tile = at.grown(4.0 * s);
            let radius = (icon * 0.24).max(8.0 * s);
            c.round_linear(tile, radius, t.accent.alpha(0.26), t.accent2.alpha(0.16), self.down());
            c.outline(tile, radius, s.max(1.0), t.accent.alpha(0.22));
        }
        if dragged {
            let was = self.row.held.replace((crate::dock::row_key(item), self.laid(self.pointer))).map(|h| h.1);
            let (mut w, mut h) = (size, size);
            if let Some(was) = was.filter(|_| self.animates()) {
                // Stretched along the way it is going
                let now = self.laid(self.pointer);
                let flow = &mut self.row.flow;
                *flow = (flow.0 + (now.0 - was.0).abs() * 0.35, flow.1 + (now.1 - was.1).abs() * 0.35);
                let by = ((flow.0 - flow.1) / size).clamp(-1.0, 1.0) * 0.26;
                (w, h) = if self.sideways() { (size * (1.0 - by * 0.7), size * (1.0 + by)) } else { (size * (1.0 + by), size * (1.0 - by * 0.7)) };
            }
            at = Rect::new(self.pointer.0 - w / 2.0, self.pointer.1 - h / 2.0, w, h);
            if self.dragged_out() {
                let ink = self.words.get("Remove", 13.0 * s, 400);
                let r = Rect::new(self.pointer.0 - ink.w as f32 / 2.0 - 12.0 * s, at.y - 38.0 * s, ink.w as f32 + 24.0 * s, 30.0 * s);
                c.round(r, 15.0 * s, t.raised.alpha(0.95));
                c.ink(&ink, r.x + 12.0 * s, r.y + (r.h - ink.h as f32) / 2.0, t.text);
            }
        }
        if self.keys && hot == Some(i) {
            let ring = at.grown(6.0 * s);
            c.round(ring, 14.0 * s, t.text.alpha(0.16));
            c.outline(ring, 14.0 * s, 1.5 * s, t.accent.alpha(0.9));
        }
        self.spots.push((item.clone(), at));
        if size < 2.0 {
            return; // it has only just come
        }
        let bar = lit;
        let playing = self.playing();
        let base = ((icon * self.config.scale()).ceil() as usize).max(1);
        let lit = hot == Some(i);
        let open = matches!(self.popup, Popup::Start(_));
        match &item.kind {
            Kind::Start => {
                let turn = self.turn.at;
                let still = turn == open as u8 as f32;
                let mut own = self.own.borrow_mut();
                let p = if still { own.start(&self.config.start_icon, base, t, lit, open) } else { own.turning(&self.config.start_icon, base, t, lit, turn) };
                drop(own);
                c.picture(&p, at, 1.0);
            }
            Kind::Search => {
                let p = self.own.borrow_mut().search(base, t, lit);
                c.picture(&p, at, 1.0);
            }
            Kind::Folder => {
                let p = self.own.borrow_mut().folder(base, t);
                c.picture(&p, at, 1.0);
            }
            Kind::Bin => {
                let p = self.own.borrow_mut().bin(self.bin_full, base, t);
                c.picture(&p, at, 1.0);
            }
            Kind::Web(_) => magnifier(c, at, t.muted),
            Kind::Timer(_) | Kind::Countdown => {
                let (left, all) = self.countdown.map_or((1.0, 1.0), |c| (c.left(), c.length as f32));
                let part = if item.kind == Kind::Countdown { left / all } else { 1.0 };
                dial(c, at, part, t);
                if item.kind == Kind::Countdown {
                    let says = if left > 0.0 { search::clock(left.ceil() as u32) } else { "Done".into() };
                    self.say(c, &says, at.x + size / 2.0, at.y + size / 2.0, 12.0 * g.scales[i], 600, t.text, size, Side::Middle);
                }
            }
            Kind::Do(_) => power(c, at, t),
            Kind::Setting(_) => self.gear(c, at, t),
            Kind::Answer(_) => {
                c.round(at.grown(-3.0 * s), size * 0.24, t.accent);
                let ink = self.words.get("=", icon * 0.9, 600);
                let on = if t.accent.lightness() > 0.6 { Colour::hex(0x111114) } else { Colour::hex(0xffffff) };
                c.ink(&ink, at.x + (size - ink.w as f32) / 2.0, at.y + (size - ink.h as f32) / 2.0, on);
            }
            Kind::Tool(tool) => self.tool_icon(c, at, *tool, &t),
            Kind::Media => {
                let r = at.grown(-size * 0.06);
                // While the drop has it, there is only a place for it here
                let here = self.cover_here();
                if here < 1.0 {
                    c.round(r, r.w * 0.22, t.text.alpha(0.07 * (1.0 - here)));
                }
                match playing.as_ref().and_then(|p| p.art.clone()) {
                    Some(p) => c.framed(&p, r, r.w * 0.22, here * if playing.as_ref().is_some_and(|p| p.playing) { 1.0 } else { 0.6 }),
                    None => {
                        c.round(r, r.w * 0.22, t.raised.alpha(here));
                        let ink = self.words.get("\u{266a}", icon * 0.6, 400);
                        c.ink(&ink, at.x + (size - ink.w as f32) / 2.0, at.y + (size - ink.h as f32) / 2.0, t.muted.alpha(here));
                    }
                }
                if let Some(p) = playing.filter(|p| p.length > 0.0) {
                    let r = Rect::new(at.x + size * 0.08, at.y + size - 7.0 * s, size * 0.84, 6.0 * s);
                    c.round(r, 3.0 * s, t.surface.alpha(0.85 * here));
                    c.round(Rect::new(r.x + s, r.y + s, ((r.w - 2.0 * s) * p.now() / p.length).max(4.0 * s), 4.0 * s), 2.0 * s, t.accent.alpha(here));
                }
            }
            Kind::Group(_) => {
                let apps = self.group_apps(&item.app.name);
                let radius = (size * 0.28).min(12.0 * s);
                c.round(at, radius, t.text.alpha(if item.hidden() { 0.05 } else { 0.09 }));
                c.outline(at, radius, (size * 0.02).max(1.0), t.text.alpha(0.14));
                let inset = size * 0.12;
                let gap = (size * 0.06).max(2.0 * s);
                let small = (size - inset * 2.0 - gap) / 2.0;
                for (k, app) in apps.iter().take(4).enumerate() {
                    let px = at.x + inset + (k % 2) as f32 * (small + gap);
                    let py = at.y + inset + (k / 2) as f32 * (small + gap);
                    let b = Rect::new(px, py, small, small);
                    match self.picture_for(&app.path, &app.program) {
                        Some(p) => c.picture(&p, b, if item.hidden() { 0.65 } else { 1.0 }),
                        None => c.round(b, small * 0.2, t.muted.alpha(0.35)),
                    }
                }
            }
            _ => match self.picture_of(item) {
                Some(p) => c.picture(&p, at, if dragged { 0.8 } else if item.hidden() { 0.65 } else { 1.0 }),
                None => c.round(at.grown(-3.0 * s), size * 0.24, t.muted.alpha(0.5)),
            },
        }
        if let Some((loud, muted)) = self.loudness(item).filter(|l| l.1 || l.0 > 0.01) {
            let r = Rect::new(at.x - 5.0 * s, at.y - 4.0 * s, 20.0 * s, 20.0 * s);
            c.round(r, 10.0 * s, t.raised);
            let (mx, my) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            if muted {
                c.round(Rect::new(mx - 5.0 * s, my - 2.0 * s, 4.0 * s, 4.0 * s), 0.0, t.text);
                c.round(Rect::new(mx - 2.0 * s, my - 4.5 * s, 3.0 * s, 9.0 * s), s, t.text);
                c.line((mx - 5.0 * s, my - 5.0 * s), (mx + 5.0 * s, my + 5.0 * s), 1.8 * s, t.text);
            } else {
                for (k, shape) in [0.55, 1.0, 0.7].iter().enumerate() {
                    let tall = (3.0 + 9.0 * loud * shape) * s;
                    c.round(Rect::new(mx + (k as f32 * 4.5 - 5.75) * s, my - tall / 2.0, 2.5 * s, tall), 1.25 * s, t.text);
                }
            }
        }
        if let Some(v) = self.turned(item) {
            let r = Rect::new(at.x + size * 0.08, at.y + size - 9.0 * s, size * 0.84, 8.0 * s);
            c.round(r, 4.0 * s, t.surface.alpha(0.9));
            c.round(Rect::new(r.x + s, r.y + s, (r.w - 2.0 * s) * v, 6.0 * s), 3.0 * s, t.accent);
        }
        // What the app would show on the taskbar: how far something is, and how many are unread
        let badge = |f: fn(&tray::Badge) -> bool| item.windows.iter().filter_map(|w| self.badges.get(&w.handle)).find(|b| f(b)).cloned();
        if let Some(b) = badge(|b| b.state > 0) {
            let r = Rect::new(at.x + size * 0.08, at.y + size - 7.0 * s, size * 0.84, 6.0 * s);
            let colour = match b.state {
                4 => t.badge,
                8 => t.muted,
                _ => t.accent,
            };
            c.round(r, 3.0 * s, t.surface.alpha(0.85));
            // Without saying how far it is, it only says that it's busy
            let (part, k) = if b.state == 1 { (1.0, 0.5) } else { (b.part, 1.0) };
            c.round(Rect::new(r.x + s, r.y + s, ((r.w - 2.0 * s) * part).max(4.0 * s), 4.0 * s), 2.0 * s, colour.alpha(k));
        }
        if let Some(p) = badge(|b| b.picture.is_some()).and_then(|b| b.picture) {
            let wide = (size * 0.42).max(14.0 * s);
            c.picture(&p, Rect::new(at.x + size - wide + 3.0 * s, at.y - 3.0 * s, wide, wide), 1.0);
        }
        if !item.windows.is_empty() {
            let wanted = self.wanting.iter().any(|h| item.windows.iter().any(|w| w.handle == *h));
            let colour = if wanted { t.badge } else if active { t.accent } else { t.text.alpha(if self.config.glass { 0.85 } else { 0.6 }) };
            // A dot for each window, up to three, of which a bar stands for the one in use
            let n = item.windows.len().min(3);
            let first = 4.0 + 12.0 * bar;
            let mut along = x - (first + (n - 1) as f32 * 7.0) * s / 2.0;
            for k in 0..n {
                let wide = if k == 0 { first } else { 4.0 } * s;
                let r = self.to_window(Rect::new(along, foot + 6.0 * s, wide, 4.0 * s));
                if k == 0 && bar > 0.01 && !wanted {
                    // The bar is drawn on its own, as it comes from the app before
                    c.round(r, 2.0 * s, t.text.alpha(0.6 * (1.0 - bar).max(0.0)));
                } else {
                    c.round(r, 2.0 * s, if k > 0 && active { colour.alpha(0.6) } else { colour });
                }
                along += wide + 3.0 * s;
            }
        }
    }

    fn tool_icon(&self, c: &mut Canvas, r: Rect, tool: crate::tools::Tool, t: &Theme) {
        let s = self.scale;
        let tile = r.grown(-3.0 * s);
        let tile_alpha = if tool == crate::tools::Tool::Shelf && self.files_over { 0.32 } else { 0.16 };
        c.round(tile, r.w * 0.24, t.accent.alpha(tile_alpha));
        match tool {
            crate::tools::Tool::Shelf => {
                let full = !self.tools.shelf.files.is_empty();
                let ink = t.accent;
                for row in 0..2 {
                    let y = r.y + r.h * (0.46 + row as f32 * 0.26);
                    c.round(Rect::new(r.x + r.w * 0.22, y, r.w * 0.56, 2.2 * s), 1.1 * s, ink);
                    let n = if full && row == 0 { 3 } else { 2 };
                    for k in 0..n {
                        let w = r.w * 0.10;
                        let x = r.x + r.w * 0.27 + k as f32 * r.w * 0.16;
                        let tall = r.h * if k == 1 { 0.20 } else { 0.16 };
                        c.round(Rect::new(x, y - tall, w, tall), 1.0 * s, ink.alpha(0.75));
                    }
                }
            }
            crate::tools::Tool::Weather => {
                let (code, day) = self.tools.weather.now.as_ref().map_or((2, true), |n| (n.code, n.day));
                self.weather_icon(c, r.grown(-2.0 * s), code, day, t);
            }
            crate::tools::Tool::Stats => {
                let base = r.y + r.h * 0.74;
                for (i, h) in [0.24, 0.42, 0.32, 0.56].into_iter().enumerate() {
                    let w = r.w * 0.11;
                    let x = r.x + r.w * 0.26 + i as f32 * r.w * 0.135;
                    let tall = r.h * h;
                    c.round(Rect::new(x, base - tall, w, tall), w / 2.0, t.accent.alpha(0.9));
                }
            }
            crate::tools::Tool::Clipboard => {
                let board = Rect::new(r.x + r.w * 0.28, r.y + r.h * 0.26, r.w * 0.44, r.h * 0.54);
                c.outline(board, board.w * 0.16, 2.4 * s, t.accent);
                c.round(Rect::new(board.x + board.w * 0.28, board.y - r.h * 0.06, board.w * 0.44, r.h * 0.13), 1.8 * s, t.accent);
                for i in 0..2 {
                    let y = board.y + board.h * (0.38 + i as f32 * 0.28);
                    c.round(Rect::new(board.x + board.w * 0.2, y, board.w * 0.6, 1.8 * s), 0.9 * s, t.accent.alpha(0.85));
                }
            }
        }
    }

    fn weather_icon(&self, c: &mut Canvas, r: Rect, code: i32, day: bool, t: &Theme) {
        use crate::weather::WeatherIcon;
        let s = self.scale;
        let ink = t.accent;
        let cloud_ink = t.text.alpha(0.78);
        match crate::weather::icon(code, day) {
            WeatherIcon::Clear => sun(c, r, ink, s),
            WeatherIcon::Night => {
                let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                let rad = r.w.min(r.h) * 0.28;
                c.round(Rect::new(cx - rad, cy - rad, rad * 2.0, rad * 2.0), rad, ink);
                for (dx, dy, k) in [(-0.34, -0.34, 0.10), (0.30, -0.20, 0.07), (0.22, 0.32, 0.06)] {
                    let z = r.w * k;
                    c.round(Rect::new(cx + r.w * dx, cy + r.h * dy, z, z), z / 2.0, ink.alpha(0.75));
                }
            }
            WeatherIcon::Partly => {
                sun(c, Rect::new(r.x + r.w * 0.30, r.y + r.h * 0.0, r.w * 0.66, r.h * 0.66), ink, s);
                cloud(c, Rect::new(r.x + r.w * 0.04, r.y + r.h * 0.36, r.w * 0.74, r.h * 0.58), cloud_ink);
            }
            WeatherIcon::Cloud => cloud(c, Rect::new(r.x + r.w * 0.06, r.y + r.h * 0.15, r.w * 0.88, r.h * 0.66), cloud_ink),
            WeatherIcon::Fog => {
                cloud(c, Rect::new(r.x + r.w * 0.06, r.y + r.h * 0.08, r.w * 0.88, r.h * 0.58), cloud_ink);
                for i in 0..2 {
                    let y = r.y + r.h * (0.74 + i as f32 * 0.14);
                    c.round(Rect::new(r.x + r.w * 0.16, y, r.w * 0.68, 2.0 * s), s, cloud_ink.alpha(0.7));
                }
            }
            WeatherIcon::Rain => {
                cloud(c, Rect::new(r.x + r.w * 0.06, r.y + r.h * 0.04, r.w * 0.88, r.h * 0.62), cloud_ink);
                for i in 0..3 {
                    let x = r.x + r.w * (0.28 + i as f32 * 0.20);
                    c.line((x + r.w * 0.05, r.y + r.h * 0.72), (x - r.w * 0.03, r.y + r.h * 0.94), 2.0 * s, ink);
                }
            }
            WeatherIcon::Snow => {
                cloud(c, Rect::new(r.x + r.w * 0.06, r.y + r.h * 0.04, r.w * 0.88, r.h * 0.62), cloud_ink);
                for i in 0..3 {
                    let x = r.x + r.w * (0.28 + i as f32 * 0.20);
                    let d = r.w * 0.08;
                    c.round(Rect::new(x - d / 2.0, r.y + r.h * 0.80, d, d), d / 2.0, ink);
                }
            }
            WeatherIcon::Storm => {
                cloud(c, Rect::new(r.x + r.w * 0.06, r.y + r.h * 0.02, r.w * 0.88, r.h * 0.62), cloud_ink);
                let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.62);
                c.line((x + r.w * 0.04, y), (x - r.w * 0.08, y + r.h * 0.20), 2.4 * s, ink);
                c.line((x - r.w * 0.08, y + r.h * 0.20), (x + r.w * 0.06, y + r.h * 0.20), 2.4 * s, ink);
                c.line((x + r.w * 0.06, y + r.h * 0.20), (x - r.w * 0.04, y + r.h * 0.40), 2.4 * s, ink);
            }
        }
    }

    fn draw_field(&mut self, c: &mut Canvas, foot: f32, t: &Theme) {
        let s = self.scale;
        let hint = self.query.is_empty();
        let words = match (hint, self.adding) {
            (false, _) => self.query.clone(),
            (_, true) => "Type an app, website or path to add".into(),
            _ => "Type to search".into(),
        };
        let ink = self.words.within(&words, 16.0 * s, 400, 600.0 * s);
        let (fw, fh) = ((ink.w as f32 + 40.0 * s).max(180.0 * s), 38.0 * s);
        let (across, tall) = if self.sideways() { (fh, fw) } else { (fw, fh) };
        let room = if self.sideways() { 190.0 } else { 54.0 };
        let middle = self.row_left() + self.row() / 2.0;
        let r = self.to_window(Rect::new(middle - across / 2.0, foot - self.icon() * self.config.scale() - room * s - tall, across, tall));
        self.slab(c, r, 19.0, t.raised, 0.74, 0.97);
        let x = r.x + (fw - ink.w as f32) / 2.0;
        c.ink(&ink, x, r.y + (fh - ink.h as f32) / 2.0, if hint { t.muted } else { t.text });
        let caret = if hint { x - 4.0 * s } else { x + ink.w as f32 + 2.0 * s };
        c.round(Rect::new(caret, r.y + 10.0 * s, 1.5 * s, fh - 20.0 * s), 0.0, t.accent);
    }

    /// Where a popup of this size goes, in window coordinates
    pub fn popup_at(&self, across: f32, tall: f32, foot: f32, along: f32) -> Rect {
        let (fw, fh) = if self.sideways() { (tall, across) } else { (across, tall) };
        let x = (along - fw / 2.0).min(self.length() - fw).max(0.0);
        self.to_window(Rect::new(x, foot - self.icon() * self.config.scale() - fh - 6.0 * self.scale, fw, fh))
    }

    pub fn over(&self, r: &Rect) -> bool {
        r.holds(self.pointer.0, self.pointer.1)
    }

    fn draw_popup(&mut self, c: &mut Canvas, foot: f32, t: &Theme) {
        let s = self.scale;
        let mut popup = std::mem::replace(&mut self.popup, Popup::None);
        let mut hits: Hits = Vec::new();
        let r = match &mut popup {
            Popup::None => return,
            Popup::Menu { rows, along, chosen } => {
                let tall: f32 = rows.iter().map(crate::dock::Row::tall).sum::<f32>() + 12.0;
                let mut tip = None;
                let r = self.popup_at(264.0 * s, tall * s, foot, *along);
                self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
                let mut y = r.y + 6.0 * s;
                for (i, row) in rows.iter().enumerate() {
                    if row.text.is_empty() {
                        c.round(Rect::new(r.x + 14.0 * s, y + 4.0 * s, r.w - 28.0 * s, s.max(1.0)), 0.0, t.text.alpha(0.1));
                        y += 9.0 * s;
                        continue;
                    }
                    if row.heading {
                        self.say(c, &row.text, r.x + 17.0 * s, y + 14.0 * s, 11.5, 600, t.muted, r.w - 34.0 * s, Side::Left);
                        y += row.tall() * s;
                        continue;
                    }
                    let at = Rect::new(r.x + 6.0 * s, y, r.w - 12.0 * s, 30.0 * s);
                    if let Some(program) = row.volume.clone() {
                        self.volume_row(c, at, &program, t, &mut hits);
                        y += 30.0 * s;
                        continue;
                    }
                    let on = self.over(&at) || *chosen == Some(i);
                    if on {
                        c.round(at, 7.0 * s, t.text.alpha(0.11));
                    }
                    let mid = y + 15.0 * s;
                    if row.checked {
                        c.line((at.x + 13.0 * s, mid), (at.x + 16.5 * s, mid + 3.5 * s), 1.8 * s, t.accent);
                        c.line((at.x + 16.5 * s, mid + 3.5 * s), (at.x + 22.5 * s, mid - 4.0 * s), 1.8 * s, t.accent);
                    }
                    if let Some(sign) = row.sign().filter(|_| !row.checked) {
                        self.glyph(c, sign, at.x + 18.0 * s, mid, 14.0, t.text.alpha(if on { 0.95 } else { 0.7 }));
                    }
                    let room = at.w - if row.swatch.is_some() { 72.0 } else { 46.0 } * s;
                    if on && self.words.get(&row.text, 13.0 * s, 400).w as f32 > room {
                        tip = Some((at, row.text.clone()));
                    }
                    self.say(c, &row.text, at.x + 36.0 * s, mid, 13.0, 400, t.text, room, Side::Left);
                    if let Some(sw) = row.swatch {
                        let dot = Rect::new(at.x + at.w - 26.0 * s, mid - 8.0 * s, 16.0 * s, 16.0 * s);
                        c.round(dot, 8.0 * s, sw);
                        c.outline(dot, 8.0 * s, 1.0, t.muted);
                    }
                    hits.push((at, Do::Row(i)));
                    y += 30.0 * s;
                }
                self.tell_name(c, &r, tip, t);
                r
            }
            Popup::Stack { files, along, chosen, first, .. } => {
                let shown = files.len().min(16);
                let rows = shown.div_ceil(4);
                let tall = if files.is_empty() { 60.0 } else { rows as f32 * 104.0 } + 42.0;
                let r = self.popup_at(412.0 * s, tall * s, foot, *along);
                self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
                if files.is_empty() {
                    self.say(c, "Empty", r.x + r.w / 2.0, r.y + 36.0 * s, 13.0, 400, t.muted, r.w, Side::Middle);
                }
                let mut tip = None;
                for (k, f) in files.iter().enumerate().skip(*first).take(16) {
                    let n = k - *first;
                    let at = Rect::new(r.x + (6.0 + (n % 4) as f32 * 100.0) * s, r.y + (6.0 + (n / 4) as f32 * 104.0) * s, 100.0 * s, 104.0 * s);
                    if self.over(&at) || self.keys && *chosen == k {
                        c.round(at, 10.0 * s, t.text.alpha(0.12));
                    }
                    if let Some(p) = self.thumb(&f.path) {
                        c.picture(&p, Rect::new(at.x + 22.0 * s, at.y + 8.0 * s, 56.0 * s, 56.0 * s), 1.0);
                    }
                    // Two lines, broken where they fit
                    let (one, two) = self.two_lines(&f.name, 88.0 * s);
                    self.say(c, &one, at.x + at.w / 2.0, at.y + 76.0 * s, 11.0, 400, t.text, 88.0 * s, Side::Middle);
                    self.say(c, &two, at.x + at.w / 2.0, at.y + 90.0 * s, 11.0, 400, t.text, 88.0 * s, Side::Middle);
                    if self.over(&at) && self.words.get(&two, 11.0 * s, 400).w as f32 > 88.0 * s {
                        tip = Some((at, f.name.clone()));
                    }
                    hits.push((at, Do::File(k)));
                }
                let at = Rect::new(r.x + 6.0 * s, r.y + r.h - 36.0 * s, r.w - 12.0 * s, 30.0 * s);
                if self.over(&at) {
                    c.round(at, 8.0 * s, t.text.alpha(0.12));
                }
                self.glyph(c, '\u{e838}', at.x + 18.0 * s, at.y + 15.0 * s, 14.0, t.text.alpha(0.8));
                self.say(c, "Open in File Explorer", at.x + 36.0 * s, at.y + 15.0 * s, 13.0, 400, t.text, at.w, Side::Left);
                hits.push((at, Do::Folder));
                self.tell_name(c, &r, tip, t);
                r
            }
            Popup::Group { name, along, chosen, first } => {
                let apps = self.group_apps(name);
                let rows = apps.len().div_ceil(3).max(1);
                let visible = rows.min(3);
                let tall = 46.0 + visible as f32 * 82.0 + 8.0;
                let r = self.popup_at(264.0 * s, tall * s, foot, *along);
                self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
                let first = (*first).min(rows.saturating_sub(3));
                let mut tip = None;
                self.say(c, name, r.x + 12.0 * s, r.y + 23.0 * s, 15.0, 600, t.text, r.w - 24.0 * s, Side::Left);
                let tile = r.w / 3.0;
                for slot in 0..visible * 3 {
                    let k = first * 3 + slot;
                    let Some(app) = apps.get(k) else { break };
                    let at = Rect::new(r.x + (slot % 3) as f32 * tile, r.y + 42.0 * s + (slot / 3) as f32 * 82.0 * s, tile, 82.0 * s);
                    let on = self.over(&at) || *chosen == Some(k);
                    if on {
                        c.round(at.grown(-2.0 * s), 10.0 * s, t.text.alpha(0.1));
                    }
                    let icon = Rect::new(at.x + at.w / 2.0 - 20.0 * s, at.y + 8.0 * s, 40.0 * s, 40.0 * s);
                    match self.picture_for(&app.path, &app.program) {
                        Some(p) => c.picture(&p, icon, 1.0),
                        None => c.round(icon.grown(-3.0 * s), 9.0 * s, t.muted.alpha(0.4)),
                    }
                    let room = at.w - 10.0 * s;
                    self.say(c, &app.name, at.x + at.w / 2.0, at.y + 62.0 * s, 11.0, 400, t.text, room, Side::Middle);
                    if on && self.words.get(&app.name, 11.0 * s, 400).w as f32 > room {
                        tip = Some((at, app.name.clone()));
                    }
                    hits.push((at, Do::GroupApp(app.path.clone())));
                }
                if rows > visible {
                    let track = Rect::new(r.x + r.w - 6.0 * s, r.y + 46.0 * s, 3.0 * s, (visible as f32 * 82.0 - 8.0) * s);
                    c.round(track, 1.5 * s, t.text.alpha(0.12));
                    let part = visible as f32 / rows as f32;
                    let at = (first as f32 / (rows - visible) as f32) * (1.0 - part);
                    c.round(Rect::new(track.x, track.y + track.h * at, track.w, track.h * part), 1.5 * s, t.accent.alpha(0.8));
                }
                self.tell_name(c, &r, tip, t);
                r
            }
            Popup::Start(m) => self.draw_start(c, m, foot, t, &mut hits),
            Popup::Tool { id, along, chosen, first } => self.draw_tool(c, foot, t, &mut hits, *id, *along, *chosen, *first),
            Popup::Preview { key, along } if key.as_str() == "&media" => self.draw_media(c, foot, *along, t, &mut hits),
            Popup::Preview { key, along } => {
                let key = key.as_str().to_string();
                let along = *along;
                let windows: Vec<Window> = self.items.iter().find(|i| i.key() == key).map(|i| i.windows.clone()).unwrap_or_default();
                let room = if self.sideways() { c.w as f32 - self.margin() - self.pill_height() - self.icon() * (self.config.scale() - 1.0) - 20.0 * s } else { c.w as f32 } - 12.0 * s;
                let windows: Vec<Window> = windows.into_iter().take(((room / (176.0 * s)) as usize).max(1)).collect();
                let most = (340.0 * s).min(room / windows.len().max(1) as f32 - 20.0 * s);
                let high = (most * 0.5625).round();
                let cards: Vec<_> = windows
                    .into_iter()
                    .map(|w| {
                        let size = self.views.size(self.hwnd, w.handle);
                        let ratio = size.map_or(16.0 / 9.0, |z| z.0 / z.1);
                        let wide = most.min(high * ratio);
                        (w, size.is_some(), wide, wide / ratio, wide.max(150.0 * s) + 20.0 * s)
                    })
                    .collect();
                // What it plays, and the buttons for it
                let player = self.media_of(&key);
                let cards_wide = cards.iter().map(|k| k.4).sum::<f32>();
                let across = if player.is_some() { cards_wide.max(300.0 * s) } else { cards_wide } + 8.0 * s;
                let program = self.items.iter().find(|i| i.key() == key).map(|i| i.app.program.clone());
                let volume = program.filter(|p| self.config.sounds && self.app_volume(p).is_some());
                let tall = high + (if player.is_some() { 104.0 } else { 52.0 } + if volume.is_some() { 34.0 } else { 0.0 }) * s;
                let r = self.popup_at(across, tall, foot, along);
                self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
                let icon = self.items.iter().find(|i| i.key() == key).cloned().and_then(|i| self.picture_of(&i));
                let mut x = r.x + (r.w - cards_wide) / 2.0;
                for (w, seen, wide, tall, all) in cards {
                    let at = Rect::new(x, r.y + 4.0 * s, all, high + 44.0 * s);
                    let over = self.over(&at);
                    if over {
                        c.round(at, 11.0 * s, t.text.alpha(0.1));
                    }
                    // Its name above, with the button that closes it
                    let line = at.y + 17.0 * s;
                    let mut from = at.x + 11.0 * s;
                    if let Some(p) = &icon {
                        c.picture(p, Rect::new(from, line - 9.0 * s, 18.0 * s, 18.0 * s), 1.0);
                        from += 25.0 * s;
                    }
                    self.say(c, &w.title, from, line, 12.5, 500, t.text, at.x + all - from - if over { 36.0 } else { 12.0 } * s, Side::Left);
                    hits.push((at, Do::Go(w.clone())));
                    let thumb = Rect::new(at.x + (all - wide) / 2.0, at.y + 34.0 * s + (high - tall) / 2.0, wide, tall);
                    if seen {
                        self.views.places.push((w.handle, thumb));
                    } else {
                        c.round(thumb, 8.0 * s, t.surface);
                        if let Some(p) = &icon {
                            c.picture(p, Rect::new(thumb.x + wide / 2.0 - 24.0 * s, thumb.y + tall / 2.0 - 24.0 * s, 48.0 * s, 48.0 * s), 1.0);
                        }
                    }
                    if over {
                        let b = Rect::new(at.x + all - 32.0 * s, line - 11.0 * s, 24.0 * s, 22.0 * s);
                        let on = self.over(&b);
                        if on {
                            c.round(b, 7.0 * s, t.badge);
                        }
                        cross(c, b, 4.0 * s, 1.5 * s, if on { Colour::hex(0xffffff) } else { t.text });
                        hits.push((b, Do::Close(w)));
                    }
                    x += all;
                }
                if let Some(p) = player {
                    let middle = r.y + high + 76.0 * s;
                    c.round(Rect::new(r.x + 14.0 * s, r.y + high + 50.0 * s, r.w - 28.0 * s, s.max(1.0)), 0.0, t.text.alpha(0.08));
                    let mut from = r.x + 14.0 * s;
                    if let Some(a) = &p.art {
                        c.framed(a, Rect::new(from, middle - 18.0 * s, 36.0 * s, 36.0 * s), 6.0 * s, 1.0);
                        from += 46.0 * s;
                    }
                    // At the right, where they stay when it is paused, so that the same place starts it again
                    let mut to = r.x + r.w - 10.0 * s;
                    for k in (0..3).rev().filter(|k| *k == 1 || p.can[*k]) {
                        to -= 36.0 * s;
                        let b = Rect::new(to, middle - 15.0 * s, 34.0 * s, 30.0 * s);
                        self.control(c, b, k, p.playing, p.can[k], t);
                        if p.can[k] {
                            hits.push((b, Do::Play(p.app.clone(), k)));
                        }
                    }
                    if p.playing && self.config.visualizer {
                        to -= 60.0 * s;
                        self.wave(c, Rect::new(to, middle - 10.0 * s, 52.0 * s, 20.0 * s), t);
                    }
                    let most = to - from - 8.0 * s;
                    let two = !p.artist.is_empty();
                    self.say(c, &p.title, from, middle - if two { 8.0 * s } else { 0.0 }, 12.5, 600, t.text, most, Side::Left);
                    if two {
                        self.say(c, &p.artist, from, middle + 9.0 * s, 11.5, 400, t.muted, most, Side::Left);
                    }
                }
                if let Some(program) = volume {
                    let row = Rect::new(r.x + 8.0 * s, r.y + r.h - 36.0 * s, r.w - 16.0 * s, 28.0 * s);
                    self.volume_row(c, row, &program, t, &mut hits);
                }
                r
            }
        };
        self.popup = popup;
        self.popup_rect = Some(r);
        self.hits = hits;
    }

    fn draw_tool(
        &mut self,
        c: &mut Canvas,
        foot: f32,
        t: &Theme,
        hits: &mut Hits,
        id: crate::tools::Tool,
        along: f32,
        chosen: usize,
        first: usize,
    ) -> Rect {
        let s = self.scale;
        match id {
            crate::tools::Tool::Shelf => {
                let total = self.tools.shelf.files.len();
                let empty = total == 0;
                let visible = total.saturating_sub(first).min(16);
                let rows = visible.div_ceil(4);
                let grid_h = rows as f32 * 104.0 * s;
                let tall = if empty { 96.0 * s } else { grid_h + 38.0 * s };
                let r = self.popup_at(400.0 * s, tall, foot, along);
                self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
                if empty {
                    self.say(c, "Nothing on the shelf", r.x + r.w / 2.0, r.y + 38.0 * s, 13.0, 400, t.text, r.w - 20.0 * s, Side::Middle);
                    self.say(c, "Drop files on it to have them at hand. They stay where they are.", r.x + r.w / 2.0, r.y + 58.0 * s, 12.0, 400, t.muted, r.w - 20.0 * s, Side::Middle);
                    return r;
                }
                let (x0, cell) = (r.x + 6.0 * s, (r.w - 12.0 * s) / 4.0);
                let end = (first + visible).min(total);
                let files: Vec<(usize, String, crate::shelf::Kind)> = (first..end)
                    .map(|i| (i, self.tools.shelf.files[i].clone(), self.tools.shelf.kind(i)))
                    .collect();
                for (i, path, kind) in files {
                    let n = i - first;
                    let at = Rect::new(x0 + (n % 4) as f32 * cell, r.y + (n / 4) as f32 * 104.0 * s, cell, 104.0 * s);
                    let over = self.over(&at);
                    if over || i == chosen && self.keys {
                        c.round(at, 10.0 * s, t.text.alpha(0.12));
                    }
                    let gone = kind == crate::shelf::Kind::Gone;
                    let thumb = Rect::new(at.x + (cell - 56.0 * s) / 2.0, at.y + 8.0 * s, 56.0 * s, 56.0 * s);
                    match self.thumb(&path) {
                        Some(p) => c.picture(&p, thumb, if gone { 0.35 } else { 1.0 }),
                        None => {
                            c.round(thumb.grown(-8.0 * s), 10.0 * s, t.muted.alpha(if gone { 0.15 } else { 0.3 }));
                        }
                    }
                    let name = crate::shelf::name_of(&path);
                    let shown = if gone { format!("{name} is gone") } else { name };
                    let room = cell - 12.0 * s;
                    let (one, two) = self.two_lines(&shown, room);
                    self.say(c, &one, at.x + cell / 2.0, at.y + 74.0 * s, 11.0, 400, if gone { t.muted } else { t.text }, room, Side::Middle);
                    if !two.is_empty() {
                        self.say(c, &two, at.x + cell / 2.0, at.y + 88.0 * s, 11.0, 400, if gone { t.muted } else { t.text }, room, Side::Middle);
                    }
                    hits.push((at, Do::Tool(crate::tools::Action::ShelfFile(i))));
                    let b = Rect::new(at.x + cell - 28.0 * s, at.y + 4.0 * s, 22.0 * s, 22.0 * s);
                    if over {
                        let bon = self.over(&b);
                        if bon {
                            c.round(b, 7.0 * s, t.text.alpha(0.18));
                        }
                        cross(c, b, 4.0 * s, 1.5 * s, t.text);
                    }
                    hits.push((b, Do::Tool(crate::tools::Action::RemoveShelf(i))));
                }
                let foot = r.y + grid_h;
                self.say(c, "Drag them out to other apps", r.x + 10.0 * s, foot + 19.0 * s, 12.0, 400, t.muted, 220.0 * s, Side::Left);
                let label = "Take All Off";
                let ink = self.words.get(label, 12.0 * s, 400);
                let bw = ink.w as f32 + 20.0 * s;
                let at = Rect::new(r.x + r.w - bw - 6.0 * s, foot + 4.0 * s, bw, 28.0 * s);
                let over = self.over(&at);
                c.round(at, 8.0 * s, if over { t.text.alpha(0.16) } else { t.text.alpha(0.08) });
                self.say(c, label, at.x + at.w / 2.0, at.y + at.h / 2.0, 12.0, 400, t.text, at.w - 8.0 * s, Side::Middle);
                hits.push((at, Do::Tool(crate::tools::Action::ClearShelf)));
                r
            }
            crate::tools::Tool::Weather => {
                let now = self.tools.weather.now.clone();
                let place = self.config.weather_place.clone();
                let short = place.as_ref().map_or(String::new(), |p| p.name.split(',').next().unwrap_or(&p.name).trim().to_string());
                let fahrenheit = self.config.weather_fahrenheit;
                let days = if now.is_some() { self.tools.weather.days_ahead() } else { Vec::new() };
                let hours = if now.is_some() { self.tools.weather.ahead() } else { Vec::new() };
                let tall = if now.is_some() { (178.0 + days.len() as f32 * 28.0 + 12.0) * s } else { 104.0 * s };
                let r = self.popup_at(360.0 * s, tall, foot, along);
                self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
                let Some(now) = now else {
                    let message = if place.is_none() {
                        "Which town should this be about?"
                    } else if self.tools.weather.failed {
                        "The weather couldn't be fetched"
                    } else {
                        "Asking for the weather\u{2026}"
                    };
                    self.say(c, message, r.x + r.w / 2.0, r.y + 36.0 * s, 13.0, 400, t.text, r.w - 20.0 * s, Side::Middle);
                    if place.is_none() {
                        let label = "Choose It in the Settings";
                        let ink = self.words.get(label, 12.5 * s, 400);
                        let bw = ink.w as f32 + 28.0 * s;
                        let at = Rect::new(r.x + (r.w - bw) / 2.0, r.y + 58.0 * s, bw, 28.0 * s);
                        let over = self.over(&at);
                        c.round(at, 8.0 * s, if over { t.text.alpha(0.16) } else { t.text.alpha(0.08) });
                        self.say(c, label, at.x + at.w / 2.0, at.y + at.h / 2.0, 12.5, 400, t.text, at.w - 8.0 * s, Side::Middle);
                        hits.push((at, Do::Tool(crate::tools::Action::OpenSettings)));
                    }
                    return r;
                };
                self.weather_icon(c, Rect::new(r.x + 10.0 * s, r.y + 6.0 * s, 60.0 * s, 60.0 * s), now.code, now.day, t);
                self.say(c, &crate::weather::degrees(now.warmth, fahrenheit), r.x + 82.0 * s, r.y + 26.0 * s, 34.0, 500, t.text, 160.0 * s, Side::Left);
                self.say(c, crate::weather::say(now.code), r.x + 84.0 * s, r.y + 56.0 * s, 12.5, 400, t.text, r.w - 94.0 * s, Side::Left);
                {
                    let ink = self.words.within(&short, 13.0 * s, 600, r.w - 190.0 * s);
                    c.ink(&ink, r.x + r.w - 10.0 * s - ink.w as f32, r.y + 16.0 * s - ink.h as f32 / 2.0, t.text);
                }
                if let Some(day) = days.first() {
                    let said = format!("{} to {}", crate::weather::degrees(day.low, fahrenheit), crate::weather::degrees(day.high, fahrenheit));
                    let ink = self.words.within(&said, 12.0 * s, 400, 160.0 * s);
                    c.ink(&ink, r.x + r.w - 10.0 * s - ink.w as f32, r.y + 36.0 * s - ink.h as f32 / 2.0, t.muted);
                }
                c.round(Rect::new(r.x + 8.0 * s, r.y + 76.0 * s, r.w - 16.0 * s, s.max(1.0)), 0.0, t.text.alpha(0.1));
                let max = hours.len().saturating_sub(8);
                let start = first.min(max);
                let cell = (r.w - 8.0 * s) / 8.0;
                for (k, hour) in hours.iter().skip(start).take(8).enumerate() {
                    let index = start + k;
                    let cx = r.x + 4.0 * s + (k as f32 + 0.5) * cell;
                    let label = if index == 0 {
                        "Now".to_string()
                    } else {
                        hour.at.get(11..13).and_then(|h| h.parse::<u32>().ok()).map_or(String::new(), |h| format!("{h}:00"))
                    };
                    self.say(c, &label, cx, r.y + 90.0 * s, 11.0, 400, t.muted, cell, Side::Middle);
                    self.weather_icon(c, Rect::new(cx - 13.0 * s, r.y + 102.0 * s, 26.0 * s, 26.0 * s), hour.code, hour.day, t);
                    self.say(c, &crate::weather::degrees(hour.warmth, fahrenheit), cx, r.y + 142.0 * s, 13.0, 400, t.text, cell, Side::Middle);
                }
                let mut y = r.y + 178.0 * s;
                for (i, day) in days.iter().enumerate() {
                    let name = if i == 0 { "Today".to_string() } else { crate::weather::weekday_name(&day.date).to_string() };
                    self.say(c, &name, r.x + 12.0 * s, y + 14.0 * s, 12.5, 400, t.text, 100.0 * s, Side::Left);
                    self.weather_icon(c, Rect::new(r.x + 132.0 * s, y + 4.0 * s, 18.0 * s, 18.0 * s), day.code, true, t);
                    let said = format!("{} to {}", crate::weather::degrees(day.low, fahrenheit), crate::weather::degrees(day.high, fahrenheit));
                    let ink = self.words.within(&said, 12.5 * s, 500, 160.0 * s);
                    c.ink(&ink, r.x + r.w - 12.0 * s - ink.w as f32, y + 14.0 * s - ink.h as f32 / 2.0, t.text);
                    y += 28.0 * s;
                }
                r
            }
            crate::tools::Tool::Stats => {
                let stats = &self.tools.stats;
                let past = stats.past.clone();
                let (processor, memory, memory_all, part) = (stats.processor, stats.memory, stats.memory_all, stats.memory_part());
                let (warmth, down, up) = (stats.warmth, stats.down, stats.up);
                let tall = (146.0 + if warmth > 0 { 24.0 } else { 0.0 } + 62.0) * s;
                let r = self.popup_at(300.0 * s, tall, foot, along);
                self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
                let (x, w) = (r.x + 10.0 * s, r.w - 20.0 * s);
                let mut y = r.y + 8.0 * s;
                self.say(c, "Processor", x, y + 12.0 * s, 13.0, 400, t.text, w - 90.0 * s, Side::Left);
                let said = if processor < 0 { "\u{2026}".into() } else { format!("{processor}%") };
                let ink = self.words.get(&said, 13.0 * s, 600);
                c.ink(&ink, x + w - ink.w as f32, y + 12.0 * s - ink.h as f32 / 2.0, t.text);
                y += 24.0 * s;
                let chart = Rect::new(x, y, w, 34.0 * s);
                let cell = (chart.w + 2.0 * s) / 40.0;
                let bar = (cell - 2.0 * s).max(1.0);
                let clocks = |i: usize| {
                    let at = i as isize - 40 + past.len() as isize;
                    if at >= 0 { past.get(at as usize).copied() } else { None }
                };
                for i in 0..40 {
                    let v = clocks(i);
                    let tall = v.map_or(2.0 * s, |p| (chart.h * (p.processor as f32 / 100.0).clamp(0.0, 1.0)).max(2.0 * s));
                    let colour = if v.is_some() { t.accent } else { t.text.alpha(0.12) };
                    c.round(Rect::new(chart.x + i as f32 * cell, chart.y + chart.h - tall, bar, tall), (bar / 2.0).min(1.5 * s), colour);
                }
                y += 34.0 * s + 4.0 * s;
                self.say(c, "Memory", x, y + 12.0 * s, 13.0, 400, t.text, w - 160.0 * s, Side::Left);
                let said = format!("{} of {}", Stats::size(memory), Stats::size(memory_all));
                let ink = self.words.get(&said, 13.0 * s, 600);
                c.ink(&ink, x + w - ink.w as f32, y + 12.0 * s - ink.h as f32 / 2.0, t.text);
                y += 24.0 * s;
                c.round(Rect::new(x, y, w, 6.0 * s), 3.0 * s, t.text.alpha(0.12));
                c.round(Rect::new(x, y, w * part.clamp(0.0, 1.0), 6.0 * s), 3.0 * s, t.accent);
                y += 6.0 * s + 10.0 * s;
                if warmth > 0 {
                    self.say(c, "Temperature", x, y + 12.0 * s, 13.0, 400, t.text, w - 120.0 * s, Side::Left);
                    let said = format!("{warmth} \u{00b0}C");
                    let ink = self.words.get(&said, 13.0 * s, 600);
                    c.ink(&ink, x + w - ink.w as f32, y + 12.0 * s - ink.h as f32 / 2.0, t.text);
                    y += 24.0 * s;
                }
                self.say(c, "Network", x, y + 12.0 * s, 13.0, 400, t.text, w - 180.0 * s, Side::Left);
                let said = if down < 0.0 || up < 0.0 {
                    "\u{2026}".into()
                } else {
                    format!("\u{2193} {}/s   \u{2191} {}/s", Stats::size(down.round().max(0.0) as u64), Stats::size(up.round().max(0.0) as u64))
                };
                let ink = self.words.get(&said, 13.0 * s, 600);
                c.ink(&ink, x + w - ink.w as f32, y + 12.0 * s - ink.h as f32 / 2.0, t.text);
                y += 24.0 * s;
                let net = Rect::new(x, y, w, 34.0 * s);
                let busiest = past.iter().map(|p| (p.down + p.up) as f32).fold(100.0 * 1024.0, f32::max);
                for i in 0..40 {
                    let v = clocks(i);
                    let tall = v.map_or(2.0 * s, |p| (net.h * (((p.down + p.up) as f32 / busiest).clamp(0.0, 1.0))).max(2.0 * s));
                    let colour = if v.is_some() { t.accent } else { t.text.alpha(0.12) };
                    c.round(Rect::new(net.x + i as f32 * cell, net.y + net.h - tall, bar, tall), (bar / 2.0).min(1.5 * s), colour);
                }
                y += 34.0 * s + 4.0 * s;
                let button = Rect::new(x, y, w, 28.0 * s);
                let over = self.over(&button);
                c.round(button, 8.0 * s, if over { t.text.alpha(0.16) } else { t.text.alpha(0.08) });
                self.say(c, "Open Task Manager", button.x + button.w / 2.0, button.y + button.h / 2.0, 13.0, 400, t.text, button.w - 8.0 * s, Side::Middle);
                hits.push((button, Do::Tool(crate::tools::Action::StatsTaskManager)));
                r
            }
            crate::tools::Tool::Clipboard => {
                let paused = self.config.clipboard_paused;
                let total = self.tools.clips.items.len();
                let hint = if paused { Some("Paused. Nothing is kept") } else if total == 0 { Some("What you copy will be here") } else { None };
                let visible = total.saturating_sub(first).min(10);
                let list_h = if hint.is_some() { 0.0 } else { visible as f32 * 44.0 * s };
                let tall = 38.0 * s + if hint.is_some() { 44.0 * s } else { 0.0 } + list_h;
                let r = self.popup_at(340.0 * s, tall, foot, along);
                self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
                self.say(c, "Clipboard", r.x + 10.0 * s, r.y + 19.0 * s, 13.0, 600, t.text, 160.0 * s, Side::Left);
                let mut to = r.x + r.w - 6.0 * s;
                // Clear first, then Pause, both at the right of the title
                if total > 0 {
                    let ink = self.words.get("Clear", 12.0 * s, 400);
                    let bw = ink.w as f32 + 20.0 * s;
                    let at = Rect::new(to - bw, r.y + 7.0 * s, bw, 24.0 * s);
                    let over = self.over(&at);
                    c.round(at, 12.0 * s, if over { t.text.alpha(0.16) } else { t.text.alpha(0.08) });
                    self.say(c, "Clear", at.x + at.w / 2.0, at.y + at.h / 2.0, 12.0, 400, t.text, at.w - 8.0 * s, Side::Middle);
                    hits.push((at, Do::Tool(crate::tools::Action::ClearClips)));
                    to = at.x - 6.0 * s;
                }
                {
                    let label = if paused { "Paused" } else { "Pause" };
                    let ink = self.words.get(label, 12.0 * s, 400);
                    let bw = ink.w as f32 + 20.0 * s;
                    let at = Rect::new(to - bw, r.y + 7.0 * s, bw, 24.0 * s);
                    let over = self.over(&at);
                    c.round(at, 12.0 * s, if paused { t.accent.alpha(0.85) } else if over { t.text.alpha(0.16) } else { t.text.alpha(0.08) });
                    self.say(c, label, at.x + at.w / 2.0, at.y + at.h / 2.0, 12.0, 400, if paused { t.surface } else { t.text }, at.w - 8.0 * s, Side::Middle);
                    hits.push((at, Do::Tool(crate::tools::Action::PauseClips)));
                }
                if let Some(hint) = hint {
                    self.say(c, hint, r.x + r.w / 2.0, r.y + 60.0 * s, 12.0, 400, t.muted, r.w - 20.0 * s, Side::Middle);
                } else {
                    let mut y = r.y + 38.0 * s;
                    let end = (first + visible).min(total);
                    let items: Vec<(usize, String)> = (first..end)
                        .map(|i| (i, self.tools.clips.items[i].chars().take(400).collect()))
                        .collect();
                    for (i, text) in items {
                        let at = Rect::new(r.x + 4.0 * s, y, r.w - 8.0 * s, 44.0 * s);
                        let over = self.over(&at);
                        if over || i == chosen && self.keys {
                            c.round(at, 8.0 * s, t.text.alpha(0.11));
                        }
                        let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        let shown: String = flat.chars().take(200).collect();
                        let (one, two) = self.two_lines(&shown, at.w - 44.0 * s);
                        self.say(c, &one, at.x + 10.0 * s, y + 15.0 * s, 12.5, 400, t.text, at.w - 44.0 * s, Side::Left);
                        if !two.is_empty() {
                            self.say(c, &two, at.x + 10.0 * s, y + 30.0 * s, 11.0, 400, t.muted, at.w - 44.0 * s, Side::Left);
                        }
                        hits.push((at, Do::Tool(crate::tools::Action::Clip(i))));
                        let b = Rect::new(at.x + at.w - 30.0 * s, y + 11.0 * s, 22.0 * s, 22.0 * s);
                        if over {
                            let bon = self.over(&b);
                            if bon {
                                c.round(b, 7.0 * s, t.text.alpha(0.18));
                            }
                            cross(c, b, 4.0 * s, 1.5 * s, t.text);
                        }
                        hits.push((b, Do::Tool(crate::tools::Action::RemoveClip(i))));
                        y += 44.0 * s;
                    }
                }
                r
            }
        }
    }

    fn draw_media(&mut self, c: &mut Canvas, foot: f32, along: f32, t: &Theme, hits: &mut Hits) -> Rect {
        let s = self.scale;
        let p = self.playing();
        let words = p.as_ref().and_then(|p| self.words_now(p));
        let program = p.as_ref().and_then(|_| self.playing_program()).filter(|p| self.config.sounds && self.app_volume(p).is_some());
        // The words go above, so that the buttons stay where they are when those come
        let more = if words.is_some() { 82.0 * s } else { 0.0 };
        let extra = if program.is_some() { 34.0 * s } else { 0.0 };
        let r = self.popup_at(342.0 * s, 116.0 * s + more + extra, foot, along);
        self.slab(c, r, 14.0, t.raised, 0.7, 0.97);
        if p.is_none() {
            return r;
        }
        if let Some((lines, now)) = words {
            let most = r.w - 28.0 * s;
            let line = |i: Option<usize>| i.and_then(|i| lines.get(i)).map_or("", |l| l.1.as_str());
            let next = now.map_or(0, |i| i + 1);
            self.say(c, line(now.and_then(|i| i.checked_sub(1))), r.x + 14.0 * s, r.y + 19.0 * s, 12.0, 400, t.muted, most, Side::Left);
            // A long one is written smaller before it is cut short
            let sung = Some(line(now)).filter(|l| !l.is_empty()).unwrap_or("\u{266a}");
            let size = [15.0, 13.5, 12.0].into_iter().find(|z| self.words.get(sung, z * s, 600).w as f32 <= most).unwrap_or(12.0);
            self.say(c, sung, r.x + 14.0 * s, r.y + 41.0 * s, size, 600, t.text, most, Side::Left);
            self.say(c, line(Some(next)), r.x + 14.0 * s, r.y + 63.0 * s, 12.0, 400, t.muted, most, Side::Left);
            c.round(Rect::new(r.x + 14.0 * s, r.y + 82.0 * s, r.w - 28.0 * s, s.max(1.0)), 0.0, t.text.alpha(0.08));
        }
        self.card_at = (r.x + 6.0 * s, r.y + 6.0 * s + more);
        self.draw_player(c, self.card_at.0, self.card_at.1, t, hits, 0.0, true);
        if let Some(program) = program {
            let row = Rect::new(r.x + 8.0 * s, r.y + r.h - 36.0 * s, r.w - 16.0 * s, 28.0 * s);
            self.volume_row(c, row, &program, t, hits);
        }
        r
    }

    /// How loud one app is: its speaker mutes it, its track sets it, the wheel changes it
    fn volume_row(&mut self, c: &mut Canvas, at: Rect, program: &str, t: &Theme, hits: &mut Hits) {
        let s = self.scale;
        let (value, muted) = self.app_volume(program).unwrap_or((0.0, false));
        let value = value.clamp(0.0, 1.0);
        let mid = at.y + at.h / 2.0;
        let sign = if muted || value <= 0.0 { '\u{e74f}' } else { '\u{e767}' };
        self.glyph(c, sign, at.x + 16.0 * s, mid, 14.0, t.text.alpha(0.8));
        let track = Rect::new(at.x + 32.0 * s, mid - 3.0 * s, (at.w - 76.0 * s).max(20.0 * s), 6.0 * s);
        c.round(track, 3.0 * s, t.text.alpha(0.2));
        c.round(Rect::new(track.x, track.y, (track.w * value).max(6.0 * s), track.h), 3.0 * s, t.accent.alpha(if muted { 0.4 } else { 1.0 }));
        let knob = Rect::new(track.x + (track.w - 14.0 * s) * value, mid - 7.0 * s, 14.0 * s, 14.0 * s);
        c.round(knob, 7.0 * s, t.text);
        let said = format!("{}", (value * 100.0).round() as i32);
        let ink = self.words.get(&said, 13.0 * s, 400);
        c.ink(&ink, at.x + at.w - 10.0 * s - ink.w as f32, mid - ink.h as f32 / 2.0, t.text);
        hits.push((at, Do::Volume(program.to_string(), track)));
        hits.push((Rect::new(at.x + 2.0 * s, at.y, 32.0 * s, at.h), Do::VolumeMute(program.to_string())));
    }

    /// What plays, with all its buttons. `beside` is room left at the right of the title, and `bars` whether
    /// the sound moves there too.
    pub fn draw_player(&mut self, c: &mut Canvas, x: f32, y: f32, t: &Theme, hits: &mut Hits, beside: f32, bars: bool) {
        let s = self.scale;
        let Some(p) = self.playing() else { return };
        let art = Rect::new(x + 8.0 * s, y + 8.0 * s, 88.0 * s, 88.0 * s);
        c.shadow(art, 12.0 * s, 9.0 * s);
        match &p.art {
            Some(a) => c.framed(a, art, 12.0 * s, 1.0),
            None => {
                c.round(art, 12.0 * s, t.surface);
                self.say(c, "\u{266a}", art.x + art.w / 2.0, art.y + art.h / 2.0, 34.0, 400, t.muted, art.w, Side::Middle);
            }
        }
        hits.push((art, Do::Player));
        let (tx, most) = (x + 108.0 * s, (212.0 - beside) * s);
        // To be read on any colour
        let quiet = t.text.alpha(0.66);
        self.say(c, &p.title, tx, y + 18.0 * s, 14.0, 600, t.text, most, Side::Left);
        self.say(c, &p.artist, tx, y + 36.0 * s, 12.0, 400, quiet, 212.0 * s, Side::Left);
        for (k, what) in [Do::Previous, Do::Toggle, Do::Next].into_iter().enumerate() {
            let b = Rect::new(x + (100.0 + k as f32 * 36.0) * s, y + 46.0 * s, 34.0 * s, 28.0 * s);
            if k == 1 && p.can[k] {
                // The one that is used most
                let r = if self.over(&b) { 15.5 } else { 14.0 } * s;
                c.round(Rect::new(b.x + b.w / 2.0 - r, b.y + b.h / 2.0 - r, r * 2.0, r * 2.0), r, t.accent);
                let on = if t.accent.lightness() > 0.6 { Colour::hex(0x111114) } else { Colour::hex(0xffffff) };
                self.mark(c, b, k, p.playing, on);
            } else {
                self.control(c, b, k, p.playing, p.can[k], t);
            }
            if p.can[k] {
                hits.push((b, what));
            }
        }
        if p.playing && bars && self.config.visualizer {
            self.wave(c, Rect::new(x + 218.0 * s, y + 45.0 * s, 100.0 * s, 21.0 * s), t);
        }
        if p.length > 0.0 {
            let bar = Rect::new(tx, y + 79.0 * s, 210.0 * s, 4.0 * s);
            // While it is dragged, where it would go to
            let done = self.seeking.map_or((p.now() / p.length).clamp(0.0, 1.0), |k| k.1);
            c.round(bar, 2.0 * s, t.text.alpha(0.2));
            c.round(Rect::new(bar.x, bar.y, bar.w * done, bar.h), 2.0 * s, t.accent);
            if p.can[3] && (self.seeking.is_some() || self.over(&bar.grown(8.0 * s))) {
                let r = 5.0 * s;
                c.round(Rect::new(bar.x + bar.w * done - r, bar.y + bar.h / 2.0 - r, r * 2.0, r * 2.0), r, t.text);
            }
            let time = |v: f32| format!("{}:{:02}", v as u32 / 60, v as u32 % 60);
            self.say(c, &time(if self.seeking.is_some() { p.length * done } else { p.now() }), bar.x, bar.y + 13.0 * s, 10.0, 400, quiet, 60.0 * s, Side::Left);
            let end = time(p.length);
            let ink = self.words.get(&end, 10.0 * s, 400);
            c.ink(&ink, bar.x + bar.w - ink.w as f32, bar.y + 13.0 * s - ink.h as f32 / 2.0, quiet);
            if p.can[3] {
                hits.push((bar.grown(8.0 * s), Do::Seek));
            }
        }
    }

    fn two_lines(&mut self, name: &str, most: f32) -> (String, String) {
        let size = 11.0 * self.scale;
        if self.words.get(name, size, 400).w as f32 <= most {
            return (name.into(), String::new());
        }
        let chars: Vec<char> = name.chars().take(60).collect();
        let fits = (1..chars.len()).rev().find(|n| self.words.get(&chars[..*n].iter().collect::<String>(), size, 400).w as f32 <= most).unwrap_or(1);
        let at = (fits / 2..=fits).rev().find(|i| matches!(chars[i - 1..].first(), Some(' ' | '-' | '_' | '.'))).unwrap_or(fits);
        (chars[..at].iter().collect(), name.chars().skip(at).collect::<String>().trim().into())
    }

    // ---- Settings ----

    /// Draws the open page of the settings and says how tall its content came out
    pub fn draw_settings(&mut self, c: &mut Canvas, tall: f32) -> f32 {
        let s = self.scale;
        let t = self.theme();
        let mut hits: Hits = Vec::new();
        let pointer = std::mem::replace(&mut self.pointer, self.panel_pointer);
        let pw = 580.0 * s;
        let all = Rect::new(0.0, 0.0, pw, tall);
        c.round(all, 20.0 * s, t.raised.alpha(0.98));
        c.outline(all, 20.0 * s, 1.0, t.line.alpha(0.8));

        // Tabs on the left, as in the Linux settings
        let (sx, sw) = (12.0 * s, 154.0 * s);
        self.say(c, "Dock Settings", sx + 10.0 * s, 32.0 * s, 16.0, 600, t.text, sw - 12.0 * s, Side::Left);
        let mark = self.knobs.page.map_or(self.page as f32, |p| p.at);
        c.round_between(Rect::new(sx, (58.0 + mark * 38.0) * s, sw, 36.0 * s), 10.0 * s, t.accent.alpha(0.3), t.accent2.alpha(0.14));
        for (i, (name, sign)) in SETTINGS_PAGES.iter().enumerate() {
            let r = Rect::new(sx, (58.0 + i as f32 * 38.0) * s, sw, 36.0 * s);
            let current = self.page == i;
            if !current && self.over(&r) {
                c.round(r, 10.0 * s, t.text.alpha(0.08));
            }
            self.glyph(c, *sign, r.x + 18.0 * s, r.y + 18.0 * s, 14.0, t.text.alpha(if current { 1.0 } else { 0.85 }));
            self.say(c, name, r.x + 36.0 * s, r.y + 18.0 * s, 13.0, if current { 600 } else { 400 }, if current { t.text } else { t.text.alpha(0.88) }, r.w - 42.0 * s, Side::Left);
            hits.push((r, Do::Tab(i)));
        }
        self.say(c, concat!("lowdock ", env!("CARGO_PKG_VERSION")), sx + 10.0 * s, tall - 16.0 * s, 11.0, 400, t.muted, sw - 12.0 * s, Side::Left);

        // The open page
        let shown = self.knobs.shown();
        let before = (shown < 1.0).then(|| c.copy(&all).2);
        let (x, w) = (178.0 * s, 388.0 * s);
        let mut y = 18.0 * s - self.scrolled;
        let cf = self.config.clone();
        macro_rules! toggle {
            // What it uses while it moves: 1 a bit more, 2 more. In words, as not everyone tells the colours apart
            ($name:expr, $on:expr, $can:expr, $do:expr, $cost:expr) => {{
                let named = self.words.get($name, 13.0 * s, 400).w as f32;
                let ink = self.words.get(if $cost > 1 { "Uses more" } else { "Uses a bit more" }, 10.0 * s, 500);
                let r = Rect::new((x + named + 8.0 * s).round(), y + 4.0 * s, ink.w as f32 + 12.0 * s, 16.0 * s);
                c.round(r, 8.0 * s, Colour::hex(if $cost > 1 { 0xff8a4c } else { 0xf2c14e }).alpha(0.22));
                c.ink(&ink, r.x + 6.0 * s, r.y + (r.h - ink.h as f32) / 2.0, t.text);
                toggle!($name, $on, $can, $do);
            }};
            ($name:expr, $on:expr, $can:expr, $do:expr) => {{
                let k = if $can { 1.0 } else { 0.35 };
                self.say(c, $name, x, y + 12.0 * s, 13.0, 400, t.text.alpha(k), w - 60.0 * s, Side::Left);
                let r = Rect::new(x + w - 42.0 * s, y, 42.0 * s, 24.0 * s);
                let on = self.knobs.at($name, $on);
                let half = on.clamp(0.0, 1.0);
                c.round(r, 12.0 * s, crate::moves::mix(t.text.alpha(k * 0.18), t.accent.alpha(k * 0.8), half));
                // Longer while it goes over
                let more = 5.0 * (half * (1.0 - half) * 4.0) * s;
                let dot = r.x + (3.0 + 18.0 * on) * s - more / 2.0;
                c.round(Rect::new(dot, r.y + 3.0 * s, 18.0 * s + more, 18.0 * s), 9.0 * s, crate::moves::mix(t.text.alpha(k), t.surface, half));
                if $can {
                    hits.push((Rect::new(x, y, w, 24.0 * s), $do));
                }
                y += 34.0 * s;
            }};
        }
        macro_rules! slide {
            ($name:expr, $at:expr, $shown:expr, $can:expr, $key:expr) => {{
                let k = if $can { 1.0 } else { 0.35 };
                self.say(c, $name, x, y + 12.0 * s, 13.0, 400, t.text.alpha(k), 112.0 * s, Side::Left);
                let r = Rect::new(x + 116.0 * s, y + 10.0 * s, 230.0 * s, 4.0 * s);
                let at: f32 = f32::clamp($at, 0.0, 1.0);
                if $key == Slide::Hue {
                    let n = 40;
                    for i in 0..n {
                        let part = Rect::new(r.x + r.w * i as f32 / n as f32, r.y - 3.0 * s, r.w / n as f32 + 1.0, 10.0 * s);
                        c.round(part, 0.0, Colour::hsl(i as f32 / n as f32, 0.9, 0.66));
                    }
                } else {
                    c.round(r, 2.0 * s, t.text.alpha(0.2 * k));
                    c.round(Rect::new(r.x, r.y, r.w * at, r.h), 2.0 * s, t.accent.alpha(k * 0.8));
                }
                let knob = Rect::new(r.x + r.w * at - 8.0 * s, r.y - 6.0 * s, 16.0 * s, 16.0 * s);
                c.round(knob, 8.0 * s, Colour::hex(0xffffff).alpha(k));
                c.outline(knob, 8.0 * s, 1.0, t.muted.alpha(k * 0.7));
                let shown: String = $shown;
                let ink = self.words.get(&shown, 12.0 * s, 400);
                c.ink(&ink, x + w - ink.w as f32, y + 12.0 * s - ink.h as f32 / 2.0, t.muted.alpha(k));
                if $can {
                    hits.push((Rect::new(r.x - 8.0 * s, y, r.w + 16.0 * s, 24.0 * s), Do::Slide($key, r)));
                }
                y += 34.0 * s;
            }};
        }
        macro_rules! button {
            ($r:expr, $name:expr, $on:expr, $do:expr) => {{
                let r: Rect = $r;
                c.round(r, 8.0 * s, if $on { t.accent.alpha(0.85) } else { t.text.alpha(if self.over(&r) { 0.16 } else { 0.08 }) });
                self.say(c, $name, r.x + r.w / 2.0, r.y + r.h / 2.0, 13.0, 400, if $on { t.surface } else { t.text }, r.w - 8.0 * s, Side::Middle);
                hits.push((r, $do));
            }};
        }
        macro_rules! heading {
            ($name:expr) => {{
                self.say(c, $name, x, y + 11.0 * s, 12.0, 600, t.muted, w, Side::Left);
                y += 26.0 * s;
            }};
        }
        let third = |i: usize| Rect::new(x + i as f32 * (w + 8.0 * s) / 3.0, 0.0, (w - 16.0 * s) / 3.0, 28.0 * s);

        match self.page {
            0 => {
                heading!("Colors");
                button!(Rect::new(x, y, 108.0 * s, 28.0 * s), "My theme", cf.own(self.raw_theme.0).is_empty(), Do::Theme);
                let mut at = x + 117.0 * s;
                for (i, p) in PRESETS.iter().enumerate() {
                    if at + 28.0 * s > x + w + 0.5 {
                        (at, y) = (x, y + 37.0 * s);
                    }
                    let r = Rect::new(at, y, 28.0 * s, 28.0 * s);
                    at += 37.0 * s;
                    let (one, two) = config::swatch(i);
                    c.round_between(r, 14.0 * s, one, two);
                    let on = cf.own(self.raw_theme.0).get("surface").is_some_and(|c| *c == format!("#{:06x}", p.2[0]));
                    c.outline(r, 14.0 * s, if on { 3.0 * s } else { 1.0 }, if on { t.accent } else { t.muted });
                    hits.push((r, Do::Preset(i)));
                }
                y += 38.0 * s;
                slide!("Color", self.hue, String::new(), true, Slide::Hue);
                slide!("Brightness", self.light, String::new(), true, Slide::Light);
                toggle!("Day and night: other colors when Windows is dark", cf.day_night, true, Do::DayNight);
                toggle!("Follow the music", cf.music_colors, true, Do::Flip(|c| &mut c.music_colors));
                heading!("Style");
                for (i, name) in ["Solid", "See-Through", "Liquid Glass"].into_iter().enumerate() {
                    button!(Rect { y, ..third(i) }, name, cf.look() == i, Do::Look(i));
                }
                y += 38.0 * s;
                slide!("Transparency", (0.95 - cf.alpha()) / 0.95, format!("{:.0}%", (1.0 - cf.alpha()) * 100.0), cf.look() > 0, Slide::Clear);
                if cf.glass && self.can_hide {
                    toggle!("Live glass (hides the dock from screen sharing)", cf.live_glass, true, Do::Flip(|c| &mut c.live_glass), 2);
                }
                heading!("Icons");
                slide!("Icon size", (cf.icon_size - 28.0) / 68.0, format!("{:.0}", cf.icon_size), true, Slide::Icon);
                toggle!("Magnify icons under the pointer", cf.magnify, true, Do::Flip(|c| &mut c.magnify));
                slide!("Magnification", (cf.magnification - 1.1) / 1.1, format!("{:.1}\u{d7}", cf.magnification), cf.magnify, Slide::Magnify);
            }
            1 => {
                heading!("Place");
                for (i, (name, key)) in [("Left", "left"), ("Bottom", "bottom"), ("Right", "right")].into_iter().enumerate() {
                    button!(Rect { y, ..third(i) }, name, cf.position == key, Do::Position(key));
                }
                y += 38.0 * s;
                self.say(c, "When windows are open", x, y + 12.0 * s, 13.0, 400, t.text, w, Side::Left);
                y += 26.0 * s;
                let wide = (w - 16.0 * s) / 3.0;
                let mode: u8 = if cf.auto_hide { 0 } else if cf.make_room { 2 } else { 1 };
                for (i, name) in ["Hide", "Float over", "Keep room"].into_iter().enumerate() {
                    button!(Rect::new(x + i as f32 * (wide + 8.0 * s), y, wide, 28.0 * s), name, mode == i as u8, Do::DockMode(i as u8));
                }
                y += 38.0 * s;
                toggle!("Show it on an empty desktop", cf.show_on_empty, cf.auto_hide, Do::Flip(|c| &mut c.show_on_empty));
                heading!("Screens");
                toggle!("On every screen", cf.every_screen, true, Do::Flip(|c| &mut c.every_screen));
                toggle!("Each screen shows only its own apps", cf.own_windows, cf.every_screen, Do::Flip(|c| &mut c.own_windows));
                heading!("Apps");
                toggle!("Preview windows", cf.previews, true, Do::Flip(|c| &mut c.previews));
                toggle!("Come up when an app needs you", cf.attention, true, Do::Flip(|c| &mut c.attention));
                heading!("Taskbar");
                toggle!("Replace the Windows taskbar while it runs", cf.replace_taskbar, true, Do::Flip(|c| &mut c.replace_taskbar));
            }
            2 => {
                heading!("Start menu");
                toggle!("Start button", cf.start, cf.replace_taskbar, Do::Flip(|c| &mut c.start));
                if cf.start {
                    self.say(c, "Start icon", x, y + 12.0 * s, 13.0, 400, t.text, w, Side::Left);
                    y += 24.0 * s;
                    let mark_size = (32.0 * s).ceil().max(1.0);
                    for (i, shape) in ["dock", "orb", "dots", "tiles", "petals"].into_iter().enumerate() {
                        let r = Rect::new(x + i as f32 * 52.0 * s, y, 44.0 * s, 44.0 * s);
                        let over = self.over(&r);
                        c.round(r, 12.0 * s, t.text.alpha(if over { 0.12 } else { 0.05 }));
                        if cf.start_icon == shape {
                            c.outline(r, 12.0 * s, 2.0 * s, t.accent);
                        }
                        let p = self.own.borrow_mut().start(shape, mark_size as usize, &t, over, false);
                        c.picture(&p, Rect::new(r.x + (r.w - mark_size) / 2.0, r.y + (r.h - mark_size) / 2.0, mark_size, mark_size), 1.0);
                        hits.push((r, Do::StartIcon(shape)));
                    }
                    y += 52.0 * s;
                }
                toggle!("Use lowdock's own Start menu", cf.start_menu, cf.replace_taskbar && cf.start, Do::Flip(|c| &mut c.start_menu));
                toggle!("Open it with the Windows key", cf.start_key, cf.replace_taskbar && cf.start && cf.start_menu, Do::Flip(|c| &mut c.start_key));
                toggle!("Show recent files on it", cf.start_recent, cf.replace_taskbar && cf.start && cf.start_menu, Do::Flip(|c| &mut c.start_recent));
                heading!("Search");
                toggle!("Search button", cf.search, true, Do::Flip(|c| &mut c.search));
                toggle!("Find files too", cf.search_files, true, Do::Flip(|c| &mut c.search_files));
                toggle!("Just start typing", cf.type_over, true, Do::Flip(|c| &mut c.type_over));
            }
            3 => {
                heading!("Dance");
                toggle!("Dance to the music", cf.dance, true, Do::Flip(|c| &mut c.dance), 2);
                toggle!("Icons too", cf.dance_icons, cf.dance, Do::Flip(|c| &mut c.dance_icons), 1);
                toggle!("Tell about songs, calls and downloads", cf.live, true, Do::Flip(|c| &mut c.live));
                toggle!("And about the volume", cf.live_volume, cf.live, Do::Flip(|c| &mut c.live_volume));
                heading!("Player");
                toggle!("Show what's playing", cf.media, true, Do::Flip(|c| &mut c.media));
                toggle!("Lyrics (sends song names to lrclib.net)", cf.lyrics, cf.media, Do::Flip(|c| &mut c.lyrics));
                if cf.lyrics {
                    toggle!("Keep lyrics on the dock", cf.lyrics_drop, cf.media, Do::Flip(|c| &mut c.lyrics_drop), 2);
                }
                if cf.lyrics && cf.lyrics_drop {
                    let wide = (w - 24.0 * s) / 4.0;
                    for (i, (name, key)) in [("Left end", "left"), ("Right end", "right"), ("Both ends", "both"), ("Above", "above")].into_iter().enumerate() {
                        button!(Rect::new(x + i as f32 * (wide + 8.0 * s), y, wide, 28.0 * s), name, cf.lyrics_side == key, Do::LyricsSide(key));
                    }
                    y += 38.0 * s;
                }
                toggle!("Mark apps that make sound", cf.sounds, true, Do::Flip(|c| &mut c.sounds));
                toggle!("Sound bars in previews", cf.visualizer, true, Do::Flip(|c| &mut c.visualizer));
            }
            4 => {
                heading!("On the dock");
                toggle!("Trash", cf.trash, true, Do::Flip(|c| &mut c.trash));
                toggle!("USB drives", cf.drives, true, Do::Flip(|c| &mut c.drives));
                toggle!("Clock and system tray", cf.clock, cf.replace_taskbar, Do::Flip(|c| &mut c.clock));
                heading!("Tools");
                toggle!("File shelf (drop files on it)", cf.shelf, true, Do::Flip(|c| &mut c.shelf));
                toggle!("Weather (asks open-meteo.com for the town)", cf.weather, true, Do::Flip(|c| &mut c.weather));
                if cf.weather {
                    self.say(c, "Weather town", x, y + 10.0 * s, 12.0, 400, t.muted, w, Side::Left);
                    y += 20.0 * s;
                    let field = Rect::new(x, y, w, 30.0 * s);
                    c.round(field, 9.0 * s, t.text.alpha(0.09));
                    if self.place_focus {
                        c.outline(field, 9.0 * s, 1.0 * s, t.accent);
                    }
                    let hint = self.tools.place.text.is_empty();
                    let words = if hint {
                        match &cf.weather_place {
                            Some(p) => format!("{}. Type another to change it", p.name),
                            None => "Type a town and press Enter".into(),
                        }
                    } else {
                        self.tools.place.text.clone()
                    };
                    self.say(c, &words, field.x + 12.0 * s, field.y + field.h / 2.0, 13.0, 400, if hint { t.muted } else { t.text }, field.w - 24.0 * s, Side::Left);
                    if !hint {
                        let ink = self.words.within(&self.tools.place.text, 13.0 * s, 400, field.w - 24.0 * s);
                        let caret = (field.x + 12.0 * s + ink.w as f32 + 2.0 * s).min(field.x + field.w - 8.0 * s);
                        c.round(Rect::new(caret, field.y + 8.0 * s, 1.5 * s, field.h - 16.0 * s), 0.0, t.accent);
                    }
                    hits.push((field, Do::Tool(crate::tools::Action::PlaceField)));
                    y += 30.0 * s + 6.0 * s;
                    let said = self.tools.place.said.clone();
                    if !said.is_empty() {
                        self.say(c, &said, x, y + 8.0 * s, 12.0, 400, t.muted, w, Side::Left);
                        y += 20.0 * s;
                    }
                    let found = self.tools.place.found.clone();
                    for (i, f) in found.iter().enumerate() {
                        let at = Rect::new(x, y, w, 30.0 * s);
                        let over = self.over(&at);
                        c.round(at, 8.0 * s, if over { t.text.alpha(0.16) } else { t.text.alpha(0.08) });
                        self.say(c, &f.place.name, at.x + 12.0 * s, at.y + 15.0 * s, 12.5, 400, t.text, at.w - 24.0 * s, Side::Left);
                        hits.push((at, Do::Tool(crate::tools::Action::ChoosePlace(i))));
                        y += 34.0 * s;
                    }
                    if !found.is_empty() {
                        y += 4.0 * s;
                    }
                    toggle!("In Fahrenheit", cf.weather_fahrenheit, true, Do::Flip(|c| &mut c.weather_fahrenheit));
                }
                toggle!("Processor and memory", cf.stats, true, Do::Flip(|c| &mut c.stats));
                toggle!("Clipboard history (never saved)", cf.clipboard, true, Do::Flip(|c| &mut c.clipboard));
                toggle!("Pause the clipboard", cf.clipboard_paused, cf.clipboard, Do::Flip(|c| &mut c.clipboard_paused));
                if !cf.ignored.is_empty() {
                    heading!("Kept off the dock");
                    let mut at = x;
                    for p in &cf.ignored {
                        let name = p.rsplit('\\').next().unwrap_or(p).trim_end_matches(".exe").to_string() + "  \u{2715}";
                        let wide = self.words.get(&name, 13.0 * s, 400).w as f32 + 24.0 * s;
                        if at + wide > x + w {
                            (at, y) = (x, y + 34.0 * s);
                        }
                        button!(Rect::new(at, y, wide, 28.0 * s), &name, false, Do::Allow(p.clone()));
                        at += wide + 8.0 * s;
                    }
                    y += 38.0 * s;
                }
            }
            5 => {
                heading!("This computer");
                self.say(c, &format!("lowdock {}", env!("CARGO_PKG_VERSION")), x, y + 8.0 * s, 13.0, 400, t.text, 220.0 * s, Side::Left);
                self.say(c, &self.updates.says(), x, y + 25.0 * s, 11.0, 400, t.muted, w - 210.0 * s, Side::Left);
                let newer = self.updates.label();
                let to = if newer.is_some() { Do::Update } else { Do::CheckUpdates };
                button!(Rect::new(x + w - 200.0 * s, y, 200.0 * s, 28.0 * s), newer.as_deref().unwrap_or("Check for updates"), newer.is_some(), to);
                y += 44.0 * s;
                self.say(c, "The dock uses now", x, y + 12.0 * s, 13.0, 400, t.text, 160.0 * s, Side::Left);
                let ink = self.words.get(&self.usage.1, 13.0 * s, 400);
                c.ink(&ink, x + w - ink.w as f32, y + 12.0 * s - ink.h as f32 / 2.0, t.muted);
                self.say(c, "What is marked \u{201c}Uses more\u{201d} keeps the processor busy while it moves.", x, y + 32.0 * s, 11.0, 400, t.muted, w, Side::Left);
                y += 50.0 * s;
                self.say(c, "Effects", x, y + 14.0 * s, 13.0, 400, t.text, 90.0 * s, Side::Left);
                let wide = (w - 116.0 * s) / 3.0;
                for (i, (name, key)) in [("Automatic", "auto"), ("Full", "full"), ("Light", "light")].into_iter().enumerate() {
                    button!(Rect::new(x + 100.0 * s + i as f32 * (wide + 8.0 * s), y, wide, 28.0 * s), name, cf.effects == key, Do::Effects(key));
                }
                y += 38.0 * s;
                toggle!("Start with Windows", self.at_login, true, Do::Login);
                toggle!("Say when there is a newer version", cf.updates, true, Do::Flip(|c| &mut c.updates));
                toggle!("Icons spring when clicked", cf.lively, true, Do::Flip(|c| &mut c.lively));
                toggle!("A little pet", cf.pet, true, Do::Flip(|c| &mut c.pet), 1);
                if cf.pet {
                    for (i, (name, key)) in crate::dock::pet::KINDS.into_iter().enumerate() {
                        button!(Rect { y: y + (i / 3) as f32 * 34.0 * s, ..third(i % 3) }, name, cf.pet_kind == key, Do::PetKind(key));
                    }
                    y += 72.0 * s;
                    toggle!("Made of pixels", cf.pet_pixels, true, Do::Flip(|c| &mut c.pet_pixels));
                }
                toggle!("Weather on the dock", cf.weather_glass, true, Do::Flip(|c| &mut c.weather_glass), 1);
                heading!("Share your settings");
                for (i, name) in ["Export\u{2026}", "Import\u{2026}"].into_iter().enumerate() {
                    button!(Rect { y, ..third(i) }, name, false, Do::Share(i == 0));
                }
                y += 38.0 * s;
                heading!("Tips");
                self.say(c, "Right-click an app to keep it, remove it or open it at login.", x, y + 8.0 * s, 12.0, 400, t.muted, w, Side::Left);
                self.say(c, "Drag icons to reorder them, or onto another to make a folder.", x, y + 24.0 * s, 12.0, 400, t.muted, w, Side::Left);
                y += 34.0 * s;
            }
            _ => {}
        }

        if let Some(before) = before {
            crate::lively::come(c, &before, &all, shown, (0.0, 14.0 * (1.0 - shown) * s), 1.0, (0.0, 0.0));
        }

        // The close button stays over the page as it scrolls
        let shut = Rect::new(pw - 34.0 * s, 12.0 * s, 28.0 * s, 28.0 * s);
        c.round(shut, 8.0 * s, t.raised.alpha(0.98));
        c.round(shut, 8.0 * s, t.text.alpha(if self.over(&shut) { 0.16 } else { 0.08 }));
        cross(c, shut, 4.5 * s, 1.6 * s, t.text);
        hits.push((shut, Do::Dismiss));

        self.panel_hits = hits;
        self.pointer = pointer;
        y + 16.0 * s + self.scrolled
    }
}

fn sun(c: &mut Canvas, r: Rect, ink: Colour, s: f32) {
    let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
    let rad = r.w.min(r.h) * 0.22;
    c.round(Rect::new(cx - rad, cy - rad, rad * 2.0, rad * 2.0), rad, ink);
    for i in 0..8 {
        let a = i as f32 / 8.0 * std::f32::consts::TAU;
        let (dx, dy) = (a.cos(), a.sin());
        c.line((cx + dx * rad * 1.45, cy + dy * rad * 1.45), (cx + dx * rad * 1.9, cy + dy * rad * 1.9), (rad * 0.28).max(1.2 * s), ink);
    }
}

fn cloud(c: &mut Canvas, r: Rect, ink: Colour) {
    let (w, h) = (r.w, r.h);
    c.round(Rect::new(r.x + w * 0.10, r.y + h * 0.46, w * 0.80, h * 0.28), h * 0.14, ink);
    c.round(Rect::new(r.x + w * 0.22, r.y + h * 0.28, w * 0.32, h * 0.34), w * 0.16, ink);
    c.round(Rect::new(r.x + w * 0.42, r.y + h * 0.16, w * 0.36, h * 0.42), w * 0.18, ink);
}

/// A ring with this much of it left
fn dial(c: &mut Canvas, r: Rect, part: f32, t: &Theme) {
    let k = r.w / 50.0;
    let (x, y, far) = (r.x + r.w / 2.0, r.y + r.h / 2.0, 20.0 * k);
    c.round(r.grown(-3.0 * k), r.w / 2.0, t.raised.alpha(0.9));
    let at = |n: i32| {
        let a = n as f32 / 60.0 * std::f32::consts::TAU;
        (x + a.sin() * far, y - a.cos() * far)
    };
    for n in 0..60 {
        let on = (n as f32) < part * 60.0;
        c.line(at(n), at(n + 1), 3.4 * k, if on { t.accent } else { t.text.alpha(0.15) });
    }
}

fn power(c: &mut Canvas, r: Rect, t: &Theme) {
    let k = r.w / 50.0;
    c.round(r.grown(-3.0 * k), r.w * 0.24, t.accent);
    let ink = if t.accent.lightness() > 0.6 { Colour::hex(0x111114) } else { Colour::hex(0xffffff) };
    let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0 + k);
    let at = |n: i32| {
        let a = (n as f32 / 24.0 * 0.78 + 0.11) * std::f32::consts::TAU;
        (x + a.sin() * 11.0 * k, y - a.cos() * 11.0 * k)
    };
    (0..24).for_each(|n| c.line(at(n), at(n + 1), 3.6 * k, ink));
    c.line((x, y - 13.0 * k), (x, y - 3.0 * k), 3.6 * k, ink);
}

fn magnifier(c: &mut Canvas, r: Rect, ink: Colour) {
    let k = r.w / 50.0;
    let ring = Rect::new(r.x + 9.0 * k, r.y + 8.0 * k, 24.0 * k, 24.0 * k);
    c.outline(ring, 12.0 * k, 4.0 * k, ink);
    c.line((r.x + 30.5 * k, r.y + 29.5 * k), (r.x + 40.0 * k, r.y + 39.0 * k), 5.0 * k, ink);
}

pub(crate) fn cross(c: &mut Canvas, r: Rect, half: f32, width: f32, ink: Colour) {
    let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    c.line((x - half, y - half), (x + half, y + half), width, ink);
    c.line((x - half, y + half), (x + half, y - half), width, ink);
}

/// Whether this slot is where a dragged app would join a folder
fn drop_target(d: &Dock, item: &Item) -> bool {
    match &d.drag_onto {
        Some(t) => match &item.kind {
            Kind::Group(name) => t.strip_prefix('/') == Some(name.as_str()),
            Kind::App => *t == item.app.path,
            _ => false,
        },
        None => false,
    }
}
