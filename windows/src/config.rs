//! dock.json, with the same names as on Linux, and the colours.

use crate::{canvas::Colour, desktop};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub pinned: Vec<Pin>,
    pub ignored: Vec<String>,
    pub open_at_login: Vec<String>,
    /// Whether to start with Windows has been answered
    pub asked_login: bool,
    pub folders: Vec<String>,
    #[serde(alias = "recycle_bin")]
    pub trash: bool,
    /// The Start button, while the taskbar is replaced
    pub start: bool,
    /// The dock's own Start menu, not that of Windows
    pub start_menu: bool,
    /// The Windows key opens it
    pub start_key: bool,
    pub search: bool,
    /// Searching finds files in Documents, Downloads and the like too
    pub search_files: bool,
    pub media: bool,
    /// Bars that move with the sound, in the preview of what plays it
    pub visualizer: bool,
    /// The dock's edge moves with the music, and the icons with it
    pub dance: bool,
    pub dance_icons: bool,
    /// Takes the colours of what's playing from its cover
    pub music_colors: bool,
    /// USB sticks and the like, while they are in
    pub drives: bool,
    pub sounds: bool,
    pub attention: bool,
    pub auto_hide: bool,
    /// With hiding off, keep windows off the dock instead of floating over them
    pub make_room: bool,
    pub position: String,
    /// On every screen, not only where the pointer was last
    pub every_screen: bool,
    /// Apps that aren't kept in the dock are only on the screen their windows are on
    pub own_windows: bool,
    pub show_on_empty: bool,
    #[serde(alias = "icon_size")]
    pub icon_size: f32,
    pub magnify: bool,
    pub magnification: f32,
    pub previews: bool,
    pub colors: HashMap<String, String>,
    pub opacity: Option<f32>,
    pub glass: bool,
    /// Glass that follows every movement behind it. Windows can only allow that by leaving the dock out of
    /// screen sharing, recordings and screenshots as well.
    #[serde(alias = "live_glass")]
    pub live_glass: bool,
    /// Puts the Windows taskbar away while the dock runs
    pub replace_taskbar: bool,
    /// The clock and the system tray, in place of the taskbar's
    pub clock: bool,
    /// Typing with the pointer on the dock starts a search
    pub type_over: bool,
    /// Says so when there is a newer version, which is looked up once a day
    pub updates: bool,
    /// From 0.1: "dodge", "always" or "hide"
    /// From colors.json, which other programs can write
    #[serde(skip)]
    pub found_colors: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stay: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pinned: Vec::new(),
            ignored: Vec::new(),
            open_at_login: Vec::new(),
            asked_login: false,
            folders: desktop::downloads().into_iter().collect(),
            trash: true,
            start: true,
            start_menu: true,
            start_key: true,
            search: true,
            search_files: true,
            media: true,
            visualizer: true,
            dance: false,
            dance_icons: true,
            music_colors: false,
            drives: true,
            sounds: true,
            attention: true,
            auto_hide: true,
            make_room: false,
            position: "bottom".into(),
            every_screen: true,
            own_windows: true,
            show_on_empty: true,
            icon_size: 52.0,
            magnify: true,
            magnification: 1.6,
            previews: true,
            colors: HashMap::new(),
            opacity: None,
            glass: true,
            live_glass: false,
            replace_taskbar: true,
            clock: true,
            type_over: true,
            updates: true,
            found_colors: found_colors(&std::fs::read_to_string(desktop::config_dir().join(COLOURS)).unwrap_or_default()),
            stay: None,
        }
    }
}

/// Colours beside the settings, as matugen and the like write them
pub fn found_colors(s: &str) -> HashMap<String, String> {
    serde_json::from_str(s.trim_start_matches('\u{feff}')).unwrap_or_default()
}

/// In the folder of the settings
pub const FILE: &str = "dock.json";
pub const COLOURS: &str = "colors.json";

impl Config {
    pub fn load() -> Self {
        let file = desktop::config_dir().join(FILE);
        let mut c = Self::open(&file).unwrap_or_else(|| {
            let c = Self { pinned: desktop::taskbar().into_iter().map(|a| Pin { name: a.name, path: a.path }).collect(), ..Self::default() };
            c.save();
            c
        });
        if let Some(stay) = c.stay.take() {
            (c.auto_hide, c.show_on_empty) = (stay != "always", stay != "hide");
        }
        c.folders.iter_mut().for_each(|f| *f = f.replace('/', "\\")); // which only some of Windows takes
        c.icon_size = c.icon_size.clamp(28.0, 96.0);
        c.magnification = c.magnification.clamp(1.0, 2.2);
        c
    }

    /// None if there is no such file yet
    fn open(file: &std::path::Path) -> Option<Self> {
        use std::io::ErrorKind::*;
        let mut read = std::fs::read_to_string(file);
        for _ in 0..5 {
            // Something else may just have it open
            if read.as_ref().map_or_else(|e| matches!(e.kind(), NotFound | InvalidData), |_| true) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            read = std::fs::read_to_string(file);
        }
        let read = match read {
            Err(e) if e.kind() == NotFound => return None,
            Err(e) => Err(e.to_string()),
            Ok(s) => serde_json::from_str(s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string()),
        };
        Some(read.unwrap_or_else(|e| {
            // Keep a file that was edited by hand and has a mistake in it, or was saved as something else than UTF-8
            let _ = std::fs::copy(file, file.with_extension("json.broken"));
            eprintln!("lowdock: {}: {e}", file.display());
            Self::default()
        }))
    }

    /// The settings if the file, which holds `s`, has been edited since it held `last`
    pub fn edited(&self, s: String, last: &mut String) -> Option<Self> {
        if s.is_empty() || s == *last {
            return None;
        }
        let old = std::mem::replace(last, s);
        // Not what the dock itself has just saved, nor half a file
        if old.is_empty() || serde_json::to_string_pretty(self).is_ok_and(|mine| mine == *last) || serde_json::from_str::<Self>(last.trim_start_matches('\u{feff}')).is_err() {
            return None;
        }
        Some(Self::load())
    }

    pub fn save(&self) {
        let dir = desktop::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let (new, file) = (dir.join("dock.json.new"), dir.join(FILE));
        if let Ok(s) = serde_json::to_string_pretty(self)
            && std::fs::write(&new, s).is_ok()
        {
            let _ = std::fs::rename(new, file);
        }
    }

    pub fn scale(&self) -> f32 {
        if self.magnify { self.magnification.max(1.0) } else { 1.0 }
    }

    /// 0 solid, 1 see-through, 2 liquid glass
    pub fn look(&self) -> usize {
        if self.glass { 2 } else { (self.opacity.unwrap_or(1.0) < 1.0) as usize }
    }

    pub fn set_look(&mut self, look: usize) {
        self.glass = look == 2;
        self.opacity = [Some(1.0), Some(0.65), None][look];
    }

    pub fn alpha(&self) -> f32 {
        self.opacity.unwrap_or(if self.glass { 0.3 } else { 1.0 }).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub surface: Colour,
    pub raised: Colour,
    pub text: Colour,
    pub muted: Colour,
    pub line: Colour,
    pub accent: Colour,
    pub badge: Colour,
}

const NAMES: [&str; 6] = ["surface", "raised", "text", "muted", "line", "accent"];

/// Offered in the menu and the settings: name, swatch, then the colours in the order above
pub const PRESETS: [(&str, u32, [u32; 6]); 7] = [
    ("Black", 0x000000, [0x000000, 0x1a1a1a, 0xf2f2f2, 0x8a8a8a, 0x3a3a3a, 0xffffff]),
    ("White", 0xf5f5f7, [0xf5f5f7, 0xffffff, 0x1d1d1f, 0x86868b, 0xc7c7cc, 0x0071e3]),
    ("Blue", 0x7db4ff, [0x14233c, 0x203354, 0xdbe6f8, 0x8296b8, 0x34496e, 0x7db4ff]),
    ("Purple", 0xc8a6ff, [0x251a3a, 0x362750, 0xe8def8, 0x9d8cba, 0x4c3b69, 0xc8a6ff]),
    ("Pink", 0xff9ac4, [0x3a1728, 0x52243a, 0xfbdde9, 0xbd8aa2, 0x6c3750, 0xff9ac4]),
    ("Red", 0xff9a92, [0x3b1515, 0x532222, 0xfbdedc, 0xbd8a87, 0x6d3533, 0xff9a92]),
    ("Green", 0x86dba6, [0x142a1e, 0x203d2d, 0xd8f0e0, 0x84a892, 0x345542, 0x86dba6]),
];

pub fn preset(i: usize) -> HashMap<String, String> {
    NAMES.iter().zip(PRESETS[i].2).map(|(n, c)| (n.to_string(), format!("#{c:06x}"))).collect()
}

/// A whole set of colours from one hue and how light the dock should be
pub fn palette(hue: f32, light: f32) -> HashMap<String, String> {
    let dark = light < 0.55;
    let either = |a: f32, b: f32| if dark { a } else { b };
    let c = |s, l| Colour::hsl(hue, s, l).text();
    let all = [
        c(0.45, light),
        c(0.38, light + either(0.08, 0.06)),
        c(0.4, either(0.93, 0.12)),
        c(0.22, light + either(0.45, -0.4)),
        c(0.3, light + either(0.18, -0.16)),
        c(0.9, either(0.76, 0.38)),
    ];
    NAMES.iter().map(|n| n.to_string()).zip(all).collect()
}

/// The strongest colour in a cover, as a hue, or none if it is black and white. Pixels are blue, green, red
pub fn cover_hue(px: &[[u8; 4]]) -> Option<f32> {
    let mut bins = [(0.0f32, 0.0f32); 24]; // how much there is, and its hue times that
    let mut seen = 0.0;
    for p in px.iter().step_by((px.len() / 4000).max(1)) {
        let [b, g, r] = [p[0], p[1], p[2]].map(|c| c as f32 / 255.0);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = most - least;
        seen += 1.0;
        if chroma < 0.12 {
            continue;
        }
        let hue = if most == r { ((g - b) / chroma).rem_euclid(6.0) } else if most == g { (b - r) / chroma + 2.0 } else { (r - g) / chroma + 4.0 } / 6.0;
        let bin = &mut bins[(hue * 24.0) as usize % 24];
        *bin = (bin.0 + chroma, bin.1 + hue * chroma);
    }
    let best = bins.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    (best.0 > seen * 0.02).then(|| best.1 / best.0)
}

#[cfg(test)]
mod cover_tests {
    use super::{Config, cover_hue};

    #[test]
    fn keeps_a_file_it_cannot_read() {
        let dir = std::env::temp_dir().join(format!("lowdock-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, broken) = (dir.join("dock.json"), dir.join("dock.json.broken"));
        assert!(Config::open(&file).is_none()); // the first time
        assert!(!file.exists() && !broken.exists());
        let text = r#"{ "iconSize": 40 }"#;
        std::fs::write(&file, text).unwrap();
        assert_eq!(Config::open(&file).unwrap().icon_size, 40.0);
        assert!(!broken.exists());
        // As Windows PowerShell saves it, in an old code page, and with a mistake in it
        let wide = [0xfeffu16].into_iter().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        for bad in [wide, b"{ \"position\": \"\xe9\" }".to_vec(), b"{ \"iconSize\": ".to_vec()] {
            std::fs::write(&file, &bad).unwrap();
            assert_eq!(Config::open(&file).unwrap().icon_size, Config::default().icon_size);
            assert_eq!((std::fs::read(&file).unwrap(), std::fs::read(&broken).unwrap()), (bad.clone(), bad));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn accents_can_be_seen() {
        use super::{contrast, theme};
        for (light, accent) in [(false, 0x4549a8), (false, 0x000000), (true, 0xffff00), (true, 0xffffff), (false, 0x0078d4)] {
            let t = theme(&Config::default(), (light, accent));
            assert!(contrast(t.accent, t.raised) >= 4.0, "{accent:x}");
        }
        // One that can be seen already, or was chosen, stays as it is
        assert_eq!(theme(&Config { found_colors: Default::default(), ..Config::default() }, (false, 0x60cdff)).accent.text(), "#60cdff");
        let mut own = Config::default();
        own.colors.insert("accent".into(), "#202020".into());
        assert_eq!(theme(&own, (false, 0x60cdff)).accent.text(), "#202020");
    }

    #[test]
    fn finds_the_colour_of_a_cover() {
        let near = |px: [u8; 4], hue: f32| (cover_hue(&[px; 100]).unwrap() - hue).abs() < 0.02;
        assert!(near([255, 60, 10, 255], 0.633)); // blue
        assert!(near([0, 120, 255, 255], 0.078)); // orange
        assert!(near([20, 200, 20, 255], 0.333));
        assert!(cover_hue(&[[90, 90, 90, 255]; 100]).is_none());
        assert!(cover_hue(&[]).is_none());
        // A little red on black and white is still red
        let mut some = vec![[255u8, 255, 255, 255]; 90];
        some.extend([[20, 20, 220, 255]; 10]);
        assert!(cover_hue(&some).unwrap() < 0.02);
    }
}

/// How light it looks, 0 to 1
fn luminance(c: Colour) -> f32 {
    let l = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * l(c.0) + 0.7152 * l(c.1) + 0.0722 * l(c.2)
}

pub fn contrast(a: Colour, b: Colour) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The accent of Windows can be nearly as dark as a dark dock. This is the same hue, as much lighter or darker
/// as it takes to see the small marks that are drawn in it.
fn told_apart(accent: Colour, on: Colour) -> Colour {
    let to = if luminance(on) < 0.18 { 1.0 } else { 0.0 };
    let mix = |k: f32| Colour(accent.0 + (to - accent.0) * k, accent.1 + (to - accent.1) * k, accent.2 + (to - accent.2) * k, 1.0);
    (0..=20).map(|i| mix(i as f32 / 20.0)).find(|c| contrast(*c, on) >= 4.0).unwrap_or(accent)
}

/// Windows' own light or dark and accent, with the user's colours over them
pub fn theme(config: &Config, (light, accent): (bool, u32)) -> Theme {
    let base: [u32; 6] = if light { [0xf5f5f7, 0xffffff, 0x1d1d1f, 0x6e6e73, 0xc7c7cc, accent] } else { [0x17171b, 0x26262c, 0xf0f0f3, 0x9a9aa4, 0x44444e, accent] };
    let named = |n: &str| [&config.colors, &config.found_colors].into_iter().find_map(|c| c.get(n).and_then(|c| Colour::parse(c)));
    let get = |i: usize| named(NAMES[i]).unwrap_or(Colour::hex(base[i]));
    Theme { surface: get(0), raised: get(1), text: get(2), muted: get(3), line: get(4), accent: if named(NAMES[5]).is_some() { get(5) } else { told_apart(get(5), get(1)) }, badge: named("badge").unwrap_or(Colour::hex(0xff6b5e)) }
}
