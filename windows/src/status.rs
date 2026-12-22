//! The bar in the corner that stands in for the right end of the taskbar: tray icons, network, sound,
//! battery, time and date.

use crate::{
    canvas::{Canvas, Colour, Picture, Rect},
    desktop::Sheet,
    dock::{Dock, present},
    links::{self, By, Links},
    sound, taskbar, tray,
};
use windows::{
    Win32::{
        Foundation::*,
        Globalization::*,
        Networking::NetworkListManager::*,
        System::{Com::*, Power::*, SystemInformation::GetLocalTime},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// How wide each icon's part of the bar is
const SPOT: f32 = 32.0;

#[derive(Clone)]
pub enum Spot {
    Tray(tray::Icon),
    Quick,
    Bluetooth,
    Arrow,
    Sound,
    Clock,
}

pub struct Status {
    pub hwnd: HWND,
    sheet: Option<Sheet>,
    pub at: POINT,
    size: (f32, f32),
    pub behind: Option<(Picture, Picture, (f32, f32))>,
    hits: Vec<(Rect, Spot, String)>,
    pointer: (f32, f32),
    pub hovering: bool,
    net: Option<INetworkListManager>,
    online: bool,
    links: Links,
    battery: Option<(u8, bool)>,
    time: String,
    date: String,
    /// With the year, for when the pointer is on it
    day: String,
    icons: Vec<tray::Icon>,
    pub shown: bool,
    /// Where the dock was when this was last placed
    pub beside: (f32, f32, f32),
    /// The volume it shows, in hundredths, and whether that is muted
    loud: (i32, bool),
    turned: i32,
    /// Whether the drawer with the tray icons is open, and since when the pointer has been away
    expanded: bool,
    left: std::time::Instant,
}

fn say_time() -> String {
    let mut out = [0u16; 128];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&GetLocalTime()), None, Some(&mut out)) };
    String::from_utf16_lossy(&out[..(n as usize).saturating_sub(1)])
}

/// Short, as "Tue, Dec 22" or "Tue 22 Dec", whichever way around is usual here, or all of it
fn say_date(all: bool) -> String {
    let mut out = [0u16; 128];
    let n = unsafe {
        let now = GetLocalTime();
        if all {
            GetDateFormatEx(PCWSTR::null(), DATE_LONGDATE, Some(&now), None, Some(&mut out), None)
        } else {
            let mut usual = [0u16; 80];
            GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTDATE, Some(&mut usual));
            let month_first = usual.iter().find(|c| [b'M', b'd'].map(u16::from).contains(c)) == Some(&(b'M' as u16));
            GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&now), if month_first { w!("ddd, MMM d") } else { w!("ddd d MMM") }, Some(&mut out), None)
        }
    };
    String::from_utf16_lossy(&out[..(n as usize).saturating_sub(1)])
}

impl Status {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            sheet: None,
            at: POINT::default(),
            size: (0.0, 0.0),
            behind: None,
            hits: Vec::new(),
            pointer: (-1.0, -1.0),
            hovering: false,
            net: unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok() },
            online: true,
            links: links::now(),
            battery: None,
            time: String::new(),
            date: String::new(),
            day: String::new(),
            icons: Vec::new(),
            shown: false,
            turned: 0,
            beside: (0.0, 0.0, 0.0),
            loud: (0, false),
            expanded: false,
            left: std::time::Instant::now(),
        }
    }

    /// For a screen where the dock isn't
    pub fn plain(hwnd: HWND) -> Self {
        Self {
            hwnd,
            sheet: None,
            at: POINT::default(),
            size: (0.0, 0.0),
            behind: None,
            hits: Vec::new(),
            pointer: (-1.0, -1.0),
            hovering: false,
            net: None,
            online: true,
            links: links::now(),
            battery: None,
            time: String::new(),
            date: String::new(),
            day: String::new(),
            icons: Vec::new(),
            shown: false,
            turned: 0,
            beside: (0.0, 0.0, 0.0),
            loud: (0, false),
            expanded: false,
            left: std::time::Instant::now(),
        }
    }

    /// Says the same as another
    pub fn same_as(&mut self, o: &Self) {
        (self.online, self.battery, self.time, self.date, self.day, self.icons, self.links) = (o.online, o.battery, o.time.clone(), o.date.clone(), o.day.clone(), o.icons.clone(), o.links.clone());
    }

    /// Closes the drawer and forgets the pointer
    pub fn shut(&mut self) {
        (self.expanded, self.hovering, self.pointer) = (false, false, (-1.0, -1.0));
    }

    /// The bar itself on the screen, as last drawn
    pub fn bar(&self) -> Rect {
        let one = |r: &Rect| (r.x + self.at.x as f32, r.y + self.at.y as f32, r.x + r.w + self.at.x as f32, r.y + r.h + self.at.y as f32);
        let all = self.hits.iter().map(|h| one(&h.0)).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
        all.map_or(Rect::new(0.0, 0.0, 0.0, 0.0), |a| Rect::new(a.0, a.1, a.2 - a.0, a.3 - a.1))
    }

    /// Whether it is in a picture of where it is
    pub fn is_in(&mut self, p: &Picture) -> bool {
        self.sheet.as_mut().is_some_and(|s| crate::desktop::shows(p, s, (0, 0)))
    }

    /// The bar's window on the screen
    pub fn area(&self) -> Rect {
        Rect::new(self.at.x as f32, self.at.y as f32, self.size.0, self.size.1)
    }

    /// Whether anything on it has changed
    fn look(&mut self) -> bool {
        let mut p = SYSTEM_POWER_STATUS::default();
        let battery = unsafe { GetSystemPowerStatus(&mut p).is_ok() }.then_some((p.BatteryLifePercent, p.ACLineStatus == 1)).filter(|b| b.0 <= 100 && p.BatteryFlag & 128 == 0);
        let online = self.net.as_ref().and_then(|n| unsafe { n.IsConnectedToInternet().ok() }).is_none_or(|v| v.as_bool());
        let (time, date, links) = (say_time(), say_date(false), links::now());
        let icons = tray::icons();
        let same = icons.len() == self.icons.len() && icons.iter().zip(&self.icons).all(|(a, b)| a.tip == b.tip && a.picture.as_ref().map(std::sync::Arc::as_ptr) == b.picture.as_ref().map(std::sync::Arc::as_ptr));
        let changed = !same || (battery, online) != (self.battery, self.online) || (&time, &date, &links) != (&self.time, &self.date, &self.links);
        if date != self.date {
            self.day = say_date(true);
        }
        (self.battery, self.online, self.time, self.date, self.icons, self.links) = (battery, online, time, date, icons, links);
        changed
    }
}

/// Where the bar goes, and how large it and its parts are
struct Frame {
    at: POINT,
    w: usize,
    h: usize,
    wide: f32,
    tall: f32,
    margin: f32,
    above: f32,
    clock: f32,
    drawer: Option<(f32, f32)>,
    edge: f32,
    time: std::rc::Rc<Picture>,
    date: std::rc::Rc<Picture>,
}

impl Frame {
    fn area(&self) -> Rect {
        Rect::new(self.at.x as f32, self.at.y as f32, self.w as f32, self.h as f32)
    }
}

impl std::hash::Hash for Status {
    /// What it says
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (self.online, self.battery, &self.time, &self.date, &self.links).hash(h);
        self.icons.iter().for_each(|i| (&i.tip, i.picture.as_ref().map(|p| std::sync::Arc::as_ptr(p) as usize)).hash(h));
    }
}

impl Dock {
    fn has_status(&self) -> bool {
        self.config.replace_taskbar && self.config.clock
    }

    /// A few times a second
    pub fn look_at_status(&mut self) {
        let mut changed = self.status.look();
        let m = self.master();
        let loud = ((m.0 * 100.0).round() as i32, m.1);
        changed |= std::mem::replace(&mut self.status.loud, loud) != loud;
        // Also to take it away, once it is switched off
        if changed && self.has_status() && self.slide > 0.0 || self.status.shown && !self.has_status() {
            self.draw_status();
        }
    }

    pub fn follow_status(&mut self, p: POINT) {
        let s = &mut self.status;
        let new = ((p.x - s.at.x) as f32, (p.y - s.at.y) as f32);
        let over = s.shown && s.hits.first().is_some() && unsafe { WindowFromPoint(p) } == s.hwnd;
        let changed = over != s.hovering || over && new != s.pointer;
        (s.pointer, s.hovering) = (new, over);
        if over {
            s.left = std::time::Instant::now();
        }
        let shut = s.expanded && s.left.elapsed().as_millis() > 1500;
        if shut {
            s.expanded = false;
        }
        if changed || shut {
            self.draw_status();
        }
    }

    /// Where its window belongs on the screen
    pub fn status_area(&mut self) -> Option<Rect> {
        self.has_status().then(|| self.frame().area())
    }

    fn frame(&mut self) -> Frame {
        let s = self.scale;
        let time = self.words.get(&self.status.time.clone(), 15.0 * s, 600);
        let date = self.words.get(&self.status.date.clone(), 11.5 * s, 400);
        // By whole steps, so that it doesn't shift with every minute
        let clock = ((time.w.max(date.w)) as f32 / (8.0 * s)).ceil() * 8.0 * s + 20.0 * s;
        let icons = self.status.icons.len();
        let tray = if icons == 0 { 0.0 } else { SPOT * s };
        let expanded = self.status.expanded && icons > 0;
        let (columns, rows) = (icons.clamp(1, 6), icons.div_ceil(6));
        let drawer = if expanded { (columns as f32 * 36.0 * s + 16.0 * s, rows as f32 * 36.0 * s + 16.0 * s) } else { (0.0, 0.0) };
        let quick = (2 + self.status.battery.is_some() as u8 + self.status.links.bluetooth.is_some() as u8) as f32 * SPOT * s;
        // As high as the dock, so that they are a pair
        let (wide, tall) = (tray + quick + clock + 25.0 * s, self.pill_height().clamp(48.0 * s, 68.0 * s));
        let (margin, above) = (22.0 * s, 64.0 * s + if expanded { drawer.1 + 8.0 * s } else { 0.0 }); // for its shadow, and for names

        let (w, h) = ((wide.max(drawer.0) + margin * 2.0).max(300.0 * s) as usize, (tall + margin + above) as usize);
        let work = self.work;
        let edge = self.margin();
        let mut bottom = work.bottom as f32 - edge;
        // Above the dock if they would meet, also while its icons are enlarged
        let grows = self.icon() * (self.config.scale() - 1.0) * 1.4 + 12.0 * s;
        let dock = self.to_window(self.resting());
        let left = work.right as f32 - edge - wide;
        if self.config.position == "bottom" && self.at.x as f32 + dock.x + dock.w + grows > left {
            bottom -= dock.h + edge;
        }
        // Or beside it, on the right
        let mut right = work.right as f32 - edge;
        if self.config.position == "right" && self.at.y as f32 + dock.y + dock.h + grows > bottom - tall {
            right = self.at.x as f32 + dock.x - 12.0 * s;
        }
        let at = POINT { x: (right - w as f32 + margin) as i32, y: (bottom - tall - above) as i32 };
        Frame { at, w, h, wide, tall, margin, above, clock, drawer: expanded.then_some(drawer), edge, time, date }
    }

    pub fn draw_status(&mut self) {
        if !self.has_status() || self.slide <= 0.0 {
            self.status.behind = None; // there can be something else by the time it is back
            if std::mem::take(&mut self.status.shown) {
                unsafe {
                    let _ = ShowWindow(self.status.hwnd, SW_HIDE);
                }
                self.status.hits.clear();
            }
            return;
        }
        let (s, t) = (self.scale, self.theme());
        let master = self.master();
        let icons = self.status.icons.clone();
        let Frame { at, w, h, wide, tall, margin, above, clock, drawer, edge, time, date } = self.frame();
        let st = &mut self.status;
        (st.at, st.size) = (at, (w as f32, h as f32));
        // It may have moved since the picture of what is behind it was taken
        if st.behind.as_ref().is_some_and(|b| b.2 != (at.x as f32, at.y as f32) || b.0.w != w / 2 || b.0.h != h / 2) {
            self.stale = true;
        }
        let st = &mut self.status;
        let mut sheet = st.sheet.take().filter(|k| (k.w, k.h) == (w, h)).or_else(|| Sheet::new(w, h).ok());
        let Some(sheet_ref) = sheet.as_mut() else { return };
        let was = sheet_ref.used;
        let mut c = Canvas::new(w, h, sheet_ref.pixels(), was);
        let down = (1.0 - self.slide) * (tall + edge + 32.0 * s);
        let r = Rect::new(w as f32 - margin - wide, above + down, wide, tall);
        let drawer = drawer.map(|d| Rect::new(w as f32 - margin - d.0, r.y - d.1 - 8.0 * s, d.0, d.1));

        // Its own picture of what is behind
        let from = |b: (Picture, Picture, (f32, f32)), by: f32| (b.0, b.1, (b.2.0 + by * at.x as f32, b.2.1 + by * at.y as f32));
        let own = self.status.behind.take().map(|b| from(b, -1.0));
        let dock = std::mem::replace(&mut self.behind, own);
        self.paint_status(&mut c, r, &t, &icons, master, &time, &date, clock, drawer);
        self.status.behind = std::mem::replace(&mut self.behind, dock).map(|b| from(b, 1.0));
        sheet_ref.used = c.used;
        self.status.sheet = sheet;
        if let Some(sheet) = &self.status.sheet {
            present(self.status.hwnd, sheet, self.status.at, None);
        }
        if !self.status.shown {
            self.status.shown = true;
            unsafe {
                let _ = ShowWindow(self.status.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(self.status.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    pub fn click_status(&mut self, button: tray::Button) {
        let (x, y) = self.status.pointer;
        let Some(spot) = self.status.hits.iter().find(|h| h.0.holds(x, y)).map(|h| h.1.clone()) else { return };
        match (spot, button) {
            (Spot::Tray(i), b) => {
                let mut p = POINT::default();
                let _ = unsafe { GetCursorPos(&mut p) };
                tray::click(&i, b, p);
            }
            (Spot::Arrow, _) => {
                self.status.expanded = !self.status.expanded;
                self.status.behind = None;
                self.draw_status();
                self.look_again();
            }
            (Spot::Sound, tray::Button::Middle) => self.ask_sound(sound::Ask::MuteAll),
            (Spot::Bluetooth, _) => crate::desktop::open("ms-settings:bluetooth"),
            (Spot::Clock, _) => taskbar::windows_key(Some(VK_N)),
            _ => taskbar::windows_key(Some(VK_A)),
        }
    }

    pub fn scroll_status(&mut self, turn: i32) {
        let (x, y) = self.status.pointer;
        if self.status.hits.iter().any(|h| matches!(h.1, Spot::Sound) && h.0.holds(x, y)) {
            self.status.turned += turn;
            let steps = self.status.turned / 120;
            self.status.turned %= 120;
            if steps != 0 {
                self.ask_sound(sound::Ask::Master(steps as f32 * 0.04));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_status(&mut self, c: &mut Canvas, r: Rect, t: &crate::config::Theme, icons: &[tray::Icon], master: (f32, bool), time: &Picture, date: &Picture, clock: f32, drawer: Option<Rect>) {
        let s = self.scale;
        let solid = if self.config.glass { 0.8 } else { self.config.alpha() };
        self.slab(c, r, 22.0, t.surface, self.config.alpha().max(if self.config.glass { 0.35 } else { 0.0 }), solid);
        let pointer = self.status.pointer;
        let mut hits: Vec<(Rect, Spot, String)> = Vec::new();
        let mut x = r.x + 8.0 * s;
        let mid = r.y + r.h / 2.0;
        let mut spot = |c: &mut Canvas, w: f32, what: Spot, name: String| {
            let at = Rect::new(x, r.y + 6.0 * s, w, r.h - 12.0 * s);
            if self.status.hovering && at.holds(pointer.0, pointer.1) {
                // Round about an icon, and all of the clock
                let over = if matches!(what, Spot::Clock) { at } else { Rect::new(at.x + s, mid - 16.0 * s, w - 2.0 * s, 32.0 * s) };
                c.round(over, 11.0 * s, t.text.alpha(0.14));
            }
            hits.push((at, what, name));
            x += w;
            at.x + w / 2.0
        };
        if !icons.is_empty() {
            let m = spot(c, SPOT * s, Spot::Arrow, if drawer.is_some() { String::new() } else { format!("{} tray icons", icons.len()) });
            let way = if drawer.is_some() { -1.0 } else { 1.0 };
            c.line((m - 5.0 * s, mid + 2.5 * s * way), (m, mid - 2.5 * s * way), 2.0 * s, t.text);
            c.line((m, mid - 2.5 * s * way), (m + 5.0 * s, mid + 2.5 * s * way), 2.0 * s, t.text);
        }
        let (online, links) = (self.status.online, self.status.links.clone());
        let m = spot(c, SPOT * s, Spot::Quick, links.say(online));
        let on = online && links.by != By::Nothing;
        if links.by == By::Cable { cable(c, m, mid, s, t.text, on) } else { network(c, m, mid, s, t.text, on) }
        if links.vpn {
            c.round(Rect::new(m + 4.0 * s, mid + 3.0 * s, 6.0 * s, 6.0 * s), 3.0 * s, t.accent);
        }
        if let Some(names) = &links.bluetooth {
            let m = spot(c, SPOT * s, Spot::Bluetooth, links.say_bluetooth());
            bluetooth(c, m, mid, s, t.text.alpha(if names.is_empty() { 0.6 } else { 1.0 }));
            if !names.is_empty() {
                c.round(Rect::new(m + 6.0 * s, mid + 3.0 * s, 4.0 * s, 4.0 * s), 2.0 * s, t.accent);
            }
        }
        let (loud, muted) = master;
        let m = spot(c, SPOT * s, Spot::Sound, if muted { "Muted".into() } else { format!("Volume {:.0}%", loud * 100.0) });
        speaker(c, m, mid, s, t.text, if muted { 0.0 } else { loud });
        if let Some((n, charging)) = self.status.battery {
            let m = spot(c, SPOT * s, Spot::Quick, format!("Battery {n}%{}", if charging { ", charging" } else { "" }));
            battery(c, m, mid, s, if n <= 20 && !charging { t.badge } else { t.text }, n, charging);
        }
        let day = self.status.day.clone();
        let m = spot(c, clock + 9.0 * s, Spot::Clock, day) + 1.0 * s;
        c.ink(time, m - time.w as f32 / 2.0, mid - time.h as f32 + 3.0 * s, t.text);
        c.ink(date, m - date.w as f32 / 2.0, mid + 2.0 * s, t.text.alpha(0.75));

        if let Some(d) = drawer {
            self.slab(c, d, 16.0, t.raised, 0.72, 0.96);
            for (n, i) in icons.iter().enumerate() {
                let at = Rect::new(d.x + (8.0 + (n % 6) as f32 * 36.0) * s, d.y + (8.0 + (n / 6) as f32 * 36.0) * s, 36.0 * s, 36.0 * s);
                if self.status.hovering && at.holds(pointer.0, pointer.1) {
                    c.round(at.grown(-1.0), 9.0 * s, t.text.alpha(0.14));
                }
                if let Some(p) = &i.picture {
                    c.picture(p, Rect::new(at.x + 8.0 * s, at.y + 8.0 * s, 20.0 * s, 20.0 * s), 1.0);
                }
                hits.push((at, Spot::Tray(i.clone()), i.tip.clone()));
            }
        }

        // The name of what the pointer is on
        let name = hits.iter().find(|h| self.status.hovering && h.0.holds(pointer.0, pointer.1)).filter(|h| !h.2.is_empty()).map(|h| (h.0, h.2.clone()));
        if let Some((at, name)) = name {
            let ink = self.words.within(&name, 12.0 * s, 400, c.w as f32 - 60.0 * s);
            let (lw, lh) = (ink.w as f32 + 22.0 * s, 28.0 * s);
            let l = Rect::new((at.x + at.w / 2.0 - lw / 2.0).clamp(4.0, (c.w as f32 - lw - 22.0 * s).max(4.0)), at.y.min(r.y) - lh - 8.0 * s, lw, lh);
            self.slab(c, l, 14.0, t.raised, 0.72, 0.95);
            c.ink(&ink, l.x + 11.0 * s, l.y + (lh - ink.h as f32) / 2.0, t.text);
        }
        self.status.hits = hits;
    }
}

fn network(c: &mut Canvas, x: f32, y: f32, s: f32, ink: Colour, on: bool) {
    let foot = (x, y + 5.0 * s);
    for (i, far) in [4.5f32, 8.5, 12.5].iter().enumerate() {
        let mut last = None;
        for k in 0..=8 {
            let a = std::f32::consts::FRAC_PI_4 * (k as f32 / 4.0 - 1.0);
            let p = (foot.0 + a.sin() * far * s, foot.1 - a.cos() * far * s);
            if let Some(l) = last {
                c.line(l, p, 1.8 * s, ink.alpha(if on { 1.0 } else { 0.3 - i as f32 * 0.05 }));
            }
            last = Some(p);
        }
    }
    c.round(Rect::new(foot.0 - 1.7 * s, foot.1 - 1.7 * s, 3.4 * s, 3.4 * s), 1.7 * s, ink.alpha(if on { 1.0 } else { 0.4 }));
    if !on {
        c.line((x - 6.0 * s, y - 6.0 * s), (x + 6.0 * s, y + 6.0 * s), 1.8 * s, ink);
    }
}

/// The socket that a cable goes in
fn cable(c: &mut Canvas, x: f32, y: f32, s: f32, ink: Colour, on: bool) {
    let k = ink.alpha(if on { 1.0 } else { 0.4 });
    c.outline(Rect::new(x - 8.5 * s, y - 7.5 * s, 17.0 * s, 15.0 * s), 4.0 * s, 1.7 * s, k);
    for i in [-1.0, 0.0, 1.0] {
        c.round(Rect::new(x + (i * 3.6 - 0.8) * s, y - 4.5 * s, 1.6 * s, 4.0 * s), 0.8 * s, k);
    }
    c.round(Rect::new(x - 3.5 * s, y + 2.4 * s, 7.0 * s, 4.0 * s), 1.2 * s, k);
    if !on {
        c.line((x - 8.0 * s, y - 8.0 * s), (x + 8.0 * s, y + 8.0 * s), 1.8 * s, ink);
    }
}

fn bluetooth(c: &mut Canvas, x: f32, y: f32, s: f32, ink: Colour) {
    let p = [(-4.2, -4.0), (4.2, 3.8), (0.0, 7.8), (0.0, -7.8), (4.2, -3.8), (-4.2, 4.0)].map(|(a, b)| (x + a * s, y + b * s));
    p.windows(2).for_each(|l| c.line(l[0], l[1], 1.6 * s, ink));
}

fn speaker(c: &mut Canvas, x: f32, y: f32, s: f32, ink: Colour, loud: f32) {
    c.round(Rect::new(x - 8.0 * s, y - 2.5 * s, 4.0 * s, 5.0 * s), s, ink);
    c.arrow(x, y - 6.0 * s, -8.0 * s, 12.0 * s, ink);
    if loud <= 0.0 {
        c.line((x + 3.0 * s, y - 3.0 * s), (x + 8.0 * s, y + 3.0 * s), 1.7 * s, ink);
        c.line((x + 3.0 * s, y + 3.0 * s), (x + 8.0 * s, y - 3.0 * s), 1.7 * s, ink);
        return;
    }
    for (i, far) in [4.0f32, 8.0].iter().enumerate() {
        let k = if loud > i as f32 * 0.5 { 1.0 } else { 0.3 };
        let mut last = None;
        for n in 0..=6 {
            let a = std::f32::consts::FRAC_PI_4 * (n as f32 / 3.0 - 1.0);
            let p = (x + a.cos() * far * s, y + a.sin() * far * s);
            if let Some(l) = last {
                c.line(l, p, 1.6 * s, ink.alpha(k));
            }
            last = Some(p);
        }
    }
}

fn battery(c: &mut Canvas, x: f32, y: f32, s: f32, ink: Colour, percent: u8, charging: bool) {
    let r = Rect::new(x - 10.0 * s, y - 5.5 * s, 18.0 * s, 11.0 * s);
    c.outline(r, 3.0 * s, 1.5 * s, ink);
    c.round(Rect::new(r.x + r.w + s, y - 2.0 * s, 2.0 * s, 4.0 * s), s, ink);
    c.round(Rect::new(r.x + 2.5 * s, r.y + 2.5 * s, (13.0 * s * percent as f32 / 100.0).max(s), 6.0 * s), 1.2 * s, ink.alpha(if charging { 0.55 } else { 1.0 }));
    if charging {
        c.line((x + s, y - 6.5 * s), (x - 3.0 * s, y + 0.5 * s), 1.8 * s, ink);
        c.line((x - 3.0 * s, y + 0.5 * s), (x + 1.5 * s, y - 0.5 * s), 1.8 * s, ink);
        c.line((x + 1.5 * s, y - 0.5 * s), (x - 2.0 * s, y + 6.5 * s), 1.8 * s, ink);
    }
}
