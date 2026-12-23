//! Files kept at hand. Only their addresses: nothing here moves, changes or deletes a file.

use std::path::Path;

pub const MOST: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    File,
    Folder,
    Gone,
}

#[derive(Default)]
pub struct Shelf {
    /// Full paths, newest first
    pub files: Vec<String>,
    /// What each of them is, as last looked at
    pub kinds: Vec<Kind>,
}

pub fn name_of(path: &str) -> String {
    let name = Path::new(path).file_name().and_then(|n| n.to_str()).filter(|n| !n.is_empty());
    name.unwrap_or(path).to_string()
}

impl Shelf {
    pub fn look(&mut self) {
        self.kinds = self
            .files
            .iter()
            .map(|p| match std::fs::metadata(p) {
                Ok(m) if m.is_dir() => Kind::Folder,
                Ok(_) => Kind::File,
                Err(_) => Kind::Gone,
            })
            .collect();
    }

    pub fn kind(&self, i: usize) -> Kind {
        self.kinds.get(i).copied().unwrap_or(Kind::Gone)
    }

    /// The ones that are new go first, and the oldest make room for them
    pub fn add(&mut self, paths: &[String]) -> bool {
        let fresh: Vec<String> = paths.iter().filter(|p| !p.is_empty()).cloned().collect();
        if fresh.is_empty() {
            return false;
        }
        let mut list = fresh.clone();
        for old in &self.files {
            if !fresh.contains(old) && !list.contains(old) {
                list.push(old.clone());
            }
        }
        list.truncate(MOST);
        let changed = list != self.files;
        if changed {
            self.files = list;
            self.look();
        }
        changed
    }

    pub fn remove(&mut self, at: usize) {
        if at < self.files.len() {
            self.files.remove(at);
            self.look();
        }
    }

    pub fn clear(&mut self) {
        self.files.clear();
        self.kinds.clear();
    }

    pub fn parse(s: &str) -> Self {
        let mut shelf = match serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')) {
            Ok(serde_json::Value::Array(all)) => Self {
                files: all.into_iter().filter_map(|v| v.as_str().map(str::to_string)).filter(|p| !p.trim().is_empty()).take(MOST).collect(),
                kinds: Vec::new(),
            },
            _ => Self::default(),
        };
        shelf.look();
        shelf
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).map(|s| Self::parse(&s)).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let new = path.with_extension("json.new");
        if let Ok(s) = serde_json::to_string_pretty(&self.files)
            && std::fs::write(&new, s).is_ok()
        {
            let _ = std::fs::rename(new, path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_is_put_on_it() {
        let mut s = Shelf::default();
        assert!(s.add(&["C:\\a\\one.txt".into(), "C:\\a\\two.txt".into()]));
        assert!(!s.add(&["C:\\a\\one.txt".into()]));
        assert_eq!(s.files, ["C:\\a\\one.txt", "C:\\a\\two.txt"]);
        assert!(s.add(&["C:\\a\\three.txt".into()]));
        assert_eq!(s.files, ["C:\\a\\three.txt", "C:\\a\\one.txt", "C:\\a\\two.txt"]);
        for i in 0..120 {
            s.add(&[format!("C:\\many\\{i}")]);
        }
        assert_eq!(s.files.len(), MOST);
        assert_eq!(s.files[0], "C:\\many\\119");
        s.remove(0);
        assert_eq!(s.files.len(), MOST - 1);
        let parsed = Shelf::parse("[ \"C:\\\\x\\\\y.txt\", \"\", 3, \"C:\\\\z\" ]");
        assert_eq!(parsed.files, ["C:\\x\\y.txt", "C:\\z"]);
        assert!(Shelf::parse("not json").files.is_empty());
        assert_eq!(name_of("C:\\Users\\me\\Trip plan.txt"), "Trip plan.txt");
        assert_eq!(name_of("C:\\"), "C:\\");
        s.clear();
        assert!(s.files.is_empty() && s.kinds.is_empty());
        let dir = std::env::temp_dir().join(format!("lowdock-shelf-test-{}", std::process::id()));
        let file = dir.join("shelf.json");
        let mut a = Shelf::default();
        a.add(&[dir.join("one.txt").to_string_lossy().into_owned()]);
        a.save(&file);
        assert_eq!(Shelf::load(&file).files, a.files);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sees_what_is_folders_and_what_is_gone() {
        let dir = std::env::temp_dir().join(format!("lowdock-shelf-kinds-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        std::fs::write(dir.join("file.txt"), "x").unwrap();
        let mut s = Shelf::default();
        s.add(&[dir.join("folder").to_string_lossy().into_owned(), dir.join("file.txt").to_string_lossy().into_owned(), dir.join("gone.txt").to_string_lossy().into_owned()]);
        assert_eq!(s.kinds, [Kind::Folder, Kind::File, Kind::Gone]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
