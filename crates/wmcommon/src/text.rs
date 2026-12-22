//! Text through pango, with Window Maker's "Family:bold:pixelsize=12" font names.
use crate::Image;
use std::cell::RefCell;

#[derive(Debug, Clone)]
pub struct Font {
    desc: pango::FontDescription,
    pub height: i32,
}

thread_local! {
    static CTX: RefCell<Option<pango::Context>> = const { RefCell::new(None) };
}

fn layout(desc: &pango::FontDescription, text: &str) -> pango::Layout {
    CTX.with(|c| {
        let mut c = c.borrow_mut();
        let ctx = c.get_or_insert_with(|| {
            use pango::prelude::FontMapExt;
            pangocairo::FontMap::default().create_context()
        });
        let l = pango::Layout::new(ctx);
        l.set_font_description(Some(desc));
        l.set_single_paragraph_mode(true);
        l.set_text(text);
        l
    })
}

/// Family, size in pixels, bold, italic
fn parts(spec: &str) -> (String, f64, bool, bool) {
    let mut it = spec.split(':');
    let fam = it.next().filter(|f| !f.is_empty()).unwrap_or("Sans");
    // "Family-10" carries a point size, as in fontconfig patterns.
    let (fam, mut px) = match fam.rsplit_once('-').and_then(|(f, n)| Some((f, n.parse::<f64>().ok()?))) {
        Some((f, n)) => (f, n * 96.0 / 72.0),
        None => (fam, 12.0),
    };
    let (mut bold, mut italic) = (false, false);
    for o in it {
        match o.split_once('=') {
            Some(("pixelsize", v)) => px = v.split(',').next().and_then(|v| v.parse().ok()).unwrap_or(px),
            Some(("size", v)) => px = v.parse::<f64>().map_or(px, |v| v * 96.0 / 72.0),
            Some(("weight", v)) => bold = v.contains("bold"),
            Some(("slant", v)) => italic = matches!(v, "italic" | "oblique"),
            None if o == "bold" => bold = true,
            None if o == "italic" => italic = true,
            _ => {}
        }
    }
    (fam.to_string(), px, bold, italic)
}
pub fn font_parts(spec: &str) -> (String, i32, bool, bool) {
    let (f, px, b, i) = parts(spec);
    (f, px.round() as i32, b, i)
}
pub fn font_spec(f: &str, px: i32, bold: bool, italic: bool) -> String {
    format!("{f}{}{}:pixelsize={px}", if bold { ":bold" } else { "" }, if italic { ":italic" } else { "" })
}

#[test]
fn font_names() {
    assert_eq!(font_parts("Iosevka Nerd Font:bold:pixelsize=14"), ("Iosevka Nerd Font".into(), 14, true, false));
    assert_eq!(font_parts("Sans-9:italic"), ("Sans".into(), 12, false, true));
    assert_eq!(font_parts(&font_spec("A", 20, true, true)), ("A".into(), 20, true, true));
}

impl Font {
    pub fn parse(spec: &str) -> Font {
        let (fam, px, bold, italic) = parts(spec);
        let mut d = pango::FontDescription::new();
        d.set_family(&fam);
        if bold {
            d.set_weight(pango::Weight::Bold);
        }
        if italic {
            d.set_style(pango::Style::Italic);
        }
        d.set_absolute_size(px.clamp(4.0, 200.0) * pango::SCALE as f64);
        let height = layout(&d, "Xg").pixel_size().1;
        Font { desc: d, height }
    }
    pub fn width(&self, s: &str) -> i32 {
        layout(&self.desc, s).pixel_size().0
    }
    /// Shortens text with an ellipsis in the middle, like ShrinkString.
    pub fn shrink(&self, s: &str, max: i32) -> String {
        if self.width(s) <= max {
            return s.to_string();
        }
        let c: Vec<char> = s.chars().collect();
        let (mut lo, mut hi) = (0, c.len());
        let cut = |n: usize| -> String {
            let a = n.div_ceil(2);
            c[..a].iter().chain(['.', '.', '.'].iter()).chain(c[c.len() - (n - a)..].iter()).collect()
        };
        while lo < hi {
            let m = (lo + hi).div_ceil(2);
            if self.width(&cut(m)) <= max {
                lo = m
            } else {
                hi = m - 1
            }
        }
        cut(lo)
    }
    /// Breaks text into lines between words.
    pub fn wrap(&self, s: &str, w: i32) -> Vec<String> {
        let mut v = vec![String::new()];
        for word in s.split(' ') {
            let l = v.last_mut().expect("never empty");
            let t = if l.is_empty() { word.to_string() } else { format!("{l} {word}") };
            if self.width(&t) > w && !l.is_empty() {
                v.push(word.into());
            } else {
                *l = t;
            }
        }
        v
    }
    pub fn draw(&self, img: &mut Image, x: i32, y: i32, s: &str, color: u32) {
        // Layout uses unscaled metrics everywhere; only the glyphs get more pixels.
        let mut desc = self.desc.clone();
        if img.s != 1.0 {
            desc.set_absolute_size(desc.size() as f64 * img.s as f64);
        }
        let l = layout(&desc, s);
        let (w, h) = l.pixel_size();
        if w <= 0 || h <= 0 {
            return;
        }
        let w = w.min(8192) + 2;
        let Ok(mut surf) = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h) else { return };
        {
            let Ok(cr) = cairo::Context::new(&surf) else { return };
            let f = |sh: u32| ((color >> sh) & 255) as f64 / 255.0;
            cr.set_source_rgb(f(16), f(8), f(0));
            cr.move_to(1.0, 0.0);
            pangocairo::functions::show_layout(&cr, &l);
        }
        let stride = surf.stride() as usize;
        let Ok(data) = surf.data() else { return };
        let px: Vec<u32> = (0..(w * h) as usize)
            .map(|i| {
                let p = i / w as usize * stride + i % w as usize * 4;
                u32::from_ne_bytes(data[p..p + 4].try_into().unwrap())
            })
            .collect();
        img.draw_px(&px, w, img.p(x) - 1, img.p(y));
    }
}
