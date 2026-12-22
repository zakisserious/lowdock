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
    /// Everything
    Master(f32),
    MuteAll,
}

pub struct Sounds {
    /// Program, in lower case -> how loud, and whether it is muted
    pub now: Arc<Mutex<HashMap<String, (f32, bool)>>>,
    pub active: Arc<AtomicBool>,
    /// How loud everything is, and whether it is muted
    pub master: Arc<Mutex<(f32, bool)>>,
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

impl Sounds {
    pub fn start() -> Self {
        let now = Arc::new(Mutex::new(HashMap::new()));
        let active = Arc::new(AtomicBool::new(false));
        let (ask, asked) = channel();
        let master = Arc::new(Mutex::new((1.0, false)));
        let (out, on, all_of_it) = (now.clone(), active.clone(), master.clone());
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
                let wait = Duration::from_millis(if busy && heard { 60 } else if busy { 200 } else { 400 });
                let asked = match asked.recv_timeout(wait) {
                    Ok(a) => Some(a),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                };
                if !busy && asked.is_none() {
                    all.clear();
                    listed = None;
                    out.lock().unwrap().clear();
                    continue;
                }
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
                        *all_of_it.lock().unwrap() = new;
                    }
                }
                for s in &all {
                    unsafe {
                        match &asked {
                            Some(Ask::Mute(p, yes)) if *p == s.program => {
                                let _ = s.volume.SetMute(*yes, std::ptr::null());
                            }
                            Some(Ask::Louder(p, by)) if s.program.rsplit('\\').next().is_some_and(|n| n.contains(p.as_str())) => {
                                let v = s.volume.GetMasterVolume().unwrap_or(1.0);
                                let _ = s.volume.SetMasterVolume((v + by).clamp(0.0, 1.0), std::ptr::null());
                            }
                            _ => {}
                        }
                    }
                }
                let mut new: HashMap<String, (f32, bool)> = HashMap::new();
                for s in &all {
                    let (peak, muted) = unsafe { (s.meter.GetPeakValue().unwrap_or(0.0), s.volume.GetMute().is_ok_and(|m| m.as_bool())) };
                    new.entry(s.program.clone()).and_modify(|e| *e = (e.0.max(peak), e.1 && muted)).or_insert((peak, muted));
                }
                heard = new.values().any(|v| v.0 > 0.001);
                *out.lock().unwrap() = new;
            }
        });
        Self { now, active, master, ask }
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.ask.send(a);
    }
}
