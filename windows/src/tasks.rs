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
    /// Something that was open before
    recent: bool,
}

impl Task {
    /// Rather than something to do
    pub fn is_file(&self) -> bool {
        self.recent
    }
}

const LINK: [u8; 16] = [0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];

/// What an app offers: things to do, and what it had open last, under a name of its own
#[derive(Default)]
pub struct Offers {
    pub tasks: Vec<Task>,
    pub recent: Vec<Task>,
    pub heading: String,
}

/// A group an app made itself, such as the folders an editor had open: its name, and where its links start.
/// The first one that has any.
fn own_group(data: &[u8]) -> Option<(String, usize, u32)> {
    let n = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if n(0)? != 2 {
        return None;
    }
    let starts = std::iter::once(12).chain((12..data.len().saturating_sub(4)).filter(|at| n(*at) == Some(0xbabffbab)).map(|at| at + 4));
    starts.into_iter().find_map(|at| {
        let long = u16::from_le_bytes([*data.get(at + 4)?, *data.get(at + 5)?]) as usize;
        let links = at + 6 + long * 2 + 4;
        if n(at)? != 0 || long == 0 || data.get(links..links + 16)? != LINK {
            return None;
        }
        let name: Vec<u16> = data[at + 6..links - 4].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some((String::from_utf16_lossy(&name), links, n(links - 4)?))
    })
}

/// The files in the list Windows keeps by itself, the last one first. After 32 bytes, each has 130 bytes about
/// it, of which the last two say how long its path is, then that and four more. In older ones it's 114 and none.
fn listed(data: &[u8]) -> Vec<String> {
    let old = data.first() == Some(&1);
    let (head, more) = if old { (114, 0) } else { (130, 4) };
    let (mut at, mut out) = (32, Vec::new());
    while let Some(b) = data.get(at + head - 2..at + head) {
        let long = u16::from_le_bytes([b[0], b[1]]) as usize * 2;
        let Some(path) = data.get(at + head..at + head + long) else { break };
        out.push(String::from_utf16_lossy(&path.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()));
        at += head + long + more;
    }
    out
}

/// That list out of the file it is in, which is a small file system of its own
fn stream(file: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::System::Com::StructuredStorage::*;
    unsafe {
        let bytes = CreateILockBytesOnHGlobal(Default::default(), true)?;
        bytes.WriteAt(0, file.as_ptr() as *const _, file.len() as u32, None)?;
        let all = StgOpenStorageOnILockBytes(&bytes, None, STGM_READ | STGM_SHARE_EXCLUSIVE, None, None)?;
        let list = all.OpenStream(w!("DestList"), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0)?;
        let mut out = vec![0u8; 1 << 20];
        let mut got = 0;
        list.Read(out.as_mut_ptr() as *mut _, out.len() as u32, Some(&mut got)).ok()?;
        out.truncate(got as usize);
        Ok(out)
    }
}

/// Files that are still there, on this computer, as asking for one on another can take a long time
fn still_there(paths: Vec<String>, app: &desktop::App) -> Vec<Task> {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    let here = |p: &str| p.as_bytes().get(1..3) == Some(b":\\") && p.is_char_boundary(3) && matches!(unsafe { GetDriveTypeW(PCWSTR(wide(&p[..3]).as_ptr())) }, 3 | 6);
    let paths = paths.into_iter().take(40).filter(|p| here(p) && std::path::Path::new(p).exists());
    let store = app.path.to_lowercase().starts_with("shell:");
    let task = |p: String| {
        let name = p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(&p).to_string();
        // One from the Store can't be told which file, but Windows knows what opens it
        if store { Task { name, path: p, args: String::new(), dir: String::new(), recent: true } } else { Task { name, path: app.path.clone(), args: format!("\"{p}\""), dir: String::new(), recent: true } }
    };
    paths.map(task).take(RECENT).collect()
}

const RECENT: usize = 5;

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
    group(data).map(|(start, count)| links(data, start, count)).unwrap_or_default()
}

fn links(data: &[u8], start: usize, count: u32) -> Vec<Task> {
    const TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 };
    let mut all = Vec::new();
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
                all.push(Task { name, path, args, dir, recent: false });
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

/// What an app offers, by the id that its window has, or its shortcut, or its program
pub fn of(app: &desktop::App, window: Option<HWND>) -> Offers {
    offers(app, window, desktop::shows_recent())
}

fn offers(app: &desktop::App, window: Option<HWND>, recent: bool) -> Offers {
    const ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
    let given = |store: Result<IPropertyStore>| store.and_then(|s| unsafe { s.GetValue(&ID) }).map(|v| v.to_string()).ok().filter(|id| !id.is_empty());
    let shortcut = wide(&app.path);
    let ids = [
        window.and_then(|h| given(unsafe { SHGetPropertyStoreForWindow(h) })),
        given(unsafe { SHGetPropertyStoreFromParsingName(PCWSTR(shortcut.as_ptr()), None, GPS_DEFAULT) }),
        Some(id_of(&app.program)).filter(|id| !id.is_empty()),
    ];
    let ids: Vec<u64> = ids.into_iter().flatten().map(|id| checksum(&id)).collect();
    let files = |folder: &str, ending: &str| -> Vec<Vec<u8>> {
        let dir = desktop::recent().join(folder);
        ids.iter().filter_map(|id| std::fs::read(dir.join(format!("{id:x}.{ending}"))).ok()).collect()
    };
    let mut out = Offers { heading: "Recent".into(), ..Default::default() };
    for data in files("CustomDestinations", "customDestinations-ms") {
        if out.tasks.is_empty() {
            out.tasks = read(&data);
        }
        if recent
            && out.recent.is_empty()
            && let Some((name, start, count)) = own_group(&data)
        {
            out.recent = links(&data, start, count.min(RECENT as u32));
            out.recent.iter_mut().for_each(|t| t.recent = true);
            if !name.starts_with('@') && !out.recent.is_empty() {
                out.heading = name;
            }
        }
    }
    if recent && out.recent.is_empty() {
        out.recent = files("AutomaticDestinations", "automaticDestinations-ms").iter().filter_map(|f| stream(f).ok()).map(|l| still_there(listed(&l), app)).find(|r| !r.is_empty()).unwrap_or_default();
    }
    out.tasks.truncate(8);
    out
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
    fn finds_an_apps_own_group() {
        let mut d: Vec<u8> = [2u32, 1, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        d.extend(4u16.to_le_bytes());
        d.extend("Last".encode_utf16().flat_map(u16::to_le_bytes));
        d.extend(3u32.to_le_bytes());
        let at = d.len();
        d.extend(LINK);
        assert_eq!(own_group(&d), Some(("Last".into(), at, 3)));
        for n in 0..d.len() {
            assert_eq!(own_group(&d[..n]), None);
        }
    }

    #[test]
    fn reads_the_list_of_files() {
        for (version, head, more) in [(1u8, 114, 0), (4, 130, 4)] {
            let mut d = vec![0u8; 32];
            d[0] = version;
            for path in ["C:\\a.txt", "D:\\caf\u{e9}\\b.png"] {
                d.extend(vec![0; head - 2]);
                d.extend((path.encode_utf16().count() as u16).to_le_bytes());
                d.extend(path.encode_utf16().flat_map(u16::to_le_bytes));
                d.extend(vec![0; more]);
            }
            assert_eq!(listed(&d), ["C:\\a.txt", "D:\\caf\u{e9}\\b.png"]);
            assert_eq!(listed(&d[..d.len() - 8]).len(), 1); // cut short
        }
        assert!(listed(&[]).is_empty() && stream(b"not one of these").is_err());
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

    /// Says how much of the lists of files can be read, without what is in them
    #[test]
    #[ignore]
    fn say_lists() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (mut all, mut open, mut entries, mut stated) = (0, 0, 0, 0);
        for f in std::fs::read_dir(desktop::recent().join("AutomaticDestinations")).unwrap().flatten() {
            let Ok(data) = std::fs::read(f.path()) else { continue };
            all += 1;
            if let Ok(list) = stream(&data) {
                open += 1;
                entries += listed(&list).len();
                stated += list.get(4..8).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            }
        }
        println!("lists: {all}, opened {open}, entries read {entries} of {stated}");
    }

    /// Says which of the installed apps have tasks on this computer
    #[test]
    #[ignore]
    fn say_tasks() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for a in desktop::installed() {
            let t = offers(&a, None, true);
            if !t.tasks.is_empty() || !t.recent.is_empty() {
                println!("{}: {} tasks, {} recent", a.name, t.tasks.len(), t.recent.len());
            }
        }
    }
}
