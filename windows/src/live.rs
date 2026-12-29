//! What the dock tells about for a moment, on a drop of its own glass, and how that drop moves. The same as
//! Live.qml on Linux. Nothing in here asks Windows anything: it is told what is so, a few times a second.

use crate::canvas::Rect;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Nothing,
    Song,
    Volume,
    Note,
    Call,
    /// The words of the song, where the dock itself has no room for them
    Words,
    /// The whole player, after a click on the song
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Download,
    Timer,
    Headphones,
    /// Something to know about the dock
    Hint,
    /// How full, and whether it is being charged
    Battery(u8, bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Song,
    /// How loud, and whether it is muted
    Volume(f32, bool),
    Note(Sign, String, String),
}

impl Notice {
    fn kind(&self) -> Kind {
        match self {
            Self::Song => Kind::Song,
            Self::Volume(..) => Kind::Volume,
            Self::Note(..) => Kind::Note,
        }
    }
}

/// The latest thing to tell. A call stays under it for as long as it lasts.
#[derive(Default)]
pub struct Live {
    pub notice: Option<Notice>,
    until: Option<Instant>,
    time: Duration,
    /// To the whole player
    pub open: bool,
}

impl Live {
    /// Says whether it is the same kind again, so that the drop bounces instead of coming
    pub fn tell(&mut self, what: Notice, time: u64, now: Instant) -> bool {
        let again = self.notice.as_ref().is_some_and(|n| n.kind() == what.kind()) && what.kind() != Kind::Volume;
        self.time = Duration::from_millis(time);
        (self.notice, self.until) = (Some(what), Some(now + self.time));
        again
    }

    pub fn dismiss(&mut self) {
        (self.notice, self.until) = (None, None);
    }

    /// With the pointer on it, it stays
    pub fn go(&mut self, held: bool, now: Instant) {
        if self.until.is_some_and(|t| now >= t) {
            if held { self.until = Some(now + self.time) } else { self.dismiss() }
        }
    }

    pub fn kind(&self, calling: bool) -> Kind {
        match &self.notice {
            _ if self.open => Kind::Player,
            Some(n) => n.kind(),
            None if calling => Kind::Call,
            None => Kind::Nothing,
        }
    }
}

// ---- How it moves ----

/// Something that is pulled to where it should be, and swings past it a little
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub at: f32,
    pub speed: f32,
}

impl Spring {
    pub fn still(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    /// Says whether it moved. `near` is what can't be seen
    pub fn go(&mut self, to: f32, pull: f32, drag: f32, near: f32, time: f32) -> bool {
        if *self == Self::still(to) {
            return false;
        }
        let steps = (time / 0.004).ceil().max(1.0);
        let dt = time / steps;
        for _ in 0..steps as usize {
            self.speed += (pull * (to - self.at) - drag * self.speed) * dt;
            self.at += self.speed * dt;
        }
        if (to - self.at).abs() < near && self.speed.abs() < near * 12.0 {
            *self = Self::still(to);
        }
        true
    }
}

/// The drop, in pixels of a screen at 100%
pub struct Blob {
    /// The one shown, also while it goes back in
    pub kind: Kind,
    /// 0 inside the dock, 1 out
    pub rise: Spring,
    pub across: Spring,
    pub tall: Spring,
    /// Between it and the dock
    pub gap: Spring,
    /// How much of what is on it shows, after it has become something else
    pub fade: f32,
}

impl Default for Blob {
    fn default() -> Self {
        Self { kind: Kind::Nothing, rise: Spring::default(), across: Spring::default(), tall: Spring::default(), gap: Spring::still(GAP), fade: 0.0 }
    }
}

/// Between the dock and the drop, at rest. Near enough that they hang together.
pub const GAP: f32 = 9.0;
/// How far they pull at each other
const GOO: f32 = 30.0;

impl Blob {
    /// Says whether anything about it moved
    pub fn follow(&mut self, now: Kind, size: (f32, f32), gap: f32, time: f32) -> bool {
        let shown = now != Kind::Nothing;
        if !shown && !self.out() {
            self.rise = Spring::default();
            return false;
        }
        if shown && now != self.kind {
            (self.kind, self.fade) = (now, 0.0);
        }
        if !self.out() {
            (self.across, self.tall, self.gap) = (Spring::still(size.0), Spring::still(size.1), Spring::still(gap));
        }
        let mut moved = self.fade < 1.0;
        self.fade = (self.fade + time / 0.15).min(1.0);
        moved |= self.rise.go(shown as u8 as f32, 225.0, 18.75, 0.003, time);
        if !shown && self.rise.at <= 0.0 {
            self.rise = Spring::default(); // in the dock, where a swing back out of it would only be odd
        }
        if shown {
            moved |= self.across.go(size.0, 250.0, 22.5, 0.2, time);
            moved |= self.tall.go(size.1, 250.0, 22.5, 0.2, time);
        }
        moved | self.gap.go(gap, 250.0, 25.0, 0.2, time)
    }

    /// Something of it can be seen
    pub fn out(&self) -> bool {
        self.rise.at > 0.01
    }

    pub fn bounce(&mut self) {
        self.rise.speed += 2.4;
    }

    /// Once out it lets go of a dancing dock, whose waves would keep sticking to it and tearing off
    pub fn goo(&self, dancing: f32) -> f32 {
        GOO * ((self.rise.at * 2.0).min(1.0) * (1.0 - dancing * ((self.rise.at - 0.6) / 0.35).clamp(0.0, 1.0))).max(0.01)
    }

    /// How much what is on it can be seen
    pub fn ink(&self) -> f32 {
        ((self.rise.at - 0.55) / 0.35).clamp(0.0, 1.0) * self.fade
    }

    /// Where it is as the dock is laid out, with its edge up. `pill` is the dock, `from` where along the edge it
    /// should come out, and `lift` how high the edge itself is there while it dances
    pub fn place(&self, pill: &Rect, from: f32, sideways: bool, lift: impl Fn(f32) -> f32, s: f32) -> Option<Rect> {
        if !self.out() {
            return None;
        }
        let (across, tall) = (self.across.at * s, self.tall.at * s);
        let (w, h) = if sideways { (tall, across) } else { (across, tall) };
        let middle = if w + 28.0 * s > pill.w { pill.x + pill.w / 2.0 } else { from.min(pill.x + pill.w - 14.0 * s - w / 2.0).max(pill.x + 14.0 * s + w / 2.0) };
        let grown = (0.25 + 0.75 * self.rise.at).clamp(0.05, 1.12);
        let up = (pill.h / 2.0 + self.gap.at * s + lift((middle - pill.x) / pill.w).max(0.0) + h / 2.0) * self.rise.at.max(0.0);
        Some(Rect::new(middle - w * grown / 2.0, pill.y + pill.h / 2.0 - up - h * grown / 2.0, w * grown, h * grown))
    }
}

// ---- What there is to tell ----

/// Players change the title, the artist and the cover one by one, so a song has to stay for a moment
#[derive(Default)]
pub struct Songs {
    seen: Option<(String, Instant)>,
    told: String,
}

impl Songs {
    /// Says when there is another one. `song` is none while nothing plays
    pub fn next(&mut self, song: Option<String>, now: Instant) -> bool {
        let Some(song) = song else {
            self.seen = None;
            return false;
        };
        let since = match self.seen.take() {
            Some((s, t)) if s == song => t,
            _ => now,
        };
        let new = song != self.told && now - since >= Duration::from_millis(450);
        if new {
            self.told = song.clone();
        }
        self.seen = Some((song, since));
        new
    }
}

/// The volume when something else changes it
#[derive(Default)]
pub struct Loud {
    since: Option<Instant>,
    last: (i32, bool),
}

impl Loud {
    /// `now` is none while nobody looks. What it was by then is no news.
    pub fn next(&mut self, now: Option<(f32, bool)>, at: Instant) -> bool {
        let Some((loud, muted)) = now else {
            self.since = None;
            return false;
        };
        let new = ((loud * 100.0).round() as i32, muted);
        let long = at - *self.since.get_or_insert(at) > Duration::from_secs(1);
        std::mem::replace(&mut self.last, new) != new && long
    }
}

#[derive(Default)]
pub struct Charge(Option<(u8, bool)>);

impl Charge {
    /// How full it is and whether it is plugged in, or none without a battery
    pub fn next(&mut self, now: Option<(u8, bool)>) -> Option<Notice> {
        let (was, plugged) = std::mem::replace(&mut self.0, now)?;
        let (full, plugged_now) = now?;
        let sign = Sign::Battery(full, plugged_now);
        if plugged_now && !plugged {
            return Some(Notice::Note(sign, "Charging".into(), format!("{full}%")));
        }
        let low = !plugged_now && [20, 10, 5].iter().any(|n| was > *n && full <= *n);
        low.then(|| Notice::Note(sign, "Battery low".into(), format!("{full}% left")))
    }
}

/// What connects over Bluetooth
#[derive(Default)]
pub struct Arrivals(Option<Vec<String>>);

impl Arrivals {
    /// The names of all that is connected
    pub fn next(&mut self, now: &[String]) -> Option<String> {
        if self.0.as_deref() == Some(now) {
            return None;
        }
        let was = self.0.replace(now.to_vec())?;
        now.iter().find(|n| !was.contains(n)).cloned()
    }
}

/// How far each program is with what it shows on its button
#[derive(Default)]
pub struct Downloads(HashMap<String, f32>);

impl Downloads {
    /// Programs that show something, with how that goes, as in tray::Badge, and how far it is. Says which has come to
    /// the end of it.
    pub fn next(&mut self, now: &[(String, u32, f32)]) -> Option<String> {
        if self.0.is_empty() && now.is_empty() {
            return None;
        }
        let mut new: HashMap<String, f32> = HashMap::new();
        let mut wrong = Vec::new();
        for (program, state, part) in now {
            match state {
                // Paused is as far as it was
                2 | 8 => new.entry(program.clone()).and_modify(|p| *p = p.max(*part)).or_insert(*part),
                // Going on without saying how far
                1 => new.entry(program.clone()).or_insert(self.0.get(program).copied().unwrap_or(0.0)),
                4 => {
                    wrong.push(program);
                    continue;
                }
                _ => continue,
            };
        }
        let done = self.0.iter().find(|(p, far)| **far > 0.9 && !new.contains_key(*p) && !wrong.contains(p)).map(|d| d.0.clone());
        self.0 = new;
        done
    }
}

/// An app that listens to the microphone
#[derive(Default)]
pub struct Call {
    who: String,
    since: Option<Instant>,
}

impl Call {
    /// How many seconds it has lasted. Some only try the microphone for a moment.
    pub fn next(&mut self, who: Option<&str>, now: Instant) -> Option<u32> {
        let Some(who) = who else {
            self.since = None;
            return None;
        };
        if self.since.is_none() || self.who != who {
            (self.who, self.since) = (who.into(), Some(now));
        }
        let lasted = now - self.since?;
        (lasted >= Duration::from_millis(1500)).then_some(lasted.as_secs() as u32)
    }
}

/// Whether a program that listens is in a call, and not one that always does, such as those that clean up the sound of
/// a microphone. In lower case.
pub fn is_caller(program: &str) -> bool {
    let name = program.rsplit('\\').next().unwrap_or(program);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    const NOT: [&str; 20] = [
        "lowdock", "voicemeeter", "nvidia broadcast", "nvidia rtx voice", "nvcontainer", "krisp", "steelseries", "sonar", "wavelink", "elgato", "rtkaud", "audiodg", "svchost", "sndvol", "rainmeter", "equalizer",
        "voiceaccess", "speechruntime", "obs64", "obs32",
    ];
    !name.is_empty() && !NOT.iter().any(|n| name.starts_with(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn tells_for_a_while() {
        let (mut l, t) = (Live::default(), Instant::now());
        assert_eq!((l.kind(false), l.kind(true)), (Kind::Nothing, Kind::Call));
        assert!(!l.tell(Notice::Song, 4000, t));
        assert_eq!(l.kind(true), Kind::Song);
        assert!(l.tell(Notice::Song, 4000, t) && !l.tell(Notice::Volume(0.5, false), 1500, t) && !l.tell(Notice::Volume(0.6, false), 1500, t));
        l.go(false, t + ms(1400));
        assert_eq!(l.kind(false), Kind::Volume);
        l.go(true, t + ms(1600)); // the pointer is on it
        l.go(false, t + ms(3000));
        assert_eq!(l.kind(false), Kind::Volume);
        l.go(false, t + ms(3200));
        assert_eq!(l.kind(true), Kind::Call);
        l.open = true;
        assert_eq!(l.kind(false), Kind::Player);
    }

    #[test]
    fn the_drop_comes_swings_and_goes() {
        let mut b = Blob::default();
        assert!(!b.follow(Kind::Nothing, (0.0, 0.0), GAP, 0.016));
        let mut most: f32 = 0.0;
        let mut frames = 0;
        while b.follow(Kind::Song, (200.0, 54.0), GAP, 0.016) {
            most = most.max(b.rise.at);
            frames += 1;
            assert!(frames < 120, "never rests: {:?}", b.rise);
        }
        assert!(most > 1.02 && most < 1.2, "{most}");
        assert_eq!((b.rise.at, b.across.at, b.ink()), (1.0, 200.0, 1.0));
        // Another kind grows into its size, and shows again bit by bit
        assert!(b.follow(Kind::Player, (338.0, 108.0), GAP, 0.016));
        assert!(b.across.at < 338.0 && b.ink() < 0.2);
        b.bounce();
        frames = 0;
        while b.follow(Kind::Nothing, (0.0, 0.0), GAP, 0.016) {
            assert_eq!(b.kind, Kind::Player); // still, while it goes
            frames += 1;
            assert!(frames < 120, "never goes: {:?}", b.rise);
        }
        assert!(!b.out());
        // However slow the computer is
        for _ in 0..200 {
            b.follow(Kind::Song, (200.0, 54.0), GAP, 0.1);
            assert!(b.rise.at.abs() < 2.0 && b.across.at.abs() < 600.0);
        }
        assert_eq!(b.rise.at, 1.0);
    }

    #[test]
    fn the_drop_keeps_over_the_dock() {
        let mut b = Blob::default();
        let pill = Rect::new(300.0, 700.0, 500.0, 76.0);
        assert!(b.place(&pill, 400.0, false, |_| 0.0, 1.0).is_none());
        while b.follow(Kind::Song, (200.0, 54.0), GAP, 0.016) {}
        assert_eq!(b.place(&pill, 550.0, false, |_| 0.0, 1.0), Some(Rect::new(450.0, 637.0, 200.0, 54.0)));
        assert_eq!(b.place(&pill, 310.0, false, |_| 20.0, 1.0), Some(Rect::new(314.0, 617.0, 200.0, 54.0)));
        // At a side, it is as wide as ever on the screen
        assert_eq!(b.place(&pill, 550.0, true, |_| 0.0, 1.0), Some(Rect::new(523.0, 491.0, 54.0, 200.0)));
        // Too wide for the dock, it is in the middle
        assert_eq!(b.place(&Rect::new(300.0, 700.0, 150.0, 76.0), 320.0, false, |_| 0.0, 1.0).unwrap().x, 275.0);
    }

    #[test]
    fn a_song_once_it_has_settled() {
        let (mut s, t) = (Songs::default(), Instant::now());
        let song = |n: &str| Some(n.to_string());
        assert!(!s.next(song("a"), t) && !s.next(song("a"), t + ms(250)) && s.next(song("a"), t + ms(500)));
        assert!(!s.next(song("a"), t + ms(5000)));
        // Paused and played again it is still the same
        assert!(!s.next(None, t + ms(6000)) && !s.next(song("a"), t + ms(7000)) && !s.next(song("a"), t + ms(8000)));
        assert!(!s.next(song("b"), t + ms(9000)) && !s.next(song("b by c"), t + ms(9300)) && !s.next(song("b by c"), t + ms(9600)));
        assert!(s.next(song("b by c"), t + ms(9800)));
    }

    #[test]
    fn the_volume_when_it_changes() {
        let (mut l, t) = (Loud::default(), Instant::now());
        assert!(!l.next(Some((0.5, false)), t) && !l.next(Some((0.3, false)), t + ms(300))); // still finding out
        assert!(!l.next(Some((0.3, false)), t + ms(2000)) && l.next(Some((0.4, false)), t + ms(2100)) && l.next(Some((0.4, true)), t + ms(2200)));
        assert!(!l.next(None, t + ms(2300)) && !l.next(Some((0.9, false)), t + ms(9000)));
    }

    #[test]
    fn a_battery_that_runs_low_or_is_charged() {
        let mut c = Charge::default();
        let title = |n: Option<Notice>| if let Some(Notice::Note(_, a, b)) = n { format!("{a} {b}") } else { String::new() };
        assert_eq!(title(c.next(Some((15, false)))), "");
        assert_eq!(title(c.next(Some((15, true)))), "Charging 15%");
        assert_eq!(title(c.next(Some((22, true)))), "");
        assert_eq!(title(c.next(Some((22, false)))), "");
        assert_eq!(title(c.next(Some((19, false)))), "Battery low 19% left"); // 20 was gone before it was looked at
        assert_eq!(title(c.next(Some((18, false)))), "");
        assert_eq!(title(c.next(Some((10, false)))), "Battery low 10% left");
        assert_eq!(title(c.next(None)), "");
        assert_eq!(title(c.next(Some((5, false)))), "");
    }

    #[test]
    fn headphones_that_connect() {
        let mut a = Arrivals::default();
        let all = |n: &[&str]| n.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(a.next(&all(&["Mouse"])), None); // there already
        assert_eq!(a.next(&all(&["Mouse", "Buds"])), Some("Buds".into()));
        assert_eq!(a.next(&all(&["Mouse", "Buds"])), None);
        assert_eq!(a.next(&all(&["Mouse"])), None);
        assert_eq!(a.next(&all(&["Buds", "Mouse"])), Some("Buds".into()));
    }

    #[test]
    fn a_download_that_ends() {
        let mut d = Downloads::default();
        let one = |state, part| vec![("firefox".to_string(), state, part)];
        assert_eq!(d.next(&one(2, 0.5)), None);
        assert_eq!(d.next(&[]), None); // cancelled
        assert_eq!(d.next(&one(2, 0.95)), None);
        assert_eq!(d.next(&one(8, 0.95)), None); // paused
        assert_eq!(d.next(&[]), Some("firefox".into()));
        assert_eq!(d.next(&[]), None);
        // Gone wrong isn't finished, and with two windows both have to be
        d.next(&one(2, 0.97));
        assert_eq!(d.next(&one(4, 0.97)), None);
        assert_eq!(d.next(&[]), None);
        d.next(&[one(2, 0.99), one(2, 0.2)].concat());
        assert_eq!(d.next(&one(2, 0.3)), None);
        assert_eq!(d.next(&[]), None);
    }

    #[test]
    fn a_call_that_lasts() {
        let (mut c, t) = (Call::default(), Instant::now());
        assert_eq!((c.next(Some("a"), t), c.next(None, t + ms(900)), c.next(Some("a"), t + ms(1000))), (None, None, None));
        assert_eq!((c.next(Some("a"), t + ms(2000)), c.next(Some("a"), t + ms(62_500))), (None, Some(61)));
        assert_eq!(c.next(Some("b"), t + ms(63_000)), None);
        assert!(is_caller("c:\\apps\\discord\\discord.exe") && is_caller("chrome.exe"));
        assert!(!is_caller("c:\\x\\voicemeeterpro.exe") && !is_caller("c:\\x\\nvidia broadcast.exe") && !is_caller(""));
    }
}
