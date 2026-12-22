//! Pointer pictures from the Xcursor theme, for the session on its own and for X11 programs.
use crate::draw::{buffer, Buf};
use smithay::input::pointer::CursorIcon;
use std::collections::HashMap;
use wmcommon::{desktop::home, image::with_scale, Image};
use xcursor::{parser, CursorTheme};

pub struct Cursors {
    theme: CursorTheme,
    pub name: String,
    pub size: u32,
    cache: HashMap<(CursorIcon, i32), (Buf, (i32, i32))>,
}

/// A value from an INI style file, whatever the section.
pub fn ini(file: &str, key: &str) -> Option<String> {
    let s = std::fs::read_to_string(home().join(file)).ok()?;
    let v = s.lines().find_map(|l| l.trim().strip_prefix(key)?.trim_start().strip_prefix('='))?.trim().trim_matches('"').to_string();
    (!v.is_empty()).then_some(v)
}

impl Cursors {
    pub fn load() -> Cursors {
        let name = std::env::var("XCURSOR_THEME").ok().filter(|s| !s.is_empty());
        let name = name.or_else(|| ini(".config/kcminputrc", "cursorTheme")).unwrap_or_else(|| "default".into());
        let size = std::env::var("XCURSOR_SIZE").ok().or_else(|| ini(".config/kcminputrc", "cursorSize")).and_then(|s| s.parse().ok()).unwrap_or(24);
        Cursors { theme: CursorTheme::load(&name), name, size, cache: HashMap::new() }
    }

    fn picture(&self, icon: CursorIcon, scale: f64) -> Option<(Image, (i32, i32))> {
        let names = std::iter::once(icon.name()).chain(icon.alt_names().iter().copied()).chain(["default", "left_ptr"]);
        let want = (self.size as f64 * scale).round() as i32;
        for n in names {
            let Some(p) = self.theme.load_icon(n).or_else(|| CursorTheme::load("Adwaita").load_icon(n)) else { continue };
            let Some(l) = std::fs::read(p).ok().and_then(|d| parser::parse_xcursor(&d)) else { continue };
            let Some(i) = l.iter().min_by_key(|i| (i.size as i32 - want).abs()) else { continue };
            let px = i.pixels_rgba.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
            return Some((Image { w: i.width as i32, h: i.height as i32, s: 1.0, px }, (i.xhot as i32, i.yhot as i32)));
        }
        None
    }

    /// Picture and hot spot in pixels, for the X server.
    pub fn raw(&self, scale: f64) -> (Image, (i32, i32)) {
        self.picture(CursorIcon::Default, scale).unwrap_or_else(|| (arrow(), (0, 0)))
    }

    pub fn get(&mut self, icon: CursorIcon, scale: f64) -> (Buf, (i32, i32)) {
        let key = (icon, (scale * 120.0) as i32);
        if let Some(b) = self.cache.get(&key) {
            return b.clone();
        }
        let l = |v: i32| (v as f64 / scale).round() as i32;
        let r = match self.picture(icon, scale) {
            Some((i, h)) => (buffer(&with_scale(scale, || i.scale(l(i.w), l(i.h)))), (l(h.0), l(h.1))),
            None => (buffer(&arrow()), (0, 0)),
        };
        self.cache.insert(key, r.clone());
        r
    }
}

/// Used when no theme is installed.
fn arrow() -> Image {
    let mut i = Image::new(12, 18, 0);
    for y in 0..18 {
        for x in 0..=(y * 11 / 17).min(11) {
            i.put(x, y, if x == 0 || x == y * 11 / 17 || y == 17 { 0xffffffff } else { 0xff000000 });
        }
    }
    i
}
