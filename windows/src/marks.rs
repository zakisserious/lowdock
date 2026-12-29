//! The dock's own signs, drawn in the colours of the theme and kept once drawn: the Start button
//! in one of a few shapes, the search lens, folders and the Recycle Bin.

use crate::{
    canvas::{Canvas, Colour, Picture, Rect, UNUSED},
    config::Theme,
    desktop,
};
use std::{collections::HashMap, fs, path::PathBuf, rc::Rc};

const SHAPES: [&str; 5] = ["dock", "orb", "dots", "tiles", "petals"];
const MOST: usize = 128;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    kind: Kind,
    size: usize,
    colours: [u32; 6],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Start(&'static str, bool, bool),
    Search(bool),
    Folder,
    Bin(bool),
}

#[derive(Clone, Copy)]
enum Own {
    Folder,
    Bin,
    BinFull,
}

#[derive(Default)]
pub struct Cache {
    kept: HashMap<Key, Rc<Picture>>,
    /// The user's own Start picture, and the path it was loaded from
    picture: Option<(String, Option<Rc<Picture>>)>,
}

fn colours(t: &Theme) -> [u32; 6] {
    [t.accent.0.to_bits(), t.accent.1.to_bits(), t.accent.2.to_bits(), t.accent2.0.to_bits(), t.accent2.1.to_bits(), t.accent2.2.to_bits()]
}

fn tone(t: &Theme, part: f32) -> Colour {
    let k = part.clamp(0.0, 1.0);
    let (a, b) = (t.accent, t.accent2);
    Colour(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k, 1.0)
}

fn ink(t: &Theme) -> Colour {
    let c = tone(t, 0.5);
    let l = c.0 * 0.2126 + c.1 * 0.7152 + c.2 * 0.0722;
    if l > 0.66 { Colour::hex(0x1b1b22) } else { Colour::hex(0xffffff) }
}

fn lighten(c: Colour, k: f32) -> Colour {
    Colour((c.0 * k).clamp(0.0, 1.0), (c.1 * k).clamp(0.0, 1.0), (c.2 * k).clamp(0.0, 1.0), c.3)
}

fn mix_colour(a: Colour, b: Colour, k: f32) -> Colour {
    Colour(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k, a.3 + (b.3 - a.3) * k)
}

fn sd_round(r: &Rect, radius: f32, x: f32, y: f32) -> f32 {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
    let (px, py) = (x - r.x - r.w / 2.0, y - r.y - r.h / 2.0);
    let (qx, qy) = (px.abs() - r.w / 2.0 + radius, py.abs() - r.h / 2.0 + radius);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius
}

/// Corner radii as top left, top right, bottom right and bottom left
fn sd_round4(r: &Rect, radii: [f32; 4], x: f32, y: f32) -> f32 {
    let (px, py) = (x - r.x - r.w / 2.0, y - r.y - r.h / 2.0);
    let radius = if py < 0.0 { if px < 0.0 { radii[0] } else { radii[1] } } else if px < 0.0 { radii[3] } else { radii[2] };
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
    let (qx, qy) = (px.abs() - r.w / 2.0 + radius, py.abs() - r.h / 2.0 + radius);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius
}

impl Cache {
    /// The Start button: one of the five shapes, or a picture of the user's own
    pub fn start(&mut self, shape: &str, size: usize, t: &Theme, lit: bool, open: bool) -> Rc<Picture> {
        let shape = shape.trim();
        if let Some(name) = SHAPES.into_iter().find(|s| *s == shape) {
            return self.shape(Kind::Start(name, lit, open), size, t);
        }
        if !shape.is_empty() && let Some(p) = self.image(shape) {
            return p;
        }
        self.shape(Kind::Start("dock", lit, open), size, t)
    }

    /// The Start button on its way between closed, 0, and open, 1. Not kept, as each is only there for a moment.
    pub fn turning(&mut self, shape: &str, size: usize, t: &Theme, lit: bool, open: f32) -> Rc<Picture> {
        let shape = shape.trim();
        let known = SHAPES.into_iter().find(|s| *s == shape);
        if known.is_none() && !shape.is_empty() && let Some(p) = self.image(shape) {
            return p;
        }
        let size = size.max(1);
        let mut p = Picture::new(size, size);
        draw_start(&mut Canvas::new(size, size, &mut p.px, UNUSED), known.unwrap_or("dock"), size, t, lit, open);
        Rc::new(p)
    }

    pub fn search(&mut self, size: usize, t: &Theme, lit: bool) -> Rc<Picture> {
        self.shape(Kind::Search(lit), size, t)
    }

    pub fn folder(&mut self, size: usize, t: &Theme) -> Rc<Picture> {
        self.shape(Kind::Folder, size, t)
    }

    pub fn bin(&mut self, full: bool, size: usize, t: &Theme) -> Rc<Picture> {
        self.shape(Kind::Bin(full), size, t)
    }

    fn shape(&mut self, kind: Kind, size: usize, t: &Theme) -> Rc<Picture> {
        let size = size.max(1);
        let key = Key { kind, size, colours: colours(t) };
        if let Some(p) = self.kept.get(&key) {
            return p.clone();
        }
        let mut p = Picture::new(size, size);
        {
            let mut c = Canvas::new(size, size, &mut p.px, UNUSED);
            match kind {
                Kind::Start(name, lit, open) => draw_start(&mut c, name, size, t, lit, open as u8 as f32),
                Kind::Search(lit) => draw_search(&mut c, size, t, lit),
                Kind::Folder => draw_own(&mut c, size, t, Own::Folder),
                Kind::Bin(full) => draw_own(&mut c, size, t, if full { Own::BinFull } else { Own::Bin }),
            }
        }
        let p = Rc::new(p);
        if self.kept.len() >= MOST {
            self.kept.clear();
        }
        self.kept.insert(key, p.clone());
        p
    }

    fn image(&mut self, path: &str) -> Option<Rc<Picture>> {
        if self.picture.as_ref().is_none_or(|p| p.0 != path) {
            let p = load(path).map(|p| Rc::new(p.fitted(256)));
            self.picture = Some((path.to_string(), p));
        }
        self.picture.as_ref().and_then(|p| p.1.clone())
    }
}

fn load(path: &str) -> Option<Picture> {
    let path = if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        PathBuf::from(std::env::var("USERPROFILE").ok()?).join(rest)
    } else {
        PathBuf::from(path)
    };
    desktop::decode(&fs::read(path).ok()?)
}

/// From how it is closed to how it is open. The spring that opens it swings a little past both.
fn turned(closed: f32, opened: f32, open: f32) -> f32 {
    closed + (opened - closed) * open
}

fn draw_start(c: &mut Canvas, name: &str, size: usize, t: &Theme, lit: bool, open: f32) {
    match name {
        "orb" => draw_orb(c, size, t, lit, open),
        "dots" => draw_dots(c, size, t, lit, open),
        "tiles" | "petals" => draw_petals(c, size, t, lit, open, name == "tiles"),
        _ => draw_dock(c, size, t, lit, open),
    }
}

fn draw_search(c: &mut Canvas, size: usize, t: &Theme, lit: bool) {
    let u = size as f32;
    let w = u * 0.72;
    let (cx, cy) = (u / 2.0, u / 2.0);
    let angle = if lit { (-10.0f32).to_radians() } else { 0.0 };
    let (sin, cos) = (angle.sin(), angle.cos());
    let rot = |x: f32, y: f32| {
        let (dx, dy) = (x - cx, y - cy);
        (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
    };
    let (ox, oy) = (cx - w / 2.0, cy - w / 2.0);
    let rw = w * 0.76;
    let rc = rot(ox + rw / 2.0, oy + rw / 2.0);
    let ring = Rect::new(rc.0 - rw / 2.0, rc.1 - rw / 2.0, rw, rw);
    c.round(ring, rw / 2.0, tone(t, 0.2).alpha(0.14));
    c.outline(ring, rw / 2.0, w * 0.125, tone(t, 0.25));

    let hc = rot(ox + w * 0.82, oy + w * 0.8275);
    let a = 45.0f32.to_radians() + angle;
    let (hs, hcos) = (a.sin(), a.cos());
    let half = w * 0.2;
    let p1 = (hc.0 - hcos * half, hc.1 - hs * half);
    let p2 = (hc.0 + hcos * half, hc.1 + hs * half);
    c.line(p1, p2, w * 0.135, tone(t, 0.8));
}

fn draw_dots(c: &mut Canvas, size: usize, t: &Theme, lit: bool, open: f32) {
    let u = size as f32;
    let gap = u * (turned(if lit { 0.11 } else { 0.09 }, 0.13, open));
    let d = u * 0.18;
    let total = 3.0 * d + 2.0 * gap;
    let from = (u - total) / 2.0;
    for j in 0..3 {
        for i in 0..3 {
            let k = (i + j) as f32 / 4.0;
            c.round(Rect::new(from + i as f32 * (d + gap), from + j as f32 * (d + gap), d, d), d / 2.0, tone(t, k));
        }
    }
}

fn draw_dock(c: &mut Canvas, size: usize, t: &Theme, lit: bool, open: f32) {
    let u = size as f32;
    let tw = u * 0.86;
    let ox = (u - tw) / 2.0;
    let tile = Rect::new(ox, ox, tw, tw);
    let rad = tw * 0.27;
    c.round_linear(tile, rad, lighten(tone(t, 0.05), 1.15), tone(t, 0.95), (0.0, 1.0));
    let m = (tw * 0.03).max(1.0);
    let inner = Rect::new(ox + m, ox + m, tw - 2.0 * m, tw - 2.0 * m);
    c.outline(inner, (rad - m).max(0.0), m.max(1.0), Colour(1.0, 1.0, 1.0, 0.28));
    let iw = tw * (turned(0.66, 0.74, open));
    let ih = tw * 0.27;
    let ix = ox + (tw - iw) / 2.0;
    let iy = ox + tw * (turned(if lit { 0.5 } else { 0.56 }, 0.35, open));
    c.round(Rect::new(ix, iy, iw, ih), ih * 0.42, ink(t));
    let each = tw * 0.13;
    let gap = each * 0.42;
    let total = 3.0 * each + 2.0 * gap;
    let sx = ix + (iw - total) / 2.0;
    let sy = iy + (ih - each) / 2.0;
    for (k, part) in [0.1, 0.5, 0.9].into_iter().enumerate() {
        c.round(Rect::new(sx + k as f32 * (each + gap), sy, each, each), each * 0.34, tone(t, part));
    }
}

fn draw_orb(c: &mut Canvas, size: usize, t: &Theme, lit: bool, open: f32) {
    let u = size as f32;
    let w = u * 0.84;
    let ox = (u - w) / 2.0;
    let orb = Rect::new(ox, ox, w, w);
    c.round_linear(orb, w / 2.0, lighten(tone(t, 0.0), 1.2), tone(t, 1.0), (0.0, 1.0));

    let hw = w * 0.72;
    let hh = w * 0.42;
    let hr = Rect::new(ox + (w - hw) / 2.0, ox + w * 0.05, hw, hh);
    let (ocx, ocy) = (ox + w / 2.0, ox + w / 2.0);
    c.paint(&hr, |x, y| {
        if (x - ocx).hypot(y - ocy) > w / 2.0 {
            return None;
        }
        let a = (0.5 - sd_round(&hr, hh / 2.0, x, y)).clamp(0.0, 1.0);
        if a <= 0.0 {
            return None;
        }
        let k = ((y - hr.y) / hh).clamp(0.0, 1.0);
        Some(Colour(1.0, 1.0, 1.0, 0.5 * (1.0 - k) * a))
    });

    let side = w * (turned(if lit { 0.42 } else { 0.36 }, 0.56, open));
    let ring = Rect::new(ox + (w - side) / 2.0, ox + (w - side) / 2.0, side, side);
    c.outline(ring, side / 2.0, w * 0.09, ink(t));
}

fn draw_petals(c: &mut Canvas, size: usize, t: &Theme, lit: bool, open: f32, tiles: bool) {
    let u = size as f32;
    let side = u * 0.76;
    let gap = side * (turned(if lit { 0.055 } else { 0.085 }, 0.03, open));
    let petal = (side - gap) / 2.0;
    let origin = (u - side) / 2.0;
    let angle = (if tiles { 90.0f32 } else { 45.0 } * open).to_radians();
    let scale = turned(1.0, 0.94, open);
    let (sin, cos) = (angle.sin(), angle.cos());
    let (gx, gy) = (u / 2.0, u / 2.0);
    let parts = [0.0, 0.45, 0.55, 1.0];
    for idx in 0..4 {
        let east = idx % 2 == 1;
        let low = idx > 1;
        let px = origin + (if east { petal + gap } else { 0.0 });
        let py = origin + (if low { petal + gap } else { 0.0 });
        let rect = Rect::new(px, py, petal, petal);
        let outer = petal * (if tiles { 0.3 } else { 0.56 });
        let inner = petal * (if tiles { 0.23 } else { turned(0.2, 0.5, open) });
        let radii = match (east, low) {
            (false, false) => [outer, inner * 1.3, inner, inner * 1.3],
            (true, false) => [inner * 1.3, outer, inner * 1.3, inner],
            (false, true) => [inner * 1.3, inner, inner * 1.3, outer],
            (true, true) => [inner, inner * 1.3, outer, inner * 1.3],
        };
        let base = tone(t, parts[idx]);
        let (top, bottom) = (lighten(base, 1.14), base);
        let forward = |x: f32, y: f32| {
            let (dx, dy) = (x - gx, y - gy);
            (gx + (dx * cos - dy * sin) * scale, gy + (dx * sin + dy * cos) * scale)
        };
        let corners = [forward(rect.x, rect.y), forward(rect.x + rect.w, rect.y), forward(rect.x + rect.w, rect.y + rect.h), forward(rect.x, rect.y + rect.h)];
        let minx = corners.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let maxx = corners.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        let miny = corners.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let maxy = corners.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        let bound = Rect::new(minx, miny, maxx - minx, maxy - miny);
        c.paint(&bound, |x, y| {
            let dx = (x - gx) / scale;
            let dy = (y - gy) / scale;
            let rx = gx + dx * cos + dy * sin;
            let ry = gy - dx * sin + dy * cos;
            let d = sd_round4(&rect, radii, rx, ry);
            let a = (0.5 - d).clamp(0.0, 1.0);
            if a <= 0.0 {
                return None;
            }
            let k = ((ry - rect.y) / rect.h).clamp(0.0, 1.0);
            Some(mix_colour(top, bottom, k).alpha(a))
        });
    }
}

fn draw_own(c: &mut Canvas, size: usize, t: &Theme, what: Own) {
    let u = size as f32;
    let k = u / 64.0;
    let mut mask = Picture::new(size, size);
    let bin = matches!(what, Own::Bin | Own::BinFull);
    {
        let mut mc = Canvas::new(size, size, &mut mask.px, UNUSED);
        let white = |a: f32| Colour(1.0, 1.0, 1.0, a);
        match what {
            Own::Folder => {
                let main = Rect::new(8.0 * k, 12.0 * k, 48.0 * k, 20.0 * k);
                let tab = Rect::new(8.0 * k, 7.0 * k, 26.0 * k, 13.0 * k);
                let bound = Rect::new(8.0 * k, 7.0 * k, 48.0 * k, 25.0 * k);
                mc.paint(&bound, |x, y| {
                    let d = sd_round(&main, 6.0 * k, x, y).min(sd_round(&tab, 6.0 * k, x, y));
                    let a = (0.5 - d).clamp(0.0, 1.0) * 0.5;
                    (a > 0.0).then(|| white(a))
                });
                mc.round(Rect::new(8.0 * k, 25.0 * k, 48.0 * k, 28.0 * k), 7.0 * k, white(1.0));
            }
            Own::Bin | Own::BinFull => {
                mc.outline(Rect::new(25.5 * k, 3.0 * k, 13.0 * k, 12.0 * k), 4.0 * k, 3.6 * k, white(1.0));
                mc.round(Rect::new(13.0 * k, 23.0 * k, 38.0 * k, 35.5 * k), 6.0 * k, white(0.62));
                mc.round(Rect::new(8.0 * k, 13.5 * k, 48.0 * k, 8.0 * k), 4.0 * k, white(1.0));
                if matches!(what, Own::BinFull) {
                    mc.round(Rect::new(17.0 * k, 4.0 * k, 30.0 * k, 11.0 * k), 5.0 * k, white(0.85));
                }
            }
        }
    }
    if bin {
        // The two slots of the own-trash.svg, cut out of the body
        let slots = [Rect::new(23.0 * k, 30.5 * k, 4.5 * k, 17.5 * k), Rect::new(36.5 * k, 30.5 * k, 4.5 * k, 17.5 * k)];
        for y in 0..size {
            for x in 0..size {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                if slots.iter().any(|r| sd_round(r, 2.2 * k, fx, fy) <= 0.0) {
                    mask.px[y * size + x] = [0; 4];
                }
            }
        }
    }
    let coloured = tint_mask(&mask, t);
    c.lay(&coloured, 0, 0);
}

/// The shape as the mask has it, from the accent to the second colour, as Sign.qml does
fn tint_mask(mask: &Picture, t: &Theme) -> Picture {
    let (w, h) = (mask.w, mask.h);
    let mut out = Picture::new(w, h);
    let (a, b) = (t.accent, t.accent2);
    let sx = (w.max(2) - 1) as f32;
    let sy = (h.max(2) - 1) as f32;
    for y in 0..h {
        for x in 0..w {
            let m = mask.px[y * w + x][3] as f32 / 255.0;
            if m <= 0.001 {
                continue;
            }
            let alpha = m.powf(0.8);
            let k = 0.5 * (x as f32 / sx + y as f32 / sy);
            let r = a.0 + (b.0 - a.0) * k;
            let g = a.1 + (b.1 - a.1) * k;
            let bl = a.2 + (b.2 - a.2) * k;
            let byte = |v: f32| (v * alpha * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            out.px[y * w + x] = [byte(bl), byte(g), byte(r), (alpha * 255.0 + 0.5).clamp(0.0, 255.0) as u8];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, theme};

    #[test]
    fn draws_each_shape_keeps_it_and_has_ink() {
        let t = theme(&Config::default(), (false, 0x0078d4));
        let mut cache = Cache::default();
        let a = cache.folder(32, &t);
        let b = cache.folder(32, &t);
        assert!(std::rc::Rc::ptr_eq(&a, &b));
        assert_eq!((a.w, a.h), (32, 32));
        assert!(a.px.iter().any(|p| p[3] > 0));
        for shape in SHAPES {
            let p = cache.start(shape, 32, &t, false, false);
            assert!(p.px.iter().any(|q| q[3] > 0), "{shape}");
        }
        assert!(cache.search(32, &t, false).px.iter().any(|q| q[3] > 0));
        assert!(cache.bin(false, 32, &t).px.iter().any(|q| q[3] > 0));
        assert!(cache.bin(true, 32, &t).px.iter().any(|q| q[3] > 0));
    }
}
