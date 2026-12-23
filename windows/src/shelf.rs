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

/// Lets another program take this file, by copy or link; it is never moved or deleted
#[cfg(windows)]
pub fn drag(path: &str) {
    use windows::Win32::System::{Com::IDataObject, Ole::*};
    let data: IDataObject = Dragged { path: path.to_string() }.into();
    let source: IDropSource = Carried.into();
    let mut effect = DROPEFFECT_NONE;
    unsafe {
        // Never DROPEFFECT_MOVE: what is on the shelf stays where it is
        let _ = DoDragDrop(&data, &source, DROPEFFECT_COPY | DROPEFFECT_LINK, &mut effect);
    }
}

#[cfg(windows)]
const CF_HDROP: u16 = 15;

#[cfg(windows)]
fn format_etc() -> windows::Win32::System::Com::FORMATETC {
    use windows::Win32::System::Com::{DVASPECT_CONTENT, TYMED_HGLOBAL};
    windows::Win32::System::Com::FORMATETC { cfFormat: CF_HDROP, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

#[cfg(windows)]
fn drop_bytes(path: &str) -> Vec<u8> {
    use windows::Win32::{Foundation::POINT, UI::Shell::DROPFILES};
    let wide: Vec<u16> = path.encode_utf16().chain([0, 0]).collect();
    let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, pt: POINT::default(), fNC: false.into(), fWide: true.into() };
    let mut out = vec![0u8; size_of::<DROPFILES>() + wide.len() * 2];
    unsafe {
        std::ptr::copy_nonoverlapping(&head as *const DROPFILES as *const u8, out.as_mut_ptr(), size_of::<DROPFILES>());
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, out.as_mut_ptr().add(size_of::<DROPFILES>()), wide.len() * 2);
    }
    out
}

#[cfg(windows)]
mod carry {
    use super::{CF_HDROP, drop_bytes, format_etc};
    use std::mem::ManuallyDrop;
    use windows::{
        Win32::{
            Foundation::*,
            System::{
                Com::*,
                Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT},
                Ole::*,
                SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
            },
        },
        core::*,
    };

    #[implement(IDataObject)]
    pub(super) struct Dragged {
        pub path: String,
    }

    impl IDataObject_Impl for Dragged_Impl {
        fn GetData(&self, format: *const FORMATETC) -> Result<STGMEDIUM> {
            let Some(f) = (unsafe { format.as_ref() }) else { return Err(Error::from_hresult(E_INVALIDARG)) };
            if f.cfFormat != CF_HDROP || f.dwAspect != DVASPECT_CONTENT.0 || f.tymed & TYMED_HGLOBAL.0 as u32 == 0 {
                return Err(Error::from_hresult(DV_E_FORMATETC));
            }
            let bytes = drop_bytes(&self.path);
            unsafe {
                let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len())?;
                let p = GlobalLock(h);
                if p.is_null() {
                    let _ = GlobalFree(Some(h));
                    return Err(Error::from_hresult(E_OUTOFMEMORY));
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
                let _ = GlobalUnlock(h);
                Ok(STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: h }, pUnkForRelease: ManuallyDrop::new(None) })
            }
        }

        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
            Err(Error::from_hresult(E_NOTIMPL))
        }

        fn QueryGetData(&self, format: *const FORMATETC) -> HRESULT {
            let Some(f) = (unsafe { format.as_ref() }) else { return DV_E_FORMATETC };
            if f.cfFormat == CF_HDROP && f.dwAspect == DVASPECT_CONTENT.0 && f.tymed & TYMED_HGLOBAL.0 as u32 != 0 { HRESULT(0) } else { DV_E_FORMATETC }
        }

        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
            if !out.is_null() {
                unsafe { *out = format_etc() };
            }
            DATA_S_SAMEFORMATETC
        }

        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> {
            Err(Error::from_hresult(E_NOTIMPL))
        }

        fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
            if direction == DATADIR_GET.0 as u32 { Ok(Formats.into()) } else { Err(Error::from_hresult(E_NOTIMPL)) }
        }

        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
            Err(Error::from_hresult(E_NOTIMPL))
        }

        fn DUnadvise(&self, _: u32) -> Result<()> {
            Err(Error::from_hresult(E_NOTIMPL))
        }

        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
            Err(Error::from_hresult(E_NOTIMPL))
        }
    }

    #[implement(IEnumFORMATETC)]
    pub(super) struct Formats;

    impl IEnumFORMATETC_Impl for Formats_Impl {
        fn Next(&self, celt: u32, elt: *mut FORMATETC, fetched: *mut u32) -> HRESULT {
            if celt == 0 {
                if !fetched.is_null() {
                    unsafe { *fetched = 0 };
                }
                return HRESULT(0);
            }
            if !elt.is_null() {
                unsafe { *elt = format_etc() };
            }
            if !fetched.is_null() {
                unsafe { *fetched = 1 };
            }
            if celt == 1 { HRESULT(0) } else { S_FALSE }
        }

        fn Skip(&self, celt: u32) -> Result<()> {
            if celt == 0 { Ok(()) } else { Err(Error::from_hresult(S_FALSE)) }
        }

        fn Reset(&self) -> Result<()> {
            Ok(())
        }

        fn Clone(&self) -> Result<IEnumFORMATETC> {
            Ok(Formats.into())
        }
    }

    #[implement(IDropSource)]
    pub(super) struct Carried;

    impl IDropSource_Impl for Carried_Impl {
        fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
            if escape.as_bool() {
                DRAGDROP_S_CANCEL
            } else if !keys.contains(MK_LBUTTON) {
                DRAGDROP_S_DROP
            } else {
                HRESULT(0)
            }
        }

        fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }
}

#[cfg(windows)]
use carry::{Carried, Dragged};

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

    #[cfg(windows)]
    #[test]
    fn gives_a_file_as_a_wide_drop() {
        let bytes = drop_bytes("C:\\a b\\c.txt");
        let head = size_of::<windows::Win32::UI::Shell::DROPFILES>();
        assert_eq!(bytes.len(), head + ("C:\\a b\\c.txt".encode_utf16().count() + 2) * 2);
        let wide: Vec<u16> = bytes[head..].chunks_exact(2).map(|b| u16::from_ne_bytes([b[0], b[1]])).collect();
        assert_eq!(String::from_utf16(&wide[..wide.len() - 2]).unwrap(), "C:\\a b\\c.txt");
        assert_eq!(&wide[wide.len() - 2..], &[0, 0]);
    }
}
