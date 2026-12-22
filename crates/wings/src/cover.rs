//! What the screen locker and the login screen have in common: the wallpaper and the logo.
use crate::Image;
use std::collections::HashMap;
use wmcommon::image::scale_now;
use wmcommon::prefs::{load_pixmap, Prefs};
use wmcommon::text::Font;
use wmcommon::texture::{Relief, Texture};

/// Gives dates the user's language. Call before any thread starts.
pub fn set_locale() {
    // SAFETY: no other thread exists yet.
    unsafe { libc::setlocale(libc::LC_TIME, c"".as_ptr()) };
}

/// Overwrites a secret in memory.
pub fn wipe(b: &mut [u8]) {
    for x in b {
        // SAFETY: plain write to a valid byte; volatile so that it is not optimised away.
        unsafe { std::ptr::write_volatile(x, 0) };
    }
}

pub struct Cover {
    pub big: Font,
    /// for the names of the days on the clock
    pub tiny: Font,
    /// wallpapers by size in pixels
    backs: HashMap<(i32, i32), Image>,
}

impl Cover {
    pub fn new(p: &Prefs) -> Cover {
        Cover { big: p.heading_font(20), tiny: p.heading_font(10), backs: HashMap::new() }
    }
    fn back(&mut self, p: &Prefs, w: i32, h: i32) -> Image {
        let key = ((w as f32 * scale_now()) as i32, (h as f32 * scale_now()) as i32);
        if let Some(i) = self.backs.get(&key) {
            return i.clone();
        }
        let t = p.raw("WorkspaceBack").and_then(Texture::parse).unwrap_or(Texture::Solid(0xff505075));
        let i = t.render(w, h, Relief::Flat, &load_pixmap);
        self.backs.insert(key, i.clone());
        i
    }
    /// Wallpaper with the panel in the middle.
    pub fn draw(&mut self, o: &mut Image, p: &Prefs, panel: &Image) {
        let (w, h) = (o.w, o.h);
        let b = self.back(p, w, h);
        o.copy(&b, 0, 0, w, h, 0, 0);
        let (x, y) = Cover::place(w, h, panel.w, panel.h);
        o.copy(panel, 0, 0, panel.w, panel.h, x, y);
    }
    /// A tile with a picture, as in the dock.
    pub fn tile(o: &mut Image, p: &Prefs, x: i32, y: i32, i: &Image) {
        let t = p.texture("IconBack").render(64, 64, Relief::Icon, &load_pixmap);
        o.copy(&t, 0, 0, 64, 64, x, y);
        o.draw(i, x + (64 - i.w) / 2, y + (64 - i.h) / 2);
    }
    /// Where the panel is on a monitor.
    pub fn place(w: i32, h: i32, pw: i32, ph: i32) -> (i32, i32) {
        ((w - pw) / 2, (h - ph) / 2)
    }
}
