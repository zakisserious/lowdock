//! The drop of glass that comes out of the dock to tell about something: what there is to tell, a few times a second,
//! and what is on it.

use super::*;
use crate::{
    calls::{Caller, Calls},
    config::Theme,
    links,
    live::{Arrivals, Blob, Call, Charge, Downloads, GAP, Kind as What, Live, Loud, Notice, Sign, Songs},
    status::{battery, speaker},
    view::Side,
};

pub struct Told {
    live: Live,
    pub blob: Blob,
    /// Where it is in the window, as last drawn
    pub rect: Option<Rect>,
    pub hits: Hits,
    pub over: bool,
    /// It isn't where it should be yet
    pub moving: bool,
    /// Since when the pointer has been away from the whole player
    left: Option<Instant>,
    /// What is already so when the dock starts is no news
    started: Instant,
    songs: Songs,
    loud: Loud,
    charge: Charge,
    arrivals: Arrivals,
    downloads: Downloads,
    call: Call,
    calls: Option<Calls>,
    /// The name of the app, for how many seconds, and whether the microphone is muted
    calling: Option<(String, u32, bool)>,
    /// A call that isn't there, for check.ps1 to take a picture of
    pretend: Option<Caller>,
    /// The same for a song
    pub song: Option<Playing>,
    /// As last shown, for while it goes back in
    shown_volume: (f32, bool),
    shown_note: Option<Notice>,
    /// The picture of what is behind reaches as far up as the drop
    pub deep: bool,
    /// Where the pointer went down on the player, before it is pulled off
    pub press: Option<(f32, f32)>,
}

impl Told {
    pub fn new() -> Self {
        Self {
            live: Live::default(),
            blob: Blob::default(),
            rect: None,
            hits: Vec::new(),
            over: false,
            moving: false,
            left: None,
            started: Instant::now(),
            songs: Songs::default(),
            loud: Loud::default(),
            charge: Charge::default(),
            arrivals: Arrivals::default(),
            downloads: Downloads::default(),
            call: Call::default(),
            calls: None,
            calling: None,
            pretend: None,
            song: None,
            shown_volume: (0.0, false),
            shown_note: None,
            deep: false,
            press: None,
        }
    }

    pub fn holds(&self, (x, y): (f32, f32)) -> bool {
        self.blob.rise.at > 0.5 && self.rect.is_some_and(|r| r.holds(x, y))
    }

    /// Which of its buttons the pointer is on
    pub fn on(&self, (x, y): (f32, f32)) -> Option<usize> {
        self.hits.iter().rposition(|h| h.0.holds(x, y))
    }

    pub fn open_player(&mut self) {
        (self.live.open, self.left) = (true, None);
    }

    fn shows(&self, kind: What) -> bool {
        self.blob.out() && self.blob.kind == kind
    }

    pub fn has_player(&self) -> bool {
        self.shows(What::Player)
    }

    /// The player was taken off the drop, so a click on it no longer opens it
    pub fn took_player(&mut self) {
        self.live.open = false;
        self.press = None;
        self.blob = Blob::default();
        self.rect = None;
    }

    /// What on it changes by itself, as in Dock::marks
    pub fn marks(&self, playing: Option<Playing>) -> Option<(usize, u8, bool)> {
        match self.blob.kind {
            _ if !self.blob.out() => None,
            What::Song => playing.map(|p| (p.title.len() + p.artist.len(), 254, p.art.is_some())),
            What::Player => playing.map(|p| (p.now() as usize, p.can.iter().fold(p.art.is_some() as u8, |n, c| n * 2 + *c as u8), p.playing)),
            What::Call => self.calling.as_ref().map(|c| (c.1 as usize, 255, c.2)),
            _ => None,
        }
    }
}

/// Between what is said and what is only added to it
fn quieter(t: &Theme) -> Colour {
    let mix = |a: f32, b: f32| a + (b - a) * 0.35;
    Colour(mix(t.muted.0, t.text.0), mix(t.muted.1, t.text.1), mix(t.muted.2, t.text.2), 1.0)
}

impl Dock {
    pub fn tell(&mut self, what: Notice, time: u64) {
        if !self.config.live || !self.open {
            return;
        }
        if self.told.live.tell(what, time, Instant::now()) {
            self.told.blob.bounce();
        }
        self.dirty = true;
    }

    /// As it is called in the Start menu, or on the dock
    fn called(&self, program: &str) -> String {
        if let Some(a) = self.installed.iter().chain(&self.pins).find(|a| desktop::same(&a.program, program)) {
            return a.name.clone();
        }
        let path = self.windows.iter().find(|w| w.program == program).map_or(program, |w| w.path.as_str());
        let name = desktop::app_from(path).name;
        let mut letters = name.chars();
        letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
    }

    /// Whether there is anything to tell. A few times a second, and mostly there isn't
    pub fn look_live(&mut self) {
        let now = Instant::now();
        let on = self.config.live && self.open;
        let mut new: Vec<(Notice, u64)> = Vec::new();
        let song = self.playing().filter(|p| p.playing).map(|p| format!("{}\n{}", p.title, p.artist));
        let loud = (on && self.config.live_volume).then(|| self.master());
        let t = &mut self.told;
        if t.songs.next(song, now) {
            new.push((Notice::Song, 4200));
        }
        if t.loud.next(loud, now)
            && let Some((loud, muted)) = loud
        {
            new.push((Notice::Volume(loud, muted), 1500));
        }
        if let Some(n) = t.charge.next(self.status.battery) {
            let charging = matches!(n, Notice::Note(Sign::Battery(_, true), ..));
            new.push((n, if charging { 3000 } else { 6000 }));
        }
        if let Some(names) = links::known().and_then(|l| l.bluetooth)
            && let Some(name) = t.arrivals.next(&names)
        {
            new.push((Notice::Note(Sign::Headphones, name, "Connected".into()), 3600));
        }
        let going: Vec<(String, u32, f32)> = self.badges.iter().filter(|b| b.1.state > 0).filter_map(|(h, b)| Some((self.windows.iter().find(|w| w.handle == *h)?.program.clone(), b.state, b.part))).collect();
        if let Some(program) = t.downloads.next(&going) {
            // That one copies, moves and deletes too
            let title = if program.ends_with("\\explorer.exe") { "Finished" } else { "Download finished" };
            let name = self.called(&program);
            new.push((Notice::Note(Sign::Download, title.into(), name), 4200));
        }
        self.look_for_calls(on, now);

        let ready = now - self.told.started > Duration::from_millis(2500);
        for (what, time) in new.into_iter().filter(|_| ready) {
            self.tell(what, time);
        }
        let t = &mut self.told;
        if !on {
            t.live.dismiss();
            t.live.open &= self.open;
        }
        t.live.go(t.over, now);
        // The whole player goes once the pointer has left it
        if t.live.open && !t.over {
            t.live.open = t.left.get_or_insert(now).elapsed() < Duration::from_millis(700);
        } else {
            t.left = None;
        }
    }

    fn look_for_calls(&mut self, on: bool, now: Instant) {
        if on && self.told.calls.is_none() {
            self.told.calls = Some(Calls::start());
        }
        if let Some(c) = &mut self.told.calls {
            c.look(on);
        }
        // Out of sight it isn't looked for, so one that is still there by then has gone on
        if !on {
            return;
        }
        let caller = self.told.pretend.clone().or_else(|| self.told.calls.as_ref().and_then(Calls::now));
        let time = self.told.call.next(caller.as_ref().map(|c| c.program.as_str()), now);
        self.told.calling = caller.zip(time).map(|(c, time)| (self.called(&c.program), time, c.silent));
    }

    /// Each frame. While it rests this only finds out that there is nothing to do.
    pub fn follow_live(&mut self, step: f32) {
        let scrolled = self.sounds.scrolled.lock().unwrap().take();
        if let Some((loud, muted)) = scrolled {
            self.tell(Notice::Volume(loud, muted), 1500);
        }
        let free = self.open && !self.popup_open() && !self.keys && !self.files_over && self.drag.is_none() && self.resize.is_none() && self.panel.is_none() && !self.float.pulling && self.float.morph.is_none();
        if (self.told.live.open || self.told.live.notice == Some(Notice::Song)) && self.playing().is_none() {
            self.told.live.open = false;
            if self.told.live.notice == Some(Notice::Song) {
                self.told.live.dismiss();
            }
        }
        self.told.live.open &= free;
        let kind = match free.then(|| self.told.live.kind(self.told.calling.is_some())) {
            Some(What::Nothing) if self.words_above() => What::Words,
            Some(k) if self.config.live || k == What::Player => k,
            _ => What::Nothing,
        };
        if kind == What::Nothing && !self.told.blob.out() {
            self.told.moving = false;
            if self.told.rect.take().is_some() {
                self.told.over = false;
                self.dirty = true;
            }
            return;
        }
        let size = self.drop_size(kind);
        // Out of the way of what the pointer is on, and of its name
        let grown = if self.engaged() && !self.told.over { self.icon() / self.scale * (self.config.scale() - 1.0) * self.mag + if self.hot().is_some() { 34.0 } else { 0.0 } } else { 0.0 };
        self.told.moving = self.told.blob.follow(kind, size, GAP + grown, step);
        self.dirty |= self.told.moving;
    }

    /// How large it would like to be, on a screen at 100%
    fn drop_size(&mut self, kind: What) -> (f32, f32) {
        let s = self.scale;
        let mut wide = |text: &str, size: f32, weight: i32| self.words.within(text, size * s, weight, 260.0 * s).w as f32 / s;
        match kind {
            What::Nothing => (self.told.blob.across.at, self.told.blob.tall.at),
            What::Volume => (212.0, 40.0),
            What::Words => self.words_size(),
            What::Player => (338.0, 108.0),
            What::Song => {
                let p = self.playing();
                let mut wide = |text: &str, size: f32, weight: i32| self.words.within(text, size * s, weight, 260.0 * s).w as f32 / s;
                let most = p.map_or(0.0, |p| wide(&p.title, 13.0, 600).max(wide(&p.artist, 12.0, 400)));
                ((70.0 + most).min(300.0), 54.0)
            }
            What::Note => match &self.told.live.notice {
                Some(Notice::Note(_, title, text)) => ((62.0 + wide(title, 13.0, 600).max(wide(text, 12.0, 400))).min(320.0), 50.0),
                _ => (120.0, 50.0),
            },
            What::Call => {
                let Some((name, time, _)) = &self.told.calling else { return (120.0, 40.0) };
                (26.0 + 8.0 + 9.0 + wide(name, 13.0, 600).min(120.0) + 9.0 + wide(&steady(*time), 13.0, 400) + 9.0 + 28.0, 40.0)
            }
        }
    }

    /// Where it is, in the window, on a dock that is here as it is laid out
    pub fn place_drop(&mut self, pill: &Rect, g: &Geometry) -> Option<Rect> {
        let music = matches!(self.told.blob.kind, What::Song | What::Player | What::Volume | What::Words);
        let from = self.items.iter().position(|i| music && i.kind == Kind::Media).map_or(pill.x + pill.w / 2.0, |i| g.left + g.centres[i]);
        let lift = |part: f32| if self.dance.amount > 0.0 { self.dance.at(part) * self.leap() } else { 0.0 };
        let r = self.told.blob.place(pill, from, self.sideways(), lift, self.scale).map(|r| self.to_window(r));
        self.told.rect = r;
        r
    }

    /// What is on it, over the glass
    pub fn draw_drop(&mut self, c: &mut Canvas, t: &Theme) {
        let Some(r) = self.told.rect else { return };
        let mut hits: Hits = Vec::new();
        let (s, k) = (self.scale, self.told.blob.ink());
        let (w, h) = (self.told.blob.across.at * s, self.told.blob.tall.at * s);
        let (x, mid) = (r.x + (r.w - w) / 2.0, r.y + r.h / 2.0);
        let (ink, quiet) = (t.text.alpha(k), quieter(t).alpha(k));
        let two = |d: &mut Self, c: &mut Canvas, from: f32, most: f32, title: &str, text: &str| {
            d.say(c, title, from, mid - if text.is_empty() { 0.0 } else { 9.0 * s }, 13.0, 600, ink, most, Side::Left);
            if !text.is_empty() {
                d.say(c, text, from, mid + 9.0 * s, 12.0, 400, quiet, most, Side::Left);
            }
        };
        match self.told.blob.kind {
            _ if k <= 0.0 => {}
            What::Nothing => {}
            What::Song => {
                if let Some(p) = self.playing() {
                    let art = Rect::new(x + 8.0 * s, mid - 19.0 * s, 38.0 * s, 38.0 * s);
                    match &p.art {
                        Some(a) => c.framed(a, art, 11.0 * s, k),
                        None => {
                            c.round(art, 11.0 * s, t.raised.alpha(k));
                            self.say(c, "\u{266a}", art.x + art.w / 2.0, mid, 18.0, 400, t.muted.alpha(k), art.w, Side::Middle);
                        }
                    }
                    two(self, c, x + 55.0 * s, w - 69.0 * s, &p.title, &p.artist);
                }
            }
            What::Volume => {
                if let Some(Notice::Volume(loud, muted)) = self.told.live.notice {
                    self.told.shown_volume = (loud, muted);
                }
                let (loud, muted) = self.told.shown_volume;
                speaker(c, x + 23.0 * s, mid, s, ink, if muted { 0.0 } else { loud });
                let bar = Rect::new(x + 42.0 * s, mid - 3.0 * s, w - 94.0 * s, 6.0 * s);
                c.round(bar, 3.0 * s, t.text.alpha(0.2 * k));
                let full = Rect::new(bar.x, bar.y, (bar.w * loud).max(bar.h), bar.h);
                if muted || k < 1.0 { c.round(full, 3.0 * s, t.accent.alpha(if muted { 0.4 * k } else { k })) } else { c.round_between(full, 3.0 * s, t.accent2, t.accent) }
                let says = self.words.get(&format!("{:.0}", loud * 100.0), 13.0 * s, 600);
                c.ink(&says, x + w - 14.0 * s - says.w as f32, mid - says.h as f32 / 2.0, ink);
            }
            What::Note => {
                if let Some(n @ Notice::Note(..)) = &self.told.live.notice {
                    self.told.shown_note = Some(n.clone());
                }
                if let Some(Notice::Note(sign, title, text)) = self.told.shown_note.clone() {
                    let at = x + 26.0 * s;
                    match sign {
                        Sign::Download => self.glyph(c, '\u{e896}', at, mid, 19.0, ink),
                        Sign::Timer => self.glyph(c, '\u{e916}', at, mid, 19.0, ink),
                        Sign::Hint => self.glyph(c, '\u{e946}', at, mid, 19.0, ink),
                        Sign::Headphones => self.glyph(c, '\u{e7f6}', at, mid, 19.0, ink),
                        Sign::Battery(full, charging) => battery(c, at, mid, s, if charging { ink } else { t.badge.alpha(k) }, full, charging),
                    }
                    two(self, c, x + 48.0 * s, w - 62.0 * s, &title, &text);
                }
            }
            What::Call => {
                if let Some((name, time, silent)) = self.told.calling.clone() {
                    // It blinks slowly, with the seconds, which costs nothing more
                    let dot = if silent { t.muted } else { Colour::hex(0x3ddc84) };
                    c.round(Rect::new(x + 13.0 * s, mid - 4.0 * s, 8.0 * s, 8.0 * s), 4.0 * s, dot.alpha(if silent || time % 2 == 0 { k } else { 0.55 * k }));
                    let from = x + 30.0 * s;
                    let wide = self.say(c, &name, from, mid, 13.0, 600, ink, 120.0 * s, Side::Left);
                    self.say(c, &search::clock(time), from + wide + 9.0 * s, mid, 13.0, 400, ink, 100.0 * s, Side::Left);
                    let b = Rect::new(x + w - 41.0 * s, mid - 14.0 * s, 28.0 * s, 28.0 * s);
                    let on_badge = if t.badge.lightness() > 0.6 { Colour::hex(0x111114) } else { Colour::hex(0xffffff) };
                    c.round(b, 14.0 * s, if silent { t.badge.alpha(k) } else { t.text.alpha(k * if self.over(&b) { 0.22 } else { 0.12 }) });
                    let sign = if silent { on_badge.alpha(k) } else { ink };
                    let (bx, by) = (b.x + 14.0 * s, mid);
                    self.glyph(c, '\u{e720}', bx, by, 14.0, sign);
                    if silent {
                        c.line((bx - 6.5 * s, by - 6.5 * s), (bx + 6.5 * s, by + 6.5 * s), 1.7 * s, sign);
                    }
                    hits.push((b, Do::Microphone));
                }
            }
            What::Words => self.draw_words(c, Rect::new(x + 22.0 * s, mid - h / 2.0 + 3.0 * s, w - 44.0 * s, h - 4.0 * s), true, false, k, t),
            // Its buttons have no way to be half there
            What::Player if k < 0.6 => {}
            What::Player => self.draw_player(c, x + 4.0 * s, mid - h / 2.0 + 2.0 * s, t, &mut hits, 0.0, true),
        }
        self.told.hits = hits;
    }

    /// Clicked where the pointer is
    pub fn click_drop(&mut self) {
        self.dirty = true;
        if let Some(hit) = self.told.on(self.pointer).map(|i| self.told.hits[i].clone()) {
            return self.click_on(hit);
        }
        match self.told.blob.kind {
            What::Song | What::Words => self.told.open_player(),
            What::Note => self.told.live.dismiss(),
            _ => {}
        }
    }

    /// Right-clicked: enough of that
    pub fn wipe_drop(&mut self) {
        self.told.live.open = false;
        self.told.live.dismiss();
        self.dirty = true;
    }

    pub fn mute_microphone(&mut self) {
        if let Some(p) = &mut self.told.pretend {
            p.silent = !p.silent;
        } else if let Some(c) = &self.told.calls {
            c.mute();
        }
        if let Some(c) = &mut self.told.calling {
            c.2 = !c.2;
        }
    }

    /// Something that didn't happen, for check.ps1 to see what it looks like
    pub fn pretend(&mut self, n: isize) {
        match n {
            0 => self.tell(Notice::Note(Sign::Headphones, "WH-1000XM5".into(), "Connected".into()), 3600),
            1 => self.tell(Notice::Song, 4200),
            2 => self.tell(Notice::Volume(0.64, false), 1500),
            3 => self.told.pretend = Some(Caller { program: "c:\\windows\\system32\\notepad.exe".into(), silent: false }),
            4 => self.tell(Notice::Note(Sign::Battery(19, false), "Battery low".into(), "19% left".into()), 6000),
            5 => self.told.song = Some(Playing::pretend()),
            6 => self.sky.pretend = Some("rain"),
            7 => self.sky.pretend = Some("snow"),
            8 => self.sky.pretend = Some("sun"),
            _ => {
                (self.told.pretend, self.told.song) = (None, None);
                self.sky.pretend = None;
            }
        }
        if (6..=8).contains(&n) || n < 0 || n > 8 {
            self.dirty = true;
        }
    }
}

/// As wide as any time that is as long, so that the drop doesn't tremble with the seconds
fn steady(time: u32) -> String {
    search::clock(time).chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect()
}
