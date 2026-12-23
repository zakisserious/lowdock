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
}

pub enum Ask {
    Previous,
    Toggle,
    Next,
    Seek(f32),
    /// Only to look again
    Wake,
}

pub struct Media {
    pub now: Arc<Mutex<Option<Playing>>>,
    /// Every player, while the dock is in use
    pub all: Arc<Mutex<Vec<Playing>>>,
    /// To the one this names, or else the one shown
    ask: Sender<(Option<String>, Ask)>,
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

/// The one playing, or else the one Windows shows
fn pick(m: &Manager) -> Option<Session> {
    sessions(m).into_iter().find(is_playing).or_else(|| m.GetCurrentSession().ok())
}

impl Media {
    pub fn start() -> Self {
        let now = Arc::new(Mutex::new(None));
        let all: Arc<Mutex<Vec<Playing>>> = Arc::default();
        let (ask, asked) = channel::<(Option<String>, Ask)>();
        let (wanted, closer) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));
        let (out, on, each, near) = (now.clone(), wanted.clone(), all.clone(), closer.clone());
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let Ok(manager) = Manager::RequestAsync().and_then(|m| m.join()) else { return };
            let mut last = None;
            let mut raw: Option<(f32, Instant)> = None;
            loop {
                while !on.load(Ordering::Relaxed) {
                    (last, raw) = (None, None);
                    *out.lock().unwrap() = None;
                    each.lock().unwrap().clear();
                    if asked.recv().is_err() {
                        return;
                    }
                }
                let session = pick(&manager);
                let mut p = session.as_ref().and_then(|s| read(s, Some(&mut last)).ok()).filter(|p| !p.title.is_empty());
                // Players say where they are only now and then; count on from the last time it changed
                if let Some(p) = &mut p {
                    match raw {
                        Some((was, at)) if was == p.position => p.at = at,
                        _ => raw = Some((p.position, p.at)),
                    }
                }
                *out.lock().unwrap() = p;
                let close = near.load(Ordering::Relaxed);
                let found = if close { sessions(&manager).iter().filter_map(|s| read(s, None).ok()).collect() } else { Vec::new() };
                *each.lock().unwrap() = found;
                match asked.recv_timeout(Duration::from_millis(if crate::aside::resting() { 10_000 } else if close { 350 } else { 700 })) {
                    Ok((_, Ask::Wake)) => {}
                    Ok((app, a)) => {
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
        let _ = self.ask.send((Some(app), a));
    }

    /// Whether what's playing is shown anywhere. Until it is, Windows isn't asked for it.
    pub fn want(&self, yes: bool) {
        if self.wanted.swap(yes, Ordering::Relaxed) != yes {
            self.ask(Ask::Wake);
        }
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.ask.send((None, a));
    }
}

#[cfg(test)]
mod tests {
    use super::plays;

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
