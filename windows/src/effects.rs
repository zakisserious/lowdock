//! How much there is to see: all of it, or lightly, for a computer that would struggle with that. Lightly is
//! without bent glass, at 30 updates a second, without a glow, and with the docks on other screens standing still
//! while this one dances.

use std::time::{Duration, Instant};

/// Milliseconds a frame may take on average before that is too long, and what it has to be to try again
const LONG: f32 = 12.0;
const SHORT: f32 = 4.0;
/// How many of them in a row have to be too long; about two seconds
const MANY: u32 = 90;

/// How long drawing takes
pub struct Pace {
    average: f32,
    long: u32,
    since: Option<Instant>,
    /// Longer each time, so that it doesn't go back and forth
    wait: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self { average: 0.0, long: 0, since: None, wait: Duration::from_secs(300) }
    }
}

impl Pace {
    pub fn took(&mut self, time: Duration, now: Instant) {
        // One that had to wait for something else doesn't count for much
        self.average += (time.as_secs_f32().min(0.1) * 1000.0 - self.average) * 0.05;
        match self.since {
            None => {
                self.long = if self.average > LONG { self.long + 1 } else { 0 };
                if self.long >= MANY {
                    (self.since, self.long) = (Some(now), 0);
                }
            }
            Some(t) if self.average < SHORT && now.duration_since(t) > self.wait => {
                self.since = None;
                self.wait = (self.wait * 2).min(Duration::from_secs(7200));
            }
            _ => {}
        }
    }

    pub fn slow(&self) -> bool {
        self.since.is_some()
    }
}

/// What there is to know about the computer beforehand
pub struct Computer {
    pub cores: usize,
    /// In gigabytes
    pub memory: f32,
    pub saver: bool,
    pub remote: bool,
    pub animations: bool,
}

impl Computer {
    /// Why it should be lightly here, if it should
    pub fn weak(&self) -> Option<&'static str> {
        if self.saver {
            Some("battery saver is on")
        } else if self.remote {
            Some("this is a remote session")
        } else if !self.animations {
            Some("animations are off in Windows")
        } else if self.cores <= 2 || self.memory < 3.5 || self.cores <= 4 && self.memory < 6.0 {
            Some("this computer has few cores or little memory")
        } else {
            None
        }
    }

    #[cfg(windows)]
    pub fn now() -> Self {
        use windows::Win32::{
            System::{
                Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
                SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            },
            UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW},
        };
        let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let mut power = SYSTEM_POWER_STATUS::default();
        let mut animations = 1i32;
        unsafe {
            let known = GlobalMemoryStatusEx(&mut memory).is_ok();
            let saver = GetSystemPowerStatus(&mut power).is_ok() && power.SystemStatusFlag == 1;
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut animations as *mut i32 as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            Self {
                cores: std::thread::available_parallelism().map_or(4, |n| n.get()),
                memory: if known { memory.ullTotalPhys as f32 / (1u64 << 30) as f32 } else { 8.0 },
                saver,
                remote: GetSystemMetrics(SM_REMOTESESSION) != 0,
                animations: animations != 0,
            }
        }
    }
}

#[derive(Default)]
pub struct Effects {
    pub light: bool,
    pub pace: Pace,
    weak: Option<&'static str>,
    asked: Option<Instant>,
    /// Why it is lightly, for the log
    pub why: Option<&'static str>,
}

impl Effects {
    /// Decides again, by the setting. Called a few times a second; Windows is only asked now and then, and not at
    /// all if there is nothing to find out. Says whether something else came out of it.
    pub fn look(&mut self, wanted: &str, now: Instant, ask: impl FnOnce() -> Computer) -> bool {
        self.why = match wanted {
            "full" => None,
            "light" => Some("that is the setting"),
            _ => {
                if self.asked.is_none_or(|t| now.duration_since(t) > Duration::from_secs(5)) {
                    self.weak = ask().weak();
                    self.asked = Some(now);
                }
                self.weak.or(self.pace.slow().then_some("drawing takes long"))
            }
        };
        std::mem::replace(&mut self.light, self.why.is_some()) != self.light
    }

    /// Milliseconds between two updates while something moves. Windows' timers go in steps of 15.6, so that these
    /// are 60 and 30 a second.
    /// Where a frame takes long, as on a very large screen, it only dances at 30: 60 is for what the pointer does.
    pub fn between(&self, only_dances: bool) -> u32 {
        if self.light || only_dances && self.pace.average > 3.0 { 30 } else { 15 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn good() -> Computer {
        Computer { cores: 8, memory: 16.0, saver: false, remote: false, animations: true }
    }

    #[test]
    fn knows_a_weak_computer() {
        assert!(good().weak().is_none());
        assert!(Computer { cores: 4, memory: 7.8, ..good() }.weak().is_none());
        for c in [
            Computer { cores: 2, ..good() },
            Computer { memory: 1.9, ..good() },
            Computer { cores: 4, memory: 3.9, ..good() },
            Computer { saver: true, ..good() },
            Computer { remote: true, ..good() },
            Computer { animations: false, ..good() },
        ] {
            assert!(c.weak().is_some());
        }
    }

    #[test]
    fn the_setting_decides() {
        let (mut e, now) = (Effects::default(), Instant::now());
        assert!(!e.look("full", now, || panic!("asked")) && !e.light && e.between(false) == 15);
        assert!(e.look("light", now, || panic!("asked")) && e.light && e.between(false) == 30);
        // Only what dances by itself slows down where frames take long
        let mut slow = Effects::default();
        (0..200).for_each(|_| slow.pace.took(Duration::from_millis(6), now));
        assert_eq!((slow.between(true), slow.between(false)), (30, 15));
        assert!(!e.look("light", now, || panic!("asked")));
        assert!(e.look("full", now, || panic!("asked")) && !e.light);
        assert!(e.look("auto", now, || Computer { saver: true, ..good() }) && e.light && e.why.is_some());
        // Not asked again right away
        e.look("auto", now + MS * 1000, || panic!("asked"));
        assert!(e.light);
        assert!(e.look("auto", now + MS * 6000, good) && !e.light && e.why.is_none());
    }

    #[test]
    fn steps_down_when_it_is_slow_for_a_while_and_not_back_and_forth() {
        let (mut e, mut now) = (Effects::default(), Instant::now());
        let mut go = |e: &mut Effects, frames: u32, took: u32| {
            for _ in 0..frames {
                now += MS * 16;
                e.pace.took(MS * took, now);
            }
            e.look("auto", now, good);
            e.light
        };
        assert!(!go(&mut e, 1000, 6));
        // A hiccup now and then
        for _ in 0..50 {
            assert!(!go(&mut e, 1, 400) && !go(&mut e, 40, 6));
        }
        assert!(!go(&mut e, 60, 25));
        assert!(!go(&mut e, 200, 6));
        assert!(go(&mut e, 200, 25));
        // Quicker now, but it has only just been slow
        assert!(go(&mut e, 1000, 2));
        // Not quick enough, for a long time
        assert!(go(&mut e, 40000, 8));
        assert!(!go(&mut e, 200, 2));
        // The next time it waits longer
        assert!(go(&mut e, 200, 25));
        assert!(go(&mut e, 25000, 2));
        assert!(!go(&mut e, 25000, 2));
    }
}
