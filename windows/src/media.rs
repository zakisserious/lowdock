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
    ask: Sender<Ask>,
    wanted: Arc<AtomicBool>,
}

const SECOND: f32 = 10_000_000.0;

fn read(s: &Session, last: &mut Option<(String, Option<Arc<Picture>>, u32)>) -> Result<Playing> {
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let info = s.GetPlaybackInfo()?;
    let time = s.GetTimelineProperties()?;
    let can = info.Controls()?;
    let (title, artist) = (props.Title()?.to_string(), props.Artist()?.to_string());
    let key = format!("{title}\n{artist}");
    // The cover often comes after the title, so keep asking until there is one, for some seconds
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
    let all = m.GetSessions().ok()?;
    let playing = (0..all.Size().unwrap_or(0)).filter_map(|i| all.GetAt(i).ok()).find(|s| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing));
    playing.or_else(|| m.GetCurrentSession().ok())
}

impl Media {
    pub fn start() -> Self {
        let now = Arc::new(Mutex::new(None));
        let (ask, asked) = channel();
        let wanted = Arc::new(AtomicBool::new(true));
        let (out, on) = (now.clone(), wanted.clone());
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let Ok(manager) = Manager::RequestAsync().and_then(|m| m.join()) else { return };
            let mut last = None;
            let mut raw: Option<(f32, Instant)> = None;
            loop {
                while !on.load(Ordering::Relaxed) {
                    (last, raw) = (None, None);
                    *out.lock().unwrap() = None;
                    if asked.recv().is_err() {
                        return;
                    }
                }
                let session = pick(&manager);
                let mut p = session.as_ref().and_then(|s| read(s, &mut last).ok()).filter(|p| !p.title.is_empty());
                // Players say where they are only now and then; count on from the last time it changed
                if let Some(p) = &mut p {
                    match raw {
                        Some((was, at)) if was == p.position => p.at = at,
                        _ => raw = Some((p.position, p.at)),
                    }
                }
                *out.lock().unwrap() = p;
                match asked.recv_timeout(Duration::from_millis(700)) {
                    Ok(Ask::Wake) => {}
                    Ok(a) => {
                        if let Some(s) = &session {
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
        Self { now, ask, wanted }
    }

    /// Whether what's playing is shown anywhere. Until it is, Windows isn't asked for it.
    pub fn want(&self, yes: bool) {
        if self.wanted.swap(yes, Ordering::Relaxed) != yes {
            self.ask(Ask::Wake);
        }
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.ask.send(a);
    }
}
