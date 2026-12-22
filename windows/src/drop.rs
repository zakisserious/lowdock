//! Files dragged onto the dock.

use crate::dock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::Shell::*,
    },
    core::*,
};

/// Whether files are over the dock
pub static OVER: AtomicBool = AtomicBool::new(false);

#[implement(IDropTarget)]
pub struct Target;

fn files(data: Ref<IDataObject>) -> Vec<String> {
    const CF_HDROP: u16 = 15;
    let format = FORMATETC { cfFormat: CF_HDROP, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let mut out = Vec::new();
    unsafe {
        let Some(mut medium) = data.as_ref().and_then(|d| d.GetData(&format).ok()) else { return out };
        let drop = HDROP(medium.u.hGlobal.0);
        for i in 0..DragQueryFileW(drop, u32::MAX, None) {
            let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            let n = DragQueryFileW(drop, i, Some(&mut name)) as usize;
            out.push(String::from_utf16_lossy(&name[..n]));
        }
        ReleaseStgMedium(&mut medium);
    }
    out
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, _: Ref<IDataObject>, k: MODIFIERKEYS_FLAGS, p: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.DragOver(k, p, effect)
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        OVER.store(true, Ordering::Relaxed);
        dock::with(|d| d.files_over = true);
        unsafe { *effect &= DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        OVER.store(false, Ordering::Relaxed);
        dock::with(|d| d.files_over = false);
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        OVER.store(false, Ordering::Relaxed);
        let files = files(data);
        dock::with(|d| {
            d.files_over = false;
            d.dropped(files);
        });
        // The dock moves them itself, so the other side shouldn't
        unsafe { *effect = DROPEFFECT_NONE };
        Ok(())
    }
}
