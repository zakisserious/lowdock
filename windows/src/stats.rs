//! How busy the processor and memory are, and what the network sends and receives, read from
//! Windows every two seconds while the dock is on screen. The processor's temperature too, when
//! Windows tells it without administrator rights.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub processor: i32,
    pub down: f64,
    pub up: f64,
}

pub struct Stats {
    pub processor: i32, // per cent, or -1 if not known yet
    pub memory: u64,
    pub memory_all: u64,
    pub warmth: i32, // degrees Celsius, or 0 if not known
    pub down: f64, // bytes a second, or -1 if not known yet
    pub up: f64,
    /// The last of the readings, oldest first
    pub past: Vec<Sample>,
    #[cfg(windows)]
    ticks: Option<(u64, u64)>, // idle and total, as last read
    #[cfg(windows)]
    traffic: Option<(std::time::Instant, u64, u64)>, // when, received and sent octets
    #[cfg(windows)]
    thermals: Option<Thermals>,
    #[cfg(windows)]
    thermal_tried: bool,
}

pub const PAST: usize = 40;

#[cfg(windows)]
struct Thermals {
    query: windows::Win32::System::Performance::PDH_HQUERY,
    counter: windows::Win32::System::Performance::PDH_HCOUNTER,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            processor: -1,
            memory: 0,
            memory_all: 0,
            warmth: 0,
            down: -1.0,
            up: -1.0,
            past: Vec::new(),
            #[cfg(windows)]
            ticks: None,
            #[cfg(windows)]
            traffic: None,
            #[cfg(windows)]
            thermals: None,
            #[cfg(windows)]
            thermal_tried: false,
        }
    }
}

impl Drop for Stats {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(t) = self.thermals.take() {
            unsafe {
                windows::Win32::System::Performance::PdhCloseQuery(t.query);
            }
        }
    }
}

impl Stats {
    /// Nothing is read while the dock isn't there, so the next look starts again
    #[cfg(windows)]
    pub fn forget(&mut self) {
        self.ticks = None;
        self.processor = -1;
        self.traffic = None;
        self.down = -1.0;
        self.up = -1.0;
        self.warmth = 0;
        self.thermal_tried = false;
        if let Some(t) = self.thermals.take() {
            unsafe {
                windows::Win32::System::Performance::PdhCloseQuery(t.query);
            }
        }
    }

    fn rate(now: u64, was: u64, secs: f64) -> f64 {
        if secs <= 0.0 { 0.0 } else { now.saturating_sub(was) as f64 / secs }
    }

    pub fn memory_part(&self) -> f32 {
        if self.memory_all == 0 { 0.0 } else { self.memory as f32 / self.memory_all as f32 }
    }

    pub fn summary(&self) -> String {
        let memory = format!("memory {}%", (self.memory_part() * 100.0).round());
        let processor = if self.processor < 0 { memory } else { format!("Processor {}%, {memory}", self.processor) };
        if self.warmth > 0 { format!("{processor}, {}\u{b0}", self.warmth) } else { processor }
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
    fn traffic_now() -> Option<(u64, u64)> {
        use windows::Win32::{
            Foundation::NO_ERROR,
            NetworkManagement::IpHelper::*,
        };
        let mut table = std::ptr::null_mut();
        unsafe {
            if GetIfTable2(&mut table) != NO_ERROR || table.is_null() {
                return None;
            }
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            let (mut received, mut sent) = (0u64, 0u64);
            for r in rows {
                // Real adapters only: not loopback, and not tunnels that carry what goes through one of these too
                let hardware = r.InterfaceAndOperStatusFlags._bitfield & 1 == 1;
                if !hardware || r.Type == 24 || r.Type == 131 {
                    continue;
                }
                received = received.saturating_add(r.InOctets);
                sent = sent.saturating_add(r.OutOctets);
            }
            FreeMibTable(table as *const _);
            Some((received, sent))
        }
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
        if let Some((received, sent)) = Self::traffic_now() {
            let now = std::time::Instant::now();
            if let Some((was, was_in, was_out)) = self.traffic {
                let secs = now.duration_since(was).as_secs_f64();
                if secs > 0.0 {
                    let (down, up) = (Self::rate(received, was_in, secs), Self::rate(sent, was_out, secs));
                    if (down - self.down).abs() >= 1.0 || (up - self.up).abs() >= 1.0 {
                        (self.down, self.up) = (down, up);
                        changed = true;
                    }
                }
            }
            self.traffic = Some((now, received, sent));
        }
        if !self.thermal_tried {
            self.thermal_tried = true;
            self.thermals = Self::open_thermals();
        }
        if let Some(t) = &self.thermals {
            if let Some(c) = Self::read_thermals(t)
                && c != self.warmth
            {
                self.warmth = c;
                changed = true;
            }
        }
        if self.processor >= 0 {
            self.past.push(Sample { processor: self.processor, down: self.down, up: self.up });
            if self.past.len() > PAST {
                let extra = self.past.len() - PAST;
                self.past.drain(..extra);
            }
            changed = true;
        }
        changed
    }

    #[cfg(windows)]
    fn open_thermals() -> Option<Thermals> {
        use windows::{
            Win32::System::Performance::*,
            core::PCWSTR,
        };
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let path: Vec<u16> = "\\Thermal Zone Information(*)\\Temperature".encode_utf16().chain([0]).collect();
            let mut counter = PDH_HCOUNTER::default();
            if PdhAddEnglishCounterW(query, PCWSTR(path.as_ptr()), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            // Prime it, so that values are ready by the next look
            let _ = PdhCollectQueryData(query);
            Some(Thermals { query, counter })
        }
    }

    #[cfg(windows)]
    fn read_thermals(t: &Thermals) -> Option<i32> {
        use windows::Win32::System::Performance::*;
        unsafe {
            if PdhCollectQueryData(t.query) != 0 {
                return None;
            }
            let (mut size, mut count) = (0u32, 0u32);
            let more = PdhGetFormattedCounterArrayW(t.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if more != PDH_MORE_DATA || size == 0 || count == 0 {
                return None;
            }
            let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
            if PdhGetFormattedCounterArrayW(t.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W)) != 0 {
                return None;
            }
            let items = std::slice::from_raw_parts(buffer.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, count as usize);
            let mut hottest: Option<f64> = None;
            for item in items {
                if item.FmtValue.CStatus != PDH_CSTATUS_VALID_DATA {
                    continue;
                }
                let kelvin = item.FmtValue.Anonymous.doubleValue;
                // Only a real reading, not an empty zone's zero
                if kelvin.is_finite() && kelvin > 273.15 && kelvin < 450.0 {
                    hottest = Some(hottest.map_or(kelvin, |k| k.max(kelvin)));
                }
            }
            hottest.map(|k| (k - 273.15).round() as i32).filter(|c| *c > 0)
        }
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
        assert_eq!((s.down, s.up, s.warmth), (-1.0, -1.0, 0));
        assert_eq!(s.summary(), "memory 0%");
        (s.processor, s.memory, s.memory_all) = (42, 512, 1024);
        assert_eq!(s.summary(), "Processor 42%, memory 50%");
        assert_eq!(s.memory_part(), 0.5);
        s.warmth = 57;
        assert_eq!(s.summary(), "Processor 42%, memory 50%, 57\u{b0}");
        assert_eq!(Sample { processor: 1, down: 2.0, up: 3.0 }, Sample { processor: 1, down: 2.0, up: 3.0 });
        assert_eq!(Stats::rate(3000, 1000, 2.0), 1000.0);
        assert_eq!(Stats::rate(1000, 3000, 2.0), 0.0);
        assert_eq!(Stats::rate(1, 0, 0.0), 0.0);
    }
}
