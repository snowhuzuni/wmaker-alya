//! Screen savers, drawn pixel by pixel: a starfield, a starry night over a town, pipes, the LED clock and the green rain of the Matrix. Each step says what changed.
use crate::image::{with_scale, BLACK};
use crate::{led, text::Font, Image};

/// Name in the settings, German, English
pub const KINDS: [(&str, &str, &str); 5] = [
    ("Stars", "Sternenfeld", "Starfield"),
    ("Pipes", "Röhren", "Pipes"),
    ("Clock", "LED-Uhr", "LED clock"),
    ("Night", "Sternennacht", "Starry night"),
    ("Matrix", "Matrix", "Matrix"),
];
/// Time between two steps in milliseconds
pub const PACE: u64 = 33;

pub type Area = (i32, i32, i32, i32);
type V3 = [f32; 3];

pub struct Saver {
    pub w: i32,
    pub h: i32,
    /// 0xffrrggbb
    pub px: Vec<u32>,
    rnd: u64,
    art: Art,
}

enum Art {
    Stars(Vec<Star>),
    Pipes(Box<Pipes>),
    Night(Night),
    Rain(Rain),
    Clock { pic: Image, shown: led::Time, font: Font, at: (i32, i32), dir: (i32, i32), odd: bool },
}

/// Signs that fall in columns. The signs stay where they are; a white head runs down, lights them and they fade behind it.
struct Rain {
    /// size of a sign, and all of them in that size, one byte per pixel
    cell: (i32, i32),
    signs: Vec<u8>,
    rows: usize,
    /// column by column
    cells: Vec<Sign>,
    drops: Vec<Drop>,
    odd: bool,
}

#[derive(Clone, Copy, Default)]
struct Sign {
    which: u8,
    /// from 1 down to 0, and what it loses each time
    light: f32,
    fade: f32,
    /// sign and shade on the screen
    shown: (u8, u8),
}

struct Drop {
    /// row of the head; above the screen it is still waiting
    y: f32,
    speed: f32,
    fade: f32,
    bright: f32,
}

/// Half-width katakana, digits and marks, mirrored as in the film: 34 x 42 pixels each. Drawn from Noto Sans CJK (OFL), so that
/// no Japanese font has to be installed.
const SIGNS: &[u8] = include_bytes!("matrix.bin");
const SIGN: (i32, i32) = (34, 42);
/// Shades of green; the head has one of its own.
const HEAD: u8 = 32;

/// After the Windows screen saver "Starry Night" (version 6), with its numbers: windows light up and stars come out dot by
/// dot, dark drops wipe some of them away again, a red light flashes on the highest roof, and now and then a star falls.
struct Night {
    houses: Vec<House>,
    /// milliseconds that are due
    time: u64,
    /// the light on the roof: where, is it on, since when
    lamp: ((i32, i32), bool, u64),
    /// milliseconds until the next star falls
    wait: u64,
    fall: Option<Fall>,
}

/// Measured in squares of 8 pixels, later ones stand in front.
struct House {
    windows: usize,
    high: i32,
    wide: i32,
    x: i32,
}

struct Fall {
    from: (f32, f32),
    /// pixels per millisecond
    speed: (f32, f32),
    age: u64,
    life: u64,
    /// the part of the way that is lit, with its width
    on: Option<((f32, f32), (f32, f32), i32)>,
}

/// Which dots of a square are lit, a byte per row with the left one first
const WINDOWS: [[u8; 8]; 6] = [
    [0x09, 0x09, 0x09, 0x09, 0, 0, 0, 0],
    [0xcc, 0xcc, 0, 0, 0, 0, 0, 0],
    [0x80, 0x80, 0, 0, 0x80, 0x80, 0, 0],
    [0x54, 0, 0, 0, 0, 0, 0, 0],
    [0x88, 0x88, 0, 0x88, 0x88, 0, 0, 0],
    [0x6c, 0x6c, 0, 0, 0, 0, 0, 0],
];
const TICK: u64 = 50;

impl Night {
    /// The house one sees there
    fn house(&self, x: i32, y: i32, h: i32) -> Option<&House> {
        self.houses.iter().rev().find(|b| x >= b.x && x < b.x + b.wide * 8 && y >= h - b.high * 8)
    }
}

struct Star {
    x: f32,
    y: f32,
    /// distance, 1 is the farthest
    z: f32,
    /// what it covers at the moment
    on: Area,
}

const COLORS: [V3; 8] =
    [[0.75, 0.75, 0.8], [0.8, 0.25, 0.2], [0.25, 0.65, 0.3], [0.25, 0.4, 0.85], [0.85, 0.7, 0.25], [0.6, 0.3, 0.7], [0.2, 0.65, 0.7], [0.85, 0.5, 0.2]];
const DIRS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
const GRID: [i32; 3] = [20, 12, 9];
/// edge of the squares in which the picture goes away
const TILE: i32 = 24;

struct Pipe {
    at: [i32; 3],
    dir: usize,
    /// how far on the way to the next place, 0 to 1
    done: f32,
    color: V3,
}

struct Pipes {
    /// nearness of what was drawn, per pixel
    depth: Vec<f32>,
    used: Vec<bool>,
    live: Vec<Pipe>,
    /// pipes begun so far
    count: usize,
    /// rows of the rotation
    view: [V3; 3],
    /// steps until the picture goes away, then the squares that are left
    rest: u32,
    tiles: Vec<(i32, i32)>,
}

impl Pipes {
    fn cell(at: [i32; 3]) -> Option<usize> {
        (0..3).all(|i| (0..GRID[i]).contains(&at[i])).then(|| ((at[2] * GRID[1] + at[1]) * GRID[0] + at[0]) as usize)
    }
    fn free(&self, at: [i32; 3]) -> bool {
        Pipes::cell(at).is_some_and(|c| !self.used[c])
    }
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Saver {
    /// `kind` is a name from KINDS, anything else gives the first one.
    pub fn new(kind: &str, w: i32, h: i32, seed: u64, font: &Font) -> Saver {
        let (w, h) = (w.max(16), h.max(16));
        let mut s = Saver { w, h, px: vec![BLACK; (w * h) as usize], rnd: seed | 1, art: Art::Stars(vec![]) };
        if kind.eq_ignore_ascii_case("pipes") {
            s.new_pipes();
        } else if kind.eq_ignore_ascii_case("clock") {
            let at = ((s.rand() * w as f32 * 0.4) as i32, (s.rand() * h as f32 * 0.6) as i32);
            s.art = Art::Clock { pic: Image::new(1, 1, 0), shown: led::Time::default(), font: font.clone(), at, dir: (1, 1), odd: false };
        } else if kind.eq_ignore_ascii_case("night") {
            s.new_night();
        } else if kind.eq_ignore_ascii_case("matrix") {
            s.new_rain();
        } else {
            let v = (0..(w / 5).clamp(40, 360)).map(|_| Star { x: s.rand() * 2.0 - 1.0, y: s.rand() * 2.0 - 1.0, z: s.rand().max(0.02), on: (0, 0, 0, 0) }).collect();
            s.art = Art::Stars(v);
        }
        s
    }

    /// xorshift, from 0 to just below 1
    fn rand(&mut self) -> f32 {
        self.rnd ^= self.rnd << 13;
        self.rnd ^= self.rnd >> 7;
        self.rnd ^= self.rnd << 17;
        (self.rnd >> 41) as f32 / (1u64 << 23) as f32
    }

    /// Draws the next picture and returns the areas that changed.
    pub fn step(&mut self) -> Vec<Area> {
        let mut art = std::mem::replace(&mut self.art, Art::Stars(vec![]));
        let v = match &mut art {
            Art::Stars(s) => self.stars(s),
            Art::Pipes(p) => match self.pipes(p) {
                Some(v) => v,
                None => {
                    self.new_pipes();
                    return vec![];
                }
            },
            Art::Night(n) => self.night(n),
            Art::Rain(r) => self.rain(r),
            Art::Clock { pic, shown, font, at, dir, odd } => {
                *odd = !*odd;
                let now = led::Time::now();
                let (pw, ph) = (pic.pw(), pic.ph());
                let mut v = vec![];
                if *odd || now != *shown {
                    self.fill((at.0, at.1, pw, ph), BLACK);
                    v.push((at.0, at.1, pw, ph));
                    if now != *shown {
                        *shown = now;
                        let k = (self.w as f64 * 0.42 / 440.0).clamp(0.3, 4.0);
                        *pic = with_scale(k, || {
                            let mut o = Image::new(440, 78, 0xff000000);
                            led::clock(&mut o, 0, 0, 440, 78, &now, font);
                            o
                        });
                    }
                    let (pw, ph) = (pic.pw(), pic.ph());
                    let (mx, my) = ((self.w - pw).max(0), (self.h - ph).max(0));
                    *at = (at.0 + dir.0, at.1 + dir.1);
                    if at.0 <= 0 || at.0 >= mx {
                        dir.0 = if at.0 <= 0 { 1 } else { -1 };
                    }
                    if at.1 <= 0 || at.1 >= my {
                        dir.1 = if at.1 <= 0 { 1 } else { -1 };
                    }
                    *at = (at.0.clamp(0, mx), at.1.clamp(0, my));
                    for (i, p) in pic.px.iter().enumerate() {
                        self.put(at.0 + i as i32 % pw, at.1 + i as i32 / pw, *p | BLACK);
                    }
                    v.push((at.0, at.1, pw, ph));
                }
                v
            }
        };
        self.art = art;
        v.into_iter().filter_map(|a| self.clip(a)).collect()
    }

    fn clip(&self, (x, y, w, h): Area) -> Option<Area> {
        let (x0, y0, x1, y1) = (x.max(0), y.max(0), (x + w).min(self.w), (y + h).min(self.h));
        (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
    }
    fn put(&mut self, x: i32, y: i32, c: u32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = c;
        }
    }
    fn fill(&mut self, a: Area, c: u32) {
        if let Some((x, y, w, h)) = self.clip(a) {
            for r in y..y + h {
                let i = (r * self.w + x) as usize;
                self.px[i..i + w as usize].fill(c);
            }
        }
    }

    fn stars(&mut self, v: &mut [Star]) -> Vec<Area> {
        let mut out: Vec<Area> = v.iter().filter(|s| s.on.2 > 0).map(|s| s.on).collect();
        for a in &out {
            self.fill(*a, BLACK);
        }
        let (cx, cy) = (self.w as f32 / 2.0, self.h as f32 / 2.0);
        for s in v {
            s.z -= 0.0045;
            let (sx, sy) = (cx + s.x * cx * 0.25 / s.z, cy + s.y * cx * 0.25 / s.z);
            if s.z <= 0.01 || sx < -4.0 || sy < -4.0 || sx > self.w as f32 + 4.0 || sy > self.h as f32 + 4.0 {
                *s = Star { x: self.rand() * 2.0 - 1.0, y: self.rand() * 2.0 - 1.0, z: 1.0, on: (0, 0, 0, 0) };
                continue;
            }
            let near = (1.0 - s.z).clamp(0.0, 1.0);
            let r = 0.4 + near * near * (self.h as f32 / 420.0).clamp(0.6, 3.5);
            s.on = (sx as i32 - r as i32 - 1, sy as i32 - r as i32 - 1, 2 * r as i32 + 3, 2 * r as i32 + 3);
            for y in s.on.1..s.on.1 + s.on.3 {
                for x in s.on.0..s.on.0 + s.on.2 {
                    let d = (x as f32 + 0.5 - sx).hypot(y as f32 + 0.5 - sy);
                    let b = ((r + 0.5 - d).clamp(0.0, 1.0) * (0.15 + near * 0.95).min(1.0) * 255.0) as u32;
                    if b > 0 && x >= 0 && y >= 0 && x < self.w && y < self.h {
                        let i = (y * self.w + x) as usize;
                        let g = b.max(self.px[i] & 255);
                        self.px[i] = BLACK | g << 16 | g << 8 | g;
                    }
                }
            }
            out.push(s.on);
        }
        out
    }

    fn below(&mut self, n: i32) -> i32 {
        (self.rand() * n as f32) as i32
    }

    /// A round dot, as a wide pen leaves it
    fn blot(&mut self, x: i32, y: i32, d: i32, c: u32) -> Area {
        let a = (x - d / 2, y - d / 2, d, d);
        for py in a.1..a.1 + d {
            for px in a.0..a.0 + d {
                let (dx, dy) = (2 * (px - a.0) + 1 - d, 2 * (py - a.1) + 1 - d);
                if dx * dx + dy * dy <= d * d {
                    self.put(px, py, c);
                }
            }
        }
        a
    }

    fn stroke(&mut self, a: (f32, f32), b: (f32, f32), d: i32, c: u32, out: &mut Vec<Area>) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0) as i32;
        for i in 0..=n {
            let f = i as f32 / n as f32;
            out.push(self.blot((a.0 + (b.0 - a.0) * f) as i32, (a.1 + (b.1 - a.1) * f) as i32, d, c));
        }
    }

    fn new_rain(&mut self) {
        let ch = (self.h / 48).max(9);
        let cw = (ch * SIGN.0 + SIGN.1 / 2) / SIGN.1;
        let n = SIGNS.len() / (SIGN.0 * SIGN.1) as usize;
        let mut signs = Vec::with_capacity(n * (cw * ch) as usize);
        for one in SIGNS.chunks_exact((SIGN.0 * SIGN.1) as usize) {
            for y in 0..ch {
                for x in 0..cw {
                    // mean of the pixels that fall into this one
                    let (x0, y0) = (x * SIGN.0 / cw, y * SIGN.1 / ch);
                    let (x1, y1) = (((x + 1) * SIGN.0 / cw).max(x0 + 1), ((y + 1) * SIGN.1 / ch).max(y0 + 1));
                    let sum: u32 = (y0..y1).flat_map(|v| (x0..x1).map(move |u| one[(v * SIGN.0 + u) as usize] as u32)).sum();
                    signs.push((sum / ((x1 - x0) * (y1 - y0)) as u32) as u8);
                }
            }
        }
        let (cols, rows) = ((self.w / cw + 1) as usize, (self.h / ch + 1) as usize);
        let cells = (0..cols * rows).map(|_| Sign { which: self.below(n as i32) as u8, ..Default::default() }).collect();
        let drops = (0..cols).map(|_| self.drop(rows, 1.2)).collect();
        self.art = Art::Rain(Rain { cell: (cw, ch), signs, rows, cells, drops, odd: false });
    }

    /// A new drop, up to `wait` screens above the edge
    fn drop(&mut self, rows: usize, wait: f32) -> Drop {
        let speed = 0.25 + self.rand() * 0.65;
        let long = 8.0 + self.rand() * rows as f32 * 0.7;
        Drop { y: -self.rand() * wait * rows as f32, speed, fade: speed / long, bright: 0.5 + self.rand() * 0.5 }
    }

    fn rain(&mut self, r: &mut Rain) -> Vec<Area> {
        let (cw, ch) = r.cell;
        let size = (cw * ch) as usize;
        let n = (r.signs.len() / size) as i32;
        let mut out = vec![];
        r.odd = !r.odd;
        // Every other column in turn: half the work, and the film is not smooth either.
        for c in (r.odd as usize..r.drops.len()).step_by(2) {
            let d = &mut r.drops[c];
            let from = d.y.floor() as i32;
            d.y += d.speed;
            let head = d.y.floor() as i32;
            let (fade, bright) = (d.fade, d.bright);
            if head > r.rows as i32 {
                *d = self.drop(r.rows, 0.5);
            }
            let mut span: Option<(i32, i32)> = None;
            for y in 0..r.rows {
                let row = y as i32;
                let s = &mut r.cells[c * r.rows + y];
                s.light = (s.light - s.fade).max(0.0);
                if row > from && row <= head {
                    (s.light, s.fade, s.which) = (bright, fade, self.below(n) as u8);
                } else if s.light > 0.0 && self.rand() < 0.012 {
                    s.which = self.below(n) as u8;
                }
                let shade = if row == head { HEAD } else { (s.light.powf(1.4) * (HEAD - 1) as f32).ceil() as u8 };
                if (shade, if shade > 0 { s.which } else { 0 }) == (s.shown.1, s.shown.0) {
                    continue;
                }
                s.shown = (if shade > 0 { s.which } else { 0 }, shade);
                let g = &r.signs[s.which as usize * size..][..size];
                let full = if shade == HEAD { [205, 255, 220] } else { [20, 235, 85].map(|v| v * shade as u32 / (HEAD - 1) as u32) };
                let (x0, y0) = (c as i32 * cw, row * ch);
                for (i, a) in g.iter().enumerate() {
                    let p = full.map(|v| v * *a as u32 / 255);
                    self.put(x0 + i as i32 % cw, y0 + i as i32 / cw, BLACK | p[0] << 16 | p[1] << 8 | p[2]);
                }
                span = Some((span.map_or(row, |s| s.0), row));
            }
            // one area per column, as the graphics card gets each one on its own
            if let Some((a, b)) = span {
                out.push((c as i32 * cw, a * ch, cw, (b - a + 1) * ch));
            }
        }
        out
    }

    fn new_night(&mut self) {
        let most = (self.h * 35 / 800) as f32;
        let mut houses = vec![];
        for _ in 0..100 {
            let (windows, r) = (self.below(6) as usize, self.rand());
            houses.push(House { windows, high: (r * r * most) as i32 + 1, wide: 5 + self.below(13), x: self.below(self.w) });
        }
        let top = houses.iter().rev().max_by_key(|b| b.high).map_or((0, 0), |b| (b.x + b.wide * 4, self.h - b.high * 8));
        let wait = (self.rand() * 25_000.0) as u64;
        self.art = Art::Night(Night { houses, time: 0, lamp: (top, false, 0), wait, fall: None });
    }

    fn night(&mut self, n: &mut Night) -> Vec<Area> {
        let mut out = vec![];
        n.time += PACE;
        if n.time < TICK {
            return out;
        }
        n.time -= TICK;
        let (w, h) = (self.w, self.h);
        // Stars, more of them towards the top. A place behind a house does not count.
        for _ in 0..12 {
            for _ in 0..50 {
                let (x, r) = (self.below(w), self.rand());
                let y = (r * r * h as f32) as i32;
                if n.house(x, y, h).is_none() {
                    let c = [180, 180, 256].map(|m| self.below(m) as u32);
                    self.put(x, y, BLACK | c[0] << 16 | c[1] << 8 | c[2]);
                    out.push((x, y, 1, 1));
                    break;
                }
            }
        }
        let roof = n.lamp.0 .1;
        for _ in 0..15 {
            for _ in 0..200 {
                let (x, y) = (self.below(w), roof + self.below(h - roof));
                if n.house(x, y, h).is_some_and(|b| WINDOWS[b.windows][(y & 7) as usize] & (0x80 >> ((x - b.x) & 7)) != 0) {
                    self.put(x, y, 0xfff8f103);
                    out.push((x, y, 1, 1));
                    break;
                }
            }
        }
        for _ in 0..15 {
            let (x, y, d) = (self.below(w), self.below(h), 2 + self.below(14));
            out.push(self.blot(x, y, d, BLACK));
        }
        self.falling(n, &mut out);
        let (at, on, since) = &mut n.lamp;
        *since += TICK;
        let turn = *since >= 1700;
        if turn {
            *since -= 1700;
            *on = !*on;
        }
        if *on || turn {
            out.push(self.blot(at.0, at.1, 7, if *on { 0xffbe0000 } else { BLACK }));
        }
        out
    }

    fn falling(&mut self, n: &mut Night, out: &mut Vec<Area>) {
        let Some(mut f) = n.fall.take() else {
            n.wait = n.wait.saturating_sub(TICK);
            if n.wait == 0 {
                let (x, r) = (self.below(self.w), self.rand());
                let from = (x as f32, r * r * (self.h - self.h * 35 / 800) as f32);
                let speed = (self.rand() * 6.0 - 3.0, 0.1 + self.rand() * 0.9);
                n.fall = Some(Fall { from, speed, age: 0, life: 1 + self.below(1000) as u64, on: None });
            }
            return;
        };
        if let Some((a, b, d)) = f.on.take() {
            self.stroke(a, b, d + 1, BLACK, out);
        }
        if f.age < f.life {
            let at = |t: u64| (f.from.0 + f.speed.0 * t as f32, f.from.1 + f.speed.1 * t as f32);
            let (a, b, d) = (at(f.age), at(f.age + TICK), (f.age * 4 / f.life).max(1) as i32);
            // It goes out behind the houses.
            if n.house(b.0 as i32, b.1 as i32, self.h).is_none() {
                self.stroke(a, b, d, 0xff640000, out);
                f.on = Some((a, b, d));
                f.age += TICK;
                n.fall = Some(f);
                return;
            }
        }
        n.wait = (self.rand() * 25_000.0) as u64;
    }

    fn new_pipes(&mut self) {
        let n = (self.w * self.h) as usize;
        // Seen a little from the side and from above, each time differently
        let (a, b) = ((self.rand() - 0.5) * 1.1, (self.rand() - 0.5) * 0.7);
        let (sa, ca, sb, cb) = (a.sin(), a.cos(), b.sin(), b.cos());
        let view = [[ca, 0.0, sa], [sa * sb, cb, -ca * sb], [-sa * cb, sb, ca * cb]];
        self.art = Art::Pipes(Box::new(Pipes {
            depth: vec![0.0; n],
            used: vec![false; (GRID[0] * GRID[1] * GRID[2]) as usize],
            live: vec![],
            count: 0,
            view,
            rest: 60,
            tiles: vec![],
        }));
    }

    /// None when the picture has gone and a new one is due.
    fn pipes(&mut self, p: &mut Pipes) -> Option<Vec<Area>> {
        let mut out = vec![];
        if p.live.is_empty() && p.count > 0 {
            // Everything is built. After a while it goes away square by square.
            if p.rest > 0 {
                p.rest -= 1;
                if p.rest == 0 {
                    p.tiles = (0..=self.h / TILE).flat_map(|y| (0..=self.w / TILE).map(move |x| (x * TILE, y * TILE))).collect();
                }
                return Some(out);
            }
            for _ in 0..((self.w / TILE + 1) * (self.h / TILE + 1) / 50).max(1) {
                let n = p.tiles.len();
                if n == 0 {
                    break;
                }
                let (x, y) = p.tiles.swap_remove((self.rand() * n as f32) as usize % n);
                self.fill((x, y, TILE, TILE), BLACK);
                out.push((x, y, TILE, TILE));
            }
            return (!out.is_empty()).then_some(out);
        }
        while p.live.len() < 3 && p.count < 30 {
            p.count += 1;
            let at = (0..40).map(|_| [0, 1, 2].map(|i: usize| (self.rand() * GRID[i] as f32) as i32)).find(|a| p.free(*a));
            let Some(at) = at else { continue };
            p.used[Pipes::cell(at).expect("within the grid")] = true;
            let color = COLORS[(self.rand() * COLORS.len() as f32) as usize % COLORS.len()];
            p.live.push(Pipe { at, dir: 6, done: 1.0, color });
        }
        let mut live = std::mem::take(&mut p.live);
        live.retain_mut(|q| {
            let here = q.at.map(|c| c as f32);
            if q.done >= 1.0 {
                // Arrived: straight on most of the time, otherwise around a corner with a joint
                let next = |d: usize| [0, 1, 2].map(|i| q.at[i] + DIRS[d][i]);
                let ways: Vec<usize> = (0..6).filter(|d| p.free(next(*d))).collect();
                if ways.is_empty() {
                    out.push(self.ball(p, here, 0.36, q.color, None));
                    return false;
                }
                let dir = if ways.contains(&q.dir) && self.rand() < 0.7 { q.dir } else { ways[(self.rand() * ways.len() as f32) as usize % ways.len()] };
                if dir != q.dir {
                    out.push(self.ball(p, here, 0.36, q.color, None));
                }
                q.dir = dir;
                q.done = 0.0;
                p.used[Pipes::cell(next(dir)).expect("free")] = true;
            }
            let d = DIRS[q.dir].map(|c| c as f32);
            let to = (q.done + 0.16).min(1.0);
            // Spheres close to each other make up the pipe; the depth keeps what is in front.
            let n = (self.h as f32 / 70.0).max(4.0) as i32;
            let mut all: Option<Area> = None;
            for i in 1..=n {
                let f = q.done + (to - q.done) * i as f32 / n as f32;
                let a = self.ball(p, [0, 1, 2].map(|k| here[k] + d[k] * f), 0.23, q.color, Some(d));
                all = Some(all.map_or(a, |o| {
                    let (x, y) = (o.0.min(a.0), o.1.min(a.1));
                    (x, y, (o.0 + o.2).max(a.0 + a.2) - x, (o.1 + o.3).max(a.1 + a.3) - y)
                }));
            }
            out.extend(all);
            q.done = to;
            if to >= 1.0 {
                q.at = [0, 1, 2].map(|i| q.at[i] + DIRS[q.dir][i]);
            }
            true
        });
        p.live = live;
        Some(out)
    }

    /// Draws a shaded sphere at a place in the grid. As part of a pipe it is lit as if it were endless along `axis`.
    fn ball(&mut self, p: &mut Pipes, at: V3, r: f32, color: V3, axis: Option<V3>) -> Area {
        let turn = |v: V3| [dot(p.view[0], v), dot(p.view[1], v), dot(p.view[2], v)];
        let c = turn([0, 1, 2].map(|i| at[i] - (GRID[i] - 1) as f32 / 2.0));
        let z = c[2] + 15.0;
        let f = self.w.max(self.h * 4 / 3) as f32 * 0.82 / z.max(2.0);
        let (sx, sy, sr) = (self.w as f32 / 2.0 + c[0] * f, self.h as f32 / 2.0 + c[1] * f, r * f);
        let area = ((sx - sr) as i32 - 1, (sy - sr) as i32 - 1, (2.0 * sr) as i32 + 3, (2.0 * sr) as i32 + 3);
        let axis = axis.map(turn);
        // Farther pipes lose themselves in the dark.
        let fog = (1.25 - (z - 9.0) / 16.0).clamp(0.25, 1.0);
        let Some((ax, ay, aw, ah)) = self.clip(area) else { return area };
        for y in ay..ay + ah {
            for x in ax..ax + aw {
                let (dx, dy) = ((x as f32 + 0.5 - sx) / sr, (y as f32 + 0.5 - sy) / sr);
                let q = dx * dx + dy * dy;
                if q >= 1.0 {
                    continue;
                }
                let mut n = [dx, dy, -(1.0 - q).sqrt()];
                let near = 1.0 / (z + n[2] * r);
                let i = (y * self.w + x) as usize;
                if near <= p.depth[i] {
                    continue;
                }
                p.depth[i] = near;
                if let Some(a) = axis {
                    let k = dot(n, a);
                    n = [0, 1, 2].map(|i| n[i] - a[i] * k);
                    let l = dot(n, n).sqrt().max(0.001);
                    n = n.map(|c| c / l);
                }
                const LIGHT: V3 = [-0.43, -0.6, -0.675];
                let lit = dot(n, LIGHT).max(0.0);
                // Shine halfway between the light and the eye
                let spec = dot(n, [-0.235, -0.328, -0.915]).max(0.0).powi(40) * 0.75;
                let b = color.map(|c| (((c * (0.14 + 0.86 * lit) + spec) * fog).min(1.0) * 255.0) as u32);
                self.px[i] = BLACK | b[0] << 16 | b[1] << 8 | b[2];
            }
        }
        area
    }
}

#[test]
fn changes_are_reported() {
    let f = Font::parse("Sans:pixelsize=10");
    for (k, ..) in KINDS {
        let mut s = Saver::new(k, 320, 200, 12345, &f);
        let mut seen = s.px.clone();
        let mut drawn = 0;
        // Long enough for the pipes to be built, to go away and to begin again
        for _ in 0..3000 {
            for (x, y, w, h) in s.step() {
                assert!(x >= 0 && y >= 0 && x + w <= 320 && y + h <= 200);
                for r in y..y + h {
                    let i = (r * 320 + x) as usize;
                    seen[i..i + w as usize].copy_from_slice(&s.px[i..i + w as usize]);
                }
                drawn += 1;
            }
        }
        assert!(drawn > 100 && seen == s.px, "{k}");
        assert!(s.px.iter().any(|p| *p != BLACK), "{k}");
    }
}
