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
    /// The icon that what is open belongs to, in the window
    pub icon: (f32, f32),
    /// How large the pictures in the previews are by now, seen from that icon
    pub large: Option<f32>,
    /// What the Start menu looks like, drawn once and only moved while it comes up
    pub look: Option<Look>,
}

pub struct Look {
    pub at: (f32, f32),
    pub look: Picture,
    pub hits: crate::view::Hits,
    /// The glass in it, which is needed again once it is there
    pub slabs: Vec<[f32; 22]>,
    /// Not all of it was there yet
    pub again: bool,
}

/// How long a popup takes to come up
const POURS: f32 = 0.36;

/// A popup that pours out of its icon, or back into it: narrow where it leaves the icon, and wide first at its far end
#[derive(Clone, Copy)]
pub struct Pour {
    /// The popup once it is there
    pub r: Rect,
    pub icon: (f32, f32),
    /// Where the edge of the screen is
    pub down: (f32, f32),
}

impl Pour {
    /// What is seen at a place, when `wide` of its width is there, from 0 to 1, and `tall` of its height
    pub fn source(&self, wide: f32, tall: f32) -> impl Fn(f32, f32) -> (f32, f32) + use<> {
        let Pour { r, icon, down } = *self;
        let side = down.0 != 0.0;
        let (at, mid) = if side { (icon.1, r.y + r.h / 2.0) } else { (icon.0, r.x + r.w / 2.0) };
        let all = if side { if down.0 < 0.0 { r.x + r.w - icon.0 } else { icon.0 - r.x } } else { icon.1 - r.y }.max(1.0);
        // Its shadow falls on the icons, which don't come along
        let foot = if side { if down.0 < 0.0 { r.x - icon.0 } else { icon.0 - r.x - r.w } } else { icon.1 - r.y - r.h } - 1.5;
        let arrived = wide >= 1.0 && tall == 1.0;
        let tall = tall.max(0.02);
        move |x, y| {
            let far = ((icon.0 - x) * down.0 + (icon.1 - y) * down.1) / tall;
            if far < foot && !arrived {
                return (-1e6, -1e6);
            }
            let high = (far / all).clamp(0.0, 1.0);
            let e = (wide * 1.6 - (1.0 - high) * 0.6).clamp(0.0, 1.0);
            let e = e * e * (3.0 - 2.0 * e);
            let along = mid + (if side { y } else { x } - (at + (mid - at) * e)) / (0.14 + 0.86 * e);
            if side { (icon.0 - far * down.0, along) } else { (along, icon.1 - far * down.1) }
        }
    }

    /// Shows a picture of it, whose corner is at `at`, when `part` of its way back is done
    pub fn back(&self, c: &mut Canvas, look: &Picture, at: &Rect, part: f32, k: f32) {
        self.lay(c, look, at, (1.0 - part, 1.0 - 0.9 * part * part), k);
    }

    /// Shows a picture of it, whose corner is at `at`, with that much of its width and height there
    pub fn lay(&self, c: &mut Canvas, look: &Picture, at: &Rect, (wide, tall): (f32, f32), k: f32) {
        let from = self.source(wide, tall);
        // Down to the icon, which it wasn't at while it was open
        let (x0, y0) = (at.x.min(self.icon.0), at.y.min(self.icon.1));
        let (x1, y1) = ((at.x + at.w).max(self.icon.0), (at.y + at.h).max(self.icon.1));
        let [x0, y0, x1, y1] = [c.clip[0].max(x0.max(0.0) as usize), c.clip[1].max(y0.max(0.0) as usize), c.clip[2].min(x1.max(0.0) as usize), c.clip[3].min(y1.max(0.0) as usize)];
        let mut used = [c.w, c.h, 0, 0];
        for y in y0..y1 {
            // All along a row it is only narrower, unless the dock is at a side
            if self.down.0 == 0.0 {
                let (a, b) = (from(0.0, y as f32), from(1024.0, y as f32));
                let (start, step, sy) = (a.0 - at.x, (b.0 - a.0) / 1024.0, a.1 - at.y);
                if a.0 < -1e5 || sy <= -1.0 || sy >= at.h || step <= 0.0 {
                    continue;
                }
                let first = ((-1.0 - start) / step).ceil().max(x0 as f32) as usize;
                let last = (((look.w as f32 - start) / step).ceil().max(0.0) as usize).min(x1);
                let (iy, ty) = (sy.floor(), sy - sy.floor());
                let rows = (iy >= 0.0 && iy as usize + 1 < look.h).then(|| (&look.px[iy as usize * look.w..][..look.w], &look.px[(iy as usize + 1) * look.w..][..look.w]));
                for x in first..last {
                    let sx = start + step * x as f32;
                    let p = match rows {
                        Some((up, low)) if sx >= 0.0 && sx as usize + 1 < look.w => {
                            let (i, tx) = (sx as usize, sx.fract());
                            let (p, q, r, s) = (up[i], up[i + 1], low[i], low[i + 1]);
                            if p[3] | q[3] | r[3] | s[3] == 0 {
                                continue;
                            }
                            std::array::from_fn(|n| {
                                let (a, b) = (p[n] as f32 + (q[n] as f32 - p[n] as f32) * tx, r[n] as f32 + (s[n] as f32 - r[n] as f32) * tx);
                                (a + (b - a) * ty) * k
                            })
                        }
                        _ => look.between(sx, sy).map(|v| v * k),
                    };
                    if p[3] > 0.0 {
                        c.over(x, y, p);
                        used = [used[0].min(x), used[1].min(y), used[2].max(x + 1), used[3].max(y + 1)];
                    }
                }
                continue;
            }
            for x in x0..x1 {
                let (sx, sy) = from(x as f32, y as f32);
                let (sx, sy) = (sx - at.x, sy - at.y);
                if sx > -1.0 && sy > -1.0 && sx < at.w && sy < at.h {
                    let p = look.between(sx, sy);
                    if p[3] > 0.0 {
                        c.over(x, y, p.map(|v| v * k));
                        used = [used[0].min(x), used[1].min(y), used[2].max(x + 1), used[3].max(y + 1)];
                    }
                }
            }
        }
        // Or it stays where it was last seen
        if used[0] < used[2] {
            c.used = both(c.used, used);
        }
    }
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

    /// How much of it is seen: soon all, so that it is seen to grow
    pub fn shown(&self, now: Instant) -> f32 {
        out_cubic(Self::part(self.came, now, 0.11))
    }

    /// For how long it has been coming up, while it does
    pub fn time(&self, now: Instant) -> Option<f32> {
        self.came.map(|s| now.duration_since(s).as_secs_f32()).filter(|t| *t < POURS)
    }

    /// Whether it still moves. Says so once more when it has just arrived, to draw it in its place.
    pub fn moving(&mut self, now: Instant) -> bool {
        let on = self.since.is_some();
        self.since.take_if(|s| now.duration_since(*s).as_secs_f32() > POURS);
        self.came.take_if(|s| now.duration_since(*s).as_secs_f32() > POURS);
        on
    }
}

/// What was drawn since `before` inside `area` is only `k` there, moved by `by` and `large` as large, from `from`
pub fn come(c: &mut Canvas, before: &Picture, area: &Rect, k: f32, by: (f32, f32), large: f32, from: (f32, f32)) {
    if k >= 1.0 && large == 1.0 && by == (0.0, 0.0) || before.w != c.w || before.h != c.h {
        return;
    }
    through(c, before, area, k, |x, y| ((x - by.0 - from.0) / large + from.0, (y - by.1 - from.1) / large + from.1));
}

/// As `come`, with `source` saying what is seen at each place
pub fn through(c: &mut Canvas, before: &Picture, area: &Rect, k: f32, source: impl Fn(f32, f32) -> (f32, f32)) {
    if before.w != c.w || before.h != c.h {
        return;
    }
    let (w, h) = (c.w, c.h);
    // Only what is near it is looked at, as the window is much larger
    let (ax, ay, after) = c.copy(area);
    let [x0, y0, x1, y1] = [c.clip[0].max(ax), c.clip[1].max(ay), c.clip[2].min(ax + after.w), c.clip[3].min(ay + after.h)];
    let k = k.clamp(0.0, 1.0);
    let mut used = [w, h, 0, 0];
    for y in y0..y1.min(h) {
        for x in x0..x1.min(w) {
            let i = y * w + x;
            let under = before.px[i];
            let (sx, sy) = source(x as f32, y as f32);
            let (sx, sy) = (sx - ax as f32, sy - ay as f32);
            if sx <= -1.0 || sy <= -1.0 || sx >= after.w as f32 || sy >= after.h as f32 {
                c.px[i] = under;
                continue;
            }
            let (ix, tx) = (sx.floor(), sx - sx.floor());
            let (iy, ty) = (sy.floor(), sy - sy.floor());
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
        assert!(r.shown(t) < 0.01 && r.shown(at(200)) == 1.0 && r.time(at(100)).is_some() && r.time(at(370)).is_none());
        assert!(r.moving(at(370)) && !r.moving(at(371)));
        r.set("preview", 200.0, true, at(1000));
        assert_eq!(r.along(at(1000)), 100.0);
        assert!(r.along(at(1050)) > 100.0 && r.along(at(1050)) < 200.0);
        assert_eq!(r.along(at(1250)), 200.0);
        r.set("", 0.0, false, at(2000));
        assert!(!r.moving(at(2000)));
    }

    #[test]
    fn it_pours_out_of_its_icon_and_ends_in_its_place() {
        for (down, icon) in [((0.0, 1.0), (120.0, 320.0)), ((-1.0, 0.0), (80.0, 150.0)), ((1.0, 0.0), (320.0, 150.0))] {
            let p = Pour { r: Rect::new(100.0, 100.0, 200.0, 200.0), icon, down };
            let there = p.source(1.0, 1.0);
            for (x, y) in [(100.0, 100.0), (250.0, 180.0), (300.0, 300.0)] {
                let (sx, sy) = there(x, y);
                assert!((sx - x).abs() < 0.01 && (sy - y).abs() < 0.01, "{down:?}: {sx} {sy}");
            }
            // At first all of it is over the icon: what is seen right beside that is far out on it
            let (sx, sy) = p.source(0.0, 0.3)(icon.0 - down.0 * 7.0 + down.1 * 10.0, icon.1 - down.1 * 7.0 + down.0.abs() * 10.0);
            assert!(if down.1 > 0.0 { sx - 200.0 } else { sy - 200.0 } > 60.0, "{sx} {sy}");
        }
    }

    #[test]
    fn going_back_it_is_cleared_away_where_it_was() {
        let mut px = vec![[0u8; 4]; 100 * 100];
        let mut c = Canvas::new(100, 100, &mut px, crate::canvas::UNUSED);
        let mut look = Picture::new(40, 40);
        look.px.fill([200, 200, 200, 255]);
        let r = Rect::new(20.0, 30.0, 40.0, 40.0);
        Pour { r, icon: (40.0, 80.0), down: (0.0, 1.0) }.back(&mut c, &look, &r, 0.0, 1.0);
        assert!(c.used[0] <= 20 && c.used[1] <= 30 && c.used[2] >= 60 && c.used[3] >= 69, "{:?}", c.used);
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
