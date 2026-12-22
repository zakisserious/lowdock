//! What an app offers in its menu on the taskbar, such as a new private window. Windows keeps those lists
//! in files, which are only read when a menu opens.

use crate::desktop::{self, wide};
use windows::{
    Win32::{
        Foundation::{HWND, PROPERTYKEY},
        System::Com::*,
        UI::{Shell::PropertiesSystem::*, Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::*,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub name: String,
    path: String,
    args: String,
    dir: String,
}

const LINK: [u8; 16] = [0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];

/// Where the links under "Tasks" start in a file. It has groups, of which kind 2 is the tasks and the others
/// are files and pages, each with its number of links. How long a link is only shows once it is read, so
/// this looks for the group and `read` goes on from there.
fn group(data: &[u8]) -> Option<(usize, u32)> {
    let n = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if n(0)? != 2 {
        return None;
    }
    // At the very start, or after the mark that ends the group before it
    let starts = std::iter::once(12).chain((12..data.len().saturating_sub(4)).filter(|at| n(*at) == Some(0xbabffbab)).map(|at| at + 4));
    starts.into_iter().find_map(|at| (n(at)? == 2 && n(at + 4)? > 0 && data.get(at + 8..at + 24)? == LINK).then(|| (at + 8, n(at + 4).unwrap_or(0))))
}

unsafe fn text(get: impl FnOnce(&mut [u16]) -> Result<()>) -> String {
    let mut out = [0u16; 2048];
    if get(&mut out).is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&out[..out.iter().position(|c| *c == 0).unwrap_or(0)])
}

/// With the likes of %windir% filled in, which Windows doesn't do for what it opens
fn expand(s: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some((before, after)) = rest.split_once('%') {
        out += before;
        match after.split_once('%').and_then(|(name, more)| Some((value(name)?, more))) {
            Some((v, more)) => {
                out += &v;
                rest = more;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

fn read(data: &[u8]) -> Vec<Task> {
    const TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 };
    let mut all = Vec::new();
    let Some((start, count)) = group(data) else { return all };
    unsafe {
        let Some(stream) = SHCreateMemStream(Some(&data[start..])) else { return all };
        for _ in 0..count.min(20) {
            let mut id = [0u8; 16];
            let mut got = 0;
            if stream.Read(id.as_mut_ptr() as *mut _, 16, Some(&mut got)).is_err() || got != 16 || id != LINK {
                break;
            }
            let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { break };
            if link.cast::<IPersistStream>().and_then(|p| p.Load(&stream)).is_err() {
                break;
            }
            let mut name = link.cast::<IPropertyStore>().and_then(|p| p.GetValue(&TITLE)).map(|v| v.to_string()).unwrap_or_default();
            if name.starts_with('@') {
                let from = wide(&name);
                name = text(|out| SHLoadIndirectString(PCWSTR(from.as_ptr()), out, None));
            }
            let known = |name: &str| std::env::var(name).ok().filter(|_| !name.is_empty());
            let mut path = expand(&text(|out| link.GetPath(out, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)), known);
            // An app from the Store, by its id
            if path.contains('!') && !path.contains(['\\', ':']) {
                path = format!("shell:AppsFolder\\{path}");
            }
            let (args, dir) = (text(|out| link.GetArguments(out)), expand(&text(|out| link.GetWorkingDirectory(out)), known));
            // A line between two has neither
            if !name.is_empty() && !path.is_empty() {
                all.push(Task { name, path, args, dir });
            }
        }
    }
    all
}

/// What Windows calls the file of an app's list: a checksum of its id
fn checksum(id: &str) -> u64 {
    let bytes = id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    bytes.iter().fold(!0, |sum, b| (0..8).fold(sum ^ *b as u64, |s, _| if s & 1 == 1 { s >> 1 ^ 0x92c64265d32139a4 } else { s >> 1 }))
}

/// The id of a program that doesn't give itself one is its path, with these folders by their numbers
fn id_of(program: &str) -> String {
    let folders = [
        ("c:\\program files (x86)\\", "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\\"),
        ("c:\\program files\\", "{6D809377-6AF0-444B-8957-A3773F02200E}\\"),
        ("c:\\windows\\system32\\", "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\"),
        ("c:\\windows\\", "{F38BF404-1D43-42F2-9305-67DE0B28FC23}\\"),
    ];
    let known = folders.iter().find_map(|(folder, id)| program.strip_prefix(folder).map(|rest| format!("{id}{rest}")));
    known.unwrap_or_else(|| program.trim_start_matches("shell:appsfolder\\").to_string())
}

/// The tasks of an app, by the id that its window has, or its shortcut, or its program
pub fn of(app: &desktop::App, window: Option<HWND>) -> Vec<Task> {
    const ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
    let given = |store: Result<IPropertyStore>| store.and_then(|s| unsafe { s.GetValue(&ID) }).map(|v| v.to_string()).ok().filter(|id| !id.is_empty());
    let shortcut = wide(&app.path);
    let ids = [
        window.and_then(|h| given(unsafe { SHGetPropertyStoreForWindow(h) })),
        given(unsafe { SHGetPropertyStoreFromParsingName(PCWSTR(shortcut.as_ptr()), None, GPS_DEFAULT) }),
        Some(id_of(&app.program)).filter(|id| !id.is_empty()),
    ];
    let dir = desktop::recent().join("CustomDestinations");
    let lists = ids.into_iter().flatten().filter_map(|id| std::fs::read(dir.join(format!("{:x}.customDestinations-ms", checksum(&id)))).ok());
    let mut all = lists.map(|data| read(&data)).find(|t| !t.is_empty()).unwrap_or_default();
    all.truncate(8);
    all
}

pub fn run(t: &Task) {
    let (path, args, dir) = (wide(&t.path), wide(&t.args), wide(&t.dir));
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(path.as_ptr()), PCWSTR(args.as_ptr()), if t.dir.is_empty() { PCWSTR::null() } else { PCWSTR(dir.as_ptr()) }, SW_SHOWNORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_tasks() {
        let head = |kind: u32, n: u32| [2u32, 1, 0, kind, n].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let mut one = head(2, 3);
        one.extend(LINK);
        assert_eq!(group(&one), Some((20, 3)));
        // After another group
        let mut two = head(1, 2);
        two.extend([7; 9]);
        two.extend(0xbabffbabu32.to_le_bytes());
        two.extend([2u32, 1].iter().flat_map(|v| v.to_le_bytes()));
        two.extend(LINK);
        assert_eq!(group(&two), Some((two.len() - 16, 1)));
        // Nothing, no links, cut short, and not one of these files
        for bad in [Vec::new(), head(2, 0), head(2, 3), vec![9; 64]] {
            assert_eq!(group(&bad), None);
            assert!(read(&bad).is_empty());
        }
    }

    #[test]
    fn fills_in_variables() {
        let of = |s| expand(s, |n| (n.to_lowercase() == "windir").then(|| "C:\\Windows".into()));
        assert_eq!(of("%windir%\\explorer.exe"), "C:\\Windows\\explorer.exe");
        assert_eq!(of("a;%WINDIR%;%windir%"), "a;C:\\Windows;C:\\Windows");
        for same in ["", "C:\\a.exe", "%", "100%", "%nothing%\\a", "C:\\50% off\\a.exe"] {
            assert_eq!(of(same), same);
        }
        assert_eq!(of("%no%windir%"), "%noC:\\Windows");
    }

    #[test]
    fn names_the_lists() {
        assert_eq!(checksum("Chrome"), 0x5d696d521de238c3);
        assert_eq!(id_of("c:\\program files\\a\\b.exe"), "{6D809377-6AF0-444B-8957-A3773F02200E}\\a\\b.exe");
        assert_eq!(id_of("d:\\a.exe"), "d:\\a.exe");
        assert_eq!(id_of("shell:appsfolder\\some!app"), "some!app");
    }

    /// Says which of the installed apps have tasks on this computer
    #[test]
    #[ignore]
    fn say_tasks() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for a in desktop::installed() {
            let t = of(&a, None);
            if !t.is_empty() {
                println!("tasks of {}: {:?}", a.name, t.iter().map(|t| &t.name).collect::<Vec<_>>());
            }
        }
    }
}
