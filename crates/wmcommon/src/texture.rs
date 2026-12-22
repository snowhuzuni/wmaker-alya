//! Window Maker textures and bevels, following wrlib and src/texture.c.
use crate::image::{color, Image, BLACK};
use crate::Pl;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dir {
    H,
    V,
    D,
}

#[derive(Debug, Clone)]
pub enum Texture {
    Solid(u32),
    Gradient(Dir, Vec<u32>),
    Interwoven([u32; 2], i32, [u32; 2], i32),
    /// t/s/c/m/f pixmap: mode, file, background colour
    Pixmap(char, String, u32),
    /// Tiled image with a gradient blended over it at the given opacity.
    Textured(Dir, String, u8, [u32; 2]),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Relief {
    Flat,
    Raised,
    Icon,
    MenuEntry,
    Sunken,
}

fn mix(a: u32, b: u32, n: i64, d: i64) -> u32 {
    let d = d.max(1);
    let f = |sh: u32| {
        let (x, y) = (((a >> sh) & 255) as i64, ((b >> sh) & 255) as i64);
        ((x + (y - x) * n / d) as u32) << sh
    };
    BLACK | f(16) | f(8) | f(0)
}

fn ramp(c: &[u32], i: i32, n: i32) -> u32 {
    if c.len() == 1 || n <= 1 {
        return c[0];
    }
    let (seg, n1) = (c.len() as i64 - 1, (n - 1) as i64);
    let p = i.clamp(0, n - 1) as i64 * seg;
    let k = (p / n1).min(seg - 1);
    mix(c[k as usize], c[k as usize + 1], p - k * n1, n1)
}

fn gradient(w: i32, h: i32, d: Dir, c: &[u32]) -> Image {
    let mut o = Image::new(w, h, BLACK);
    let (w, h) = (o.pw(), o.ph());
    let n = match d {
        Dir::H => w,
        Dir::V => h,
        Dir::D => w + h - 1,
    };
    let ramp: Vec<u32> = (0..n).map(|i| ramp(c, i, n)).collect();
    for y in 0..h {
        for x in 0..w {
            let i = match d {
                Dir::H => x,
                Dir::V => y,
                // wrlib stretches the diagonal over width and height separately.
                Dir::D => ((x as i64 * n as i64 / w as i64 + y as i64 * n as i64 / h as i64) / 2) as i32,
            };
            o.px[(y * w + x) as usize] = ramp[i.clamp(0, n - 1) as usize];
        }
    }
    o
}

impl Texture {
    pub fn parse(p: &Pl) -> Option<Texture> {
        let a: Vec<&str> = p.arr()?.iter().map(|e| e.str().unwrap_or("")).collect();
        let kind = a.first()?.to_ascii_lowercase();
        let dir = |c: char| match c {
            'h' => Dir::H,
            'v' => Dir::V,
            _ => Dir::D,
        };
        Some(match kind.as_str() {
            "solid" => Texture::Solid(color(a.get(1)?)?),
            "hgradient" | "vgradient" | "dgradient" => Texture::Gradient(dir(kind.chars().next()?), vec![color(a.get(1)?)?, color(a.get(2)?)?]),
            "mhgradient" | "mvgradient" | "mdgradient" => {
                // The first colour is only the fallback for solid drawing.
                let c: Vec<u32> = a.get(2..)?.iter().filter_map(|s| color(s)).collect();
                if c.is_empty() {
                    return None;
                }
                Texture::Gradient(dir(kind.chars().nth(1)?), c)
            }
            "igradient" => Texture::Interwoven(
                [color(a.get(1)?)?, color(a.get(2)?)?],
                a.get(3)?.trim().parse().ok().filter(|n| *n > 0)?,
                [color(a.get(4)?)?, color(a.get(5)?)?],
                a.get(6)?.trim().parse().ok().filter(|n| *n > 0)?,
            ),
            "thgradient" | "tvgradient" | "tdgradient" => Texture::Textured(
                dir(kind.chars().nth(1)?),
                a.get(1)?.to_string(),
                a.get(2)?.trim().parse::<i32>().ok()?.clamp(0, 255) as u8,
                [color(a.get(3)?)?, color(a.get(4)?)?],
            ),
            k if k.ends_with("pixmap") => Texture::Pixmap(k.chars().next()?, a.get(1)?.to_string(), a.get(2).and_then(|c| color(c)).unwrap_or(BLACK)),
            _ => return None,
        })
    }

    /// Like wTextureRenderImage. `find` loads image files from the pixmap path.
    pub fn render(&self, w: i32, h: i32, relief: Relief, find: &dyn Fn(&str) -> Option<Image>) -> Image {
        let (w, h) = (w.max(1), h.max(1));
        let mut o = match self {
            Texture::Solid(c) => Image::new(w, h, *c),
            Texture::Gradient(d, c) => gradient(w, h, *d, c),
            Texture::Interwoven(c1, t1, c2, t2) => {
                let mut o = Image::new(w, h, BLACK);
                for y in 0..h {
                    let c = if y % (t1 + t2) < *t1 { c1 } else { c2 };
                    o.fill(0, y, w, 1, ramp(c, y, h));
                }
                o
            }
            Texture::Pixmap(mode, file, bg) => {
                let mut o = Image::new(w, h, *bg);
                if let Some(i) = find(file) {
                    match mode {
                        't' => tile(&mut o, &i),
                        'c' => o.draw(&i, (w - i.w) / 2, (h - i.h) / 2),
                        'm' | 'f' => {
                            let (fx, fy) = (w as f32 / i.w as f32, h as f32 / i.h as f32);
                            let f = if *mode == 'm' { fx.min(fy) } else { fx.max(fy) };
                            let s = i.scale((i.w as f32 * f).round() as i32, (i.h as f32 * f).round() as i32);
                            o.draw(&s, (w - s.w) / 2, (h - s.h) / 2);
                        }
                        _ => o.draw(&i.scale(w, h), 0, 0),
                    }
                }
                o
            }
            Texture::Textured(d, file, op, c) => {
                let g = gradient(w, h, *d, c);
                let mut o = Image::new(w, h, BLACK);
                match find(file) {
                    Some(i) => {
                        tile(&mut o, &i);
                        for (a, b) in o.px.iter_mut().zip(&g.px) {
                            *a = mix(*a, *b, *op as i64, 255);
                        }
                        o
                    }
                    None => g,
                }
            }
        };
        bevel(&mut o, relief);
        o
    }
}

fn tile(o: &mut Image, i: &Image) {
    let i = &i.rescale(o.s);
    let mut y = 0;
    while y < o.h {
        let mut x = 0;
        while x < o.w {
            o.draw(i, x, y);
            x += i.w;
        }
        y += i.h;
    }
}

pub fn bevel(o: &mut Image, r: Relief) {
    let (w, h) = (o.w, o.h);
    if w < 3 || h < 3 {
        return;
    }
    match r {
        Relief::Flat => {}
        Relief::Raised | Relief::Icon => {
            o.add_line(0, 0, w - 1, 0, 80);
            o.add_line(0, 1, 0, h - 1, 80);
            if r == Relief::Icon && w > 3 && h > 3 {
                o.add_line(1, 1, w - 3, 1, 80);
                o.add_line(1, 2, 1, h - 3, 80);
            }
            o.add_line(0, h - 2, w - 3, h - 2, -40);
            o.draw_line(0, h - 1, w - 1, h - 1, BLACK);
            o.add_line(w - 2, 0, w - 2, h - 2, -40);
            o.draw_line(w - 1, 0, w - 1, h - 2, BLACK);
        }
        Relief::MenuEntry => {
            o.add_line(1, 0, w - 2, 0, 80);
            o.add_line(0, 0, 0, h - 1, 80);
            o.add_line(w - 1, 0, w - 1, h - 1, -40);
            o.add_line(1, h - 2, w - 2, h - 2, -40);
            o.draw_line(0, h - 1, w - 1, h - 1, BLACK);
        }
        Relief::Sunken => {
            o.add_line(0, 0, w - 1, 0, -40);
            o.add_line(0, 1, 0, h - 1, -40);
            o.add_line(0, h - 1, w - 1, h - 1, 80);
            o.add_line(w - 1, 0, w - 1, h - 2, 80);
        }
    }
}
