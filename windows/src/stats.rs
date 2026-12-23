//! How busy the processor and memory are, read from Windows every two seconds while the dock is on screen.

pub struct Stats {
    pub processor: i32, // per cent, or -1 if not known yet
    pub memory: u64,
    pub memory_all: u64,
    /// The last of the processor readings, oldest first
    pub past: Vec<i32>,
    #[cfg(windows)]
    ticks: Option<(u64, u64)>, // idle and total, as last read
}

pub const PAST: usize = 40;

impl Default for Stats {
    fn default() -> Self {
        Self { processor: -1, memory: 0, memory_all: 0, past: Vec::new(), #[cfg(windows)] ticks: None }
    }
}

impl Stats {
    /// Nothing is read while the dock isn't there, so the next look starts again
    #[cfg(windows)]
    pub fn forget(&mut self) {
        self.ticks = None;
        self.processor = -1;
    }

    pub fn memory_part(&self) -> f32 {
        if self.memory_all == 0 { 0.0 } else { self.memory as f32 / self.memory_all as f32 }
    }

    pub fn summary(&self) -> String {
        let memory = format!("memory {}%", (self.memory_part() * 100.0).round());
        if self.processor < 0 { memory } else { format!("Processor {}%, {memory}", self.processor) }
    }

    /// Bytes as KB, MB or GB, as the Linux one writes them
    pub fn size(n: u64) -> String {
        let n = n as f64;
        for (unit, name) in [(1024.0 * 1024.0 * 1024.0, "GB"), (1024.0 * 1024.0, "MB")] {
            if n >= unit {
                let v = n / unit;
                return if v < 10.0 { format!("{v:.1} {name}") } else { format!("{v:.0} {name}") };
            }
        }
        format!("{:.0} KB", (n / 1024.0).max(0.0))
    }

    #[cfg(windows)]
    pub fn look(&mut self) -> bool {
        use windows::Win32::{
            Foundation::FILETIME,
            System::{SystemInformation::*, Threading::GetSystemTimes},
        };
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        unsafe {
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_err() {
                return false;
            }
        }
        let ticks = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        let (i, total) = (ticks(idle), ticks(kernel) + ticks(user));
        let mut changed = false;
        if let Some((was_idle, was_total)) = self.ticks {
            let dt = total.saturating_sub(was_total);
            let di = i.saturating_sub(was_idle);
            if dt > 0 {
                let percent = (((dt.saturating_sub(di)) as f64 / dt as f64) * 100.0).round().clamp(0.0, 100.0) as i32;
                if percent != self.processor {
                    self.processor = percent;
                    changed = true;
                }
                if self.past.last() != Some(&percent) {
                    self.past.push(percent);
                    if self.past.len() > PAST {
                        let extra = self.past.len() - PAST;
                        self.past.drain(..extra);
                    }
                    changed = true;
                }
            }
        }
        self.ticks = Some((i, total));
        let mut mem = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() {
            let (used, all) = (mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys), mem.ullTotalPhys);
            if (used, all) != (self.memory, self.memory_all) {
                (self.memory, self.memory_all) = (used, all);
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_it_read_as_the_linux_one_does() {
        assert_eq!(Stats::size(0), "0 KB");
        assert_eq!(Stats::size(1023), "1 KB");
        assert_eq!(Stats::size(1536 * 1024), "1.5 MB");
        assert_eq!(Stats::size(12 * 1024 * 1024), "12 MB");
        assert_eq!(Stats::size(3 * 1024 * 1024 * 1024), "3.0 GB");
        let mut s = Stats::default();
        assert_eq!(s.summary(), "memory 0%");
        (s.processor, s.memory, s.memory_all) = (42, 512, 1024);
        assert_eq!(s.summary(), "Processor 42%, memory 50%");
        assert_eq!(s.memory_part(), 0.5);
    }
}
