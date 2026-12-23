//! What the Start menu needs to know about apps: which group each is in, and small pictures of them all.
//! The pictures are made by another copy of this program and kept in one file, as asking Windows for
//! them is slow and leaves a lot of memory behind.

use crate::{
    canvas::Picture,
    desktop::{self, App},
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Seek, SeekFrom},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    System::{Com::*, Threading::*},
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Games,
    Internet,
    Media,
    Office,
    Coding,
    System,
    Other,
}

impl Group {
    pub const ALL: [Group; 7] = [Group::Games, Group::Internet, Group::Media, Group::Office, Group::Coding, Group::System, Group::Other];

    pub fn name(self) -> &'static str {
        match self {
            Group::Games => "Games",
            Group::Internet => "Internet",
            Group::Media => "Media and design",
            Group::Office => "Office",
            Group::Coding => "Coding",
            Group::System => "System",
            Group::Other => "Other",
        }
    }

    /// In Segoe MDL2 Assets
    pub fn glyph(self) -> char {
        match self {
            Group::Games => '\u{E7FC}',
            Group::Internet => '\u{E774}',
            Group::Media => '\u{E790}',
            Group::Office => '\u{E8A5}',
            Group::Coding => '\u{E943}',
            Group::System => '\u{E90F}',
            Group::Other => '\u{E71D}',
        }
    }
}

/// Parts of where an app or its shortcut is, in lower case. The first that fits counts.
const FOLDERS: &[(Group, &[&str])] = &[
    (Group::Coding, &["\\epic games\\ue_"]),
    (
        Group::Games,
        &[
            "\\steamapps\\", "\\epic games\\", "\\riot games\\", "\\rockstar games\\", "\\gog galaxy\\", "\\gog games\\", "\\gog.com\\",
            "\\ea games\\", "\\electronic arts\\", "\\origin games\\", "\\ubisoft\\", "\\battle.net\\", "\\xboxgames\\", "\\playnite\\",
            "\\hoyoplay\\", "\\wargaming.net\\", "\\games\\",
        ],
    ),
    (
        Group::Coding,
        &[
            "\\windows kits\\", "\\visual studio ", "\\microsoft visual studio", "\\jetbrains\\", "\\git\\", "\\nodejs\\", "\\node.js\\",
            "\\xampp\\", "\\programs\\python", "\\programs\\java\\", "\\java development kit\\", "\\programs\\r\\", "\\r\\r-",
            "\\go programming language\\",
        ],
    ),
    (Group::Media, &["\\videolan\\"]),
    (Group::Office, &["\\microsoft office\\", "\\microsoft office ", "\\libreoffice\\", "\\openoffice"]),
    (Group::System, &["\\winrar\\", "\\administrative tools\\", "\\programs\\system tools\\", "\\accessories\\system tools\\", "\\programs\\accessibility\\"]),
];

/// Programs of Windows that other apps have shortcuts to, or that are more than a part of the system
const NOT_JUST_SYSTEM: &[&str] =
    &["cmd", "conhost", "cscript", "explorer", "msiexec", "mshta", "mspaint", "powershell", "rundll32", "snippingtool", "wscript"];

/// Words in names, in lower case. The most words that fit count, then the earliest. With = it has to be the whole name.
const NAMES: &[(Group, &[&str])] = &[
    (
        Group::Games,
        &[
            "=steam", "steamvr", "steam link", "epic games", "riot client", "valorant", "league of legends", "legends of runeterra", "minecraft",
            "roblox", "osu", "playnite", "gog galaxy", "ea app", "=ea", "=origin", "ubisoft", "uplay", "battle net", "blizzard", "xbox", "rockstar games",
            "game", "games", "solitaire", "minesweeper", "forza", "fortnite", "counter strike", "call of duty", "warzone", "apex legends", "overwatch",
            "hearthstone", "world of warcraft", "diablo", "starcraft", "dota", "rocket league", "grand theft auto", "gta", "red dead redemption",
            "cyberpunk", "witcher", "elden ring", "halo", "genshin impact", "honkai", "zenless zone zero", "hoyoplay", "wuthering waves", "terraria",
            "stardew valley", "tekken", "trackmania", "geoguessr", "aim lab", "kovaak s", "brawlhalla", "balatro", "deadlock", "candy crush",
            "assassin s creed", "far cry", "the sims", "sims", "ea sports", "fifa", "battlefield", "simulator", "mirror s edge", "code vein",
            "escape from tarkov", "world of tanks", "war thunder", "path of exile", "final fantasy", "runescape", "faceit", "curseforge", "modrinth",
            "prism launcher", "tlauncher", "lunar client", "badlion client", "heroic", "itch", "geforce now", "moonlight", "parsec", "retroarch",
            "dolphin emulator", "pcsx2", "rpcs3", "ppsspp", "duckstation", "cemu", "ryujinx", "bluestacks", "ldplayer", "vortex", "chess",
        ],
    ),
    (
        Group::Internet,
        &[
            "browser", "chrome", "chrome proxy", "chromium", "firefox", "microsoft edge", "=edge", "msedge", "msedge proxy", "brave", "=opera",
            "opera gx", "opera browser", "vivaldi", "=arc", "zen browser", "librewolf", "waterfox", "internet explorer", "iexplore", "discord",
            "telegram", "whatsapp", "=signal", "messenger", "skype", "zoom", "=teams", "ms teams", "msteams", "microsoft teams", "slack", "element", "viber",
            "=line", "wechat", "weixin", "teamspeak", "mumble", "guilded", "=mail", "windowscommunicationsapps", "thunderbird", "mailspring", "email",
            "vpn", "nordvpn", "protonvpn", "expressvpn", "surfshark", "mullvad", "wireguard", "tailscale", "zerotier", "cloudflare warp",
            "download manager", "jdownloader", "qbittorrent", "utorrent", "bittorrent", "torrent", "transmission", "deluge", "filezilla", "winscp",
            "cyberduck", "anydesk", "teamviewer", "rustdesk", "radmin", "chrome remote desktop", "dropbox", "onedrive", "google drive", "mega",
            "megasync", "nextcloud", "icloud", "proton drive", "proton mail", "localsend", "phone link", "yourphone", "wireshark", "=claude",
            "chatgpt", "perplexity", "gemini", "copilot", "facebook", "instagram", "tiktok", "twitter", "reddit", "linkedin", "=weather", "bingweather",
            "=news", "bingnews", "=maps", "windowsmaps",
        ],
    ),
    (
        Group::Media,
        &[
            "media player", "wmplayer", "vlc", "mpv", "mpc hc", "mpc be", "potplayer", "kmplayer", "gom player", "winamp", "foobar2000", "musicbee",
            "aimp", "itunes", "apple music", "apple tv", "zunemusic", "zunevideo", "spotify", "tidal", "deezer", "amazon music", "soundcloud", "netflix",
            "disney", "hulu", "prime video", "youtube", "twitch", "stremio", "plex", "jellyfin", "kodi", "music", "video", "videos", "movies", "photo",
            "photos", "camera", "windowscamera", "audio", "sound recorder", "voice recorder", "windowssoundrecorder", "obs", "obs studio", "streamlabs",
            "screenrec", "screen recorder", "sharex", "greenshot", "lightshot", "snagit", "camtasia", "bandicam", "fraps", "medal", "game capture",
            "snipping tool", "snippingtool", "screensketch", "snip", "capcut", "davinci resolve", "resolve", "premiere", "after effects", "media encoder",
            "vegas pro", "filmora", "kdenlive", "shotcut", "openshot", "clipchamp", "handbrake", "audacity", "fl studio", "ableton", "reaper", "cubase",
            "bitwig", "studio one", "voicemeeter", "adobe", "creative cloud", "photoshop", "illustrator", "indesign", "lightroom", "animate", "=paint",
            "paint 3d", "mspaint", "paint net", "paintdotnet", "gimp", "krita", "inkscape", "inkview", "clip studio", "paint tool sai", "medibang",
            "firealpaca", "affinity", "coreldraw", "canva", "figma", "sketchup", "blender", "blender launcher", "cinema 4d", "maya", "3ds max",
            "zbrush", "autocad", "fusion 360", "freecad", "solidworks", "3d", "cura", "prusaslicer", "bambu studio", "darktable", "rawtherapee",
            "irfanview", "xnview", "faststone", "imageglass", "nomacs",
        ],
    ),
    (
        Group::Office,
        &[
            "=word", "winword", "excel", "powerpoint", "powerpnt", "onenote", "=outlook", "outlook classic", "outlook new", "microsoft outlook",
            "outlookforwindows", "=access", "msaccess", "=publisher", "mspub", "visio", "microsoft project", "microsoft word", "microsoft access",
            "microsoft 365", "office", "officehub", "microsoftofficehub", "libreoffice", "openoffice", "onlyoffice", "wps office", "softmaker", "sticky notes",
            "microsoftstickynotes", "to do", "todos", "todoist", "ticktick", "trello", "asana", "=notion", "notion calendar", "obsidian", "evernote",
            "joplin", "logseq", "anki", "zotero", "mendeley", "endnote", "=calendar", "acrobat", "adobe acrobat", "adobe reader", "pdf", "sumatrapdf",
            "foxit", "xodo", "calibre", "kindle", "docs", "google docs", "google sheets", "google slides", "sheets", "slides", "wordpad", "scrivener",
            "grammarly", "deepl", "quickbooks", "xmind", "miro",
        ],
    ),
    (
        Group::Coding,
        &[
            "visual studio", "visual studio code", "vs code", "=code", "vscodium", "sublime text", "sublime merge", "notepad++", "=atom", "vim", "gvim",
            "neovim", "neovide", "emacs", "=cursor", "=windsurf", "=zed", "=kiro", "antigravity", "claude code", "codex", "opencode", "ollama",
            "lm studio", "jan ai", "jetbrains", "intellij", "pycharm", "webstorm", "phpstorm", "rubymine", "=rider", "jetbrains rider", "clion", "goland",
            "datagrip", "rustrover", "android studio", "eclipse ide", "=eclipse", "netbeans", "codeblocks", "code blocks", "dev c++", "qt creator",
            "qt designer", "git", "github", "github desktop", "gitkraken", "sourcetree", "tortoisegit", "=fork", "docker", "podman", "=postman",
            "=insomnia", "bruno", "fiddler", "python", "pythonw", "pydoc", "anaconda", "jupyter", "jupyterlab", "spyder", "=idle", "rstudio", "rgui",
            "matlab", "octave", "julia", "java", "javaw", "nodejs", "node js", "php", "ruby", "perl", "arduino", "arduino ide", "platformio", "cmake", "msys2",
            "mingw", "cygwin", "xampp", "wamp", "laragon", "sql", "sqlite", "mysql", "postgresql", "pgadmin", "dbeaver", "heidisql", "mongodb", "db browser",
            "redis", "putty", "mobaxterm", "termius", "unity hub", "=unity", "unreal engine", "unreal editor", "godot", "godot engine", "gamemaker",
            "roblox studio", "rpg maker", "game maker", "ganache", "sdk", "debugger", "debuggable package manager", "compiler", "assembler", "decompiler",
            "ghidra", "ida free", "dnspy", "x64dbg", "x32dbg", "hxd", "winmerge", "beyond compare", "virtualbox", "vmware", "packet tracer",
            "developer command prompt", "developer powershell", "dev home",
        ],
    ),
    (
        Group::System,
        &[
            "file explorer", "=explorer", "this pc", "recycle bin", "settings", "immersivecontrolpanel", "control panel", "command prompt", "cmd", "powershell",
            "pwsh", "=terminal", "windows terminal", "windowsterminal", "wsl", "wsl settings", "ubuntu", "debian", "kali linux", "=run", "task manager",
            "taskmgr", "registry editor", "regedit", "windows tools", "windows security", "sechealthui", "windows backup", "microsoft store", "windowsstore",
            "=store", "app installer", "get help", "gethelp", "get started", "=tips", "feedback hub", "windowsfeedbackhub", "quick assist", "quickassist",
            "remote desktop", "remote desktop connection", "calculator", "windowscalculator", "clock", "windowsalarms", "=notepad", "windowsnotepad", "character map",
            "magnifier", "narrator", "on screen keyboard", "live captions", "voice access", "windows fax", "click to do", "pc health check", "pc manager", "powertoys",
            "=everything", "winaero", "atlas toolbox", "atlasdesktop", "=atlas", "7 zip", "7zfm", "winrar", "nanazip", "peazip", "bandizip", "winzip", "treesize",
            "windirstat", "wiztree", "revo uninstaller", "bulk crap uninstaller", "uninstaller", "ccleaner", "bleachbit", "malwarebytes", "antivirus",
            "avast", "avg", "bitdefender", "kaspersky", "norton", "mcafee", "eset", "firewall", "bitwarden", "1password", "keepass", "keepassxc", "lastpass",
            "proton pass", "proton authenticator", "driver", "drivers", "nvidia", "geforce", "geforce experience", "amd", "radeon", "intel", "realtek", "realtek audio", "dolby",
            "msi", "msi afterburner", "rivatuner", "cpu z", "gpu z", "hwmonitor", "hwinfo", "hwinfo64", "aida64", "crystaldiskinfo", "crystaldiskmark",
            "furmark", "cinebench", "occt", "prime95", "speccy", "fancontrol", "fan control", "process explorer", "process hacker", "system informer",
            "autoruns", "rufus", "ventoy", "balenaetcher", "etcher", "logitech", "logi options", "g hub", "razer", "synapse", "corsair", "icue", "steelseries",
            "hyperx", "wootility", "openrgb", "signalrgb", "armoury crate", "nzxt", "wacom", "huion", "xppen", "delux m800ultra", "atk hub", "samsung magician",
            "dell", "lenovo", "asus", "myasus", "autohotkey", "rainmeter", "wallpaper engine", "lively wallpaper", "translucenttb", "lowdock",
        ],
    ),
];

/// The words of a name in lower case with one space between
fn words(s: &str) -> String {
    let lower = s.to_lowercase();
    let parts = lower.split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#').filter(|w| !w.is_empty());
    parts.collect::<Vec<_>>().join(" ")
}

fn by_name(name: &str) -> Option<Group> {
    let name = words(name);
    // Where each word starts and ends
    let mut at = Vec::new();
    let mut from = 0;
    for w in name.split(' ') {
        at.push((from, from + w.len()));
        from += w.len() + 1;
    }
    for n in (1..=at.len().min(4)).rev() {
        for run in at.windows(n) {
            let part = &name[run[0].0..run[n - 1].1];
            let fits = |p: &&str| p.strip_prefix('=').map_or(*p == part, |whole| whole == name);
            if let Some((g, _)) = NAMES.iter().find(|(_, all)| all.iter().any(fits)) {
                return Some(*g);
            }
        }
    }
    None
}

/// Where in the Start menu an app belongs
pub fn group(app: &App) -> Group {
    let path = app.path.to_lowercase();
    let inside = |part: &&str| path.contains(*part) || app.program.contains(*part);
    if let Some((g, _)) = FOLDERS.iter().find(|(_, all)| all.iter().any(inside)) {
        return *g;
    }
    let file = app.program.rsplit('\\').next().unwrap_or_default();
    let stem = file.rsplit_once('.').map_or(file, |f| f.0);
    if ["\\windows\\system32\\", "\\windows\\syswow64\\"].iter().any(inside) && !NOT_JUST_SYSTEM.contains(&stem) {
        return Group::System;
    }
    // The name may be in another language, but the program's is not
    let store = app.program.starts_with("shell:");
    let own = || ["shell:appsfolder\\microsoftwindows.", "shell:appsfolder\\windows."].iter().any(|p| app.program.starts_with(p)).then_some(Group::System);
    by_name(&app.name).or_else(|| by_name(if store { file } else { stem })).or_else(own).unwrap_or(Group::Other)
}

// The file: MARK, then the size of the pictures, how many apps, and how many bytes the list takes, each
// as 4 bytes. Then the list, which has for each app whether there is a picture (1 byte), the length of
// its path (2 bytes) and the path. Then the pictures in the same order, as they are in memory.

/// Changes when the file does, so that an old one is made again
const MARK: [u8; 4] = *b"LDI1";
const HEAD: usize = 16;
const MOST_SIZE: usize = 256;
const MOST_APPS: usize = 4096;
const MOST_LIST: usize = 4 << 20;
const MOST_FILE: u64 = 64 << 20;
const TOO_OLD: Duration = Duration::from_secs(7 * 24 * 3600);

fn encode(size: usize, icons: &[(String, Option<Picture>)]) -> Vec<u8> {
    let icons = || icons.iter().filter(|i| i.0.len() <= u16::MAX as usize).take(MOST_APPS);
    let right = |p: &&Picture| p.w == size && p.h == size && p.px.len() == size * size;
    let mut list = Vec::new();
    for (path, p) in icons() {
        list.push(p.as_ref().filter(right).is_some() as u8);
        list.extend((path.len() as u16).to_le_bytes());
        list.extend(path.as_bytes());
    }
    let mut out = MARK.to_vec();
    for n in [size, icons().count(), list.len()] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(list);
    for p in icons().filter_map(|i| i.1.as_ref()).filter(right) {
        out.extend(p.px.as_flattened());
    }
    out
}

/// The size of the pictures, and which apps there are with whether each has one. Takes no more memory
/// than the file is long, and nothing when its length is not what the list says.
fn list(from: &mut impl Read, long: u64) -> Option<(usize, Vec<(String, bool)>)> {
    let mut head = [0u8; HEAD];
    from.read_exact(&mut head).ok()?;
    let number = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]) as usize;
    let (size, count, bytes) = (number(4), number(8), number(12));
    if head[..4] != MARK || !(1..=MOST_SIZE).contains(&size) || count > MOST_APPS || bytes > MOST_LIST || long > MOST_FILE || (HEAD + bytes) as u64 > long {
        return None;
    }
    let mut raw = vec![0u8; bytes];
    from.read_exact(&mut raw).ok()?;
    let mut rest = &raw[..];
    let mut apps = Vec::new();
    for _ in 0..count {
        let (start, after) = rest.split_first_chunk::<3>()?;
        let (path, after) = after.split_at_checked(u16::from_le_bytes([start[1], start[2]]) as usize)?;
        if start[0] > 1 {
            return None;
        }
        apps.push((String::from_utf8(path.to_vec()).ok()?, start[0] == 1));
        rest = after;
    }
    let pictures = apps.iter().filter(|a| a.1).count() as u64 * (size * size * 4) as u64;
    (rest.is_empty() && (HEAD + bytes) as u64 + pictures == long).then_some((size, apps))
}

/// Reads each picture straight to where it stays
fn decode(from: &mut impl Read, long: u64) -> Option<HashMap<String, Rc<Picture>>> {
    let (size, apps) = list(from, long)?;
    let mut out = HashMap::new();
    for (path, _) in apps.into_iter().filter(|a| a.1) {
        let mut p = Picture::new(size, size);
        from.read_exact(p.px.as_flattened_mut()).ok()?;
        out.insert(path, Rc::new(p));
    }
    Some(out)
}

fn file() -> std::path::PathBuf {
    desktop::config_dir().join("icons.bin")
}

fn opened(path: &Path) -> Option<(File, u64)> {
    let f = File::open(path).ok()?;
    let long = f.metadata().ok()?.len();
    Some((f, long))
}

fn load(path: &Path) -> HashMap<String, Rc<Picture>> {
    opened(path).and_then(|(mut f, long)| decode(&mut f, long)).unwrap_or_default()
}

/// The pictures of the apps, by `App::path`. Apps without one are not in it.
pub fn load_icons() -> HashMap<String, Rc<Picture>> {
    load(&file())
}

/// Reads pictures one at a time from `icons.bin`, so that the Start menu only keeps the ones in view
pub struct IconReader {
    size: usize,
    file: File,
    at: HashMap<String, u64>,
}

impl IconReader {
    pub fn open() -> Option<Self> {
        let path = file();
        let (mut file, long) = opened(&path)?;
        let mut head = [0u8; HEAD];
        file.read_exact(&mut head).ok()?;
        let number = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]) as usize;
        let (size, count, bytes) = (number(4), number(8), number(12));
        if head[..4] != MARK || !(1..=MOST_SIZE).contains(&size) || count > MOST_APPS || bytes > MOST_LIST || long > MOST_FILE || (HEAD + bytes) as u64 > long {
            return None;
        }
        let mut raw = vec![0u8; bytes];
        file.read_exact(&mut raw).ok()?;
        let mut rest = &raw[..];
        let mut at = HashMap::new();
        let each = (size * size * 4) as u64;
        let mut offset = (HEAD + bytes) as u64;
        for _ in 0..count {
            let (start, after) = rest.split_first_chunk::<3>()?;
            let (path, after) = after.split_at_checked(u16::from_le_bytes([start[1], start[2]]) as usize)?;
            if start[0] > 1 {
                return None;
            }
            let path = String::from_utf8(path.to_vec()).ok()?;
            if start[0] == 1 {
                at.insert(path, offset);
                offset += each;
            }
            rest = after;
        }
        (rest.is_empty() && offset == long).then_some(Self { size, file, at })
    }

    pub fn picture(&mut self, path: &str) -> Option<Picture> {
        let offset = *self.at.get(path)?;
        self.file.seek(SeekFrom::Start(offset)).ok()?;
        let mut p = Picture::new(self.size, self.size);
        self.file.read_exact(p.px.as_flattened_mut()).ok()?;
        Some(p)
    }
}

/// All at once, so that nobody reads half of it
fn store(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = path.with_extension(format!("{}.tmp", std::process::id()));
    let done = std::fs::write(&new, bytes).and_then(|_| std::fs::rename(&new, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

fn drawn(size: usize) -> Vec<u8> {
    let draw = |a: App| {
        let p = desktop::icon(&a.path, 256).or_else(|| desktop::icon(&a.program, 256)).map(|p| p.trimmed().fitted(size));
        (a.path, p)
    };
    encode(size, &desktop::installed().into_iter().map(draw).collect::<Vec<_>>())
}

/// What the other copy of this program does, with `icons <size>`
pub fn save_icons(size: usize) {
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        // Windows shows a busy pointer until a new program looks for messages
        let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = GetMessageW(&mut MSG::default(), None, 0, 0);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    // Some other program's part in making icons may hang
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(180));
        std::process::exit(1);
    });
    if let Err(e) = store(&file(), &drawn(size.clamp(1, MOST_SIZE))) {
        eprintln!("lowdock: icons: {e}");
    }
}

/// Whether the file has all of these at this size, and is not old. Reads only the list.
fn fresh(path: &Path, all: &[App], size: usize) -> bool {
    let Some((mut f, long)) = opened(path) else { return false };
    let young = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < TOO_OLD));
    let Some((had, apps)) = list(&mut f, long).filter(|_| young) else { return false };
    let known: HashSet<&str> = apps.iter().map(|a| a.0.as_str()).collect();
    had == size && all.iter().all(|a| known.contains(a.path.as_str()))
}

/// The copies started since the file was last as it should be
struct Work {
    child: Option<Child>,
    tries: u32,
    last: Option<Instant>,
}

static WORK: Mutex<Work> = Mutex::new(Work { child: None, tries: 0, last: None });

/// How long to wait after this many tries: 10 minutes, then twice as long each time, up to about a day
fn pause(tries: u32) -> Duration {
    Duration::from_secs(if tries == 0 { 0 } else { 600 << (tries - 1).min(7) })
}

/// Has the pictures made again when they are missing, of another size, old, or not of all these apps
pub fn keep_icons(all: &[App], size: usize) {
    let size = size.clamp(1, MOST_SIZE);
    let mut w = WORK.lock().unwrap_or_else(|e| e.into_inner());
    if w.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
        return;
    }
    w.child = None;
    if all.is_empty() || fresh(&file(), all, size) {
        (w.tries, w.last) = (0, None);
        return;
    }
    if w.last.is_some_and(|t| t.elapsed() < pause(w.tries)) {
        return;
    }
    (w.tries, w.last) = (w.tries + 1, Some(Instant::now()));
    let Ok(exe) = std::env::current_exe() else { return };
    let mut c = Command::new(exe);
    c.args(["icons", &size.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    w.child = c.creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).spawn().ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, path: &str, program: &str) -> App {
        App { name: name.into(), path: path.into(), program: program.to_lowercase() }
    }

    /// By its name alone
    fn named(name: &str) -> Group {
        group(&app(name, &format!("C:\\Menu\\{name}.lnk"), ""))
    }

    fn icons() -> Vec<(String, Option<Picture>)> {
        let mut p = Picture::new(3, 3);
        p.px.iter_mut().enumerate().for_each(|(i, c)| *c = [i as u8, 2, 3, 200]);
        vec![("C:\\a.lnk".into(), Some(p)), ("C:\\none.lnk".into(), None), ("C:\\\u{5378}\u{8f7d}.lnk".into(), Some(Picture::new(3, 3)))]
    }

    fn read(b: &[u8]) -> Option<HashMap<String, Rc<Picture>>> {
        decode(&mut &b[..], b.len() as u64)
    }

    #[test]
    fn groups_by_name() {
        for (name, g) in [
            ("Visual Studio Code", Group::Coding),
            ("Notepad++", Group::Coding),
            ("Notepad", Group::System),
            ("Word", Group::Office),
            ("Microsoft Edge", Group::Internet),
            ("Google Chrome", Group::Internet),
            ("DB Browser (SQLite)", Group::Coding),
            ("LockDown Browser", Group::Internet),
            ("VLC media player", Group::Media),
            ("CPU-Z", Group::System),
            ("7-Zip File Manager", Group::System),
            ("osu!(lazer)", Group::Games),
            ("Overwatch\u{ae}", Group::Games),
            ("AMD Software\u{a789} Adrenalin Edition", Group::System),
            ("Adobe Photoshop 2025", Group::Media),
            ("Adobe Acrobat", Group::Office),
            ("Elgato Game Capture HD", Group::Media),
            ("Mirror's Edge", Group::Games),
            ("", Group::Other),
        ] {
            assert_eq!(named(name), g, "{name}");
        }
    }

    #[test]
    fn false_friends() {
        let all = "Barcode, QR Code Reader, Knowledge, Cutting Edge, Crossword, Word Search, Password Keeper, Digital Clocks, Excellent, Steampunk, \
            Discordant, Accessible, Soap Opera, Signal Generator, Javanese, Gitarre, Running, Solution Explorer, Cursor Themes, Endgame, Vimeo, Storefront";
        for name in all.split(", ") {
            assert_eq!(named(name), Group::Other, "{name}");
        }
    }

    #[test]
    fn groups_by_folder_first() {
        let menu = |p: &str| format!("C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\{p}.lnk");
        for (name, path, program, g) in [
            ("Code", menu("Code"), "D:\\SteamApps\\common\\Code\\code.exe", Group::Games),
            ("Launcher", menu("Launcher"), "C:\\Program Files\\Epic Games\\Launcher\\x.exe", Group::Games),
            ("Unreal Editor", menu("Unreal Editor"), "C:\\Program Files\\Epic Games\\UE_5.4\\x.exe", Group::Coding),
            ("Sample Desktop Apps", menu("Windows Kits\\Sample Desktop Apps"), "", Group::Coding),
            ("dfrgui", menu("Administrative Tools\\dfrgui"), "C:\\Windows\\System32\\dfrgui.exe", Group::System),
            ("Music", menu("Music"), "C:\\Windows\\System32\\thing.exe", Group::System),
            ("Node.js command prompt", menu("Node.js\\Node.js command prompt"), "C:\\Windows\\System32\\cmd.exe", Group::Coding),
            ("Command Prompt", menu("x\\Command Prompt"), "C:\\Windows\\System32\\cmd.exe", Group::System),
            ("Malen", menu("Malen"), "C:\\Windows\\System32\\mspaint.exe", Group::Media),
            ("Tabellen", menu("Tabellen"), "C:\\x\\EXCEL.EXE", Group::Office),
        ] {
            assert_eq!(group(&app(name, &path, program)), g, "{name}");
        }
        let store = |name: &str, id: &str| group(&app(name, &format!("shell:AppsFolder\\{id}"), &format!("shell:AppsFolder\\{id}")));
        assert_eq!(store("Rechner", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), Group::System);
        assert_eq!(store("Erste Schritte", "MicrosoftWindows.Client.CBS_cw5n1h2txyewy!WebExperienceHost"), Group::System);
        assert_eq!(store("Something", "Some.Thing_123!App"), Group::Other);
    }

    #[test]
    fn words_in_lists_can_match() {
        for p in NAMES.iter().flat_map(|n| n.1) {
            let bare = p.trim_start_matches('=');
            assert_eq!(words(bare), bare);
            assert!(bare.split(' ').count() <= 4, "{p}");
        }
        let mut seen = HashSet::new();
        assert!(NAMES.iter().flat_map(|n| n.1).all(|p| seen.insert(p) || panic!("{p} twice")));
    }

    #[test]
    fn round_trip() {
        let b = encode(3, &icons());
        let back = read(&b).unwrap();
        assert_eq!(back.len(), 2);
        for (path, p) in icons() {
            assert_eq!(back.get(&path).map(|p| (p.w, p.h, p.px.clone())), p.map(|p| (p.w, p.h, p.px)));
        }
        let (size, apps) = list(&mut &b[..], b.len() as u64).unwrap();
        assert_eq!((size, apps.len(), apps[1].1), (3, 3, false));
        assert!(read(&encode(3, &[])).unwrap().is_empty());
        // Of the wrong size, so kept as an app without one
        assert!(read(&encode(4, &icons())).unwrap().is_empty());
    }

    #[test]
    fn broken_files() {
        let good = encode(3, &icons());
        for n in 0..good.len() {
            assert!(read(&good[..n]).is_none(), "cut at {n}");
            // Cut while being read
            assert!(decode(&mut &good[..n], good.len() as u64).is_none());
        }
        assert!(read(&[&good[..], &[0]].concat()).is_none());
        let pictures = 2 * 3 * 3 * 4;
        for i in 0..good.len() {
            for v in [0, 1, 0x7f, 0xff] {
                let mut b = good.clone();
                b[i] = v;
                let got = read(&b);
                assert!(i >= HEAD || b == good || got.is_none(), "{i} {v}");
                assert!(i < good.len() - pictures || got.is_some());
            }
        }
        // Says it is huge
        let mut b = good.clone();
        b[4..HEAD].fill(0xff);
        assert!(read(&b).is_none());
        assert!(decode(&mut &b[..], u64::MAX).is_none());
    }

    #[test]
    fn knows_when_to_make_them() {
        let dir = std::env::temp_dir().join(format!("lowdock-icons-{}", std::process::id()));
        let path = dir.join("icons.bin");
        let all: Vec<App> = icons().iter().map(|i| app("", &i.0, "")).collect();
        assert!(!fresh(&path, &all, 3) && load(&path).is_empty());
        store(&path, &encode(3, &icons())).unwrap();
        assert!(fresh(&path, &all, 3) && fresh(&path, &all[1..], 3) && !fresh(&path, &all, 4));
        assert!(!fresh(&path, &[all.clone(), vec![app("", "C:\\new.lnk", "")]].concat(), 3));
        // Over another one that is being read
        let reading = File::open(&path).unwrap();
        store(&path, &encode(3, &icons()[..1])).unwrap();
        drop(reading);
        assert!(!fresh(&path, &all, 3) && load(&path).len() == 1);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let old = std::time::SystemTime::now() - TOO_OLD;
        File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
        assert!(!fresh(&path, &all[..1], 3));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(pause(0).is_zero() && pause(1) == Duration::from_secs(600) && pause(2) > pause(1) && pause(u32::MAX) == pause(8));
    }
}
