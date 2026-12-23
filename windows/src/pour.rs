//! A drop that comes out of a slab of glass: both are one liquid, held together by a neck for as long as they are
//! near, as pour() in glass.frag has it.

use super::*;

pub struct Pour<'a> {
    pub slab: Rect,
    pub radius: f32,
    pub drop: Rect,
    pub round: f32,
    /// How far they pull at each other
    pub goo: f32,
    /// What is behind, sharp and soft and where that is, or none for a plain dock
    pub behind: Option<(&'a Picture, &'a Picture, (f32, f32))>,
    pub tint: Colour,
    /// How much of the tint there is on glass, and how solid it is without
    pub amount: f32,
    pub solid: f32,
    /// Around it, without glass
    pub line: Colour,
    /// The edge of the slab, while that dances
    pub wave: Option<&'a Wave<'a>>,
    pub scale: f32,
}

impl Pour<'_> {
    fn margin(&self) -> f32 {
        if self.behind.is_some() { 22.0 * self.scale } else { 18.0 * self.scale }
    }

    /// All that is any different for the drop
    pub fn area(&self) -> Rect {
        self.drop.grown((self.margin() + self.goo * 1.25).ceil())
    }
}

/// How far a point is from both together, how much of that is the drop, and which way is out
fn pour(d: f32, n: (f32, f32), e: f32, m: (f32, f32), goo: f32) -> (f32, f32, f32, f32) {
    let h = (0.5 + 0.5 * (d - e) / goo).clamp(0.0, 1.0);
    let (x, y) = (n.0 + (m.0 - n.0) * h, n.1 + (m.1 - n.1) * h);
    let long = x.hypot(y).max(1e-4);
    (d + (e - d) * h - goo * h * (1.0 - h), h, x / long, y / long)
}

impl Canvas<'_> {
    /// Takes the place of what is there, which is the slab and nothing over it yet. Where the drop is too far away to
    /// matter, that is left as it is.
    pub fn pour(&mut self, p: &Pour) {
        let (r, s, margin) = (&p.slab, p.scale, p.margin());
        let bezel = (18.0 * s).min(r.w.min(r.h) * 0.42);
        let (x0, y0, x1, y1) = self.area(&p.area());
        // Which way the wave is, as in lay_wave
        let side = match p.wave.map_or("bottom", |w| w.position) {
            "left" => 0,
            "right" => 1,
            _ => 2,
        };
        let (from, to, start, long, half) = if side == 2 { (x0, x1, r.x, r.w, r.h / 2.0) } else { (y0, y1, r.y, r.h, r.w / 2.0) };
        let high = |i: f32| p.wave.map_or(0.0, |w| (w.high)((i - start) / long).clamp(-half / 2.0, w.most));
        // How high it is, how steep, and what colour its light has there
        let waves: Vec<(f32, f32, [f32; 3])> = (from..to)
            .map(|i| {
                let i = i as f32 + 0.5;
                let tone = p.wave.map_or([0.0; 3], |w| {
                    let k = smooth(0.1, 0.95, ((i - start) / long * 2.0 - 1.0).abs());
                    [(w.glow.2, w.glow2.2), (w.glow.1, w.glow2.1), (w.glow.0, w.glow2.0)].map(|(a, b)| (a + (b - a) * k) * 255.0)
                });
                (high(i), if p.wave.is_some() { (high(i + 1.0) - high(i - 1.0)) / 2.0 } else { 0.0 }, tone)
            })
            .collect();

        for row in y0..y1 {
            for column in x0..x1 {
                let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
                let (e, mx, my) = edge(&p.drop, p.round, x, y);
                let (up, steep, tone) = waves[if side == 2 { column } else { row } - from];
                // The slab, whose outer half is stretched to reach the wave
                let deep = [r.x + r.w - x, x - r.x, y - r.y][side];
                let squeeze = half / (half + up);
                let to = if deep < -up { deep + up } else if deep < half { half - (half - deep) * squeeze } else { deep };
                let (u, v) = [(r.x + r.w - to, y), (r.x + to, y), (x, r.y + to)][side];
                let (mut d, mut nx, mut ny) = edge(r, p.radius, u, v);
                let out = if deep < half { [nx, -nx, -ny][side].max(0.0) } else { 0.0 };
                if out > 0.0 && p.wave.is_some() {
                    // Pixels again
                    d /= 1.0 + ((1.0 + steep * steep).sqrt() * if deep > -up { squeeze } else { 1.0 } - 1.0) * out;
                    *(if side == 2 { &mut nx } else { &mut ny }) -= steep * out;
                }
                if d - e <= -p.goo {
                    continue;
                }
                let (d, wet, nx, ny) = pour(d, (nx, ny), e, (mx, my), p.goo);
                if d >= margin + 1.0 {
                    continue;
                }
                let inside = smooth(0.6, -0.6, d);
                let shadow = 0.30 * (1.0 - (d - 1.0).max(0.0) / margin).max(0.0).powi(3) * (d + 0.5).clamp(0.0, 1.0);
                let mut c = [0.0, 0.0, 0.0, shadow * (1.0 - inside) * 255.0];
                if inside > 0.0 {
                    let (own, a) = if let Some(b) = p.behind { (Self::through(p, b, bezel, (x, y), (nx, ny), d, wet), inside) } else { Self::plain(p, d, wet, inside) };
                    (0..3).for_each(|i| c[i] = own[i].clamp(0.0, 1.0) * a * 255.0);
                    c[3] += a * 255.0;
                }
                if let Some(w) = p.wave {
                    let light = w.shine(d, out, up) * (1.0 - wet);
                    c = std::array::from_fn(|i| c[i] * (1.0 - light) + tone.get(i).unwrap_or(&255.0) * light);
                }
                self.px[row * self.w + column] = over([0; 4], c, 0.0);
            }
        }
    }

    /// What is seen through glass, as in `glass`. Blue, green, red
    #[allow(clippy::too_many_arguments)]
    fn through(p: &Pour, (sharp, soft, from): (&Picture, &Picture, (f32, f32)), bezel: f32, (x, y): (f32, f32), (nx, ny): (f32, f32), d: f32, wet: f32) -> [f32; 3] {
        let t = (1.0 + d / bezel).clamp(0.0, 1.0);
        let shift = (1.0 - (1.0 - t * t).max(0.0).sqrt()) * bezel * 1.9;
        let k = t * 0.65;
        let look = |by: f32| {
            let (u, v) = ((x - nx * shift * by - from.0) / 2.0 - 0.5, (y - ny * shift * by - from.1) / 2.0 - 0.5);
            let (a, b) = (soft.clamped(u, v), if t > 0.0 { sharp.clamped(u, v) } else { [0.0; 4] });
            [0, 1, 2].map(|i| (a[i] * (1.0 - k) + b[i] * k) / 255.0)
        };
        let c = if t > 0.05 { [look(1.14)[0], look(1.0)[1], look(0.86)[2]] } else { look(1.0) };
        let grey = c[2] * 0.2126 + c[1] * 0.7152 + c[0] * 0.0722;
        // More of the tint on the drop, as there is small text on it
        let amount = (p.amount + (p.amount.max(0.62) - p.amount) * wet) * (1.0 - 0.45 * t);
        let facing = nx * -0.447 + ny * -0.894;
        let rim = smooth(-2.2, -0.9, d) * (0.10 + 0.55 * facing.max(0.0).powf(1.5) + 0.28 * (-facing).max(0.0).powi(2));
        let r = &p.slab;
        let more = rim + t * t * t * 0.07 + 0.05 * smooth(0.1, -1.0, (y - r.y - r.h / 2.0) / (r.h / 2.0));
        let tint = [p.tint.2, p.tint.1, p.tint.0];
        std::array::from_fn(|i| (grey + (c[i] - grey) * 1.35) * (1.0 - amount) + tint[i] * amount + more)
    }

    /// A panel with a thin line around it, and how solid that is here
    fn plain(p: &Pour, d: f32, wet: f32, inside: f32) -> ([f32; 3], f32) {
        let solid = p.solid + (p.solid.max(0.9) - p.solid) * wet;
        let line = smooth(-1.6, -0.6, d) * p.line.3;
        let mix = |a: f32, b: f32| a + (b - a) * line;
        ([mix(p.tint.2, p.line.2), mix(p.tint.1, p.line.1), mix(p.tint.0, p.line.0)], (solid + (1.0 - solid) * line) * inside)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dance::Dance, wave::BARS};

    fn drop_on(slab: Rect, drop: Rect, wave: Option<&Wave>, glass: bool, at: f32, px: &mut [[u8; 4]], (w, h): (usize, usize), behind: &Picture) {
        let mut c = Canvas::new(w, h, px, UNUSED);
        let tint = Colour::hex(0x17171b);
        let mut look = Picture::new(w, h);
        let mut l = Canvas::new(w, h, &mut look.px, UNUSED);
        if glass { l.glass(slab, 22.0, behind, behind, (0.0, 0.0), tint, 0.3, 1.0) } else { l.round(slab, 22.0, tint) }
        match wave {
            Some(w) => c.lay_wave(&look, 0, 0, slab, 22.0, w),
            None => c.lay(&look, 0, 0),
        }
        if at > 0.0 {
            let goo = 30.0 * (at * 2.0).min(1.0);
            c.pour(&Pour { slab, radius: 22.0, drop, round: 24.0, goo, behind: glass.then_some((behind, behind, (0.0, 0.0))), tint, amount: 0.3, solid: 1.0, line: Colour(1.0, 1.0, 1.0, 0.13), wave, scale: 1.0 });
        }
    }

    #[test]
    fn a_drop_hangs_on_by_a_neck_until_it_is_too_far() {
        let behind = Picture { w: 200, h: 150, px: vec![[80, 120, 40, 255]; 30000] };
        let slab = Rect::new(50.0, 200.0, 300.0, 76.0);
        for glass in [true, false] {
            let draw = |gap: f32| {
                let mut px = vec![[0u8; 4]; 400 * 300];
                drop_on(slab, Rect::new(120.0, 200.0 - gap - 54.0, 160.0, 54.0), None, glass, 1.0, &mut px, (400, 300), &behind);
                px
            };
            let at = |px: &[[u8; 4]], x: usize, y: usize| px[y * 400 + x][3];
            let near = draw(9.0);
            assert_eq!((at(&near, 200, 165), at(&near, 200, 195), at(&near, 200, 240)), (255, 255, 255), "glass {glass}");
            assert!(at(&near, 60, 150) == 0 && at(&near, 200, 120) < 60);
            let far = draw(70.0);
            assert_eq!((at(&far, 200, 100), at(&far, 200, 240)), (255, 255));
            assert!(at(&far, 200, 165) < 60, "still together, glass {glass}: {}", at(&far, 200, 165));
        }
    }

    #[test]
    fn a_drop_leaves_no_seam_in_the_slab() {
        let behind = Picture { w: 200, h: 150, px: (0..30000).map(|i| [(i % 200) as u8, 120, (i / 200) as u8, 255]).collect() };
        let slab = Rect::new(50.0, 200.0, 300.0, 76.0);
        for (position, top) in [("bottom", 123.0), ("none", 137.0)] {
            let high = |part: f32| 14.0 * (part * std::f32::consts::PI).sin();
            let wave = Wave { position, high: &high, most: 40.0, glow: Colour(0.3, 0.6, 1.0, 0.8), glow2: Colour(1.0, 0.3, 0.6, 0.8), scale: 1.0 };
            let wave = (position != "none").then_some(&wave);
            let draw = |at: f32| {
                let mut px = vec![[0u8; 4]; 400 * 300];
                drop_on(slab, Rect::new(120.0, top, 160.0, 54.0), wave, true, at, &mut px, (400, 300), &behind);
                px
            };
            let (with, without) = (draw(1.0), draw(0.0));
            // Deep in it nothing is any different, and around the drop it turns into it bit by bit
            assert!((245 * 400..300 * 400).all(|i| with[i] == without[i]), "{position}");
            let step = |a: usize, b: usize| (0..4).map(|c| with[a][c].abs_diff(with[b][c]) as i32 - without[a][c].abs_diff(without[b][c]) as i32).max().unwrap();
            let worst = (207..260).flat_map(|y| (70..330).map(move |x| y * 400 + x)).map(|i| step(i, i + 1).max(step(i, i + 400))).max().unwrap();
            assert!(worst < 14, "{position}: {worst}");
        }
    }

    /// Pictures of a dock that dances with a drop on it, kept by GitHub with those of check.ps1. Windows' own kind of
    /// picture, whatever the name says.
    #[test]
    fn a_picture_to_look_at() {
        const W: usize = 900;
        const H: usize = 1000;
        let wall = |x: usize, y: usize| {
            let (a, b) = (x as f32 / W as f32, y as f32 / H as f32);
            let ring = ((x as f32 - 620.0).hypot(y as f32 * 1.0 - 420.0) / 26.0).sin() * 0.5 + 0.5;
            [120.0 + 110.0 * b, 60.0 + 90.0 * a + 40.0 * ring, 190.0 * (1.0 - a) + 50.0 * ring, 255.0].map(|v: f32| v as u8)
        };
        let mut px: Vec<[u8; 4]> = (0..W * H).map(|i| wall(i % W, i / W)).collect();
        let half = Picture { w: W, h: H, px: px.clone() }.halved();
        let soft = half.blurred(2);
        let mut dance = Dance::default();
        let drum = |t: f32| std::array::from_fn::<f32, BARS, _>(|i| 0.3 + if i < 4 { 0.5 * (1.0 - (t * 2.0).fract() * 3.0).max(0.0) } else { 0.25 * ((t * (3.0 + i as f32)).sin()).max(0.0) });
        let mut time = 0.0;
        for n in 0..5 {
            let frames = if n == 0 { 245 } else { 5 };
            for _ in 0..frames {
                dance.hear(&drum(time));
                dance.go(1.0 / 60.0);
                time += 1.0 / 60.0;
            }
            let slab = Rect::new(150.0, 100.0 + 195.0 * n as f32, 600.0, 76.0);
            let high = |part: f32| dance.at(part) * 41.6;
            let wave = Wave { position: "bottom", high: &high, most: 52.0, glow: Colour::hex(0x4ff0b7).alpha(0.3 + 0.7 * dance.glow), glow2: Colour::hex(0xa57bff), scale: 1.0 };
            let wave = (n < 3).then_some(&wave);
            let tint = Colour::hex(0x0b1626);
            let mut look = Picture::new(W, H);
            Canvas::new(W, H, &mut look.px, UNUSED).glass(slab, 22.0, &half, &soft, (0.0, 0.0), tint, 0.3, 1.0);
            // Over nothing first, as in the dock's own window
            let mut layer = Picture::new(W, H);
            let mut c = Canvas::new(W, H, &mut layer.px, UNUSED);
            if let Some(w) = wave { c.lay_wave(&look, 0, 0, slab, 22.0, w) } else { c.lay(&look, 0, 0) }
            let rise = [0.0, 0.45, 1.0, 1.0, 1.0][n];
            if rise > 0.0 {
                let gap = if n == 4 { 26.0 } else { 9.0 } + if wave.is_some() { high(0.5) } else { 0.0 };
                let (w, h) = (230.0 * (0.25 + 0.75 * rise), 54.0 * (0.25 + 0.75 * rise));
                let drop = Rect::new(450.0 - w / 2.0, slab.y + 38.0 - (38.0 + gap + 27.0) * rise - h / 2.0, w, h);
                c.pour(&Pour { slab, radius: 22.0, drop, round: 24.0, goo: 30.0 * (rise * 2.0f32).min(1.0), behind: Some((&half, &soft, (0.0, 0.0))), tint, amount: 0.3, solid: 1.0, line: tint, wave, scale: 1.0 });
            }
            for k in 0..9 {
                let x = 170.0 + 62.0 * k as f32;
                let up = if wave.is_some() { high((x + 26.0 - slab.x) / slab.w) * 0.85 } else { 0.0 };
                c.round(Rect::new(x, slab.y + 10.0 - up, 52.0, 52.0), 13.0, Colour::hsl(k as f32 / 9.0, 0.7, 0.6));
            }
            Canvas::new(W, H, &mut px, UNUSED).lay(&layer, 0, 0);
        }
        let size = (W * H * 4) as u32;
        let mut file = b"BM".to_vec();
        [size + 54, 0, 54, 40, W as u32, (-(H as i32)) as u32, 1 | 32 << 16, 0, size, 0, 0, 0, 0].iter().for_each(|v| file.extend(v.to_le_bytes()));
        file.extend(px.as_flattened());
        std::fs::write("look-dance-and-drop.png", file).unwrap();
    }
}
