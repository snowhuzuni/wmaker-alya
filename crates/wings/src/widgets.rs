//! Controls in the original's look. A page is a plain list of them, built anew for every picture and click.
use crate::palette::{colors, face};
use crate::Image;
use wmcommon::image::{BLACK, WHITE};
use wmcommon::text::Font;
use wmcommon::texture::{bevel, Relief};

pub const GREY: u32 = 0xffaaaaaa;
pub const DARK: u32 = 0xff555555;
pub const ROW: i32 = 18;

pub enum Kind {
    /// frame with a title
    Group(String),
    Label(String),
    /// wrapped small print
    Note(String),
    Check(String, bool),
    Radio(String, bool),
    Button(String),
    /// button that opens a menu
    Pop(String),
    /// position 0..1 and the value as text
    Slider(f64, String),
    Entry(String, bool),
    /// text left and right, selected row, first visible row
    List(Vec<(String, String)>, Option<usize>, usize),
    /// the same with headings and small pictures
    Tree(Vec<Row>, Option<usize>, usize),
    Swatch(u32),
    Picture(Image),
    /// section icon, selected
    Icon(Image, bool),
    /// plain surface that takes clicks
    Area,
}

/// Small picture, a string for each line: `#` ink, `.` light, `-` dark
pub type Glyph = &'static [&'static str];

pub struct Row {
    pub text: String,
    pub glyph: Option<Glyph>,
    /// a heading, which cannot be chosen
    pub head: bool,
}

pub struct Widget<A> {
    pub r: (i32, i32, i32, i32),
    pub kind: Kind,
    pub act: A,
    pub on: bool,
}

pub fn inside(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}

/// Thumb of a scroll bar: position and length.
pub fn thumb(h: i32, n: usize, off: usize) -> (i32, i32) {
    let vis = ((h - 2) / ROW).max(1) as usize;
    let len = ((h - 2) * vis as i32 / n.max(1) as i32).clamp(16, h - 2);
    let max = n.saturating_sub(vis).max(1);
    ((h - 2 - len) * off.min(max) as i32 / max as i32 + 1, len)
}

/// Scroll bar at the right edge of a list
fn scroller(b: &mut Image, w: i32, h: i32, n: usize, off: usize) {
    b.fill(w - 18, 1, 17, h - 2, colors().dark);
    if n as i32 > (h - 2) / ROW {
        let (ty, tl) = thumb(h, n, off);
        let mut k = face(16, tl);
        bevel(&mut k, Relief::Raised);
        b.copy(&k, 0, 0, 16, tl, w - 17, ty);
    }
}

impl<A> Widget<A> {
    pub fn draw(&self, o: &mut Image, f: &Font, bold: &Font, down: bool) {
        let (x, y, w, h) = self.r;
        let c = colors();
        let ink = if self.on { c.ink } else { c.off };
        let mid = y + (h - f.height) / 2;
        match &self.kind {
            Kind::Group(t) => {
                let top = y + bold.height / 2;
                for (d, c) in [(1, c.light), (0, c.dark)] {
                    o.rect(x + d, top + d, w - 1, y + h - top - 1, c);
                }
                if !t.is_empty() {
                    o.fill(x + 8, y, bold.width(t) + 8, bold.height, c.back);
                    bold.draw(o, x + 12, y, t, c.ink);
                }
            }
            Kind::Label(t) => f.draw(o, x, mid, &f.shrink(t, w), ink),
            Kind::Note(t) => {
                for (i, l) in f.wrap(t, w).iter().enumerate() {
                    f.draw(o, x, y + i as i32 * f.height, l, c.soft);
                }
            }
            Kind::Check(t, on) => {
                let mut b = face(16, 16);
                bevel(&mut b, Relief::Raised);
                if *on {
                    for d in 0..2 {
                        b.draw_line(3, 7 + d, 6, 11 + d, c.ink);
                        b.draw_line(6, 11 + d, 12, 3 + d, c.ink);
                    }
                }
                o.copy(&b, 0, 0, 16, 16, x, y + (h - 16) / 2);
                f.draw(o, x + 22, mid, &f.shrink(t, w - 22), ink);
            }
            Kind::Radio(t, on) => {
                let (cx, cy) = (x + 8, y + h / 2);
                for dy in -6i32..=6 {
                    for dx in -6i32..=6 {
                        let d = dx * dx + dy * dy;
                        if d <= 42 {
                            let c = if d > 27 {
                                if dx + dy < 0 {
                                    c.dark
                                } else {
                                    c.light
                                }
                            } else if *on && d <= 9 {
                                c.ink
                            } else {
                                c.hole
                            };
                            o.fill(cx + dx, cy + dy, 1, 1, c);
                        }
                    }
                }
                f.draw(o, x + 22, mid, &f.shrink(t, w - 22), ink);
            }
            Kind::Button(t) | Kind::Pop(t) => {
                let pop = matches!(self.kind, Kind::Pop(_));
                let mut b = if down { Image::new(w, h, c.select) } else { face(w, h) };
                let ink = if down { c.select_ink } else { ink };
                bevel(&mut b, if down { Relief::Sunken } else { Relief::Raised });
                let t = f.shrink(t, w - if pop { 28 } else { 10 });
                let tx = if pop { 8 } else { (w - f.width(&t)) / 2 };
                f.draw(&mut b, tx, (h - f.height) / 2, &t, ink);
                if pop {
                    b.fill(w - 17, h / 2 - 3, 9, 6, BLACK);
                    b.fill(w - 18, h / 2 - 4, 9, 6, WHITE);
                    b.rect(w - 18, h / 2 - 4, 9, 6, DARK);
                }
                o.copy(&b, 0, 0, w, h, x, y);
            }
            Kind::Slider(p, t) => {
                let sw = w - 62;
                let mut b = Image::new(sw, 16, c.dark);
                bevel(&mut b, Relief::Sunken);
                o.copy(&b, 0, 0, sw, 16, x, y + (h - 16) / 2);
                let mut k = face(22, 14);
                bevel(&mut k, Relief::Raised);
                k.fill(10, 3, 1, 8, c.dark);
                k.fill(11, 3, 1, 8, c.light);
                o.copy(&k, 0, 0, 22, 14, x + 1 + (p.clamp(0.0, 1.0) * (sw - 24) as f64) as i32, y + (h - 14) / 2);
                f.draw(o, x + sw + 8, mid, t, ink);
            }
            Kind::Entry(t, edit) => {
                let mut b = Image::new(w, h, if self.on { c.field } else { c.back });
                let ink = if self.on { c.field_ink } else { ink };
                // The end stays visible while typing.
                let mut s: &str = t;
                while *edit && f.width(s) > w - 14 {
                    s = &s[s.chars().next().map_or(0, char::len_utf8)..];
                }
                let s = f.shrink(s, w - 12);
                f.draw(&mut b, 6, (h - f.height) / 2, &s, ink);
                if *edit {
                    b.fill(7 + f.width(&s), 4, 1, h - 8, c.field_ink);
                }
                bevel(&mut b, Relief::Sunken);
                o.copy(&b, 0, 0, w, h, x, y);
            }
            Kind::List(v, sel, off) => {
                let mut b = Image::new(w, h, c.back);
                let vis = (h - 2) / ROW;
                for (i, (l, r)) in v.iter().enumerate().skip(*off).take(vis as usize) {
                    let ry = 1 + (i - off) as i32 * ROW;
                    if *sel == Some(i) {
                        b.fill(1, ry, w - 2, ROW, c.select);
                    }
                    let ink = if *sel == Some(i) && self.on { c.select_ink } else { ink };
                    let rw = f.width(r);
                    f.draw(&mut b, 6, ry + (ROW - f.height) / 2, &f.shrink(l, w - 34 - rw), ink);
                    f.draw(&mut b, w - 24 - rw, ry + (ROW - f.height) / 2, r, ink);
                }
                scroller(&mut b, w, h, v.len(), *off);
                bevel(&mut b, Relief::Sunken);
                o.copy(&b, 0, 0, w, h, x, y);
            }
            Kind::Tree(v, sel, off) => {
                let mut b = Image::new(w, h, c.back);
                for (i, r) in v.iter().enumerate().skip(*off).take(((h - 2) / ROW) as usize) {
                    let ry = 1 + (i - off) as i32 * ROW;
                    if r.head {
                        let t = bold.shrink(&r.text, w - 34);
                        bold.draw(&mut b, 6, ry + (ROW - bold.height) / 2, &t, c.ink);
                        let lx = 12 + bold.width(&t);
                        b.fill(lx, ry + ROW / 2, w - 24 - lx, 1, c.dark);
                        b.fill(lx, ry + ROW / 2 + 1, w - 24 - lx, 1, c.light);
                        continue;
                    }
                    let here = *sel == Some(i);
                    if here {
                        b.fill(1, ry, w - 2, ROW, c.select);
                    }
                    let ink = if here && self.on { c.select_ink } else { ink };
                    let g = r.glyph.unwrap_or_default();
                    for (gy, l) in g.iter().enumerate() {
                        for (gx, p) in l.bytes().enumerate() {
                            let col = match p {
                                b'#' => ink,
                                b'.' => c.light,
                                b'-' => c.dark,
                                _ => continue,
                            };
                            b.fill(8 + gx as i32, ry + (ROW - g.len() as i32) / 2 + gy as i32, 1, 1, col);
                        }
                    }
                    let tx = if r.glyph.is_some() { 28 } else { 6 };
                    f.draw(&mut b, tx, ry + (ROW - f.height) / 2, &f.shrink(&r.text, w - 24 - tx), ink);
                }
                scroller(&mut b, w, h, v.len(), *off);
                bevel(&mut b, Relief::Sunken);
                o.copy(&b, 0, 0, w, h, x, y);
            }
            Kind::Swatch(col) => {
                let mut b = face(w, h);
                bevel(&mut b, if down { Relief::Sunken } else { Relief::Raised });
                b.fill(5, 5, w - 10, h - 10, if self.on { *col } else { c.back });
                b.rect(5, 5, w - 10, h - 10, if self.on { BLACK } else { DARK });
                o.copy(&b, 0, 0, w, h, x, y);
            }
            Kind::Picture(i) => o.draw(i, x, y),
            Kind::Icon(i, on) => {
                let mut b = if *on { Image::new(w, h, c.select) } else { face(w, h) };
                bevel(&mut b, if *on { Relief::Sunken } else { Relief::Raised });
                b.draw(i, (w - i.w) / 2, (h - i.h) / 2);
                o.copy(&b, 0, 0, w, h, x, y);
            }
            Kind::Area => {}
        }
    }
}
