//! How things on the dock get from one place to the next: icons that make room and close up again, the bar under
//! the app in use, the hop of one that starts, names that glide along, a popup that goes, and colours that fade
//! over. All of it rests, and costs nothing, once it has arrived.

use std::time::Instant;

use crate::{
    canvas::{Colour, Picture, Rect},
    config::Theme,
    live::Spring,
};

/// One icon on the row
struct Place {
    key: String,
    /// The middle of its place, and how far it still is from that, along the dock and up from it
    rest: f32,
    off: Spring,
    up: Spring,
    /// 0 when it has just come, 1 at its full size
    size: Spring,
    /// Whether it's the app in use
    lit: Spring,
}

#[derive(Default)]
pub struct Row {
    places: Vec<Place>,
    /// How much wider the dock still is than its icons need
    pub wide: Spring,
    width: f32,
    /// What everything depends on that has nothing to do with the icons: when that changes, nothing glides
    frame: [f32; 3],
    quiet: bool,
    /// The icon that is dragged, and where its middle is
    pub held: Option<(String, (f32, f32))>,
    /// How much larger the dragged one is: 0 to 1
    pub grip: Spring,
}

/// An icon as it should be: what tells it from the others, the middle of its place, and whether it's in use
pub type Spot = (String, f32, bool);

impl Row {
    /// While searching all icons are others with each letter, and right after it they are all back, so then nothing glides
    pub fn set(&mut self, now: Vec<Spot>, width: f32, frame: [f32; 3], glides: bool, searching: bool) {
        let was_quiet = std::mem::replace(&mut self.quiet, searching);
        let glides = glides && !searching;
        let still = !glides || was_quiet || self.frame != frame || self.places.is_empty();
        let mut was = std::mem::take(&mut self.places);
        self.places = now
            .into_iter()
            .map(|(key, rest, lit)| {
                let on = lit as u8 as f32;
                match was.iter().position(|p| p.key == key) {
                    Some(i) if !still => {
                        let mut p = was.swap_remove(i);
                        p.off.at += p.rest - rest;
                        p.rest = rest;
                        p
                    }
                    _ => Place { key, rest, off: Spring::default(), up: Spring::default(), size: Spring::still(still as u8 as f32), lit: Spring::still(if still { on } else { 0.0 }) },
                }
            })
            .collect();
        self.wide = if still { Spring::default() } else { Spring { at: self.wide.at + self.width - width, ..self.wide } };
        (self.width, self.frame) = (width, frame);
    }

    /// Says whether anything moved
    pub fn go(&mut self, lit: impl Fn(usize) -> bool, near: f32, step: f32) -> bool {
        let mut on = self.wide.go(0.0, 340.0, 33.0, near, step) | self.grip.go(self.held.is_some() as u8 as f32, 520.0, 30.0, 0.004, step);
        for (i, p) in self.places.iter_mut().enumerate() {
            on |= p.off.go(0.0, 340.0, 29.0, near, step);
            on |= p.up.go(0.0, 340.0, 29.0, near, step);
            on |= p.size.go(1.0, 380.0, 25.0, 0.004, step);
            on |= p.lit.go(lit(i) as u8 as f32, 420.0, 30.0, 0.004, step);
        }
        on
    }

    /// Everything where it belongs at once
    pub fn rest(&mut self) {
        (self.wide, self.grip, self.held) = (Spring::default(), Spring::default(), None);
        for p in &mut self.places {
            (p.off, p.up, p.size) = (Spring::default(), Spring::default(), Spring::still(1.0));
        }
    }

    pub fn off(&self, i: usize) -> f32 {
        self.places.get(i).map_or(0.0, |p| p.off.at)
    }

    pub fn up(&self, i: usize) -> f32 {
        self.places.get(i).map_or(0.0, |p| p.up.at)
    }

    pub fn size(&self, i: usize) -> f32 {
        self.places.get(i).map_or(1.0, |p| p.size.at.max(0.0))
    }

    pub fn lit(&self, i: usize) -> Option<f32> {
        self.places.get(i).map(|p| p.lit.at.clamp(0.0, 1.2))
    }

    /// The icon that was dragged flies to its place from where it was let go of
    pub fn let_go(&mut self, i: usize, key: &str, (x, y): (f32, f32)) {
        if let Some((_, at)) = self.held.take_if(|h| h.0 == key)
            && let Some(p) = self.places.get_mut(i)
        {
            p.off.at += at.0 - x;
            p.up.at = y - at.1;
        }
    }
}

/// How high something is that hops, each time less high, and how flat it is where it lands
pub fn hop(t: f32, hops: &[(f32, f32)]) -> (f32, f32) {
    let mut from = 0.0;
    for (i, &(long, high)) in hops.iter().enumerate() {
        if t < from + long {
            let part = ((t - from) / long).clamp(0.0, 1.0);
            // Flat for a moment after each landing, but for the first jump, and a little longer than wide on its way
            let flat = if i > 0 { 0.16 * (1.0 - part / 0.22).max(0.0) } else { 0.0 };
            let quick = (part * 2.0 - 1.0).abs() * high / 26.0;
            return (4.0 * high * part * (1.0 - part), flat - if flat > 0.0 { 0.0 } else { 0.05 * quick * (part * 8.0).min(1.0) * ((1.0 - part) * 8.0).min(1.0) });
        }
        from += long;
    }
    (0.0, 0.1 * (1.0 - (t - from) / 0.09).max(0.0))
}

pub const STARTS: [(f32, f32); 3] = [(0.36, 24.0), (0.22, 9.0), (0.12, 2.5)];
pub const CALLS: [(f32, f32); 4] = [(0.44, 28.0), (0.40, 21.0), (0.34, 13.0), (0.24, 6.0)];

/// The name over the icon the pointer is on
#[derive(Default)]
pub struct Label {
    pub name: String,
    to: f32,
    /// How far it still is from there, which is only while it goes over to another icon
    off: Spring,
    pub shown: Spring,
    /// Whether there is one now
    on: bool,
    /// How far up it is
    pub foot: f32,
}

impl Label {
    pub fn set(&mut self, name: Option<String>, to: f32, foot: f32) {
        self.on = name.is_some();
        if let Some(name) = name {
            if self.shown.at < 0.05 {
                self.off = Spring::default();
            } else if name != self.name {
                self.off.at += self.to - to;
            }
            (self.name, self.to, self.foot) = (name, to, foot);
        }
    }

    pub fn go(&mut self, near: f32, step: f32) -> bool {
        self.shown.go(self.on as u8 as f32, 1600.0, 80.0, 0.01, step) | self.off.go(0.0, 900.0, 56.0, near, step)
    }

    pub fn still(&mut self) {
        (self.shown, self.off) = (Spring::still(self.on as u8 as f32), Spring::default());
    }

    pub fn at(&self) -> f32 {
        self.to + self.off.at
    }
}

/// A popup that was closed, as it was last seen, on its way back to the dock
pub struct Going {
    pub look: Picture,
    pub at: Rect,
    /// Where it goes
    pub to: (f32, f32),
    pub since: Instant,
    /// Not where there are live pictures on it, which Windows doesn't shrink along
    pub shrinks: bool,
}

pub const GOES: f32 = 0.13;

impl Going {
    /// Where it is by now, and how much of it is left
    pub fn now(&self) -> Option<(Rect, f32)> {
        let part = self.since.elapsed().as_secs_f32() / GOES;
        (part < 1.0).then(|| {
            let k = 1.0 - if self.shrinks { 0.07 * part * part } else { 0.0 };
            let r = Rect::new(self.to.0 + (self.at.x - self.to.0) * k, self.to.1 + (self.at.y - self.to.1) * k, self.at.w * k, self.at.h * k);
            (r, (1.0 - part) * (1.0 - part * 0.4))
        })
    }
}

/// Colours that fade from the ones before
#[derive(Default)]
pub struct Fade {
    from: Option<(Theme, Instant)>,
    to: Option<Theme>,
}

const FADES: f32 = 0.28;

impl Fade {
    /// `to` are the colours it should have. Says whether they still change
    pub fn set(&mut self, to: Theme, fades: bool, now: Instant) -> bool {
        if self.to.is_none_or(|t| t.all() != to.all()) {
            let from = self.to.map(|t| self.over(t, now));
            self.from = from.filter(|_| fades).map(|f| (f, now));
            self.to = Some(to);
            return true;
        }
        // Once more when it is there
        let on = self.from.is_some();
        self.from.take_if(|f| now.duration_since(f.1).as_secs_f32() >= FADES);
        on
    }

    pub fn on(&self) -> bool {
        self.from.is_some()
    }

    pub fn over(&self, to: Theme, now: Instant) -> Theme {
        let Some((from, since)) = &self.from else { return to };
        let k = (now.duration_since(*since).as_secs_f32() / FADES).min(1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let (a, b) = (from.all(), to.all());
        Theme::of(std::array::from_fn(|i| mix(a[i], b[i], k)))
    }
}

pub fn mix(a: Colour, b: Colour, k: f32) -> Colour {
    let m = |a: f32, b: f32| a + (b - a) * k;
    Colour(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2), m(a.3, b.3))
}

/// The switches of the settings, and which page is marked
#[derive(Default)]
pub struct Knobs {
    all: Vec<(String, Spring, f32)>,
    pub page: Option<Spring>,
    pub turned: Option<Instant>,
}

impl Knobs {
    /// Where a switch is by now, from off to on
    pub fn at(&mut self, name: &str, on: bool) -> f32 {
        let to = on as u8 as f32;
        match self.all.iter_mut().find(|k| k.0 == name) {
            Some(k) => {
                k.2 = to;
                k.1.at
            }
            None => {
                self.all.push((name.into(), Spring::still(to), to));
                to
            }
        }
    }

    pub fn go(&mut self, page: usize, moves: bool, step: f32) -> bool {
        let mut on = false;
        for (_, at, to) in &mut self.all {
            on |= if moves { at.go(*to, 700.0, 42.0, 0.004, step) } else { std::mem::replace(at, Spring::still(*to)) != Spring::still(*to) };
        }
        let p = self.page.get_or_insert(Spring::still(page as f32));
        if moves { on |= p.go(page as f32, 480.0, 36.0, 0.004, step) } else { *p = Spring::still(page as f32) }
        on |= self.turned.is_some();
        self.turned.take_if(|t| t.elapsed().as_secs_f32() > 0.2 || !moves);
        on
    }

    /// How much of a page that was just opened is there
    pub fn shown(&self) -> f32 {
        self.turned.map_or(1.0, |t| 1.0 - (1.0 - (t.elapsed().as_secs_f32() / 0.18).min(1.0)).powi(3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn row(names: &[&str]) -> (Vec<Spot>, f32) {
        let w = names.len() as f32 * 50.0;
        (names.iter().enumerate().map(|(i, n)| (n.to_string(), i as f32 * 50.0 - w / 2.0 + 25.0, false)).collect(), w)
    }

    fn set(r: &mut Row, names: &[&str], glides: bool) {
        let (spots, w) = row(names);
        r.set(spots, w, [1.0; 3], glides, false);
    }

    #[test]
    fn icons_glide_from_where_they_were() {
        let mut r = Row::default();
        set(&mut r, &["a", "b", "c"], true);
        assert!(!r.go(|_| false, 0.1, 0.016), "the first ones are where they belong");
        set(&mut r, &["b", "a", "c", "d"], true);
        // a was at -50 and belongs at -25, and all are still seen where they were
        assert_eq!((r.off(1), r.off(0), r.off(2)), (-25.0, 75.0, 25.0));
        assert_eq!((r.size(3), r.size(0), r.wide.at), (0.0, 1.0, -50.0));
        let mut frames = 0;
        while r.go(|_| false, 0.1, 0.016) {
            frames += 1;
            assert!(frames < 60, "it never rests");
        }
        assert!(frames > 8);
        assert_eq!((r.off(1), r.size(3), r.wide.at), (0.0, 1.0, 0.0));
        // Not while searching, nor right after it
        let (spots, w) = row(&["x"]);
        r.set(spots, w, [1.0; 3], true, true);
        set(&mut r, &["a", "b"], true);
        assert_eq!((r.off(0), r.size(0), r.wide.at), (0.0, 1.0, 0.0));
        // But the first one that comes after the dock has started or was hidden does
        set(&mut r, &["a", "b"], false);
        set(&mut r, &["a", "b", "c"], true);
        assert_eq!((r.off(0), r.size(2), r.wide.at), (25.0, 0.0, -50.0));
    }

    #[test]
    fn one_that_was_dragged_flies_back() {
        let mut r = Row::default();
        set(&mut r, &["a", "b"], true);
        r.held = Some(("b".into(), (100.0, 20.0)));
        r.let_go(0, "a", (0.0, 0.0));
        assert_eq!(r.off(0), 0.0);
        r.let_go(1, "b", (25.0, 60.0));
        assert_eq!((r.off(1), r.up(1), r.held.is_none()), (75.0, 40.0, true));
    }

    #[test]
    fn a_name_glides_to_the_next_icon_only() {
        let mut l = Label::default();
        l.set(Some("a".into()), 100.0, 0.0);
        while l.go(0.4, 0.016) {}
        // It keeps up with its own icon, which costs no frames
        l.set(Some("a".into()), 104.0, 0.0);
        assert!(l.at() == 104.0 && !l.go(0.4, 0.016));
        l.set(Some("b".into()), 150.0, 0.0);
        assert_eq!(l.at(), 104.0);
        let frames = (0..).take_while(|_| l.go(0.4, 0.016)).count();
        assert!(l.at() == 150.0 && (4..20).contains(&frames), "{frames}");
    }

    #[test]
    fn a_hop_starts_and_ends_on_the_ground() {
        for hops in [&STARTS[..], &CALLS[..]] {
            let long: f32 = hops.iter().map(|h| h.0).sum();
            assert_eq!(hop(0.0, hops), (0.0, 0.0));
            assert_eq!(hop(long + 0.1, hops), (0.0, 0.0));
            let high = (0..200).map(|i| hop(i as f32 / 100.0, hops).0).fold(0.0, f32::max);
            assert!((high - hops[0].1).abs() < 0.5);
            assert!((0..200).all(|i| hop(i as f32 / 100.0, hops).1.abs() < 0.2));
        }
    }

    #[test]
    fn colours_fade_over_and_then_rest() {
        let t = Instant::now();
        let one = Theme::of([Colour::hex(0x000000); 10]);
        let two = Theme::of([Colour::hex(0xffffff); 10]);
        let mut f = Fade::default();
        f.set(one, true, t);
        assert!(!f.on() && !f.set(one, true, t));
        f.set(two, true, t);
        assert_eq!(f.over(two, t).surface.0, 0.0);
        let half = f.over(two, t + Duration::from_millis(140)).surface.0;
        assert!((half - 0.5).abs() < 0.01);
        assert!(f.set(two, true, t + Duration::from_millis(300)) && !f.on());
        assert!(!f.set(two, true, t + Duration::from_millis(301)));
        f.set(one, false, t);
        assert!(!f.on(), "at once where nothing should move");
    }
}
