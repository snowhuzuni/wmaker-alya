//! A clock like those in old video recorders: slanted glowing segments behind black glass in a grey case.
use crate::image::WHITE;
use crate::{text::Font, tr, Image};

/// What it shows
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Time {
    pub hour: i32,
    pub min: i32,
    /// Monday is 0
    pub wday: usize,
    pub day: i32,
    pub month: i32,
    pub year: i32,
}

impl Time {
    pub fn now() -> Time {
        // SAFETY: localtime_r only writes into the struct given to it.
        let t = unsafe {
            let t = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&t, &mut tm);
            tm
        };
        Time { hour: t.tm_hour, min: t.tm_min, wday: (t.tm_wday as usize + 6) % 7, day: t.tm_mday, month: t.tm_mon + 1, year: t.tm_year % 100 }
    }
}

/// Segments a to g as bits, for 0 to 9
const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
const SLANT: f64 = 0.15;
const DIM: u32 = 0xff17402e;
const LIT: u32 = 0xff6effb8;

/// Outline of a segment in a digit of this size.
fn segment(i: usize, w: f64, h: f64, t: f64) -> [(f64, f64); 6] {
    let (g, m) = (t * 0.22, h / 2.0);
    let hor = |y: f64| {
        let (a, b) = (t / 2.0 + g, w - t / 2.0 - g);
        [(a, y), (a + t / 2.0, y - t / 2.0), (b - t / 2.0, y - t / 2.0), (b, y), (b - t / 2.0, y + t / 2.0), (a + t / 2.0, y + t / 2.0)]
    };
    let ver = |x: f64, y0: f64, y1: f64| {
        let (a, b) = (y0 + g, y1 - g);
        [(x, a), (x + t / 2.0, a + t / 2.0), (x + t / 2.0, b - t / 2.0), (x, b), (x - t / 2.0, b - t / 2.0), (x - t / 2.0, a + t / 2.0)]
    };
    let (l, r, top, bot) = (t / 2.0, w - t / 2.0, t / 2.0, h - t / 2.0);
    match i {
        0 => hor(top),
        1 => ver(r, top, m),
        2 => ver(r, m, bot),
        3 => hor(bot),
        4 => ver(l, m, bot),
        5 => ver(l, top, m),
        _ => hor(m),
    }
}

/// Fills the current path the way the tube shines: a wide weak glow, then the bright segment.
fn glow(cr: &cairo::Context, on: bool, t: f64) {
    if !on {
        cr.set_source_rgba(0.35, 0.9, 0.65, 0.09);
        let _ = cr.fill();
        return;
    }
    for (w, a) in [(2.4, 0.05), (1.5, 0.09), (0.7, 0.16)] {
        cr.set_source_rgba(0.1, 1.0, 0.55, a);
        cr.set_line_width(w * t);
        let _ = cr.stroke_preserve();
    }
    cr.set_source_rgb(0.43, 1.0, 0.72);
    let _ = cr.fill();
}

/// Draws "19:13" or "13.12.26" with the bottom left corner of the first digit at x, y; returns the width.
fn number(cr: &cairo::Context, s: &str, x: f64, y: f64, h: f64) -> f64 {
    let (w, t) = (h * 0.52, h * 0.115);
    let mut at = x;
    // Unlit segments first, so that nothing dims the glow of their neighbours.
    for pass in [false, true] {
        at = x;
        for c in s.chars() {
            let path = |p: &[(f64, f64)]| {
                for (i, (px, py)) in p.iter().enumerate() {
                    let q = (at + px + (h - py) * SLANT, y - h + py);
                    if i == 0 {
                        cr.move_to(q.0, q.1)
                    } else {
                        cr.line_to(q.0, q.1)
                    }
                }
                cr.close_path();
            };
            // A space is a digit that is off, a minus its middle bar.
            let bits = c.to_digit(10).map(|d| DIGITS[d as usize]).or(match c {
                ' ' => Some(0),
                '-' => Some(0x40),
                _ => None,
            });
            if let Some(bits) = bits {
                for i in 0..7 {
                    if (bits >> i & 1 == 1) == pass {
                        path(&segment(i, w, h, t));
                        glow(cr, pass, t);
                    }
                }
                at += w + h * 0.2;
            } else {
                let dots: &[f64] = if c == ':' { &[0.3, 0.7] } else { &[0.95] };
                for p in dots.iter().filter(|_| pass) {
                    let (cx, cy, r) = (h * 0.02, h * p, t * 0.62);
                    path(&[(cx - r, cy - r), (cx + r, cy - r), (cx + r, cy + r), (cx - r, cy + r)]);
                    glow(cr, true, t);
                }
                at += h * 0.2;
            }
        }
    }
    at - x
}

fn width(s: &str, h: f64) -> f64 {
    s.chars().map(|c| if c.is_ascii_digit() { h * 0.72 } else { h * 0.2 }).sum::<f64>() - h * 0.2 + h * SLANT
}

/// The grey case with the black window in it; returns the window.
fn case(o: &mut Image, x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
    // Light at the top, like brushed metal
    for i in 0..h {
        let g = (0xc4 - i * 0x34 / h.max(1)) as u32;
        o.fill(x, y + i, w, 1, 0xff000000 | g << 16 | g << 8 | (g + 2));
    }
    o.fill(x, y, w, 1, WHITE);
    o.fill(x, y, 1, h, WHITE);
    o.fill(x, y + h - 1, w, 1, 0xff555555);
    o.fill(x + w - 1, y, 1, h, 0xff555555);
    let (gx, gy, gw, gh) = (x + 6, y + 6, w - 12, h - 12);
    o.rect(gx - 1, gy - 1, gw + 2, gh + 2, 0xff555555);
    o.fill(gx, gy + gh, gw + 1, 1, 0xffdddddd);
    o.fill(gx + gw, gy, 1, gh + 1, 0xffdddddd);
    for i in 0..gh {
        // Glass: a faint reflection in the upper half
        let g = if i < gh / 2 { (10 - i * 8 / gh.max(1)) as u32 } else { 4 };
        o.fill(gx, gy + i, gw, 1, 0xff000000 | g << 16 | (g + 3) << 8 | (g + 2));
    }
    (gx, gy, gw, gh)
}

/// Draws with cairo into the window of the case; units are those of the picture.
fn shine(o: &mut Image, (gx, gy, gw, gh): (i32, i32, i32, i32), draw: impl FnOnce(&cairo::Context)) {
    let s = o.s as f64;
    let (pw, ph) = (o.p(gw), o.p(gh));
    let Ok(mut surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, pw, ph) else { return };
    {
        let Ok(cr) = cairo::Context::new(&surf) else { return };
        cr.scale(s, s);
        cr.set_line_join(cairo::LineJoin::Round);
        draw(&cr);
    }
    let stride = surf.stride() as usize;
    let Ok(data) = surf.data() else { return };
    let px: Vec<u32> = (0..(pw * ph) as usize)
        .map(|i| {
            let p = i / pw as usize * stride + i % pw as usize * 4;
            u32::from_ne_bytes(data[p..p + 4].try_into().expect("four bytes"))
        })
        .collect();
    let at = (o.p(gx), o.p(gy));
    o.draw_px(&px, pw, at.0, at.1);
}

/// A level from 0 to 100, like the volume on the display of a stereo: what it is, a row of bars and the number.
/// None stands for "off".
pub fn level(w: i32, h: i32, name: &str, value: Option<i32>, f: &Font) -> Image {
    let mut o = Image::new(w, h, 0);
    let g = case(&mut o, 0, 0, w, h);
    f.draw(&mut o, g.0 + 12, g.1 + 6, name, LIT);
    let (gw, gh) = (g.2 as f64, g.3 as f64);
    let big = gh * 0.56;
    let right = gw - 12.0 - width("100", big);
    shine(&mut o, g, |cr| {
        const N: i32 = 25;
        let (x, pitch) = (12.0, (right - 24.0) / N as f64);
        let (top, bar) = (f.height as f64 + 12.0, gh - f.height as f64 - 20.0);
        for pass in [false, true] {
            for i in 0..N {
                // The first bar shines as soon as it is not silent.
                let lit = value.is_some_and(|v| v * N > i * 100);
                if lit == pass {
                    let (x, lean) = (x + i as f64 * pitch, bar * SLANT);
                    cr.move_to(x + lean, top);
                    cr.line_to(x + lean + pitch * 0.6, top);
                    cr.line_to(x + pitch * 0.6, top + bar);
                    cr.line_to(x, top + bar);
                    cr.close_path();
                    glow(cr, pass, pitch * 0.35);
                }
            }
        }
        let t = value.map_or("---".into(), |v| format!("{v:>3}"));
        number(cr, &t, right, (gh + big) / 2.0, big);
    });
    o
}

/// The whole clock.
pub fn clock(o: &mut Image, x: i32, y: i32, w: i32, h: i32, t: &Time, f: &Font) {
    let g = case(o, x, y, w, h);
    let (gx, gy, gw, gh) = g;

    let de = tr("de", "en") == "de";
    let days = if de { ["MO", "DI", "MI", "DO", "FR", "SA", "SO"] } else { ["MO", "TU", "WE", "TH", "FR", "SA", "SU"] };
    let cell = (gw / 18).clamp(18, 24);
    let top = gy + (gh - 2 * f.height - 4) / 2;
    for (i, d) in days.iter().enumerate() {
        let (c, r) = (i as i32 % 4, i as i32 / 4);
        f.draw(o, gx + 10 + c * cell, top + r * (f.height + 4), d, if i == t.wday { LIT } else { DIM });
    }

    shine(o, g, |cr| {
        let (gw, gh) = (gw as f64, gh as f64);
        let (big, small) = (gh * 0.62, gh * 0.34);
        let time = format!("{:02}:{:02}", t.hour, t.min);
        let date = if de { format!("{:02}.{:02}.{:02}", t.day, t.month, t.year) } else { format!("{:02}.{:02}.{:02}", t.month, t.day, t.year) };
        let left = (10 + 4 * cell) as f64;
        let dx = gw - 12.0 - width(&date, small);
        let base = (gh + big) / 2.0;
        number(cr, &time, left + (dx - left - width(&time, big)) / 2.0, base, big);
        number(cr, &date, dx, base, small);
    });
}
