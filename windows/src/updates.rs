//! Whether there is a newer version. Asked of GitHub at most once a day, by a copy of the program that ends
//! right after, so that nothing Windows loads for it stays in memory. It is only told, until someone asks for it.

use crate::{
    desktop,
    sites::{self, Site},
};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::Win32::{
    Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash},
    System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW},
};

type Version = [u32; 3];

const DAY: Duration = Duration::from_secs(24 * 3600);
/// When it is no use to wait for an answer any longer
const LONG: Duration = Duration::from_secs(60);
const MOST: usize = 2 << 20;

#[derive(Default)]
pub struct Updates {
    newer: Option<Version>,
    looked: Option<Instant>,
    pub state: State,
    check: Check,
}

/// What came of the button in the settings
#[derive(Default, Clone, Copy, PartialEq)]
enum Check {
    #[default]
    None,
    Asking(Instant),
    Done,
    Failed,
}

#[derive(Default, Clone, Copy, PartialEq)]
pub enum State {
    #[default]
    Resting,
    Working,
    Failed,
}

fn file() -> PathBuf {
    desktop::config_dir().join("newest.txt")
}

/// Three numbers and nothing else, as this ends up in an address
fn version(s: &str) -> Option<Version> {
    let mut parts = s.trim().split('.').map(|p| p.parse::<u32>().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

fn write(v: Version) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

/// The newest one for Windows in what GitHub lists
fn newest(json: &[u8]) -> Option<Version> {
    let all: serde_json::Value = serde_json::from_slice(json).ok()?;
    let ready = all.as_array()?.iter().filter(|r| r["draft"] != true);
    ready.filter_map(|r| version(r["tag_name"].as_str()?.strip_prefix("windows-v")?)).max()
}

impl Updates {
    pub fn version(&self) -> Option<String> {
        self.newer.map(write)
    }

    /// Looks at what was found, every few minutes, and has it asked again when that is a day old
    pub fn look(&mut self, wanted: bool) {
        if !wanted && self.check == Check::None {
            *self = Self::default();
            return;
        }
        if self.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(300)) {
            return;
        }
        let first = self.looked.replace(Instant::now()).is_none();
        // The one before, which was still running when this took its place
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::fs::remove_file(beside(&exe, ".old"));
        }
        let found = self.read();
        let age = std::fs::metadata(file()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        // Not while everything else is starting too
        if wanted && !first && age.is_none_or(|a| a > DAY) {
            // Whether or not it works, not again until tomorrow
            let _ = std::fs::write(file(), found.map(write).unwrap_or_default());
            run("newest");
        }
    }

    fn read(&mut self) -> Option<Version> {
        let found = std::fs::read_to_string(file()).ok().and_then(|s| version(&s));
        self.newer = found.filter(|v| Some(*v) > version(env!("CARGO_PKG_VERSION")));
        found
    }

    /// Asks right away, for the button in the settings, which also works when it isn't told by itself
    pub fn check(&mut self) {
        if !matches!(self.check, Check::Asking(t) if t.elapsed() < LONG) {
            self.check = if run("newest") { Check::Asking(Instant::now()) } else { Check::Failed };
        }
    }

    /// The copy that asked is done
    pub fn answered(&mut self, well: bool) {
        self.read();
        if let Check::Asking(_) = self.check {
            self.check = if well { Check::Done } else { Check::Failed };
        }
    }

    /// For the settings
    pub fn says(&self) -> String {
        match (self.version(), self.check) {
            (Some(v), _) => format!("Version {v} is out"),
            (_, Check::None) => "Is there a newer version?".into(),
            (_, Check::Asking(t)) if t.elapsed() < LONG => "Checking\u{2026}".into(),
            (_, Check::Done) => "This is the newest version".into(),
            _ => "Couldn't reach GitHub".into(),
        }
    }

    /// What to call it in a menu
    pub fn label(&self) -> Option<String> {
        let v = self.version()?;
        Some(match self.state {
            State::Resting => format!("Update to lowdock {v}"),
            State::Working => "Updating\u{2026}".into(),
            State::Failed => format!("Couldn't update. Get lowdock {v}\u{2026}"),
        })
    }

    /// Updates, or shows where to get it if that didn't work
    pub fn go(&mut self) {
        let Some(v) = self.version() else { return };
        match self.state {
            State::Resting => self.state = if run("update") { State::Working } else { State::Failed },
            State::Working => {}
            State::Failed => {
                desktop::open(&format!("https://github.com/zakisserious/lowdock/releases/tag/windows-v{v}"));
                self.state = State::Resting;
            }
        }
    }
}

fn run(what: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut c = Command::new(exe);
    c.arg(what).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).spawn().is_ok()
}

/// What that copy does, and whether it worked
pub fn ask() -> bool {
    list().and_then(|json| newest(&json)).is_some_and(|v| std::fs::write(file(), write(v)).is_ok())
}

/// The list of versions, as GitHub has it
fn list() -> Option<Vec<u8>> {
    let site = Site::read("https://api.github.com/repos/zakisserious/lowdock/releases?per_page=20")?;
    // It gets the name of the program, and nothing about the computer or who uses it
    sites::get(&site, MOST).ok().map(|g| g.0)
}

fn hash(bytes: &[u8]) -> Option<String> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) }.is_ok().then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Where the program of a version is, and the hash GitHub made of it when it was published
fn program(json: &[u8], v: Version) -> Option<(String, String)> {
    let all: serde_json::Value = serde_json::from_slice(json).ok()?;
    let tag = format!("windows-v{}", write(v));
    let release = all.as_array()?.iter().find(|r| r["tag_name"] == tag.as_str() && r["draft"] != true)?;
    let file = release["assets"].as_array()?.iter().find(|a| a["name"] == "lowdock.exe")?;
    let hash = file["digest"].as_str()?.strip_prefix("sha256:").filter(|h| h.len() == 64)?;
    Some((format!("https://github.com/zakisserious/lowdock/releases/download/{tag}/lowdock.exe"), hash.to_ascii_lowercase()))
}

fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// Puts another file in the place of a program that may be running, which Windows lets be renamed but not replaced
fn swap(exe: &Path, new: &[u8]) -> std::io::Result<()> {
    let (coming, old) = (beside(exe, ".new"), beside(exe, ".old"));
    let done = std::fs::write(&coming, new).and_then(|_| {
        let _ = std::fs::remove_file(&old);
        std::fs::rename(exe, &old)?;
        std::fs::rename(&coming, exe).inspect_err(|_| {
            let _ = std::fs::rename(&old, exe);
        })
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&coming);
    }
    done
}

/// Gets the newest version and puts it in the place of this one, if it is what was published. The dock's settings
/// are elsewhere and stay. A copy of the program does this, and the caller then restarts the dock.
pub fn update() -> bool {
    let done = || {
        let exe = std::env::current_exe().ok()?;
        let json = (0..3).find_map(|_| list())?;
        let v = newest(&json).filter(|v| Some(*v) > version(env!("CARGO_PKG_VERSION")))?;
        let (from, right) = program(&json, v)?;
        let site = Site::read(&from)?;
        let new = (0..4).find_map(|_| sites::get(&site, 64 << 20).ok().map(|g| g.0).filter(|b| hash(b).as_ref() == Some(&right)))?;
        swap(&exe, &new).ok()
    };
    done().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_newest() {
        let json = br#"[{"tag_name":"v9.0.0"},{"tag_name":"windows-v0.9.0"},{"tag_name":"windows-v0.10.1","draft":false},
            {"tag_name":"windows-v2.0.0","draft":true},{"tag_name":"windows-v3.0.0/../x"},{"name":"none"}]"#;
        assert_eq!(newest(json), Some([0, 10, 1]));
        for bad in [&b""[..], b"{}", b"[]", b"[1,null]", b"{\"message\":\"rate limit\"}"] {
            assert_eq!(newest(bad), None);
        }
    }

    #[test]
    fn finds_the_program() {
        let h = "ab".repeat(32);
        let json = format!(r#"[{{"tag_name":"windows-v0.6.0","assets":[{{"name":"notes.txt"}},{{"name":"lowdock.exe","digest":"sha256:{h}","browser_download_url":"https://elsewhere.example/x"}}]}},{{"tag_name":"windows-v0.7.0","assets":[{{"name":"lowdock.exe"}}]}}]"#);
        assert_eq!(program(json.as_bytes(), [0, 6, 0]), Some(("https://github.com/zakisserious/lowdock/releases/download/windows-v0.6.0/lowdock.exe".into(), h)));
        // Without a hash there is no telling whether it is the right one
        assert_eq!(program(json.as_bytes(), [0, 7, 0]), None);
        assert_eq!(program(json.as_bytes(), [0, 8, 0]), None);
        assert_eq!(hash(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn takes_the_place_of_the_old_one() {
        let dir = std::env::temp_dir().join(format!("lowdock-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("my dock.exe");
        std::fs::write(&exe, "one").unwrap();
        for new in ["two", "three"] {
            swap(&exe, new.as_bytes()).unwrap();
            assert_eq!(std::fs::read_to_string(&exe).unwrap(), new);
        }
        assert_eq!(std::fs::read_to_string(beside(&exe, ".old")).unwrap(), "two");
        // Nothing is left behind, and nothing lost, when it can't
        assert!(swap(&dir.join("none.exe"), b"x").is_err());
        assert!(!beside(&dir.join("none.exe"), ".new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_versions() {
        assert_eq!(version("0.4.0\r\n"), Some([0, 4, 0]));
        assert!(version("0.10.0") > version("0.9.9"));
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.+2.3", "1.2.3?a"] {
            assert_eq!(version(bad), None, "{bad}");
        }
        assert!(version(env!("CARGO_PKG_VERSION")).is_some());
    }

    /// Asks GitHub
    #[test]
    #[ignore]
    fn say_newest() {
        println!("newest: {:?}", list().map(|j| (j.len(), newest(&j))));
    }
}
