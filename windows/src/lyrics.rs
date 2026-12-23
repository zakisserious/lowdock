//! The words of the song that plays, line by line. They come from lrclib.net, which is only asked with `lyrics`
//! switched on, and then with the player's popup open or `lyricsDrop`, which keeps them on the dock. A copy of the program asks, as for the icons of websites, and ends
//! right after; so what a site sends is taken apart there, and nothing is written down.

/// When a line begins, in seconds, and what it says. Empty where nobody sings.
pub type Line = (f32, String);

const LINES: usize = 600;
const LONG: usize = 160;

/// "02:03.45", in seconds
fn stamp(s: &str) -> Option<f32> {
    let (minutes, seconds) = s.trim().split_once(':')?;
    let plain = |s: &str, dots: usize| !s.is_empty() && s.len() < 8 && s.bytes().all(|b| b.is_ascii_digit() || b == b'.') && s.matches('.').count() <= dots;
    let seconds = seconds.replace(':', ".");
    if !plain(minutes, 0) || !plain(&seconds, 1) {
        return None;
    }
    let (m, s) = (minutes.parse::<f32>().ok()?, seconds.parse::<f32>().ok()?);
    (m < 100.0 && s < 60.0).then_some(m * 60.0 + s)
}

/// Without the times that some files have for each word
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match rest.find('>').filter(|e| stamp(&rest[1..*e]).is_some()) {
            Some(e) => rest = &rest[e + 1..],
            None => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(LONG).collect()
}

/// The lines of an LRC file, in the order they are sung
pub fn read(text: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut sooner = 0.0;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let mut rest = line.trim();
        let mut at = Vec::new();
        // A line that comes back has all of its times in front of it
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(t) = stamp(tag) {
                at.push(t);
            } else if let Some((name, value)) = tag.split_once(':').filter(|_| at.is_empty()) {
                if name.trim().eq_ignore_ascii_case("offset") {
                    sooner = value.trim().parse::<f32>().ok().filter(|v| v.abs() < 60_000.0).unwrap_or(0.0) / 1000.0;
                }
            } else {
                break; // words in brackets
            }
            rest = after.trim_start();
        }
        let words = if at.is_empty() { String::new() } else { plain(rest) };
        out.extend(at.into_iter().take(LINES - out.len().min(LINES)).map(|t| (t, words.clone())));
    }
    if out.iter().all(|l| l.1.is_empty()) {
        return Vec::new();
    }
    out.iter_mut().for_each(|l| l.0 = (l.0 - sooner).max(0.0));
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Which line is sung at a time; none before the first
pub fn at(lines: &[Line], time: f32) -> Option<usize> {
    lines.partition_point(|l| l.0 <= time).checked_sub(1)
}

/// What to look for: title and artist, without what is only said of a video or a release
fn wanted(title: &str, artist: &str) -> (String, String) {
    let has = |s: &str, words: &[&str]| {
        let low = s.to_lowercase();
        low.split(|c: char| !c.is_alphanumeric()).any(|w| words.contains(&w))
    };
    const ASIDE: &[&str] = &["official", "video", "audio", "lyric", "lyrics", "visualizer", "visualiser", "remaster", "remastered", "feat", "ft", "hd", "4k", "mv"];
    let mut title = title.trim();
    // "(Official Video)", "[4K]" and the like at the end
    while let Some(i) = [('(', ')'), ('[', ']')].iter().find_map(|(a, b)| title.strip_suffix(*b)?.rfind(*a)).filter(|i| *i > 0 && has(&title[*i..], ASIDE)) {
        title = title[..i].trim_end();
    }
    if let Some((before, after)) = title.rsplit_once(" - ")
        && has(after, &["remaster", "remastered"])
    {
        title = before.trim_end();
    }
    let artist = artist.trim();
    let artist = artist.strip_suffix(" - Topic").unwrap_or(artist);
    // "Artist - Title", as videos are called
    let bare = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    if let Some((who, what)) = title.split_once(" - ")
        && !bare(who).is_empty()
        && bare(artist).starts_with(&bare(who))
    {
        return (what.trim().into(), who.trim().into());
    }
    (title.into(), artist.into())
}

/// As part of an address
fn escaped(s: &str) -> String {
    let one = |b: u8| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") };
    s.chars().take(200).collect::<String>().bytes().map(one).collect()
}

fn address(title: &str, artist: &str) -> String {
    let (title, artist) = wanted(title, artist);
    format!("https://lrclib.net/api/search?track_name={}&artist_name={}", escaped(&title), escaped(&artist))
}

/// The one with times in what lrclib sends, for the recording that is as long as this one
fn choose(json: &[u8], length: f32) -> Option<String> {
    let all: serde_json::Value = serde_json::from_slice(json).ok()?;
    let timed = all.as_array()?.iter().filter_map(|s| {
        let off = (s["duration"].as_f64()? as f32 - length).abs();
        let words = s["syncedLyrics"].as_str().filter(|w| !w.trim().is_empty() && w.len() < 100_000)?;
        (off <= 4.0).then_some((off, words))
    });
    timed.min_by(|a, b| a.0.total_cmp(&b.0)).map(|s| s.1.to_string())
}

#[cfg(windows)]
pub use here::*;

#[cfg(windows)]
mod here {
    use super::*;
    use crate::{
        media::Playing,
        sites::{self, Site},
    };
    use std::{
        io::Write,
        os::windows::process::CommandExt,
        process::{Command, Stdio},
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };
    use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

    /// How many songs are remembered, only while the dock runs
    const SONGS: usize = 12;
    /// There may be an answer by then, where there was none
    const AGAIN: Duration = Duration::from_secs(600);

    struct Song {
        key: String,
        asked: Instant,
        busy: bool,
        lines: Option<Arc<Vec<Line>>>,
    }

    #[derive(Default)]
    pub struct Lyrics {
        known: Arc<Mutex<Vec<Song>>>,
    }

    fn key(p: &Playing) -> String {
        format!("{}\n{}\n{:.0}", p.title, p.artist, p.length)
    }

    impl Lyrics {
        pub fn of(&self, p: &Playing) -> Option<Arc<Vec<Line>>> {
            let key = key(p);
            self.known.lock().unwrap().iter().find(|s| s.key == key)?.lines.clone()
        }

        /// Has them looked up, once for each song and one song at a time
        pub fn want(&self, p: &Playing) {
            // The check has made up ones in a file
            let made_up = std::env::var_os("LOWDOCK_LYRICS");
            // Not for a film or a podcast, nor for what doesn't say whose it is
            if p.artist.is_empty() || !(30.0..1200.0).contains(&p.length) && made_up.is_none() {
                return;
            }
            let key = key(p);
            let mut known = self.known.lock().unwrap();
            if known.iter().any(|s| s.busy || s.key == key && (s.lines.is_some() || s.asked.elapsed() < AGAIN)) {
                return;
            }
            known.retain(|s| s.key != key);
            if known.len() >= SONGS {
                known.remove(0);
            }
            known.push(Song { key: key.clone(), asked: Instant::now(), busy: true, lines: None });
            drop(known);
            let (all, title, artist, length) = (self.known.clone(), p.title.clone(), p.artist.clone(), p.length);
            std::thread::spawn(move || {
                let text = match made_up {
                    Some(file) => std::fs::read_to_string(file).ok(),
                    None => ask(&title, &artist, length),
                };
                let lines = text.map(|t| read(&t)).filter(|l| !l.is_empty()).map(Arc::new);
                if let Some(s) = all.lock().unwrap().iter_mut().find(|s| s.key == key) {
                    (s.busy, s.lines) = (false, lines);
                }
            });
        }
    }

    fn ask(title: &str, artist: &str, length: f32) -> Option<String> {
        let mut c = Command::new(std::env::current_exe().ok()?);
        c.args(["lyrics", title, artist, &length.to_string()]).stdin(Stdio::null()).stderr(Stdio::null());
        let out = c.creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).output().ok()?;
        String::from_utf8(out.stdout).ok()
    }

    /// What that copy does. It says them to the dock, which waits for them.
    pub fn fetch(title: &str, artist: &str, length: f32) {
        let found = Site::read(&address(title, artist)).and_then(|s| sites::get(&s, 2 << 20).ok()).and_then(|g| choose(&g.0, length));
        if let Some(words) = found {
            let _ = std::io::stdout().write_all(words.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_lines() {
        let l = read("\u{feff}[ar:Nobody]\r\n[length: 02:00]\r\n[00:12.50]the kettle hums at seven\r\n[00:05]<00:05.10>a <00:05.60>teapot  on the shelf\r\n[00:20.00]\r\nno time at all\r\n[01:02.345][00:30.5]pour it slow\r\n[00:40.00][quietly] and stir");
        let all: Vec<(f32, &str)> = l.iter().map(|l| (l.0, l.1.as_str())).collect();
        assert_eq!(all, [(5.0, "a teapot on the shelf"), (12.5, "the kettle hums at seven"), (20.0, ""), (30.5, "pour it slow"), (40.0, "[quietly] and stir"), (62.345, "pour it slow")]);
    }

    #[test]
    fn moves_them_all_by_an_offset() {
        assert_eq!(read("[offset:+500]\n[00:10.00]tea\n[00:00.20]milk"), [(0.0, "milk".to_string()), (9.5, "tea".to_string())]);
        assert_eq!(read("[offset: -1000]\n[00:10.00]tea")[0].0, 11.0);
        assert_eq!(read("[offset:soon]\n[00:10.00]tea")[0].0, 10.0);
    }

    #[test]
    fn takes_whatever_it_is_given() {
        for odd in ["", "[", "[]", "[00:10.00]", "[00:10.00]\n[00:12.00]  ", "only words", "[aa:bb]x", "[00:61.00]x", "[-1:00]x", "[1e3:00]x", "[00:]x", "[:10]x", "[00:1.2.3]x", "]["] {
            assert!(read(odd).is_empty(), "{odd}");
        }
        assert_eq!(read("[00:01.00]a < b <é> é<")[0].1, "a < b <é> é<");
        let much = format!("[00:01.00]{}\n", "é".repeat(500)).repeat(2000);
        let l = read(&much);
        assert_eq!((l.len(), l[0].1.chars().count()), (LINES, LONG));
        assert_eq!(read(&format!("{}tea", "[00:01.00]".repeat(5000))).len(), LINES);
    }

    #[test]
    fn knows_the_line() {
        let l = read("[00:05.00]one cup\n[00:10.00]two cups\n[00:15.00]");
        for (time, line) in [(0.0, None), (4.9, None), (5.0, Some(0)), (9.9, Some(0)), (10.0, Some(1)), (15.0, Some(2)), (999.0, Some(2))] {
            assert_eq!(at(&l, time), line, "{time}");
        }
        assert_eq!(at(&[], 3.0), None);
    }

    #[test]
    fn asks_for_the_song_and_not_the_video() {
        for ((title, artist), (t, a)) in [
            (("Tea Time", "The Kettles"), ("Tea Time", "The Kettles")),
            (("Tea Time (Official Video) [4K]", "The Kettles - Topic"), ("Tea Time", "The Kettles")),
            (("The Kettles - Tea Time (Official Audio)", "TheKettlesVEVO"), ("Tea Time", "The Kettles")),
            (("Tea Time (feat. Spoon)", "The Kettles"), ("Tea Time", "The Kettles")),
            (("Tea Time - Remastered 2011", "The Kettles"), ("Tea Time", "The Kettles")),
            (("Tea - Time", "The Kettles"), ("Tea - Time", "The Kettles")),
            (("Tea Time (In the Morning)", "The Kettles"), ("Tea Time (In the Morning)", "The Kettles")),
            (("(Official)", "The Kettles"), ("(Official)", "The Kettles")),
        ] {
            assert_eq!(wanted(title, artist), (t.to_string(), a.to_string()), "{title}");
        }
        assert_eq!(address("Té & Milk?", "A/B"), "https://lrclib.net/api/search?track_name=T%C3%A9%20%26%20Milk%3F&artist_name=A%2FB");
        assert!(crate::sites::Site::read(&address("Té # ?", "é")).is_some());
    }

    #[test]
    fn takes_the_recording_that_is_as_long() {
        let json = br#"[{"duration":200.0,"syncedLyrics":"[00:01.00]long"},{"duration":181.0,"syncedLyrics":null},{"duration":183,"syncedLyrics":"[00:01.00]near"},
            {"duration":180.5,"syncedLyrics":"[00:01.00]right"},{"syncedLyrics":"[00:01.00]no length"},{"duration":180.0,"syncedLyrics":" "}]"#;
        assert_eq!(choose(json, 180.0).as_deref(), Some("[00:01.00]right"));
        assert_eq!(choose(json, 240.0), None);
        for bad in [&b""[..], b"{}", b"[]", b"[1,null]", b"{\"statusCode\":404}"] {
            assert_eq!(choose(bad, 180.0), None);
        }
    }
}
