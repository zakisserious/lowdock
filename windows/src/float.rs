//! The player pulled off the dock: a small window of its own, drawn with the same canvas and glass, that stays
//! on top where it is put and is remembered in dock.json. Dragging it onto the dock, or its cross, puts it away.

use crate::{
    canvas::{Canvas, Colour, Picture, Rect, UNUSED},
    config::Theme,
    desktop::Sheet,
    dock::{present, sung::Sung, Dock},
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
    /// How much smaller it is drawn, as it would go into the dock: 0 to 1
    pub shrunk: f32,
    /// Where the pointer was on the body when it was taken hold of
    grab: (f32, f32),
    /// The pointer went down, on the screen, and whether this can be a drag
    press: Option<(i32, i32, bool)>,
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
            self.screens.first().copied()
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
        let over = self.float_over_dock(p);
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

    /// Lets go of the player where it is. Over the dock it goes away, or it stays where it was put.
    pub fn let_go_float(&mut self) {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        if self.float.pulling {
            self.carry_float(p, self.float.grab);
        }
        let over = self.float.returning;
        self.float.pulling = false;
        self.float.from_dock = false;
        self.float.returning = false;
        self.float.press = None;
        self.float.moving = false;
        if over {
            self.config.floater.open = false;
            self.config.floater.x = self.float.at.0 as f32;
            self.config.floater.y = self.float.at.1 as f32;
            self.float.placed = false;
            self.float.had = false;
            self.destroy_float_window();
            self.config.save();
        } else {
            self.config.floater.open = true;
            self.config.floater.x = self.float.at.0 as f32;
            self.config.floater.y = self.float.at.1 as f32;
            self.config.save();
            self.float.dirty = true;
        }
    }

    fn close_float(&mut self) {
        self.config.floater.open = false;
        self.config.floater.x = self.float.at.0 as f32;
        self.config.floater.y = self.float.at.1 as f32;
        self.float.pulling = false;
        self.float.from_dock = false;
        self.float.returning = false;
        self.float.press = None;
        self.float.moving = false;
        self.float.placed = false;
        self.float.had = false;
        self.destroy_float_window();
        self.config.save();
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
        let allow = !self.float.hits.iter().rev().find(|h| h.0.holds(x, y)).is_some_and(|h| matches!(h.1, Do::Dismiss | Do::Seek));
        self.float.press = Some((p.x, p.y, allow));
        self.float.grab = (p.x as f32 - self.float.at.0 as f32, p.y as f32 - self.float.at.1 as f32);
    }

    fn float_moved(&mut self, p: POINT) {
        if self.float.hwnd.is_none() {
            return;
        }
        self.track_float_pointer(p);
        if let Some((sx, sy, allow)) = self.float.press {
            let far = ((p.x - sx) as f32).hypot((p.y - sy) as f32) > DRAG * self.scale;
            if allow && far && !self.float.pulling {
                self.float.pulling = true;
                self.float.from_dock = false;
                self.float.returning = false;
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
    }

    /// Each frame: keeps the words, the place and the window, and draws only when something on it changed.
    pub fn follow_float(&mut self, step: f32) {
        let now = Instant::now();
        if !self.config.floater.open && !self.float.pulling {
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
        if !self.float.placed {
            self.place_float_from_config();
        }
        if self.float.hwnd.is_none() && !self.make_float_window() {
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
        let to = self.float.returning as u8 as f32;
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
        let body = Rect::new(pad, pad, bw, bh);
        let body_hover = body.holds(self.float.pointer.0, self.float.pointer.1);
        if self.glassy() {
            if let Some((sharp, soft)) = self.float_backdrop(t, win_w, win_h) {
                c.glass(body, 22.0 * s, sharp, soft, (0.0, 0.0), t.raised, 0.78, s);
            } else {
                c.round(body, 22.0 * s, t.raised.alpha(0.97));
            }
        } else {
            c.shadow(body, 22.0 * s, 18.0 * s);
            c.round(body, 22.0 * s, t.raised.alpha(0.97));
            c.outline(body, 22.0 * s, 1.0, t.line.alpha(0.6));
        }
        let close = Rect::new(body.x + body.w - (7.0 + 22.0) * s, body.y + 7.0 * s, 22.0 * s, 22.0 * s);
        let over_close = close.holds(self.float.pointer.0, self.float.pointer.1);
        let mut hits: Vec<(Rect, Do)> = Vec::new();
        {
            let old = std::mem::replace(&mut self.pointer, self.float.pointer);
            self.draw_player(&mut c, body.x + CARD * s, body.y + 2.0 * s, t, &mut hits, BESIDE, false);
            if words {
                let r = Rect::new(body.x + CARD * s + 12.0 * s, body.y + 2.0 * s + 100.0 * s, (330.0 - 24.0) * s, 36.0 * s);
                let mut sung = std::mem::take(&mut self.float.sung);
                std::mem::swap(&mut self.sung, &mut sung);
                self.draw_words(&mut c, r, false, false, 1.0, t);
                std::mem::swap(&mut self.sung, &mut sung);
                self.float.sung = sung;
            }
            self.pointer = old;
        }
        let opacity = if body_hover { 1.0 } else { 0.55 };
        if over_close {
            c.round(close, 11.0 * s, t.badge);
        } else {
            c.round(close, 11.0 * s, t.text.alpha(0.1 * opacity));
        }
        let on_badge = if t.badge.lightness() > 0.6 { Colour::hex(0x111114) } else { Colour::hex(0xffffff) };
        let ink = if over_close { on_badge } else { t.text.alpha(opacity) };
        cross(&mut c, close, 3.5 * s, 1.5 * s, ink);
        hits.push((close, Do::Dismiss));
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
