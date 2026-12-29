//! The player coming off the dock as one liquid with it. First it is only a round drop with the cover in it, on a neck
//! that gets thinner the further it is pulled, bends after it, and snaps: each end springs back into what it hangs on, a
//! bead falls back into the dock, and the drop springs open into the player. Near the dock again it closes, and they reach
//! for each other. Let go of there it is swallowed. All places are pixels on the screen, and nothing here runs once it
//! has settled.

use crate::{
    canvas::{Rect, pour::Cone},
    live::Spring,
};

type P = (f32, f32);

/// How far the neck reaches before it snaps, and how near the player has to come for a new one; at 100%
const REACH: f32 = 104.0;
const CATCH: f32 = 44.0;
/// How thick it is to begin with, on each side of its middle
const THICK: f32 = 40.0;
/// How large the drop is
const DROP: f32 = 92.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal {
    /// Where the pointer has it, or where it was put
    Stay,
    /// On its way by itself, to where the top left corner of the whole player is then
    Go(P),
    /// Back into the dock
    Sink,
}

pub struct Morph {
    pub goal: Goal,
    /// What it comes out of or goes into: the cover on the dock, or the card beside it
    pub seed: Rect,
    /// 0 is that, 1 the drop
    pub swell: Spring,
    /// 0 is the drop, 1 the whole player
    pub grown: Spring,
    /// How large the drop is here
    drop: f32,
    /// Its own place, while nobody holds it: the top left corner of the whole player, which opens around its middle
    at: (Spring, Spring),
    /// Over the dock it is only as large as the cover
    pub small: bool,
    /// The pointer has it
    pub held: bool,
    /// The neck is there
    pub joined: bool,
    /// How much of each end is left after it snapped, 1 to 0
    ends: Spring,
    /// Where it snapped
    snapped: P,
    /// The middle of the neck, which is a little late
    mid: Option<(Spring, Spring)>,
    /// The bead: where it is and how fast it falls
    bead: Option<(P, P)>,
    /// How much wider and lower the player is than it should be
    pub squash: Spring,
}

/// What happened, for the dock to join in
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    /// The edge of the dock moves, from this place on the screen
    Ripple(P),
    /// It is in the dock, and gone
    Swallowed(P),
    /// It got to where it went by itself
    Arrived,
}

fn between(a: P, b: P, k: f32) -> P {
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

fn middle(r: &Rect) -> P {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// The nearest place to `p` that is this deep inside of a rectangle
fn into(r: &Rect, p: P, deep: f32) -> P {
    // Not clamp, for which half of a width can be a hair too much
    let (c, x, y) = (middle(r), (r.w / 2.0 - deep).max(0.0), (r.h / 2.0 - deep).max(0.0));
    (c.0 + (p.0 - c.0).max(-x).min(x), c.1 + (p.1 - c.1).max(-y).min(y))
}

/// How far two rectangles are apart
pub fn apart(a: &Rect, b: &Rect) -> f32 {
    let x = (a.x - b.x - b.w).max(b.x - a.x - a.w).max(0.0);
    let y = (a.y - b.y - b.h).max(b.y - a.y - a.h).max(0.0);
    x.hypot(y)
}

impl Morph {
    /// `out` is whether it is the whole player already
    pub fn new(goal: Goal, seed: Rect, out: bool, joined: bool, s: f32) -> Self {
        let (at, out) = ((Spring::still(seed.x), Spring::still(seed.y)), Spring::still(out as u8 as f32));
        Self { goal, seed, swell: out, grown: out, drop: DROP * s, at, small: false, held: goal == Goal::Stay, joined, ends: Spring::default(), snapped: (0.0, 0.0), mid: None, bead: None, squash: Spring::default() }
    }

    /// From where it is now
    pub fn send(&mut self, goal: Goal, from: P) {
        self.goal = goal;
        self.at = (Spring::still(from.0), Spring::still(from.1));
    }

    /// The top left corner on its own way, or none while somebody else has it
    pub fn own(&self) -> Option<P> {
        (self.goal != Goal::Stay).then_some((self.at.0.at, self.at.1.at))
    }

    /// It comes out of the player beside the dock, and not out of a cover
    pub fn wide_seed(&self) -> bool {
        self.seed.w > self.drop * 1.2
    }

    /// The player as it is now, where `full` is where it would be. While it grows it does so around `hold`, a place
    /// of 0 to 1 on it
    pub fn body(&self, full: &Rect, hold: P) -> Rect {
        let k = self.swell.at.clamp(0.0, if self.wide_seed() { 1.0 } else { 1.15 });
        let open = self.grown.at.clamp(0.0, 1.05);
        let size = |seed: f32, full: f32| {
            let drop = seed + (self.drop - seed) * k;
            drop + (full - drop) * open
        };
        let (w, h) = (size(self.seed.w, full.w), size(self.seed.h, full.h));
        let most = 0.16 - 0.08 * open;
        let q = self.squash.at.clamp(-most, most);
        let (wide, tall) = (w * (1.0 + q * 0.5), h * (1.0 - q));
        let (x, y) = (full.x + (full.w - w) * hold.0, full.y + (full.h - h) * hold.1);
        Rect::new(x + (w - wide) / 2.0, y + (h - tall) / 2.0, wide, tall)
    }

    /// How round its corners are
    pub fn round(&self, body: &Rect, s: f32) -> f32 {
        let half = body.w.min(body.h) / 2.0;
        let k = self.swell.at.clamp(0.0, 1.0);
        // What it comes out of has corners too
        let drop = if self.wide_seed() { (14.0 * s).min(half) + (half - (14.0 * s).min(half)) * k } else { half * (0.5 + 0.5 * k) };
        (drop + (22.0 * s - drop) * self.grown.at.clamp(0.0, 1.0)).min(half)
    }

    /// Where the cover is on it, and how round that is
    pub fn cover(&self, body: &Rect, s: f32) -> (Rect, f32) {
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let (k, open) = (self.swell.at.clamp(0.0, 1.0), self.grown.at.clamp(0.0, 1.0));
        let edge = mix(2.0, 6.0, k) * s;
        let size = body.w.min(body.h) - edge * 2.0;
        // In the middle of the drop
        let mut at = ((body.w - size) / 2.0, (body.h - size) / 2.0, size, self.round(body, s) - edge);
        if self.wide_seed() {
            at = (mix(14.0 * s, at.0, k), mix(14.0 * s, at.1, k), mix(88.0 * s, at.2, k), mix(12.0 * s, at.3, k));
        }
        let size = mix(at.2, 88.0 * s, open);
        (Rect::new(body.x + mix(at.0, 12.0 * s, open), body.y + mix(at.1, 10.0 * s, open), size, size), mix(at.3, 12.0 * s, open).clamp(0.0, size / 2.0))
    }

    /// One step. `dock` is its slab, `body` the player as last returned by `body`, both on the screen
    pub fn go(&mut self, dock: &Rect, body: &Rect, time: f32, s: f32) -> Vec<Event> {
        let mut out = Vec::new();
        let sinks = self.goal == Goal::Sink;
        // It only opens once it is free, and closes faster than that
        if self.joined || self.small || sinks {
            self.grown.go(0.0, 520.0, 42.0, 0.004, time);
        } else {
            self.grown.go(1.0, 250.0, 22.0, 0.003, time);
        }
        let away = self.small || sinks && apart(dock, body) < 6.0 * s;
        self.swell.go(!away as u8 as f32, if away { 210.0 } else { 330.0 }, if away { 27.0 } else { 23.0 }, 0.004, time);
        self.squash.go(0.0, 420.0, 13.0, 0.002, time);
        let to = match self.goal {
            Goal::Stay => None,
            Goal::Go(p) => Some(p),
            Goal::Sink => {
                let (c, to) = (middle(body), middle(&self.seed));
                Some((self.at.0.at + to.0 - c.0, self.at.1.at + to.1 - c.1))
            }
        };
        if let Some(to) = to {
            // Off at once, and a little past it
            self.at.0.go(to.0, 95.0, 16.5, 0.4, time);
            self.at.1.go(to.1, 95.0, 16.5, 0.4, time);
        }

        let gap = apart(dock, body);
        let (a, b) = self.ends_of(dock, body, s);
        let centre = between(a, b, 0.5);
        if let Some(m) = &mut self.mid {
            m.0.go(centre.0, 520.0, 30.0, 0.05, time);
            m.1.go(centre.1, 520.0, 30.0, 0.05, time);
        }
        if self.joined {
            self.mid.get_or_insert((Spring::still(centre.0), Spring::still(centre.1)));
            // Put down it lets go
            if gap > REACH * s || self.goal == Goal::Stay && !self.held {
                self.joined = false;
                self.ends = Spring::still(1.0);
                let m = self.mid.take().map_or(centre, |m| (m.0.at, m.1.at));
                self.snapped = m;
                self.squash.speed -= 2.4;
                self.bead = Some((m, (0.0, 0.0)));
                out.push(Event::Ripple(a));
            }
        } else if gap < CATCH * s && self.ends.at <= 0.02 && (sinks || self.held) {
            self.joined = true;
            self.mid = Some((Spring::still(centre.0), Spring::still(centre.1)));
            self.squash.speed += 1.6;
            out.push(Event::Ripple(a));
        }
        self.ends.go(0.0, 330.0, 30.0, 0.01, time);

        if let Some((p, v)) = &mut self.bead {
            // Down is towards the dock, wherever that is
            let (dx, dy) = (a.0 - p.0, a.1 - p.1);
            let far = dx.hypot(dy).max(1.0);
            let pull = 3400.0 * s * time;
            *v = (v.0 + dx / far * pull, v.1 + dy / far * pull);
            *p = (p.0 + v.0 * time, p.1 + v.1 * time);
            let done = apart(dock, &Rect::new(p.0, p.1, 0.0, 0.0)) <= 0.0;
            if done {
                out.push(Event::Ripple(*p));
                self.bead = None;
            }
        }
        match self.goal {
            Goal::Sink if self.grown.at < 0.05 && self.swell.at < 0.08 && apart(&self.seed.grown(8.0 * s), &Rect::new(middle(body).0, middle(body).1, 0.0, 0.0)) <= 0.0 => out.push(Event::Swallowed(middle(&self.seed))),
            Goal::Go(p) if self.at.0 == Spring::still(p.0) && self.at.1 == Spring::still(p.1) => {
                self.goal = Goal::Stay;
                out.push(Event::Arrived);
            }
            _ => {}
        }
        out
    }

    /// Where the neck begins, in the dock, and where it ends, in the player
    fn ends_of(&self, dock: &Rect, body: &Rect, s: f32) -> (P, P) {
        // Not at the very ends of the dock, which are round, or it would hang over them
        let deep = (THICK + 16.0) * s;
        let a = into(dock, middle(body), deep);
        let b = into(body, a, 46.0 * s);
        (into(dock, b, deep), b)
    }

    /// How far the dock and the player pull at each other, at 100%: not before the player looks out of it
    pub fn goo(dock: &Rect, body: &Rect) -> f32 {
        let c = middle(body);
        let half = dock.w.min(dock.h) / 2.0;
        let a = into(dock, c, half);
        24.0 * ((c.0 - a.0).hypot(c.1 - a.1) / half.max(1.0)).clamp(0.01, 1.0)
    }

    /// The liquid between the two, on the screen
    /// `both` for that on the player too, and not only what is on the dock
    pub fn neck(&self, dock: &Rect, body: &Rect, s: f32, both: bool) -> Vec<Cone> {
        let (a, b) = self.ends_of(dock, body, s);
        // It mustn't stick out behind what it hangs on. So where it is thicker than that, it begins nearer to the other
        let far = (b.0 - a.0).hypot(b.1 - a.1);
        let most = |r: &Rect| (r.w.min(r.h) / 2.0 - 10.0 * s).max(1.0);
        let hung = |p: P, to: P, r: f32, most: f32| {
            let r = r.min(most + far * 0.45);
            (between(p, to, (r - most).max(0.0) / far.max(1.0)), r)
        };
        let mut all = Vec::new();
        if self.joined {
            let u = (apart(dock, body) / (REACH * s)).clamp(0.0, 1.0);
            let end = THICK * s * (1.0 - 0.4 * u);
            let waist = (THICK * 0.9 * s * (1.0 - u).powf(1.9)).max(1.5 * s);
            let ((a, ra), (b, rb)) = (hung(a, b, end, most(dock)), hung(b, a, end, most(body)));
            let m = self.mid.map_or(between(a, b, 0.5), |m| (m.0.at, m.1.at));
            let waist = waist.min(ra).min(rb);
            // Hollow on both sides, and not two straight pieces
            for (p, r) in [(a, ra), (b, rb)] {
                // No steeper than a round end can follow, or that would stand out as a ball
                let r = r.min(waist + (p.0 - m.0).hypot(p.1 - m.1) * 0.5);
                let at = |k: f32| (between(m, p, k), waist + (r - waist) * k.powf(1.8));
                for n in 0..3 {
                    let ((from, r1), (to, r2)) = (at(n as f32 / 3.0), at((n + 1) as f32 / 3.0));
                    all.push(Cone { from, to, r1, r2 });
                }
            }
        } else if self.ends.at > 0.02 {
            let (k, end) = (self.ends.at, THICK * 0.55 * s);
            for (p, other, r) in [(a, b, most(dock)), (b, a, most(body))].into_iter().take(1 + both as usize) {
                let (p, r) = hung(p, other, end, r);
                all.push(Cone { from: p, to: between(p, self.snapped, k), r1: r * (0.4 + 0.6 * k), r2: (1.6 + 5.0 * (1.0 - k)) * s });
            }
        }
        if let Some((p, _)) = self.bead {
            all.push(Cone { from: p, to: p, r1: 4.5 * s, r2: 4.5 * s });
        }
        all
    }

    fn wet(&self) -> bool {
        self.joined || self.ends.at > 0.02 || self.bead.is_some()
    }

    /// Something of it hangs on the player
    pub fn hangs(&self) -> bool {
        self.joined || self.ends.at > 0.02
    }

    pub fn settled(&self) -> bool {
        !self.held && !self.moves() && self.goal == Goal::Stay
    }

    /// It looks different each time
    pub fn moves(&self) -> bool {
        self.wet() || !(self.grown == Spring::still(1.0) && self.swell == Spring::still(1.0) && self.squash == Spring::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCK: Rect = Rect { x: 600.0, y: 1020.0, w: 700.0, h: 52.0 };
    const FRAME: f32 = 1.0 / 60.0;

    fn full(up: f32) -> Rect {
        Rect::new(780.0, DOCK.y - up - 108.0, 338.0, 108.0)
    }

    /// Pulled up from the dock to `far` above it, at some pixels a frame
    fn pulled(far: f32, by: f32) -> (Morph, Rect, Vec<Event>) {
        let mut m = Morph::new(Goal::Stay, Rect::new(930.0, 1030.0, 28.0, 28.0), false, true, 1.0);
        m.held = true;
        let (mut up, mut events) = (-80.0f32, Vec::new());
        let mut body = m.body(&full(up), (0.15, 0.5));
        while up < far {
            up = (up + by).min(far);
            body = m.body(&full(up), (0.15, 0.5));
            events.extend(m.go(&DOCK, &body, FRAME, 1.0));
        }
        (m, body, events)
    }

    #[test]
    fn the_neck_gets_thinner_and_snaps_once() {
        let waist = |far: f32| {
            let (m, body, _) = pulled(far, 4.0);
            assert!(m.joined && (body.w - body.h).abs() < 14.0, "a drop on it: {body:?}");
            m.neck(&DOCK, &body, 1.0, true)[0].r1
        };
        assert!(waist(10.0) > waist(40.0) && waist(40.0) > waist(80.0) && waist(80.0) > 1.0);
        let (m, _, events) = pulled(200.0, 4.0);
        assert!(!m.joined);
        assert!(matches!(events[0], Event::Ripple(_)));
    }

    #[test]
    fn it_all_settles_after_it_snapped() {
        let (mut m, body, mut events) = pulled(400.0, 30.0);
        m.held = false;
        let mut frames = 0;
        while !m.settled() {
            events.extend(m.go(&DOCK, &body, FRAME, 1.0));
            frames += 1;
            assert!(frames < 120, "still moving");
        }
        assert!(m.neck(&DOCK, &body, 1.0, true).is_empty());
        // It snapped, and the bead fell in
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(m.body(&full(400.0), (0.0, 0.0)), full(400.0));
    }

    #[test]
    fn it_reaches_for_the_dock_and_is_swallowed() {
        let (mut m, ..) = pulled(400.0, 30.0);
        (0..120).for_each(|_| drop(m.go(&DOCK, &full(400.0), FRAME, 1.0)));
        assert!(!m.joined);
        m.go(&DOCK, &full(60.0), FRAME, 1.0);
        assert!(!m.joined);
        m.go(&DOCK, &full(30.0), FRAME, 1.0);
        assert!(m.joined);
        m.send(Goal::Sink, (780.0, 880.0));
        for n in 0.. {
            let p = m.own().unwrap();
            let body = m.body(&Rect::new(p.0, p.1, 338.0, 108.0), (0.5, 0.5));
            if m.go(&DOCK, &body, FRAME, 1.0).iter().any(|e| matches!(e, Event::Swallowed(_))) {
                assert!((8..50).contains(&n), "{n}");
                break;
            }
            assert!(n < 60, "never gets there: {body:?}");
        }
    }

    #[test]
    fn it_goes_to_its_place_by_itself() {
        let mut m = Morph::new(Goal::Go((1500.0, 800.0)), Rect::new(930.0, 1030.0, 28.0, 28.0), false, true, 1.0);
        for n in 0.. {
            let p = m.own().unwrap();
            let body = m.body(&Rect::new(p.0, p.1, 338.0, 108.0), (0.5, 0.5));
            if m.go(&DOCK, &body, FRAME, 1.0).contains(&Event::Arrived) {
                assert!(n > 10 && !m.joined);
                break;
            }
            assert!(n < 120, "never gets there");
        }
        assert_eq!(m.goal, Goal::Stay);
    }

    /// Pictures of a player that is pulled off, for GitHub to keep with those of check.ps1
    #[test]
    fn a_picture_to_look_at() {
        use crate::canvas::{Canvas, Colour, Lit, Picture, UNUSED, pour::Pour};
        const W: usize = 460;
        const H: usize = 330;
        const ACROSS: usize = 4;
        const ROWS: usize = 3;
        let (aw, ah) = (W * ACROSS, H * ROWS);
        let mut all = Picture::new(aw, ah);
        let slab = Rect::new(20.0, 262.0, 420.0, 52.0);
        let hold = (0.15, 0.48);
        let seed = Rect::new(216.0, 274.0, 28.0, 28.0);
        let mut m = Morph::new(Goal::Stay, seed, false, true, 1.0);
        m.held = true;
        let tint = Colour::hex(0x101a2a);
        let lit = Lit { line: Colour(0.9, 0.93, 1.0, 0.13), rim: Colour::hex(0x7db4ff).alpha(0.5), rim2: Colour::hex(0x5ff0e0), scale: 1.0 };
        // Out in half a second, and then held still
        let place = |n: usize| {
            let k = (n as f32 / 26.0).min(1.0);
            let (x, y) = (230.0 - 50.0 * k + 26.0 * (k * 7.0).sin() * k, 288.0 - 235.0 * k * k);
            Rect::new(x - 338.0 * hold.0, y - 108.0 * hold.1, 338.0, 108.0)
        };
        let shown = [2, 6, 10, 13, 16, 18, 19, 20, 22, 24, 27, 38];
        let mut cell = 0;
        for n in 0..=38 {
            let body = m.body(&place(n), hold);
            m.go(&slab, &body, FRAME, 1.0);
            if !shown.contains(&n) {
                continue;
            }
            let body = m.body(&place(n), hold);
            let mut px = Picture::new(W, H);
            let mut c = Canvas::new(W, H, &mut px.px, UNUSED);
            c.shadow(slab, 22.0, 18.0);
            c.lit_slab(slab, 22.0, tint.alpha(0.8), lit.line, lit.rim, lit.rim2, "bottom", 1.0);
            let neck = m.neck(&slab, &body, 1.0, true);
            let k = m.grown.at.clamp(0.0, 1.0);
            c.pour(&Pour { slab, radius: 22.0, drop: body, round: m.round(&body, 1.0), goo: Morph::goo(&slab, &body), behind: None, tint, amount: 0.77, solid: 0.8, line: Colour(1.0, 1.0, 1.0, 0.13), wave: None, scale: 1.0, neck: &neck, into: Some((Colour::hex(0x1c2940), 0.78, 0.97, k)), lit: Some(lit) });
            let (at, radius) = m.cover(&body, 1.0);
            c.round(at, radius, Colour::hsl(0.93, 0.6, 0.55));
            let (ox, oy) = (cell % ACROSS * W, cell / ACROSS * H);
            for y in 0..H {
                for x in 0..W {
                    let p = px.px[y * W + x];
                    let wall = [150.0 + 60.0 * y as f32 / H as f32, 120.0, 90.0 + 80.0 * x as f32 / W as f32];
                    let left = 1.0 - p[3] as f32 / 255.0;
                    let edge = x == 0 || y == 0;
                    all.px[(oy + y) * aw + ox + x] = if edge { [0, 0, 0, 255] } else { [0, 1, 2, 3].map(|i| if i == 3 { 255 } else { (p[i] as f32 + wall[i] * left) as u8 }) };
                }
            }
            cell += 1;
        }
        let size = (aw * ah * 4) as u32;
        let mut file = b"BM".to_vec();
        [size + 54, 0, 54, 40, aw as u32, (-(ah as i32)) as u32, 1 | 32 << 16, 0, size, 0, 0, 0, 0].iter().for_each(|v| file.extend(v.to_le_bytes()));
        file.extend(all.px.as_flattened());
        std::fs::write("look-pulled-off.png", file).unwrap();
    }

    #[test]
    #[ignore]
    fn say_how_long_it_takes() {
        use crate::canvas::{Canvas, Colour, Lit, Picture, UNUSED, pour::Pour};
        let lit = Lit { line: Colour::hex(0), rim: Colour::hex(0), rim2: Colour::hex(0), scale: 1.0 };
        let slab = Rect::new(500.0, 740.0, 700.0, 52.0);
        let body = Rect::new(680.0, 580.0, 92.0, 92.0);
        let m = Morph::new(Goal::Stay, body, false, true, 1.0);
        let neck = m.neck(&slab, &body, 1.0, true);
        let mut px = Picture::new(1700, 800);
        let since = std::time::Instant::now();
        for _ in 0..100 {
            Canvas::new(1700, 800, &mut px.px, UNUSED).pour(&Pour { slab, radius: 22.0, drop: body, round: 22.0, goo: 24.0, behind: None, tint: Colour::hex(0), amount: 0.7, solid: 0.8, line: Colour::hex(0), wave: None, scale: 1.0, neck: &neck, into: Some((Colour::hex(0), 0.78, 0.97, 1.0)), lit: Some(lit) });
        }
        println!("the liquid takes {:.2} ms a frame", since.elapsed().as_secs_f32() * 10.0);
    }

    /// Nothing jumps, however slowly each frame comes
    #[test]
    fn it_is_the_same_at_half_the_speed() {
        for frame in [FRAME, FRAME * 2.0, 0.1] {
            let (mut m, body, _) = pulled(400.0, 30.0);
            m.held = false;
            for _ in 0..(1.5 / frame) as usize {
                m.go(&DOCK, &body, frame, 1.0);
                assert!(m.body(&full(400.0), (0.0, 0.0)).w < 338.0 * 1.12);
            }
            assert!(m.settled(), "at {frame}");
        }
    }
}
