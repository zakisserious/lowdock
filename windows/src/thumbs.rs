//! Live pictures of windows for the previews. Windows itself draws them, as it does for its taskbar: the graphics
//! card has them already, so they cost the dock nothing, and there is one of a minimised window too.

use crate::canvas::Rect;
use std::ffi::c_void;
use windows::{
    Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*},
    core::{BOOL, w},
};

/// One window seen through another that is only as large as the picture, so that its corners are round
struct Thumb {
    of: isize,
    glass: HWND,
    id: isize,
    at: (i32, i32, i32, i32),
    /// How much of it is seen
    seen: u8,
}

impl Drop for Thumb {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.id);
            let _ = DestroyWindow(self.glass);
        }
    }
}

impl Thumb {
    fn show(&mut self, to: u8) {
        if self.seen != to {
            self.seen = to;
            let _ = unsafe { SetLayeredWindowAttributes(self.glass, COLORREF(0), to, LWA_ALPHA) };
        }
    }
}

#[derive(Default)]
pub struct Thumbs {
    all: Vec<Thumb>,
    /// Windows there is no picture of, which aren't asked for again
    none: Vec<isize>,
    /// Where each belongs, noted while the popup is drawn
    pub places: Vec<(isize, Rect)>,
    /// Of a popup that is on its way out
    old: Vec<Thumb>,
    /// How much new ones are seen, from 0 to 255
    pub seen: u8,
}

impl Thumbs {
    pub fn clear(&mut self) {
        self.all.clear();
        self.none.clear();
        self.places.clear();
    }

    /// They go with their popup, which takes a moment
    pub fn leave(&mut self) {
        self.old = std::mem::take(&mut self.all);
        self.clear();
    }

    /// How much is seen of those that are here, and of those that go
    pub fn fade(&mut self, here: f32, old: f32) {
        self.seen = (here.clamp(0.0, 1.0) * 255.0) as u8;
        if old <= 0.0 {
            self.old.clear();
        }
        let gone = (old.clamp(0.0, 1.0) * 255.0) as u8;
        for (t, to) in self.all.iter_mut().filter(|t| t.at.2 > 0).map(|t| (t, self.seen)).chain(self.old.iter_mut().map(|t| (t, gone))) {
            t.show(to);
        }
    }

    pub fn windows(&self) -> impl Iterator<Item = HWND> + '_ {
        self.all.iter().chain(&self.old).map(|t| t.glass)
    }

    /// How large the window is, if there is a picture of it
    pub fn size(&mut self, dock: HWND, of: isize) -> Option<(f32, f32)> {
        if self.none.contains(&of) {
            return None;
        }
        if !self.all.iter().any(|t| t.of == of) {
            match open(dock, of) {
                Some(t) => self.all.push(t),
                None => self.none.push(of),
            }
        }
        let t = self.all.iter().find(|t| t.of == of)?;
        let z = unsafe { DwmQueryThumbnailSourceSize(t.id) }.ok()?;
        // Of one that was minimised before anything asked for it there may be only its title
        (z.cx >= 100 && z.cy >= 60).then_some((z.cx as f32, z.cy as f32))
    }

    /// Puts them over the popup, whose window is at `corner` on the screen, and says whether one is new
    /// `large` while the popup still grows: how large it is, seen from where
    pub fn place(&mut self, corner: POINT, large: Option<(f32, (f32, f32))>) -> bool {
        let mut new = false;
        let places = std::mem::take(&mut self.places);
        self.all.retain(|t| places.iter().any(|p| p.0 == t.of));
        for (of, r) in places {
            let Some(t) = self.all.iter_mut().find(|t| t.of == of) else { continue };
            let r = large.map_or(r, |(k, (x, y))| Rect::new(x + (r.x - x) * k, y + (r.y - y) * k, r.w * k, r.h * k));
            let (x, y) = (r.x.round() as i32, r.y.round() as i32);
            let at = (x + corner.x, y + corner.y, (r.x + r.w).round() as i32 - x, (r.y + r.h).round() as i32 - y);
            if at == t.at {
                continue;
            }
            if t.at.2 == 0 {
                new = true;
                t.show(self.seen);
            }
            t.at = at;
            let how = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
                rcDestination: RECT { left: 0, top: 0, right: at.2, bottom: at.3 },
                opacity: 255,
                fVisible: BOOL(1),
                ..Default::default()
            };
            unsafe {
                let _ = DwmUpdateThumbnailProperties(t.id, &how);
                let _ = SetWindowPos(t.glass, None, at.0, at.1, at.2, at.3, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
        new
    }
}

fn open(dock: HWND, of: isize) -> Option<Thumb> {
    // Clicks go through it to the dock, which it belongs to and so stays above
    let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    unsafe {
        let glass = CreateWindowExW(style, w!("Static"), None, WS_POPUP, 0, 0, 1, 1, Some(dock), None, None, None).ok()?;
        let _ = SetLayeredWindowAttributes(glass, COLORREF(0), 255, LWA_ALPHA);
        // Windows 10 knows neither the corners nor the border, and has square windows anyway
        let set = |what, value: u32| {
            let _ = DwmSetWindowAttribute(glass, what, &value as *const u32 as *const c_void, 4);
        };
        set(DWMWA_TRANSITIONS_FORCEDISABLED, 1);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32);
        set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
        match DwmRegisterThumbnail(glass, HWND(of as *mut c_void)) {
            Ok(id) => Some(Thumb { of, glass, id, at: Default::default(), seen: 255 }),
            Err(_) => {
                let _ = DestroyWindow(glass);
                None
            }
        }
    }
}
