//! How long drawing a frame takes, with a real window to show it in. Only tells, as every computer is different:
//! `cargo test --release say_times -- --ignored --nocapture`

use crate::{
    canvas::{Canvas, Colour, Picture, Rect, UNUSED, Wave, both},
    dance::{Dance, MOST},
    desktop::Sheet,
    dock::present,
    wave::BARS,
};
use std::time::{Duration, Instant};
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::w,
};

/// The middle one, and the slowest but a twentieth
fn told(mut all: Vec<Duration>) -> String {
    all.sort();
    let ms = |d: Duration| d.as_secs_f32() * 1000.0;
    format!("{:.2} ms, at most {:.2}", ms(all[all.len() / 2]), ms(all[all.len() * 19 / 20]))
}

/// Blue to green with stripes, as something has to be behind the glass
fn picture(w: usize, h: usize) -> Picture {
    let mut p = Picture::new(w, h);
    for y in 0..h {
        for x in 0..w {
            p.px[y * w + x] = [(x * 255 / w) as u8, (y * 255 / h) as u8, if x / 7 % 2 == 0 { 40 } else { 200 }, 255];
        }
    }
    p
}

#[test]
#[ignore]
fn say_times() {
    let hwnd = unsafe { CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None) }.unwrap();
    for s in [1.0f32, 2.0] {
        let (w, h) = ((1366.0 * s) as usize, (728.0 * s) as usize);
        let mut sheet = Sheet::new(w, h).unwrap();
        present(hwnd, &sheet, POINT::default(), None);
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        // Fourteen icons
        let (icon, gap) = (52.0 * s, 10.0 * s);
        let pill = Rect::new(w as f32 / 2.0 - 442.0 * s, h as f32 - 84.0 * s, 884.0 * s, 76.0 * s);
        let app = picture(256, 256).fitted((icon * 1.6) as usize);
        let corner = (0.0, h as f32 - 180.0 * s);
        let sharp = picture(w / 2, (90.0 * s) as usize);
        let soft = sharp.blurred((2.0 * s) as usize);
        let (dark, white) = (Colour::hex(0x17171b), Colour::hex(0xffffff));

        let slab = |c: &mut Canvas, r: Rect, light: bool| {
            if light {
                c.shadow(r, 22.0 * s, 18.0 * s);
                c.round(r, 22.0 * s, dark.alpha(0.8));
                c.outline(r, 22.0 * s, 1.0, white.alpha(0.13));
            } else {
                c.glass(r, 22.0 * s, &sharp, &soft, corner, dark, 0.3, s);
            }
        };
        // As the dock keeps it
        let all = pill.grown(23.0 * s);
        let at = (all.x.floor(), all.y.floor());
        let kept = [false, true].map(|light| {
            let mut look = Picture::new((all.x + all.w - at.0).ceil() as usize, (all.y + all.h - at.1).ceil() as usize);
            let (lw, lh) = (look.w, look.h);
            if light {
                slab(&mut Canvas::new(lw, lh, &mut look.px, UNUSED), Rect::new(pill.x - at.0, pill.y - at.1, pill.w, pill.h), true);
            } else {
                let from = (corner.0 - at.0, corner.1 - at.1);
                Canvas::new(lw, lh, &mut look.px, UNUSED).glass(Rect::new(pill.x - at.0, pill.y - at.1, pill.w, pill.h), 22.0 * s, &sharp, &soft, from, dark, 0.3, s);
            }
            look
        });
        let icons = |c: &mut Canvas, grow: &dyn Fn(usize) -> f32, up: &dyn Fn(usize) -> f32| {
            for i in 0..14 {
                let size = icon * grow(i);
                let middle = pill.x + 8.0 * s + (i as f32 + 0.5) * (icon + gap);
                c.picture(&app, Rect::new(middle - size / 2.0, pill.y + pill.h - 14.0 * s - size - up(i), size, size), 1.0);
            }
        };

        let mut dance = Dance::default();
        dance.amount = 1.0;
        let mut frame = |n: usize, draw: &mut dyn FnMut(&mut Canvas, usize)| {
            let mut took = Vec::new();
            for i in 0..n {
                let since = Instant::now();
                let was = sheet.used;
                let mut c = Canvas::new(w, h, sheet.pixels(), was);
                draw(&mut c, i);
                let used = c.used;
                sheet.used = used;
                present(hwnd, &sheet, POINT::default(), Some(both(was, used)));
                took.push(since.elapsed());
                std::thread::sleep(Duration::from_millis(2));
            }
            told(took)
        };
        let say = |what: &str, times: String| println!("times: {:.0}%, {what}: {times}", s * 100.0);
        say("showing alone", frame(60, &mut |c, _| c.used = both(c.used, [at.0 as usize, at.1 as usize - 40, w - at.0 as usize, h])));
        say("glass alone", frame(60, &mut |c, _| slab(c, pill, false)));
        for (light, name) in [(false, "full"), (true, "light")] {
            let look = &kept[light as usize];
            say(&format!("at rest, {name}"), frame(60, &mut |c, _| {
                c.lay(look, at.0 as i32, at.1 as i32);
                icons(c, &|_| 1.0, &|_| 0.0);
            }));
            // Its width changes with the pointer, so the slab is drawn anew each time
            say(&format!("hovering, {name}"), frame(120, &mut |c, n| {
                let cursor = n as f32 / 120.0 * 14.0;
                slab(c, pill.grown((n % 7) as f32), light);
                icons(c, &|i| 1.0 + 0.6 * (1.0 - (i as f32 + 0.5 - cursor).abs() / 2.6).max(0.0), &|_| 0.0);
            }));
            for plain in [true, false] {
                let mut wave_only = Vec::new();
                let mut parts = Vec::new();
                let all = frame(120, &mut |c, n| {
                    let beat = 1.0 - (n % 30) as f32 / 30.0;
                    dance.hear(&std::array::from_fn::<f32, BARS, _>(|i| if i < 4 { 0.3 + 0.5 * beat } else { 0.3 + 0.2 * ((n + i * 5) as f32 / 9.0).sin().abs() }), 1.0 / 60.0);
                    dance.go(0.016);
                    let since = Instant::now();
                    let leap = icon * 0.8;
                    let wave = Wave { position: "bottom", high: &|part| dance.at(part) * leap, most: leap * MOST, glow: Colour::hex(0x7db4ff).alpha(if light { 0.0 } else { 0.8 }), glow2: Colour::hex(0x5ff0e0), scale: s };
                    if plain { c.lay_wave_plainly(look, at.0 as i32, at.1 as i32, pill, 22.0 * s, &wave) } else { c.lay_wave(look, at.0 as i32, at.1 as i32, pill, 22.0 * s, &wave) }
                    wave_only.push(since.elapsed());
                    let since = Instant::now();
                    icons(c, &|_| 1.0, &|i| dance.at((i as f32 + 0.5) / 14.0) * leap * 0.85);
                    parts.push(since.elapsed());
                });
                let how = if plain { " as it was" } else { "" };
                say(&format!("dancing, {name}{how}"), format!("{all} (the wave {}; icons {})", told(wave_only), told(parts)));
            }
        }
    }
    let _ = unsafe { DestroyWindow(hwnd) };
}
