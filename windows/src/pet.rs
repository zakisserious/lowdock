//! A small pet on the dock's upper edge: it walks from end to end, sits and naps, dances while music plays, runs to
//! the pointer when that is on the dock, and is glad about a click. pets/draw.py drew the pictures, which the Linux
//! version uses too. Every screen has its own, which stays there. It has no timer: the dock's own looks whether it is time for a step, and a step draws only the
//! part of the dock where the pet is.

use super::*;
use crate::canvas::{Canvas, Picture};
use std::rc::Rc;

pub const KINDS: [(&str, &str); 6] = [("Cat", "cat"), ("Dog", "dog"), ("Bunny", "bunny"), ("Penguin", "penguin"), ("Duck", "duck"), ("Slime", "slime")];

/// Frames in a row of the picture, and in all of it
const ACROSS: usize = 10;
const FRAMES: usize = 75;
/// What a frame is drawn in
const PARTS: f32 = 136.0;

#[derive(Clone, Copy, Default, PartialEq)]
enum Mood {
    #[default]
    Walk,
    Run,
    Sit,
    Nap,
    Dance,
    Glad,
}

impl Mood {
    /// Its first frame, how many there are, and how long each stays
    fn frames(self) -> (u32, u32, u64) {
        match self {
            Mood::Walk => (0, 20, 33),
            Mood::Run => (0, 20, 22),
            Mood::Sit => (20, 24, 110),
            Mood::Nap => (44, 8, 350),
            Mood::Dance => (52, 20, 40),
            Mood::Glad => (52, 20, 33),
        }
    }
}

pub struct Look {
    kind: String,
    pixels: bool,
    size: usize,
    /// All of its frames as large as they are shown, so that the picture they came from can go
    frames: Vec<Picture>,
}

#[derive(Default)]
pub struct Pet {
    /// The same pictures for all of them that are as large
    look: Option<Rc<Look>>,
    last: Option<Instant>,
    mood: Mood,
    /// Since when, as it gets into it with a little bounce
    since: Option<Instant>,
    /// What it does by itself, and for how much longer unless it walks
    own: Mood,
    rest: u32,
    glad: u32,
    tick: u32,
    left: bool,
    /// Which way it looks, from -1 to 1 while it turns
    facing: f32,
    /// Along the dock, 0 to 1
    place: f32,
    /// Where it was last drawn, in the window
    drawn: Option<[usize; 4]>,
}

/// Not the same each time, which is all it has to be
fn some(most: u32) -> u32 {
    let t = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.subsec_nanos());
    ((t / 100).wrapping_mul(2_654_435_761) >> 8) % most.max(1)
}

fn sheet(kind: &str, pixels: bool) -> &'static [u8] {
    macro_rules! one {
        ($name:literal) => {
            if pixels { include_bytes!(concat!("../../pets/", $name, "-pixels.png")) as &[u8] } else { include_bytes!(concat!("../../pets/", $name, ".png")) }
        };
    }
    match kind {
        "dog" => one!("dog"),
        "bunny" => one!("bunny"),
        "penguin" => one!("penguin"),
        "duck" => one!("duck"),
        "slime" => one!("slime"),
        _ => one!("cat"),
    }
}

fn cut(all: &Picture, pixels: bool, size: usize) -> Vec<Picture> {
    let n = all.w / ACROSS;
    if n == 0 || all.h < FRAMES.div_ceil(ACROSS) * n {
        return Vec::new();
    }
    (0..FRAMES)
        .map(|i| {
            let from = |x: usize, y: usize| all.px[(i / ACROSS * n + y) * all.w + i % ACROSS * n + x];
            let take = |size: usize| Picture { w: size, h: size, px: (0..size * size).map(|p| from((p % size * 2 + 1) * n / (size * 2), (p / size * 2 + 1) * n / (size * 2))).collect() };
            if pixels { take(size) } else { take(n).fitted(size) }
        })
        .collect()
}

impl Dock {
    fn pet_size(&self) -> usize {
        let size = self.icon() * 1.15;
        // Squares are only crisp at a whole number of pixels each
        if self.config.pet_pixels { ((size / 26.0).round() as usize).max(2) * 26 } else { size.round().max(16.0) as usize }
    }

    fn pet_span(&self, part: f32) -> f32 {
        (self.resting().w - 100.0 * part).max(1.0)
    }

    /// Where it is, as the dock is laid out
    fn pet_box(&self, pill: &Rect) -> Rect {
        let size = self.pet_size() as f32;
        let part = size / PARTS;
        let x = self.resting().x + self.pet.place * self.pet_span(part) - 18.0 * part;
        let high = if self.dance.amount > 0.0 { self.dance.at((x + size / 2.0 - pill.x) / pill.w.max(1.0)) * self.leap() * 0.85 } else { 0.0 };
        Rect::new(x, pill.y - size + 5.0 * part - high, size, size)
    }

    fn pet_pill(&self) -> Rect {
        self.pill_of(&self.geometry()).0
    }

    /// Milliseconds until its next step
    pub fn pet_wait(&self) -> u64 {
        if self.open { self.pet.wait(self.effects.light) } else { u64::MAX }
    }

    pub fn follow_pet(&mut self) -> Option<[usize; 4]> {
        if !self.config.pet {
            if self.pet.look.is_some() {
                self.pet = Pet::default();
                self.pet_look = None;
                self.dirty = true;
            }
            return None;
        }
        if !self.open || self.slide <= 0.0 {
            return None;
        }
        let size = self.pet_size();
        if self.pet.look.as_ref().is_none_or(|l| l.kind != self.config.pet_kind || l.pixels != self.config.pet_pixels || l.size != size) {
            let (kind, pixels) = (self.config.pet_kind.clone(), self.config.pet_pixels);
            if self.pet_look.as_ref().is_none_or(|l| l.kind != kind || l.pixels != pixels || l.size != size) {
                let frames = desktop::decode(sheet(&kind, pixels)).map_or(Vec::new(), |all| cut(&all, pixels, size));
                self.pet_look = Some(Rc::new(Look { kind, pixels, size, frames }));
            }
            self.pet.wake();
            self.pet.look = self.pet_look.clone();
            self.dirty = true;
        }
        // It holds still for whatever is over the dock or moves it
        if self.popup_open() || self.keys || self.drag.is_some() || self.resize.is_some() {
            return None;
        }
        let part = size as f32 / PARTS;
        let span = self.pet_span(part);
        let wanted = (self.laid(self.pointer).0 - self.resting().x - 50.0 * part).clamp(0.0, span);
        let away = wanted - self.pet.place * span;
        let playing = self.playing().is_some_and(|p| p.playing);
        let mood = if self.pet.glad > 0 {
            Mood::Glad
        } else if self.hovering {
            if away.abs() > 45.0 * part { Mood::Run } else { Mood::Sit }
        } else if playing {
            Mood::Dance
        } else {
            self.pet.own
        };
        let wait = self.pet_wait();
        let light = self.effects.light;
        let pet = &mut self.pet;
        if mood != pet.mood {
            (pet.mood, pet.since, pet.tick) = (mood, Some(Instant::now()), 0);
        } else if pet.last.is_some_and(|t| t.elapsed() < Duration::from_millis(wait.saturating_sub(4))) {
            return None;
        }
        // Sitting and napping keep their pace while it still turns or bounces
        let due = pet.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(mood.frames().2.min(110) - 4)) || wait >= mood.frames().2;
        pet.last = Some(Instant::now());
        pet.step(due, away, part, span, if light && mood != Mood::Nap { 2 } else { 1 }, self.hovering);
        // Where it was and where it is now, with what goes up from its head
        let at = self.pet_box(&self.pet_pill());
        let n = size as f32;
        let r = self.to_window(Rect::new(at.x - n * 0.4, at.y - n * 0.65, n * 1.8, n * 1.65 + 1.0));
        let now = [r.x.floor(), r.y.floor(), (r.x + r.w).ceil(), (r.y + r.h).ceil()].map(|v| v.max(0.0) as usize);
        let was = self.pet.drawn.replace(now).unwrap_or(now);
        if self.dance.amount > 0.0 {
            self.dirty = true;
        }
        Some(crate::canvas::both(was, now))
    }

    /// A click on it, which it likes
    pub fn click_pet(&mut self) -> bool {
        if self.pet.look.is_none() || !self.open {
            return false;
        }
        let pill = self.pet_pill();
        let (at, (x, y)) = (self.pet_box(&pill), self.laid(self.pointer));
        let part = at.w / PARTS;
        if y >= pill.y || !Rect::new(at.x + 18.0 * part, at.y + 30.0 * part, 100.0 * part, at.h).holds(x, y) {
            return false;
        }
        (self.pet.glad, self.pet.own, self.pet.rest) = (60, Mood::Sit, 48);
        true
    }

    pub fn draw_pet(&mut self, c: &mut Canvas, pill: &Rect) {
        let at = self.pet_box(pill);
        let pet = &self.pet;
        let Some(look) = pet.look.as_ref().filter(|l| self.config.pet && l.frames.len() == FRAMES) else { return };
        let n = look.size as f32;
        let (first, count, _) = pet.mood.frames();
        let t = pet.since.map_or(1.0, |t| t.elapsed().as_secs_f32());
        let squash = if t < 0.26 { 1.0 - 0.2 * (-12.0 * t).exp() * (18.0 * t).cos() } else { 1.0 };
        let turn = if pet.facing.abs() < 0.1 { 0.1 } else { pet.facing };
        let frame = &look.frames[(first + pet.tick % count) as usize];
        self.stamp(c, frame, &at, (n / 2.0, n), (turn * (2.0 - squash), squash), 1.0);
        // What it feels: a heart, a note or a z that goes up from its head and fades
        let (sign, long) = match pet.mood {
            Mood::Glad => (72, 30),
            Mood::Dance => (73, 30),
            Mood::Nap => (74, 8),
            _ => return,
        };
        let nap = pet.mood == Mood::Nap;
        let up = (pet.tick % long) as f32 / long as f32;
        let side = if !nap && pet.tick % 60 > 29 { -1.0 } else { 1.0 };
        let r = Rect::new(at.x + n * (0.3 + 0.08 * (up * 5.0).sin()) * side, at.y + n * ((if nap { -0.05 } else { -0.38 }) - up * 0.22), n, n);
        let scale = if look.pixels { 1.0 } else { 0.55 + up * 0.15 };
        self.stamp(c, &look.frames[sign], &r, (n / 2.0, n / 2.0), (scale, scale), 1.0 - up * up);
    }

    /// A frame at `r`, made wider and taller from a point of it. At the sides it climbs, as the dock is turned there.
    fn stamp(&self, c: &mut Canvas, p: &Picture, r: &Rect, from: (f32, f32), by: (f32, f32), shown: f32) {
        let n = p.w;
        let mut out = Picture::new(n, n);
        let left = self.config.position == "left";
        let pixels = self.config.pet_pixels;
        for y in 0..n {
            for x in 0..n {
                let (u, v) = if left { (y, n - 1 - x) } else if self.sideways() { (y, x) } else { (x, y) };
                let u = from.0 + (u as f32 + 0.5 - from.0) / by.0 - 0.5;
                let v = from.1 + (v as f32 + 0.5 - from.1) / by.1 - 0.5;
                let px = if pixels { p.at(u.round() as i32, v.round() as i32) } else { p.between(u, v) };
                out.px[y * n + x] = px.map(|k| (k * shown + 0.5) as u8);
            }
        }
        let w = self.to_window(*r);
        c.lay(&out, w.x.round() as i32, w.y.round() as i32);
    }
}

impl Pet {
    /// Somewhere on the dock, or the ones on two screens would do all the same at once
    fn wake(&mut self) {
        if self.facing == 0.0 {
            self.place = some(1000) as f32 / 1000.0;
            self.left = self.place > 0.5;
            self.facing = if self.left { -1.0 } else { 1.0 };
        }
    }

    pub fn is_there(&self) -> bool {
        self.look.is_some()
    }

    /// It is drawn in another window from now on
    pub fn moved_window(&mut self) {
        self.drawn = None;
    }

    /// Milliseconds from one step to the next
    pub fn wait(&self, light: bool) -> u64 {
        if self.look.is_none() {
            return u64::MAX;
        }
        let changing = self.since.is_some_and(|t| t.elapsed() < Duration::from_millis(260)) || self.facing.abs() < 1.0;
        let wait = if changing { 33 } else { self.mood.frames().2 };
        // Half as often on a weak computer, two frames on
        if light && self.mood != Mood::Nap { wait * 2 } else { wait }
    }

    pub fn is_due(&self, light: bool) -> bool {
        self.look.is_none() || self.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(self.wait(light).saturating_sub(4)))
    }

    fn step(&mut self, due: bool, away: f32, part: f32, span: f32, by: u32, hovered: bool) {
        let way = if self.left { -1.0 } else { 1.0 };
        self.facing += (way - self.facing).clamp(-0.5, 0.5);
        if !due {
            return;
        }
        self.tick = (self.tick + by) % 120;
        let mut go = |to: f32| {
            self.left = to < 0.0;
            self.place = (self.place + to * by as f32 * part / span).clamp(0.0, 1.0);
        };
        match self.mood {
            Mood::Glad => self.glad = self.glad.saturating_sub(by),
            Mood::Run => go(5.4 * away.signum()),
            _ if hovered => {
                if away.abs() > 12.0 * part {
                    self.left = away < 0.0;
                }
            }
            Mood::Dance => self.left ^= self.tick % 40 == 0,
            _ => {
                let mut next = Mood::Walk;
                if self.own == Mood::Walk {
                    go(1.8 * way);
                    let end = self.place == if self.left { 0.0 } else { 1.0 };
                    if !end && some(830) > 0 {
                        return;
                    }
                    next = if end && some(2) == 0 { Mood::Nap } else { Mood::Sit };
                    self.left ^= end;
                } else if self.rest > 1 {
                    self.rest -= 1;
                    return;
                }
                self.rest = if next == Mood::Sit { 40 + some(50) } else { 60 + some(60) };
                self.own = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_them_are_there() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        for (_, kind) in KINDS {
            for pixels in [false, true] {
                let all = cut(&desktop::decode(sheet(kind, pixels)).unwrap(), pixels, 52);
                assert_eq!(all.len(), FRAMES, "{kind}");
                assert!(all.iter().all(|f| f.w == 52 && f.px.iter().any(|p| p[3] > 200)), "{kind}");
            }
        }
        assert!((0..200).all(|_| some(12) < 12));
    }

    #[test]
    fn wakes_on_the_dock_and_stays_where_it_was() {
        let mut pet = Pet::default();
        pet.wake();
        assert!((0.0..=1.0).contains(&pet.place) && pet.facing.abs() == 1.0 && pet.left == (pet.facing < 0.0));
        let was = (pet.place, pet.facing);
        pet.wake();
        assert_eq!((pet.place, pet.facing), was);
    }

    #[test]
    fn walks_to_the_end_and_rests_there() {
        let mut pet = Pet { facing: 1.0, ..Default::default() };
        let mut rested = false;
        for _ in 0..4000 {
            pet.mood = pet.own;
            pet.step(true, 0.0, 0.4, 500.0, 1, false);
            rested |= pet.own != Mood::Walk;
            assert!((0.0..=1.0).contains(&pet.place) && pet.facing.abs() <= 1.0);
        }
        assert!(rested);
    }
}
