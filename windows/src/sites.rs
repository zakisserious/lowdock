//! The icons of websites on the dock. They come from the site itself, once, by a copy of the program that ends
//! right after; so what a site sends is only ever read there, and the dock gets plain pixels.

/// A website's address, taken apart
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    secure: bool,
    host: String,
    port: Option<u16>,
    /// With what is asked for, from the first /
    path: String,
}

impl Site {
    pub fn read(address: &str) -> Option<Self> {
        let address = address.trim();
        let (scheme, rest) = address.split_once("://")?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        let rest = rest.split('#').next()?;
        let at = rest.find(['/', '?', '\\']).unwrap_or(rest.len());
        let (host, path) = rest.split_at(at);
        let host = host.rsplit('@').next()?.to_ascii_lowercase();
        let (host, port) = match host.split_once(':') {
            Some((h, p)) => (h.to_string(), Some(p.parse().ok()?)),
            None => (host, None),
        };
        let fine = !host.is_empty() && host.len() < 254 && host.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) && !host.starts_with('.');
        let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
        fine.then_some(Self { secure, host, port, path })
    }

    /// Where a link on this page goes
    fn link(&self, to: &str) -> Option<Self> {
        let to = to.trim();
        if let Some(rest) = to.strip_prefix("//") {
            return Self::read(&format!("{}://{rest}", if self.secure { "https" } else { "http" }));
        }
        let first = to.split(['/', '?', '#']).next().unwrap_or_default();
        if first.contains(':') {
            return Self::read(to);
        }
        let to = to.split('#').next()?;
        let page = self.path.split('?').next().unwrap_or("/");
        let path = if to.starts_with('/') { to.to_string() } else { format!("{}{to}", &page[..=page.rfind('/').unwrap_or(0)]) };
        Some(Self { path, ..self.clone() })
    }

    /// Of a file to keep its icon in
    fn name(&self) -> String {
        format!("{}{}", self.host, self.port.map(|p| format!("+{p}")).unwrap_or_default())
    }
}

/// What a tag says about something, without its quotes
fn said<'a>(tag: &'a str, what: &str) -> Option<&'a str> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find(what).map(|i| i + from) {
        from = i + what.len();
        let after = tag[from..].trim_start();
        if !low[..i].ends_with(|c: char| c.is_ascii_whitespace() || c == '"' || c == '\'') || !after.starts_with('=') {
            continue;
        }
        let v = after[1..].trim_start();
        return match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next(),
            _ => v.split(|c: char| c.is_ascii_whitespace() || c == '>').next(),
        };
    }
    None
}

/// The icons that a page names, the best to try first
fn icons(page: &str) -> Vec<String> {
    let low = page.to_ascii_lowercase();
    let mut all: Vec<(u32, String)> = Vec::new();
    let mut from = 0;
    while let Some(i) = low[from..].find("<link").map(|i| i + from) {
        // Not at a > inside quotes
        let mut quote = None;
        let end = page[i..].char_indices().find(|(_, c)| {
            match (quote, *c) {
                (None, '"' | '\'') => quote = Some(*c),
                (Some(q), c) if c == q => quote = None,
                (None, '>') => return true,
                _ => {}
            }
            false
        });
        let end = end.map_or(page.len(), |(n, _)| i + n);
        from = (i + 5).max(end);
        let tag = &page[i + 5..end.max(i + 5)];
        let (Some(rel), Some(href)) = (said(tag, "rel").map(str::to_ascii_lowercase), said(tag, "href")) else { continue };
        let kind = said(tag, "type").unwrap_or_default();
        let plain = href.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
        // Windows has nothing to draw an SVG with
        if href.is_empty() || href.starts_with("data:") || kind.contains("svg") || plain.ends_with(".svg") {
            continue;
        }
        let touch = rel.split_whitespace().any(|r| r.starts_with("apple-touch-icon"));
        if !touch && !rel.split_whitespace().any(|r| r == "icon") {
            continue;
        }
        let size = said(tag, "sizes").and_then(|s| s.split_whitespace().filter_map(|s| s.to_ascii_lowercase().split('x').next()?.parse::<u32>().ok()).max());
        let size = size.unwrap_or(if touch { 180 } else { 32 });
        // Large enough for any dock, and past that the smallest
        let worth = if size > 256 { 256 - (size / 64).min(100) } else { size };
        all.push((worth, href.replace("&amp;", "&")));
    }
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    all.dedup();
    all.into_iter().map(|a| a.1).take(5).collect()
}

#[cfg(windows)]
pub use here::*;

#[cfg(windows)]
mod here {
    use super::*;
    use crate::{
        canvas::Picture,
        desktop::{self, wide},
    };
    use std::{
        ffi::c_void,
        os::windows::process::CommandExt,
        path::PathBuf,
        process::{Command, Stdio},
        time::Duration,
    };
    use windows::{
        Win32::{
            Networking::WinHttp::*,
            System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW},
        },
        core::*,
    };

    const MOST: usize = 2 << 20;

    pub enum Known {
        Icon(Picture),
        /// It has none that can be used
        Nothing,
        No,
    }

    /// The address if something on the dock is a website: an address itself, or a shortcut to one without a picture
    pub fn address(path: &str) -> Option<String> {
        if path.to_lowercase().ends_with(".url") {
            let bytes = std::fs::read(path).ok().filter(|b| b.len() < 65536)?;
            let text = String::from_utf8_lossy(&bytes);
            let line = |k: &str| text.lines().find_map(|l| l.split_once('=').filter(|(n, _)| n.trim().eq_ignore_ascii_case(k)).map(|(_, v)| v.trim().to_string()));
            let own = line("IconFile").is_some_and(|f| !f.is_empty());
            return line("URL").filter(|u| !own && Site::read(u).is_some());
        }
        Site::read(path).map(|_| path.to_string())
    }

    fn file(site: &Site) -> PathBuf {
        desktop::config_dir().join("sites").join(site.name())
    }

    /// Its icon, if it was asked for before
    pub fn known(address: &str) -> Known {
        let Some(f) = Site::read(address).map(|s| file(&s)) else { return Known::Nothing };
        let Ok(b) = std::fs::read(&f) else { return Known::No };
        let n = b.first().map_or(0, |n| *n as usize + 1);
        if b.len() == 1 + n * n * 4 && n > 1 {
            return Known::Icon(Picture { w: n, h: n, px: b[1..].chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect() });
        }
        // It may have one by now
        let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > Duration::from_secs(7 * 24 * 3600));
        if old { Known::No } else { Known::Nothing }
    }

    /// Has a copy of the program get it, which tells the dock when it's there
    pub fn ask(address: &str) {
        if let Ok(exe) = std::env::current_exe() {
            let mut c = Command::new(exe);
            c.args(["site", address]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            let _ = c.creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).spawn();
        }
    }

    /// What that copy does. Whether there is something new to show.
    pub fn fetch(address: &str) -> bool {
        let Some(site) = Site::read(address) else { return false };
        // Without an answer it's asked again another time
        let Ok((page, at)) = get(&site, MOST) else { return false };
        let named = icons(&String::from_utf8_lossy(&page));
        let mut all: Vec<Site> = named.iter().filter_map(|i| at.link(i)).collect();
        let bare = |s: &Site| s.host.trim_start_matches("www.").to_string();
        // Sent elsewhere, such as to sign in, the icons there are of something else
        let own = if bare(&at) == bare(&site) { all.len() } else { 0 };
        all.splice(own..own, site.link("/favicon.ico"));
        all.extend(at.link("/favicon.ico"));
        let found = all.iter().find_map(|s| desktop::decode(&get(s, MOST).ok()?.0).filter(|p| p.w >= 16 && p.h >= 16));
        let mut out = Vec::new();
        if let Some(p) = &found {
            let p = finish(p);
            out.push((p.w - 1) as u8);
            out.extend(p.px.iter().flatten());
        }
        let f = file(&site);
        let _ = f.parent().map(std::fs::create_dir_all);
        std::fs::write(f, out).is_ok() && found.is_some()
    }

    /// With round corners like the others, if it fills them
    fn finish(p: &Picture) -> Picture {
        let n = p.w.max(p.h).clamp(16, 256);
        let mut out = p.fitted(n);
        if [0, n - 1, n * (n - 1), n * n - 1].iter().all(|i| out.px[*i][3] > 200) {
            let r = n as f32 * 0.22;
            for (i, px) in out.px.iter_mut().enumerate() {
                let from = |v: usize| (r - (v as f32 + 0.5)).max(v as f32 + 0.5 - (n as f32 - r)).max(0.0);
                let (x, y) = (from(i % n), from(i / n));
                let keep = (r + 0.5 - (x * x + y * y).sqrt()).clamp(0.0, 1.0);
                *px = px.map(|c| (c as f32 * keep) as u8);
            }
        }
        out
    }

    struct Handle(*mut c_void);

    impl Handle {
        fn new(h: *mut c_void) -> Result<Self> {
            if h.is_null() { Err(Error::from_thread()) } else { Ok(Self(h)) }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    /// What is there, and where that was in the end
    pub fn get(site: &Site, most: usize) -> Result<(Vec<u8>, Site)> {
        unsafe {
            // Many sites answer only to what calls itself a browser. Nothing about the computer is in it.
            let session = Handle::new(WinHttpOpen(w!("Mozilla/5.0 (compatible; lowdock)"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
            WinHttpSetTimeouts(session.0, 8000, 8000, 8000, 8000)?;
            let port = site.port.unwrap_or(if site.secure { 443 } else { 80 });
            let server = Handle::new(WinHttpConnect(session.0, PCWSTR(wide(&site.host).as_ptr()), port, 0))?;
            let flags = if site.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let request = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), PCWSTR(wide(&site.path).as_ptr()), None, None, std::ptr::null(), flags))?;
            WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
            let (mut status, mut long) = (0u32, 4u32);
            WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut _ as *mut c_void), &mut long, std::ptr::null_mut())?;
            let mut at = [0u16; 4096];
            let mut long = size_of_val(&at) as u32;
            let there = WinHttpQueryOption(request.0, WINHTTP_OPTION_URL, Some(at.as_mut_ptr() as *mut c_void), &mut long).ok();
            let there = there.and_then(|_| Site::read(String::from_utf16_lossy(&at).trim_end_matches('\0'))).unwrap_or(site.clone());
            let (mut out, mut part) = (Vec::new(), vec![0u8; 16384]);
            while status == 200 && out.len() < most {
                let mut got = 0;
                WinHttpReadData(request.0, part.as_mut_ptr() as *mut _, part.len() as u32, &mut got)?;
                if got == 0 {
                    break;
                }
                out.extend_from_slice(&part[..got as usize]);
            }
            Ok((out, there))
        }
    }

    /// Asks real sites: SITES="https://a.com https://b.com"
    #[test]
    #[ignore]
    fn say_sites() {
        use windows::Win32::System::Com::*;
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let to = std::env::var("SITES_TO").unwrap_or_default();
        for a in std::env::var("SITES").unwrap_or_default().split_whitespace() {
            let found = fetch(a);
            let size = if let Known::Icon(p) = known(a) {
                let raw: Vec<u8> = p.px.iter().flat_map(|c| [c[2], c[1], c[0], c[3]]).collect();
                let _ = std::fs::write(format!("{to}/{}_{}.rgba", Site::read(a).unwrap().name(), p.w), raw);
                p.w
            } else {
                0
            };
            println!("site: {a} {found} {size}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_addresses_apart() {
        let s = Site::read("https://www.YouTube.com/feed?x=1#top").unwrap();
        assert_eq!((s.secure, s.host.as_str(), s.port, s.path.as_str()), (true, "www.youtube.com", None, "/feed?x=1"));
        assert_eq!(Site::read("http://localhost:8080").unwrap().name(), "localhost+8080");
        assert_eq!(Site::read("https://a.com?q=1").unwrap().path, "/?q=1");
        for bad in ["", "steam://rungameid/1", "C:\\Games\\a.exe", "https://", "https://../x", "https://a/b:c@", "https://a b.com/", "https://a.com:x/", "file:///c:/x"] {
            let s = Site::read(bad);
            assert!(s.is_none() || s.as_ref().is_some_and(|s| s.host == "a"), "{bad} {s:?}");
        }
    }

    #[test]
    fn follows_links() {
        let at = Site::read("https://a.com/one/two?x=/y").unwrap();
        let to = |l: &str| at.link(l).map(|s| format!("{}{}{}", if s.secure { "s:" } else { "" }, s.host, s.path));
        for (link, there) in [("/i.png", "s:a.com/i.png"), ("i.png?v=2", "s:a.com/one/i.png?v=2"), ("//b.com/i.png", "s:b.com/i.png"), ("http://c.com/i.png", "c.com/i.png")] {
            assert_eq!(to(link).as_deref(), Some(there));
        }
        assert_eq!(to("javascript:x"), None);
    }

    #[test]
    fn finds_the_best_icon() {
        let page = r#"<html><LINK rel="shortcut icon" href="/small.ico"><link rel=icon sizes=96x96 href=/mid.png>
            <link data-x="a>b" rel="icon" type="image/svg+xml" href="/v.svg"><link rel="mask-icon" href="/mask.png">
            <link rel='apple-touch-icon' href='/touch.png?a=1&amp;b=2'><link rel="icon" sizes="512x512" href="/huge.png"><link rel="stylesheet" href="/x.css"#;
        assert_eq!(icons(page), ["/huge.png", "/touch.png?a=1&b=2", "/mid.png", "/small.ico"]);
        for odd in ["", "<link", "<link rel=icon", "<link rel=\"icon\" href=\"", "é<link rel='icon' href='é", "<link href= rel=>"] {
            icons(odd);
        }
    }
}
