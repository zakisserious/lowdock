//! The small movements: popups that grow out of the dock and slide from app to app, the Start button that turns
//! with a spring, a pop where an icon was taken away, and the player that shrinks over the dock. The same as on
//! Linux. Nothing here runs once it has settled, or when effects is light.

use std::time::Instant;

use crate::canvas::{Canvas, Picture, Rect, both};

/// A popup that is coming up
#[derive(Default)]
pub struct Rising {
    /// What is open, and since when
    what: String,
    since: Option<Instant>,
    /// Since when it is there at all, also when it went over to another app meanwhile
    came: Option<Instant>,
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
        if !same {
            self.came = self.since;
        }
    }

    fn part(since: Option<Instant>, now: Instant, long: f32) -> f32 {
        since.map_or(1.0, |s| (now.duration_since(s).as_secs_f32() / long).min(1.0))
    }

    pub fn along(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * out_quint(Self::part(self.since, now, 0.24))
    }

    /// How much of it is seen, and how much it still has to grow
    pub fn shown(&self, now: Instant) -> (f32, f32) {
        let part = Self::part(self.came, now, if self.start { 0.26 } else { 0.18 });
        // It is seen before it is all there, so it grows and doesn't only appear
        (out_cubic(part * 1.5), 1.0 - out_quint(part))
    }

    /// Whether it still moves. Says so once more when it has just arrived, to draw it in its place.
    pub fn moving(&mut self, now: Instant) -> bool {
        let on = self.since.is_some();
        self.since.take_if(|s| now.duration_since(*s).as_secs_f32() > 0.28);
        self.came.take_if(|s| now.duration_since(*s).as_secs_f32() > 0.28);
        on
    }
}

/// What was drawn since `before` inside `area` is only `k` there, moved by `by` and `large` as large, from `from`
pub fn come(c: &mut Canvas, before: &Picture, area: &Rect, k: f32, by: (f32, f32), large: f32, from: (f32, f32)) {
    if k >= 1.0 && large >= 1.0 && by == (0.0, 0.0) || before.w != c.w || before.h != c.h {
        return;
    }
    let (w, h) = (c.w, c.h);
    // Only what is near it is looked at, as the window is much larger
    let (ax, ay, after) = c.copy(area);
    let [x0, y0, x1, y1] = [c.clip[0].max(ax), c.clip[1].max(ay), c.clip[2].min(ax + after.w), c.clip[3].min(ay + after.h)];
    let k = k.clamp(0.0, 1.0);
    let mut used = [w, h, 0, 0];
    for y in y0..y1.min(h) {
        let sy = (y as f32 - by.1 - from.1) / large + from.1 - ay as f32;
        let (iy, ty) = (sy.floor(), sy - sy.floor());
        for x in x0..x1.min(w) {
            let i = y * w + x;
            let under = before.px[i];
            let sx = (x as f32 - by.0 - from.0) / large + from.0 - ax as f32;
            let (ix, tx) = (sx.floor(), sx - sx.floor());
            let (mut there, mut sum) = (0.0, [0.0f32; 4]);
            for (qx, qy, part) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
                let (px, py) = (ix as i32 + qx, iy as i32 + qy);
                if part < 0.004 || px < 0 || py < 0 || px as usize >= after.w || py as usize >= after.h {
                    continue;
                }
                let over = after.px[py as usize * after.w + px as usize];
                if over != before.px[(py as usize + ay) * w + px as usize + ax] {
                    there += part;
                    (0..4).for_each(|n| sum[n] += over[n] as f32 * part);
                }
            }
            c.px[i] = if there > 0.0 {
                used = [used[0].min(x), used[1].min(y), used[2].max(x + 1), used[3].max(y + 1)];
                std::array::from_fn(|n| (under[n] as f32 * (1.0 - k * there) + sum[n] * k + 0.5) as u8)
            } else {
                under
            };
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
        assert_eq!(r.along(at(1250)), 200.0);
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
        come(&mut c, &before, &Rect::new(0.0, 0.0, 4.0, 4.0), 0.5, (0.0, 1.0), 1.0, (0.0, 0.0));
        assert_eq!(c.px[5], [100, 100, 100, 255]);
        assert_eq!(c.px[9], [150, 150, 150, 255]);
    }
}
