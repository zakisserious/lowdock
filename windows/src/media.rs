//! What's playing, from the same place as the volume flyout. On a thread of its own, as Windows answers
//! these questions in its own time.

use crate::{canvas::Picture, desktop};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status},
    Storage::Streams::DataReader,
    Win32::System::Com::*,
    core::Result,
};

#[derive(Clone)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    pub position: f32,
    pub length: f32,
    pub can: [bool; 4], // previous, play or pause, next, seek
    pub art: Option<Arc<Picture>>,
    at: Instant,
}

impl Playing {
    /// A song that doesn't play, for check.ps1
    pub fn pretend() -> Self {
        Self { title: "Tea Time".into(), artist: "The Kettles".into(), app: String::new(), playing: true, position: 0.0, length: 180.0, can: [true; 4], art: None, at: Instant::now() }
    }

    pub fn now(&self) -> f32 {
        let since = if self.playing { self.at.elapsed().as_secs_f32() } else { 0.0 };
        (self.position + since).min(self.length)
    }

    /// How it will be once a player has done this, if that can be known
    fn after(&self, a: &Ask) -> Option<Self> {
        let (playing, position) = match a {
            Ask::Toggle => (!self.playing, self.now()),
            Ask::Seek(t) => (self.playing, *t),
            _ => return None,
        };
        Some(Self { playing, position, at: Instant::now(), ..self.clone() })
    }

    /// Players take a moment to say that they did what was asked. Until then this shows what will be.
    fn settle(&mut self, wanted: &Self) {
        let same = self.app == wanted.app && self.title == wanted.title && self.artist == wanted.artist;
        if same && (self.playing != wanted.playing || (self.now() - wanted.now()).abs() > 1.5) {
            (self.playing, self.position, self.at) = (wanted.playing, wanted.position, wanted.at);
        }
    }
}

/// How long a player gets for that
const SETTLES: Duration = Duration::from_millis(650);

pub enum Ask {
    Previous,
    Toggle,
    Next,
    Seek(f32),
    /// Only to look again
    Wake,
}

/// Which player, what of it, and how it will be after that
type Asked = (Option<String>, Ask, Option<Playing>);

pub struct Media {
    pub now: Arc<Mutex<Option<Playing>>>,
    /// Every player, while the dock is in use
    pub all: Arc<Mutex<Vec<Playing>>>,
    /// To the one this names, or else the one shown
    ask: Sender<Asked>,
    wanted: Arc<AtomicBool>,
    closer: Arc<AtomicBool>,
}

/// Whether a player, by the name Windows has for it, is this program. Both in lower case.
pub fn plays(id: &str, program: &str) -> bool {
    let name = program.rsplit('\\').next().unwrap_or(program);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    // From the Store: a name, who made it, and the app in it
    if let Some((family, _)) = id.split_once('!') {
        let package = family.split('_').next().unwrap_or(family);
        return program.contains(&format!("\\{package}_"));
    }
    // Firefox and what is made from it have a number for where they are installed
    if id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return ["firefox", "zen", "librewolf", "waterfox", "floorp"].contains(&name);
    }
    let last = id.rsplit('\\').next().unwrap_or(id);
    if let Some(exe) = last.strip_suffix(".exe") {
        return exe == name;
    }
    // "Chrome", "Chrome.UserData.Profile1", "Brave", "MSEdge"
    let stem = last.split(['.', '_']).next().unwrap_or(last);
    !stem.is_empty() && stem == name
}

const SECOND: f32 = 10_000_000.0;

fn is_playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)
}

fn sessions(m: &Manager) -> Vec<Session> {
    let Ok(all) = m.GetSessions() else { return Vec::new() };
    (0..all.Size().unwrap_or(0)).filter_map(|i| all.GetAt(i).ok()).collect()
}

/// Without `last` there is no cover, which takes longest
fn read(s: &Session, last: Option<&mut Option<(String, Option<Arc<Picture>>, u32)>>) -> Result<Playing> {
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let info = s.GetPlaybackInfo()?;
    let time = s.GetTimelineProperties()?;
    let can = info.Controls()?;
    let (title, artist) = (props.Title()?.to_string(), props.Artist()?.to_string());
    let key = format!("{title}\n{artist}");
    // The cover often comes after the title, so keep asking until there is one, for some seconds
    let mut none = Some((key.clone(), None, 10));
    let last = last.unwrap_or(&mut none);
    let tries = last.as_ref().filter(|l| l.0 == key).map_or(0, |l| l.2);
    if last.as_ref().is_none_or(|l| l.0 != key || l.1.is_none() && tries < 10) {
        let cover = || -> Result<Vec<u8>> {
            let stream = props.Thumbnail()?.OpenReadAsync()?.join()?;
            let n = stream.Size()?.min(20_000_000) as u32;
            let reader = DataReader::CreateDataReader(&stream)?;
            reader.LoadAsync(n)?.join()?;
            let mut bytes = vec![0; n as usize];
            reader.ReadBytes(&mut bytes)?;
            Ok(bytes)
        };
        *last = Some((key, cover().ok().and_then(|b| desktop::decode(&b)).map(|p| Arc::new(p.square().fitted(256))), tries + 1));
    }
    let start = time.StartTime()?.Duration;
    Ok(Playing {
        title,
        artist,
        app: s.SourceAppUserModelId()?.to_string(),
        playing: info.PlaybackStatus()? == Status::Playing,
        position: (time.Position()?.Duration - start) as f32 / SECOND,
        length: (time.EndTime()?.Duration - start) as f32 / SECOND,
        can: [can.IsPreviousEnabled()?, can.IsPlayPauseToggleEnabled()?, can.IsNextEnabled()?, can.IsPlaybackPositionEnabled()?],
        art: last.as_ref().and_then(|l| l.1.clone()),
        at: Instant::now(),
    })
}

/// Has Windows say when something changes, instead of only looking now and then
struct Ears {
    ask: Sender<Asked>,
    /// There is one in the queue already
    told: Arc<AtomicBool>,
    /// Players came or went
    others: Arc<AtomicBool>,
    /// Whom it listens to, by its name
    to: Option<(String, Session, [Option<i64>; 2])>,
}

impl Ears {
    fn new(m: &Manager, ask: Sender<Asked>) -> Self {
        let e = Self { ask, told: Arc::default(), others: Arc::default(), to: None };
        let (tell, others) = (e.teller(), e.others.clone());
        let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            others.store(true, Ordering::Relaxed);
            tell();
            Ok(())
        }));
        e
    }

    fn teller(&self) -> impl Fn() + Send + 'static {
        let (ask, told) = (self.ask.clone(), self.told.clone());
        move || {
            if !told.swap(true, Ordering::Relaxed) {
                let _ = ask.send((None, Ask::Wake, None));
            }
        }
    }

    fn listen(&mut self, s: Option<&Session>) {
        let name = s.and_then(|s| s.SourceAppUserModelId().ok()).map(|n| n.to_string());
        let new = self.others.swap(false, Ordering::Relaxed);
        if !new && self.to.as_ref().map(|t| &t.0) == name.as_ref() {
            return;
        }
        self.stop();
        let (Some(s), Some(name)) = (s, name) else { return };
        let (one, two) = (self.teller(), self.teller());
        let plays = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            one();
            Ok(())
        }));
        let song = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            two();
            Ok(())
        }));
        self.to = Some((name, s.clone(), [plays.ok(), song.ok()]));
    }

    fn stop(&mut self) {
        if let Some((_, s, [plays, song])) = self.to.take() {
            let _ = plays.map(|t| s.RemovePlaybackInfoChanged(t));
            let _ = song.map(|t| s.RemoveMediaPropertiesChanged(t));
        }
    }
}

/// The one playing, or else the one Windows shows
fn pick(m: &Manager) -> Option<Session> {
    sessions(m).into_iter().find(is_playing).or_else(|| m.GetCurrentSession().ok())
}

impl Media {
    pub fn start() -> Self {
        let now = Arc::new(Mutex::new(None));
        let all: Arc<Mutex<Vec<Playing>>> = Arc::default();
        let (ask, asked) = channel::<Asked>();
        let (wanted, closer) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));
        let (out, on, each, near, back) = (now.clone(), wanted.clone(), all.clone(), closer.clone(), ask.clone());
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let Ok(manager) = Manager::RequestAsync().and_then(|m| m.join()) else { return };
            let mut ears = Ears::new(&manager, back);
            let mut last = None;
            let mut raw: Option<(f32, Instant)> = None;
            let mut wanted: Option<(Playing, Instant)> = None;
            loop {
                while !on.load(Ordering::Relaxed) {
                    ears.stop();
                    ears.told.store(false, Ordering::Relaxed);
                    (last, raw) = (None, None);
                    *out.lock().unwrap() = None;
                    each.lock().unwrap().clear();
                    if asked.recv().is_err() {
                        return;
                    }
                }
                // Before looking, so that nothing that happens meanwhile is missed
                ears.told.store(false, Ordering::Relaxed);
                let session = pick(&manager);
                ears.listen(session.as_ref());
                let mut p = session.as_ref().and_then(|s| read(s, Some(&mut last)).ok()).filter(|p| !p.title.is_empty());
                // Players say where they are only now and then; count on from the last time it changed
                if let Some(p) = &mut p {
                    match raw {
                        Some((was, at)) if was == p.position => p.at = at,
                        _ => raw = Some((p.position, p.at)),
                    }
                }
                wanted = wanted.filter(|w| w.1.elapsed() < SETTLES);
                if let (Some(p), Some((w, _))) = (&mut p, &wanted) {
                    p.settle(w);
                }
                *out.lock().unwrap() = p;
                let close = near.load(Ordering::Relaxed);
                let mut found: Vec<Playing> = if close { sessions(&manager).iter().filter_map(|s| read(s, None).ok()).collect() } else { Vec::new() };
                if let Some((w, _)) = &wanted {
                    found.iter_mut().for_each(|p| p.settle(w));
                }
                *each.lock().unwrap() = found;
                match asked.recv_timeout(Duration::from_millis(if crate::aside::resting() { 10_000 } else if close { 350 } else { 700 })) {
                    Ok((_, Ask::Wake, _)) => {}
                    Ok((app, a, after)) => {
                        // Again, as it may just have been looked at from before that
                        if let Some(w) = after {
                            if let Some(p) = out.lock().unwrap().as_mut() {
                                p.settle(&w);
                            }
                            wanted = Some((w, Instant::now()));
                        } else {
                            wanted = None;
                        }
                        // A browser can have more than one. What plays is what is meant, and a paused one if nothing does.
                        let named = app.and_then(|a| {
                            let mut its: Vec<Session> = sessions(&manager).into_iter().filter(|s| s.SourceAppUserModelId().is_ok_and(|i| i.to_string() == a)).collect();
                            let at = its.iter().position(is_playing).unwrap_or(0);
                            (at < its.len()).then(|| its.swap_remove(at))
                        });
                        if let Some(s) = named.as_ref().or(session.as_ref()) {
                            let _ = match a {
                                Ask::Previous => s.TrySkipPreviousAsync(),
                                Ask::Toggle => s.TryTogglePlayPauseAsync(),
                                Ask::Next => s.TrySkipNextAsync(),
                                Ask::Wake => continue,
                                Ask::Seek(t) => s.TryChangePlaybackPositionAsync((t * SECOND) as i64),
                            }
                            .and_then(|r| r.join());
                        }
                        raw = None;
                        if let Some(w) = &mut wanted {
                            w.1 = Instant::now(); // it may have taken its time
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => return,
                }
            }
        });
        Self { now, all, ask, wanted, closer }
    }

    /// Whether every player is of interest, and not only the one shown
    pub fn look_closer(&self, yes: bool) {
        if self.closer.swap(yes, Ordering::Relaxed) != yes && yes {
            self.ask(Ask::Wake);
        }
    }

    /// What this program plays, or has paused
    pub fn of(&self, program: &str) -> Option<Playing> {
        let all = self.all.lock().unwrap();
        let its = || all.iter().filter(|p| plays(&p.app.to_lowercase(), program));
        its().find(|p| p.playing).or_else(|| its().next()).cloned()
    }

    pub fn ask_of(&self, app: String, a: Ask) {
        let after = self.all.lock().unwrap().iter_mut().find(|p| p.app == app).and_then(|p| Some(std::mem::replace(p, p.after(&a)?))).is_some();
        let after = after.then(|| self.all.lock().unwrap().iter().find(|p| p.app == app).cloned()).flatten();
        if let (Some(w), Some(p)) = (&after, self.now.lock().unwrap().as_mut()) {
            p.settle(w);
        }
        let _ = self.ask.send((Some(app), a, after));
    }

    /// Whether what's playing is shown anywhere. Until it is, Windows isn't asked for it.
    pub fn want(&self, yes: bool) {
        if self.wanted.swap(yes, Ordering::Relaxed) != yes {
            self.ask(Ask::Wake);
        }
    }

    pub fn ask(&self, a: Ask) {
        let mut now = self.now.lock().unwrap();
        let after = now.as_ref().and_then(|p| p.after(&a));
        if after.is_some() {
            now.clone_from(&after);
        }
        let _ = self.ask.send((None, a, after));
    }
}

#[cfg(test)]
mod tests {
    use super::{Ask, Playing, plays};

    #[test]
    fn shows_what_was_asked_until_it_is_so() {
        let song = Playing { position: 60.0, ..Playing::pretend() };
        let near = |a: f32, b: f32| (a - b).abs() < 0.2;
        // Paused, but the player still says that it plays
        let paused = song.after(&Ask::Toggle).unwrap();
        assert!(!paused.playing && near(paused.now(), 60.0));
        let mut said = song.clone();
        said.settle(&paused);
        assert!(!said.playing && near(said.now(), 60.0));
        // Moved, but it still says where it was
        let moved = song.after(&Ask::Seek(120.0)).unwrap();
        let mut said = song.clone();
        said.settle(&moved);
        assert!(said.playing && near(said.now(), 120.0));
        // Nothing of it is for another song, and what comes next can't be known
        let mut other = Playing { title: "Another".into(), ..song.clone() };
        other.settle(&paused);
        assert!(other.playing && near(other.now(), 60.0));
        assert!(song.after(&Ask::Next).is_none() && song.after(&Ask::Wake).is_none());
    }

    #[test]
    fn knows_whose_player_it_is() {
        let (spotify, store) = ("c:\\users\\me\\appdata\\roaming\\spotify\\spotify.exe", "c:\\program files\\windowsapps\\spotifyab.spotifymusic_1.250.0_x64__zpdnekdrzrea0\\spotify.exe");
        let (chrome, firefox, edge) = ("c:\\program files\\google\\chrome\\application\\chrome.exe", "c:\\program files\\mozilla firefox\\firefox.exe", "c:\\program files (x86)\\microsoft\\edge\\application\\msedge.exe");
        for (id, program) in [("spotify.exe", spotify), ("spotify", spotify), ("spotifyab.spotifymusic_zpdnekdrzrea0!spotify", store), ("chrome", chrome), ("chrome.userdata.profile1", chrome), ("308046b0af4a39cb", firefox), ("msedge", edge)] {
            assert!(plays(id, program), "{id} is {program}");
        }
        for (id, program) in [("chrome", edge), ("spotify.exe", chrome), ("308046b0af4a39cb", chrome), ("spotifyab.spotifymusic_zpdnekdrzrea0!spotify", chrome), ("", chrome)] {
            assert!(!plays(id, program), "{id} isn't {program}");
        }
    }
}
