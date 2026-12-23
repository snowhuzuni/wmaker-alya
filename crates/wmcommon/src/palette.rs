//! Colours of the controls: the plain grey of the original, or those of the menus in the chosen theme.
use crate::Image;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use crate::image::{BLACK, WHITE};
use crate::prefs::{load_pixmap, Prefs};
use crate::texture::{Relief, Texture};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub back: u32,
    pub ink: u32,
    /// text of what cannot be used now
    pub off: u32,
    /// small print
    pub soft: u32,
    /// edges and hollows
    pub light: u32,
    pub dark: u32,
    /// what is chosen or pressed
    pub select: u32,
    pub select_ink: u32,
    /// where one types, and the hole of a round button
    pub field: u32,
    pub field_ink: u32,
    pub hole: u32,
    pub warn: u32,
}

pub const PLAIN: Colors = Colors {
    back: 0xffaaaaaa,
    ink: BLACK,
    off: 0xff555555,
    soft: 0xff333333,
    light: WHITE,
    dark: 0xff555555,
    select: WHITE,
    select_ink: BLACK,
    field: WHITE,
    field_ink: BLACK,
    hole: 0xffc8c8c8,
    warn: 0xffb02020,
};

struct Palette {
    colors: Colors,
    /// surface of the buttons; None is plain
    face: Option<Texture>,
    faces: HashMap<(i32, i32, u32), Rc<Image>>,
}

thread_local!(static NOW: RefCell<Palette> = RefCell::new(Palette { colors: PLAIN, face: None, faces: HashMap::new() }));

fn part(c: u32, sh: u32) -> i32 {
    (c >> sh & 255) as i32
}
fn luma(c: u32) -> i32 {
    (part(c, 16) * 3 + part(c, 8) * 6 + part(c, 0)) / 10
}
/// n of 100 parts of b
fn mix(a: u32, b: u32, n: i32) -> u32 {
    [16, 8, 0].iter().fold(BLACK, |o, sh| o | (((part(a, *sh) * (100 - n) + part(b, *sh) * n) / 100) as u32) << sh)
}
fn add(c: u32, d: i32) -> u32 {
    [16, 8, 0].iter().fold(BLACK, |o, sh| o | ((part(c, *sh) + d).clamp(0, 255) as u32) << sh)
}
/// Some styles have colours that only read well on their gradient.
fn readable(ink: u32, on: u32) -> u32 {
    if (luma(ink) - luma(on)).abs() >= 90 {
        ink
    } else if luma(on) > 120 {
        BLACK
    } else {
        WHITE
    }
}
fn average(t: &Texture) -> u32 {
    if let Texture::Solid(c) = t {
        return *c;
    }
    let i = t.render(96, 24, Relief::Flat, &load_pixmap);
    let n = i.px.len().max(1) as u64;
    [16, 8, 0].iter().fold(BLACK, |o, sh| o | ((i.px.iter().map(|p| part(*p, *sh) as u64).sum::<u64>() / n) as u32) << sh)
}

fn colors_of(p: &Prefs) -> (Colors, Texture) {
    let face = p.texture("MenuTextBack");
    let back = average(&face);
    if back == PLAIN.back && p.color("MenuTextColor") == BLACK && p.color("HighlightColor") == WHITE {
        return (PLAIN, face);
    }
    let ink = readable(p.color("MenuTextColor"), back);
    let select = p.color("HighlightColor");
    let bright = luma(ink) < luma(back);
    let field = if bright { WHITE } else { mix(back, BLACK, 45) };
    let c = Colors {
        back,
        ink,
        off: mix(ink, back, 50),
        soft: mix(ink, back, 25),
        light: add(back, 85),
        dark: add(mix(back, BLACK, 30), -20),
        select,
        select_ink: readable(p.color("HighlightTextColor"), select),
        field,
        field_ink: readable(ink, field),
        hole: if bright { mix(back, WHITE, 35) } else { field },
        warn: if bright { PLAIN.warn } else { 0xffff9090 },
    };
    (c, face)
}

/// The same colours, easy to read: a black theme gets a dark plate instead of a black one, so that edges,
/// fields and what is chosen stand out. The second value is the surface of the buttons, if not that of the theme.
fn clear(c: Colors, theme_ink: u32, face: &Texture) -> (Colors, Option<u32>) {
    if c == PLAIN {
        return (c, None);
    }
    let low = luma(c.back) < 52;
    let back = add(c.back, (52 - luma(c.back)).max(0));
    let dark = luma(back) < 120;
    let end = if dark { WHITE } else { BLACK };
    let far = |a: u32, b: u32, d: i32| (luma(a) - luma(b)).abs() >= d;
    let towards = |a: u32, b: u32, d: i32| (0..=10).map(|i| mix(a, end, i * 10)).find(|a| far(*a, b, d)).unwrap_or(end);
    let ink = towards(readable(c.ink, back), back, 125);
    let field = if dark { mix(back, BLACK, 60) } else { WHITE };
    // Some themes mark with the colour of the menu itself and change only the text.
    let select = [c.select, theme_ink, ink].into_iter().find(|s| far(*s, back, 50)).unwrap_or(end);
    let c = Colors {
        back,
        ink,
        off: mix(ink, back, 45),
        soft: mix(ink, back, 15),
        light: add(back, 75),
        dark: mix(back, BLACK, 60),
        select,
        select_ink: readable(c.select_ink, select),
        field,
        field_ink: readable(ink, field),
        hole: field,
        warn: if dark { 0xffff9090 } else { c.warn },
    };
    // A gradient from dark to light swallows the text at one end.
    let hard = || face.render(96, 24, Relief::Flat, &load_pixmap).px.iter().any(|p| !far(ink, *p, 80));
    (c, (low || hard()).then(|| add(back, 24)))
}

/// Takes the colours of the chosen theme from now on; programs that never ask stay grey.
pub fn follow(p: &Prefs) {
    let (c, face) = colors_of(p);
    let (colors, plain) = clear(c, p.color("HighlightTextColor"), &face);
    let face = Some(plain.map_or(face, Texture::Solid)).filter(|f| !matches!(f, Texture::Solid(s) if *s == colors.back));
    NOW.with(|n| *n.borrow_mut() = Palette { colors, face, faces: HashMap::new() });
}

/// The colours in use as a small file, for programs that are not ours (Lucyna Shot). Call after `follow`.
pub fn export(p: &Prefs) -> String {
    let c = colors();
    let button = NOW.with(|n| n.borrow().face.as_ref().map(average)).unwrap_or(c.back);
    let title = average(&p.texture("FTitleBack"));
    let list = [
        ("back", c.back),
        ("ink", c.ink),
        ("off", c.off),
        ("soft", c.soft),
        ("light", c.light),
        ("dark", c.dark),
        ("select", c.select),
        ("select_ink", c.select_ink),
        ("field", c.field),
        ("field_ink", c.field_ink),
        ("button", button),
        ("warn", c.warn),
        ("title", title),
        ("title_ink", readable(p.color("FTitleColor"), title)),
    ];
    let (family, px, bold, italic) = crate::text::font_parts(p.st("DialogFont"));
    let mut t = String::from("# Written by Window Maker Alya with every change of the theme\n[Colors]\n");
    for (k, v) in list {
        t += &format!("{k}=#{:06x}\n", v & 0xffffff);
    }
    t + &format!("\n[Font]\nfamily={family}\nsize={}\nbold={bold}\nitalic={italic}\n", px.clamp(9, 15))
}

/// The colour for text on this surface, or black or white where it could not be read.
pub fn legible(ink: u32, on: &Texture) -> u32 {
    readable(ink, average(on))
}

pub fn colors() -> Colors {
    NOW.with(|n| n.borrow().colors)
}

/// The surface of a button, without edges.
pub fn face(w: i32, h: i32) -> Image {
    NOW.with(|n| {
        let n = &mut *n.borrow_mut();
        let Some(t) = &n.face else { return Image::new(w, h, n.colors.back) };
        if n.faces.len() > 200 {
            n.faces.clear();
        }
        let k = (w, h, crate::image::scale_now().to_bits());
        n.faces.entry(k).or_insert_with(|| Rc::new(t.render(w, h, Relief::Flat, &load_pixmap))).as_ref().clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pl;
    #[test]
    fn shipped_settings_are_plain() {
        assert_eq!(colors_of(&Prefs::new(&Pl::Dict(vec![]))).0, PLAIN);
    }
    #[test]
    fn other_programs_get_the_colours() {
        let p = Prefs::new(&Pl::Dict(vec![]));
        follow(&p);
        let t = export(&p);
        for l in ["back=#aaaaaa", "ink=#000000", "field=#ffffff", "title=#000000", "title_ink=#ffffff", "family=Sans", "size=12", "bold=false"] {
            assert!(t.lines().any(|x| x == l), "{l} in\n{t}");
        }
    }
    #[test]
    fn every_style_is_readable() {
        let mut n = 0;
        for d in ["Themes", "Styles"] {
            for f in std::fs::read_dir(format!("{}/../../assets/{d}", env!("CARGO_MANIFEST_DIR"))).unwrap() {
                let f = f.unwrap().path();
                let Some(p) = std::fs::read_to_string(&f).ok().and_then(|s| Pl::parse(&s).ok()) else { continue };
                let c = colors_of(&Prefs::new(&p)).0;
                for (a, b) in [(c.ink, c.back), (c.select_ink, c.select), (c.field_ink, c.field)] {
                    assert!((luma(a) - luma(b)).abs() >= 90, "{}: {a:x} on {b:x}", f.display());
                }
                assert!((luma(c.off) - luma(c.back)).abs() >= 40, "{}", f.display());
                let p = Prefs::new(&p);
                let (c, plain) = clear(c, p.color("HighlightTextColor"), &p.texture("MenuTextBack"));
                let far = |a: u32, b: u32, d: i32, what: &str| assert!((luma(a) - luma(b)).abs() >= d, "{}: {what} {a:x} on {b:x}", f.display());
                far(c.ink, c.back, 110, "text");
                far(c.ink, plain.unwrap_or(c.back), 75, "button");
                far(c.select, c.back, 45, "mark");
                far(c.select_ink, c.select, 90, "marked text");
                far(c.field_ink, c.field, 90, "field");
                // On a light plate the edge is enough.
                if luma(c.back) < 120 {
                    far(c.field, c.back, 28, "hollow");
                }
                far(c.dark, c.back, 28, "shade");
                // nothing is lighter than white; there the dark edge has to do
                if luma(c.back) < 235 {
                    far(c.light, c.back, 10, "edge");
                }
                far(c.off, c.back, 40, "off");
                n += 1;
            }
        }
        assert!(n > 30);
    }
}
