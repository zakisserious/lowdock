//! What was copied, kept in memory only and gone when the dock stops.

/// The last of what was copied, newest first
pub struct Clips {
    pub items: Vec<String>,
    /// The clipboard as it was last seen, so that our own copy isn't taken for a new one
    pub seen: u32,
}

impl Default for Clips {
    fn default() -> Self {
        Self { items: Vec::new(), seen: 0 }
    }
}

/// How many are kept, and how much room all of them may take: the whole program stays under 20 MB
pub const MOST: usize = 50;
pub const MOST_BYTES: usize = 512 * 1024;
pub const LONGEST: usize = 100_000;

impl Clips {
    pub fn add(&mut self, text: String) {
        if text.trim().is_empty() || text.len() > LONGEST {
            return;
        }
        self.items.retain(|t| *t != text);
        self.items.insert(0, text);
        self.items.truncate(MOST);
        let mut size = 0;
        self.items.retain(|t| {
            size += t.len();
            size <= MOST_BYTES
        });
    }

    pub fn remove(&mut self, at: usize) {
        if at < self.items.len() {
            self.items.remove(at);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Formats with which password managers say that what is on the clipboard is secret
pub fn private_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(n.as_str(), "excludeclipboardcontentfrommonitorprocessing" | "clipboard viewer ignore" | "x-kde-passwordmanagerhint")
}

/// The same for the DWORD flags that some programs set to zero
pub fn private_flag(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(n.as_str(), "canincludeinclipboardhistory" | "canuploadtocloudclipboard")
}

#[cfg(windows)]
pub use here::*;

#[cfg(windows)]
mod here {
    use super::*;
    use windows::Win32::{
        Foundation::*,
        System::{DataExchange::*, Memory::*},
        System::Ole::CF_UNICODETEXT,
    };

    struct Open;

    impl Drop for Open {
        fn drop(&mut self) {
            let _ = unsafe { CloseClipboard() };
        }
    }

    /// The text on the clipboard, unless a password manager marked it as private or there is none
    pub fn capture(owner: HWND) -> Option<String> {
        unsafe {
            if OpenClipboard(Some(owner)).is_err() {
                return None;
            }
            let _open = Open;
            let mut formats = Vec::new();
            let mut f = 0u32;
            loop {
                f = EnumClipboardFormats(f);
                if f == 0 {
                    break;
                }
                formats.push(f);
            }
            let mut private = false;
            for format in &formats {
                if *format < 0xC000 {
                    continue;
                }
                let mut buf = [0u16; 256];
                let n = GetClipboardFormatNameW(*format, &mut buf);
                if n <= 0 {
                    continue;
                }
                let name = String::from_utf16_lossy(&buf[..n as usize]);
                if private_name(&name) {
                    private = true;
                    break;
                }
                if private_flag(&name)
                    && let Ok(h) = GetClipboardData(*format)
                {
                    let g = HGLOBAL(h.0);
                    let p = GlobalLock(g) as *const u32;
                    if !p.is_null() {
                        if GlobalSize(g) >= 4 && *p == 0 {
                            private = true;
                        }
                        let _ = GlobalUnlock(g);
                    }
                }
            }
            if private || !formats.contains(&(CF_UNICODETEXT.0 as u32)) {
                return None;
            }
            let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let n = GlobalSize(g) / 2;
            let all = std::slice::from_raw_parts(p, n);
            let len = all.iter().position(|c| *c == 0).unwrap_or(n);
            let text = String::from_utf16_lossy(&all[..len]);
            let _ = GlobalUnlock(g);
            Some(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_bounded_history() {
        let mut c = Clips::default();
        c.add("one".into());
        c.add("two".into());
        c.add("one".into());
        assert_eq!(c.items, ["one", "two"]);
        c.add("   ".into());
        assert_eq!(c.items.len(), 2);
        for i in 0..100 {
            c.add(format!("{i}"));
        }
        assert_eq!(c.items.len(), MOST);
        assert_eq!(c.items[0], "99");
        c.add("x".repeat(LONGEST + 1));
        assert_eq!(c.items[0], "99");
        c.add("y".repeat(LONGEST));
        assert_eq!(c.items[0], "y".repeat(LONGEST));
        let mut c = Clips::default();
        for i in 0..6 {
            c.add(format!("{i}{}", "z".repeat(99_999)));
        }
        let total: usize = c.items.iter().map(String::len).sum();
        assert!(total <= MOST_BYTES && c.items.len() == MOST_BYTES / 100_000);
        c.remove(0);
        assert!(c.items.len() == MOST_BYTES / 100_000 - 1);
        c.clear();
        assert!(c.items.is_empty());
    }

    #[test]
    fn skips_what_password_managers_mark() {
        for name in ["ExcludeClipboardContentFromMonitorProcessing", "clipboard viewer ignore", "x-kde-passwordManagerHint", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
            assert!(private_name(name) || private_flag(name), "{name}");
        }
        assert!(!private_name("HTML Format"));
        assert!(!private_flag("ExcludeClipboardContentFromMonitorProcessing"));
    }
}
