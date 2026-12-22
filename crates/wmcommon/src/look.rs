//! Title bars and menus in Window Maker's look, for the compositor and its helper programs.
use crate::image::{BLACK, WHITE};
use crate::prefs::{load_pixmap, Prefs};
use crate::texture::{bevel, Relief, Texture};
use crate::{text::Font, Image};

/// Fonts, colours and textures of menus.
#[derive(Clone)]
pub struct Look {
    pub title_font: Font,
    pub font: Font,
    pub title_back: Texture,
    pub title_color: u32,
    pub back: Texture,
    pub color: u32,
    pub disabled: u32,
    pub select_back: u32,
    pub select_color: u32,
}

impl Look {
    pub fn new(p: &Prefs) -> Look {
        Look {
            title_font: p.font("MenuTitleFont"),
            font: p.font("MenuTextFont"),
            title_back: p.texture("MenuTitleBack"),
            title_color: p.color("MenuTitleColor"),
            back: p.texture("MenuTextBack"),
            color: p.color("MenuTextColor"),
            disabled: p.color("MenuDisabledColor"),
            select_back: p.color("HighlightColor"),
            select_color: p.color("HighlightTextColor"),
        }
    }
}

fn render(t: &Texture, w: i32, h: i32, r: Relief) -> Image {
    t.render(w, h, r, &load_pixmap)
}

const CLOSE: [&str; 10] = [" .XXXXXX. ", ". .XXXX. .", "X. .XX. .X", "XX. .. .XX", "XXX.  .XXX", "XXX.  .XXX", "XX. .. .XX", "X. .XX. .X", ". .XXXX. .", " .XXXXXX. "];
const ICONIFY: [&str; 10] = ["..........", "..........", "..........", ".XXXXXXXX.", ".XXXXXXXX.", ".XXXXXXXX.", ".XXXXXXXX.", ".XXXXXXXX.", ".XXXXXXXX.", ".........."];

/// A square title bar button; the glyph is a stencil in the title colour.
fn button(back: &Image, glyph: &[&str; 10], pushed: bool, color: u32) -> Image {
    let mut b = back.clone();
    if pushed {
        b = Image::new(back.w, back.h, WHITE);
        b.rect(0, 0, back.w, back.h, BLACK);
    } else {
        bevel(&mut b, Relief::Raised);
    }
    let (x0, y0) = ((b.w - 10) / 2 + i32::from(pushed), (b.h - 10) / 2 + i32::from(pushed));
    for (y, l) in glyph.iter().enumerate() {
        for (x, c) in l.bytes().enumerate() {
            if c != b'X' {
                b.put(x0 + x as i32, y0 + y as i32, if pushed { BLACK } else { color });
            }
        }
    }
    b
}

pub struct TitleSpec<'a> {
    pub tex: &'a Texture,
    pub font: &'a Font,
    pub color: u32,
    pub text: &'a str,
    /// Some(pushed) shows the button
    pub left: Option<bool>,
    pub right: Option<bool>,
}

/// Title bar with "new style" buttons: each part has its own bevel.
pub fn title(w: i32, h: i32, s: &TitleSpec) -> Image {
    let back = render(s.tex, w, h, Relief::Flat);
    let mut o = back.clone();
    let left = s.left.filter(|_| w >= h * 4);
    let right = s.right.filter(|_| w >= h * 2);
    let (mut x, mut tw) = (0, w);
    if let Some(p) = left {
        o.copy(&button(&back.crop(0, 0, h, h), &ICONIFY, p, s.color), 0, 0, h, h, 0, 0);
        x += h;
        tw -= h;
    }
    if let Some(p) = right {
        o.copy(&button(&back.crop(w - h, 0, h, h), &CLOSE, p, s.color), 0, 0, h, h, w - h, 0);
        tw -= h;
    }
    let mut t = back.crop(x, 0, tw, h);
    bevel(&mut t, Relief::Raised);
    let text = s.font.shrink(s.text, tw - 12);
    let len = s.font.width(&text);
    s.font.draw(&mut t, ((tw - len) / 2).max(6), (h - s.font.height) / 2, &text, s.color);
    o.copy(&t, 0, 0, tw, h, x, 0);
    o
}

pub struct MenuRow<'a> {
    pub text: &'a str,
    pub right: &'a str,
    pub sub: bool,
    pub mark: Option<char>,
    pub enabled: bool,
}

pub fn menu_row_height(c: &Look) -> i32 {
    c.font.height + 6
}

pub fn menu_width(c: &Look, title: &str, rows: &[MenuRow]) -> i32 {
    let marks = if rows.iter().any(|r| r.mark.is_some()) { 14 } else { 0 };
    let t = c.font.width("");
    let body = rows.iter().map(|r| c.font.width(r.text)).max().unwrap_or(t) + 10 + marks;
    let side = rows
        .iter()
        .map(|r| {
            if r.sub {
                16
            } else if r.right.is_empty() {
                4
            } else {
                c.font.width(r.right) + 10
            }
        })
        .max()
        .unwrap_or(4);
    (body + side).max(c.title_font.width(title) + menu_title_height(c) + 16)
}

pub fn menu_title_height(c: &Look) -> i32 {
    c.title_font.height + 8
}

const DIAMOND: [u8; 18] = [0x10, 0, 0x38, 0, 0x7c, 0, 0xee, 0, 0xc7, 1, 0xee, 0, 0x7c, 0, 0x38, 0, 0x10, 0];
const CHECK: [u8; 18] = [0, 1, 0x83, 1, 0xc3, 0, 0x63, 0, 0x33, 0, 0x1b, 0, 0x0f, 0, 7, 0, 3, 0];
const MINI: [u8; 18] = [0xff, 1, 0xff, 1, 0xff, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0xff, 1];
const HIDDEN: [u8; 18] = [0x99, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 0x33, 1];

pub fn menu(c: &Look, title_text: &str, rows: &[MenuRow], sel: Option<usize>) -> Image {
    let (w, rh, th) = (menu_width(c, title_text, rows), menu_row_height(c), menu_title_height(c));
    let mut o = Image::new(w + 2, th + rh * rows.len() as i32 + 2, BLACK);
    let spec = TitleSpec { tex: &c.title_back, font: &c.title_font, color: c.title_color, text: title_text, left: None, right: None };
    o.copy(&title(w, th, &spec), 0, 0, w, th, 1, 1);
    let marks = if rows.iter().any(|r| r.mark.is_some()) { 14 } else { 0 };
    // One texture for all rows, so gradients run over each entry like in the original.
    let plain = render(&c.back, w, rh, Relief::MenuEntry);
    for (i, r) in rows.iter().enumerate() {
        let mut e = plain.clone();
        let hot = sel == Some(i);
        if hot {
            e.fill(1, 1, w - 2, rh - 3, c.select_back);
        }
        let col = if !r.enabled {
            c.disabled
        } else if hot {
            c.select_color
        } else {
            c.color
        };
        c.font.draw(&mut e, 5 + marks, 3, r.text, col);
        let bits = match r.mark {
            Some('o') => Some(DIAMOND),
            Some('x') => Some(CHECK),
            Some('m') => Some(MINI),
            Some('h') => Some(HIDDEN),
            _ => None,
        };
        if let Some(b) = bits {
            e.draw(&Image::from_bits(9, 9, &b, col), 5, (rh - 9) / 2);
        }
        if r.sub {
            e.add_line(w - 11, 6, w - 6, rh / 2 - 1, -60);
            e.add_line(w - 11, rh - 8, w - 6, rh / 2 - 1, 80);
            e.draw_line(w - 12, 6, w - 12, rh - 8, BLACK);
        } else if !r.right.is_empty() {
            c.font.draw(&mut e, w - 6 - c.font.width(r.right), 3, r.right, col);
        }
        o.copy(&e, 0, 0, w, rh, 1, 1 + th + i as i32 * rh);
    }
    o
}
