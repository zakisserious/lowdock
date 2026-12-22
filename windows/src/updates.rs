//! Whether there is a newer version. Asked of GitHub at most once a day, by a copy of the program that ends
//! right after, so that nothing Windows loads for it stays in memory. It is only told; nothing is installed.

use crate::desktop::{self, wide};
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Networking::WinHttp::*,
        System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW},
    },
    core::*,
};

type Version = [u32; 3];

const DAY: Duration = Duration::from_secs(24 * 3600);
const MOST: usize = 2 << 20;

#[derive(Default)]
pub struct Updates {
    newer: Option<Version>,
    looked: Option<Instant>,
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
        if !wanted {
            *self = Self::default();
            return;
        }
        if self.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(300)) {
            return;
        }
        let first = self.looked.replace(Instant::now()).is_none();
        let found = std::fs::read_to_string(file()).ok().and_then(|s| version(&s));
        self.newer = found.filter(|v| Some(*v) > version(env!("CARGO_PKG_VERSION")));
        let age = std::fs::metadata(file()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        // Not while everything else is starting too
        if !first && age.is_none_or(|a| a > DAY) {
            // Whether or not it works, not again until tomorrow
            let _ = std::fs::write(file(), found.map(write).unwrap_or_default());
            if let Ok(exe) = std::env::current_exe() {
                let mut c = Command::new(exe);
                c.arg("newest").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                let _ = c.creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).spawn();
            }
        }
    }

    pub fn open(&self) {
        if let Some(v) = self.version() {
            desktop::open(&format!("https://github.com/zakisserious/lowdock/releases/tag/windows-v{v}"));
        }
    }
}

/// What that copy does
pub fn ask() {
    if let Some(v) = unsafe { fetch() }.ok().and_then(|json| newest(&json)) {
        let _ = std::fs::write(file(), write(v));
    }
}

struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Result<Self> {
        if h.is_null() { Err(Error::from_thread()) } else { Ok(Self(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

unsafe fn fetch() -> Result<Vec<u8>> {
    unsafe {
        // GitHub wants a name. It gets this one, and nothing about the computer or who uses it.
        let session = Handle::new(WinHttpOpen(w!("lowdock"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(session.0, 10000, 10000, 10000, 10000)?;
        let server = Handle::new(WinHttpConnect(session.0, w!("api.github.com"), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let path = wide("/repos/zakisserious/lowdock/releases?per_page=20");
        let request = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), PCWSTR(path.as_ptr()), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut out, mut part) = (Vec::new(), vec![0u8; 16384]);
        loop {
            let mut got = 0;
            WinHttpReadData(request.0, part.as_mut_ptr() as *mut _, part.len() as u32, &mut got)?;
            if got == 0 || out.len() > MOST {
                return Ok(out);
            }
            out.extend_from_slice(&part[..got as usize]);
        }
    }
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
        println!("newest: {:?}", unsafe { fetch() }.map(|j| (j.len(), newest(&j))));
    }
}
