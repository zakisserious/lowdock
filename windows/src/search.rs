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
    fn scores() {
        assert!(score("Firefox", "fire") > score("Campfire", "fire"));
        assert!(score("Visual Studio Code", "vsc") > 0);
        assert!(score("VSCodium", "vscd") > 0);
        assert_eq!(score("Notepad", "xyz"), 0);
    }
}
