//! The words of the song on the dock itself, lit up one by one as they are sung, as on Linux: on an end of it that is
//! longer for as long as the song is, on both, or on a drop above it.

use super::*;
use crate::{config::Theme, lyrics::Line, view::Side};

#[derive(Default)]
pub struct Sung {
    /// How far the ends are out, 0 to 1
    pub wing: f32,
    /// When there were words last, so that it doesn't close between two songs
    seen: Option<Instant>,
    /// Which line and how many words of it, as last drawn
    at: (Option<usize>, usize),
    /// Since when it is that line
    since: Option<Instant>,
    before: String,
    now: String,
    next: String,
    /// It isn't where it should be yet
    pub moving: bool,
}

/// Seconds until a new line is in its place
const TURN: f32 = 0.38;
const NOTE: &str = "\u{266a}";

impl Sung {
    /// The line and word for `time` in the song, and whether what it shows changed. `now` is when a new line
    /// started, for its turn into place.
    pub fn set(&mut self, lines: &[Line], i: Option<usize>, time: f32, now: Instant) -> bool {
        let at = (i, i.map_or(0, |i| begun(lines, i, time)));
        let text = |i: Option<usize>| i.map(|i| lines.get(i).map_or("", |l| if l.1.is_empty() { NOTE } else { &l.1 }).to_string());
        let line = text(i).unwrap_or(NOTE.into());
        let next = text(Some(i.map_or(0, |i| i + 1))).unwrap_or_default();
        let mut changed = false;
        if at.0 != self.at.0 || line != self.now {
            self.before = std::mem::replace(&mut self.now, line);
            self.since = Some(now);
            changed = true;
        }
        if next != self.next || at != self.at {
            (self.next, self.at) = (next, at);
            changed = true;
        }
        changed
    }

    pub fn hash_state<H: std::hash::Hasher>(&self, h: &mut H) {
        use std::hash::Hash;
        (&self.now, &self.next, &self.before, self.at).hash(h);
    }

    /// A new line is still moving into its place
    pub fn turning(&self) -> bool {
        self.since.is_some_and(|t| t.elapsed().as_secs_f32() < TURN)
    }

    /// Clears the turn once it has reached its place, and says whether it did
    pub fn turned(&mut self) -> bool {
        let done = self.since.is_some_and(|t| t.elapsed().as_secs_f32() >= TURN);
        if done {
            self.since = None;
        }
        done
    }
}

/// How many words of a line have begun. Nobody says when each does, so a long one gets more of the time.
pub fn begun(lines: &[Line], i: usize, time: f32) -> usize {
    let (from, text) = (lines[i].0, &lines[i].1);
    let all = text.chars().count() as f32 + 1.0;
    let long = (lines.get(i + 1).map_or(from + 5.0, |l| l.0) - from - 0.15).min(all / 13.0 + 0.3).max(0.0);
    let mut before = 0.0;
    text.split(' ')
        .take_while(|w| {
            let at = from + long * before / all;
            before += w.chars().count() as f32 + 1.0;
            at <= time
        })
        .count()
}

impl Dock {
    /// How long an end can get, in pixels. None on the sides of the screen, or without enough room
    fn wing_room(&self) -> f32 {
        let (s, side) = (self.scale, self.config.lyrics_side.as_str());
        if self.sideways() || !matches!(side, "left" | "right" | "both") {
            return 0.0;
        }
        let (left, row) = (self.row_left() - self.pad(), self.row() + self.pad() * 2.0);
        let mut room = (if side == "both" { 290.0 } else { 330.0 } * s).min(left - 16.0 * s);
        let bar = self.status.bar();
        if side != "left" && self.status.shown && bar.w > 1.0 {
            room = room.min(bar.x - self.at.x as f32 - left - row - 24.0 * s);
        }
        if room >= 150.0 * s { room } else { 0.0 }
    }

    /// How much longer the dock is now, on the left and on the right
    pub fn wings(&self) -> (f32, f32) {
        if self.sung.wing <= 0.0 {
            return (0.0, 0.0);
        }
        let long = self.wing_room() * (1.0 - (1.0 - self.sung.wing).powi(3));
        (if self.config.lyrics_side == "right" { 0.0 } else { long }, if self.config.lyrics_side == "left" { 0.0 } else { long })
    }

    /// Where the dock is with those, as it is laid out
    pub fn stretched(&self) -> Rect {
        let (r, (left, right)) = (self.resting(), self.wings());
        Rect::new(r.x - left, r.y, r.w + left + right, r.h)
    }

    pub fn on_wing(&self) -> bool {
        let (x, r) = (self.laid(self.pointer).0, self.resting());
        self.sung.wing > 0.5 && (x < r.x || x > r.x + r.w)
    }

    /// The words are to be on the drop
    pub fn words_above(&self) -> bool {
        self.sung.wing <= 0.0 && self.sung.seen.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) && self.wing_room() <= 0.0
    }

    /// Each frame. Without a song that is sung it only finds out that there is none.
    pub fn follow_words(&mut self, step: f32) {
        let song = if self.config.lyrics && self.config.lyrics_drop && self.open { self.playing().filter(|p| p.playing) } else { None };
        let words = song.as_ref().and_then(|p| {
            self.lyrics.want(p);
            self.words_now(p)
        });
        let now = Instant::now();
        if let (Some((lines, i)), Some(p)) = (&words, &song) {
            self.sung.seen = Some(now);
            let at = (*i, i.map_or(0, |i| begun(lines, i, p.now() + 0.12)));
            let text = |i: Option<usize>| i.map(|i| lines.get(i).map_or("", |l| if l.1.is_empty() { NOTE } else { &l.1 }).to_string());
            let line = text(*i).unwrap_or(NOTE.into());
            let next = text(Some(i.map_or(0, |i| i + 1))).unwrap_or_default();
            if at.0 != self.sung.at.0 || line != self.sung.now {
                self.sung.before = std::mem::replace(&mut self.sung.now, line);
                self.sung.since = Some(now);
                self.dirty = true;
            }
            if next != self.sung.next || at != self.sung.at {
                (self.sung.next, self.sung.at) = (next, at);
                self.dirty = true;
            }
        }
        let on = self.open && self.sung.seen.is_some_and(|t| t.elapsed() < Duration::from_millis(if self.config.lyrics && self.config.lyrics_drop { 2500 } else { 0 }));
        let to = if on && self.wing_room() > 0.0 { 1.0 } else { 0.0 };
        let was = self.sung.wing;
        self.sung.wing = if self.effects.light { to } else if to > was { (was + step / 0.42).min(to) } else { (was - step / 0.42).max(to) };
        let turning = self.sung.since.is_some_and(|t| t.elapsed().as_secs_f32() < TURN + 0.05);
        if !turning {
            self.sung.since = None;
        }
        self.sung.moving = turning && on || self.sung.wing != to;
        self.dirty |= self.sung.moving || was != self.sung.wing;
        if !on && was <= 0.0 && !self.sung.now.is_empty() {
            self.sung = Sung::default();
        }
    }

    /// How large the drop with the words would like to be, on a screen at 100%
    pub fn words_size(&mut self) -> (f32, f32) {
        let s = self.scale;
        let (now, next) = (self.sung.now.clone(), self.sung.next.clone());
        let one = self.words.get(&now, 15.0 * s, 600).w as f32 / s;
        let two = self.words.get(&next, 12.0 * s, 400).w as f32 / s;
        (one.max(two).clamp(136.0, 340.0) + 44.0, if one > 340.0 { 76.0 } else { 58.0 })
    }

    pub fn draw_wings(&mut self, c: &mut Canvas, pill: &Rect, t: &Theme) {
        let (left, right) = self.wings();
        let s = self.scale;
        let k = ((self.sung.wing - 0.6) / 0.4).clamp(0.0, 1.0);
        let room = self.wing_room();
        let both = self.config.lyrics_side == "both";
        for (long, x, line) in [(left, pill.x, pill.x + left), (right, pill.x + pill.w - right, pill.x + pill.w - right)] {
            if long <= 0.0 {
                continue;
            }
            let later = x > pill.x;
            let from = if later { x + 14.0 * s } else { x + long - room + 18.0 * s };
            let r = Rect::new(from, pill.y, room - 32.0 * s, pill.h);
            match (both, later) {
                (false, _) => self.draw_words(c, r, true, false, k, t),
                (true, false) => self.draw_words(c, r, false, false, k, t),
                (true, true) => self.draw_words(c, r, false, true, k, t),
            }
            let h = pill.h * 0.42;
            c.round(Rect::new(line.round(), pill.y + (pill.h - h) / 2.0, s.max(1.0).round(), h), 0.0, t.text.alpha(0.16 * k));
        }
    }

    /// The line of now, with the next one below it if `more`, or only the next one if `later`. `k` is how much of
    /// it all can be seen.
    pub fn draw_words(&mut self, c: &mut Canvas, r: Rect, more: bool, later: bool, k: f32, t: &Theme) {
        if k <= 0.0 {
            return;
        }
        let s = self.scale;
        let turn = self.sung.since.map_or(1.0, |t| (t.elapsed().as_secs_f32() / TURN).min(1.0));
        let turn = if self.effects.light { 1.0 } else { 1.0 - (1.0 - turn).powi(3) };
        let below = if more && !self.sung.next.is_empty() { 20.0 * s } else { 0.0 };
        let (mid, middle) = (r.y + (r.h - below) / 2.0, r.x + r.w / 2.0);
        let now = if later { self.sung.next.clone() } else { self.sung.now.clone() };
        if turn < 0.5 && !later {
            let before = self.sung.before.clone();
            self.lit(c, &before, usize::MAX, (middle, mid - 14.0 * s * turn), r.w, k * (1.0 - turn * 2.0), t);
        }
        let (word, k_now) = if later { (0, k * turn) } else { (self.sung.at.1, k * if more { 0.4 + 0.6 * turn } else { turn }) };
        self.lit(c, &now, if now == NOTE { usize::MAX } else { word }, (middle, mid + 14.0 * s * (1.0 - turn)), r.w, k_now, t);
        if below > 0.0 {
            let next = self.sung.next.clone();
            self.say(c, &next, middle, r.y + r.h - below / 2.0 - 3.0 * s, 12.0, 400, t.text.alpha(0.5 * k * (turn * 2.0 - 1.0).max(0.0)), r.w, Side::Middle);
        }
    }

    /// A line on one or two rows, with its first `word` words lit
    #[allow(clippy::too_many_arguments)]
    fn lit(&mut self, c: &mut Canvas, text: &str, word: usize, (middle, mid): (f32, f32), most: f32, k: f32, t: &Theme) {
        let s = self.scale;
        let mut rows: Vec<Vec<(&str, f32)>> = Vec::new();
        let mut size = 15.0;
        // Smaller before it is cut short
        for z in [15.0, 13.0, 12.0, 11.0] {
            size = z;
            let gap = z * s * 0.27;
            rows = vec![Vec::new()];
            let mut x = 0.0;
            for w in text.split(' ') {
                let wide = self.words.get(w, z * s, 600).w as f32;
                if x > 0.0 && x + gap + wide > most {
                    rows.push(Vec::new());
                    x = 0.0;
                }
                x += if x > 0.0 { gap } else { 0.0 } + wide;
                rows.last_mut().unwrap().push((w, wide));
            }
            if rows.len() <= 2 {
                break;
            }
        }
        rows.truncate(2);
        let (gap, tall) = (size * s * 0.27, size * s * 1.22);
        let mut n = 0;
        let count = rows.len() as f32;
        for (i, row) in rows.iter().enumerate() {
            let wide = row.iter().map(|w| w.1).sum::<f32>() + gap * (row.len() as f32 - 1.0);
            let mut x = middle - wide / 2.0;
            for (w, wide) in row {
                n += 1;
                let colour = if n > word { t.text.alpha(0.55 * k) } else if n == word { t.accent.alpha(k) } else { t.text.alpha(k) };
                let ink = self.words.get(w, size * s, 600);
                c.ink(&ink, x, mid + (i as f32 - (count - 1.0) / 2.0) * tall - ink.h as f32 / 2.0, colour);
                x += wide + gap;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_the_words_in_time() {
        let l = crate::lyrics::read("[00:10.00]one two three\n[00:20.00]\n[00:30.00]four five");
        assert_eq!([9.0, 10.0, 10.5, 11.0, 12.0].map(|t| begun(&l, 0, t)), [0, 1, 2, 3, 3]);
        assert_eq!(begun(&l, 1, 25.0), 1);
        assert_eq!(begun(&l, 2, 99.0), 2);
        // All of them by the time of the next line, however little there is
        let l = crate::lyrics::read("[00:01.00]a b c d e f\n[00:01.10]g");
        assert_eq!(begun(&l, 0, 1.1), 6);
    }

    #[test]
    fn a_window_gets_the_line_that_is_sung() {
        let l = crate::lyrics::read("[00:10.00]one two three\n[00:20.00]four");
        let (mut s, now) = (Sung::default(), Instant::now());
        assert!(s.set(&l, Some(0), 10.5, now));
        assert_eq!((s.now.as_str(), s.next.as_str(), s.at), ("one two three", "four", (Some(0), begun(&l, 0, 10.5))));
        assert!(!s.set(&l, Some(0), 10.6, now));
        assert!(s.set(&l, Some(1), 20.0, now));
        assert_eq!((s.now.as_str(), s.next.as_str(), s.at.0), ("four", "", Some(1)));
        assert!(s.turning());
    }
}
