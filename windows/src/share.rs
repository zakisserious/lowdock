//! `lowdock export FILE` and `lowdock import FILE`: the settings in a file that both Linux and Windows can read, as in
//! transfer.py. What belongs to this computer or person stays out of it, and stays as it is.

use crate::config::Config;
use serde_json::{Map, Value, json};

const MINE: &[&str] = &["pinned", "groups", "ignored", "openAtLogin", "askedLogin", "notAtLogin", "folders", "startPinned", "startFolders", "weatherPlace", "stay", "floater"];

fn all(c: &Config) -> Map<String, Value> {
    match serde_json::to_value(c) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

fn round(v: &mut Value) {
    // 1.6 and not 1.600000023841858
    if let Some(f) = v.as_f64().filter(|_| v.is_f64()) {
        *v = json!((f * 1000.0).round() / 1000.0);
    }
}

pub fn export(c: &Config) -> String {
    let mut m = all(c);
    m.retain(|k, v| {
        round(v);
        // A picture of their own stays on this computer
        !MINE.contains(&k.as_str()) && (k != "startIcon" || SHAPES.contains(&v.as_str().unwrap_or("")))
    });
    serde_json::to_string_pretty(&json!({ "lowdock": 1, "from": "windows", "settings": m })).unwrap_or_default() + "\n"
}

const SHAPES: &[&str] = &["dock", "orb", "dots", "tiles", "petals"];

/// Takes all of it or, if anything in it is wrong, nothing. Says how many there were
pub fn import(c: &Config, text: &str) -> Result<(Config, usize), String> {
    let file: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("It can't be read: {e}"))?;
    let new = file.get("settings").and_then(Value::as_object).filter(|_| file.get("from").is_some_and(Value::is_string)).ok_or("Not a lowdock settings file")?;
    if file.get("lowdock") != Some(&json!(1)) {
        return Err("It is from another version of lowdock".into());
    }
    let mut m = all(c);
    let mut n = 0;
    for (k, v) in new {
        if MINE.contains(&k.as_str()) || !m.contains_key(k) {
            continue; // personal, or something only the other system or a newer version has
        }
        let one = |of: &[&str]| v.as_str().is_some_and(|v| of.contains(&v));
        let within = |a: f64, b: f64| v.as_f64().is_some_and(|v| (a..=b).contains(&v));
        let right = match k.as_str() {
            "position" => one(&["bottom", "left", "right"]),
            "lyricsSide" => one(&["left", "right", "both", "above"]),
            "effects" => one(&["auto", "full", "light"]),
            "petKind" => one(&["cat", "dog", "bunny", "penguin", "duck", "slime"]),
            "startIcon" => one(SHAPES),
            "iconSize" => within(28.0, 96.0),
            "magnification" => within(1.0, 3.0),
            "opacity" => v.is_null() || within(0.0, 1.0),
            "colors" | "dayColors" | "nightColors" => v.as_object().is_some_and(|m| m.values().all(|c| c.as_str().is_some_and(|c| c.len() < 10 && crate::canvas::Colour::parse(c).is_some()))),
            _ => v.is_boolean(),
        };
        if !right {
            return Err(format!("{k} isn't right in it"));
        }
        m.insert(k.clone(), v.clone());
        n += 1;
    }
    serde_json::from_value(Value::Object(m)).map(|c| (c, n)).map_err(|e| e.to_string())
}

#[cfg(windows)]
pub use here::run;

#[cfg(windows)]
mod here {
    use super::*;
    use crate::{config::FILE, desktop};
    use windows::{
        Win32::UI::{
            Controls::Dialogs::{GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OPENFILENAMEW},
            WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW},
        },
        core::{HSTRING, PWSTR, w},
    };

    fn choose(saving: bool) -> Option<String> {
        let mut name = [0u16; 1024];
        "lowdock.json".encode_utf16().enumerate().filter(|_| saving).for_each(|(i, c)| name[i] = c);
        let mut o = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: w!("Settings (*.json)\0*.json\0\0"),
            lpstrDefExt: w!("json"),
            lpstrFile: PWSTR(name.as_mut_ptr()),
            nMaxFile: name.len() as u32,
            Flags: OFN_NOCHANGEDIR | if saving { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
            ..Default::default()
        };
        let chosen = unsafe { if saving { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } }.as_bool();
        chosen.then(|| String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(0)]))
    }

    /// In a copy of the program, as asking for a file loads much of Windows. The dock sees that its settings changed.
    pub fn run(saving: bool, file: Option<&String>) {
        let Some(path) = file.cloned().or_else(|| choose(saving)) else { return };
        let did = || -> Result<(), String> {
            let mine = desktop::config_dir().join(FILE);
            let c = Config::load();
            if saving {
                return std::fs::write(&path, export(&c)).map_err(|e| e.to_string());
            }
            if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 1 << 20 {
                return Err("It is too big for a settings file".into());
            }
            let (c, _) = import(&c, &std::fs::read_to_string(&path).map_err(|e| e.to_string())?)?;
            // What was, to go back to
            let old = (0..).map(|n| mine.with_extension(if n == 0 { "json.bak".into() } else { format!("json.bak.{n}") })).find(|p| !p.exists()).ok_or("")?;
            std::fs::copy(&mine, old).map_err(|e| e.to_string())?;
            c.save();
            Ok(())
        };
        if let Err(e) = did() {
            unsafe { MessageBoxW(None, &HSTRING::from(format!("{path}\n\n{e}. Nothing was changed.")), w!("lowdock"), MB_OK | MB_ICONERROR | MB_SETFOREGROUND) };
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_there_and_back() {
        let mut c = Config::default();
        (c.dance, c.magnification, c.position, c.folders) = (true, 1.7, "left".into(), vec!["C:\\mine".into()]);
        c.colors.insert("surface".into(), "#102030".into());
        c.not_at_login = "C:\\mine\\lowdock.exe".into();
        c.floater = crate::config::Floater { open: true, x: 42.0, y: 24.0 };
        let text = export(&c);
        assert!(!text.contains("mine") && text.contains("1.7,") && !text.contains("floater"));
        let mut to = Config::default();
        to.folders = vec!["D:\\other".into()];
        let (new, n) = import(&to, &text).unwrap();
        assert!(new.dance && new.position == "left" && new.colors["surface"] == "#102030" && new.folders == ["D:\\other"] && n > 30);
    }

    #[test]
    fn takes_nothing_wrong() {
        let c = Config::default();
        let file = |s: &str| format!("{{\"lowdock\":1,\"from\":\"linux\",\"settings\":{s}}}");
        assert_eq!(import(&c, &file("{\"dance\":true,\"lively\":false,\"terminal\":\"x\",\"pinned\":[]}")).unwrap().1, 2);
        for bad in ["{\"dance\":1}", "{\"position\":\"top\"}", "{\"iconSize\":9999}", "{\"colors\":{\"surface\":\"red;\"}}", "{\"opacity\":7}", "[]"] {
            assert!(import(&c, &file(bad)).is_err(), "{bad}");
        }
        assert!(import(&c, "{}").is_err() && import(&c, "x").is_err());
    }
}
