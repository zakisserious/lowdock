//! Which programs are playing sound, how loud, and muting just one.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{Endpoints::{IAudioEndpointVolume, IAudioMeterInformation}, *},
        System::{Com::*, Threading::*},
    },
    core::{Interface, PWSTR, Result},
};

pub enum Ask {
    Mute(String, bool),
    /// For a program with this in its file name
    Louder(String, f32),
    /// Only this program
    App(String, f32),
    /// Only this program, to this loudness
    SetApp(String, f32),
    /// Everything
    Master(f32),
    MuteAll,
    /// Nothing; it is of interest again
    Wake,
}

pub struct Sounds {
    /// Program, in lower case -> its peak, its loudness, and whether it is muted
    pub now: Arc<Mutex<HashMap<String, (f32, f32, bool)>>>,
    active: Arc<AtomicBool>,
    /// How loud everything is, and whether it is muted
    pub master: Arc<Mutex<(f32, bool)>>,
    /// The program that was last made louder or softer by itself, how loud it is now, and when that was
    pub turned: Arc<Mutex<Option<(String, f32, Instant)>>>,
    /// How loud what was scrolled on has become, and whether it is muted, until that has been told
    pub scrolled: Arc<Mutex<Option<(f32, bool)>>>,
    ask: Sender<Ask>,
}

struct Stream {
    program: String,
    meter: IAudioMeterInformation,
    volume: ISimpleAudioVolume,
}

pub fn program(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut out, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(out.as_mut_ptr()), &mut n);
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(String::from_utf16_lossy(&out[..n as usize]).to_lowercase())
    }
}

fn streams(devices: &IMMDeviceEnumerator) -> Result<Vec<Stream>> {
    unsafe {
        let manager: IAudioSessionManager2 = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let Ok(session) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let Some(program) = session.GetProcessId().ok().filter(|p| *p != 0).and_then(program) else { continue };
            if let (Ok(meter), Ok(volume)) = (session.cast(), session.cast()) {
                out.push(Stream { program, meter, volume });
            }
        }
        Ok(out)
    }
}

/// In whole hundredths, so that as many steps back end where they began
fn louder(from: f32, by: f32) -> f32 {
    (((from + by) * 100.0).round() / 100.0).clamp(0.0, 1.0)
}

fn set_to(to: f32) -> f32 {
    to.clamp(0.0, 1.0)
}

impl Sounds {
    pub fn start() -> Self {
        let now = Arc::new(Mutex::new(HashMap::new()));
        let active = Arc::new(AtomicBool::new(false));
        let (ask, asked) = channel();
        let master = Arc::new(Mutex::new((1.0, false)));
        let turned = Arc::new(Mutex::new(None));
        let scrolled = Arc::new(Mutex::new(None));
        let (out, on, all_of_it, last, new_to) = (now.clone(), active.clone(), master.clone(), turned.clone(), scrolled.clone());
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let devices: Result<IMMDeviceEnumerator> = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
            let Ok(devices) = devices else { return };
            let mut all: Vec<Stream> = Vec::new();
            let mut listed: Option<Instant> = None;
            let mut whole: Option<IAudioEndpointVolume> = None;
            let mut heard = false;
            loop {
                let busy = on.load(Ordering::Relaxed);
                let asked = if busy {
                    match asked.recv_timeout(Duration::from_millis(if heard { 60 } else { 200 })) {
                        Ok(a) => Some(a),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                        Err(_) => return,
                    }
                } else {
                    // Sleeps until there is something to do
                    (all, listed) = (Vec::new(), None);
                    out.lock().unwrap().clear();
                    let Ok(a) = asked.recv() else { return };
                    Some(a)
                };
                if listed.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
                    all = streams(&devices).unwrap_or_default();
                    whole = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| d.Activate(CLSCTX_ALL, None)) }.ok();
                    listed = Some(Instant::now());
                }
                if let Some(v) = &whole {
                    unsafe {
                        let (loud, muted) = (v.GetMasterVolumeLevelScalar().unwrap_or(1.0), v.GetMute().is_ok_and(|m| m.as_bool()));
                        let mut new = (loud, muted);
                        match &asked {
                            Some(Ask::Master(by)) => {
                                new = ((loud + by).clamp(0.0, 1.0), false);
                                let _ = v.SetMasterVolumeLevelScalar(new.0, std::ptr::null());
                                let _ = v.SetMute(false, std::ptr::null());
                            }
                            Some(Ask::MuteAll) => {
                                new.1 = !muted;
                                let _ = v.SetMute(new.1, std::ptr::null());
                            }
                            _ => {}
                        }
                        if matches!(asked, Some(Ask::Master(_) | Ask::MuteAll)) {
                            *new_to.lock().unwrap() = Some(new);
                        }
                        *all_of_it.lock().unwrap() = new;
                    }
                }
                let mut set: Option<f32> = None;
                for s in &all {
                    unsafe {
                        match &asked {
                            Some(Ask::Mute(p, yes)) if *p == s.program => {
                                let _ = s.volume.SetMute(*yes, std::ptr::null());
                            }
                            Some(Ask::Louder(p, by)) if s.program.rsplit('\\').next().is_some_and(|n| n.contains(p.as_str())) => {
                                let v = louder(s.volume.GetMasterVolume().unwrap_or(1.0), *by);
                                let _ = s.volume.SetMasterVolume(v, std::ptr::null());
                                *new_to.lock().unwrap() = Some((v, s.volume.GetMute().is_ok_and(|m| m.as_bool())));
                            }
                            Some(Ask::App(p, by)) if *p == s.program => {
                                let v = louder(s.volume.GetMasterVolume().unwrap_or(1.0), *by);
                                let _ = s.volume.SetMasterVolume(v, std::ptr::null());
                                if *by > 0.0 {
                                    let _ = s.volume.SetMute(false, std::ptr::null());
                                }
                                set = Some(set.map_or(v, |m| m.max(v)));
                            }
                            Some(Ask::SetApp(p, to)) if *p == s.program => {
                                let v = set_to(*to);
                                let _ = s.volume.SetMasterVolume(v, std::ptr::null());
                                set = Some(set.map_or(v, |m| m.max(v)));
                            }
                            _ => {}
                        }
                    }
                }
                if let (Some(Ask::App(p, _) | Ask::SetApp(p, _)), Some(v)) = (&asked, set) {
                    *last.lock().unwrap() = Some((p.clone(), v, Instant::now()));
                }
                let mut new: HashMap<String, (f32, f32, bool)> = HashMap::new();
                for s in &all {
                    let (peak, loud, muted) = unsafe {
                        (s.meter.GetPeakValue().unwrap_or(0.0), s.volume.GetMasterVolume().unwrap_or(1.0), s.volume.GetMute().is_ok_and(|m| m.as_bool()))
                    };
                    new.entry(s.program.clone()).and_modify(|e| {
                        *e = (e.0.max(peak), e.1.max(loud), e.2 && muted);
                    }).or_insert((peak, loud, muted));
                }
                heard = new.values().any(|v| v.0 > 0.001);
                *out.lock().unwrap() = new;
            }
        });
        Self { now, active, master, turned, scrolled, ask }
    }

    /// Whether anything of this is shown
    pub fn listen(&self, yes: bool) {
        if self.active.swap(yes, Ordering::Relaxed) != yes && yes {
            self.ask(Ask::Wake);
        }
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.ask.send(a);
    }
}

#[cfg(test)]
mod tests {
    use super::{louder, set_to};

    #[test]
    fn volume_slider_stays_between_nothing_and_full() {
        assert_eq!(set_to(-0.2), 0.0);
        assert_eq!(set_to(0.35), 0.35);
        assert_eq!(set_to(1.4), 1.0);
    }

    #[test]
    fn steps_end_where_they_began() {
        let go = |from: f32, by: f32, n: usize| (0..n).fold(from, |v, _| louder(v, by));
        assert_eq!(go(go(0.5, 0.05, 7), -0.05, 7), 0.5);
        assert_eq!((go(0.9, 0.05, 9), go(0.1, -0.05, 9)), (1.0, 0.0));
    }
}
