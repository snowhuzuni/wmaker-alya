//! What can be drawn onto a picture. Marks are kept as a list and applied one after the other, so that each can be undone.
use pangocairo::cairo::{Context, Format, ImageSurface, LineCap, LineJoin};
use wmcommon::{image::with_scale, Image};

pub type P = (f64, f64);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tool {
    Pen,
    Marker,
    Line,
    Arrow,
    Rect,
    Oval,
    Text,
    Number,
    Mosaic,
    Crop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Path(Vec<P>),
    /// from one corner or end to the other
    Span(P, P),
    Text(P, String),
    Number(P, u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub tool: Tool,
    pub shape: Shape,
    pub color: u32,
    /// width of a line in pixels of the picture
    pub size: f64,
}

/// Left, top, width, height of a span
pub fn area(a: P, b: P) -> (f64, f64, f64, f64) {
    (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

/// Draws onto a picture with cairo, in pixels.
pub fn with_cairo(o: &mut Image, f: impl FnOnce(&Context)) {
    let (w, h) = (o.pw(), o.ph());
    let Ok(mut s) = ImageSurface::create_for_data(o.bytes(), Format::ARgb32, w, h, w * 4) else { return };
    if let Ok(c) = Context::new(&s) {
        f(&c);
    }
    if let Ok(d) = s.data() {
        for (p, b) in o.px.iter_mut().zip(d.chunks_exact(4)) {
            *p = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
    };
}

pub fn ink(c: &Context, col: u32, alpha: f64) {
    let f = |s: u32| ((col >> s) & 255) as f64 / 255.0;
    c.set_source_rgba(f(16), f(8), f(0), alpha);
}

fn layout(c: &Context, text: &str, px: f64) -> pango::Layout {
    let l = pangocairo::functions::create_layout(c);
    let mut d = pango::FontDescription::new();
    d.set_family("Sans");
    d.set_weight(pango::Weight::Bold);
    d.set_absolute_size(px * pango::SCALE as f64);
    l.set_font_description(Some(&d));
    l.set_text(text);
    l
}

impl Mark {
    fn text_px(&self) -> f64 {
        10.0 + self.size * 4.0
    }

    /// Too small to be meant
    pub fn empty(&self) -> bool {
        match &self.shape {
            Shape::Span(a, b) => {
                let r = area(*a, *b);
                if matches!(self.tool, Tool::Line | Tool::Arrow) { r.2 + r.3 < 4.0 } else { r.2 < 4.0 || r.3 < 4.0 }
            }
            Shape::Text(_, t) => t.trim().is_empty(),
            Shape::Path(p) => p.is_empty(),
            Shape::Number(..) => false,
        }
    }

    /// Everything except mosaic and crop, which change the picture itself
    pub fn paint(&self, c: &Context, cursor: bool) {
        ink(c, self.color, 1.0);
        c.set_line_width(self.size);
        c.set_line_cap(LineCap::Round);
        c.set_line_join(LineJoin::Round);
        match &self.shape {
            Shape::Path(p) => {
                let Some(first) = p.first() else { return };
                if self.tool == Tool::Marker {
                    ink(c, self.color, 0.4);
                    c.set_line_width(self.size * 4.0 + 6.0);
                }
                c.move_to(first.0, first.1);
                // A line without length is a dot.
                c.line_to(first.0, first.1);
                p.iter().for_each(|p| c.line_to(p.0, p.1));
                let _ = c.stroke();
            }
            Shape::Span(a, b) => {
                let (x, y, w, h) = area(*a, *b);
                match self.tool {
                    Tool::Rect => c.rectangle(x, y, w, h),
                    Tool::Oval if w > 0.0 && h > 0.0 => {
                        let _ = c.save();
                        c.translate(x + w / 2.0, y + h / 2.0);
                        c.scale(w / 2.0, h / 2.0);
                        c.new_sub_path();
                        c.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                        let _ = c.restore();
                    }
                    Tool::Arrow => {
                        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                        let len = dx.hypot(dy);
                        if len < 0.5 {
                            return;
                        }
                        let (ux, uy) = (dx / len, dy / len);
                        let head = (self.size * 4.0 + 6.0).min(len);
                        let (bx, by) = (b.0 - ux * head, b.1 - uy * head);
                        c.move_to(a.0, a.1);
                        c.line_to(bx, by);
                        let _ = c.stroke();
                        c.move_to(b.0, b.1);
                        c.line_to(bx - uy * head * 0.55, by + ux * head * 0.55);
                        c.line_to(bx + uy * head * 0.55, by - ux * head * 0.55);
                        c.close_path();
                        let _ = c.fill();
                        return;
                    }
                    _ => {
                        c.move_to(a.0, a.1);
                        c.line_to(b.0, b.1);
                    }
                }
                let _ = c.stroke();
            }
            Shape::Text(p, t) => {
                let l = layout(c, t, self.text_px());
                c.move_to(p.0, p.1);
                pangocairo::functions::show_layout(c, &l);
                if cursor {
                    let (w, h) = l.pixel_size();
                    c.rectangle(p.0 + w as f64 + 1.0, p.1, (self.size / 2.0).max(1.0), if h > 0 { h as f64 } else { self.text_px() });
                    let _ = c.fill();
                }
            }
            Shape::Number(p, n) => {
                let r = 9.0 + self.size * 2.0;
                c.new_sub_path();
                c.arc(p.0, p.1, r, 0.0, std::f64::consts::TAU);
                let _ = c.fill();
                let light = ((self.color >> 16 & 255) * 3 + (self.color >> 8 & 255) * 6 + (self.color & 255)) / 10;
                ink(c, if light > 140 { 0 } else { 0xffffff }, 1.0);
                let l = layout(c, &n.to_string(), r * 1.25);
                let (w, h) = l.pixel_size();
                c.move_to(p.0 - w as f64 / 2.0, p.1 - h as f64 / 2.0);
                pangocairo::functions::show_layout(c, &l);
            }
        }
    }

    fn apply(&self, o: Image) -> Image {
        let mut o = o;
        match (self.tool, &self.shape) {
            (Tool::Crop, Shape::Span(a, b)) => {
                let (x, y, w, h) = whole(&o, *a, *b);
                if w > 0 && h > 0 { o.crop(x, y, w, h) } else { o }
            }
            (Tool::Mosaic, Shape::Span(a, b)) => {
                let r = whole(&o, *a, *b);
                mosaic(&mut o, r);
                o
            }
            _ => {
                with_cairo(&mut o, |c| self.paint(c, false));
                o
            }
        }
    }
}

/// The span in whole pixels, as far as it lies within the picture
fn whole(o: &Image, a: P, b: P) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = area(a, b);
    let (l, t) = ((x.floor() as i32).clamp(0, o.w), (y.floor() as i32).clamp(0, o.h));
    (l, t, ((x + w).ceil() as i32).clamp(l, o.w) - l, ((y + h).ceil() as i32).clamp(t, o.h) - t)
}

/// Blocks so large that letters cannot be guessed from them
fn mosaic(o: &mut Image, (x, y, w, h): (i32, i32, i32, i32)) {
    let n = (w.min(h) / 5).clamp(14, 48);
    for by in (y..y + h).step_by(n as usize) {
        for bx in (x..x + w).step_by(n as usize) {
            let (bw, bh) = (n.min(x + w - bx), n.min(y + h - by));
            let mut sum = [0u64; 3];
            for yy in by..by + bh {
                for xx in bx..bx + bw {
                    let p = o.get(xx, yy);
                    (0..3).for_each(|i| sum[i] += (p >> (i * 8) & 255) as u64);
                }
            }
            let c = (0..3).fold(0xff000000, |c, i| c | ((sum[i] / (bw * bh) as u64) as u32) << (i * 8));
            o.fill(bx, by, bw, bh, c);
        }
    }
}

pub fn flatten(base: &Image, marks: &[Mark]) -> Image {
    with_scale(1.0, || marks.iter().fold(base.clone(), |o, m| m.apply(o)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mark(tool: Tool, shape: Shape) -> Mark {
        Mark { tool, shape, color: 0xffff0000, size: 4.0 }
    }
    #[test]
    fn marks_change_the_picture() {
        let mut base = Image::new(100, 80, 0xffffffff);
        base.fill(0, 0, 50, 80, 0xff000000);
        let line = mark(Tool::Line, Shape::Span((10.0, 40.0), (90.0, 40.0)));
        let o = flatten(&base, std::slice::from_ref(&line));
        assert_eq!((o.get(50, 40), o.get(50, 10)), (0xffff0000, 0xffffffff));
        // Later marks count from the corner of what was cut out.
        let cut = mark(Tool::Crop, Shape::Span((80.0, 70.0), (40.0, 30.0)));
        let o = flatten(&base, &[line, cut, mark(Tool::Rect, Shape::Span((5.0, 20.0), (30.0, 35.0)))]);
        assert_eq!((o.w, o.h, o.get(20, 10), o.get(5, 28)), (40, 40, 0xffff0000, 0xffff0000));
        // Nothing of the original remains readable.
        let o = flatten(&base, &[mark(Tool::Mosaic, Shape::Span((40.0, 0.0), (60.0, 20.0)))]);
        assert!(o.get(45, 5) == o.get(52, 5) && o.get(45, 5) != 0xff000000 && o.get(45, 5) != 0xffffffff);
        assert_eq!(o.get(39, 5), 0xff000000);
    }
    #[test]
    fn outside_is_harmless() {
        let base = Image::new(20, 20, 0xffffffff);
        let o = flatten(&base, &[mark(Tool::Crop, Shape::Span((-50.0, -50.0), (-30.0, -30.0))), mark(Tool::Mosaic, Shape::Span((-5.0, -5.0), (500.0, 500.0)))]);
        assert_eq!((o.w, o.h), (20, 20));
    }
}
