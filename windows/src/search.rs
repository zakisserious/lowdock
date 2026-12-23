//! What typing finds, scored as in Search.qml, and sums.

pub fn score(name: &str, wanted: &str) -> u32 {
    let name = name.to_lowercase();
    let words: Vec<&str> = name.split([' ', '-', '_', '.']).collect();
    let mut letters = wanted.chars().peekable();
    if name == wanted {
        120
    } else if name.starts_with(wanted) {
        100
    } else if words.iter().any(|w| w.starts_with(wanted)) {
        80
    } else if words.len() > 1 && words.iter().filter_map(|w| w.chars().next()).collect::<String>().starts_with(wanted) {
        75
    } else if name.contains(wanted) {
        60
    } else if wanted.chars().count() > 2 && name.chars().next() == wanted.chars().next() && {
        // Letters in order, starting with the first: "vscd" for VSCodium
        name.chars().for_each(|c| {
            letters.next_if_eq(&c);
        });
        letters.peek().is_none()
    } {
        20
    } else {
        0
    }
}

/// Whether a word starts with what is typed but for one letter: another, one too many, one missing, or two
/// the wrong way round
pub fn slipped(word: &str, wanted: &str) -> bool {
    let w: Vec<char> = word.chars().collect();
    let q: Vec<char> = wanted.chars().collect();
    if w.is_empty() || q.is_empty() {
        return false;
    }
    let mut i = 0;
    while i < q.len() && i < w.len() && q[i] == w[i] {
        i += 1;
    }
    let at = |from: usize, pat: &[char]| from <= w.len() && w[from..].starts_with(pat);
    let rest: &[char] = if i + 1 <= q.len() { &q[i + 1..] } else { &[] };
    i < w.len()
        && (at(i + 1, rest)
            || at(i, rest)
            || (i < q.len() && at(i + 1, &q[i..]))
            || (i + 1 < q.len() && i + 1 < w.len() && q[i] == w[i + 1] && q[i + 1] == w[i] && at(i + 2, &q[i + 2..])))
}

/// What comes with an app rather than being one: its website, its manual, what removes it
pub fn beside_an_app(name: &str) -> bool {
    let name = name.to_lowercase();
    let words: Vec<&str> = name.split([' ', '-', '_', '.']).collect();
    ["uninstall", "uninstaller", "homepage", "website", "readme", "documentation", "license", "changelog", "faqs"].iter().any(|w| words.contains(w)) || name.contains("release notes") || name.contains("web site")
}

struct Sum<'a> {
    s: &'a [u8],
    at: usize,
}

impl Sum<'_> {
    fn peek(&self) -> u8 {
        *self.s.get(self.at).unwrap_or(&0)
    }

    fn eat(&mut self, c: u8) -> bool {
        let yes = self.peek() == c;
        self.at += yes as usize;
        yes
    }

    fn sum(&mut self) -> f64 {
        let mut v = self.product();
        loop {
            if self.eat(b'+') {
                v += self.product();
            } else if self.eat(b'-') {
                v -= self.product();
            } else {
                return v;
            }
        }
    }

    fn product(&mut self) -> f64 {
        let mut v = self.power();
        loop {
            if self.eat(b'*') {
                v *= self.power();
            } else if self.eat(b'/') {
                v /= self.power();
            } else {
                return v;
            }
        }
    }

    fn power(&mut self) -> f64 {
        if self.eat(b'-') {
            return -self.power();
        }
        let mut v = self.one();
        while self.eat(b'%') {
            v /= 100.0;
        }
        if self.eat(b'^') { v.powf(self.power()) } else { v }
    }

    fn one(&mut self) -> f64 {
        if self.eat(b'(') {
            let v = self.sum();
            return if self.eat(b')') { v } else { f64::NAN };
        }
        let from = self.at;
        while self.peek().is_ascii_digit() || self.peek() == b'.' {
            self.at += 1;
        }
        std::str::from_utf8(&self.s[from..self.at]).ok().and_then(|n| n.parse().ok()).unwrap_or(f64::NAN)
    }
}

/// The answer to a sum, or nothing if it isn't one
/// The files with every word in their names, given newest first. Names that start with the first word come
/// first, and the rest stay newest first
pub fn files<'a>(all: &'a [String], wanted: &str, most: usize) -> Vec<&'a str> {
    let wanted = wanted.trim().to_lowercase();
    if wanted.chars().count() < 3 {
        return Vec::new();
    }
    let words: Vec<&str> = wanted.split_whitespace().collect();
    let (mut first, mut rest) = (Vec::new(), Vec::new());
    for path in all {
        let name = path.rsplit('\\').next().unwrap_or(path).to_lowercase();
        if words.iter().all(|w| name.contains(w)) {
            if name.starts_with(words[0]) { &mut first } else { &mut rest }.push(path.as_str());
        }
        if first.len() >= most {
            break;
        }
    }
    first.extend(rest);
    first.truncate(most);
    first
}

#[cfg(test)]
mod file_tests {
    use super::files;

    #[test]
    fn knows_what_comes_with_an_app() {
        for name in ["Visit Developer Homepage", "Uninstall osu!", "7-Zip Website", "Git Release Notes"] {
            assert!(super::beside_an_app(name), "{name}");
        }
        for name in ["Visual Studio Code", "Steam", "Homeworld"] {
            assert!(!super::beside_an_app(name), "{name}");
        }
    }

    #[test]
    fn finds_files() {
        let all: Vec<String> = [r"C:\d\my Holiday.txt", r"C:\holiday\other.txt", r"C:\d\holiday plan.pdf", r"C:\d\Holiday.png"].map(String::from).into();
        assert_eq!(files(&all, "holiday", 9), [r"C:\d\holiday plan.pdf", r"C:\d\Holiday.png", r"C:\d\my Holiday.txt"]);
        assert_eq!(files(&all, "Holiday pl", 9), [r"C:\d\holiday plan.pdf"]);
        assert_eq!(files(&all, "holiday", 1), [r"C:\d\holiday plan.pdf"]);
        assert!(files(&all, "ho", 9).is_empty());
    }
}

pub fn answer(text: &str) -> Option<String> {
    let s: String = text.trim().trim_start_matches('=').chars().filter(|c| !c.is_whitespace()).collect();
    if s.len() > 200 || !s.bytes().all(|c| c.is_ascii_digit() || b".+-*/^%()".contains(&c)) {
        return None;
    }
    let first = s.find(|c: char| c.is_ascii_digit())?;
    s[first..].find(['+', '-', '*', '/', '^', '%'])?;
    let mut sum = Sum { s: s.as_bytes(), at: 0 };
    let v = sum.sum();
    if sum.at != s.len() || !v.is_finite() {
        return None;
    }
    // Twelve figures, so 0.1 + 0.2 is 0.3
    let figures = 11 - v.abs().log10().floor().clamp(-20.0, 11.0) as i32;
    let r = format!("{:.*}", figures.clamp(0, 15) as usize, v);
    Some(if r.contains('.') { r.trim_end_matches('0').trim_end_matches('.').to_string() } else { r })
}

/// Things the computer can do: name, the words for it, and whether to ask twice
pub const ACTIONS: [(&str, &[&str], bool); 5] = [
    ("Lock the Screen", &["lock"], false),
    ("Sleep", &["sleep", "suspend"], false),
    ("Log Out", &["log out", "logout", "sign out"], true),
    ("Restart", &["restart", "reboot"], true),
    ("Shut Down", &["shut down", "shutdown", "power off"], true),
];

/// Seconds, from "timer 5m", "timer 1h 30m", "20 min timer" or "timer 10"
pub fn timer(text: &str) -> Option<u32> {
    let t = text.trim().to_lowercase();
    let rest = t.strip_prefix("timer").or_else(|| t.strip_suffix("timer"))?;
    let mut sum = 0.0;
    let mut number: Option<f64> = None;
    // "1h30m" has no spaces to go by, so take it a character at a time
    let mut words: Vec<String> = Vec::new();
    for c in rest.chars() {
        let number = c.is_ascii_digit() || c == '.';
        match words.last_mut() {
            Some(w) if !c.is_whitespace() && !w.is_empty() && w.ends_with(|l: char| l.is_ascii_digit() || l == '.') == number => w.push(c),
            _ if c.is_whitespace() => words.push(String::new()),
            _ => words.push(c.to_string()),
        }
    }
    for w in words.iter().filter(|w| !w.is_empty() && !["for", "of", "a"].contains(&w.as_str())) {
        if let Ok(n) = w.parse::<f64>() {
            if number.is_some() {
                return None;
            }
            number = Some(n);
            continue;
        }
        let each = match w.as_str() {
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
            "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
            "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
            _ => return None,
        };
        sum += number.take()? * each;
    }
    if let Some(n) = number {
        sum += n * if sum == 0.0 { 60.0 } else { return None };
    }
    (sum >= 1.0).then_some(sum.min(86400.0).round() as u32)
}

pub fn say_time(s: u32) -> String {
    let part = |n: u32, word: &str| (n > 0).then(|| format!("{n} {word}{}", if n == 1 { "" } else { "s" }));
    [part(s / 3600, "hour"), part(s / 60 % 60, "minute"), part(s % 60, "second")].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

pub fn clock(s: u32) -> String {
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn unit(name: &str) -> Option<(u8, f64)> {
    const ALL: [(u8, f64, &str); 25] = [
        (0, 0.001, "mm millimetre millimetres millimeter millimeters"),
        (0, 0.01, "cm centimetre centimetres centimeter centimeters"),
        (0, 1.0, "m metre metres meter meters"),
        (0, 1000.0, "km kilometre kilometres kilometer kilometers"),
        (0, 0.0254, "in inch inches"),
        (0, 0.3048, "ft foot feet"),
        (0, 0.9144, "yd yard yards"),
        (0, 1609.344, "mi mile miles"),
        (1, 0.001, "g gram grams"),
        (1, 1.0, "kg kilo kilos kilogram kilograms"),
        (1, 0.028349523125, "oz ounce ounces"),
        (1, 0.45359237, "lb lbs pound pounds"),
        (2, 0.001, "ml millilitre millilitres milliliter milliliters"),
        (2, 1.0, "l litre litres liter liters"),
        (2, 0.2365882365, "cup cups"),
        (2, 3.785411784, "gal gallon gallons"),
        (3, 1.0, "kmh km/h kph"),
        (3, 1.609344, "mph"),
        (4, 1.0, "mb megabyte megabytes"),
        (4, 1000.0, "gb gigabyte gigabytes"),
        (4, 1000000.0, "tb terabyte terabytes"),
        (5, 1.0, "seconds second secs sec s"),
        (5, 60.0, "minutes minute mins min"),
        (5, 3600.0, "hours hour hrs hr h"),
        (5, 86400.0, "days day"),
    ];
    ALL.iter().find(|u| u.2.split(' ').any(|n| n == name)).map(|u| (u.0, u.1))
}

/// "10 km in miles", "70f to c"
pub fn converted(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase().replace('\u{b0}', "");
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))?;
    let n: f64 = t[..end].parse().ok()?;
    let words: Vec<&str> = t[end..].split_whitespace().collect();
    let [from, "in" | "to" | "as" | "=", to] = words[..] else { return None };
    let say = |v: f64| {
        let figures = 5 - v.abs().max(1e-12).log10().floor() as i32;
        let r = format!("{:.*}", figures.clamp(0, 12) as usize, v);
        if r.contains('.') { r.trim_end_matches('0').trim_end_matches('.').to_string() } else { r }
    };
    let heat = |w: &str| match w {
        "c" | "celsius" => Some('C'),
        "f" | "fahrenheit" => Some('F'),
        _ => None,
    };
    if let (Some(a), Some(b)) = (heat(from), heat(to)) {
        let v = if a == b { n } else if a == 'C' { n * 9.0 / 5.0 + 32.0 } else { (n - 32.0) * 5.0 / 9.0 };
        return Some(format!("{} \u{b0}{b}", say(v)));
    }
    let (a, b) = (unit(from)?, unit(to)?);
    (a.0 == b.0).then(|| format!("{} {to}", say(n * a.1 / b.1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums() {
        for (q, a) in [("78/2", "39"), ("0.1+0.2", "0.3"), ("2^10", "1024"), ("(1+2)*3", "9"), ("-4+1", "-3"), ("50%", "0.5"), ("2*-3", "-6"), ("0*5", "0")] {
            assert_eq!(answer(q).as_deref(), Some(a), "{q}");
        }
        for q in ["firefox", "42", "1/0", "(2+3", "2+", "c++"] {
            assert_eq!(answer(q), None, "{q}");
        }
    }

    #[test]
    fn timers() {
        for (q, a) in [("timer 5m", 300), ("timer 1h 30m", 5400), ("timer 1h30m", 5400), ("20 min timer", 1200), ("timer 10", 600), ("timer for 45 seconds", 45)] {
            assert_eq!(timer(q), Some(a), "{q}");
        }
        for q in ["timer", "timers", "timer x", "timer 5 5", "firefox"] {
            assert_eq!(timer(q), None, "{q}");
        }
        assert_eq!((say_time(5400), clock(5400), clock(65)), ("1 hour 30 minutes".into(), "1:30:00".into(), "1:05".into()));
    }

    #[test]
    fn conversions() {
        for (q, a) in [("10 km in miles", "6.21371 miles"), ("70f to c", "21.1111 \u{b0}C"), ("0 c in f", "32 \u{b0}F"), ("2 gb to mb", "2000 mb"), ("1 ft in cm", "30.48 cm")] {
            assert_eq!(converted(q).as_deref(), Some(a), "{q}");
        }
        for q in ["10 km in kg", "10 km", "km in miles", "word in excel"] {
            assert_eq!(converted(q), None, "{q}");
        }
    }

    #[test]
    fn scores() {
        assert!(score("Firefox", "fire") > score("Campfire", "fire"));
        assert!(score("Visual Studio Code", "vsc") > 0);
        assert!(score("VSCodium", "vscd") > 0);
        assert_eq!(score("Notepad", "xyz"), 0);
    }

    #[test]
    fn forgives_one_wrong_letter() {
        assert!(slipped("firefox", "firefx"));
        assert!(slipped("firefox", "ffirefox"));
        assert!(slipped("firefox", "fierfox"));
        assert!(!slipped("firefox", "firefox"));
        assert!(!slipped("firefox", "chrome"));
    }
}
