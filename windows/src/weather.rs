//! The weather at a place chosen in the settings, from Open-Meteo. Only the chosen town is sent, and only
//! while the dock is on screen.

use serde::{Deserialize, Serialize};
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FoundPlace {
    pub place: Place,
    pub country: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub warmth: f32,
    pub code: i32,
    pub day: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hour {
    pub at: String,
    pub warmth: f32,
    pub code: i32,
    pub day: bool,
    pub wet: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: String,
    pub low: f32,
    pub high: f32,
    pub code: i32,
    pub wet: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Forecast {
    pub now: Option<Now>,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
    pub offset: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WeatherIcon {
    Clear,
    Night,
    Partly,
    Cloud,
    Fog,
    Rain,
    Snow,
    Storm,
}

const MOST_HOURS: usize = 200;
const MOST_DAYS: usize = 14;

pub fn forecast_address(latitude: f64, longitude: f64) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={latitude:.2}&longitude={longitude:.2}&current=temperature_2m,weather_code,is_day&hourly=temperature_2m,weather_code,is_day,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=7"
    )
}

/// Percent-encoded, as part of a geocoding address
fn escaped(s: &str) -> String {
    let one = |b: u8| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") };
    s.chars().take(120).collect::<String>().bytes().map(one).collect()
}

pub fn geocode_address(name: &str) -> String {
    format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=5&format=json&language=en", escaped(name.trim()))
}

/// What Open-Meteo answers for the weather, taken apart
pub fn read(json: &[u8]) -> Option<Forecast> {
    let all: serde_json::Value = serde_json::from_slice(json).ok()?;
    let current = all.get("current")?;
    let (warmth, code, day) = (current["temperature_2m"].as_f64()? as f32, current["weather_code"].as_i64()? as i32, current["is_day"].as_i64().unwrap_or(1) != 0);
    let mut out = Forecast { now: Some(Now { warmth, code, day }), offset: all["utc_offset_seconds"].as_i64().unwrap_or(0) as i32, ..Default::default() };
    if let Some(h) = all.get("hourly") {
        let time = h["time"].as_array();
        let temp = h["temperature_2m"].as_array();
        let code = h["weather_code"].as_array();
        let day = h["is_day"].as_array();
        let wet = h["precipitation_probability"].as_array();
        if let (Some(time), Some(temp), Some(code)) = (time, temp, code) {
            for i in 0..time.len().min(temp.len()).min(code.len()).min(MOST_HOURS) {
                let (Some(at), Some(w), Some(c)) = (time[i].as_str(), temp[i].as_f64(), code[i].as_i64()) else { continue };
                out.hours.push(Hour {
                    at: at.to_string(),
                    warmth: w as f32,
                    code: c as i32,
                    day: day.and_then(|a| a.get(i)).and_then(|v| v.as_i64()).unwrap_or(1) != 0,
                    wet: wet.and_then(|a| a.get(i)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                });
            }
        }
    }
    if let Some(d) = all.get("daily") {
        let time = d["time"].as_array();
        let low = d["temperature_2m_min"].as_array();
        let high = d["temperature_2m_max"].as_array();
        let code = d["weather_code"].as_array();
        let wet = d["precipitation_probability_max"].as_array();
        if let (Some(time), Some(low), Some(high), Some(code)) = (time, low, high, code) {
            for i in 0..time.len().min(low.len()).min(high.len()).min(code.len()).min(MOST_DAYS) {
                let (Some(date), Some(l), Some(h), Some(c)) = (time[i].as_str(), low[i].as_f64(), high[i].as_f64(), code[i].as_i64()) else { continue };
                out.days.push(Day {
                    date: date.to_string(),
                    low: l as f32,
                    high: h as f32,
                    code: c as i32,
                    wet: wet.and_then(|a| a.get(i)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                });
            }
        }
    }
    Some(out)
}

/// What Open-Meteo answers for a town's name, taken apart
pub fn read_places(json: &[u8]) -> Vec<FoundPlace> {
    let Ok(all) = serde_json::from_slice::<serde_json::Value>(json) else { return Vec::new() };
    let Some(results) = all["results"].as_array() else { return Vec::new() };
    results
        .iter()
        .filter_map(|r| {
            let name = r["name"].as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            let mut parts: Vec<&str> = Vec::new();
            for part in [Some(name), r["admin1"].as_str(), r["country"].as_str()] {
                if let Some(p) = part.map(str::trim).filter(|p| !p.is_empty())
                    && !parts.iter().any(|q| q.eq_ignore_ascii_case(p))
                {
                    parts.push(p);
                }
            }
            Some(FoundPlace {
                place: Place { name: parts.join(", "), latitude: r["latitude"].as_f64()?, longitude: r["longitude"].as_f64()? },
                country: r["country_code"].as_str().unwrap_or_default().to_string(),
            })
        })
        .take(5)
        .collect()
}

pub fn degrees(celsius: f32, fahrenheit: bool) -> String {
    let n = (if fahrenheit { celsius * 1.8 + 32.0 } else { celsius }).round() as i32;
    format!("{}\u{b0}", if n == 0 { 0 } else { n }).replace('-', "\u{2212}")
}

pub fn icon(code: i32, day: bool) -> WeatherIcon {
    if code <= 1 {
        if day { WeatherIcon::Clear } else { WeatherIcon::Night }
    } else if code == 2 {
        if day { WeatherIcon::Partly } else { WeatherIcon::Cloud }
    } else if code == 3 {
        WeatherIcon::Cloud
    } else if code <= 48 {
        WeatherIcon::Fog
    } else if code >= 95 {
        WeatherIcon::Storm
    } else if (71..=77).contains(&code) || code == 85 || code == 86 {
        WeatherIcon::Snow
    } else {
        WeatherIcon::Rain
    }
}

/// What to draw on the dock's glass: rain, snow, sunlight, or nothing for a dry cloud or night
pub fn sky(code: i32, day: bool) -> &'static str {
    if (71..=77).contains(&code) || code == 85 || code == 86 {
        "snow"
    } else if code >= 95 || (51..=67).contains(&code) || (80..=82).contains(&code) {
        "rain"
    } else if day && code <= 2 {
        "sun"
    } else {
        ""
    }
}

pub fn say(code: i32) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Cloudy",
        45 => "Fog",
        48 => "Freezing fog",
        51 => "Light drizzle",
        53 => "Drizzle",
        55 => "Heavy drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 => "Light snow",
        73 => "Snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80 => "Light showers",
        81 => "Showers",
        82 => "Heavy showers",
        85 => "Snow showers",
        86 => "Heavy snow showers",
        95 => "Thunderstorm",
        96 | 99 => "Thunderstorm with hail",
        _ => "Unknown",
    }
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Days since 1970 as year, month and day
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - (m <= 2) as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m as i64 - 3 } else { m as i64 + 9 };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn hour_key(unix: i64, offset: i32) -> String {
    let t = unix + offset as i64;
    let (y, m, d) = civil(t.div_euclid(86_400));
    let h = t.rem_euclid(86_400) / 3600;
    format!("{y:04}-{m:02}-{d:02}T{h:02}")
}

pub fn day_key(unix: i64, offset: i32) -> String {
    let t = unix + offset as i64;
    let (y, m, d) = civil(t.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn weekday_name(date: &str) -> &'static str {
    let mut parts = date.split('-');
    let (Some(y), Some(m), Some(d)) = (parts.next().and_then(|p| p.parse::<i64>().ok()), parts.next().and_then(|p| p.parse::<u32>().ok()), parts.next().and_then(|p| p.parse::<u32>().ok())) else { return "" };
    const NAMES: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    NAMES[days_from_civil(y, m, d).rem_euclid(7) as usize]
}

pub fn ahead_at(hours: &[Hour], unix: i64, offset: i32) -> Vec<Hour> {
    let key = hour_key(unix, offset);
    let first = hours.iter().position(|h| h.at.get(..key.len()).is_some_and(|p| p >= key.as_str())).unwrap_or(hours.len());
    hours[first..].iter().take(24).cloned().collect()
}

pub fn days_ahead_at(days: &[Day], unix: i64, offset: i32) -> Vec<Day> {
    let today = day_key(unix, offset);
    days.iter().filter(|d| d.date.as_str() >= today.as_str()).cloned().collect()
}

pub struct Weather {
    pub now: Option<Now>,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
    pub offset: i32,
    pub failed: bool,
    pub unreached: bool,
    pub asked: Option<Instant>,
    pub answered: Option<Instant>,
    pending: Option<Receiver<Result<Vec<u8>, bool>>>,
}

impl Default for Weather {
    fn default() -> Self {
        Self { now: None, hours: Vec::new(), days: Vec::new(), offset: 0, failed: false, unreached: false, asked: None, answered: None, pending: None }
    }
}

impl Weather {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn due(&self) -> bool {
        match self.asked {
            None => true,
            Some(t) => {
                let wait = if self.unreached { 5 * 60 } else if self.failed { 60 } else { 30 * 60 };
                t.elapsed() >= Duration::from_secs(wait)
            }
        }
    }

    pub fn forget(&mut self) {
        if self.now.is_some() || !self.hours.is_empty() || !self.days.is_empty() || self.failed || self.asked.is_some() || self.pending.is_some() {
            *self = Self::default();
        }
    }

    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else { return false };
        match rx.try_recv() {
            Ok(Ok(body)) => {
                self.pending = None;
                match read(&body) {
                    Some(f) => self.apply(f),
                    None => self.fail(false),
                }
                true
            }
            Ok(Err(unreached)) => {
                self.pending = None;
                self.fail(unreached);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                self.fail(false);
                true
            }
        }
    }

    fn apply(&mut self, f: Forecast) {
        self.now = f.now;
        self.hours = f.hours;
        self.days = f.days;
        self.offset = f.offset;
        self.failed = false;
        self.unreached = false;
        self.answered = Some(Instant::now());
    }

    fn fail(&mut self, unreached: bool) {
        self.failed = true;
        self.unreached = unreached;
    }

    pub fn ahead(&self) -> Vec<Hour> {
        ahead_at(&self.hours, unix_now(), self.offset)
    }

    pub fn days_ahead(&self) -> Vec<Day> {
        days_ahead_at(&self.days, unix_now(), self.offset)
    }
}

/// A town typed in the settings, looked up only when Enter is pressed
#[derive(Default)]
pub struct PlaceSearch {
    pub text: String,
    pub found: Vec<FoundPlace>,
    pub said: String,
    pending: Option<Receiver<Result<Vec<FoundPlace>, ()>>>,
}

impl PlaceSearch {
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// What was typed changed, so an answer on its way is of no use
    pub fn cancel(&mut self) {
        self.found.clear();
        self.said.clear();
        self.pending = None;
    }

    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else { return false };
        match rx.try_recv() {
            Ok(Ok(found)) => {
                self.pending = None;
                self.found = found;
                self.said = if self.found.is_empty() { "No town by that name".into() } else { String::new() };
                true
            }
            Ok(Err(())) => {
                self.pending = None;
                self.found.clear();
                self.said = "Open-Meteo couldn't be reached".into();
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                self.found.clear();
                self.said = "Open-Meteo couldn't be reached".into();
                true
            }
        }
    }
}

#[cfg(windows)]
pub use here::*;

#[cfg(windows)]
mod here {
    use super::*;
    use crate::sites::{self, Site};
    use std::{
        io::Write,
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    use std::sync::mpsc::channel;
    use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

    const MOST: usize = 1 << 20;

    /// Runs a copy of the program that ends right after. The error is whether it couldn't reach the network.
    fn run(args: &[&str]) -> Result<Vec<u8>, bool> {
        let Ok(exe) = std::env::current_exe() else { return Err(false) };
        let mut c = Command::new(exe);
        c.args(args).stdin(Stdio::null()).stderr(Stdio::null());
        let Ok(out) = c.creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).output() else { return Err(false) };
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(out.status.code() == Some(2))
        }
    }

    impl Weather {
        /// Starts looking, in a copy of the program that ends right after
        pub fn ask(&mut self, place: &Place) {
            if self.pending.is_some() {
                return;
            }
            self.asked = Some(Instant::now());
            self.failed = false;
            let (tx, rx) = channel();
            let (latitude, longitude) = (place.latitude, place.longitude);
            std::thread::spawn(move || {
                let (lat, lon) = (format!("{latitude:.2}"), format!("{longitude:.2}"));
                let _ = tx.send(run(&["weather", &lat, &lon]));
            });
            self.pending = Some(rx);
        }
    }

    impl PlaceSearch {
        /// What is typed goes to Open-Meteo when this is called, and not before
        pub fn ask(&mut self) {
            if self.pending.is_some() || self.text.trim().chars().count() < 2 {
                return;
            }
            self.found.clear();
            self.said = "Looking\u{2026}".into();
            let (tx, rx) = channel();
            let name = self.text.trim().to_string();
            std::thread::spawn(move || {
                let found = match run(&["geocode", &name]) {
                    Ok(body) => Ok(read_places(&body)),
                    Err(_) => Err(()),
                };
                let _ = tx.send(found);
            });
            self.pending = Some(rx);
        }
    }

    /// What the copy that asks does
    pub fn geocode(name: &str) -> bool {
        let Some(site) = Site::read(&geocode_address(name)) else { return false };
        let Ok((body, _)) = sites::get(&site, MOST) else { return false };
        let _ = std::io::stdout().write_all(&body);
        true
    }

    pub fn fetch(latitude: &str, longitude: &str) -> bool {
        let (Ok(lat), Ok(lon)) = (latitude.parse::<f64>(), longitude.parse::<f64>()) else { return false };
        let Some(site) = Site::read(&forecast_address(lat, lon)) else { return false };
        let Ok((body, _)) = sites::get(&site, MOST) else { return false };
        let _ = std::io::stdout().write_all(&body);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_forecast() {
        let json = br#"{"latitude":51.5,"utc_offset_seconds":3600,"current":{"temperature_2m":12.4,"weather_code":61,"is_day":1},
            "hourly":{"time":["2026-12-24T15:00","2026-12-24T16:00"],"temperature_2m":[12.4,11.0],"weather_code":[61,3],"is_day":[1,0],"precipitation_probability":[70,20]},
            "daily":{"time":["2026-12-24","2026-12-25"],"weather_code":[61,0],"temperature_2m_min":[5.0,3.0],"temperature_2m_max":[13.0,15.0],"precipitation_probability_max":[80,10]}}"#;
        let f = read(json).unwrap();
        assert_eq!(f.offset, 3600);
        assert_eq!(f.now, Some(Now { warmth: 12.4, code: 61, day: true }));
        assert_eq!(f.hours.len(), 2);
        assert_eq!((f.hours[0].at.as_str(), f.hours[0].warmth, f.hours[0].code, f.hours[0].day, f.hours[0].wet), ("2026-12-24T15:00", 12.4, 61, true, 70.0));
        assert_eq!(f.days.len(), 2);
        assert_eq!((f.days[1].low, f.days[1].high, f.days[1].wet), (3.0, 15.0, 10.0));
        for bad in [&b""[..], b"{}", b"[]", b"{\"current\":{}}", b"{\"current\":{\"temperature_2m\":1}}"] {
            assert!(read(bad).is_none());
        }
        let mut big = String::from("{\"utc_offset_seconds\":0,\"current\":{\"temperature_2m\":1,\"weather_code\":0,\"is_day\":1},\"hourly\":{\"time\":[");
        for i in 0..300 {
            if i > 0 {
                big.push(',');
            }
            big.push_str("\"2026-01-01T00:00\"");
        }
        big.push_str("],\"temperature_2m\":[");
        for i in 0..300 {
            if i > 0 {
                big.push(',');
            }
            big.push('1');
        }
        big.push_str("],\"weather_code\":[");
        for i in 0..300 {
            if i > 0 {
                big.push(',');
            }
            big.push('0');
        }
        big.push_str("]}}");
        assert_eq!(read(big.as_bytes()).unwrap().hours.len(), MOST_HOURS);
    }

    #[test]
    fn reads_towns() {
        let json = br#"{"results":[{"name":"Paris","admin1":"Ile-de-France","country":"France","country_code":"FR","latitude":48.85,"longitude":2.35},
            {"name":"Paris","admin1":"Ile-de-France","country":"France","country_code":"FR","latitude":48.85,"longitude":2.35},
            {"name":"Paris","admin1":"Texas","country":"United States","country_code":"US","latitude":33.66,"longitude":-95.55}]}"#;
        let all = read_places(json);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].place.name, "Paris, Ile-de-France, France");
        assert_eq!((all[0].country.as_str(), all[2].place.latitude, all[2].country.as_str()), ("FR", 33.66, "US"));
        for bad in [&b""[..], b"{}", b"{\"results\":null}", b"{\"results\":[{}]}"] {
            assert!(read_places(bad).is_empty());
        }
        assert_eq!(geocode_address("Té & Å"), "https://geocoding-api.open-meteo.com/v1/search?name=T%C3%A9%20%26%20%C3%85&count=5&format=json&language=en");
    }

    #[test]
    fn says_the_weather() {
        assert_eq!(degrees(0.0, false), "0\u{b0}");
        assert_eq!(degrees(-0.2, false), "0\u{b0}");
        assert_eq!(degrees(-2.0, false), "\u{2212}2\u{b0}");
        assert_eq!(degrees(0.0, true), "32\u{b0}");
        assert_eq!(degrees(100.0, true), "212\u{b0}");
        assert_eq!(say(61), "Light rain");
        assert_eq!(say(999), "Unknown");
        assert_eq!(icon(0, true), WeatherIcon::Clear);
        assert_eq!(icon(1, false), WeatherIcon::Night);
        assert_eq!(icon(2, true), WeatherIcon::Partly);
        assert_eq!(icon(48, true), WeatherIcon::Fog);
        assert_eq!(icon(71, true), WeatherIcon::Snow);
        assert_eq!(icon(86, true), WeatherIcon::Snow);
        assert_eq!(icon(95, true), WeatherIcon::Storm);
        assert_eq!(icon(80, true), WeatherIcon::Rain);
    }

    #[test]
    fn knows_what_is_on_the_glass() {
        for (code, day, kind) in [
            (0, true, "sun"), (2, true, "sun"), (0, false, ""), (3, true, ""), (45, true, ""),
            (51, true, "rain"), (61, false, "rain"), (67, true, "rain"), (80, true, "rain"), (82, true, "rain"), (95, true, "rain"),
            (71, true, "snow"), (77, false, "snow"), (85, true, "snow"), (86, false, "snow"),
        ] {
            assert_eq!(sky(code, day), kind, "{code} {day}");
        }
    }

    #[test]
    fn knows_the_hour_and_day_there() {
        assert_eq!(hour_key(0, 0), "1970-01-01T00");
        assert_eq!(day_key(0, 0), "1970-01-01");
        assert_eq!(hour_key(0, 3600), "1970-01-01T01");
        assert_eq!(day_key(86_400 * 2, 0), "1970-01-03");
        assert_eq!(weekday_name("1970-01-01"), "Thu");
        assert_eq!(weekday_name("2026-12-24"), "Thu");
        assert_eq!(weekday_name("bad"), "");
        let day = |at: &str| Hour { at: at.into(), warmth: 1.0, code: 0, day: true, wet: 0.0 };
        let hours = vec![day("2026-12-24T14:00"), day("2026-12-24T15:00"), day("2026-12-24T16:00")];
        // 15:10 UTC at +1 is 16:10 there, so only the 16:00 hour is ahead
        let t = 1_798_125_000; // 2026-12-24 15:10 UTC
        let key = hour_key(t, 3600);
        let got = ahead_at(&hours, t, 3600);
        assert_eq!(key, "2026-12-24T16");
        assert!(got.iter().all(|h| h.at.as_str() >= key.as_str()));
        let d = |date: &str| Day { date: date.into(), low: 0.0, high: 1.0, code: 0, wet: 0.0 };
        let days = vec![d("2026-12-23"), d("2026-12-24"), d("2026-12-25")];
        let got = days_ahead_at(&days, t, 0);
        assert_eq!(got[0].date, "2026-12-24");
        assert_eq!(got.len(), 2);
    }
}
