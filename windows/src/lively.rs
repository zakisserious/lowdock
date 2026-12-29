//! The small movements: popups that grow out of the dock and slide from app to app, the Start button that turns
//! with a spring, a pop where an icon was taken away, and the player that shrinks over the dock. The same as on
//! Linux. Nothing here runs once it has settled, or when effects is light.

use std::time::Instant;

use crate::canvas::{Canvas, Picture, both};

/// A popup that is coming up
#[derive(Default)]
pub struct Rising {
    /// What is open, and since when
    what: String,
    since: Option<Instant>,
    /// Where it was along the dock, and is
    from: f32,
    to: f32,
    start: bool,
}

fn out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn out_quint(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(5)
}

impl Rising {
    /// What is open now: its kind, empty for nothing, and where along the dock. `slides` when it is one that goes
    /// over from app to app.
    pub fn set(&mut self, what: &str, along: f32, slides: bool, now: Instant) {
        if self.what == what && (self.to - along).abs() < 0.5 {
            return;
        }
        let was = self.along(now);
        let same = self.what == what;
        if !same || !slides {
            self.from = along;
        } else {
            self.from = was;
        }
        self.start = what == "start";
        self.to = along;
        self.what = what.into();
        self.since = (!what.is_empty() && (!same || slides)).then_some(now);
    }

    fn part(&self, now: Instant, long: f32) -> f32 {
        self.since.map_or(1.0, |s| (now.duration_since(s).as_secs_f32() / long).min(1.0))
    }

    pub fn along(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * out_cubic(self.part(now, 0.17))
    }

    /// How much of it is there, and how far it still is from its place, at 100%
    pub fn shown(&self, now: Instant) -> (f32, f32) {
        let k = if self.start { out_quint(self.part(now, 0.26)) } else { out_cubic(self.part(now, 0.15)) };
        (k, (1.0 - k) * if self.start { 44.0 } else { 12.0 })
    }

    /// Whether it still moves. Says so once more when it has just arrived, to draw it in its place.
    pub fn moving(&mut self, now: Instant) -> bool {
        let on = self.since.is_some();
        self.since.take_if(|s| now.duration_since(*s).as_secs_f32() > 0.28);
        on
    }
}

/// What was drawn since `before` is only `k` there, and moved by `by`
pub fn come(c: &mut Canvas, before: &Picture, k: f32, by: (f32, f32)) {
    if k >= 1.0 || before.w != c.w || before.h != c.h {
        return;
    }
    let (w, h) = (c.w, c.h);
    let (_, _, after) = c.copy(&crate::canvas::Rect::new(0.0, 0.0, w as f32, h as f32));
    let (dx, dy) = (by.0.round() as i32, by.1.round() as i32);
    let [x0, y0, x1, y1] = c.clip;
    let k = (k.clamp(0.0, 1.0) * 256.0) as u32;
    let mut used = [w, h, 0, 0];
    for y in y0..y1.min(h) {
        for x in x0..x1.min(w) {
            let i = y * w + x;
            let under = before.px[i];
            let (sx, sy) = (x as i32 - dx, y as i32 - dy);
            let mut to = under;
            if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                let j = sy as usize * w + sx as usize;
                let over = after.px[j];
                if over != before.px[j] {
                    to = std::array::from_fn(|n| ((under[n] as u32 * (256 - k) + over[n] as u32 * k) >> 8) as u8);
                    used = [used[0].min(x), used[1].min(y), used[2].max(x + 1), used[3].max(y + 1)];
                }
            }
            c.px[i] = to;
        }
    }
    if used[0] < used[2] {
        c.used = both(c.used, used);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_popup_comes_up_and_the_next_app_s_slides_over() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut r = Rising::default();
        r.set("preview", 100.0, true, t);
        assert_eq!(r.along(t), 100.0);
        assert!(r.shown(t).0 < 0.01 && r.shown(at(200)).0 == 1.0);
        assert!(r.moving(at(300)) && !r.moving(at(301)));
        r.set("preview", 200.0, true, at(1000));
        assert_eq!(r.along(at(1000)), 100.0);
        assert!(r.along(at(1050)) > 100.0 && r.along(at(1050)) < 200.0);
        assert_eq!(r.along(at(1200)), 200.0);
        r.set("", 0.0, false, at(2000));
        assert!(!r.moving(at(2000)));
    }

    #[test]
    fn half_there_it_is_mixed_with_what_is_under_it() {
        let mut px = vec![[100, 100, 100, 255]; 16];
        let mut before = Picture::new(4, 4);
        before.px.copy_from_slice(&px);
        px[5] = [200, 200, 200, 255];
        let mut c = Canvas::new(4, 4, &mut px, crate::canvas::UNUSED);
        come(&mut c, &before, 0.5, (0.0, 1.0));
        assert_eq!(c.px[5], [100, 100, 100, 255]);
        assert_eq!(c.px[9], [150, 150, 150, 255]);
    }
}
