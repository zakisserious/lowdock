//! The player pulled off the dock: a small window of its own, drawn with the same canvas and glass, that stays
//! on top where it is put and is remembered in dock.json. Dragging it onto the dock, or its cross, puts it away.

use crate::{
    canvas::{Canvas, Colour, Lit, Picture, Rect, UNUSED},
    canvas::pour::Pour,
    config::Theme,
    desktop::Sheet,
    dock::{present, sung::Sung, Dock, Kind},
    morph::{self, Event, Goal, Morph},
    view::{cross, Do},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// The body, without the room around it for its shadow, at 100%
const WIDE: f32 = 338.0;
const TALL: f32 = 108.0;
const TALL_WORDS: f32 = 146.0;
const PAD: f32 = 22.0;
/// The middle of the cover on the card, from its left and from its top
pub const COVER: f32 = 52.0;
/// From the body to the card inside it
const CARD: f32 = 4.0;
/// Room kept at the right of the title for the cross
const BESIDE: f32 = 22.0;
/// How long the place is kept between two songs
const BETWEEN: Duration = Duration::from_secs(5);
/// How far the pointer moves before it is dragged rather than clicked
const DRAG: f32 = 16.0;

#[derive(Default)]
pub struct Float {
    hwnd: Option<HWND>,
    sheet: Option<Sheet>,
    /// The body's top left on the virtual screen, without its padding
    at: (i32, i32),
    /// The body size in pixels, as last drawn
    size: (f32, f32),
    /// Where the pointer is in this window
    pointer: (f32, f32),
    hits: Vec<(Rect, Do)>,
    shown: bool,
    /// Something changed since the last drawing
    dirty: bool,
    /// What was drawn last, to notice when it changes
    drawn: u64,
    /// Being dragged, off the dock or from its own place
    pub pulling: bool,
    /// The drag started on the drop of the dock, which holds the pointer
    pub from_dock: bool,
    /// The pointer has it over the dock, where it would go back
    pub returning: bool,
    /// It comes off the dock or goes back, or still wobbles from that
    pub morph: Option<Morph>,
    /// The dock's window it does that with
    host: HWND,
    /// Where the player was taken hold of, 0 to 1 along and down
    hold: (f32, f32),
    /// The dock draws the player now, as one liquid with itself, and not this window
    pub in_dock: bool,
    /// This window is empty, as the dock draws it
    empty: bool,
    /// How much smaller it is drawn, as it would go into the dock: 0 to 1
    pub shrunk: f32,
    /// Where the pointer was on the body when it was taken hold of
    grab: (f32, f32),
    /// The pointer went down, on the screen, and whether this can be a drag
    press: Option<(i32, i32, bool)>,
    /// Since when no button is down although something is still held
    lost: Option<Instant>,
    /// Since when it goes into the dock
    sinking: Option<Instant>,
    /// Since the player went away, to keep its place for a moment
    between: Option<Instant>,
    /// A player has been seen here
    had: bool,
    /// Where the body was put
    placed: bool,
    /// The song whose words were last set
    song: String,
    sung: Sung,
    /// A line of words is moving into its place, so it wants frames
    pub moving: bool,
    /// The cover behind the glass, and what it was made from
    behind: Option<(u64, Picture, Picture)>,
    /// The colours of the cover, softly, for a player without glass
    wash: Option<(u64, Picture)>,
    /// Its bars: where they are, and what is under them
    pub bars_at: Option<(Rect, (usize, usize, Picture), Colour)>,
}

/// Where a place of the card is on the body around it
pub fn on_body((x, y): (f32, f32), scale: f32) -> (f32, f32) {
    (x + CARD * scale, y + 2.0 * scale)
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Only `k` is left of what was drawn since `was` was copied
fn faint(c: &mut Canvas, (x, y, was): &(usize, usize, Picture), k: f32) {
    let k = (k.clamp(0.0, 1.0) * 256.0) as i32;
    for row in 0..was.h {
        let from = (y + row) * c.w + x;
        for (now, was) in c.px[from..from + was.w].iter_mut().zip(&was.px[row * was.w..]) {
            for (n, w) in now.iter_mut().zip(was) {
                *n = (*w as i32 + (((*n as i32 - *w as i32) * k) >> 8)) as u8;
            }
        }
    }
}

fn keep(v: f32, most: f32) -> f32 {
    v.round().min(most - 8.0).max(8.0)
}

fn backdrop(t: &Theme, art: &Option<Arc<Picture>>, w: usize, h: usize, scale: f32) -> (Picture, Picture) {
    let mut p = Picture::new(w, h);
    let (a, b) = (t.accent, t.accent2);
    for y in 0..h {
        for x in 0..w {
            let k = if w > 1 { x as f32 / (w - 1) as f32 } else { 0.0 };
            let c = Colour(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k, 1.0);
            p.px[y * w + x] = [(c.2 * 255.0).round() as u8, (c.1 * 255.0).round() as u8, (c.0 * 255.0).round() as u8, 255];
        }
    }
    if let Some(art) = art {
        let mut c = Canvas::new(w, h, p.px.as_mut_slice(), UNUSED);
        c.framed(art, Rect::new(0.0, 0.0, w as f32, h as f32), 0.0, 1.0);
    }
    let sharp = p.halved();
    let soft = sharp.blurred((4.0 * scale).round().max(1.0) as usize);
    (sharp, soft)
}

/// What the cover shines with, on something as wide and as high as the player. Only its colours, as text is on it
fn wash(t: &Theme, art: &Option<Arc<Picture>>) -> Picture {
    const W: usize = 68;
    const H: usize = 22;
    let mut p = Picture::new(W, H);
    match art {
        Some(a) => Canvas::new(W, H, &mut p.px, UNUSED).framed(a, Rect::new(0.0, 0.0, W as f32, H as f32), 0.0, 1.0),
        None => p = backdrop(t, art, W * 2, H * 2, 1.0).0,
    }
    // So softly that nothing of the picture is left
    let mut p = p.blurred(16);
    let base = [t.raised.2, t.raised.1, t.raised.0];
    for (i, px) in p.px.iter_mut().enumerate() {
        let c = [0, 1, 2].map(|k| px[k] as f32 / 255.0);
        let grey = c[2] * 0.2126 + c[1] * 0.7152 + c[0] * 0.0722;
        // Strongest beside the cover, and gone before the far end
        let along = (i % W) as f32 / W as f32;
        let a = 0.9 - 0.5 * along;
        let own: [f32; 3] = std::array::from_fn(|k| (base[k] + (c[k] - grey) * 0.62 + (grey - 0.5) * 0.08).clamp(0.0, 1.0));
        *px = [own[0] * a, own[1] * a, own[2] * a, a].map(|v| (v * 255.0).round() as u8);
    }
    p
}

impl Float {
    /// A button is held on its own window
    pub fn pressed(&self) -> bool {
        self.press.is_some()
    }
}

impl Dock {
    fn float_pad(&self) -> f32 {
        (PAD * self.scale).round()
    }

    fn float_body_size(&self, words: bool) -> (f32, f32) {
        ((WIDE * self.scale).round().max(1.0), ((if words { TALL_WORDS } else { TALL }) * self.scale).round().max(1.0))
    }

    /// With `lyrics` on, and words for the song found, the line is shown below the card
    fn float_words(&self) -> bool {
        self.config.lyrics && self.playing().is_some_and(|p| self.words_now(&p).is_some())
    }

    fn float_screen(&self, p: POINT) -> Option<(RECT, RECT, f32)> {
        self.screens
            .iter()
            .copied()
            .find(|(s, ..)| p.x >= s.left && p.x < s.right && p.y >= s.top && p.y < s.bottom)
            .or_else(|| self.screens.iter().copied().find(|(s, ..)| *s == self.screen))
            .or_else(|| self.screens.first().copied())
    }

    fn float_window_pos(&self) -> POINT {
        let pad = self.float_pad() as i32;
        POINT { x: self.float.at.0 - pad, y: self.float.at.1 - pad }
    }

    fn place_float_from_config(&mut self) {
        let (bw, bh) = self.float_body_size(self.float_words());
        let f = self.config.floater.clone();
        let placed = !(f.x < 0.0 && f.y < 0.0);
        let want = POINT { x: f.x.round() as i32, y: f.y.round() as i32 };
        let screen = if placed {
            self.float_screen(want)
        } else {
            self.screens.iter().find(|s| s.0 == self.screen).or(self.screens.first()).copied()
        };
        let Some((s, _, _)) = screen else { return };
        let (x, y) = if placed {
            (keep(f.x - s.left as f32, s.right as f32 - s.left as f32 - bw) + s.left as f32, keep(f.y - s.top as f32, s.bottom as f32 - s.top as f32 - bh) + s.top as f32)
        } else {
            (
                keep(s.right as f32 - s.left as f32 - bw - 40.0, s.right as f32 - s.left as f32 - bw) + s.left as f32,
                keep(s.bottom as f32 - s.top as f32 - bh - 140.0, s.bottom as f32 - s.top as f32 - bh) + s.top as f32,
            )
        };
        self.float.at = (x.round() as i32, y.round() as i32);
        self.float.placed = true;
    }

    fn make_float_window(&mut self) -> bool {
        unsafe {
            let Ok(instance) = GetModuleHandleW(None) else { return false };
            let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let Ok(hwnd) = CreateWindowExW(style, w!("lowdock-float"), w!("lowdock player"), WS_POPUP, 0, 0, 10, 10, None, None, Some(instance.into()), None) else {
                return false;
            };
            self.float.hwnd = Some(hwnd);
            self.float.sheet = None;
            self.float.shown = false;
            self.float.dirty = true;
            self.float.drawn = 0;
            self.float.hits.clear();
            self.float.behind = None;
            self.all.push(hwnd);
            let hide = self.glassy() && self.config.live_glass && self.can_hide;
            let _ = SetWindowDisplayAffinity(hwnd, if hide { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
            true
        }
    }

    fn destroy_float_window(&mut self) {
        if let Some(hwnd) = self.float.hwnd.take() {
            self.all.retain(|h| *h != hwnd);
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
                if DestroyWindow(hwnd).is_err() {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        self.float.sheet = None;
        self.float.shown = false;
        self.float.empty = false;
        self.float.hits.clear();
        self.float.pointer = (-1.0, -1.0);
        self.float.behind = None;
    }

    pub fn float_shutdown(&mut self) {
        self.destroy_float_window();
    }

    /// Starts pulling the player out of the dock, with `p` the pointer on the screen and `grab` where on the
    /// body it took hold
    pub fn pull_float(&mut self, p: POINT, grab: (f32, f32)) {
        let from = self.card_or_cover(p);
        self.told.took_player();
        self.config.floater.open = true;
        self.float.pulling = true;
        self.float.from_dock = true;
        self.float.grab = grab;
        self.float.placed = true;
        self.float.returning = false;
        self.float.press = None;
        self.float.dirty = true;
        self.carry_float(p, grab);
        let (w, h) = self.float_body_size(self.float_words());
        self.float.hold = ((grab.0 / w).clamp(0.0, 1.0), (grab.1 / h).clamp(0.0, 1.0));
        self.start_morph(Goal::Stay, from, false, true);
    }

    /// Whether it becomes one liquid with the dock. Also when effects are light because somebody chose that, as it only
    /// takes a moment, but not on a computer that struggles or has its animations off.
    fn morphs(&self) -> bool {
        self.config.lively && self.open && (!self.effects.light || self.effects.why == Some("that is the setting"))
    }

    fn start_morph(&mut self, goal: Goal, seed: Rect, out: bool, joined: bool) {
        self.float.sinking = None;
        self.float.morph = self.morphs().then(|| Morph::new(goal, seed, out, joined, self.scale));
        self.float.host = self.hwnd;
        self.float.in_dock = self.float.morph.is_some() && joined;
        if !self.behind_all {
            self.told.deep = false; // the glass has to reach further up
        }
        self.dirty = true;
    }

    fn on_screen(&self, r: Rect) -> Rect {
        Rect::new(r.x + self.at.x as f32, r.y + self.at.y as f32, r.w, r.h)
    }

    /// How much of the cover is on the dock, and not on the drop
    pub fn cover_here(&self) -> f32 {
        self.float.morph.as_ref().filter(|_| self.float.in_dock && self.float.host == self.hwnd).map_or(1.0, |m| m.grown.at.clamp(0.0, 1.0))
    }

    /// The dock's slab on the screen
    fn slab_there(&self) -> Rect {
        self.on_screen(self.pill_of(&self.geometry()).1)
    }

    /// The cover on the dock, or else its middle
    fn cover_there(&self) -> Rect {
        let s = self.scale;
        let found = self.spots.iter().find(|i| i.0.kind == Kind::Media).map(|i| self.on_screen(i.1.grown(-i.1.w * 0.06)));
        found.unwrap_or_else(|| {
            let r = self.slab_there();
            Rect::new(r.x + r.w / 2.0 - 14.0 * s, r.y + r.h / 2.0 - 14.0 * s, 28.0 * s, 28.0 * s)
        })
    }

    /// What it is pulled out of: the player beside the dock if the pointer has that, or the cover
    fn card_or_cover(&self, p: POINT) -> Rect {
        let there = |r: Rect| self.on_screen(r);
        let near = |r: &Rect| r.grown(90.0 * self.scale).holds(p.x as f32, p.y as f32);
        let player = self.told.has_player().then_some(self.told.rect).flatten();
        player.or(self.float_from).map(there).filter(near).unwrap_or_else(|| self.cover_there())
    }

    /// The player as it is on the screen now
    fn body_there(&self) -> Rect {
        let (w, h) = self.float_body_size(self.float_words());
        let full = Rect::new(self.float.at.0 as f32, self.float.at.1 as f32, w, h);
        self.float.morph.as_ref().map_or(full, |m| m.body(&full, if m.own().is_some() { (0.5, 0.5) } else { self.float.hold }))
    }

    /// Where the whole player would be if it opened around the middle of this
    fn around(&self, body: &Rect) -> (f32, f32) {
        let (w, h) = self.float_body_size(self.float_words());
        (body.x + (body.w - w) / 2.0, body.y + (body.h - h) / 2.0)
    }

    /// How it is lit without glass, as the dock
    fn light_of(&self, t: &Theme) -> Lit {
        Lit { line: t.text.alpha(0.13), rim: t.accent.alpha(0.5), rim2: t.accent2, scale: self.scale }
    }

    fn ripple(&mut self, p: (f32, f32)) {
        let r = self.slab_there();
        let part = if self.sideways() { (p.1 - r.y) / r.h.max(1.0) } else { (p.0 - r.x) / r.w.max(1.0) };
        self.dance.poke(part.clamp(0.05, 0.95));
    }

    /// Moves the liquid on, and says who draws the player
    fn follow_morph(&mut self, step: f32) {
        let Some(mut m) = self.float.morph.take() else {
            self.float.in_dock = false;
            return;
        };
        let sinks = m.goal == Goal::Sink;
        if self.float.host != self.hwnd || !self.open {
            // That dock is gone
            self.float.in_dock = false;
            self.float.dirty = true;
            if sinks {
                self.destroy_float_window();
            }
            return;
        }
        let s = self.scale;
        if sinks {
            m.seed = self.cover_there();
        } else if m.swell.at > 0.98 {
            // Over the dock it is only the cover, as that is what it would be there
            let k = 34.0 * s;
            m.seed = Rect::new(0.0, 0.0, k, k);
        }
        m.small = self.float.pulling && self.float.returning;
        m.held = self.float.pulling;
        let dock = self.slab_there();
        let (w, h) = self.float_body_size(self.float_words());
        let hold = if m.own().is_some() { (0.5, 0.5) } else { self.float.hold };
        let place = |m: &Morph, at: (i32, i32)| {
            let (x, y) = m.own().unwrap_or((at.0 as f32, at.1 as f32));
            m.body(&Rect::new(x, y, w, h), hold)
        };
        // However it is held up, the dock mustn't wait for it for good
        let mut gone = sinks && self.float.sinking.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3);
        if !sinks {
            self.float.sinking = None;
        }
        for e in m.go(&dock, &place(&m, self.float.at), step.min(0.05), s) {
            match e {
                Event::Ripple(p) => self.ripple(p),
                Event::Swallowed(p) => {
                    self.ripple(p);
                    gone = true;
                }
                Event::Arrived => {
                    if let Goal::Stay = m.goal {
                        self.config.floater.x = self.float.at.0 as f32;
                        self.config.floater.y = self.float.at.1 as f32;
                        self.config.save();
                    }
                }
            }
        }
        if gone {
            self.float.sinking = None;
            self.float.pulling = false;
            self.dirty = true;
            self.float.in_dock = false;
            self.destroy_float_window();
            return;
        }
        if let Some((x, y)) = m.own() {
            self.float.at = (x.round() as i32, y.round() as i32);
        }
        // The dock's window ends somewhere, and there it has to be a window of its own
        let body = place(&m, self.float.at);
        let window = self.on_screen(Rect::new(0.0, 0.0, self.size.0, self.size.1));
        let fits = body.x - 24.0 * s >= window.x && body.y - 24.0 * s >= window.y && body.x + body.w + 24.0 * s <= window.x + window.w && body.y + body.h <= window.y + window.h;
        let was = self.float.in_dock;
        self.float.in_dock = fits && (m.hangs() || m.small || sinks || m.grown.at < 0.98);
        self.dirty |= was || self.float.in_dock || m.hangs() || m.moves();
        self.float.dirty |= was != self.float.in_dock || m.moves();
        if !m.settled() {
            self.float.morph = Some(m);
        }
    }

    /// The liquid, and the player on it, in the dock's own window. Under the icons
    pub fn pour_float(&self, c: &mut Canvas, slab: Rect, t: &Theme, solid: f32, wave: Option<&crate::canvas::Wave>) {
        let Some(m) = self.float.morph.as_ref().filter(|_| self.hwnd == self.float.host) else { return };
        let s = self.scale;
        let (x, y) = (self.at.x as f32, self.at.y as f32);
        let body = self.body_there();
        let mut neck = m.neck(&self.slab_there(), &body, s, self.float.in_dock);
        for cone in &mut neck {
            (cone.from, cone.to) = ((cone.from.0 - x, cone.from.1 - y), (cone.to.0 - x, cone.to.1 - y));
        }
        if neck.is_empty() && !self.float.in_dock {
            return;
        }
        // Once the player has its own window only what is left on the dock is drawn here
        let drop = if self.float.in_dock { Rect::new(body.x - x, body.y - y, body.w, body.h) } else { Rect::new(neck[0].from.0 - 1.0, neck[0].from.1 - 1.0, 2.0, 2.0) };
        let behind = self.behind.as_ref().filter(|_| self.glassy()).map(|b| (&b.0, &b.1, b.2));
        c.pour(&Pour {
            slab,
            radius: 22.0 * s,
            drop,
            round: if self.float.in_dock { m.round(&drop, s) } else { 1.0 },
            goo: if self.float.in_dock { Morph::goo(&self.slab_there(), &body) } else { 24.0 } * s,
            behind,
            tint: t.surface,
            amount: self.config.alpha(),
            solid,
            line: t.text.alpha(0.13),
            wave,
            scale: s,
            neck: &neck,
            into: self.float.in_dock.then_some((t.raised, 0.78, 0.97, m.grown.at.max(if m.wide_seed() { 1.0 - m.swell.at } else { 0.0 }).clamp(0.0, 1.0))),
            lit: Some(self.light_of(t)),
        });
    }

    /// What is on it, over the icons
    pub fn draw_float_here(&mut self, c: &mut Canvas, t: &Theme) {
        if !self.float.in_dock || self.float.morph.is_none() || self.hwnd != self.float.host {
            return;
        }
        let b = self.body_there();
        let body = Rect::new(b.x - self.at.x as f32, b.y - self.at.y as f32, b.w, b.h);
        let words = self.float_words();
        // Drawn each time here, so there is nothing to keep
        let kept = self.bars_at.take();
        self.draw_card(c, body, t, words);
        self.bars_at = kept;
    }

    /// After the dock was drawn with the player in it, so that there is no moment without one
    pub fn empty_float(&mut self) {
        if !self.float.in_dock || self.float.empty {
            return;
        }
        let (Some(hwnd), Some(mut sheet)) = (self.float.hwnd, self.float.sheet.take()) else { return };
        let (w, h, was) = (sheet.w, sheet.h, sheet.used);
        sheet.used = Canvas::new(w, h, sheet.pixels(), was).used;
        let pad = self.float_pad() as i32;
        present(hwnd, &sheet, POINT { x: self.float.at.0 - pad, y: self.float.at.1 - pad }, None);
        self.float.sheet = Some(sheet);
        self.float.empty = true;
        self.float.dirty = true;
    }

    /// The pointer moved with the button held on the dock
    pub fn pull_along(&mut self) {
        let mut p = POINT::default();
        if self.float.pulling && self.float.from_dock && unsafe { GetCursorPos(&mut p) }.is_ok() {
            self.drag_float_to(p);
        }
    }

    /// From the song's menu: out where it was last, or away again
    pub fn toggle_float(&mut self) {
        if self.config.floater.open {
            return self.close_float();
        }
        self.config.floater.open = true;
        self.config.save();
        self.place_float_from_config();
        if self.morphs() && self.playing().is_some() {
            let (x, y) = self.float.at;
            let from = self.cover_there();
            self.told.took_player();
            let start = self.around(&from);
            self.start_morph(Goal::Stay, from, false, true);
            if let Some(m) = &mut self.float.morph {
                m.send(Goal::Go((x as f32, y as f32)), start);
            }
            self.float.at = (start.0.round() as i32, start.1.round() as i32);
        }
    }

    pub fn drag_float_to(&mut self, p: POINT) {
        if !self.float.pulling {
            return;
        }
        self.carry_float(p, self.float.grab);
        let w = self.float_window_pos();
        self.float.pointer = ((p.x - w.x) as f32, (p.y - w.y) as f32);
    }

    fn carry_float(&mut self, p: POINT, grab: (f32, f32)) {
        let (bw, bh) = self.float_body_size(self.float_words());
        let Some((s, _, _)) = self.float_screen(p) else { return };
        let (sw, sh) = (s.right as f32 - s.left as f32, s.bottom as f32 - s.top as f32);
        // In the dock it is only as large as the cover, and stays under the pointer
        let open = self.float.morph.as_ref().filter(|_| self.float.pulling).map_or(1.0, |m| if m.joined || m.small { 0.0 } else { m.grown.at.clamp(0.0, 1.0) });
        let keep = |v: f32, most: f32| v + (keep(v, most) - v) * open;
        let x = s.left as f32 + keep(p.x as f32 - grab.0 - s.left as f32, sw - bw);
        let y = s.top as f32 + keep(p.y as f32 - grab.1 - s.top as f32, sh - bh);
        let (nx, ny) = (x.round() as i32, y.round() as i32);
        if (nx, ny) != self.float.at {
            self.float.at = (nx, ny);
            if let Some(hwnd) = self.float.hwnd {
                let pad = self.float_pad() as i32;
                let _ = unsafe { SetWindowPos(hwnd, None, nx - pad, ny - pad, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            }
        }
        let over = self.float_over_dock(p) || self.over_mirror(p);
        if over && !self.float.returning && !self.open {
            self.show();
        }
        self.float.returning = over;
    }

    fn float_over_dock(&self, p: POINT) -> bool {
        let s = self.scale;
        let r = self.stretched();
        let area = self.to_window(Rect::new(r.x - 12.0 * s, r.y - 12.0 * s, r.w + 24.0 * s, self.depth() - (r.y - 12.0 * s)));
        area.holds(p.x as f32 - self.at.x as f32, p.y as f32 - self.at.y as f32)
    }

    /// Windows doesn't always say that the button was let go of: another window can take the pointer meanwhile. Then the
    /// player would be held for good, and the dock, which waits for that to end, never come out again.
    pub fn notice_let_go(&mut self) {
        let holds = self.float.pulling || self.float.press.is_some() || self.seeking.is_some() || self.player_press.is_some();
        // Either, as they can be swapped
        let down = [VK_LBUTTON, VK_RBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0);
        if !holds || down {
            self.float.lost = None;
            return;
        }
        // Mostly it only hasn't been told yet
        if self.float.lost.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(150) {
            return;
        }
        self.float.lost = None;
        self.float.press = None;
        self.player_press = None;
        self.stop_seeking();
        if self.float.pulling {
            // Where it was last, and not where the pointer has gone since
            let (at, grab) = (self.float.at, self.float.grab);
            self.put_float(POINT { x: at.0 + grab.0 as i32, y: at.1 + grab.1 as i32 });
        }
    }

    /// Lets go of the player where it is. Over the dock it goes away, or it stays where it was put.
    pub fn let_go_float(&mut self) {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        self.put_float(p);
    }

    fn put_float(&mut self, p: POINT) {
        if self.float.pulling {
            self.carry_float(p, self.float.grab);
        }
        let over = self.float.returning;
        self.float.pulling = false;
        self.float.from_dock = false;
        self.float.returning = false;
        self.float.press = None;
        self.float.moving = false;
        // Still hanging on it, or as good as in it
        if over || self.float.morph.as_ref().is_some_and(|m| m.joined && morph::apart(&self.slab_there(), &self.body_there()) < 12.0 * self.scale) {
            self.config.floater.open = false;
            self.config.save();
            self.sink_float();
        } else {
            // Back onto the screen, if it was let go of half off it
            let (was, from) = (self.float.at, self.around(&self.body_there()));
            self.carry_float(p, self.float.grab);
            self.float.returning = false;
            let to = self.float.at;
            if let Some(m) = self.float.morph.as_mut().filter(|_| to != was) {
                m.send(Goal::Go((to.0 as f32, to.1 as f32)), from);
            }
            self.config.floater.open = true;
            self.config.floater.x = self.float.at.0 as f32;
            self.config.floater.y = self.float.at.1 as f32;
            self.config.save();
            self.float.dirty = true;
        }
    }

    /// Back into the dock, as far as that is there to see
    fn sink_float(&mut self) {
        self.float.had = false;
        let body = self.body_there();
        let slab = self.slab_there();
        // From another screen it only goes
        let near = self.screen.left as f32 <= body.x + body.w && body.x <= self.screen.right as f32;
        if !self.morphs() || !near || self.over_mirror(POINT { x: (body.x + body.w / 2.0) as i32, y: (body.y + body.h / 2.0) as i32 }) {
            self.float.morph = None;
            self.float.in_dock = false;
            self.float.placed = false;
            self.dirty = true;
            return self.destroy_float_window();
        }
        if self.float.morph.is_none() {
            let joined = morph::apart(&slab, &body) <= 0.0;
            self.start_morph(Goal::Sink, self.cover_there(), true, joined);
        }
        let from = self.around(&body);
        if let Some(m) = &mut self.float.morph {
            m.send(Goal::Sink, from);
        }
        self.float.at = (from.0.round() as i32, from.1.round() as i32);
    }

    fn close_float(&mut self) {
        self.config.floater.open = false;
        if self.float.morph.is_none() {
            self.config.floater.x = self.float.at.0 as f32;
            self.config.floater.y = self.float.at.1 as f32;
        }
        self.float.pulling = false;
        self.float.from_dock = false;
        self.float.returning = false;
        self.float.press = None;
        self.float.moving = false;
        self.config.save();
        self.sink_float();
        self.dirty = true;
    }

    fn track_float_pointer(&mut self, p: POINT) {
        if self.float.hwnd.is_none() {
            return;
        }
        let w = self.float_window_pos();
        self.float.pointer = ((p.x - w.x) as f32, (p.y - w.y) as f32);
    }

    pub fn follow_float_pointer(&mut self, p: POINT) {
        if self.float.hwnd.is_none() {
            return;
        }
        let w = self.float_window_pos();
        let over = self.float.pulling || unsafe { WindowFromPoint(p) == self.float.hwnd.unwrap_or_default() };
        self.float.pointer = if over { ((p.x - w.x) as f32, (p.y - w.y) as f32) } else { (-1.0, -1.0) };
    }

    fn float_pressed(&mut self, p: POINT) {
        if self.float.hwnd.is_none() {
            return;
        }
        self.track_float_pointer(p);
        let (x, y) = self.float.pointer;
        let hit = self.float.hits.iter().rev().find(|h| h.0.holds(x, y)).cloned();
        let allow = !hit.as_ref().is_some_and(|h| matches!(h.1, Do::Dismiss | Do::Seek));
        if self.start_seeking(hit, x) {
            self.follow_float(0.0);
        }
        self.float.press = Some((p.x, p.y, allow));
        self.float.grab = (p.x as f32 - self.float.at.0 as f32, p.y as f32 - self.float.at.1 as f32);
    }

    fn float_moved(&mut self, p: POINT) {
        if self.float.hwnd.is_none() {
            return;
        }
        let lit = |d: &Self| d.float.hits.iter().rposition(|h| h.0.holds(d.float.pointer.0, d.float.pointer.1));
        let was = (lit(self), self.float.pointer.0 >= 0.0, self.seeking);
        self.track_float_pointer(p);
        self.seek_along(self.float.pointer.0);
        // At once, as the dock itself may be at rest and look only now and then
        if self.float.press.is_none_or(|p| !p.2) && was != (lit(self), self.float.pointer.0 >= 0.0, self.seeking) {
            self.follow_float(0.0);
        }
        if let Some((sx, sy, allow)) = self.float.press {
            let far = ((p.x - sx) as f32).hypot((p.y - sy) as f32) > DRAG * self.scale;
            let sinks = self.float.morph.as_ref().is_some_and(|m| m.goal == Goal::Sink);
            if allow && far && !self.float.pulling && !sinks {
                self.float.pulling = true;
                self.float.from_dock = false;
                self.float.returning = false;
                let (w, h) = self.float.size;
                self.float.hold = ((self.float.grab.0 / w.max(1.0)).clamp(0.0, 1.0), (self.float.grab.1 / h.max(1.0)).clamp(0.0, 1.0));
            }
            if self.float.pulling && !self.float.from_dock {
                self.drag_float_to(p);
            }
        }
    }

    fn float_released(&mut self, p: POINT) {
        if self.float.hwnd.is_none() {
            return;
        }
        self.track_float_pointer(p);
        if self.float.pulling {
            self.drag_float_to(p);
            self.let_go_float();
            return;
        }
        let Some((sx, sy, _)) = self.float.press.take() else { return };
        if self.stop_seeking() {
            self.follow_float(0.0);
            return;
        }
        if ((p.x - sx) as f32).hypot((p.y - sy) as f32) > DRAG * self.scale {
            return;
        }
        let (x, y) = self.float.pointer;
        let Some((rect, what)) = self.float.hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| (h.0, h.1.clone())) else { return };
        if matches!(what, Do::Dismiss) {
            self.close_float();
            return;
        }
        let old = std::mem::replace(&mut self.pointer, self.float.pointer);
        self.click_on((rect, what));
        self.pointer = old;
        self.float.dirty = true;
        self.follow_float(0.0);
    }

    /// Each frame: keeps the words, the place and the window, and draws only when something on it changed.
    pub fn follow_float(&mut self, step: f32) {
        let now = Instant::now();
        // Taken hold of, it can reach the dock
        if self.float.pulling && self.float.morph.is_none() && self.morphs() {
            let (body, dock) = (self.body_there(), self.slab_there());
            if morph::apart(&dock, &body) < 70.0 * self.scale {
                self.start_morph(Goal::Stay, Rect::new(0.0, 0.0, 34.0 * self.scale, 34.0 * self.scale), true, false);
            }
        }
        if step > 0.0 {
            self.follow_morph(step);
        }
        if !self.config.floater.open && !self.float.pulling && self.float.morph.is_none() {
            if self.float.hwnd.is_some() {
                self.destroy_float_window();
            }
            self.float.placed = false;
            self.float.had = false;
            self.float.moving = false;
            return;
        }
        let playing = self.playing();
        if playing.is_some() {
            self.float.between = None;
            self.float.had = true;
        } else if self.float.had && self.float.between.is_none() {
            self.float.between = Some(now);
        }
        let bridge = self.float.had && self.float.between.is_some_and(|t| now.duration_since(t) < BETWEEN);
        if playing.is_none() && !bridge {
            if self.float.hwnd.is_some() {
                self.destroy_float_window();
            }
            (self.float.morph, self.float.in_dock) = (None, false);
            self.float.moving = false;
            return;
        }
        let words = match &playing {
            Some(p) if self.config.lyrics => {
                self.lyrics.want(p);
                self.words_now(p)
            }
            _ => None,
        };
        if let (Some(p), Some((lines, i))) = (&playing, &words) {
            let key = format!("{}\n{}\n{}", p.title, p.artist, p.length);
            if key != self.float.song {
                self.float.song = key;
                self.float.sung = Sung::default();
            }
            self.float.sung.set(lines, *i, p.now() + 0.12, now);
        }
        // On its way it has a place already, and the kept one is where it was before
        if !self.float.placed && self.float.morph.is_none() {
            self.place_float_from_config();
        }
        if self.float.in_dock || self.float.hwnd.is_none() && !self.make_float_window() {
            return;
        }
        if !self.effects.light {
            if self.float.sung.turning() {
                self.float.moving = true;
                self.float.dirty = true;
            } else if self.float.moving || self.float.sung.turned() {
                self.float.moving = false;
                self.float.dirty = true;
            }
        } else if self.float.moving {
            self.float.moving = false;
            self.float.dirty = true;
        }
        let to = (self.float.returning && self.float.morph.is_none()) as u8 as f32;
        if self.float.shrunk != to {
            let v = self.float.shrunk;
            self.float.shrunk = if !self.animates() || (to - v).abs() < 0.01 { to } else { v + (to - v) * (1.0 - (-18.0 * step).exp()) };
            self.float.dirty = true;
        }
        let show = words.is_some();
        let t = self.theme();
        let key = self.float_key(&t, show);
        if key != self.float.drawn || self.float.dirty {
            self.float.dirty = false;
            self.float.drawn = key;
            self.draw_float(&t, show);
        }
    }

    fn float_key(&mut self, t: &Theme, words: bool) -> u64 {
        let mut h = DefaultHasher::new();
        let colour = |h: &mut DefaultHasher, c: Colour| (c.0.to_bits(), c.1.to_bits(), c.2.to_bits(), c.3.to_bits()).hash(h);
        self.scale.to_bits().hash(&mut h);
        self.config.glass.hash(&mut h);
        self.effects.light.hash(&mut h);
        self.config.lyrics.hash(&mut h);
        for c in [t.surface, t.raised, t.text, t.muted, t.line, t.accent, t.accent2, t.badge] {
            colour(&mut h, c);
        }
        words.hash(&mut h);
        self.seeking.map(|k| k.1.to_bits()).hash(&mut h);
        match self.playing() {
            Some(p) => {
                1u8.hash(&mut h);
                p.title.hash(&mut h);
                p.artist.hash(&mut h);
                p.length.to_bits().hash(&mut h);
                p.playing.hash(&mut h);
                p.can.hash(&mut h);
                p.art.as_ref().map(|a| Arc::as_ptr(a) as usize).hash(&mut h);
                (p.now() as usize).hash(&mut h);
            }
            None => 0u8.hash(&mut h),
        }
        self.float.sung.hash_state(&mut h);
        let (bw, bh) = self.float_body_size(words);
        let pad = self.float_pad();
        let body_hover = Rect::new(pad, pad, bw, bh).holds(self.float.pointer.0, self.float.pointer.1);
        body_hover.hash(&mut h);
        self.float.hits.iter().rposition(|(r, _)| r.holds(self.float.pointer.0, self.float.pointer.1)).hash(&mut h);
        h.finish()
    }

    fn float_backdrop(&mut self, t: &Theme, w: usize, h: usize) -> Option<(&Picture, &Picture)> {
        let playing = self.playing();
        let art = playing.as_ref().and_then(|p| p.art.clone());
        let mut hasher = DefaultHasher::new();
        (
            w,
            h,
            playing.as_ref().map(|p| p.title.as_str()),
            playing.as_ref().map(|p| p.artist.as_str()),
            t.accent.0.to_bits(),
            t.accent.1.to_bits(),
            t.accent.2.to_bits(),
            t.accent2.0.to_bits(),
            t.accent2.1.to_bits(),
            t.accent2.2.to_bits(),
            art.as_ref().map(|a| Arc::as_ptr(a) as usize),
            self.scale.to_bits(),
        )
            .hash(&mut hasher);
        let key = hasher.finish();
        if self.float.behind.as_ref().is_none_or(|b| b.0 != key) {
            let (sharp, soft) = backdrop(t, &art, w, h, self.scale);
            self.float.behind = Some((key, sharp, soft));
        }
        self.float.behind.as_ref().map(|b| (&b.1, &b.2))
    }

    fn draw_float(&mut self, t: &Theme, words: bool) {
        let Some(hwnd) = self.float.hwnd else { return };
        let s = self.scale;
        let (bw, bh) = self.float_body_size(words);
        let pad = self.float_pad();
        let win_w = (bw + pad * 2.0).ceil() as usize;
        let win_h = (bh + pad * 2.0).ceil() as usize;
        if self.float.sheet.as_ref().is_none_or(|k| k.w != win_w || k.h != win_h) {
            self.float.sheet = Sheet::new(win_w, win_h).ok();
        }
        let Some(mut sheet) = self.float.sheet.take() else { return };
        let was = sheet.used;
        let mut c = Canvas::new(win_w, win_h, sheet.pixels(), was);
        let there = self.body_there();
        let body = Rect::new(there.x - self.float.at.0 as f32 + pad, there.y - self.float.at.1 as f32 + pad, there.w, there.h);
        if self.glassy() {
            if let Some((sharp, soft)) = self.float_backdrop(t, win_w, win_h) {
                c.glass(body, 22.0 * s, sharp, soft, (0.0, 0.0), t.raised, 0.78, s);
            } else {
                c.round(body, 22.0 * s, t.raised.alpha(0.97));
            }
        } else {
            let (round, lit) = (self.float_round(&body), self.light_of(t));
            c.shadow(body, round, 18.0 * s);
            c.lit_slab(body, round, t.raised.alpha(0.97), lit.line, lit.rim, lit.rim2, "bottom", s);
        }
        let kept = self.bars_at.take();
        let hits = self.draw_card(&mut c, body, t, words);
        if self.float.shrunk > 0.0 {
            let k = 1.0 - 0.3 * self.float.shrunk;
            let all = Rect::new(0.0, 0.0, win_w as f32, win_h as f32);
            let (_, _, whole) = c.copy(&all);
            c.wipe(&all);
            let (w, h) = (all.w * k, all.h * k);
            c.picture(&whole, Rect::new((all.w - w) / 2.0, (all.h - h) / 2.0, w, h), k);
        }
        c.touchable(body);
        let used = c.used;
        sheet.used = used;
        self.float.hits = hits;
        self.float.bars_at = self.bars_at.take();
        self.bars_at = kept;
        self.float.empty = false;
        let at = POINT { x: self.float.at.0 - pad as i32, y: self.float.at.1 - pad as i32 };
        present(hwnd, &sheet, at, None);
        self.float.sheet = Some(sheet);
        if !self.float.shown {
            self.float.shown = true;
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        self.float.size = (bw, bh);
    }

    fn float_round(&self, body: &Rect) -> f32 {
        self.float.morph.as_ref().map_or(22.0 * self.scale, |m| m.round(body, self.scale))
    }

    /// The colours of the cover on it, which are made once for each
    fn float_wash(&mut self, t: &Theme) {
        let art = self.playing().and_then(|p| p.art);
        let mut h = DefaultHasher::new();
        art.as_ref().map(|a| Arc::as_ptr(a) as usize).hash(&mut h);
        [t.raised, t.accent, t.accent2].iter().for_each(|c| (c.0.to_bits(), c.1.to_bits(), c.2.to_bits()).hash(&mut h));
        let key = h.finish();
        if self.float.wash.as_ref().is_none_or(|w| w.0 != key) {
            self.float.wash = Some((key, wash(t, &art)));
        }
    }

    /// What is on the player, wherever its body is. On the drop that is only the cover. As that opens, the cover goes to
    /// its place, and the rest comes in after it.
    fn draw_card(&mut self, c: &mut Canvas, body: Rect, t: &Theme, words: bool) -> Vec<(Rect, Do)> {
        let s = self.scale;
        let (fw, fh) = self.float_body_size(words);
        let round = self.float_round(&body);
        let (open, left) = self.float.morph.as_ref().map_or((1.0, 0.0), |m| (m.grown.at.clamp(0.0, 1.0), if m.wide_seed() { smooth(0.4, 0.0, m.swell.at) } else { 0.0 }));
        if !self.glassy() && open > 0.0 {
            self.float_wash(t);
            if let Some((_, p)) = &self.float.wash {
                let e = 1.5 * s;
                c.framed(p, body.grown(-e), (round - e).max(0.0), open);
            }
        }
        if open >= 1.0 {
            // In the middle of it, as it wobbles around that
            return self.draw_card_on(c, Rect::new(body.x + (body.w - fw) / 2.0, body.y + (body.h - fh) / 2.0, fw, fh), t, words);
        }
        let Some((at, radius)) = self.float.morph.as_ref().map(|m| m.cover(&body, s)) else { return Vec::new() };
        let ink = smooth(0.45, 0.92, open).max(left);
        let mut hits = Vec::new();
        if ink > 0.0 {
            let (clip, was) = (c.clip, c.copy(&body));
            c.set_clip(&body);
            // Beside the cover, from where that is now, or as it was on the player beside the dock
            let (x, y) = if left > 0.0 { (body.x + 2.0 * s, body.y + 4.0 * s) } else { (at.x + at.w - 100.0 * s - 16.0 * s * (1.0 - ink), body.y + (body.h - fh) / 2.0) };
            hits = self.draw_card_on(c, Rect::new(x, y, fw, fh), t, words);
            c.clip = clip;
            // Nothing of its own cover
            faint(c, &was, ink);
            let old = Rect::new(x + 12.0 * s, y + 10.0 * s, 88.0 * s, 88.0 * s).grown(11.0 * s);
            let (ox, oy, was) = was;
            let part = Rect::new((old.x - ox as f32).max(0.0), (old.y - oy as f32).max(0.0), old.w, old.h);
            let mut px = was;
            let (w, h) = (px.w, px.h);
            let (px0, py0, back) = Canvas::new(w, h, &mut px.px, UNUSED).copy(&part);
            c.paste(&(ox + px0, oy + py0, back));
        }
        c.shadow(at, radius, 9.0 * s * open.max(left));
        match self.playing().and_then(|p| p.art) {
            Some(a) => c.framed(&a, at, radius, 1.0),
            None => {
                c.round(at, radius, t.surface);
                self.say(c, "\u{266a}", at.x + at.w / 2.0, at.y + at.h / 2.0, at.w / s * 0.386, 400, t.muted, at.w, crate::view::Side::Middle);
            }
        }
        hits
    }

    /// Only the bars, over what was behind them
    pub fn move_float_bars(&mut self) {
        let (Some(hwnd), Some(at), Some(mut sheet)) = (self.float.hwnd, self.float.bars_at.take(), self.float.sheet.take()) else { return };
        let (w, h, was) = (sheet.w, sheet.h, sheet.used);
        let mut c = Canvas::new(w, h, sheet.pixels(), UNUSED);
        c.paste(&at.1);
        self.paint_bars(&mut c, &at.0, &self.bars, at.2);
        let part = c.used;
        sheet.used = was;
        present(hwnd, &sheet, self.float_window_pos(), Some(part));
        (self.float.bars_at, self.float.sheet) = (Some(at), Some(sheet));
    }

    fn draw_card_on(&mut self, c: &mut Canvas, body: Rect, t: &Theme, words: bool) -> Vec<(Rect, Do)> {
        let s = self.scale;
        let body_hover = body.holds(self.float.pointer.0, self.float.pointer.1);
        let close = Rect::new(body.x + body.w - (7.0 + 22.0) * s, body.y + 7.0 * s, 22.0 * s, 22.0 * s);
        let over_close = close.holds(self.float.pointer.0, self.float.pointer.1);
        let mut hits: Vec<(Rect, Do)> = Vec::new();
        {
            let old = std::mem::replace(&mut self.pointer, self.float.pointer);
            self.draw_player(c, body.x + CARD * s, body.y + 2.0 * s, t, &mut hits, BESIDE, true);
            if words {
                let r = Rect::new(body.x + CARD * s + 12.0 * s, body.y + 2.0 * s + 100.0 * s, (330.0 - 24.0) * s, 36.0 * s);
                let mut sung = std::mem::take(&mut self.float.sung);
                std::mem::swap(&mut self.sung, &mut sung);
                self.draw_words(c, r, false, false, 1.0, t);
                std::mem::swap(&mut self.sung, &mut sung);
                self.float.sung = sung;
            }
            self.pointer = old;
        }
        // Only there when it is wanted, as it may be on the screen all day
        if body_hover {
            c.round(close, 11.0 * s, if over_close { t.badge } else { t.text.alpha(0.12) });
            let on_badge = if t.badge.lightness() > 0.6 { Colour::hex(0x111114) } else { Colour::hex(0xffffff) };
            cross(c, close, 3.5 * s, 1.5 * s, if over_close { on_badge } else { t.text });
        }
        hits.push((close, Do::Dismiss));
        hits
    }
}

pub unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_LBUTTONDOWN => {
            let _ = unsafe { SetCapture(hwnd) };
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            crate::dock::with(|d| d.float_pressed(p));
        }
        WM_MOUSEMOVE => {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            crate::dock::with(|d| d.float_moved(p));
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            crate::dock::with(|d| d.float_released(p));
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}
