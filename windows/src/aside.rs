//! What Windows can take long to say, asked beside the dock, which would stand still for as long. It goes through
//! everything in the Recycle Bin to say whether there is anything, and the settings can be on a company's network.

use crate::{config, desktop};
use std::{
    sync::{
        Mutex, Once, OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

static BIN_FULL: AtomicBool = AtomicBool::new(false);
static BIN_CHANGED: AtomicBool = AtomicBool::new(false);
static FILES: Mutex<Option<[String; 2]>> = Mutex::new(None);
static THREAD: OnceLock<Thread> = OnceLock::new();

static RESTING: AtomicBool = AtomicBool::new(false);

/// During a game that fills the screen, nobody needs to know any of this
pub fn rest(yes: bool) {
    RESTING.store(yes, Ordering::Relaxed);
    if !yes && let Some(t) = THREAD.get() {
        t.unpark();
    }
}

pub fn resting() -> bool {
    RESTING.load(Ordering::Relaxed)
}

fn start() {
    static START: Once = Once::new();
    START.call_once(|| {
        let t = thread::spawn(|| {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let mut next = Instant::now();
            loop {
                if BIN_CHANGED.swap(false, Ordering::Relaxed) || Instant::now() >= next {
                    let since = Instant::now();
                    BIN_FULL.store(desktop::bin_count() > 0, Ordering::Relaxed);
                    next = Instant::now() + pause(since.elapsed());
                }
                let read = |name: &str| std::fs::read_to_string(desktop::config_dir().join(name)).unwrap_or_default();
                let files = [read(config::FILE), read(config::COLOURS)];
                *FILES.lock().unwrap() = Some(files);
                thread::park_timeout(Duration::from_secs(if resting() { 30 } else { 1 }));
            }
        });
        let _ = THREAD.set(t.thread().clone());
    });
}

/// How long to leave the bin alone after it took this long: a full one takes more, and is as full a minute later
fn pause(took: Duration) -> Duration {
    (took * 100).clamp(Duration::from_secs(3), Duration::from_secs(120))
}

/// Whether there is something in the Recycle Bin, as of a moment ago
pub fn bin_full() -> bool {
    start();
    BIN_FULL.load(Ordering::Relaxed)
}

/// Empties it, which takes as long as there is much in it
pub fn empty_bin() {
    thread::spawn(|| {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        desktop::empty_bin();
        BIN_CHANGED.store(true, Ordering::Relaxed);
        if let Some(t) = THREAD.get() {
            t.unpark();
        }
    });
}

/// What the settings and the colours beside them hold, once each time they were read
pub fn files() -> Option<[String; 2]> {
    start();
    FILES.try_lock().ok()?.take()
}

/// How long to leave the glass as it is after so many pictures in a row that didn't work out, or one that took this long
pub fn glass_wait(misses: u32, took: Duration) -> Duration {
    (Duration::from_millis(300) * (1 << misses.saturating_sub(1).min(7))).max(took * 8)
}

/// Writes down in the log what the dock had to wait for, as that is all there is to tell why it was slow for someone
pub fn tell_slow(what: &str, since: Instant) {
    static TOLD: AtomicU32 = AtomicU32::new(0);
    let took = since.elapsed().as_millis();
    if took < 250 || TOLD.fetch_add(1, Ordering::Relaxed) >= 100 {
        return;
    }
    let line = format!("slow: {what} took {took} ms\r\n");
    thread::spawn(move || {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(desktop::config_dir().join("log.txt")) {
            let _ = f.write_all(line.as_bytes());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_glass_that_does_not_work_alone_for_longer() {
        let ms = Duration::from_millis;
        assert_eq!([0, 1, 2, 5, 90].map(|n| glass_wait(n, ms(20))), [300, 300, 600, 4800, 38400].map(ms));
        assert_eq!(glass_wait(0, ms(500)), ms(4000));
    }

    #[test]
    fn leaves_a_full_bin_alone_for_longer() {
        assert_eq!(pause(Duration::from_millis(2)), Duration::from_secs(3));
        assert_eq!(pause(Duration::from_millis(500)), Duration::from_secs(50));
        assert_eq!(pause(Duration::from_secs(9)), Duration::from_secs(120));
    }
}
