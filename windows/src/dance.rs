//! How the dock dances: its edge is the surface of a liquid that the sound pushes at. Low notes swell in the
//! middle and high ones at both ends, and each beat sends a ripple outwards. The same as Beat.qml on Linux.

use crate::wave::BARS;

/// Along the edge
pub const PLACES: usize = 16;
/// Parts of the sound, from low to high
const PARTS: usize = 8;
const MIDDLE: f32 = (PLACES - 1) as f32 / 2.0;
/// The highest it gets
pub const MOST: f32 = 1.25;

pub struct Dance {
    /// How high the edge is; about 0 to 1
    levels: [f32; PLACES],
    speeds: [f32; PLACES],
    heard: [f32; PARTS],
    /// Each part's usual range, so that all of it shows however loud the music is
    low: [f32; PARTS],
    high: [f32; PARTS],
    bass: f32,
    since: f32,
    /// 0 to 1, bright at a beat
    pub glow: f32,
    /// How much of it shows: it comes up and settles gently
    pub amount: f32,
    /// Only a ripple from a click, without music
    pub poked: bool,
    /// As last drawn: how high it was, and the glow
    drawn: ([f32; PLACES], f32),
}

impl Default for Dance {
    fn default() -> Self {
        Self { levels: [0.0; PLACES], speeds: [0.0; PLACES], heard: [0.0; PARTS], low: [0.0; PARTS], high: [0.3; PARTS], bass: 0.0, since: 0.0, glow: 0.0, amount: 0.0, poked: false, drawn: ([0.0; PLACES], 0.0) }
    }
}

impl Dance {
    #[cfg(test)]
    pub fn on() -> Self {
        Self { amount: 1.0, ..Default::default() }
    }

    /// `time` is since the last, in seconds, so that it is the same at 30 times a second as at 60
    pub fn hear(&mut self, bars: &[f32; BARS], time: f32) {
        let frames = time * 60.0;
        let part = |of_one: f32| 1.0 - (1.0 - of_one).powf(frames);
        for i in 0..PARTS {
            let each = BARS / PARTS;
            let now = bars[i * each..(i + 1) * each].iter().sum::<f32>() / each as f32;
            let (low, high) = (&mut self.low[i], &mut self.high[i]);
            *low += (now - *low) * part(if now < *low { 0.15 } else { 0.004 });
            *high += (now - *high) * part(if now > *high { 0.3 } else { 0.004 });
            self.heard[i] = ((now - *low) / (*high - *low).max(0.2)).clamp(0.0, 1.0).powf(1.2);
        }
        // A beat is when the low notes jump
        let deep = self.heard[0].max(self.heard[1]);
        if deep - self.bass > 0.3 && self.since > 0.2 {
            self.since = 0.0;
            self.glow = 1.0;
            for (i, v) in self.speeds.iter_mut().enumerate() {
                *v += 15.0 * (-((i as f32 - MIDDLE) / 1.6).powi(2)).exp();
            }
        }
        self.bass += (deep - self.bass) * part(0.25);
    }

    /// The edge is pushed in at a part of the way along, and ripples from there
    pub fn poke(&mut self, part: f32) {
        if self.amount <= 0.0 {
            *self = Self { amount: 1.0, poked: true, ..Default::default() };
        }
        let at = part * (PLACES + 1) as f32 - 1.0;
        for (i, v) in self.speeds.iter_mut().enumerate() {
            let far = i as f32 - at;
            *v += 13.0 * (-(far / 3.0).powi(2)).exp() - 30.0 * (-(far / 1.4).powi(2)).exp();
        }
    }

    pub fn go(&mut self, time: f32) {
        let steps = (time / 0.006).ceil().max(1.0);
        let dt = time / steps;
        for _ in 0..steps as usize {
            let y = self.levels;
            for i in 0..PLACES {
                let gain = if i == 0 || i == PLACES - 1 { 0.7 } else { 1.4 }; // lower at the corners
                let to = self.heard[(i as f32 - MIDDLE).abs() as usize] * gain;
                let beside = |i: Option<usize>| i.and_then(|i| y.get(i)).copied().unwrap_or(0.0);
                let pull = beside(i.checked_sub(1)) + beside(Some(i + 1)) - 2.0 * y[i];
                self.speeds[i] += (330.0 * (to - y[i]) + 170.0 * pull - 17.0 * self.speeds[i]) * dt;
            }
            for (y, v) in self.levels.iter_mut().zip(self.speeds) {
                *y = (*y + v * dt).clamp(-0.12, MOST);
            }
        }
        self.since += time;
        self.glow *= (-time * 5.0).exp();
    }

    /// Whether it looks different from when this last said so, where the highest is so many pixels. In quiet parts
    /// that isn't every frame.
    pub fn moved(&mut self, high: f32) -> bool {
        let now = (self.levels.map(|v| v * self.amount), self.glow * self.amount);
        let far = now.0.iter().zip(self.drawn.0).any(|(a, b)| (a - b).abs() * high > 0.6);
        // The last time it has to become quite flat
        let yes = far || (now.1 - self.drawn.1).abs() > 0.04 || self.amount < 1.0;
        if yes {
            self.drawn = now;
        }
        yes
    }

    /// How high it is at a part of the way along the edge, smoothed over the places
    pub fn at(&self, part: f32) -> f32 {
        let at = part * (PLACES + 1) as f32 - 1.0;
        let near = |i: usize| {
            let t = (at - i as f32).abs();
            self.levels[i] * if t < 1.0 { 2.0 / 3.0 - t * t + t * t * t / 2.0 } else if t < 2.0 { (2.0 - t).powi(3) / 6.0 } else { 0.0 }
        };
        (0..PLACES).map(near).sum::<f32>() * self.amount
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(seconds: f32, sound: impl Fn(f32) -> [f32; BARS]) -> Dance {
        let mut d = Dance { amount: 1.0, ..Default::default() };
        for i in 0..(seconds * 60.0) as usize {
            d.hear(&sound(i as f32 / 60.0), 1.0 / 60.0);
            d.go(1.0 / 60.0);
        }
        d
    }

    /// Low notes twice a second
    fn drum(t: f32) -> [f32; BARS] {
        std::array::from_fn(|i| if i < 4 { 0.3 + 0.5 * (1.0 - (t * 2.0).fract() * 3.0).max(0.0) } else { 0.3 })
    }

    #[test]
    fn silence_is_flat() {
        let d = after(3.0, |_| [0.0; BARS]);
        assert!((0..=20).all(|i| d.at(i as f32 / 20.0).abs() < 0.001));
        assert_eq!(d.glow, 0.0);
    }

    #[test]
    fn a_beat_swells_in_the_middle_and_glows() {
        let d = after(4.1, drum);
        assert!(d.at(0.5) > 0.3, "{}", d.at(0.5));
        assert!(d.at(0.5) > d.at(0.1) && d.glow > 0.3, "{} {}", d.at(0.1), d.glow);
        assert!((d.at(0.3) - d.at(0.7)).abs() < 0.001);
    }

    #[test]
    fn it_is_drawn_when_it_moves() {
        let mut d = after(4.1, drum);
        assert!(d.moved(40.0) && !d.moved(40.0));
        d.go(0.03);
        assert!(d.moved(40.0));
        // All the way down
        d.amount = 0.0;
        assert!(d.moved(40.0));
        let mut d = after(8.0, |_| [0.0; BARS]);
        d.moved(40.0);
        d.go(0.1);
        assert!(!d.moved(40.0));
    }

    #[test]
    fn it_stays_in_bounds_however_wild_and_slow() {
        let mut d = Dance { amount: 1.0, ..Default::default() };
        for i in 0..2000 {
            d.hear(&std::array::from_fn(|k| ((i * 7 + k * 13) % 11 / 10) as f32), 1.0 / 60.0);
            d.go(if i % 5 == 0 { 0.1 } else { 0.016 });
            assert!((0..=50).all(|k| (-0.13..=MOST + 0.01).contains(&d.at(k as f32 / 50.0))));
        }
    }

    #[test]
    fn it_settles_when_it_gets_quiet() {
        let mut d = after(4.1, drum);
        for _ in 0..180 {
            d.hear(&[0.0; BARS], 1.0 / 60.0);
            d.go(1.0 / 60.0);
        }
        assert!(d.at(0.5).abs() < 0.02 && d.glow < 0.01, "{}", d.at(0.5));
    }
}

#[cfg(test)]
mod poking {
    use super::*;

    #[test]
    fn a_click_ripples_where_it_was() {
        let mut d = Dance::default();
        d.poke(0.25);
        assert!(d.poked && d.amount == 1.0);
        d.go(0.02);
        assert!(d.at(0.25) < -0.02 && d.at(0.9).abs() < 0.02);
    }
}
