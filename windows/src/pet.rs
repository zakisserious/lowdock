//! A small pet on the dock's upper edge: it walks along it, naps, and hops while music plays. The six of them are
//! drawn in pets.json, which the Linux version uses too. It has no timer: the dock's own looks whether it is time for
//! a step, and only a step draws anything.

use super::*;
use crate::canvas::{Canvas, Colour, Picture};

pub const KINDS: [(&str, &str); 6] = [("Cat", "cat"), ("Dog", "dog"), ("Bunny", "bunny"), ("Penguin", "penguin"), ("Duck", "duck"), ("Slime", "slime")];

#[derive(serde::Deserialize)]
struct Look {
    colors: HashMap<char, String>,
    walk: [Vec<String>; 2],
    sleep: Vec<String>,
}

#[derive(Default)]
pub struct Pet {
    look: Option<(String, Look)>,
    /// As last drawn: which picture, the size of a square, and whether it goes left
    shown: Option<((usize, usize, bool), Picture)>,
    last: Option<Instant>,
    awake: bool,
    hopping: bool,
    /// Left until its nap
    steps: u32,
    foot: bool,
    left: bool,
    /// Along the dock, 0 to 1
    place: f32,
}

/// Not the same each time, which is all it has to be
fn some(most: u32) -> u32 {
    let t = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.subsec_nanos());
    ((t / 100).wrapping_mul(2_654_435_761) >> 8) % most.max(1)
}

fn look(kind: &str) -> Option<Look> {
    let mut all: HashMap<String, Look> = serde_json::from_str(include_str!("../../pets.json")).ok()?;
    all.remove(kind).or_else(|| all.remove("cat"))
}

/// One of its pictures with a dark line all round, so that it stands out on every wallpaper
fn picture(look: &Look, frame: usize, dot: usize, left: bool) -> Picture {
    let rows = if frame == 2 { &look.sleep } else { &look.walk[frame] };
    let mut p = Picture::new(18 * dot, 14 * dot);
    let mut fill = |x: usize, y: usize, c: [u8; 4]| {
        let x = if left { 17 - x } else { x };
        for j in y * dot..(y + 1) * dot {
            p.px[j * 18 * dot + x * dot..][..dot].fill(c);
        }
    };
    for edge in [true, false] {
        for (y, row) in rows.iter().enumerate().take(12) {
            for (x, key) in row.chars().enumerate().take(16).filter(|k| k.1 != '.') {
                if edge {
                    for (x, y) in [(x, y + 1), (x + 2, y + 1), (x + 1, y), (x + 1, y + 2)] {
                        fill(x, y, [28, 20, 20, 255]);
                    }
                } else {
                    let c = look.colors.get(&key).and_then(|c| Colour::parse(c)).unwrap_or(Colour(1.0, 1.0, 1.0, 1.0));
                    fill(x + 1, y + 1, [(c.2 * 255.0) as u8, (c.1 * 255.0) as u8, (c.0 * 255.0) as u8, 255]);
                }
            }
        }
    }
    p
}

impl Dock {
    fn pet_dot(&self) -> usize {
        ((self.icon() / 26.0).round() as usize).max(2)
    }

    pub fn follow_pet(&mut self) {
        if !self.config.pet {
            if self.pet.look.is_some() {
                self.pet = Pet::default();
                self.dirty = true;
            }
            return;
        }
        if !self.open || self.slide <= 0.0 {
            return;
        }
        if self.pet.look.as_ref().is_none_or(|l| l.0 != self.config.pet_kind) {
            self.pet.look = look(&self.config.pet_kind).map(|l| (self.config.pet_kind.clone(), l));
            self.pet.shown = None;
            self.dirty = true;
        }
        let hopping = self.playing().is_some_and(|p| p.playing);
        let (awake, light) = (self.pet.awake, self.effects.light);
        let wait = if hopping { 260 } else if awake { if light { 300 } else { 180 } } else { 25_000 };
        if self.pet.hopping == hopping && self.pet.last.is_some_and(|t| t.elapsed() < Duration::from_millis(wait)) {
            return;
        }
        let along = self.pet_dot() as f32 / self.pet_span().max(1.0);
        let pet = &mut self.pet;
        pet.last = Some(Instant::now());
        pet.hopping = hopping;
        pet.foot = !pet.foot;
        if hopping {
            pet.left ^= some(12) == 0;
        } else if !awake {
            (pet.awake, pet.steps, pet.left) = (true, 30 + some(50), pet.left ^ (some(2) == 0));
        } else {
            pet.place += if pet.left { -along } else { along };
            if !(0.0..=1.0).contains(&pet.place) {
                pet.place = pet.place.clamp(0.0, 1.0);
                pet.left = !pet.left;
            }
            pet.steps = pet.steps.saturating_sub(1);
            pet.awake = pet.steps > 0;
        }
        self.dirty = true;
    }

    fn pet_span(&self) -> f32 {
        self.resting().w - 16.0 * self.scale - 18.0 * self.pet_dot() as f32
    }

    pub fn draw_pet(&mut self, c: &mut Canvas, pill: &Rect) {
        let dot = self.pet_dot();
        let (w, h) = (18.0 * dot as f32, 14.0 * dot as f32);
        let x = self.resting().x + 8.0 * self.scale + self.pet.place * self.pet_span().max(0.0) + w / 2.0;
        let high = if self.dance.amount > 0.0 { self.dance.at((x - pill.x) / pill.w.max(1.0)) * self.leap() * 0.85 } else { 0.0 };
        let pet = &self.pet;
        let up = pet.awake || pet.hopping;
        let hop = if pet.hopping && pet.foot { 2.0 * dot as f32 } else { 0.0 };
        let y = pill.y - h / 2.0 + 2.0 * dot as f32 - hop - high;
        let at = self.to_window(Rect::new(x, y, 0.0, 0.0)); // it stays upright at the sides
        let pet = &mut self.pet;
        let Some((_, look)) = &pet.look else { return };
        let key = (if up { pet.foot as usize } else { 2 }, dot, pet.left);
        if pet.shown.as_ref().is_none_or(|s| s.0 != key) {
            pet.shown = Some((key, picture(look, key.0, dot, key.2)));
        }
        if let Some((_, p)) = &pet.shown {
            c.lay(p, (at.x - w / 2.0).round() as i32, (at.y - h / 2.0).round() as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_are_drawn() {
        for (_, kind) in KINDS {
            let l = look(kind).unwrap();
            for rows in [&l.walk[0], &l.walk[1], &l.sleep] {
                assert!(rows.len() == 12 && rows.iter().all(|r| r.len() == 16), "{kind}");
                assert!(rows.iter().flat_map(|r| r.chars()).all(|c| c == '.' || l.colors.contains_key(&c)), "{kind}");
            }
            let (a, b) = (picture(&l, 0, 2, false), picture(&l, 0, 2, true));
            assert!((0..a.w).all(|x| a.px[10 * a.w + x] == b.px[10 * a.w + a.w - 1 - x]));
        }
        assert!((0..200).all(|_| some(12) < 12));
    }
}
