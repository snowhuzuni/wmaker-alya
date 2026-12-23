//! Smooth vector drawing for dockapps, sharp at every scale. Colours are 0xAARRGGBB, not premultiplied.
use std::f64::consts::TAU;
use wmcommon::{text::Font, Image};

pub struct Pen(cairo::Context);

/// Draws over `o` in its logical coordinates.
pub fn paint(o: &mut Image, f: impl FnOnce(&Pen)) {
    let (w, h) = (o.pw(), o.ph());
    let Ok(mut surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h) else { return };
    {
        let Ok(cr) = cairo::Context::new(&surf) else { return };
        cr.scale(o.s as f64, o.s as f64);
        f(&Pen(cr));
    }
    let stride = surf.stride() as usize;
    let Ok(data) = surf.data() else { return };
    let px: Vec<u32> = (0..(w * h) as usize)
        .map(|i| {
            let p = i / w as usize * stride + i % w as usize * 4;
            u32::from_ne_bytes(data[p..p + 4].try_into().unwrap())
        })
        .collect();
    o.draw_px(&px, w, 0, 0);
}

fn parts(c: u32) -> [f64; 4] {
    [16, 8, 0, 24].map(|s| (c >> s & 255) as f64 / 255.0)
}

/// The same colour with another opacity, 0 to 1.
pub fn fade(c: u32, a: f64) -> u32 {
    c & 0xffffff | ((a.clamp(0.0, 1.0) * 255.0) as u32) << 24
}

impl Pen {
    fn ink(&self, c: u32) {
        let [r, g, b, a] = parts(c);
        self.0.set_source_rgba(r, g, b, a);
    }
    fn round(&self, x: f64, y: f64, w: f64, h: f64, r: f64) {
        let q = TAU / 4.0;
        self.0.new_path();
        for (i, (cx, cy)) in [(x + w - r, y + r), (x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r)].into_iter().enumerate() {
            self.0.arc(cx, cy, r, (i as f64 - 1.0) * q, i as f64 * q);
        }
        self.0.close_path();
    }
    /// Rounded box whose colour runs from top to bottom
    pub fn slab(&self, (x, y, w, h): (f64, f64, f64, f64), r: f64, top: u32, bottom: u32) {
        let g = cairo::LinearGradient::new(0.0, y, 0.0, y + h);
        for (at, c) in [(0.0, top), (1.0, bottom)] {
            let [r, g_, b, a] = parts(c);
            g.add_color_stop_rgba(at, r, g_, b, a);
        }
        let _ = self.0.set_source(&g);
        self.round(x, y, w, h, r);
        let _ = self.0.fill();
    }
    pub fn rim(&self, (x, y, w, h): (f64, f64, f64, f64), r: f64, width: f64, c: u32) {
        self.ink(c);
        self.0.set_line_width(width);
        self.round(x + width / 2.0, y + width / 2.0, w - width, h - width, r);
        let _ = self.0.stroke();
    }
    pub fn disc(&self, x: f64, y: f64, r: f64, c: u32) {
        self.wedge(x, y, r, 0.0, TAU, c);
    }
    /// Part of a disc, angles in radians clockwise from the right
    pub fn wedge(&self, x: f64, y: f64, r: f64, from: f64, to: f64, c: u32) {
        self.ink(c);
        self.0.new_path();
        if to - from < TAU {
            self.0.move_to(x, y);
        }
        self.0.arc(x, y, r, from, to);
        let _ = self.0.fill();
    }
    pub fn arc(&self, x: f64, y: f64, r: f64, from: f64, to: f64, width: f64, c: u32) {
        self.ink(c);
        self.0.set_line_width(width);
        self.0.new_path();
        self.0.arc(x, y, r, from, to);
        let _ = self.0.stroke();
    }
    /// A round gauge that starts at the top, `v` from 0 to 1
    pub fn gauge(&self, x: f64, y: f64, r: f64, width: f64, v: f64, c: u32) {
        let top = -TAU / 4.0;
        self.arc(x, y, r, top, top + TAU * v.clamp(0.0, 1.0), width, c);
    }
    pub fn poly(&self, p: &[(f64, f64)], c: u32) {
        self.ink(c);
        self.0.new_path();
        for (x, y) in p {
            self.0.line_to(*x, *y);
        }
        self.0.close_path();
        let _ = self.0.fill();
    }
    pub fn line(&self, a: (f64, f64), b: (f64, f64), width: f64, c: u32) {
        self.ink(c);
        self.0.set_line_width(width);
        self.0.set_line_cap(cairo::LineCap::Round);
        self.0.new_path();
        self.0.move_to(a.0, a.1);
        self.0.line_to(b.0, b.1);
        let _ = self.0.stroke();
        self.0.set_line_cap(cairo::LineCap::Butt);
    }
    /// A bent blade of a fan: from radius `a` to `b`, beginning at the angle `at` and `wide` radians wide
    pub fn blade(&self, (x, y): (f64, f64), a: f64, b: f64, at: f64, wide: f64, c: u32) {
        let p = |r: f64, w: f64| (x + r * (at + w).cos(), y + r * (at + w).sin());
        let (m, bend) = ((a + b) / 2.0, wide * 0.55);
        self.ink(c);
        self.0.new_path();
        let (s, q, e) = (p(a, 0.0), p(m, 0.0), p(b, bend));
        self.0.move_to(s.0, s.1);
        self.0.curve_to(q.0, q.1, q.0, q.1, e.0, e.1);
        self.0.arc(x, y, b, at + bend, at + bend + wide);
        let (q, e) = (p(m, wide), p(a, wide));
        self.0.curve_to(q.0, q.1, q.0, q.1, e.0, e.1);
        self.0.close_path();
        let _ = self.0.fill();
    }
    /// Whatever `f` draws has its origin at `(x, y)`.
    pub fn at(&self, x: f64, y: f64, f: impl FnOnce()) {
        let _ = self.0.save();
        self.0.translate(x, y);
        f();
        let _ = self.0.restore();
    }
    /// Keeps everything `f` draws inside a rounded box.
    pub fn inside(&self, (x, y, w, h): (f64, f64, f64, f64), r: f64, f: impl FnOnce()) {
        let _ = self.0.save();
        self.round(x, y, w, h, r);
        self.0.clip();
        f();
        let _ = self.0.restore();
    }
}

/// The line of text under the picture. Themes have light and dark tiles: an outline keeps it readable.
pub fn caption(o: &mut Image, font: &Font, t: &str) {
    let (x, y) = ((o.w - font.width(t)) / 2, 53 - font.height / 2);
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (1, 1)] {
        font.draw(o, x + dx, y + dy, t, 0xff101418);
    }
    font.draw(o, x, y, t, 0xfff2f5f2);
}
