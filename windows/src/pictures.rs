//! Icons and small pictures of files, looked up beside the dock. That can mean waiting for a slow disk, for the
//! network or for some other program's part in it, and the dock would stand still for as long.

use crate::{canvas::Picture, desktop, sites};
use std::{
    collections::HashMap,
    rc::Rc,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::Duration,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

#[derive(Clone)]
pub enum What {
    /// Where it is, and the program that is started by it. It can be a website.
    App(String, String),
    /// Whether it is full
    Bin(bool),
    File(String),
}

pub struct Found {
    pub key: String,
    pub size: usize,
    pub picture: Option<Rc<Picture>>,
    /// The website whose icon isn't known yet
    pub site: Option<String>,
}

type Wanted = (String, usize, What);
type Got = (String, usize, Option<Picture>, Option<String>);

#[derive(Default)]
pub struct Pictures {
    at_work: Option<(Sender<Wanted>, Receiver<Got>)>,
    waiting: HashMap<String, usize>,
    /// The last one of each, whatever its size, for until another size is there
    before: HashMap<String, Rc<Picture>>,
}

fn look_up(what: What, size: usize) -> (Option<Picture>, Option<String>) {
    let mut site = None;
    let raw = match what {
        What::Bin(full) => desktop::bin(full),
        What::File(path) => return (desktop::thumbnail(&path, 112).or_else(|| desktop::icon(&path, 112)).map(|p| p.fitted(size)), None),
        What::App(path, program) => {
            if let Some(address) = sites::address(&path) {
                match sites::known(&address) {
                    sites::Known::Icon(p) => return (Some(p.fitted(size)), None),
                    sites::Known::No => site = Some(address),
                    _ => {}
                }
            }
            desktop::icon(&path, 256).or_else(|| desktop::icon(&program, 256))
        }
    };
    (raw.map(|p| p.trimmed().fitted(size)), site)
}

/// Until nothing has been asked for in a while
fn work(asked: Receiver<Wanted>, out: Sender<Got>) {
    let mut all: Vec<Wanted> = Vec::new();
    loop {
        if all.is_empty() {
            match asked.recv_timeout(Duration::from_secs(20)) {
                Ok(w) => all.push(w),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return,
            }
        }
        for w in asked.try_iter() {
            // While its size is being changed, only the last one is of use
            all.retain(|a| a.0 != w.0);
            all.push(w);
        }
        let (key, size, what) = all.remove(0);
        let (picture, site) = look_up(what, size);
        if out.send((key, size, picture, site)).is_err() {
            return;
        }
    }
}

impl Pictures {
    /// Has it looked up, once
    pub fn ask(&mut self, key: &str, size: usize, what: What) {
        if self.waiting.get(key) == Some(&size) {
            return;
        }
        self.waiting.insert(key.into(), size);
        let mut wanted = (key.to_string(), size, what);
        if let Some((send, _)) = &self.at_work {
            match send.send(wanted) {
                Ok(()) => return,
                Err(e) => wanted = e.0, // it went home
            }
        }
        let (send, asked) = channel();
        let (out, got) = channel();
        let _ = send.send(wanted);
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            work(asked, out);
            CoUninitialize();
        });
        self.at_work = Some((send, got));
    }

    pub fn before(&self, key: &str) -> Option<Rc<Picture>> {
        self.before.get(key).cloned()
    }

    /// What has come since the last time
    pub fn come(&mut self) -> Vec<Found> {
        if self.waiting.is_empty() {
            return Vec::new();
        }
        let all: Vec<Got> = self.at_work.iter().flat_map(|w| w.1.try_iter()).collect();
        all.into_iter()
            .map(|(key, size, picture, site)| {
                if self.waiting.get(&key) == Some(&size) {
                    self.waiting.remove(&key);
                }
                let picture = picture.map(Rc::new);
                match &picture {
                    Some(p) => self.before.insert(key.clone(), p.clone()),
                    None => self.before.remove(&key),
                };
                Found { key, size, picture, site }
            })
            .collect()
    }

    pub fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Lets go of those that are used nowhere else
    pub fn tidy(&mut self) {
        self.before.retain(|_, p| Rc::strong_count(p) > 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_later_and_in_the_size_asked_for_last() {
        let notepad = || What::App("C:\\Windows\\System32\\notepad.exe".into(), String::new());
        let mut all = Pictures::default();
        for size in [30, 31, 32] {
            all.ask("n", size, notepad());
            all.ask("n", size, notepad());
        }
        let mut last = None;
        for _ in 0..200 {
            for f in all.come() {
                last = Some((f.size, f.picture.map(|p| p.w)));
            }
            if !all.waits() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(last, Some((32, Some(32))));
        assert!(all.before("n").is_some());
        all.tidy();
        assert!(all.before("n").is_none());
    }
}
