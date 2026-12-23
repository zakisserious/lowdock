//! Rain, snow or sunlight on the dock's glass, from the weather that was already fetched for the weather tool.
//! Nothing runs or is made without weather to show, while the dock is hidden, or when effects is light.

use crate::{
    canvas::{covered, Canvas, Colour, Rect},
    config::Theme,
};
use std::time::{Duration, Instant};

/// At most ten frames a second
const EVERY: Duration = Duration::from_millis(100);
const MOST: usize = 64;

struct Drop {
    x: f32,
    y: f32,
    speed: f32,
    length: f32,
    alpha: f32,
    size: f32,
    sway: f32,
    phase: f32,
}

/// A small random for where each drop starts, as they all look alike otherwise
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 40) as f32 / 16_777_216.0
    }
}

pub enum Moved {
    None,
    /// The whole dock has to be drawn again
    Whole,
    /// Only this part of the window changed: left, top, right, bottom
    Part([usize; 4]),
}

#[derive(Default)]
pub struct Sky {
    /// Weather to show instead of what Open-Meteo said, for pretend
    pub pretend: Option<&'static str>,
    kind: &'static str,
    drops: Vec<Drop>,
    /// Last time the drops moved, and the shape they were made for
    last: Option<Instant>,
    size: (f32, f32, f32),
    rng: Rng,
}

impl Default for Rng {
    fn default() -> Self {
        Self(0x9e37_79b9_7f4a_7c15)
    }
}

impl Sky {
    pub fn kind(&self) -> &'static str {
        self.kind
    }

    /// Nothing to show any more: let go of the drops
    pub fn stop(&mut self) {
        self.kind = "";
        self.drops.clear();
        self.last = None;
        self.size = (0.0, 0.0, 0.0);
    }

    fn reset(&mut self, lw: f32, lh: f32) {
        self.drops.clear();
        let long = lw.max(lh);
        if self.kind == "rain" {
            let n = ((long / 24.0).floor() as usize).clamp(16, 42).min(MOST);
            for _ in 0..n {
                let (x, y) = (self.rng.next() * (lw + 30.0), self.rng.next() * lh);
                let speed = 70.0 + self.rng.next() * 90.0;
                let length = 7.0 + self.rng.next() * 10.0;
                let alpha = 0.18 + self.rng.next() * 0.28;
                self.drops.push(Drop { x, y, speed, length, alpha, size: 0.0, sway: 0.0, phase: 0.0 });
            }
        } else if self.kind == "snow" {
            let n = ((long / 30.0).floor() as usize).clamp(12, 34).min(MOST);
            for _ in 0..n {
                let x = self.rng.next() * lw;
                let y = self.rng.next() * lh;
                let speed = 14.0 + self.rng.next() * 24.0;
                let size = 1.1 + self.rng.next() * 2.1;
                let sway = 8.0 + self.rng.next() * 16.0;
                let phase = self.rng.next() * std::f32::consts::TAU;
                let alpha = 0.35 + self.rng.next() * 0.4;
                self.drops.push(Drop { x, y, speed, length: 0.0, alpha, size, sway, phase });
            }
        }
    }

    /// How far the drops reach, in the dock's own pixels
    fn bounds(&self, thick: f32) -> Option<(f32, f32, f32, f32)> {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        let rain_pad = (1.0f32).max(thick * 0.018) * 0.5 + 1.0;
        for d in &self.drops {
            let (a, b, c, e) = if self.kind == "rain" {
                let (dx, dy) = (d.length * 0.24, d.length);
                (d.x - dx - rain_pad, d.y - rain_pad, d.x + rain_pad, d.y + dy + rain_pad)
            } else {
                let pad = d.size + 1.0;
                (d.x - pad, d.y - pad, d.x + pad, d.y + pad)
            };
            (x0, y0, x1, y1) = (x0.min(a), y0.min(b), x1.max(c), y1.max(e));
        }
        (x0 <= x1).then_some((x0, y0, x1, y1))
    }

    /// The part of the window the drops changed, clipped to the dock
    fn dirty(&self, old: (f32, f32, f32, f32), thick: f32, r: Rect, s: f32) -> Option<[usize; 4]> {
        let new = self.bounds(thick)?;
        let (x0, y0, x1, y1) = (old.0.min(new.0), old.1.min(new.1), old.2.max(new.2), old.3.max(new.3));
        let left = (r.x + x0 * s - 1.0).floor().max(r.x.floor()).max(0.0) as usize;
        let top = (r.y + y0 * s - 1.0).floor().max(r.y.floor()).max(0.0) as usize;
        let right = (r.x + x1 * s + 1.0).ceil().min(r.x + r.w).max(0.0) as usize;
        let bottom = (r.y + y1 * s + 1.0).ceil().min(r.y + r.h).max(0.0) as usize;
        (left < right && top < bottom).then_some([left, top, right, bottom])
    }

    fn step(&mut self, lw: f32, lh: f32, dt: f32) {
        let (kind, rng) = (self.kind, &mut self.rng);
        for d in &mut self.drops {
            if kind == "rain" {
                d.y += d.speed * dt;
                d.x -= d.speed * 0.22 * dt;
                if d.y > lh + 8.0 {
                    d.y = -d.length;
                    d.x = rng.next() * (lw + 30.0);
                }
                if d.x < -10.0 {
                    d.x = lw + 10.0;
                }
            } else {
                d.phase += dt * 1.6;
                d.y += d.speed * dt;
                d.x += d.phase.sin() * d.sway * dt;
                if d.y > lh + 4.0 {
                    d.y = -4.0;
                    d.x = rng.next() * lw;
                }
                if d.x < 2.0 {
                    d.x = 2.0;
                } else if d.x > lw - 2.0 {
                    d.x = lw - 2.0;
                }
            }
        }
    }

    /// Each step. `kind` is what to draw; empty stops it, and `sun` only draws once.
    pub fn follow(&mut self, kind: &'static str, r: Rect, scale: f32, now: Instant, animate: bool) -> Moved {
        let s = scale.max(0.01);
        let dims = ((r.w / s).max(1.0), (r.h / s).max(1.0), s);
        if kind != self.kind || dims != self.size {
            let was = !self.kind.is_empty();
            self.kind = kind;
            self.size = dims;
            self.drops.clear();
            self.last = None;
            if !kind.is_empty() && kind != "sun" {
                self.reset(dims.0, dims.1);
            }
            if kind.is_empty() {
                return if was { Moved::Whole } else { Moved::None };
            }
            if kind == "sun" {
                return Moved::Whole;
            }
            self.last = Some(now);
            return Moved::Whole;
        }
        if kind.is_empty() || kind == "sun" {
            return Moved::None;
        }
        if !animate {
            self.last = Some(now);
            return Moved::None;
        }
        let Some(last) = self.last else {
            self.last = Some(now);
            return Moved::None;
        };
        let elapsed = now.duration_since(last);
        if elapsed < EVERY {
            return Moved::None;
        }
        self.last = Some(now);
        let dt = elapsed.as_secs_f32().clamp(0.016, 0.1);
        let (lw, lh) = (dims.0, dims.1);
        let thick = lw.min(lh);
        let Some(old) = self.bounds(thick) else { return Moved::None };
        self.step(lw, lh, dt);
        match self.dirty(old, thick, r, s) {
            Some(part) => Moved::Part(part),
            None => Moved::None,
        }
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect, radius: f32, t: &Theme, scale: f32) {
        let s = scale.max(0.01);
        let (lw, lh) = (r.w / s, r.h / s);
        let clip = c.clip;
        let (cx0, cy0, cx1, cy1) = (clip[0], clip[1], clip[2], clip[3]);
        match self.kind {
            "rain" => {
                let half = (r.w.min(r.h) * 0.018).max(s) * 0.5;
                for d in &self.drops {
                    let x = r.x + d.x * s;
                    let y = r.y + d.y * s;
                    let (x2, y2) = (r.x + (d.x - d.length * 0.24) * s, r.y + (d.y + d.length) * s);
                    let (dx, dy) = (x2 - x, y2 - y);
                    let long = (dx * dx + dy * dy).max(0.0001);
                    let x0 = ((x.min(x2) - half - 1.0).floor().max(cx0 as f32)) as usize;
                    let y0 = ((y.min(y2) - half - 1.0).floor().max(cy0 as f32)) as usize;
                    let x1 = ((x.max(x2) + half + 1.0).ceil().min(cx1 as f32)) as usize;
                    let y1 = ((y.max(y2) + half + 1.0).ceil().min(cy1 as f32)) as usize;
                    for py in y0..y1 {
                        let fy = py as f32 + 0.5;
                        for px in x0..x1 {
                            let fx = px as f32 + 0.5;
                            let inside = covered(&r, radius, fx, fy);
                            if inside <= 0.0 {
                                continue;
                            }
                            let k = (((fx - x) * dx + (fy - y) * dy) / long).clamp(0.0, 1.0);
                            let dist = (fx - x - dx * k).hypot(fy - y - dy * k);
                            let cov = (half + 0.5 - dist).clamp(0.0, 1.0);
                            if cov > 0.0 {
                                c.tint(px, py, t.text, d.alpha * cov * inside);
                            }
                        }
                    }
                }
            }
            "snow" => {
                for d in &self.drops {
                    let x = r.x + d.x * s;
                    let y = r.y + d.y * s;
                    let rad = d.size * s;
                    let x0 = ((x - rad - 1.0).floor().max(cx0 as f32)) as usize;
                    let y0 = ((y - rad - 1.0).floor().max(cy0 as f32)) as usize;
                    let x1 = ((x + rad + 1.0).ceil().min(cx1 as f32)) as usize;
                    let y1 = ((y + rad + 1.0).ceil().min(cy1 as f32)) as usize;
                    for py in y0..y1 {
                        let fy = py as f32 + 0.5;
                        for px in x0..x1 {
                            let fx = px as f32 + 0.5;
                            let inside = covered(&r, radius, fx, fy);
                            if inside <= 0.0 {
                                continue;
                            }
                            let dist = (fx - x).hypot(fy - y);
                            let cov = (rad + 0.5 - dist).clamp(0.0, 1.0);
                            if cov > 0.0 {
                                c.tint(px, py, t.text, d.alpha * cov * inside);
                            }
                        }
                    }
                }
            }
            "sun" => {
                const WARM: Colour = Colour(1.0, 225.0 / 255.0, 155.0 / 255.0, 1.0);
                const GLOW: Colour = Colour(1.0, 232.0 / 255.0, 170.0 / 255.0, 1.0);
                let span = lw + lh;
                let shift = span * 0.3;
                let (theta_s, theta_c) = (-0.5f32).sin_cos();
                let x0 = (r.x.floor().max(cx0 as f32)) as usize;
                let y0 = (r.y.floor().max(cy0 as f32)) as usize;
                let x1 = ((r.x + r.w).ceil().min(cx1 as f32)) as usize;
                let y1 = ((r.y + r.h).ceil().min(cy1 as f32)) as usize;
                let glow_r = (lw * 0.55).max(80.0);
                for py in y0..y1 {
                    let fy = py as f32 + 0.5;
                    let ly = (fy - r.y) / s;
                    for px in x0..x1 {
                        let fx = px as f32 + 0.5;
                        let inside = covered(&r, radius, fx, fy);
                        if inside <= 0.0 {
                            continue;
                        }
                        let lx = (fx - r.x) / s;
                        // Where this is before the beams are turned by -0.5
                        let (dx, dy) = (lx - lw / 2.0, ly - lh / 2.0);
                        let (bx, by) = (dx * theta_c + dy * theta_s, -dx * theta_s + dy * theta_c);
                        for i in 0..3 {
                            let at = (i as f32 * span * 0.6 + shift) % (span * 1.8) - span * 0.9;
                            if (at - 34.0..=at + 34.0).contains(&bx) && (-span..=span).contains(&by) {
                                let u = ((bx - (at - 34.0)) / 68.0).clamp(0.0, 1.0);
                                let k = if u <= 0.5 { u * 2.0 } else { (1.0 - u) * 2.0 };
                                c.tint(px, py, WARM, 0.16 * k * inside);
                            }
                        }
                        let d = (lx - lw * 0.16).hypot(ly);
                        let g = (1.0 - d / glow_r).max(0.0);
                        if g > 0.0 {
                            c.tint(px, py, GLOW, 0.18 * g * inside);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Instant {
        Instant::now()
    }

    #[test]
    fn only_moves_when_there_is_weather_and_ten_times_a_second_at_most() {
        let (mut sky, r) = (Sky::default(), Rect::new(10.0, 20.0, 400.0, 60.0));
        let t = now();
        assert!(matches!(sky.follow("", r, 1.0, t, true), Moved::None));
        assert!(matches!(sky.follow("rain", r, 1.0, t, true), Moved::Whole));
        assert!((16..=42).contains(&sky.drops.len()));
        let y = sky.drops[0].y;
        assert!(matches!(sky.follow("rain", r, 1.0, t + Duration::from_millis(50), true), Moved::None));
        assert_eq!(sky.drops[0].y, y);
        match sky.follow("rain", r, 1.0, t + Duration::from_millis(101), true) {
            Moved::Part(p) => {
                assert!(p[0] >= 10 && p[1] >= 20 && p[2] <= 410 && p[3] <= 80, "{p:?}");
            }
            _ => panic!("did not move"),
        }
        assert_ne!(sky.drops[0].y, y);
        assert!(matches!(sky.follow("sun", r, 1.0, t, true), Moved::Whole));
        assert!(sky.drops.is_empty());
        assert!(matches!(sky.follow("sun", r, 1.0, t + Duration::from_secs(2), true), Moved::None));
        assert!(matches!(sky.follow("", r, 1.0, t, true), Moved::Whole));
    }

    #[test]
    fn nothing_moves_while_paused_or_stopped() {
        let (mut sky, r, t) = (Sky::default(), Rect::new(0.0, 0.0, 300.0, 50.0), now());
        assert!(matches!(sky.follow("snow", r, 1.0, t, true), Moved::Whole));
        let y = sky.drops[0].y;
        assert!(matches!(sky.follow("snow", r, 1.0, t + Duration::from_millis(200), false), Moved::None));
        assert_eq!(sky.drops[0].y, y);
        sky.stop();
        assert!(sky.kind().is_empty() && sky.drops.is_empty());
    }
}
