//! Software image: premultiplied ARGB8888, the same layout as wl_shm and cairo.
//!
//! All coordinates are logical. `s` pixels make up one logical unit, so the same drawing code gives
//! sharp results on HiDPI screens; see [`with_scale`].
use std::cell::Cell;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub w: i32,
    pub h: i32,
    /// pixels per logical unit
    pub s: f32,
    /// pw() * ph() pixels
    pub px: Vec<u32>,
}

impl Default for Image {
    fn default() -> Image {
        Image { w: 1, h: 1, s: 1.0, px: vec![0] }
    }
}

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
}

/// Runs `f` with new images getting `s` pixels per logical unit.
pub fn with_scale<T>(s: f64, f: impl FnOnce() -> T) -> T {
    let old = SCALE.replace(s as f32);
    let r = f();
    SCALE.set(old);
    r
}

pub fn scale_now() -> f32 {
    SCALE.get()
}

pub const BLACK: u32 = 0xff00_0000;
pub const WHITE: u32 = 0xffff_ffff;

pub fn premul(r: u8, g: u8, b: u8, a: u8) -> u32 {
    let m = |c: u8| (c as u32 * a as u32 + 127) / 255;
    (a as u32) << 24 | m(r) << 16 | m(g) << 8 | m(b)
}

/// X colour specs: `rgb:aa/bb/cc`, `#rgb`, `#rrggbb`, `#rrrrggggbbbb` and rgb.txt names.
pub fn color(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Some(r) = s.strip_prefix("rgb:") {
        let mut v = [0u32; 3];
        let mut it = r.split('/');
        for c in &mut v {
            let p = it.next()?;
            if p.is_empty() || p.len() > 4 {
                return None;
            }
            *c = u32::from_str_radix(p, 16).ok()? * 255 / ((1u32 << (4 * p.len())) - 1);
        }
        return Some(BLACK | v[0] << 16 | v[1] << 8 | v[2]);
    }
    let c = pango::Color::parse(s).ok()?;
    let h = |v: u16| (v >> 8) as u32;
    Some(BLACK | h(c.red()) << 16 | h(c.green()) << 8 | h(c.blue()))
}

fn over(d: u32, s: u32) -> u32 {
    let ia = 255 - (s >> 24);
    if ia == 0 {
        return s;
    }
    let f = |sh: u32| (((s >> sh) & 255) + (((d >> sh) & 255) * ia + 127) / 255).min(255) << sh;
    f(24) | f(16) | f(8) | f(0)
}

fn resize(px: &[u32], w: i32, h: i32, nw: i32, nh: i32) -> Vec<u32> {
    if (w, h) == (nw, nh) {
        return px.to_vec();
    }
    let b = ::image::RgbaImage::from_raw(w as u32, h as u32, px.iter().flat_map(|p| p.to_le_bytes()).collect()).unwrap();
    let b = ::image::imageops::resize(&b, nw as u32, nh as u32, ::image::imageops::FilterType::Triangle);
    b.as_raw().chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
}

impl Image {
    pub fn new(w: i32, h: i32, fill: u32) -> Image {
        let mut i = Image { w: w.max(1), h: h.max(1), s: scale_now(), px: vec![] };
        i.px = vec![fill; (i.pw() * i.ph()) as usize];
        i
    }
    /// Logical coordinate to pixel.
    pub fn p(&self, v: i32) -> i32 {
        (v as f32 * self.s).round() as i32
    }
    pub fn pw(&self) -> i32 {
        self.p(self.w).max(1)
    }
    pub fn ph(&self) -> i32 {
        self.p(self.h).max(1)
    }
    pub fn get(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            0
        } else {
            self.px[(self.p(y).min(self.ph() - 1) * self.pw() + self.p(x).min(self.pw() - 1)) as usize]
        }
    }
    fn each(&mut self, x: i32, y: i32, w: i32, h: i32, mut f: impl FnMut(&mut u32)) {
        let (pw, ph) = (self.pw(), self.ph());
        let (x0, x1) = (self.p(x).max(0), self.p(x + w).min(pw));
        for yy in self.p(y).max(0)..self.p(y + h).min(ph) {
            if x0 < x1 {
                self.px[(yy * pw + x0) as usize..(yy * pw + x1) as usize].iter_mut().for_each(&mut f);
            }
        }
    }
    pub fn put(&mut self, x: i32, y: i32, c: u32) {
        self.each(x, y, 1, 1, |p| *p = c);
    }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        self.each(x, y, w, h, |p| *p = c);
    }
    /// The same picture with another number of pixels.
    pub fn rescale(&self, s: f32) -> Image {
        let mut o = Image { w: self.w, h: self.h, s, px: vec![] };
        o.px = resize(&self.px, self.pw(), self.ph(), o.pw(), o.ph());
        o
    }
    /// Draws `src` blended over this image.
    pub fn draw(&mut self, src: &Image, x: i32, y: i32) {
        self.draw_part(src, 0, 0, src.w, src.h, x, y)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw_part(&mut self, src: &Image, sx: i32, sy: i32, w: i32, h: i32, x: i32, y: i32) {
        self.blit(src, sx, sy, w, h, x, y, |d, s| {
            if s >> 24 != 0 {
                *d = over(*d, s)
            }
        })
    }
    /// Copies pixels including transparency, like XCopyArea. Source pixels outside are skipped.
    #[allow(clippy::too_many_arguments)]
    pub fn copy(&mut self, src: &Image, sx: i32, sy: i32, w: i32, h: i32, x: i32, y: i32) {
        self.blit(src, sx, sy, w, h, x, y, |d, s| *d = s)
    }
    #[allow(clippy::too_many_arguments)]
    fn blit(&mut self, src: &Image, sx: i32, sy: i32, w: i32, h: i32, x: i32, y: i32, f: impl Fn(&mut u32, u32)) {
        if src.s != self.s {
            return self.blit(&src.rescale(self.s), sx, sy, w, h, x, y, f);
        }
        // Clip to the source first: after rounding, edges may differ by a pixel and repeat the last one.
        let (cx, cy) = ((-sx).max(0), (-sy).max(0));
        let (sx, sy, x, y) = (sx + cx, sy + cy, x + cx, y + cy);
        let (w, h) = ((w - cx).min(src.w - sx), (h - cy).min(src.h - sy));
        if w <= 0 || h <= 0 {
            return;
        }
        let (pw, ph, spw) = (self.pw(), self.ph(), src.pw());
        let (ox, oy, px, py) = (self.p(x), self.p(y), src.p(sx), src.p(sy));
        let (mx, my) = (src.p(sx + w).min(spw) - 1, src.p(sy + h).min(src.ph()) - 1);
        for yy in oy.max(0)..self.p(y + h).min(ph) {
            let row = (py + yy - oy).min(my) * spw;
            for xx in ox.max(0)..self.p(x + w).min(pw) {
                f(&mut self.px[(yy * pw + xx) as usize], src.px[(row + (px + xx - ox).min(mx)) as usize]);
            }
        }
    }
    /// Blends raw pixels at a pixel position.
    pub fn draw_px(&mut self, px: &[u32], w: i32, x: i32, y: i32) {
        let (pw, ph) = (self.pw(), self.ph());
        for (i, s) in px.iter().enumerate() {
            let (xx, yy) = (x + i as i32 % w, y + i as i32 / w);
            if s >> 24 != 0 && xx >= 0 && yy >= 0 && xx < pw && yy < ph {
                let d = &mut self.px[(yy * pw + xx) as usize];
                *d = over(*d, *s);
            }
        }
    }
    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32) -> Image {
        let mut o = with_scale(self.s as f64, || Image::new(w, h, 0));
        o.copy(self, x, y, w, h, 0, 0);
        o
    }
    /// Adds `d` to (or subtracts it from) every colour channel, like ROperateLine.
    pub fn add(&mut self, x: i32, y: i32, d: i32) {
        self.each(x, y, 1, 1, |c| {
            let f = |sh: u32| ((((*c >> sh) & 255) as i32 + d).clamp(0, 255) as u32) << sh;
            *c = *c & BLACK | f(16) | f(8) | f(0);
        });
    }
    /// Visits a line including both end points.
    pub fn line(x0: i32, y0: i32, x1: i32, y1: i32, mut f: impl FnMut(i32, i32)) {
        let n = (x1 - x0).abs().max((y1 - y0).abs());
        for i in 0..=n {
            let t = |a: i32, b: i32| if n == 0 { a } else { a + ((b - a) * i * 2 + (b - a).signum() * n) / (2 * n) };
            f(t(x0, x1), t(y0, y1));
        }
    }
    pub fn add_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, d: i32) {
        Image::line(x0, y0, x1, y1, |x, y| self.add(x, y, d));
    }
    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: u32) {
        Image::line(x0, y0, x1, y1, |x, y| self.put(x, y, c));
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        self.fill(x, y, w, 1, c);
        self.fill(x, y + h - 1, w, 1, c);
        self.fill(x, y, 1, h, c);
        self.fill(x + w - 1, y, 1, h, c);
    }
    /// Uses the alpha of this image as a stencil for one colour.
    pub fn tint(&self, c: u32) -> Image {
        let mut o = self.clone();
        for p in &mut o.px {
            *p = if *p >> 24 > 127 { c } else { 0 };
        }
        o
    }
    pub fn lighten(&mut self, d: i32) {
        for y in 0..self.h {
            for x in 0..self.w {
                self.add(x, y, d);
            }
        }
    }
    /// Resizes to a logical size at the current scale.
    pub fn scale(&self, w: i32, h: i32) -> Image {
        let mut o = Image { w: w.max(1), h: h.max(1), s: scale_now(), px: vec![] };
        if (o.w, o.h) == (self.w, self.h) && o.s == self.s {
            return self.clone();
        }
        o.px = resize(&self.px, self.pw(), self.ph(), o.pw(), o.ph());
        o
    }
    /// Shrinks (never enlarges) to fit into a square.
    pub fn fit(&self, size: i32) -> Image {
        if self.w <= size && self.h <= size {
            return self.clone();
        }
        let f = size as f32 / self.w.max(self.h) as f32;
        self.scale((self.w as f32 * f).round() as i32, (self.h as f32 * f).round() as i32)
    }
    pub fn bytes(&self) -> Vec<u8> {
        self.px.iter().flat_map(|p| p.to_le_bytes()).collect()
    }

    pub fn from_rgba(w: u32, h: u32, rgba: &[u8]) -> Image {
        Image { w: w as i32, h: h as i32, s: 1.0, px: rgba.chunks_exact(4).map(|c| premul(c[0], c[1], c[2], c[3])).collect() }
    }

    pub fn load(path: &Path, size: i32) -> Option<Image> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "xpm" => Image::from_xpm(&String::from_utf8_lossy(&std::fs::read(path).ok()?)),
            "svg" | "svgz" => {
                let t = resvg::usvg::Tree::from_data(&std::fs::read(path).ok()?, &Default::default()).ok()?;
                let mut o = Image { w: size, h: size, s: scale_now(), px: vec![] };
                let n = o.pw() as u32;
                let f = n as f32 / t.size().width().max(t.size().height());
                let mut pm = resvg::tiny_skia::Pixmap::new(n, n)?;
                resvg::render(&t, resvg::tiny_skia::Transform::from_scale(f, f), &mut pm.as_mut());
                o.px = pm.data().chunks_exact(4).map(|c| u32::from_be_bytes([c[3], c[0], c[1], c[2]])).collect();
                Some(o)
            }
            _ => {
                let i = ::image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?.to_rgba8();
                Some(Image::from_rgba(i.width(), i.height(), i.as_raw()))
            }
        }
    }

    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.png()?).map_err(|e| e.to_string())
    }
    /// The picture as a PNG file, without transparency.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let rgba: Vec<u8> = self.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        let mut o = std::io::Cursor::new(vec![]);
        ::image::write_buffer_with_format(&mut o, &rgba, self.pw() as u32, self.ph() as u32, ::image::ColorType::Rgba8, ::image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok(o.into_inner())
    }

    /// Parses the C source form of an XPM.
    pub fn from_xpm(src: &str) -> Option<Image> {
        let mut strs: Vec<Vec<u8>> = vec![];
        let b = src.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i..].starts_with(b"/*") {
                i += 2;
                while i < b.len() && !b[i..].starts_with(b"*/") {
                    i += 1;
                }
                i += 2;
            } else if b[i] == b'"' {
                i += 1;
                let mut s = vec![];
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    s.push(*b.get(i)?);
                    i += 1;
                }
                strs.push(s);
                i += 1;
            } else {
                i += 1;
            }
        }
        let head = String::from_utf8_lossy(strs.first()?).into_owned();
        let v: Vec<usize> = head.split_whitespace().take(4).map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let [w, h, n, cpp] = v[..] else { return None };
        if w == 0 || h == 0 || cpp == 0 || w > 8192 || h > 8192 {
            return None;
        }
        let mut pal = std::collections::HashMap::new();
        for s in strs.get(1..1 + n)? {
            let key = s.get(..cpp)?.to_vec();
            let def = String::from_utf8_lossy(&s[cpp..]).replace('\t', " ");
            // The definition is a list of "<visual> <colour>" pairs; "c" is the colour visual.
            let w: Vec<&str> = def.split_whitespace().collect();
            let at = w.iter().position(|x| *x == "c").or_else(|| w.iter().position(|x| matches!(*x, "g" | "g4" | "m")))?;
            let end = w[at + 1..].iter().position(|x| matches!(*x, "m" | "g" | "g4" | "s")).map_or(w.len(), |e| at + 1 + e);
            let name = w[at + 1..end].join(" ");
            pal.insert(key, if name.eq_ignore_ascii_case("none") { 0 } else { color(&name).unwrap_or(BLACK) });
        }
        let mut px = Vec::with_capacity(w * h);
        for s in strs.get(1 + n..1 + n + h)? {
            for c in s.chunks_exact(cpp).take(w) {
                px.push(*pal.get(c)?);
            }
            let want = (px.len().div_ceil(w)) * w;
            px.resize(want, 0);
        }
        px.resize(w * h, 0);
        Some(Image { w: w as i32, h: h as i32, s: 1.0, px })
    }

    /// Clears every pixel whose bit is unset in an XBM mask (C source form).
    pub fn mask_xbm(&mut self, src: &str) {
        let dim = |k: &str| src.lines().find(|l| l.contains(k)).and_then(|l| l.split_whitespace().last()?.parse::<i32>().ok());
        let (Some(w), Some(h)) = (dim("_width"), dim("_height")) else { return };
        let Some(body) = src.split('{').nth(1) else { return };
        let bits: Vec<u8> = body.split(|c: char| c == ',' || c == '}' || c.is_whitespace()).filter_map(|t| u8::from_str_radix(t.strip_prefix("0x")?, 16).ok()).collect();
        let stride = (w + 7) / 8;
        for y in 0..self.h {
            for x in 0..self.w {
                let on = x < w && y < h && bits.get((y * stride + x / 8) as usize).is_some_and(|b| b >> (x % 8) & 1 == 1);
                if !on {
                    self.put(x, y, 0);
                }
            }
        }
    }

    /// 1-bit XBM rows (least significant bit first) drawn in one colour.
    pub fn from_bits(w: i32, h: i32, bits: &[u8], c: u32) -> Image {
        let mut o = Image::new(w, h, 0);
        let stride = (w + 7) / 8;
        for y in 0..h {
            for x in 0..w {
                if bits[(y * stride + x / 8) as usize] >> (x % 8) & 1 == 1 {
                    o.put(x, y, c);
                }
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors() {
        assert_eq!(color("rgb:a/b/c"), Some(0xffaabbcc));
        assert_eq!(color("rgb:a6/a6/b6"), Some(0xffa6a6b6));
        assert_eq!(color("gray40"), Some(0xff666666));
        assert_eq!(color("pink4"), Some(0xff8b636c));
        assert_eq!(color("nope"), None);
    }
    #[test]
    fn scaled_drawing() {
        // Neighbouring rectangles must neither overlap nor leave gaps at fractional scales.
        for s in [1.0, 1.25, 1.5, 1.75, 2.0] {
            with_scale(s, || {
                let mut i = Image::new(7, 3, 0);
                (0..7).for_each(|x| i.add_line(x, 0, x, 2, 10));
                (0..7).for_each(|x| i.fill(x, 0, 1, 3, BLACK + x as u32));
                assert_eq!(i.px.len(), ((7.0 * s as f32).round() * (3.0 * s as f32).round()) as usize);
                assert!(i.px.iter().all(|p| *p >= BLACK));
                assert_eq!((i.get(0, 0), i.get(6, 2)), (BLACK, BLACK + 6));
                let mut o = Image::new(20, 5, 0);
                o.copy(&i, 2, 0, 3, 3, 4, 1);
                assert_eq!((o.get(3, 1), o.get(4, 1), o.get(6, 3), o.get(7, 1)), (0, BLACK + 2, BLACK + 4, 0));
            });
        }
    }
    #[test]
    fn all_shipped_xpms_load() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/Icons");
        for f in std::fs::read_dir(root).unwrap() {
            let f = f.unwrap().path();
            if f.extension().is_some_and(|e| e == "xpm" || e == "png") {
                assert!(Image::load(&f, 64).is_some(), "{f:?}");
            }
        }
    }
}
