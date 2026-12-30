//! dock.json, with the same names as on Linux, and the colours.

use crate::{canvas::Colour, desktop};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    pub path: String,
}

/// A folder of pinned apps on the dock. Its apps are pinned paths, shown in its place instead of one by one.
#[derive(Clone, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    #[serde(default)]
    pub apps: Vec<String>,
}

/// The player pulled off the dock, and where it was put
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Floater {
    pub open: bool,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub pinned: Vec<Pin>,
    pub groups: Vec<Group>,
    pub ignored: Vec<String>,
    pub open_at_login: Vec<String>,
    /// Whether to start with Windows has been answered
    pub asked_login: bool,
    /// The copy of the dock that was told not to start in place of another
    pub not_at_login: String,
    pub folders: Vec<String>,
    #[serde(alias = "recycle_bin")]
    pub trash: bool,
    /// The Start button, while the taskbar is replaced
    pub start: bool,
    /// The dock's own Start menu, not that of Windows
    pub start_menu: bool,
    /// The shape of the Start button: "dock", "orb", "dots", "tiles", "petals", or the path of a picture
    pub start_icon: String,
    /// The Windows key opens it
    pub start_key: bool,
    /// Apps on the Start menu's first page; those on the dock if there are none. "/Name" is a folder there
    pub start_pinned: Vec<String>,
    /// The apps in each folder of the Start menu
    pub start_folders: HashMap<String, Vec<String>>,
    /// The files opened last on the Start menu's first page
    pub start_recent: bool,
    pub search: bool,
    /// Searching finds files in Documents, Downloads and the like too
    pub search_files: bool,
    pub media: bool,
    /// Bars that move with the sound, in the preview of what plays it
    pub visualizer: bool,
    /// The words of the song that plays, from lrclib.net, which is told what song that is
    pub lyrics: bool,
    /// ...and on the dock, for as long as it plays
    pub lyrics_drop: bool,
    /// On a longer end of it: "left", "right" or "both", or "above" it
    pub lyrics_side: String,
    /// The dock's edge moves with the music, and the icons with it
    pub dance: bool,
    pub dance_icons: bool,
    /// Icons spring when clicked, and make room when one is dragged
    pub lively: bool,
    /// A small one that walks, naps and dances on the dock's upper edge
    pub pet: bool,
    /// "cat", "dog", "bunny", "penguin", "duck" or "slime"
    pub pet_kind: String,
    /// Made of squares, as in old games
    pub pet_pixels: bool,
    /// Tells about songs, calls, downloads and the like on a drop that comes out of the dock
    pub live: bool,
    /// Also about the volume when something else changes it
    pub live_volume: bool,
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
    /// Two sets instead: by day and by night, as Windows is light or dark
    pub day_night: bool,
    pub day_colors: HashMap<String, String>,
    pub night_colors: HashMap<String, String>,
    pub opacity: Option<f32>,
    pub glass: bool,
    /// Glass that follows every movement behind it. Windows can only allow that by leaving the dock out of
    /// screen sharing, recordings and screenshots as well.
    #[serde(alias = "live_glass")]
    pub live_glass: bool,
    /// How much there is to see: "full", "light" for slow computers, or "auto", which finds out
    pub effects: String,
    /// Puts the Windows taskbar away while the dock runs
    pub replace_taskbar: bool,
    /// The clock and the system tray, in place of the taskbar's
    pub clock: bool,
    /// Typing with the pointer on the dock starts a search
    pub type_over: bool,
    /// Says so when there is a newer version, which is looked up once a day
    pub updates: bool,
    /// What was copied, in memory only
    pub clipboard: bool,
    pub clipboard_paused: bool,
    /// How busy the processor and memory are
    pub stats: bool,
    /// The weather, from Open-Meteo, for the place below
    pub weather: bool,
    pub weather_place: Option<crate::weather::Place>,
    pub weather_fahrenheit: bool,
    /// Rain, snow or sunlight on the dock's glass, from the weather already fetched
    pub weather_glass: bool,
    /// A shelf that files can be dropped on
    pub shelf: bool,
    /// The player pulled off the dock: whether it is out, and where its body is
    pub floater: Floater,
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
            groups: Vec::new(),
            ignored: Vec::new(),
            open_at_login: Vec::new(),
            asked_login: false,
            not_at_login: String::new(),
            folders: desktop::downloads().into_iter().collect(),
            trash: true,
            start: true,
            start_menu: true,
            start_icon: "dock".into(),
            start_key: true,
            start_pinned: Vec::new(),
            start_folders: HashMap::new(),
            start_recent: true,
            search: true,
            search_files: true,
            media: true,
            visualizer: true,
            lyrics: false,
            lyrics_drop: false,
            lyrics_side: "left".into(),
            dance: false,
            dance_icons: true,
            lively: true,
            pet: false,
            pet_kind: "cat".into(),
            pet_pixels: false,
            live: true,
            live_volume: false,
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
            day_night: false,
            day_colors: HashMap::new(),
            night_colors: HashMap::new(),
            opacity: None,
            glass: true,
            live_glass: false,
            effects: "auto".into(),
            replace_taskbar: true,
            clock: true,
            type_over: true,
            updates: true,
            clipboard: false,
            clipboard_paused: false,
            stats: false,
            weather: false,
            weather_place: None,
            weather_fahrenheit: false,
            weather_glass: false,
            shelf: false,
            floater: Floater { open: false, x: -1.0, y: -1.0 },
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
        c.groups.retain(|g| !g.name.trim().is_empty());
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

    /// The colours in use, while Windows is light or dark
    pub fn own(&self, light: bool) -> &HashMap<String, String> {
        if !self.day_night { &self.colors } else if light { &self.day_colors } else { &self.night_colors }
    }

    pub fn own_mut(&mut self, light: bool) -> &mut HashMap<String, String> {
        if !self.day_night { &mut self.colors } else if light { &mut self.day_colors } else { &mut self.night_colors }
    }

    /// The first time, the colours in use stay for the half of the day that they suit, and the other half gets a preset
    pub fn flip_day_night(&mut self, light: bool) {
        if !self.day_night && self.day_colors.is_empty() && self.night_colors.is_empty() {
            let now = self.colors.clone();
            let bright = now.get("surface").and_then(|c| Colour::parse(c)).map_or(light, |c| c.lightness() > 0.55);
            (self.day_colors, self.night_colors) = if bright { (now, preset(0)) } else { (preset(1), now) };
        }
        self.day_night = !self.day_night;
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
    /// Another beside it, for what shines
    pub accent2: Colour,
    /// The light of the edge while it dances, in the middle and at both ends
    pub glow: Colour,
    pub glow2: Colour,
    pub badge: Colour,
}

impl Theme {
    pub fn all(&self) -> [Colour; 10] {
        [self.surface, self.raised, self.text, self.muted, self.line, self.accent, self.accent2, self.glow, self.glow2, self.badge]
    }

    pub fn of([surface, raised, text, muted, line, accent, accent2, glow, glow2, badge]: [Colour; 10]) -> Self {
        Self { surface, raised, text, muted, line, accent, accent2, glow, glow2, badge }
    }
}

const NAMES: [&str; 7] = ["surface", "raised", "text", "muted", "line", "accent", "accent2"];

/// Offered in the menu and the settings: name, swatch, then the colours in the order above
pub const PRESETS: [(&str, u32, [u32; 7]); 13] = [
    ("Black", 0x000000, [0x000000, 0x1a1a1a, 0xf2f2f2, 0x8a8a8a, 0x3a3a3a, 0xffffff, 0x8ab4ff]),
    ("White", 0xf5f5f7, [0xf5f5f7, 0xffffff, 0x1d1d1f, 0x86868b, 0xc7c7cc, 0x0071e3, 0xa044ff]),
    ("Blue", 0x7db4ff, [0x14233c, 0x203354, 0xdbe6f8, 0x8296b8, 0x34496e, 0x7db4ff, 0x5ff0e0]),
    ("Purple", 0xc8a6ff, [0x251a3a, 0x362750, 0xe8def8, 0x9d8cba, 0x4c3b69, 0xc8a6ff, 0xff8ad8]),
    ("Pink", 0xff9ac4, [0x3a1728, 0x52243a, 0xfbdde9, 0xbd8aa2, 0x6c3750, 0xff9ac4, 0xffb38a]),
    ("Red", 0xff9a92, [0x3b1515, 0x532222, 0xfbdedc, 0xbd8a87, 0x6d3533, 0xff9a92, 0xffc46b]),
    ("Green", 0x86dba6, [0x142a1e, 0x203d2d, 0xd8f0e0, 0x84a892, 0x345542, 0x86dba6, 0xd3f06b]),
    ("Aurora", 0x4ff0b7, [0x0b1626, 0x15263c, 0xe2f4f3, 0x7d9cac, 0x28425a, 0x4ff0b7, 0xa57bff]),
    ("Sunset", 0xff9f5a, [0x2a1220, 0x412034, 0xffe9dd, 0xc08c92, 0x63344a, 0xff9f5a, 0xff4f8b]),
    ("Ocean", 0x3fd5ff, [0x06212b, 0x0f3440, 0xddf5fa, 0x76a2ae, 0x1f505f, 0x3fd5ff, 0x4b7bff]),
    ("Neon", 0xff3fc8, [0x100a1f, 0x1f1538, 0xf4eaff, 0x9184b5, 0x3b2b63, 0xff3fc8, 0x29e7ff]),
    ("Gold", 0xffcf5c, [0x1c1710, 0x2f271b, 0xfaf0dc, 0xa8977a, 0x4f4330, 0xffcf5c, 0xff8f4a]),
    ("Coffee", 0xe8b48a, [0x211813, 0x35281f, 0xf6e9de, 0xa98f7e, 0x543f31, 0xe8b48a, 0xf28f79]),
];

/// Both colours of its swatch, which are the same for the ones that aren't about their accent
pub fn swatch(i: usize) -> (Colour, Colour) {
    let (_, shown, all) = PRESETS[i];
    (Colour::hex(shown), Colour::hex(if shown == all[5] { all[6] } else { shown }))
}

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
        Colour::hsl((hue + ROUND) % 1.0, 0.9, either(0.72, 0.42)).text(),
    ];
    NAMES.iter().map(|n| n.to_string()).zip(all).collect()
}

/// Where the sliders for the hue and the lightness are for these colours, as `palette` takes them
pub fn palette_of(t: &Theme) -> (Option<f32>, f32) {
    let px = [t.accent.2, t.accent.1, t.accent.0, 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    (cover_shades(&[px]).0.map(|s| s.0), t.surface.lightness())
}

/// A colour of a cover: its hue and how strong it is
pub type Shade = (f32, f32);

/// The most vivid colour in a cover, and another that is clearly not the same if it has one. Both are none if it is
/// black and white. Pixels are blue, green, red
pub fn cover_shades(px: &[[u8; 4]]) -> (Option<Shade>, Option<Shade>) {
    const BINS: usize = 24;
    // How much there is of each hue, that as a direction on the wheel, and how strong it is times that
    let mut bins = [[0.0f32; 4]; BINS];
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
        // A little of a vivid colour says more than a lot of a dull one
        let much = chroma * chroma;
        let strong = chroma / (1.0 - (most + least - 1.0).abs()).max(0.001);
        let (sin, cos) = (hue * std::f32::consts::TAU).sin_cos();
        let bin = &mut bins[(hue * BINS as f32) as usize % BINS];
        for (to, v) in bin.iter_mut().zip([1.0, cos, sin, strong]) {
            *to += v * much;
        }
    }
    fn shade(b: &[f32; 4]) -> Shade {
        ((b[2].atan2(b[1]) / std::f32::consts::TAU).rem_euclid(1.0), (b[3] / b[0]).min(1.0))
    }
    // With the ones beside it, as a colour can be on the border of two
    let wide: [[f32; 4]; BINS] = std::array::from_fn(|i| std::array::from_fn(|k| bins[(i + BINS - 1) % BINS][k] + bins[i][k] + bins[(i + 1) % BINS][k]));
    let Some(best) = wide.iter().max_by(|a, b| a[0].total_cmp(&b[0])).filter(|b| b[0] > seen * 0.006) else { return (None, None) };
    let main = shade(best);
    let others = bins.iter().filter(|b| b[0] > (best[0] * 0.08).max(seen * 0.002) && apart(shade(b).0, main.0) > 0.09);
    (Some(main), others.max_by(|a, b| a[0].total_cmp(&b[0])).map(shade))
}

/// How far two hues are from each other, up to a half
fn apart(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    d.min(1.0 - d)
}

/// The colours for a cover: dark enough to read on, and bright enough to be seen
#[derive(Clone, Copy)]
pub struct Cover {
    surface: Colour,
    raised: Colour,
    text: Colour,
    muted: Colour,
    line: Colour,
    accent: Colour,
    accent2: Colour,
}

impl Cover {
    pub fn of(px: &[[u8; 4]]) -> Self {
        let (main, other) = cover_shades(px);
        let (hue, strong) = main.unwrap_or((0.0, 0.0));
        let c = |most: f32, light: f32| Colour::hsl(hue, strong.min(most), light);
        let raised = c(0.42, 0.18);
        let bright = |(hue, strong): Shade| told_apart(Colour::hsl(hue, (strong * 1.25).clamp(0.65, 0.95), 0.7), raised);
        let accent = main.map_or(c(0.0, 0.85), bright);
        Self { surface: c(0.5, 0.11), raised, text: c(0.5, 0.94), muted: c(0.25, 0.65), line: c(0.35, 0.31), accent, accent2: other.map_or_else(|| told_apart(beside(accent), raised), bright) }
    }

    /// For all of the dock, or only for the light of its edge
    pub fn onto(&self, t: &mut Theme, all: bool) {
        (t.glow, t.glow2) = (self.accent, self.accent2);
        if all {
            (t.surface, t.raised, t.text, t.muted, t.line, t.accent, t.accent2) = (self.surface, self.raised, self.text, self.muted, self.line, self.accent, self.accent2);
        }
    }
}

/// A little further round the wheel. Greys stay as they are.
fn beside(c: Colour) -> Colour {
    let (most, least) = (c.0.max(c.1).max(c.2), c.0.min(c.1).min(c.2));
    let (chroma, light) = (most - least, (most + least) / 2.0);
    let strong = chroma / (1.0 - (light * 2.0 - 1.0).abs()).max(0.001);
    if chroma < 0.004 || strong < 0.05 {
        return c;
    }
    let hue = if most == c.0 { ((c.1 - c.2) / chroma).rem_euclid(6.0) } else if most == c.1 { (c.2 - c.0) / chroma + 2.0 } else { (c.0 - c.1) / chroma + 4.0 } / 6.0;
    Colour::hsl((hue + ROUND) % 1.0, strong.min(1.0), light)
}

/// From the accent to the second one: from blue towards cyan, and from purple towards blue
const ROUND: f32 = 0.89;

#[cfg(test)]
mod cover_tests {
    use super::{Colour, Config, Cover, Floater, PRESETS, Theme, apart, beside, contrast, cover_shades, palette, preset, swatch, theme};

    #[test]
    fn remembers_the_floating_player() {
        let mut c = Config::default();
        assert_eq!(c.floater, Floater { open: false, x: -1.0, y: -1.0 });
        c.floater = Floater { open: true, x: 120.0, y: 80.0 };
        let j = serde_json::to_value(&c).unwrap();
        assert_eq!(j["floater"], serde_json::json!({ "open": true, "x": 120.0, "y": 80.0 }));
        let back: Config = serde_json::from_value(j).unwrap();
        assert_eq!(back.floater, c.floater);
    }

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
    fn groups_sit_beside_pinned() {
        let c: Config = serde_json::from_str(r#"{"pinned":[{"name":"A","path":"a"}],"groups":[{"name":"Stuff","apps":["a"]}]}"#).unwrap();
        assert_eq!(c.pinned.len(), 1);
        assert_eq!(c.groups.len(), 1);
        assert_eq!(c.groups[0].name, "Stuff");
        assert_eq!(c.groups[0].apps, vec!["a".to_string()]);
    }

    #[test]
    fn accents_can_be_seen() {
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

    fn hue(c: Colour) -> f32 {
        cover_shades(&[[c.2, c.1, c.0, 1.0].map(|v| (v * 255.0).round() as u8); 9]).0.unwrap().0
    }

    /// What is written, and what is only looked at
    fn readable(t: &Theme, what: &str) {
        for (name, c, least) in [("text", t.text, 9.0), ("muted", t.muted, 3.5), ("accent", t.accent, 4.0), ("accent2", t.accent2, 3.4)] {
            for on in [t.raised, t.surface] {
                assert!(contrast(c, on) >= least - if name == "muted" { 0.3 } else { 0.0 }, "{name} of {what}: {}", contrast(c, on));
            }
        }
    }

    #[test]
    fn sliders_find_their_colours_again() {
        for (hue, light) in [(0.02, 0.05), (0.33, 0.2), (0.6, 0.5), (0.95, 0.9)] {
            let t = theme(&Config { colors: palette(hue, light), ..Default::default() }, (false, 0x3b82f6));
            let (h, l) = super::palette_of(&t);
            assert!((h.unwrap() - hue).abs() < 0.02 && (l - light).abs() < 0.01, "{hue} {light}: {h:?} {l}");
        }
    }

    #[test]
    fn presets_can_be_read() {
        for (i, p) in PRESETS.iter().enumerate() {
            let t = theme(&Config { colors: preset(i), found_colors: Default::default(), ..Config::default() }, (false, 0x0078d4));
            readable(&t, p.0);
            assert_eq!((t.accent2.text(), t.glow.text(), t.glow2.text()), (format!("#{:06x}", p.2[6]), t.accent.text(), t.accent2.text()));
            assert_eq!(swatch(i).0.text(), format!("#{:06x}", p.1));
        }
        assert_eq!((swatch(0).1.text(), swatch(7).1.text()), ("#000000".into(), "#a57bff".into()));
    }

    #[test]
    fn a_second_colour_beside_the_accent() {
        let with = |colors: &[(&str, &str)], found: &[(&str, &str)]| {
            let all = |c: &[(&str, &str)]| c.iter().map(|(n, c)| (n.to_string(), c.to_string())).collect();
            theme(&Config { colors: all(colors), found_colors: all(found), ..Config::default() }, (false, 0x60cdff))
        };
        let blue = Colour::hex(0x3366ff);
        assert!((apart(hue(blue), hue(beside(blue))) - 0.11).abs() < 0.01);
        assert_eq!(beside(Colour::hex(0x808080)).text(), "#808080");
        assert_eq!(with(&[("accent", "#3366ff")], &[]).accent2.text(), beside(blue).text());
        // The accent that is used decides, and not a second one from elsewhere
        assert_eq!(with(&[("accent", "#3366ff")], &[("accent2", "#ff0000")]).accent2.text(), beside(blue).text());
        assert_eq!(with(&[], &[("accent", "#3366ff"), ("accent2", "#ff0000")]).accent2.text(), "#ff0000");
        for (light, accent) in [(false, 0x4549a8), (true, 0xffff00), (false, 0x0078d4)] {
            let t = theme(&Config { found_colors: Default::default(), ..Config::default() }, (light, accent));
            assert!(contrast(t.accent2, t.raised) >= 3.9, "{accent:x}");
        }
        assert_eq!(palette(0.6, 0.1).len(), 7);
    }

    #[test]
    fn finds_the_colours_of_a_cover() {
        let main = |px: &[[u8; 4]]| cover_shades(px).0.map(|c| c.0);
        let near = |px: [u8; 4], hue: f32| apart(main(&[px; 100]).unwrap(), hue) < 0.02;
        assert!(near([255, 60, 10, 255], 0.633)); // blue
        assert!(near([0, 120, 255, 255], 0.078)); // orange
        assert!(near([20, 200, 20, 255], 0.333));
        assert!(near([20, 10, 250, 255], 0.0)); // red, on either side of where the wheel begins
        assert!(main(&[[90, 90, 90, 255]; 100]).is_none());
        assert!(main(&[]).is_none());
        // A little red on black and white is still red, and has nothing beside it
        let mut some = vec![[255u8, 255, 255, 255]; 90];
        some.extend([[20, 20, 220, 255]; 10]);
        assert!(apart(main(&some).unwrap(), 0.0) < 0.02 && cover_shades(&some).1.is_none());
        // Vivid blue rather than more of a dull brown, which is then the second
        let mut two = vec![[60u8, 80, 110, 255]; 75];
        two.extend([[240, 70, 20, 255]; 25]);
        let (a, b) = cover_shades(&two);
        assert!(apart(a.unwrap().0, 0.63) < 0.03 && apart(b.unwrap().0, 0.067) < 0.03, "{a:?} {b:?}");
    }

    #[test]
    fn covers_can_be_read() {
        let base = || theme(&Config { found_colors: Default::default(), ..Config::default() }, (true, 0x0078d4));
        for i in 0..36 {
            for (strong, light) in [(1.0, 0.5), (0.6, 0.3), (0.4, 0.75)] {
                let px = |h: f32| {
                    let c = Colour::hsl(h % 1.0, strong, light);
                    [c.2, c.1, c.0, 1.0].map(|v| (v * 255.0) as u8)
                };
                let h = i as f32 / 36.0;
                let mut t = base();
                Cover::of(&[px(h); 50]).onto(&mut t, true);
                readable(&t, &format!("hue {h}, {strong}, {light}"));
                let mut both = [px(h); 50];
                both[..15].fill(px(h + 0.4));
                Cover::of(&both).onto(&mut t, true);
                readable(&t, &format!("hue {h} with another, {strong}, {light}"));
                assert!(apart(hue(t.accent), hue(t.accent2)) > 0.08, "{h}: {} {}", t.accent.text(), t.accent2.text());
            }
        }
        let mut t = base();
        Cover::of(&[[90, 90, 90, 255]; 50]).onto(&mut t, true);
        readable(&t, "grey");
        // Only the light, where the rest of the dock keeps its own
        let (mut t, own) = (base(), base());
        Cover::of(&[[20, 20, 220, 255]; 50]).onto(&mut t, false);
        assert_eq!((t.surface.text(), t.accent.text(), t.accent2.text()), (own.surface.text(), own.accent.text(), own.accent2.text()));
        assert!(apart(hue(t.glow), 0.0) < 0.02);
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
    let sources = [config.own(light), &config.found_colors];
    let of = |c: &HashMap<String, String>, n: &str| c.get(n).and_then(|c| Colour::parse(c));
    let named = |n: &str| sources.into_iter().find_map(|c| of(c, n));
    let get = |i: usize| named(NAMES[i]).unwrap_or(Colour::hex(base[i]));
    let accent = if named(NAMES[5]).is_some() { get(5) } else { told_apart(get(5), get(1)) };
    // The second goes with the accent of the same source
    let accent2 = sources.into_iter().find_map(|c| of(c, NAMES[6]).or_else(|| of(c, NAMES[5]).map(beside))).unwrap_or_else(|| told_apart(beside(accent), get(1)));
    Theme { surface: get(0), raised: get(1), text: get(2), muted: get(3), line: get(4), accent, accent2, glow: accent, glow2: accent2, badge: named("badge").unwrap_or(Colour::hex(0xff6b5e)) }
}
