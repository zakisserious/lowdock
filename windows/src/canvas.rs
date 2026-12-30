//! Drawing into a picture with premultiplied blue, green, red, alpha pixels, which is what a layered
//! window takes, and the glass itself.

#[path = "pour.rs"]
pub mod pour;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn grown(&self, by: f32) -> Self {
        Self::new(self.x - by, self.y - by, self.w + by * 2.0, self.h + by * 2.0)
    }
}

/// Straight colour, 0 to 1
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colour(pub f32, pub f32, pub f32, pub f32);

impl Colour {
    /// From hue, saturation and lightness, 0 to 1
    pub fn hsl(h: f32, s: f32, l: f32) -> Self {
        let l = l.clamp(0.0, 1.0);
        let a = s * l.min(1.0 - l);
        let f = |n: f32| {
            let k = (n + h * 12.0) % 12.0;
            l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        };
        Self(f(0.0), f(8.0), f(4.0), 1.0)
    }

    pub fn text(&self) -> String {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", c(self.0), c(self.1), c(self.2))
    }

    pub fn parse(s: &str) -> Option<Self> {
        u32::from_str_radix(s.strip_prefix('#').filter(|h| h.len() == 6)?, 16).ok().map(Self::hex)
    }

    pub fn lightness(&self) -> f32 {
        (self.0.max(self.1).max(self.2) + self.0.min(self.1).min(self.2)) / 2.0
    }

    pub fn hex(rgb: u32) -> Self {
        let c = |shift: u32| ((rgb >> shift) & 255) as f32 / 255.0;
        Self(c(16), c(8), c(0), 1.0)
    }

    pub fn alpha(self, a: f32) -> Self {
        Self(self.0, self.1, self.2, a)
    }
}

pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
}

impl Picture {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![[0; 4]; w * h] }
    }

    pub fn at(&self, x: i32, y: i32) -> [f32; 4] {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return [0.0; 4];
        }
        self.px[y as usize * self.w + x as usize].map(f32::from)
    }

    /// Between pixels; clear outside
    pub fn between(&self, x: f32, y: f32) -> [f32; 4] {
        let (ix, iy) = (whole(x), whole(y));
        let (tx, ty) = (x - ix as f32, y - iy as f32);
        let (a, b, c, d) = (self.at(ix, iy), self.at(ix + 1, iy), self.at(ix, iy + 1), self.at(ix + 1, iy + 1));
        std::array::from_fn(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty)
    }

    /// As `between`, but repeating the edge outside
    fn clamped(&self, x: f32, y: f32) -> [f32; 4] {
        self.between(x.clamp(0.0, (self.w as f32 - 1.001).max(0.0)), y.clamp(0.0, (self.h as f32 - 1.001).max(0.0)))
    }

    /// The rows that a height between them is made of, and how much of the second. Edges as in `clamped`.
    fn line(&self, y: f32) -> (&[[u8; 4]], &[[u8; 4]], f32) {
        let y = y.clamp(0.0, (self.h as f32 - 1.001).max(0.0));
        let i = whole(y) as usize;
        let row = |i: usize| &self.px[i.min(self.h - 1) * self.w..][..self.w];
        (row(i), row(i + 1), y - i as f32)
    }

    /// The middle of it, as the picture of a video is wide
    pub fn square(self) -> Self {
        let n = self.w.min(self.h);
        if self.w == self.h {
            return self;
        }
        let (x, y) = ((self.w - n) / 2, (self.h - n) / 2);
        Self { w: n, h: n, px: (y..y + n).flat_map(|row| self.px[row * self.w + x..row * self.w + x + n].iter().copied()).collect() }
    }

    /// Fits into a square of this many pixels, averaging
    pub fn fitted(&self, size: usize) -> Self {
        let mut out = Self::new(size, size);
        let scale = self.w.max(self.h) as f32 / size as f32;
        let (ox, oy) = ((size as f32 - self.w as f32 / scale) / 2.0, (size as f32 - self.h as f32 / scale) / 2.0);
        let n = (scale.ceil() as usize).max(1);
        for y in 0..size {
            for x in 0..size {
                let mut sum = [0.0f32; 4];
                for j in 0..n {
                    for i in 0..n {
                        let at = |v: usize, k: usize, o: f32| (v as f32 - o + (k as f32 + 0.5) / n as f32) * scale - 0.5;
                        let p = self.between(at(x, i, ox), at(y, j, oy));
                        (0..4).for_each(|c| sum[c] += p[c]);
                    }
                }
                out.px[y * size + x] = sum.map(|v| (v / (n * n) as f32 + 0.5) as u8);
            }
        }
        out
    }

    /// Without the empty space around a small icon in the middle of a big picture. Windows draws a thin
    /// frame around those, which goes too.
    pub fn trimmed(self) -> Self {
        let (w, h) = (self.w as i32, self.h as i32);
        let frame = (w / 40).max(2);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in frame..h - frame {
            for x in frame..w - frame {
                if self.px[(y * w + x) as usize][3] > 16 {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        let (tw, th) = (x1 - x0, y1 - y0);
        if tw <= 0 || th <= 0 || tw.max(th) * 2 > w.max(h) {
            return self;
        }
        let mut out = Self::new(tw as usize, th as usize);
        for y in 0..th {
            let from = ((y0 + y) * w + x0) as usize;
            out.px[(y * tw) as usize..((y + 1) * tw) as usize].copy_from_slice(&self.px[from..from + tw as usize]);
        }
        out
    }

    /// Half the size
    pub fn halved(&self) -> Self {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let mut out = Self::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let (x0, y0) = (x * 2, y * 2);
                let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
                let four = [self.px[y0 * self.w + x0], self.px[y0 * self.w + x1], self.px[y1 * self.w + x0], self.px[y1 * self.w + x1]];
                out.px[y * w + x] = std::array::from_fn(|c| (four.iter().map(|p| p[c] as u32).sum::<u32>() / 4) as u8);
            }
        }
        out
    }

    /// Three box blurs, which is close to a round one
    pub fn blurred(&self, radius: usize) -> Self {
        let radius = radius.min(127); // more would not fit in the sums
        let mut a = Self { w: self.w, h: self.h, px: self.px.clone() };
        for _ in 0..3 {
            a = a.box_across(radius).box_down(radius);
        }
        a
    }

    fn box_across(&self, radius: usize) -> Self {
        let mut out = Self::new(self.w, self.h);
        let (n, last) = (radius * 2 + 1, self.w - 1);
        let part = share(n);
        for (row, to) in self.px.chunks_exact(self.w).zip(out.px.chunks_exact_mut(self.w)) {
            let mut sum = [0u16; 4];
            for i in 0..n {
                let p = row[i.saturating_sub(radius).min(last)];
                (0..4).for_each(|c| sum[c] += p[c] as u16);
            }
            for x in 0..self.w {
                to[x] = sum.map(|v| part(v));
                let (gone, come) = (row[x.saturating_sub(radius)], row[(x + radius + 1).min(last)]);
                (0..4).for_each(|c| sum[c] = sum[c] + come[c] as u16 - gone[c] as u16);
            }
        }
        out
    }

    /// A row at a time, which goes through memory in order
    fn box_down(&self, radius: usize) -> Self {
        let mut out = Self::new(self.w, self.h);
        let (n, last) = (radius * 2 + 1, self.h - 1);
        let part = share(n);
        let row = |y: usize| self.px[y * self.w..(y + 1) * self.w].as_flattened();
        let mut sums = vec![0u16; self.w * 4];
        for i in 0..n {
            sums.iter_mut().zip(row(i.saturating_sub(radius).min(last))).for_each(|(s, v)| *s += *v as u16);
        }
        for y in 0..self.h {
            let to = out.px[y * self.w..(y + 1) * self.w].as_flattened_mut();
            let (gone, come) = (row(y.saturating_sub(radius)), row((y + radius + 1).min(last)));
            for (((to, s), g), c) in to.iter_mut().zip(&mut sums).zip(gone).zip(come) {
                *to = part(*s);
                *s = *s + *c as u16 - *g as u16;
            }
        }
        out
    }
}

/// Divides by `n` without dividing, which is slow
fn share(n: usize) -> impl Fn(u16) -> u8 {
    let k = 65536u32.div_ceil(n as u32);
    move |v| ((v as u32 * k) >> 16).min(255) as u8
}

/// Rounds down. The usual way asks the C library, as not every processor can.
fn whole(v: f32) -> i32 {
    let i = v as i32;
    i - (i as f32 > v) as i32
}

/// For each pixel from `from` to `to` of something drawn `scale` times smaller from `start`: which pixels of
/// the picture, which is `size` long, it is made of, and how much of each
fn taps(from: usize, to: usize, start: f32, scale: f32, n: usize, size: usize) -> Vec<[(usize, f32); 4]> {
    let one = |v: usize| {
        let mut out = [(0, 0.0); 4];
        for k in 0..n {
            let at = (v as f32 + (k as f32 + 0.5) / n as f32 - start) * scale - 0.5;
            let i = whole(at);
            let t = at - i as f32;
            for (j, (i, part)) in [(i, 1.0 - t), (i + 1, t)].into_iter().enumerate() {
                if (0..size as i32).contains(&i) {
                    out[k * 2 + j] = (i as usize, part / n as f32);
                }
            }
        }
        out
    };
    (from..to).map(one).collect()
}

pub struct Canvas<'a> {
    pub w: usize,
    pub h: usize,
    pub px: &'a mut [[u8; 4]],
    /// What has been drawn on: left, top, right, bottom
    pub used: [usize; 4],
    /// Only this part of it may be drawn on: left, top, right, bottom
    pub clip: [usize; 4],
}

/// The edge of a dock that dances
pub struct Wave<'a> {
    /// Which edge of the screen the dock is at
    pub position: &'a str,
    /// How high it is at a part of the way along, in pixels, and the highest it can be
    pub high: &'a dyn Fn(f32) -> f32,
    pub most: f32,
    /// Its light, of which the alpha is how much
    pub glow: Colour,
    /// Its colour towards both ends
    pub glow2: Colour,
    pub scale: f32,
}

impl Wave<'_> {
    /// How much light there is so far outside the edge, which faces away from the screen's by `out` and is raised by `up`
    fn shine(&self, d: f32, out: f32, up: f32) -> f32 {
        let s = self.scale;
        let near = if d < 0.0 { 0.42 * (d / (7.0 * s)).exp() + 0.5 * (d / (1.3 * s)).exp() } else { 0.42 * (-d / (3.0 * s)).exp() * smooth(9.0, 4.0, d / s) };
        self.glow.3 * out * near * (0.35 + 0.65 * (up / self.most.max(1.0) * 1.6).clamp(0.0, 1.0))
    }
}

/// How a dock without glass is lit, for all that is made of the same
#[derive(Clone, Copy)]
pub struct Lit {
    pub line: Colour,
    /// The rim from one end to the other. The alpha of the first is how strong it is
    pub rim: Colour,
    pub rim2: Colour,
    pub scale: f32,
}

impl Lit {
    /// `d` outside its edge, `level` from -1 at its top to 1 at its foot, `along` it from 0 to 1, and facing `up` by
    /// that much. Premultiplied, 0 to 255
    #[inline]
    fn shade(&self, fill: Colour, inside: f32, d: f32, level: f32, along: f32, up: f32) -> [f32; 4] {
        let (s, line, rim, rim2) = (self.scale, self.line, self.rim, self.rim2);
        let pale = (0.2126 * fill.0 + 0.7152 * fill.1 + 0.0722 * fill.2).clamp(0.0, 1.0);
        let fa = fill.3.clamp(0.0, 1.0);
        let edge_c = [rim.0 + (rim2.0 - rim.0) * along, rim.1 + (rim2.1 - rim.1) * along, rim.2 + (rim2.2 - rim.2) * along];
        let light_k = level * 0.5 + 0.5;
        let delta = (0.045 + (-0.035 - 0.045) * light_k) * (1.0 - 0.2 * pale);
        let hint = 0.09 * (1.0 - 0.6 * level);
        let body = [
            ((fill.0 + delta) * (1.0 - hint) + edge_c[0] * hint).clamp(0.0, 1.0),
            ((fill.1 + delta) * (1.0 - hint) + edge_c[1] * hint).clamp(0.0, 1.0),
            ((fill.2 + delta) * (1.0 - hint) + edge_c[2] * hint).clamp(0.0, 1.0),
        ];
        let mut rgb = [body[0] * fa * inside, body[1] * fa * inside, body[2] * fa * inside];
        let mut a = fa * inside;
        let border = inside * smooth(-1.5 * s, -0.5 * s, d);
        lay_rgb(&mut rgb, &mut a, [line.0, line.1, line.2], line.3 * border);
        let ring = (border * rim.3 * (0.55 - 0.25 * level)).clamp(0.0, 1.0);
        lay_rgb(&mut rgb, &mut a, edge_c, ring);
        if up > 0.0 {
            let band = smooth(-2.6 * s, -1.6 * s, d) * smooth(-0.6 * s, -1.4 * s, d);
            let shine = (inside * band * up * (0.14 + 0.61 * pale) * fa).clamp(0.0, 1.0);
            lay_rgb(&mut rgb, &mut a, [1.0, 1.0, 1.0], shine);
        }
        [rgb[2] * 255.0, rgb[1] * 255.0, rgb[0] * 255.0, a * 255.0]
    }
}

pub const UNUSED: [usize; 4] = [usize::MAX, usize::MAX, 0, 0];

/// What holds both
pub fn both(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// How far outside a rounded rectangle a point is; below 0 inside. And which way is out.
fn edge(r: &Rect, radius: f32, x: f32, y: f32) -> (f32, f32, f32) {
    let (px, py) = (x - r.x - r.w / 2.0, y - r.y - r.h / 2.0);
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
    let (qx, qy) = (px.abs() - r.w / 2.0 + radius, py.abs() - r.h / 2.0 + radius);
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let d = out + qx.max(qy).min(0.0) - radius;
    let (nx, ny) = if qx > 0.0 && qy > 0.0 {
        (qx / out, qy / out)
    } else if qx > qy {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    (d, nx * px.signum(), ny * py.signum())
}

/// How much of a rounded rectangle covers a point, 0 to 1
pub fn covered(r: &Rect, radius: f32, x: f32, y: f32) -> f32 {
    (0.5 - edge(r, radius, x, y).0).clamp(0.0, 1.0)
}

fn over(p: [u8; 4], c: [f32; 4], keep: f32) -> [u8; 4] {
    // Sure to be in range, and not a number that isn't one, as `max` leaves those out
    std::array::from_fn(|i| unsafe { (p[i] as f32 * keep + c[i] + 0.5).max(0.0).min(255.0).to_int_unchecked::<i32>() as u8 })
}

/// One premultiplied pixel over another
#[inline(always)]
fn lay_one(to: &mut [u8; 4], c: [u8; 4]) {
    match c[3] {
        0 => {}
        255 => *to = c,
        a => {
            let k = 255 - a as u32;
            (0..4).for_each(|i| to[i] = (c[i] as u32 + (to[i] as u32 * k + 127) / 255).min(255) as u8);
        }
    }
}

/// Two pixels, with `k` of 256 of the second, two of their parts at a time
#[inline(always)]
fn mixed(a: u32, b: u32, k: u32) -> u32 {
    const HALF: u32 = 0x00ff_00ff;
    let j = 256 - k;
    let even = ((a & HALF) * j + (b & HALF) * k + 0x0080_0080) >> 8;
    let odd = ((a >> 8) & HALF) * j + ((b >> 8) & HALF) * k + 0x0080_0080;
    (even & HALF) | (odd & !HALF)
}

/// A line of the slab from the edge that dances to the other
struct Column {
    /// How high the wave is here
    up: f32,
    /// How much less deep things are in the picture than on the stretched slab
    stretch: f32,
    /// How far into the round part at either end; below 0 between those
    corner: f32,
    /// How much light, of 256, and its colour
    light: f32,
    glow: u32,
}

/// The columns of a slab between its round ends, for `middle_row`
#[derive(Default)]
struct Middle {
    up: Vec<f32>,
    stretch: Vec<f32>,
    light: Vec<f32>,
    glow: Vec<u32>,
}

/// A row of `lay_wave` between the round ends of the slab, `d` below its edge: the same as each pixel worked out by
/// itself, but four at a time, with what every 64-bit processor can do. Says how many it did; the last few are left.
#[inline(always)]
fn middle_row<'p>(to: &mut [[u8; 4]], m: &Middle, (d, half, from, s): (f32, f32, f32, f32), light: &[f32], row: impl Fn(i32) -> Option<&'p [[u8; 4]]>) -> usize {
    use std::arch::x86_64::*;
    const FINE: f32 = 64.0;
    let n = to.len().min(m.up.len()) & !3;
    // Safe: SSE2 is part of x86-64, and all that is read or written is `i + 4 <= n` of slices at least that long
    unsafe {
        let (one, zero) = (|v| _mm_set1_ps(v), _mm_setzero_si128());
        // The two halves of four pixels, with 16 bits for each part, and a number for each pixel in the same places
        let wide = |c| (_mm_unpacklo_epi8(c, zero), _mm_unpackhi_epi8(c, zero));
        let each = |k| {
            let k = _mm_or_si128(k, _mm_slli_epi32::<16>(k));
            (_mm_unpacklo_epi32(k, k), _mm_unpackhi_epi32(k, k))
        };
        let mix = |a, b, k| {
            let j = _mm_sub_epi16(_mm_set1_epi16(256), k);
            _mm_srli_epi16::<8>(_mm_add_epi16(_mm_add_epi16(_mm_mullo_epi16(a, j), _mm_mullo_epi16(b, k)), _mm_set1_epi16(128)))
        };
        // Neighbours are mostly in the same rows of the picture
        let mut at = i32::MIN;
        let (mut near, mut next) = (None, None);
        for i in (0..n).step_by(4) {
            let (up, stretch) = (_mm_loadu_ps(m.up.as_ptr().add(i)), _mm_loadu_ps(m.stretch.as_ptr().add(i)));
            let (d, half) = (one(d), one(half));
            let above = _mm_cmplt_ps(_mm_add_ps(d, up), _mm_setzero_ps());
            let inside = _mm_sub_ps(half, _mm_mul_ps(_mm_sub_ps(half, d), stretch));
            let e = _mm_or_ps(_mm_and_ps(above, _mm_add_ps(d, up)), _mm_andnot_ps(above, inside));
            // The row of the picture in 256ths, far above 0 so that cutting off is rounding down
            let v = _mm_cvttps_epi32(_mm_add_ps(_mm_mul_ps(_mm_add_ps(e, one(from + 4096.0)), one(256.0)), one(0.5)));
            let (rows, k) = (_mm_sub_epi32(_mm_srai_epi32::<8>(v), _mm_set1_epi32(4096)), _mm_and_si128(v, _mm_set1_epi32(255)));
            let rows: [i32; 4] = std::mem::transmute(rows);
            let (mut a, mut b) = ([[0u8; 4]; 4], [[0u8; 4]; 4]);
            for q in 0..4 {
                if rows[q] != at {
                    (at, near, next) = (rows[q], row(rows[q]), row(rows[q] + 1));
                }
                if let Some(r) = near {
                    a[q] = r[i + q];
                }
                if let Some(r) = next {
                    b[q] = r[i + q];
                }
            }
            let (a, b): (__m128i, __m128i) = (std::mem::transmute(a), std::mem::transmute(b));
            let l = if light.is_empty() {
                zero
            } else {
                // Where in the table, in which outside the slab comes first
                let spot = _mm_add_ps(_mm_mul_ps(e, one(FINE / s)), one(9.0 * FINE + 1.5));
                let spot: [i32; 4] = std::mem::transmute(_mm_cvttps_epi32(_mm_max_ps(spot, _mm_setzero_ps())));
                let bright = spot.map(|k| light.get(k as usize).copied().unwrap_or(0.0));
                _mm_cvttps_epi32(_mm_add_ps(_mm_mul_ps(_mm_loadu_ps(bright.as_ptr()), _mm_loadu_ps(m.light.as_ptr().add(i))), one(0.5)))
            };
            if _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_or_si128(_mm_or_si128(a, b), l), zero)) == 0xffff {
                continue;
            }
            let ((a0, a1), (b0, b1), (k0, k1), (l0, l1)) = (wide(a), wide(b), each(k), each(l));
            let (g0, g1) = wide(_mm_loadu_si128(m.glow.as_ptr().add(i).cast()));
            let there = to.as_mut_ptr().add(i).cast::<__m128i>();
            let (t0, t1) = wide(_mm_loadu_si128(there));
            let over = |c, t| {
                let clear = _mm_sub_epi16(_mm_set1_epi16(255), _mm_shufflehi_epi16::<0xff>(_mm_shufflelo_epi16::<0xff>(c)));
                let under = _mm_add_epi16(_mm_mullo_epi16(t, clear), _mm_set1_epi16(128));
                // Divided by 255, rounded
                _mm_add_epi16(c, _mm_srli_epi16::<8>(_mm_add_epi16(under, _mm_srli_epi16::<8>(under))))
            };
            _mm_storeu_si128(there, _mm_packus_epi16(over(mix(mix(a0, b0, k0), g0, l0), t0), over(mix(mix(a1, b1, k1), g1, l1), t1)));
        }
    }
    n
}

/// The part of a row where a rounded rectangle has only its straight edge above or below, so that all of it is
/// as far outside: from and to where, and how far
fn straight(r: &Rect, radius: f32, y: f32) -> (f32, f32, f32) {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
    let qy = (y - r.y - r.h / 2.0).abs() - r.h / 2.0 + radius;
    let half = r.w / 2.0 - radius + qy.min(0.0);
    let middle = r.x + r.w / 2.0;
    (middle - half, middle + half, qy - radius)
}

/// The pixels whose middles are between these
fn pixels(from: f32, to: f32, x0: usize, x1: usize) -> (usize, usize) {
    let a = (whole(from + 0.5).max(0) as usize).clamp(x0, x1);
    (a, (whole(to + 0.5).max(0) as usize).clamp(a, x1))
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix_colour(a: Colour, b: Colour, k: f32) -> Colour {
    Colour(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k, a.3 + (b.3 - a.3) * k)
}

/// Lays a straight colour with `k` of it over premultiplied `rgb` and `a`
fn lay_rgb(rgb: &mut [f32; 3], a: &mut f32, c: [f32; 3], k: f32) {
    let k = k.clamp(0.0, 1.0);
    if k <= 0.0 {
        return;
    }
    let keep = 1.0 - k;
    for i in 0..3 {
        rgb[i] = c[i] * k + rgb[i] * keep;
    }
    *a = k + *a * keep;
}

impl<'a> Canvas<'a> {
    /// With what was drawn on it before wiped off, which is far less than all of it
    pub fn new(w: usize, h: usize, px: &'a mut [[u8; 4]], was: [usize; 4]) -> Self {
        for y in was[1]..was[3].min(h) {
            px[y * w + was[0]..y * w + was[2].min(w)].fill([0; 4]);
        }
        Self { w, h, px, used: UNUSED, clip: [0, 0, w, h] }
    }

    /// Draws only inside `r` from now on, so that the rest of what was drawn stays as it is
    pub fn set_clip(&mut self, r: &Rect) {
        let (x0, y0, x1, y1) = self.region(whole(r.x), whole(r.y), (r.x + r.w).ceil() as i32, (r.y + r.h).ceil() as i32);
        self.clip = [x0, y0, x1.max(x0), y1.max(y0)];
    }

    /// The pixels of a rectangle, inside the clip and the canvas
    fn region(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> (usize, usize, usize, usize) {
        let x0 = x0.clamp(0, self.w as i32).max(self.clip[0] as i32) as usize;
        let y0 = y0.clamp(0, self.h as i32).max(self.clip[1] as i32) as usize;
        let x1 = x1.clamp(0, self.w as i32).min(self.clip[2] as i32).max(x0 as i32) as usize;
        let y1 = y1.clamp(0, self.h as i32).min(self.clip[3] as i32).max(y0 as i32) as usize;
        (x0, y0, x1, y1)
    }

    /// Blank, as if nothing had been drawn here
    pub fn wipe(&mut self, r: &Rect) {
        let (x0, y0, x1, y1) = self.region(whole(r.x), whole(r.y), (r.x + r.w).ceil() as i32, (r.y + r.h).ceil() as i32);
        for y in y0..y1 {
            self.px[y * self.w + x0..y * self.w + x1].fill([0; 4]);
        }
    }

    /// One pixel of a straight colour, for what draws its own shapes (the weather), clipped to `clip`
    pub fn tint(&mut self, x: usize, y: usize, colour: Colour, k: f32) {
        if k <= 0.0 || x < self.clip[0] || x >= self.clip[2] || y < self.clip[1] || y >= self.clip[3] || x >= self.w || y >= self.h {
            return;
        }
        let a = colour.3 * k;
        if a <= 0.0 {
            return;
        }
        let p = &mut self.px[y * self.w + x];
        *p = over(*p, [colour.2 * a, colour.1 * a, colour.0 * a, a].map(|v| v * 255.0), 1.0 - a);
    }

    /// Lays a premultiplied colour (0 to 255) over a pixel
    pub fn over(&mut self, x: usize, y: usize, c: [f32; 4]) {
        let p = &mut self.px[y * self.w + x];
        *p = over(*p, c, 1.0 - c[3] / 255.0);
    }

    /// The same colour over part of a row
    fn over_row(&mut self, y: usize, from: usize, to: usize, c: [f32; 4]) {
        let keep = 1.0 - c[3] / 255.0;
        self.px[y * self.w + from..y * self.w + to].iter_mut().for_each(|p| *p = over(*p, c, keep));
    }

    /// The pixels a rectangle touches, which are then used
    fn area(&mut self, r: &Rect) -> (usize, usize, usize, usize) {
        let (x0, y0, x1, y1) = self.region(whole(r.x), whole(r.y), (r.x + r.w).ceil() as i32, (r.y + r.h).ceil() as i32);
        if x0 < x1 && y0 < y1 {
            self.used = both(self.used, [x0, y0, x1, y1]);
        }
        (x0, y0, x1, y1)
    }

    /// Colours by how far outside the rounded rectangle `r` a pixel of `all` is
    fn by_edge(&mut self, all: &Rect, r: &Rect, radius: f32, f: impl Fn(f32) -> Option<[f32; 4]>) {
        let (x0, y0, x1, y1) = self.area(all);
        for y in y0..y1 {
            let line = y as f32 + 0.5;
            let (from, to, d) = straight(r, radius, line);
            let (a, b) = pixels(from, to, x0, x1);
            for x in (x0..a).chain(b..x1) {
                if let Some(c) = f(edge(r, radius, x as f32 + 0.5, line).0) {
                    self.over(x, y, c);
                }
            }
            if a < b && let Some(c) = f(d) {
                self.over_row(y, a, b, c);
            }
        }
    }

    fn each(&mut self, r: &Rect, mut f: impl FnMut(f32, f32) -> Option<[f32; 4]>) {
        let (x0, y0, x1, y1) = self.area(r);
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some(c) = f(x as f32 + 0.5, y as f32 + 0.5) {
                    self.over(x, y, c);
                }
            }
        }
    }

    /// Too faint to see, but enough for the pointer to find
    pub fn touchable(&mut self, r: Rect) {
        let (x0, y0, x1, y1) = self.region(whole(r.x), whole(r.y), (r.x + r.w).ceil() as i32, (r.y + r.h).ceil() as i32);
        if x0 < x1 && y0 < y1 {
            self.used = both(self.used, [x0, y0, x1, y1]);
        }
        for y in y0..y1 {
            for p in &mut self.px[y * self.w + x0..y * self.w + x1] {
                if p[3] == 0 {
                    p[3] = 1;
                }
            }
        }
    }

    /// What is drawn here, to be laid down again as it is
    pub fn copy(&self, r: &Rect) -> (usize, usize, Picture) {
        let (x0, y0) = ((r.x.floor().max(0.0) as usize).min(self.w), (r.y.floor().max(0.0) as usize).min(self.h));
        let (x1, y1) = (((r.x + r.w).ceil().max(0.0) as usize).clamp(x0, self.w), ((r.y + r.h).ceil().max(0.0) as usize).clamp(y0, self.h));
        let mut p = Picture::new(x1 - x0, y1 - y0);
        for y in y0..y1 {
            p.px[(y - y0) * p.w..(y - y0 + 1) * p.w].copy_from_slice(&self.px[y * self.w + x0..y * self.w + x1]);
        }
        (x0, y0, p)
    }

    pub fn paste(&mut self, (x, y, p): &(usize, usize, Picture)) {
        self.put(p, *x, *y);
    }

    /// In place of what is there
    pub fn put(&mut self, p: &Picture, x: usize, y: usize) {
        if p.w == 0 || p.h == 0 || x + p.w > self.w || y + p.h > self.h {
            return;
        }
        let (x0, y0, x1, y1) = self.region(x as i32, y as i32, (x + p.w) as i32, (y + p.h) as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.used = both(self.used, [x0, y0, x1, y1]);
        for row in y0..y1 {
            let j = row - y;
            self.px[row * self.w + x0..row * self.w + x1].copy_from_slice(&p.px[j * p.w + (x0 - x)..j * p.w + (x1 - x)]);
        }
    }

    /// Over what is there, with its top left corner here, which may be outside
    pub fn lay(&mut self, p: &Picture, left: i32, top: i32) {
        let (x0, y0, x1, y1) = self.region(left, top, left + p.w as i32, top + p.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.used = both(self.used, [x0, y0, x1, y1]);
        for y in y0..y1 {
            let from = &p.px[(y as i32 - top) as usize * p.w + (x0 as i32 - left) as usize..][..x1 - x0];
            let to = &mut self.px[y * self.w + x0..][..x1 - x0];
            to.iter_mut().zip(from).for_each(|(t, f)| lay_one(t, *f));
        }
    }

    /// As `lay`, for a picture of the slab `r`, but with the half of that away from the edge of the screen
    /// stretched so that it reaches a wave, and light along it. This is every frame of a dock that dances, so
    /// all that is the same down a column is worked out once, and what depends on how deep it is comes from a table.
    pub fn lay_wave(&mut self, p: &Picture, left: i32, top: i32, r: Rect, radius: f32, wave: &Wave) {
        // Which way the wave is: to the right, to the left or up
        let side = match wave.position {
            "left" => 0,
            "right" => 1,
            _ => 2,
        };
        let (l, t, s) = (left as f32, top as f32, wave.scale);
        // Along the edge that dances, and from there into the slab
        let (start, long, half, wide, deep) = if side == 2 { (r.x - l, r.w, r.h / 2.0, p.w, p.h) } else { (r.y - t, r.h, r.w / 2.0, p.h, p.w) };
        let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
        let (a, b) = (wave.glow, wave.glow2);
        let columns: Vec<Column> = (0..wide)
            .map(|i| {
                let along = i as f32 + 0.5 - start;
                let up = (wave.high)(along / long).clamp(-half / 2.0, wave.most);
                let k = smooth(0.1, 0.95, (along / long * 2.0 - 1.0).abs());
                Column {
                    up,
                    stretch: half / (half + up),
                    corner: (along - long / 2.0).abs() - long / 2.0 + radius,
                    light: a.3 * (0.35 + 0.65 * (up / wave.most.max(1.0) * 1.6).clamp(0.0, 1.0)) * 256.0,
                    glow: u32::from_ne_bytes([a.2 + (b.2 - a.2) * k, a.1 + (b.1 - a.1) * k, a.0 + (b.0 - a.0) * k, 1.0].map(|v| (v * 255.0 + 0.5) as u8)),
                }
            })
            .collect();
        // Only as far out as it is now, which is mostly much less than it can be
        let rise = columns.iter().fold(0.0, |m: f32, c| m.max(c.up)).ceil();
        let (w, h) = (p.w as f32, p.h as f32);
        let all = [Rect::new(l, t, w + rise, h), Rect::new(l - rise, t, w + rise, h), Rect::new(l, t - rise, w, h + rise)][side];
        let (x0, y0, x1, y1) = self.area(&all);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        const FINE: f32 = 64.0; // steps to a pixel
        let table = |far: f32, f: fn(f32) -> f32| (0..=(far * FINE) as usize + 1).map(|i| f(i as f32 / FINE)).collect::<Vec<f32>>();
        let lit = a.3 > 0.0;
        let inside = table(if lit { half / s } else { 0.0 }, |d: f32| 0.42 * (-d / 7.0).exp() + 0.5 * (-d / 1.3).exp());
        let outside = table(if lit { 9.0 } else { 0.0 }, |d: f32| 0.42 * (-d / 3.0).exp() * smooth(9.0, 4.0, d));
        // How much light there is, of 256, this deep in the slab as it was before it was stretched
        let light = |c: &Column, e: f32| {
            let down = radius - e;
            let (d, out) = if c.corner <= 0.0 {
                // Further in than from the side, whose edge has no light
                if c.corner > down {
                    return 0;
                }
                (-e, 1.0)
            } else if down <= 0.0 {
                return 0;
            } else {
                let far = (c.corner * c.corner + down * down).sqrt();
                (far - radius, down / far)
            };
            let from = if d < 0.0 { &inside } else { &outside };
            let near = from.get((d.abs() / s * FINE + 0.5) as usize).copied().unwrap_or(0.0);
            (c.light * out * near + 0.5) as u32
        };

        // How far apart pixels are in the picture, going in and along
        let (inwards, along) = if side == 2 { (p.w, 1) } else { (1, p.w) };
        let from = [r.x + r.w - l, r.x - l, r.y - t][side] - 0.5;
        let at = |n: i32, i: usize| if (0..deep as i32).contains(&n) { u32::from_ne_bytes(p.px[n as usize * inwards + i * along]) } else { 0 };
        let one = |to: &mut [u8; 4], i: usize, d: f32| {
            let c = &columns[i];
            let e = if d < -c.up { d + c.up } else { half - (half - d) * c.stretch };
            let v = if side == 0 { from - e } else { from + e };
            let n = whole(v);
            let (a, b) = (at(n, i), at(n + 1, i));
            let k = if lit { light(c, e) } else { 0 };
            if a | b == 0 && k == 0 {
                return;
            }
            let mut now = mixed(a, b, ((v - n as f32) * 256.0 + 0.5) as u32);
            if k > 0 {
                now = mixed(now, c.glow, k);
            }
            lay_one(to, now.to_ne_bytes());
        };

        // Between the round ends light depends only on how deep it is, of which below 0 is outside
        let (mut flat, mut middle_columns, mut by_depth) = ((0, 0), Middle::default(), Vec::new());
        if side == 2 {
            let shown = &columns[(x0 as i32 - left) as usize..][..x1 - x0];
            let round = |c: &Column| c.corner > radius - half;
            flat.0 = shown.iter().position(|c| !round(c)).unwrap_or(0);
            flat.1 = shown[flat.0..].iter().position(round).map_or(shown.len(), |n| flat.0 + n);
            for c in &shown[flat.0..flat.1] {
                middle_columns.up.push(c.up);
                middle_columns.stretch.push(c.stretch);
                middle_columns.light.push(c.light);
                middle_columns.glow.push(c.glow);
            }
            if lit {
                by_depth = outside.iter().rev().chain(&inside[1..]).copied().collect();
            }
        }
        for y in y0..y1 {
            let to = &mut self.px[y * self.w + x0..y * self.w + x1];
            let row = y as i32 - top;
            let middle = y as f32 + 0.5;
            let first = (x0 as i32 - left) as usize; // for the dock at the bottom, where nothing is left of it
            if side == 2 {
                let d = middle - r.y;
                if d >= half {
                    // From here on it never moves
                    let from = &p.px[row as usize * p.w + first..][..to.len()];
                    to.iter_mut().zip(from).for_each(|(t, f)| lay_one(t, *f));
                } else {
                    // In the round ends one by one, and between those many at a time
                    let n = middle_row(&mut to[flat.0..flat.1], &middle_columns, (d, half, from, s), &by_depth, |n| {
                        (0..deep as i32).contains(&n).then(|| &p.px[n as usize * p.w + first + flat.0..][..flat.1 - flat.0])
                    });
                    to.iter_mut().enumerate().filter(|(i, _)| !(flat.0..flat.0 + n).contains(i)).for_each(|(i, t)| one(t, first + i, d));
                }
                continue;
            }
            let i = row as usize;
            // Where the half that never moves begins, or ends
            let split = if side == 0 { whole(r.x + r.w - half - 0.5) + 1 } else { (r.x + half - 0.5).ceil() as i32 };
            let split = (split.max(0) as usize).clamp(x0, x1);
            let (a, b) = to.split_at_mut(split - x0);
            let (still, moving, still_at, moving_at) = if side == 0 { (a, b, x0, split) } else { (b, a, split, x0) };
            if !still.is_empty() {
                let from = &p.px[i * p.w + (still_at as i32 - left) as usize..][..still.len()];
                still.iter_mut().zip(from).for_each(|(t, f)| lay_one(t, *f));
            }
            for (n, t) in moving.iter_mut().enumerate() {
                let x = (moving_at + n) as f32 + 0.5;
                one(t, i, if side == 0 { r.x + r.w - x } else { x - r.x });
            }
        }
    }

    pub fn round(&mut self, r: Rect, radius: f32, colour: Colour) {
        self.by_edge(&r, &r, radius, |d| {
            let a = (0.5 - d).clamp(0.0, 1.0) * colour.3;
            (a > 0.0).then(|| [colour.2 * a, colour.1 * a, colour.0 * a, a].map(|v| v * 255.0))
        });
    }

    /// As `round`, from one colour at the left to another at the right, each as see-through as it says
    pub fn round_between(&mut self, r: Rect, radius: f32, from: Colour, to: Colour) {
        self.each(&r, |x, y| {
            let a = (0.5 - edge(&r, radius, x, y).0).clamp(0.0, 1.0);
            let k = ((x - r.x) / r.w / 0.7 - 0.36).clamp(0.0, 1.0);
            let a = a * (from.3 + (to.3 - from.3) * k);
            (a > 0.0).then(|| [from.2 + (to.2 - from.2) * k, from.1 + (to.1 - from.1) * k, from.0 + (to.0 - from.0) * k, 1.0].map(|v| v * a * 255.0))
        });
    }

    pub fn outline(&mut self, r: Rect, radius: f32, width: f32, colour: Colour) {
        self.by_edge(&r, &r, radius, |d| {
            let a = (0.5 - d).clamp(0.0, 1.0).min((d + width + 0.5).clamp(0.0, 1.0)) * colour.3;
            (a > 0.0).then(|| [colour.2 * a, colour.1 * a, colour.0 * a, a].map(|v| v * 255.0))
        });
    }

    pub fn shadow(&mut self, r: Rect, radius: f32, size: f32) {
        self.by_edge(&r.grown(size), &r, radius, |d| {
            let a = 0.30 * (1.0 - (d - 1.0).max(0.0) / size).max(0.0).powi(3) * (d + 0.5).clamp(0.0, 1.0);
            (a > 0.002).then(|| [0.0, 0.0, 0.0, a * 255.0])
        });
    }

    pub fn picture(&mut self, p: &Picture, r: Rect, opacity: f32) {
        let (sx, sy) = (p.w as f32 / r.w, p.h as f32 / r.h);
        // More than one sample a pixel when shrinking, or edges sparkle as icons grow
        let n = if sx > 1.2 { 2 } else { 1 };
        let (x0, y0, x1, y1) = self.area(&r);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // Across first and then down, so that what goes into several rows is worked out once
        let (across, down) = (taps(x0, x1, r.x, sx, n, p.w), taps(y0, y1, r.y, sy, n, p.h));
        let wide = x1 - x0;
        let first = down.iter().flatten().filter(|t| t.1 > 0.0).map(|t| t.0).min().unwrap_or(0);
        let last = down.iter().flatten().filter(|t| t.1 > 0.0).map(|t| t.0 + 1).max().unwrap_or(0);
        let mut rows = Vec::with_capacity(wide * last.saturating_sub(first));
        for y in first..last {
            let from = &p.px[y * p.w..(y + 1) * p.w];
            rows.extend(across.iter().map(|taps| {
                let mut sum = [0.0f32; 4];
                for (i, k) in &taps[..n * 2] {
                    let c = from[*i];
                    (0..4).for_each(|j| sum[j] += c[j] as f32 * k);
                }
                sum
            }));
        }
        let mut line = vec![[0.0f32; 4]; wide];
        for (y, taps) in (y0..y1).zip(&down) {
            line.fill([0.0; 4]);
            for (i, k) in taps.iter().filter(|t| t.1 > 0.0) {
                let k = k * opacity;
                for (l, c) in line.iter_mut().zip(&rows[(i - first) * wide..][..wide]) {
                    (0..4).for_each(|j| l[j] += c[j] * k);
                }
            }
            for (x, c) in line.iter().enumerate().filter(|c| c.1[3] > 0.0) {
                self.over(x0 + x, y, *c);
            }
        }
    }

    /// A picture filling a rounded rectangle, cut to its shape
    pub fn framed(&mut self, p: &Picture, r: Rect, radius: f32, opacity: f32) {
        let scale = (r.w / p.w as f32).max(r.h / p.h as f32);
        let (ox, oy) = ((p.w as f32 * scale - r.w) / 2.0, (p.h as f32 * scale - r.h) / 2.0);
        let n = if scale < 0.8 { 2 } else { 1 };
        self.each(&r, |x, y| {
            let a = (0.5 - edge(&r, radius, x, y).0).clamp(0.0, 1.0) * opacity;
            if a <= 0.0 {
                return None;
            }
            let mut sum = [0.0f32; 4];
            for j in 0..n {
                for i in 0..n {
                    let off = |k: usize| (k as f32 + 0.5) / n as f32 - 0.5;
                    let c = p.clamped((x + off(i) - r.x + ox) / scale - 0.5, (y + off(j) - r.y + oy) / scale - 0.5);
                    (0..4).for_each(|k| sum[k] += c[k]);
                }
            }
            Some(sum.map(|v| v * a / (n * n) as f32))
        });
    }

    /// A line with round ends
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, colour: Colour) {
        let r = Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()).grown(width);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = (dx * dx + dy * dy).max(0.0001);
        self.each(&r, |x, y| {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / long).clamp(0.0, 1.0);
            let d = (x - a.0 - dx * t).hypot(y - a.1 - dy * t) - width / 2.0;
            let k = (0.5 - d).clamp(0.0, 1.0) * colour.3;
            (k > 0.0).then(|| [colour.2 * k, colour.1 * k, colour.0 * k, k].map(|v| v * 255.0))
        });
    }

    /// A triangle pointing right, or left if `w` is below 0
    pub fn arrow(&mut self, x: f32, y: f32, w: f32, h: f32, colour: Colour) {
        self.each(&Rect::new(x.min(x + w), y, w.abs(), h), |px, py| {
            let along = (px - x) / w; // 0 at the flat side, 1 at the tip
            let k = ((1.0 - along) * h / 2.0 - (py - y - h / 2.0).abs() + 0.5).clamp(0.0, 1.0) * colour.3;
            (k > 0.0).then(|| [colour.2 * k, colour.1 * k, colour.0 * k, k].map(|v| v * 255.0))
        });
    }

    /// Lays a straight colour over the pixels in `r` where `f` returns one, by the middle of each
    pub fn paint(&mut self, r: &Rect, mut f: impl FnMut(f32, f32) -> Option<Colour>) {
        self.each(r, |x, y| {
            f(x, y).map(|c| {
                let a = c.3.clamp(0.0, 1.0);
                [c.2 * a * 255.0, c.1 * a * 255.0, c.0 * a * 255.0, a * 255.0]
            })
        });
    }

    /// A rounded rectangle from one colour to another along `dir`, which points to the colour it grows to
    pub fn round_linear(&mut self, r: Rect, radius: f32, from: Colour, to: Colour, dir: (f32, f32)) {
        let len = dir.0.abs().max(dir.1.abs()).max(0.001);
        let span = if dir.0.abs() >= dir.1.abs() { r.w / len } else { r.h / len };
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        self.each(&r, |x, y| {
            let a = (0.5 - edge(&r, radius, x, y).0).clamp(0.0, 1.0);
            if a <= 0.0 {
                return None;
            }
            let k = (((x - cx) * dir.0 + (y - cy) * dir.1) / span.max(0.001) + 0.5).clamp(0.0, 1.0);
            let c = mix_colour(from, to, k);
            let alpha = c.3 * a;
            (alpha > 0.0).then(|| [c.2 * alpha, c.1 * alpha, c.0 * alpha, alpha].map(|v| v * 255.0))
        });
    }

    /// A line or bar that fades at both ends, as the dividers do
    pub fn fade(&mut self, r: Rect, radius: f32, colour: Colour, vertical: bool) {
        self.each(&r, |x, y| {
            let a = (0.5 - edge(&r, radius, x, y).0).clamp(0.0, 1.0);
            if a <= 0.0 {
                return None;
            }
            let t = if vertical { (y - r.y) / r.h.max(0.001) } else { (x - r.x) / r.w.max(0.001) };
            let along = (1.0 - (2.0 * t - 1.0).abs()).clamp(0.0, 1.0);
            let alpha = a * along * colour.3;
            (alpha > 0.0).then(|| [colour.2 * alpha, colour.1 * alpha, colour.0 * alpha, alpha].map(|v| v * 255.0))
        });
    }

    /// The dock without glass: lit from above, with a hint of the accent and a rim from `rim` to `rim2`
    #[allow(clippy::too_many_arguments)]
    pub fn lit_slab(&mut self, r: Rect, radius: f32, fill: Colour, line: Colour, rim: Colour, rim2: Colour, position: &str, scale: f32) {
        let s = scale.max(0.1);
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let sideways = position != "bottom";
        let (half_along, half_deep) = if sideways { (r.h / 2.0, r.w / 2.0) } else { (r.w / 2.0, r.h / 2.0) };
        let lit = Lit { line, rim, rim2, scale: s };
        let shade = |x: f32, y: f32, d: f32, nx: f32, ny: f32| -> Option<[f32; 4]> {
            let inside = smooth(0.5, -0.5, d);
            if inside <= 0.0 {
                return None;
            }
            let (wx, wy) = (x - cx, y - cy);
            let (lx, ly, lny) = match position {
                "left" => (wy, -wx, -nx),
                "right" => (wy, wx, nx),
                _ => (wx, wy, ny),
            };
            let level = (ly / half_deep.max(0.001)).clamp(-1.0, 1.0);
            let edge_k = smooth(-0.9, 0.9, lx / half_along.max(0.001));
            Some(lit.shade(fill, inside, d, level, edge_k, -lny))
        };
        let (x0, y0, x1, y1) = self.area(&r);
        for y in y0..y1 {
            let line = y as f32 + 0.5;
            let (from, to, d_row) = straight(&r, radius, line);
            let (a, b) = pixels(from, to, x0, x1);
            let ny_row = if line < cy { -1.0 } else { 1.0 };
            for x in (x0..a).chain(b..x1) {
                let (d, nx, ny) = edge(&r, radius, x as f32 + 0.5, line);
                if let Some(c) = shade(x as f32 + 0.5, line, d, nx, ny) {
                    self.over(x, y, c);
                }
            }
            for x in a..b {
                if let Some(c) = shade(x as f32 + 0.5, line, d_row, 0.0, ny_row) {
                    self.over(x, y, c);
                }
            }
        }
    }

    /// The pointer's light on the dock, `at` from its middle. Drawn over it each time, as only this small part moves
    pub fn lamp(&mut self, r: Rect, radius: f32, at: f32, strength: f32, colour: Colour, sideways: bool, scale: f32) {
        if strength <= 0.0 {
            return;
        }
        let half = if sideways { r.w } else { r.h } / 2.0;
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let reach = half * 1.5;
        let near = if sideways { Rect::new(r.x, (cy + at - reach).max(r.y), r.w, reach * 2.0) } else { Rect::new((cx + at - reach).max(r.x), r.y, reach * 2.0, r.h) };
        self.each(&near, |x, y| {
            let (d, _, _) = edge(&r, radius, x, y);
            let inside = smooth(0.5, -0.5, d);
            let (along, deep) = if sideways { (y - cy, x - cx) } else { (x - cx, y - cy) };
            let (ax, ay) = ((along - at) / reach.max(0.001), deep / (half * 1.4).max(0.001));
            let map = (1.0 - ax * ax - ay * ay).max(0.0);
            let border = smooth(-1.5 * scale, -0.5 * scale, d);
            let a = (strength * map * map * inside * (0.2 + 0.8 * border)).clamp(0.0, 1.0);
            (a > 0.0).then(|| [colour.2 * a, colour.1 * a, colour.0 * a, a].map(|v| v * 255.0))
        });
    }

    /// A picture whose alpha is how much of `colour` to lay down
    pub fn ink(&mut self, p: &Picture, x: f32, y: f32, colour: Colour) {
        let (x, y) = (x.round(), y.round());
        self.each(&Rect::new(x, y, p.w as f32, p.h as f32), |px, py| {
            let a = p.at((px - x) as i32, (py - y) as i32)[3] / 255.0 * colour.3;
            (a > 0.0).then(|| [colour.2 * a, colour.1 * a, colour.0 * a, a].map(|v| v * 255.0))
        });
    }

    /// Liquid glass, as in glass.frag: the rim bends what is behind like a lens, splits its colours a
    /// little and catches the light, and the middle is blurred and tinted. `sharp` and `soft` are half
    /// size pictures of what is behind, whose corner is at `from` on this canvas.
    pub fn glass(&mut self, r: Rect, radius: f32, sharp: &Picture, soft: &Picture, from: (f32, f32), tint: Colour, amount: f32, scale: f32) {
        let margin = 22.0 * scale;
        self.shadow(r, radius, margin);
        let bezel = (18.0 * scale).min(r.w.min(r.h) * 0.42);
        let bend = bezel * 1.9;
        let tint = [tint.2, tint.1, tint.0];
        let half = |v: f32, from: f32| (v - from) / 2.0 - 0.5;
        // All that depends on how far from the edge it is: how much of the lens there is, and how far that bends
        let lens = |d: f32| {
            let t = (1.0 + d / bezel).clamp(0.0, 1.0);
            (t, (1.0 - (1.0 - t * t).max(0.0).sqrt()) * bend)
        };
        // And what it does to the colour behind
        let light = |d: f32, t: f32, nx: f32, ny: f32, y: f32| {
            let facing = nx * -0.447 + ny * -0.894;
            let rim = smooth(-2.2, -0.9, d);
            let rim = if rim > 0.0 { rim * (0.10 + 0.55 * facing.max(0.0).powf(1.5) + 0.28 * (-facing).max(0.0).powi(2)) } else { 0.0 };
            let top = 0.05 * smooth(0.1, -1.0, (y - r.y - r.h / 2.0) / (r.h / 2.0));
            (amount * (1.0 - 0.45 * t), rim + t * t * t * 0.07 + top)
        };
        let finish = |c: [f32; 3], k: f32, more: f32, inside: f32| {
            let grey = c[2] * 0.2126 + c[1] * 0.7152 + c[0] * 0.0722;
            let one = |i: usize| ((grey + (c[i] - grey) * 1.35) * (1.0 - k) + tint[i] * k + more) * inside * 255.0;
            [one(0), one(1), one(2), inside * 255.0]
        };
        // Red, green and blue bend by different amounts, but only where it shows
        let split = |t: f32| if t > 0.05 { [0.86, 1.0, 1.14] } else { [1.0; 3] };
        let look = |u: [f32; 3], v: [f32; 3], t: f32| {
            let k = t * 0.65;
            let one = |i: usize| {
                let (a, b) = (soft.clamped(u[i], v[i]), if t > 0.0 { sharp.clamped(u[i], v[i]) } else { [0.0; 4] });
                [0, 1, 2].map(|j| (a[j] * (1.0 - k) + b[j] * k) / 255.0)
            };
            if t > 0.05 { [one(2)[0], one(1)[1], one(0)[2]] } else { one(1) }
        };
        let (x0, y0, x1, y1) = self.area(&r);
        let mut behind: Vec<[f32; 4]> = Vec::new();
        for row in y0..y1 {
            let y = row as f32 + 0.5;
            let (start, end, d) = straight(&r, radius, y);
            let (a, b) = pixels(start, end, x0, x1);
            for column in (x0..a).chain(b..x1) {
                let x = column as f32 + 0.5;
                let (d, nx, ny) = edge(&r, radius, x, y);
                let inside = smooth(0.6, -0.6, d);
                if inside <= 0.0 {
                    continue;
                }
                let (t, shift) = lens(d);
                let far = split(t);
                let c = look(far.map(|f| half(x - nx * shift * f, from.0)), far.map(|f| half(y - ny * shift * f, from.1)), t);
                let (k, more) = light(d, t, nx, ny, y);
                self.over(column, row, finish(c, k, more, inside).map(|v| v.clamp(0.0, inside * 255.0)));
            }
            let inside = smooth(0.6, -0.6, d);
            if a >= b || inside <= 0.0 {
                continue;
            }
            // Between the corners it bends only up or down, by as much all along the row. So what is behind the row
            // is mixed once, half as many pixels as there are here, and the rest is going along that.
            let (t, shift) = lens(d);
            let ny = (y - r.y - r.h / 2.0).signum();
            let (k, more) = light(d, t, 0.0, ny, y);
            let edge_of = (soft.w as f32 - 1.001).max(0.0);
            let along = |x: usize| half(x as f32 + 0.5, from.0).clamp(0.0, edge_of);
            let (left, right) = (whole(along(a)) as usize, whole(along(b - 1)) as usize + 1);
            let v = split(t).map(|f| half(y - ny * shift * f, from.1));
            let v = [v[2], v[1], v[0]]; // blue comes first
            behind.clear();
            let lines = v.map(|v| (soft.line(v), sharp.line(v)));
            let mix = t * 0.65;
            behind.extend((left..=right).map(|u| {
                let c = std::array::from_fn(|j| {
                    let ((a, b, down), (e, f, _)) = lines[j];
                    let u = u.min(a.len() - 1);
                    let at = |a: &[[u8; 4]], b: &[[u8; 4]]| a[u][j] as f32 * (1.0 - down) + b[u][j] as f32 * down;
                    (if mix > 0.0 { at(a, b) * (1.0 - mix) + at(e, f) * mix } else { at(a, b) }) / 255.0
                });
                finish(c, k, more, inside)
            }));
            let (most, keep) = (inside * 255.0, 1.0 - inside);
            for (x, to) in (a..b).zip(&mut self.px[row * self.w + a..row * self.w + b]) {
                let u = along(x);
                let i = whole(u);
                let (part, i) = (u - i as f32, i as usize - left);
                let (p, q) = (behind[i], behind[i + 1]);
                *to = over(*to, std::array::from_fn(|j| (p[j] + (q[j] - p[j]) * part).max(0.0).min(most)), keep);
            }
        }
    }
}

#[cfg(test)]
impl Canvas<'_> {
    /// What `lay_wave` has to look like: the same, worked out anew for each pixel
    pub fn lay_wave_plainly(&mut self, p: &Picture, left: i32, top: i32, r: Rect, radius: f32, wave: &Wave) {
        let (l, t, w, h) = (left as f32, top as f32, p.w as f32, p.h as f32);
        let most = wave.most.ceil();
        // Which way the wave is
        let side = match wave.position {
            "left" => 0,
            "right" => 1,
            _ => 2,
        };
        let all = [Rect::new(l, t, w + most, h), Rect::new(l - most, t, w + most, h), Rect::new(l, t - most, w, h + most)][side];
        let (x0, y0, x1, y1) = self.area(&all);
        let (from, to, start, long, half) = if side == 2 { (x0, x1, r.x, r.w, r.h / 2.0) } else { (y0, y1, r.y, r.h, r.w / 2.0) };
        let high: Vec<f32> = (from..to).map(|i| (wave.high)((i as f32 + 0.5 - start) / long).clamp(-half / 2.0, wave.most)).collect();
        let (a, b) = (wave.glow, wave.glow2);
        let tones: Vec<[f32; 4]> = (from..to)
            .map(|i| {
                let k = smooth(0.1, 0.95, ((i as f32 + 0.5 - start) / long * 2.0 - 1.0).abs());
                [a.2 + (b.2 - a.2) * k, a.1 + (b.1 - a.1) * k, a.0 + (b.0 - a.0) * k, 1.0].map(|v| v * 255.0)
            })
            .collect();
        let s = wave.scale;
        for y in y0..y1 {
            for x in x0..x1 {
                let along = if side == 2 { x } else { y } - from;
                let up = high[along];
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                // How deep in the slab it is, and what of the picture is there
                let d = [r.x + r.w - fx, fx - r.x, fy - r.y][side];
                let e = if d < -up { d + up } else if d < half { half - (half - d) * half / (half + up) } else { d };
                let (u, v) = [(r.x + r.w - e, fy), (r.x + e, fy), (fx, r.y + e)][side];
                let mut c = p.between(u - l - 0.5, v - t - 0.5);
                if wave.glow.3 > 0.0 && e < half {
                    let (d, nx, ny) = edge(&r, radius, u, v);
                    let out = [nx, -nx, -ny][side].max(0.0);
                    let near = if d < 0.0 { 0.42 * (d / (7.0 * s)).exp() + 0.5 * (d / (1.3 * s)).exp() } else { 0.42 * (-d / (3.0 * s)).exp() * smooth(9.0, 4.0, d / s) };
                    let light = wave.glow.3 * out * near * (0.35 + 0.65 * (up / wave.most.max(1.0) * 1.6).clamp(0.0, 1.0));
                    c = std::array::from_fn(|i| c[i] * (1.0 - light) + tones[along][i] * light);
                }
                if c[3] >= 0.5 {
                    self.over(x, y, c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_a_flat_colour() {
        let p = Picture { w: 40, h: 20, px: vec![[10, 100, 200, 255]; 800] };
        assert!(p.blurred(5).px.iter().all(|c| *c == [10, 100, 200, 255]));
        assert_eq!((p.blurred(5).w, p.blurred(5).h), (40, 20));
    }

    #[test]
    fn fitting_centres_and_keeps_shape() {
        let p = Picture { w: 200, h: 100, px: vec![[255; 4]; 20000] };
        let f = p.fitted(50);
        assert_eq!(f.px[0], [0; 4]);
        assert!(f.px[25 * 50 + 25][3] > 250);
    }

    #[test]
    fn trimming_only_small_icons() {
        let mut p = Picture::new(256, 256);
        (0..256).for_each(|i| p.px[i] = [255; 4]); // the frame
        for y in 112..144 {
            (112..144).for_each(|x| p.px[y * 256 + x] = [255; 4]);
        }
        let t = p.trimmed();
        assert_eq!((t.w, t.h), (32, 32));
        let full = Picture { w: 64, h: 64, px: vec![[255; 4]; 4096] };
        assert_eq!(full.trimmed().w, 64);
    }

    #[test]
    fn glass_is_solid_inside_and_clear_outside() {
        let behind = Picture { w: 100, h: 50, px: vec![[80, 120, 40, 255]; 5000] };
        let mut px = vec![[0u8; 4]; 200 * 100];
        let mut c = Canvas::new(200, 100, &mut px, UNUSED);
        c.glass(Rect::new(50.0, 30.0, 100.0, 40.0), 12.0, &behind, &behind, (0.0, 0.0), Colour::hex(0), 0.0, 1.0);
        assert_eq!(px[50 * 200 + 100][3], 255);
        assert_eq!(px[0], [0; 4]);
    }

    #[test]
    fn a_straight_edge_is_as_far_all_along() {
        for (r, radius) in [(Rect::new(10.3, 5.6, 300.0, 78.0), 22.0), (Rect::new(4.0, 4.0, 40.0, 200.0), 30.0), (Rect::new(0.5, 9.0, 80.0, 50.0), 0.0)] {
            for y in 0..220 {
                let y = y as f32 + 0.5;
                let (from, to, d) = straight(&r, radius, y);
                let (a, b) = pixels(from, to, 0, 400);
                assert!((a..b).all(|x| (edge(&r, radius, x as f32 + 0.5, y).0 - d).abs() < 0.001), "{r:?} {y}");
            }
        }
    }

    #[test]
    fn a_picture_keeps_its_colour_at_any_size() {
        let p = Picture { w: 90, h: 90, px: vec![[10, 100, 200, 255]; 8100] };
        for size in [30.0, 62.0, 90.0, 131.0] {
            let mut px = vec![[0u8; 4]; 200 * 200];
            Canvas::new(200, 200, &mut px, UNUSED).picture(&p, Rect::new(20.0, 20.0, size, size), 1.0);
            assert_eq!((px[30 * 200 + 30], px[19 * 200 + 30], px[40 * 200 + 20 + size as usize]), ([10, 100, 200, 255], [0; 4], [0; 4]));
        }
    }

    #[test]
    fn a_layer_looks_as_if_drawn_there() {
        let draw = |c: &mut Canvas, x: f32| {
            c.shadow(Rect::new(x + 20.0, 20.0, 60.0, 40.0), 12.0, 15.0);
            c.round(Rect::new(x + 20.0, 20.0, 60.0, 40.0), 12.0, Colour::hex(0x3366cc).alpha(0.7));
        };
        let under = vec![[40u8, 90, 160, 255]; 200 * 100];
        let (mut once, mut laid) = (under.clone(), under);
        let mut layer = Picture::new(100, 80);
        draw(&mut Canvas::new(100, 80, &mut layer.px, UNUSED), 0.0);
        draw(&mut Canvas::new(200, 100, &mut once, UNUSED), 130.0);
        Canvas::new(200, 100, &mut laid, UNUSED).lay(&layer, 130, 0);
        let far = once.iter().flatten().zip(laid.iter().flatten()).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(far <= Some(2), "{far:?}");
    }

    /// How long the glass of a preview takes, drawn and laid down again
    #[test]
    fn a_tint_between_two_colours_can_be_seen_through() {
        let mut px = vec![[0u8, 0, 0, 255]; 40 * 20];
        let white = Colour::hex(0xffffff);
        Canvas::new(40, 20, &mut px, UNUSED).round_between(Rect::new(0.0, 0.0, 40.0, 20.0), 4.0, white.alpha(0.24), white.alpha(0.12));
        let (left, right) = (px[10 * 40 + 6][1], px[10 * 40 + 38][1]);
        assert!((55..70).contains(&left) && (25..45).contains(&right), "{left} {right}");
    }

    #[test]
    #[ignore]
    fn say_glass() {
        let behind = Picture { w: 960, h: 540, px: vec![[80, 120, 40, 255]; 960 * 540] };
        let mut px = vec![[0u8; 4]; 1920 * 500];
        let r = Rect::new(500.0, 60.0, 368.0, 295.0);
        let mut c = Canvas::new(1920, 500, &mut px, UNUSED);
        let t = std::time::Instant::now();
        (0..20).for_each(|_| c.glass(r, 14.0, &behind, &behind, (0.0, 0.0), Colour::hex(0x203354), 0.7, 1.0));
        let one = t.elapsed() / 20;
        let layer = c.copy(&r.grown(22.0)).2;
        let t = std::time::Instant::now();
        (0..20).for_each(|_| c.lay(&layer, 478, 38));
        println!("glass: {one:?}, again: {:?}", t.elapsed() / 20);
    }

    #[test]
    fn a_wave_raises_only_its_own_side() {
        for (position, r) in [("bottom", Rect::new(60.0, 60.0, 120.0, 40.0)), ("left", Rect::new(20.0, 60.0, 40.0, 120.0)), ("right", Rect::new(140.0, 60.0, 40.0, 120.0))] {
            let mut look = vec![[0u8; 4]; 200 * 200];
            Canvas::new(200, 200, &mut look, UNUSED).round(r, 12.0, Colour::hex(0xffffff));
            let look = Picture { w: 200, h: 200, px: look };
            let draw = |high: &dyn Fn(f32) -> f32, glow: f32| {
                let mut px = vec![[0u8; 4]; 240 * 240];
                let wave = Wave { position, high, most: 30.0, glow: Colour(0.0, 1.0, 0.0, glow), glow2: Colour(1.0, 0.0, 0.0, 1.0), scale: 1.0 };
                Canvas::new(240, 240, &mut px, UNUSED).lay_wave(&look, 20, 20, Rect::new(r.x + 20.0, r.y + 20.0, r.w, r.h), 12.0, &wave);
                px
            };
            let flat = draw(&|_| 0.0, 0.0);
            assert!((0..200 * 200).all(|i| flat[(i / 200 + 20) * 240 + i % 200 + 20][3].abs_diff(look.px[i][3]) <= 1), "{position}");
            let high = draw(&|part| if (0.3..0.7).contains(&part) { 20.0 } else { 0.0 }, 0.0);
            // From the middle of the slab: outwards, towards the edge of the screen, and along it
            let (mx, my) = ((r.x + r.w / 2.0) as i32 + 20, (r.y + r.h / 2.0) as i32 + 20);
            let (ox, oy): (i32, i32) = match position {
                "left" => (1, 0),
                "right" => (-1, 0),
                _ => (0, -1),
            };
            let at = |px: &[[u8; 4]], out: i32, along: i32| px[((my + oy * out + ox.abs() * along) * 240 + mx + ox * out + oy.abs() * along) as usize][3];
            assert_eq!((at(&flat, 35, 0), at(&high, 35, 0), at(&high, 45, 0)), (0, 255, 0), "{position}");
            assert_eq!((at(&high, 35, 45), at(&high, 15, 45), at(&high, -18, 0), at(&high, -25, 0)), (0, 255, 255, 0), "{position}");
            let lit = draw(&|_| 0.0, 1.0);
            assert!(at(&lit, 22, 0) > 0, "no light, {position}");
            // Green in the middle and red towards both ends. Just outside the slab, where only the light is.
            let tone = |along: i32| lit[((my + oy * 22 + ox.abs() * along) * 240 + mx + ox * 22 + oy.abs() * along) as usize];
            assert!(tone(0)[1] > 0 && tone(0)[2] == 0, "{position}: {:?}", tone(0));
            assert!([-44, 44].iter().all(|a| tone(*a)[2] > tone(*a)[1]), "{position}: {:?}", tone(44));
        }
    }

    #[test]
    fn a_quick_wave_looks_like_a_plain_one() {
        for (position, r) in [("bottom", Rect::new(48.3, 50.6, 420.0, 76.0)), ("left", Rect::new(40.3, 48.0, 76.0, 420.0)), ("right", Rect::new(90.0, 47.7, 76.4, 420.0))] {
            for scale in [1.0f32, 1.5] {
                // Something under it, light and shadow around it, and stripes on it to see where each part of it went
                let (w, h) = if position == "bottom" { (520, 200) } else { (220, 520) };
                let mut look = Picture::new(w, h);
                let mut c = Canvas::new(w, h, &mut look.px, UNUSED);
                c.shadow(r, 22.0, 20.0);
                c.round(r, 22.0, Colour::hex(0x3366cc).alpha(0.7));
                (0..9).for_each(|i| c.round(Rect::new(r.x + r.w * i as f32 / 9.0, r.y + 20.0, r.w / 30.0, r.h - 40.0), 3.0, Colour::hex(0xffcc88)));
                c.outline(r, 22.0, 1.0, Colour::hex(0xffffff).alpha(0.5));
                for (strong, glow) in [(0.0, 0.0), (0.0, 1.0), (35.0, 0.8), (-16.0, 0.5)] {
                    let high = |part: f32| strong * (part * 7.0).sin().abs();
                    let wave = Wave { position, high: &high, most: 40.0, glow: Colour(0.3, 1.0, 0.8, glow), glow2: Colour(1.0, 0.2, 0.5, 1.0), scale };
                    // Partly outside, on each side once
                    for (left, top) in [(-7, -9), (150, 130)] {
                        let at = Rect::new(r.x + left as f32, r.y + top as f32, r.w, r.h);
                        let draw = |plain: bool| {
                            let mut px = vec![[20u8, 40, 30, 120]; 640 * 640];
                            let mut c = Canvas::new(640, 640, &mut px, UNUSED);
                            if plain { c.lay_wave_plainly(&look, left, top, at, 22.0, &wave) } else { c.lay_wave(&look, left, top, at, 22.0, &wave) }
                            px
                        };
                        let off: Vec<u8> = draw(true).iter().zip(&draw(false)).map(|(a, b)| (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap()).collect();
                        // A pixel right on the edge may fall on either side of it
                        let far = off.iter().filter(|d| **d > 4).count();
                        assert!(far < 20, "{position} {scale} {strong} {glow} {left}: {far}, up to {:?}", off.iter().max());
                    }
                }
            }
        }
    }

    #[test]
    fn a_lit_slab_is_lit_from_above_with_a_rim_and_the_pointer() {
        let r = Rect::new(40.0, 20.0, 120.0, 60.0);
        let draw = |spot: Option<(f32, f32)>| {
            let mut px = vec![[0u8; 4]; 200 * 100];
            Canvas::new(200, 100, &mut px, UNUSED).lit_slab(r, 12.0, Colour::hex(0x304060), Colour::hex(0xffffff).alpha(0.13), Colour::hex(0x3366ff).alpha(0.5), Colour::hex(0x66ffcc), "bottom", 1.0);
            if let Some((at, strength)) = spot {
                Canvas::new(200, 100, &mut px, UNUSED).lamp(r, 12.0, at, strength, Colour::hex(0x3366ff), false, 1.0);
            }
            px
        };
        let plain = draw(None);
        let at = |px: &[[u8; 4]], x: usize, y: usize| px[y * 200 + x];
        assert_eq!(at(&plain, 100, 50)[3], 255);
        let top = at(&plain, 100, 30);
        let bottom = at(&plain, 100, 70);
        assert!(top[0] as u32 + top[1] as u32 + top[2] as u32 > bottom[0] as u32 + bottom[1] as u32 + bottom[2] as u32);
        let left = at(&plain, 70, 20);
        let right = at(&plain, 130, 20);
        assert!(left[0] > right[0] && right[1] > left[1], "{left:?} {right:?}");
        let lit = draw(Some((0.0, 1.0)));
        assert_ne!(at(&plain, 100, 50), at(&lit, 100, 50));
    }

    #[test]
    fn a_fading_line_is_strongest_in_the_middle() {
        let mut px = vec![[0u8; 4]; 100 * 100];
        let mut c = Canvas::new(100, 100, &mut px, UNUSED);
        c.fade(Rect::new(50.0, 10.0, 2.0, 60.0), 1.0, Colour::hex(0xffffff).alpha(0.34), true);
        let at = |y: usize| px[y * 100 + 50][3];
        assert!(at(40) > at(10) && at(40) > at(69) && at(10) < 40);
    }

    #[test]
    fn clip_keeps_to_its_part() {
        let mut px = vec![[0u8; 4]; 100 * 50];
        let mut c = Canvas::new(100, 50, &mut px, UNUSED);
        let clip = Rect::new(10.0, 10.0, 20.0, 10.0);
        c.set_clip(&clip);
        c.round(Rect::new(0.0, 0.0, 100.0, 50.0), 0.0, Colour::hex(0xffffff));
        assert_eq!(c.used, [10, 10, 30, 20]);
        assert_eq!((c.px[10 * 100 + 10][3], c.px[9 * 100 + 10][3], c.px[10 * 100 + 30][3], c.px[20 * 100 + 10][3]), (255, 0, 0, 0));
        c.wipe(&Rect::new(0.0, 0.0, 100.0, 50.0));
        drop(c);
        assert!(px.iter().all(|p| p[3] == 0));
    }

    #[test]
    fn knows_what_it_drew_on() {
        let mut px = vec![[0u8; 4]; 200 * 100];
        let mut c = Canvas::new(200, 100, &mut px, UNUSED);
        assert_eq!(c.used, UNUSED);
        c.round(Rect::new(50.0, 30.0, 100.0, 40.0), 12.0, Colour::hex(0xffffff));
        c.touchable(Rect::new(20.0, 60.0, 30.0, 500.0));
        assert_eq!(c.used, [20, 30, 150, 100]);
        let kept = c.copy(&Rect::new(50.0, 30.0, 100.0, 40.0));
        let used = c.used;
        // Wiping what was used leaves nothing, and what was kept goes back as it was
        let before = px.clone();
        let mut c = Canvas::new(200, 100, &mut px, used);
        assert!(c.px.iter().all(|p| *p == [0; 4]));
        c.paste(&kept);
        assert_eq!(c.used, [50, 30, 150, 70]);
        assert_eq!(px[50 * 200 + 100], before[50 * 200 + 100]);
    }
}
