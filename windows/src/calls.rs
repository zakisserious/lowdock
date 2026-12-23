//! Which app listens to the microphone, and muting that. On a thread of its own, as asking takes a moment, and
//! only while the dock is there to tell about it.

use crate::{live, sound};
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::{Com::*, Diagnostics::ToolHelp::*},
    },
    core::{Interface, Result},
};

#[derive(Clone)]
pub struct Caller {
    /// In lower case
    pub program: String,
    /// The microphone is muted
    pub silent: bool,
}

enum Ask {
    Look(bool),
    Mute,
}

pub struct Calls {
    now: Arc<Mutex<Option<Caller>>>,
    ask: Sender<Ask>,
    looking: bool,
}

/// What goes through the sessions of each microphone there is
fn microphones(devices: &IMMDeviceEnumerator) -> Result<Vec<IAudioSessionManager2>> {
    unsafe {
        let list = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        Ok((0..list.GetCount()?).filter_map(|i| list.Item(i).ok()?.Activate(CLSCTX_ALL, None).ok()).collect())
    }
}

fn parent(pid: u32) -> Option<u32> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(all, &mut one).is_ok();
        while more && found.is_none() {
            found = (one.th32ProcessID == pid).then_some(one.th32ParentProcessID);
            more = Process32NextW(all, &mut one).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

/// The app itself, where a part of Edge that is built into it does the listening
fn program(mut pid: u32) -> Option<String> {
    for _ in 0..5 {
        let p = sound::program(pid)?;
        if !p.ends_with("\\msedgewebview2.exe") {
            return Some(p);
        }
        pid = parent(pid)?;
    }
    None
}

fn listening(m: &IAudioSessionManager2) -> Option<String> {
    unsafe {
        let list = m.GetSessionEnumerator().ok()?;
        (0..list.GetCount().ok()?).find_map(|i| {
            let session = list.GetSession(i).ok()?;
            if session.GetState().ok()? != AudioSessionStateActive {
                return None;
            }
            let pid = session.cast::<IAudioSessionControl2>().ok()?.GetProcessId().ok().filter(|p| *p != 0)?;
            program(pid).filter(|p| live::is_caller(p))
        })
    }
}

/// The one that calls go through
fn microphone(devices: &IMMDeviceEnumerator) -> Result<IAudioEndpointVolume> {
    unsafe { devices.GetDefaultAudioEndpoint(eCapture, eCommunications)?.Activate(CLSCTX_ALL, None) }
}

impl Calls {
    pub fn start() -> Self {
        let now = Arc::new(Mutex::new(None));
        let (ask, asked) = channel();
        let out = now.clone();
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let devices: Result<IMMDeviceEnumerator> = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
            let Ok(devices) = devices else { return };
            let mut all: Vec<IAudioSessionManager2> = Vec::new();
            let mut listed: Option<Instant> = None;
            let (mut on, mut heard) = (false, false);
            loop {
                // For as long as it takes, while nobody wants to know
                let next = if on { asked.recv_timeout(Duration::from_secs(if heard { 1 } else { 2 })) } else { asked.recv().map_err(|_| RecvTimeoutError::Disconnected) };
                match next {
                    Ok(Ask::Look(yes)) => on = yes,
                    Ok(Ask::Mute) => {
                        if let Ok(m) = microphone(&devices) {
                            unsafe {
                                let muted = m.GetMute().is_ok_and(|m| m.as_bool());
                                let _ = m.SetMute(!muted, std::ptr::null());
                            }
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                if !on {
                    all.clear();
                    listed = None;
                    continue;
                }
                if listed.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
                    all = microphones(&devices).unwrap_or_default();
                    listed = Some(Instant::now());
                }
                let program = all.iter().find_map(listening);
                heard = program.is_some();
                let new = program.map(|program| Caller { program, silent: microphone(&devices).and_then(|m| unsafe { m.GetMute() }).is_ok_and(|m| m.as_bool()) });
                *out.lock().unwrap() = new;
            }
        });
        Self { now, ask, looking: false }
    }

    pub fn look(&mut self, yes: bool) {
        if std::mem::replace(&mut self.looking, yes) != yes {
            let _ = self.ask.send(Ask::Look(yes));
        }
    }

    pub fn now(&self) -> Option<Caller> {
        self.now.lock().unwrap().clone()
    }

    /// The microphone off, or on again
    pub fn mute(&self) {
        if let Some(c) = self.now.lock().unwrap().as_mut() {
            c.silent = !c.silent; // until it has looked again
        }
        let _ = self.ask.send(Ask::Mute);
    }
}
