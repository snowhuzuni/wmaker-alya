//! Window Maker's look: title bars, resize bars, menus and icon tiles.
use crate::config::{load_pixmap, Config};
use smithay::backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer};
use smithay::utils::Transform;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use wmcommon::image::{BLACK, WHITE};
pub use wmcommon::look::{menu, menu_row_height, menu_title_height, menu_width, title, MenuRow, TitleSpec};
use wmcommon::texture::{bevel, Relief, Texture};
use wmcommon::{text::Font, Image};

pub const ICON: i32 = 64;
pub const RESIZEBAR: i32 = 8;
pub const CORNER: i32 = 28;
const CLIP_BUTTON: i32 = 23;

/// A picture ready for the GPU.
#[derive(Clone)]
pub struct Buf {
    pub mem: MemoryRenderBuffer,
    /// logical size
    pub w: i32,
    pub h: i32,
    /// size in pixels
    pub pw: i32,
    pub ph: i32,
}

/// Rendered pieces of the interface, redrawn only when their inputs change.
#[derive(Default)]
pub struct Cache {
    map: HashMap<String, (u64, Buf, bool)>,
}

pub fn buffer(i: &Image) -> Buf {
    let mem = MemoryRenderBuffer::from_slice(&i.bytes(), Fourcc::Argb8888, (i.pw(), i.ph()), 1, Transform::Normal, None);
    Buf { mem, w: i.w, h: i.h, pw: i.pw(), ph: i.ph() }
}

impl Cache {
    pub fn get(&mut self, key: String, inputs: impl Hash, make: impl FnOnce() -> Image) -> Buf {
        let mut h = DefaultHasher::new();
        inputs.hash(&mut h);
        let h = h.finish();
        if let Some(e) = self.map.get_mut(&key) {
            if e.0 == h {
                e.2 = true;
                return e.1.clone();
            }
        }
        let b = buffer(&make());
        self.map.insert(key, (h, b.clone(), true));
        b
    }
    /// Drops everything that was not used since the last call.
    pub fn sweep(&mut self) {
        self.map.retain(|_, e| std::mem::take(&mut e.2));
    }
    pub fn clear(&mut self) {
        self.map.clear();
    }
}

fn render(t: &Texture, w: i32, h: i32, r: Relief) -> Image {
    t.render(w, h, r, &load_pixmap)
}

/// Title bar including the one pixel frame above and beside it.
pub fn win_top(c: &Config, w: i32, text: &str, focused: bool, left: bool, right: bool) -> Image {
    let (h, i) = (c.title_height(), usize::from(!focused));
    let mut o = Image::new(w + 2, h + 1, c.border[i]);
    let spec = TitleSpec { tex: &c.title_back[i], font: &c.title_font, color: c.title_color[i], text, left: Some(left), right: Some(right) };
    o.copy(&title(w, h, &spec), 0, 0, w, h, 1, 1);
    o
}

pub fn win_bottom(c: &Config, w: i32, focused: bool) -> Image {
    let h = RESIZEBAR;
    let mut b = render(&c.resizebar, w, h, Relief::Flat);
    let corner = if w < CORNER * 2 + 20 { 0 } else { CORNER };
    b.add_line(0, 0, w - 1, 0, -40);
    b.add_line(0, 1, w - 1, 1, 80);
    if corner > 0 {
        b.add_line(corner, 2, corner, h - 1, -40);
        b.add_line(corner + 1, 2, corner + 1, h - 1, 80);
        b.add_line(w - corner - 2, 2, w - corner - 2, h - 1, -40);
        b.add_line(w - corner - 1, 2, w - corner - 1, h - 1, 80);
    }
    let mut o = Image::new(w + 2, h + 1, c.border[usize::from(!focused)]);
    o.copy(&b, 0, 0, w, h, 1, 0);
    o
}

#[derive(Default, Hash, Clone)]
pub struct TileSpec {
    /// title strip of miniwindows
    pub title: Option<String>,
    /// three dots: docked but not running
    pub dots: bool,
    pub hidden: bool,
    /// greyed out while starting
    pub launching: bool,
}

pub fn tile(c: &Config, icon: Option<&Image>, s: &TileSpec) -> Image {
    let mut o = render(&c.icon_back, ICON, ICON, Relief::Icon);
    let th = if s.title.is_some() { c.icon_font.height + 2 } else { 0 };
    if let Some(i) = icon {
        let i = i.fit(ICON - 4 - th);
        o.draw(&i, (ICON - i.w) / 2, th + (ICON - th - i.h) / 2);
    }
    if let Some(t) = &s.title {
        o.fill(0, 0, ICON, th, c.icon_title[1]);
        let t = c.icon_font.shrink(t, ICON - 4);
        c.icon_font.draw(&mut o, (ICON - c.icon_font.width(&t)) / 2, 1, &t, c.icon_title[0]);
    }
    if s.dots || s.hidden {
        // Bottom left corner, as in scr->dock_dots.
        for k in 0..if s.dots { 3 } else { 1 } {
            o.fill(3 + k * 4, ICON - 6, 2, 2, BLACK);
            o.put(5 + k * 4, ICON - 4, WHITE);
        }
    }
    if s.launching {
        for y in 0..ICON {
            for x in (y % 2..ICON).step_by(2) {
                o.put(x, y, 0xff666666);
            }
        }
    }
    o
}

/// Front of a drawer; the arrow points where the drawer unfolds.
pub fn drawer(c: &Config, open: bool, left: bool) -> Image {
    let icon = load_pixmap("Drawer.xpm");
    let mut o = tile(c, icon.as_ref(), &TileSpec::default());
    let col = if open { c.clip_color } else { c.clip_collapsed };
    for i in 0..=5 {
        let x = if left { ICON - 6 - i } else { 5 + i };
        o.fill(x, ICON / 2 - i, 1, 2 * i + 1, col);
    }
    o
}

/// The Clip: workspace switcher in the top left corner.
pub fn clip(c: &Config, name: &str, number: usize, push_prev: bool, push_next: bool, open: bool) -> Image {
    let col = if open { c.clip_color } else { c.clip_collapsed };
    let mut o = render(&c.icon_back, ICON, ICON, Relief::Icon);
    let (pt, n) = (CLIP_BUTTON, ICON);
    let (tp, a) = (n - 1 - pt, pt - 15);
    o.add_line(tp, 0, n - 2, pt - 1, -60);
    o.draw_line(tp - 1, 0, n - 1, pt, BLACK);
    o.add_line(tp, 2, n - 3, pt - 1, 80);
    o.add_line(2, tp + 2, pt - 2, n - 3, -60);
    o.draw_line(0, tp - 1, pt, n - 1, BLACK);
    o.add_line(0, tp - 2, pt + 1, n - 1, 80);
    if let Some(i) = load_pixmap("clip.xpm") {
        o.draw(&i, (n - i.w) / 2, (n - i.h) / 2);
    }
    for (push, next) in [(push_prev, false), (push_next, true)] {
        if push {
            for i in 0..pt - 2 {
                if next {
                    o.fill(tp + 2 + i, 1 + i, pt - 2 - i, 1, WHITE)
                } else {
                    o.fill(1, tp + 1 + i, i + 1, 1, WHITE)
                }
            }
        }
        for i in 0..a {
            // Right triangles pointing into the corners.
            if next {
                o.fill(n - 5 - a + i, 5 + i, a - i, 1, col)
            } else {
                o.fill(5, n - 5 - a + i, i + 1, 1, col)
            }
        }
    }
    let f = &c.clip_font;
    let num = number.to_string();
    f.draw(&mut o, (n / 2 - f.width(&num)) / 2, 2, &num, col);
    let name = f.shrink(name, n - pt - 3);
    f.draw(&mut o, pt, n - f.height - 3, &name, col);
    o
}

/// Grey raised box with centred text: geometry display and workspace name.
pub fn label(font: &Font, text: &str, pad: i32) -> Image {
    let mut o = Image::new(font.width(text) + pad * 2, font.height + pad, 0xffaaaaaa);
    bevel(&mut o, Relief::Raised);
    font.draw(&mut o, pad, pad / 2, text, BLACK);
    o
}
