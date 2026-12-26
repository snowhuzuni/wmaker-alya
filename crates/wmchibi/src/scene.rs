//! Das Pixel-Büro: alles wird per Code in einen kleinen Bildpuffer gezeichnet und
//! ganzzahlig vergrößert. Keine Bilddateien, darum läuft jede Bewegung pixelgenau.
//!
//! Dieselbe Datei steckt im Claude-Büro und in der Dockapp wmchibi (Window Maker Alya).

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

pub const H: i32 = 138;
/// Mitte des Schilds unter dem Tisch
pub const LABEL_Y: f32 = 126.0;

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Who {
    #[default]
    Alya,
    Elfin,
}

/// Elfins Aufmachung; in jeder ist sie die räumliche Figur aus `elfin glory`
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Style {
    #[default]
    // hieß bis 23.12.2026 als eigener Stil „Model“
    #[cfg_attr(feature = "serde", serde(alias = "Model"))]
    Normal,
    DeusEx,
    Xmas,
    /// rotes Kleid mit Pelz und karierten Schleifen, Mütze mit Sternen und großem Bommel
    Xmas2,
    /// Lederhaube der Panzerfahrer
    Tanker,
    /// dieselbe Haube mit hochgeschobener Schutzbrille
    Goggles,
}

impl Style {
    fn cap(self) -> bool {
        matches!(self, Style::Tanker | Style::Goggles)
    }
    fn festive(self) -> bool {
        matches!(self, Style::Xmas | Style::Xmas2)
    }
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Place {
    /// Alya im Büro, Elfin im Bunker
    #[default]
    Auto,
    Office,
    Bunker,
    Winter,
    BladeRunner,
    NightCity,
    /// Kampfraum eines KV-1
    Kv1,
}

impl Place {
    pub fn resolve(self, who: Who) -> Place {
        match (self, who) {
            (Place::Auto, Who::Alya) => Place::Office,
            (Place::Auto, Who::Elfin) => Place::Bunker,
            (p, _) => p,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mood {
    Idle,
    Sleep,
    Think,
    Type,
    Read,
    Ask,
    Done,
    Error,
}

/// Gesichtsausdruck, unabhängig von der Haltung
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Neutral,
    /// lächelt mit offenen Augen
    Smile,
    /// lacht mit geschlossenen Augen
    Happy,
    Wink,
    /// zufrieden mit sich
    Proud,
    /// bei der Sache, Zungenspitze im Mundwinkel
    Focus,
    Curious,
    /// knifflig: eine Braue hoch, ein Auge zugekniffen
    Tricky,
    Surprised,
    Annoyed,
    Sad,
    Shy,
    Dizzy,
    Asleep,
}

impl Face {
    /// Was zur Stimmung passt, wenn nichts Genaueres bekannt ist
    pub fn of(m: Mood) -> Face {
        match m {
            Mood::Idle => Face::Neutral,
            Mood::Sleep => Face::Asleep,
            Mood::Think | Mood::Read => Face::Curious,
            Mood::Type => Face::Focus,
            Mood::Ask => Face::Surprised,
            Mood::Done => Face::Happy,
            Mood::Error => Face::Dizzy,
        }
    }
}

type C = u32;
const OUT: C = 0x1d1626;

pub struct Img {
    pub w: i32,
    pub h: i32,
    pub px: Vec<[u8; 4]>,
}

fn rgb(c: C) -> [u8; 4] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}

/// Fester Pseudozufall für Fenster, Ziegel, Schnee.
fn rnd(a: i32, b: i32) -> u32 {
    let mut x = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^ (x >> 13)
}

impl Img {
    pub fn new(w: i32, h: i32) -> Img {
        Img { w, h, px: vec![[0; 4]; (w * h) as usize] }
    }
    fn put(&mut self, x: i32, y: i32, c: C) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = rgb(c);
        }
    }
    fn mix(&mut self, x: i32, y: i32, c: C, a: f32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            let p = &mut self.px[(y * self.w + x) as usize];
            let n = rgb(c);
            for i in 0..3 {
                p[i] = (p[i] as f32 * (1.0 - a) + n[i] as f32 * a) as u8;
            }
            p[3] = 255;
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: C) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.put(xx, yy, c);
            }
        }
    }
    /// Kasten mit dunklem Rand
    fn boxed(&mut self, x: i32, y: i32, w: i32, h: i32, c: C) {
        self.rect(x, y, w, h, OUT);
        self.rect(x + 1, y + 1, w - 2, h - 2, c);
    }
    fn ell(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: C) {
        for y in (cy - ry).floor() as i32..=(cy + ry).ceil() as i32 {
            for x in (cx - rx).floor() as i32..=(cx + rx).ceil() as i32 {
                let (dx, dy) = ((x as f32 - cx) / rx, (y as f32 - cy) / ry);
                if dx * dx + dy * dy <= 1.0 {
                    self.put(x, y, c);
                }
            }
        }
    }
    fn poly(&mut self, p: &[(f32, f32)], c: C) {
        let (mut y0, mut y1) = (f32::MAX, f32::MIN);
        for q in p {
            y0 = y0.min(q.1);
            y1 = y1.max(q.1);
        }
        for y in y0.floor() as i32..=y1.ceil() as i32 {
            let fy = y as f32 + 0.01;
            let mut xs = vec![];
            for i in 0..p.len() {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                if (a.1 <= fy) != (b.1 <= fy) {
                    xs.push(a.0 + (fy - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
            xs.sort_by(f32::total_cmp);
            for s in xs.chunks_exact(2) {
                for x in s[0].round() as i32..=s[1].round() as i32 {
                    self.put(x, y, c);
                }
            }
        }
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32), c: C) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1.0) as i32;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            self.put((a.0 + (b.0 - a.0) * t).round() as i32, (a.1 + (b.1 - a.1) * t).round() as i32, c);
        }
    }
    fn outline(&mut self, c: C) {
        let old: Vec<bool> = self.px.iter().map(|p| p[3] > 0).collect();
        let (w, h) = (self.w, self.h);
        let at = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && old[(y * w + x) as usize];
        for y in 0..h {
            for x in 0..w {
                if !at(x, y) && (at(x - 1, y) || at(x + 1, y) || at(x, y - 1) || at(x, y + 1)) {
                    self.put(x, y, c);
                }
            }
        }
    }
    fn blit(&mut self, s: &Img, ox: i32, oy: i32) {
        for y in 0..s.h {
            for x in 0..s.w {
                let p = s.px[(y * s.w + x) as usize];
                let (dx, dy) = (x + ox, y + oy);
                if p[3] > 0 && dx >= 0 && dy >= 0 && dx < self.w && dy < self.h {
                    self.px[(dy * self.w + dx) as usize] = p;
                }
            }
        }
    }
    /// Kleines Bitmuster: '#' = Farbe
    fn bits(&mut self, x: i32, y: i32, rows: &[&str], c: C) {
        for (j, r) in rows.iter().enumerate() {
            for (i, ch) in r.chars().enumerate() {
                if ch == '#' {
                    self.put(x + i as i32, y + j as i32, c);
                }
            }
        }
    }
}

pub struct Frame {
    pub who: Who,
    pub style: Style,
    /// Elfin mit dunklerer Haut
    pub tan: bool,
    /// bereits aufgelöst, nie `Auto`
    pub place: Place,
    pub mood: Mood,
    pub face: Face,
    /// vorige Stimmung, für weiche Armbewegungen
    pub prev: Mood,
    /// Sekunden seit Start
    pub t: f32,
    /// Sekunden seit dem letzten Stimmungswechsel
    pub since: f32,
    pub hour: u32,
    /// Blickrichtung zur Maus, -1..1
    pub look: (f32, f32),
}

/// Zeichnet das ganze Büro in der Breite `w`.
pub fn draw(w: i32, f: &Frame) -> Img {
    let mut g = Img::new(w, H);
    let cx = w / 2;
    room(&mut g, f, cx);
    let desk_x = cx - DESK_W / 2;
    // Schatten unter dem Tisch
    for y in 119..124 {
        for x in desk_x - 4..desk_x + DESK_W + 4 {
            g.mix(x, y, 0x0c0a16, 0.35);
        }
    }
    if f.who == Who::Elfin {
        stool(&mut g, cx + 10);
        chair(&mut g, f, cx + 10);
        let (s, arms, x, y) = model::at_desk(f);
        g.blit(&s, cx + 10 + x, y);
        desk(&mut g, f, desk_x);
        // nur die Arme liegen vor dem Tisch
        let mut front = s;
        for (p, arm) in front.px.iter_mut().zip(arms) {
            if !arm {
                *p = [0; 4];
            }
        }
        g.blit(&front, cx + 10 + x, y);
        mark(&mut g, f, cx + 27, 48);
    } else {
        legs(&mut g, f, cx + 10);
        person(&mut g, f, cx + 10);
        desk(&mut g, f, desk_x);
        hands(&mut g, f, cx + 10);
    }
    bubble(&mut g, f, cx + 36, 38);
    g
}

// ---------------------------------------------------------------- Raum

fn sky(hour: u32) -> [C; 5] {
    match hour {
        8..=15 => [0x5d8fd0, 0x78a8dc, 0x9cc4e6, 0xc2dcee, 0xe4ecee],
        6..=7 | 16..=17 => [0x3d4a86, 0x6a5a9e, 0xb06aa4, 0xe88a98, 0xf6bc94],
        _ => [0x1b2148, 0x28295c, 0x3f3372, 0x6b4486, 0x9c5a90],
    }
}

fn room(g: &mut Img, f: &Frame, cx: i32) {
    let w = g.w;
    let (wall, wall2, brick, mortar, bricklt) = match f.place {
        Place::Bunker => (0x3a4350, 0x465260, 0x2c323e, 0x20242e, 0x343c49),
        Place::Winter => (0x8a5a40, 0x9c6a4c, 0x74482f, 0x54301f, 0x805238),
        Place::BladeRunner => (0x1e2a32, 0x2a3840, 0x1a242c, 0x10181e, 0x22303a),
        Place::Kv1 => (0xa8ac94, 0xb8bca4, 0x66745c, 0x3c4638, 0x72806a),
        Place::NightCity => (0x2a2440, 0x3a3258, 0x221e36, 0x16122a, 0x2c2746),
        _ => (0x6a6478, 0x7a7488, 0x4b4860, 0x383449, 0x565370),
    };
    let wide = matches!(f.place, Place::BladeRunner | Place::NightCity);
    // obere Wand
    g.rect(0, 0, w, 46, wall);
    for x in (0..w).step_by(14) {
        g.rect(x, 6, 1, 36, wall2);
    }
    // Ziegel
    g.rect(0, 46, w, H - 46, brick);
    for (row, y) in (46..H).step_by(10).enumerate() {
        g.rect(0, y, w, 1, mortar);
        let off = if row % 2 == 0 { 0 } else { 14 };
        if f.place == Place::Winter {
            // Blockbohlen statt Ziegel
            g.rect(0, y + 1, w, 2, bricklt);
            for x in (0..w).step_by(9) {
                let r = rnd(x - cx, y);
                if r % 4 == 0 {
                    g.rect(x, y + 5 + (r >> 5) as i32 % 3, 6 + (r >> 8) as i32 % 9, 1, mortar);
                }
            }
            continue;
        }
        if f.place == Place::Kv1 {
            // Panzerplatten mit Nieten
            if row % 3 == 0 {
                g.rect(0, y + 1, w, 1, bricklt);
                for x in (cx % 12..w).step_by(12) {
                    g.rect(x, y + 4, 2, 2, bricklt);
                    g.put(x + 1, y + 5, mortar);
                }
            } else {
                g.rect(0, y, w, 1, brick);
            }
            for x in (cx % 72..w).step_by(72) {
                g.rect(x, y, 1, 10, mortar);
                g.rect(x + 1, y, 1, 10, bricklt);
            }
            let q = rnd(row as i32, 8) as i32 & 0xff;
            g.rect(q + cx - 150, y + 6, 4, 1, 0x8c5c40);
            continue;
        }
        for x in (off - 28..w).step_by(28) {
            g.rect(x, y, 1, 10, mortar);
            let r = rnd(x - cx, y);
            if r % 5 == 0 {
                g.rect(x + 1, y + 1, 27, 9, bricklt);
            }
            if r % 3 == 0 {
                g.rect(x + 5 + (r >> 8) as i32 % 12, y + 4, 6, 1, mortar);
            }
        }
    }
    g.rect(0, 42, w, 4, 0x2a2438);
    g.rect(0, 42, w, 1, wall2);
    // Decke
    g.rect(0, 0, w, 6, 0x2a2438);
    g.rect(0, 5, w, 1, OUT);
    for lx in [cx - 105, cx + 105] {
        g.rect(lx - 16, 2, 32, 2, 0xe8b898);
        g.rect(lx - 13, 4, 26, 2, 0xfff0dc);
        for y in 6..42 {
            let s = 13 + (y - 6) / 2;
            for x in lx - s..lx + s {
                g.mix(x, y, 0xffe2c0, 0.09 * (1.0 - (y - 6) as f32 / 40.0));
            }
        }
    }
    if wide {
        window(g, f, cx - 90, 9, 180, 62);
    } else if f.place == Place::Kv1 {
        slit(g, f, cx - 62, 15, 124, 20);
    } else {
        window(g, f, cx - 66, 9, 132, 33);
    }
    // Lichtschein vom Fenster auf der Wand
    for y in if wide || f.place == Place::Kv1 { 0..0 } else { 47..100 } {
        for k in 0..3 {
            let x0 = cx - 64 + k * 44 - (y - 47) / 2;
            for x in x0..x0 + 34 {
                g.mix(x, y, sky(f.hour)[3], 0.07 * (1.0 - (y - 47) as f32 / 53.0));
            }
        }
    }
    match f.place {
        Place::Bunker => props_elfin(g, f, cx),
        Place::Winter => props_winter(g, f, cx),
        Place::BladeRunner => props_blade(g, f, cx),
        Place::NightCity => props_city(g, f, cx),
        Place::Kv1 => props_kv1(g, f, cx),
        _ => props_alya(g, f, cx),
    }
    // Boden und Rahmen
    g.rect(0, H - 5, w, 5, 0x4a3c62);
    g.rect(0, H - 5, w, 1, OUT);
    g.rect(0, H - 1, w, 1, OUT);
    for x in (cx % 45..w).step_by(45) {
        g.rect(x, H - 4, 1, 3, 0x7a6a92);
    }
    for x in [0, w - 5] {
        g.rect(x, 0, 5, H, 0x3c3252);
        g.rect(x + 1, 0, 1, H, 0x55486e);
        g.rect(if x == 0 { 5 } else { w - 6 }, 0, 1, H, OUT);
        for y in [22, 104] {
            g.boxed(if x == 0 { -2 } else { w - 9 }, y, 11, 16, 0x5a4c70);
            g.rect(if x == 0 { 2 } else { w - 5 }, y + 5, 2, 6, 0xf4d8b0);
        }
    }
}

fn window(g: &mut Img, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
    g.rect(x - 3, y - 2, w + 6, h + 3, 0x1f1930);
    match f.place {
        Place::Winter => view_winter(g, f, x, y, w, h),
        Place::BladeRunner => view_blade(g, f, x, y, w, h),
        Place::NightCity => view_city(g, f, x, y, w, h),
        _ => view_town(g, f, x, y, w, h),
    }
    // Sprossen, Spiegelung, Fensterbank
    for k in 1..3 {
        g.rect(x + k * w / 3 - 1, y - 1, 3, h + 1, 0x1f1930);
        g.rect(x + k * w / 3, y - 1, 1, h + 1, 0x453a5c);
    }
    for j in 0..h {
        for k in [18, 24, 104] {
            let i = k + (h - j) / 2;
            if i < w {
                g.mix(x + i, y + j, 0xffffff, 0.13);
            }
        }
    }
    let (sill, sill2) = match f.place {
        Place::BladeRunner => (0x4c6068, 0x2c3c44),
        Place::NightCity => (0xf4e020, 0x9c8c10),
        _ => (0xe2a48c, 0xa8685e),
    };
    g.rect(x - 7, y + h, w + 14, 4, OUT);
    g.rect(x - 6, y + h, w + 12, 2, sill);
    g.rect(x - 6, y + h + 2, w + 12, 1, sill2);
    if f.place == Place::Winter {
        for i in 0..w {
            let d = 2 + (((i as f32) * 0.21).sin() * 1.4) as i32 + if i % (w / 3) < 8 { 2 } else { 0 };
            g.rect(x + i, y + h - d, 1, d, 0xeef4ff);
        }
    }
}

/// Geordnetes Rastern statt weicher Verläufe
fn dither(g: &mut Img, x: i32, y: i32, w: i32, h: i32, cols: &[C; 5]) {
    for j in 0..h {
        let p = j as f32 / h as f32 * 4.0;
        for i in 0..w {
            let d = ((i % 2) * 2 + (j % 2) * 3) as f32 / 5.0 * 0.7;
            g.put(x + i, y + j, cols[((p + d - 0.3).max(0.0) as usize).min(4)]);
        }
    }
}

fn snow(g: &mut Img, f: &Frame, x: i32, y: i32, w: i32, h: i32, n: i32) {
    for s in 0..n {
        let r = rnd(s, 5);
        let sp = 3.0 + (r % 5) as f32;
        let sy = ((r >> 4) as f32 % 40.0 + f.t * sp) % h as f32;
        let sx = ((r >> 10) as f32 % w as f32 + (f.t + s as f32).sin() * 2.0).rem_euclid(w as f32);
        g.put(x + sx as i32, y + sy as i32, if s % 3 == 0 { 0xffffff } else { 0xc8c8ea });
    }
}

fn rain(v: &mut Img, f: &Frame, n: i32, c: C) {
    for s in 0..n {
        let r = rnd(s, 31);
        let sp = 60.0 + (r % 50) as f32;
        let sy = ((r >> 5) as f32 % 90.0 + f.t * sp) % (v.h as f32 + 8.0) - 6.0;
        let sx = (r >> 12) as i32 % v.w - sy as i32 / 5;
        for k in 0..5 {
            v.mix(sx - k / 3, sy as i32 + k, c, 0.35);
        }
    }
}

/// Winterlandschaft: Berge, Tannen, Polarlicht, Schneemann
fn view_winter(g: &mut Img, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
    let mut v = Img::new(w, h);
    let day = (8..=15).contains(&f.hour);
    dither(&mut v, 0, 0, w, h, &if day { [0x8cb4dc, 0xa4c8e4, 0xc0dcee, 0xdceaf4, 0xf0f4f8] } else { [0x101c40, 0x18305c, 0x24487c, 0x3c6898, 0x6c90b4] });
    if !day {
        for s in 0..24 {
            let r = rnd(s, 78);
            v.put(r as i32 & 0x7f, (r >> 9) as i32 % 16, 0xd0dcff);
        }
        for i in 0..w {
            let u = i as f32;
            let top = 6.0 + (u * 0.07 + f.t * 0.35).sin() * 3.0 + (u * 0.19 - f.t * 0.2).sin() * 1.5;
            let a = 0.32 + 0.2 * (u * 0.33 + f.t * 0.9).sin();
            for k in 0..9 {
                v.mix(i, top as i32 + k, if k < 4 { 0x68f0b8 } else { 0x7c8cf0 }, (a * (1.0 - k as f32 / 9.0)).max(0.0));
            }
        }
    }
    for (px, ph) in [(14.0, 17.0), (46.0, 22.0), (84.0, 18.0), (118.0, 23.0)] {
        let b = h as f32 - 6.0;
        v.poly(&[(px - ph * 1.3, b), (px, b - ph), (px + ph * 1.3, b)], if day { 0x7c94b4 } else { 0x3c5078 });
        v.poly(&[(px - ph * 0.4, b - ph * 0.7), (px, b - ph), (px + ph * 0.45, b - ph * 0.66), (px + 2.0, b - ph * 0.72), (px - 2.0, b - ph * 0.6)], 0xe8f0fc);
    }
    v.ell(30.0, h as f32 + 4.0, 60.0, 11.0, 0xd4e0f4);
    v.ell(105.0, h as f32 + 5.0, 55.0, 13.0, 0xeaf2ff);
    for k in 0..11 {
        let r = rnd(k, 44);
        let (tx, s) = (4 + k * 13 + (r % 5) as i32, 9 + (r >> 4) as i32 % 6);
        if (56..72).contains(&tx) {
            continue;
        }
        for q in 0..s {
            let hw = (q % 5) / 2 + q / 4;
            v.rect(tx - hw, h - 4 - s + q, hw * 2 + 1, 1, if q % 5 == 0 { 0xe8f4ff } else { 0x1c4c48 });
        }
        v.rect(tx, h - 4, 1, 2, 0x4c3024);
    }
    // Schneemann
    v.ell(64.0, h as f32 - 5.0, 4.0, 3.5, 0xffffff);
    v.ell(64.0, h as f32 - 10.0, 2.6, 2.4, 0xffffff);
    v.rect(62, h - 15, 5, 1, OUT);
    v.rect(63, h - 17, 3, 2, OUT);
    v.put(63, h - 11, OUT);
    v.put(65, h - 11, OUT);
    v.rect(64, h - 10, 2, 1, 0xf08030);
    v.rect(62, h - 8, 5, 1, 0xd84050);
    snow(&mut v, f, 0, 0, w, h, 90);
    g.blit(&v, x, y);
}

/// Blade-Runner-Stimmung: oranger Dunst, Pyramiden, Flammen, Regen
fn view_blade(g: &mut Img, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
    let mut v = Img::new(w, h);
    dither(&mut v, 0, 0, w, h, &[0x24202c, 0x4c2c2c, 0x8c4428, 0xc86c2c, 0xe89444]);
    // Pyramiden im Dunst
    for (px, pw, ph, c) in [(48.0f32, 46.0f32, 34.0f32, 0x6c3828), (112.0, 30.0, 24.0, 0x7c4028)] {
        let b = h as f32 - 8.0;
        v.poly(&[(px - pw, b), (px - pw * 0.28, b - ph), (px + pw * 0.28, b - ph), (px + pw, b)], c);
        for q in 0..60 {
            let r = rnd(q, px as i32);
            let ry = (r % ph as u32) as f32;
            let half = pw * (0.28 + 0.72 * ry / ph) - 2.0;
            let rx = (r >> 8) as f32 % (half * 2.0) - half;
            if (r >> 3) % 23 != (f.t * 0.8) as u32 % 23 {
                v.put((px + rx) as i32, (b - ph + ry) as i32, 0xf8c070);
            }
        }
    }
    // Suchscheinwerfer
    for k in 0..2 {
        let a = (f.t * 0.4 + k as f32 * 2.0).sin() * 0.7;
        let (sx, sy) = (48.0 + k as f32 * 64.0, h as f32 - 38.0);
        for q in 0..40 {
            for z in -(q / 7)..=q / 7 {
                v.mix((sx + a * q as f32) as i32 + z, sy as i32 - q, 0xffe0a0, 0.14);
            }
        }
    }
    // Schlote mit Flammen
    for (k, fx) in [12, 92, 148].into_iter().enumerate() {
        let hh = 30 + k as i32 * 3;
        v.rect(fx, h - hh, 3, hh, 0x2c1c20);
        if (f.t * 0.45 + k as f32 * 0.37).fract() < 0.45 {
            let j = (f.t * 14.0) as i32 % 3;
            v.ell(fx as f32 + 1.0, (h - hh - 5) as f32, 3.5, 5.0 + j as f32, 0xf07820);
            v.ell(fx as f32 + 1.0, (h - hh - 3) as f32, 2.0, 3.0 + j as f32 * 0.6, 0xffe08c);
            glow(&mut v, fx as f32 + 1.0, (h - hh - 4) as f32, 15.0, 0xff9030, 0.3);
        }
    }
    towers(&mut v, 17, 0x141820, 24, 26, &[0xe8a050, 0x48b0b8, 0xe8a050, 0xc04c50], f);
    // Riesige Werbewand mit Gesicht
    let bx = 118;
    v.boxed(bx, h - 46, 32, 32, 0x103840);
    let flick = if (f.t * 7.0) as i32 % 41 == 0 { 0x206068 } else { 0x2c8c94 };
    v.rect(bx + 2, h - 44, 28, 28, flick);
    v.ell(bx as f32 + 16.0, h as f32 - 34.0, 11.0, 9.0, 0x181828);
    v.ell(bx as f32 + 16.0, h as f32 - 29.0, 7.0, 8.0, 0xf4dccc);
    v.poly(&[(bx as f32 + 8.0, h as f32 - 32.0), (bx as f32 + 16.0, h as f32 - 37.0), (bx as f32 + 24.0, h as f32 - 32.0)], 0x181828);
    let shut = f.t % 5.0 < 0.3;
    for d in [-3, 3] {
        v.rect(bx + 15 + d, h - 30, 3, if shut { 1 } else { 2 }, 0x282038);
    }
    v.rect(bx + 15, h - 25, 3, 2, 0xd82840);
    v.rect(bx + 5, h - 42, 2, 5, 0xe84858);
    for l in (0..28).step_by(2) {
        for i in 0..28 {
            v.mix(bx + 2 + i, h - 44 + l, 0x08181c, 0.28);
        }
    }
    cars(&mut v, f, &[0xfff0c0, 0x78e0f0]);
    rain(&mut v, f, 90, 0xf0c8a0);
    g.blit(&v, x, y);
}

/// Night City: Neontürme, Hologramm-Karpfen, Werbung
fn view_city(g: &mut Img, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
    let mut v = Img::new(w, h);
    dither(&mut v, 0, 0, w, h, &[0x140c30, 0x2c1458, 0x5c1c7c, 0xa82c8c, 0xe8508c]);
    towers(&mut v, 61, 0x3c1c64, 36, 20, &[0x9c50c0, 0x5c88d8], f);
    // Megatürme
    for (k, (tx, tw, th, neon)) in [(10, 20, 52, 0x28e8f0), (72, 24, 56, 0xf8e828), (140, 22, 50, 0xff3c98)].into_iter().enumerate() {
        v.rect(tx, h - th, tw, th, 0x180f34);
        v.rect(tx + tw / 2, h - th - 6, 1, 6, 0x180f34);
        if (f.t * 1.2 + k as f32 * 0.4).fract() < 0.5 {
            v.put(tx + tw / 2, h - th - 7, 0xff3040);
        }
        v.rect(tx, h - th, 1, th, neon);
        v.rect(tx + tw - 1, h - th, 1, th, neon);
        for j in (4..th).step_by(3) {
            for i in (3..tw - 3).step_by(3) {
                let r = rnd(tx + i, j);
                if r % 5 < 2 {
                    v.put(tx + i, h - th + j, if r % 7 == 0 { 0xffffff } else { neon });
                }
            }
        }
        // laufende Leuchtschrift am Turm
        let sy = h - th + 8;
        v.boxed(tx + 5, sy, 9, 26, 0x08040f);
        for q in 0..5 {
            let r = rnd(q + (f.t * 1.3) as i32 + k as i32 * 9, 90);
            for b in 0..15 {
                if (r >> b) & 1 == 1 {
                    v.put(tx + 7 + b % 5, sy + 2 + q * 5 + b / 5, neon);
                }
            }
        }
    }
    towers(&mut v, 23, 0x0c0820, 20, 14, &[0xf8e828, 0x28e8f0, 0xff3c98, 0xffa048], f);
    // Hologramm-Karpfen schwimmt zwischen den Türmen
    let u = (f.t * 0.05).fract();
    let (fx, fy) = (u * (w as f32 + 60.0) - 30.0, 17.0 + (f.t * 0.8).sin() * 4.0);
    for k in 0..26 {
        let p = k as f32 / 25.0;
        let bend = (f.t * 3.0 - p * 4.0).sin() * 2.2 * p;
        let r = if p < 0.8 { (p * 3.9).sin().abs() * 4.5 } else { (p - 0.75) * 22.0 };
        for z in -(r as i32)..=r as i32 {
            let c = if z.abs() == r as i32 { 0xa0ffff } else if (k / 4 + z / 2) % 3 == 0 { 0xff70a0 } else { 0x30d8e8 };
            if (z + k) % 2 == 0 || z.abs() == r as i32 {
                v.mix((fx - k as f32) as i32, (fy + bend) as i32 + z, c, 0.75);
            }
        }
    }
    cars(&mut v, f, &[0xff4060, 0x60f0ff, 0xffe860]);
    rain(&mut v, f, 28, 0xb0a0ff);
    g.blit(&v, x, y);
}

/// Vordere Häuserreihe mit bunten Fenstern
fn towers(v: &mut Img, seed: i32, col: C, base: i32, var: u32, lit: &[C], f: &Frame) {
    let mut bx = -3;
    let mut n = 0;
    while bx < v.w {
        let r = rnd(n, seed);
        let bw = 9 + (r % 12) as i32;
        let bh = base - var as i32 / 2 + ((r >> 6) % var) as i32;
        let hh = v.h;
        v.rect(bx, hh - bh, bw, bh, col);
        if r % 3 == 0 {
            v.rect(bx + bw / 3, hh - bh - 5, 1, 5, col);
        }
        for j in (2..bh - 1).step_by(3) {
            for i in (1..bw - 1).step_by(2) {
                let q = rnd(bx + i + seed, j);
                if q % 7 < 2 && q % 89 != (f.t * 0.5) as u32 % 89 {
                    v.put(bx + i, hh - bh + j, lit[(q >> 8) as usize % lit.len()]);
                }
            }
        }
        bx += bw + (r >> 20) as i32 % 3;
        n += 1;
    }
}

/// Fliegende Autos
fn cars(v: &mut Img, f: &Frame, cols: &[C]) {
    for k in 0..6 {
        let r = rnd(k, 55);
        let sp = 7.0 + (r % 14) as f32;
        let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
        let span = v.w as f32 + 30.0;
        let px = ((r >> 6) as f32 % span + f.t * sp * dir).rem_euclid(span) - 15.0;
        let py = 8 + (r >> 15) as i32 % 24;
        let c = cols[k as usize % cols.len()];
        v.rect(px as i32, py, 4, 1, 0x100c18);
        v.rect(px as i32 + 1, py - 1, 2, 1, 0x100c18);
        let nose = px as i32 + if dir > 0.0 { 4 } else { -1 };
        v.put(nose, py, c);
        for q in 1..5 {
            v.mix(nose + q * dir as i32, py, c, 0.4 - q as f32 * 0.08);
        }
        v.put(px as i32 + if dir > 0.0 { -1 } else { 4 }, py, 0xff3040);
    }
}

fn view_town(g: &mut Img, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
    let cols = sky(f.hour);
    let night = !(8..=15).contains(&f.hour);
    dither(g, x, y, w, h, &cols);
    if night {
        for s in 0..26 {
            let r = rnd(s, 77);
            let (sx, sy) = (r as i32 & 0x7f, (r >> 9) as i32 % 14);
            if sx < w && ((f.t * 0.7 + s as f32).sin() > -0.5) {
                g.put(x + sx, y + sy, if s % 4 == 0 { 0xffffff } else { 0xb8b4e0 });
            }
        }
    }
    let sun = if night { 0xf8d8b8 } else { 0xfff4d0 };
    g.ell((x + 42) as f32, (y + 10) as f32, 5.0, 5.0, sun);
    if night {
        g.ell((x + 44) as f32, (y + 9) as f32, 3.6, 3.6, 0xffeedd);
    }
    // Wolken ziehen langsam
    for k in 0..3 {
        let px = (k * 57 + (f.t * 1.2) as i32) % (w + 40) - 30;
        let py = y + 5 + k * 4;
        for i in 0..22 {
            for (dy, a, b) in [(0, 6, 15), (1, 2, 20), (2, 0, 22)] {
                if i >= a && i < b && px + i >= 0 && px + i < w {
                    g.mix(x + px + i, py + dy, 0xffd8e0, 0.35);
                }
            }
        }
    }
    // Skyline, hinten und vorne
    for (layer, col, lit, base) in [(0, 0x5a3f74, 0x8a5f8c, 15), (1, 0x32274e, 0xf6c890, 10)] {
        let mut bx = 0;
        let mut n = 0;
        while bx < w {
            let r = rnd(n, 11 + layer);
            let bw = 8 + (r % 9) as i32;
            let bh = base - 3 + (r >> 6) as i32 % 9 - layer;
            for i in bx..(bx + bw).min(w) {
                for j in 0..bh {
                    g.put(x + i, y + h - 1 - j, col);
                }
            }
            if r % 3 == 0 && bx + bw / 2 < w {
                g.rect(x + bx + bw / 2, y + h - bh - 4, 1, 4, col);
            }
            for i in (bx + 2..(bx + bw - 1).min(w)).step_by(3) {
                for j in (2..bh - 2).step_by(3) {
                    let q = rnd(i * 7 + layer, j);
                    let on = q % 10 < 4 && (q % 97 != (f.t * 0.3) as u32 % 97);
                    if on && night {
                        g.put(x + i, y + h - 1 - j, lit);
                    }
                }
            }
            bx += bw;
            n += 1;
        }
    }
    snow(g, f, x, y, w, h, 46);
}

fn plant(g: &mut Img, x: i32, y: i32, t: f32, leaf: C, leaf2: C) {
    let sway = (t * 0.9).sin() * 1.2;
    for (k, (dx, h)) in [(-9.0, 15.0), (-5.0, 22.0), (0.0, 26.0), (5.0, 21.0), (9.0, 14.0)].iter().enumerate() {
        let top = (x as f32 + dx + sway * h / 26.0, y as f32 - h);
        g.line((x as f32, y as f32), top, leaf2);
        for s in 1..5 {
            let p = s as f32 / 4.5;
            let (lx, ly) = (x as f32 + (top.0 - x as f32) * p, y as f32 - h * p);
            let c = if (s + k) % 2 == 0 { leaf } else { leaf2 };
            g.rect(lx as i32 - 2, ly as i32, 2, 2, c);
            g.rect(lx as i32 + 1, ly as i32 - 1, 2, 2, leaf);
        }
    }
    g.boxed(x - 6, y, 13, 9, 0xb0604e);
    g.rect(x - 7, y - 1, 15, 3, OUT);
    g.rect(x - 6, y, 13, 1, 0xd88870);
}

/// Bodentiefes Regal; gibt die Oberkanten der Böden zurück.
fn shelf(g: &mut Img, x: i32, y: i32, w: i32, h: i32, n: i32, wood: C, dark: C) -> Vec<i32> {
    g.boxed(x, y, w, h, wood);
    g.rect(x + 3, y + 3, w - 6, h - 6, dark);
    (1..=n)
        .map(|k| {
            let by = y + k * (h - 3) / n;
            g.rect(x + 2, by, w - 4, 2, wood);
            g.rect(x + 2, by + 2, w - 4, 1, OUT);
            by
        })
        .collect()
}

fn mug(g: &mut Img, x: i32, y: i32, c: C, t: f32) {
    g.boxed(x, y, 8, 8, c);
    g.rect(x + 1, y + 1, 6, 1, 0x5a3426);
    g.rect(x + 8, y + 2, 2, 1, OUT);
    g.rect(x + 9, y + 3, 1, 2, OUT);
    g.rect(x + 8, y + 5, 2, 1, OUT);
    for k in 0..6 {
        let yy = y - 2 - k;
        let xx = x + 3 + ((t * 2.0 + k as f32 * 0.9).sin() * 1.3).round() as i32;
        g.mix(xx, yy, 0xffffff, 0.5 - k as f32 * 0.08);
    }
}

fn corkboard(g: &mut Img, x: i32, y: i32, frame: C, cork: C) {
    g.boxed(x, y, 54, 28, frame);
    g.rect(x + 2, y + 2, 50, 24, OUT);
    g.rect(x + 3, y + 3, 48, 22, cork);
}

fn props_alya(g: &mut Img, f: &Frame, cx: i32) {
    // Kommode mit Samowar
    let x = cx - 134;
    g.boxed(x, 28, 34, 17, 0xa85c50);
    g.rect(x - 2, 26, 38, 3, OUT);
    g.rect(x - 1, 27, 36, 1, 0xe8a48c);
    g.rect(x + 1, 36, 32, 1, OUT);
    g.rect(x + 13, 32, 8, 1, 0xf4d090);
    g.rect(x + 13, 40, 8, 1, 0xf4d090);
    let s = x as f32 + 11.0;
    g.ell(s, 19.0, 6.0, 6.5, OUT);
    g.ell(s, 19.0, 5.0, 5.5, 0xd8a048);
    g.ell(s - 1.5, 17.0, 1.5, 3.0, 0xf8dc90);
    g.boxed(x + 7, 24, 9, 3, 0xa87030);
    g.boxed(x + 8, 10, 7, 4, 0xd8a048);
    g.rect(x + 16, 20, 4, 1, 0xa87030);
    for k in 0..4 {
        g.mix(x + 11 + ((f.t * 1.6 + k as f32).sin() * 1.4) as i32, 8 - k, 0xffffff, 0.4 - k as f32 * 0.08);
    }
    mug(g, x + 23, 19, 0xf0e8f0, f.t + 1.0);
    plant(g, cx - 86, 36, f.t, 0x5cc490, 0x2f8468);
    // Bücherregal am Boden
    let bx = cx - 150;
    let cols = [0x8a6cb8, 0xd87088, 0x5890c0, 0xe0b068, 0x60a890, 0xd8d0e0, 0x6a5a9a];
    for (row, by) in shelf(g, bx, 60, 52, 64, 3, 0x7a4c48, 0x2a2034).into_iter().enumerate() {
        let mut px = bx + 4;
        let mut i = 0;
        while px < bx + 45 {
            let r = rnd(row as i32, i);
            let bw = 3 + (r % 3) as i32;
            let bh = 11 + (r >> 4) as i32 % 5;
            if r % 9 != 0 {
                let c = cols[(r >> 7) as usize % 7];
                g.rect(px, by - bh, bw, bh, c);
                g.rect(px + bw - 1, by - bh, 1, bh, OUT);
                g.rect(px, by - bh + 3, bw - 1, 1, 0xf4e8d8);
            }
            px += bw;
            i += 1;
        }
    }
    // Pinnwand
    let p = cx + 80;
    corkboard(g, p, 10, 0xb06858, 0x6a3c44);
    g.rect(p + 5, 14, 18, 19, 0x1a1624);
    // kyrillisches А
    g.bits(p + 9, 18, &["...####...", "..##..##..", ".##....##.", ".##....##.", ".########.", ".##....##.", ".##....##.", ".##....##.", ".##....##."], 0xf6c0a0);
    g.rect(p + 26, 14, 11, 9, 0xf8d8a8);
    g.rect(p + 28, 17, 7, 1, 0xa87068);
    g.rect(p + 28, 19, 5, 1, 0xa87068);
    g.rect(p + 40, 15, 8, 7, 0x88c8d8);
    g.rect(p + 27, 26, 7, 7, 0xe88898);
    g.rect(p + 37, 25, 12, 8, 0xf0b078);
    g.rect(p + 39, 28, 8, 1, 0x9c6048);
    // Katze auf dem Kissen
    let (kx, ky) = (cx + 108, 112);
    g.ell(kx as f32 + 14.0, ky as f32 + 8.0, 19.0, 5.0, OUT);
    g.ell(kx as f32 + 14.0, ky as f32 + 7.5, 18.0, 4.0, 0x8c5c9c);
    let mut c = Img::new(44, 24);
    let br = if (f.t * 1.3).sin() > 0.0 { 0.0 } else { 0.7 };
    c.ell(20.0, 15.0 - br, 11.0, 6.0 + br, 0xe8e4f0);
    c.ell(10.0, 13.0, 5.5, 4.8, 0xf4f0f8);
    c.poly(&[(5.0, 10.0), (6.0, 5.0), (9.0, 9.0)], 0xf4f0f8);
    c.poly(&[(11.0, 9.0), (14.0, 5.0), (15.0, 10.0)], 0xf4f0f8);
    let tw = (f.t * 1.1).sin() * 2.0;
    c.line((29.0, 17.0), (35.0, 14.0 + tw), 0xe8e4f0);
    c.line((29.0, 18.0), (35.0, 15.0 + tw), 0xb8b0cc);
    c.ell(22.0, 18.0, 8.0, 2.0, 0xc8c0d8);
    c.outline(OUT);
    c.rect(7, 13, 2, 1, OUT);
    c.rect(12, 13, 2, 1, OUT);
    c.put(10, 15, 0xe88898);
    g.blit(&c, kx - 6, ky - 13);
    // Stehlampe
    let l = cx + 92;
    g.rect(l, 70, 2, 50, 0x3a3048);
    g.rect(l - 5, 119, 12, 3, OUT);
    g.poly(&[(l as f32 - 5.0, 58.0), (l as f32 + 6.0, 58.0), (l as f32 + 10.0, 71.0), (l as f32 - 9.0, 71.0)], OUT);
    g.poly(&[(l as f32 - 4.0, 59.0), (l as f32 + 5.0, 59.0), (l as f32 + 8.0, 70.0), (l as f32 - 7.0, 70.0)], 0xf8d49c);
    glow(g, l as f32, 72.0, 26.0, 0xffd090, 0.22);
}

fn glow(g: &mut Img, cx: f32, cy: f32, r: f32, c: C, a: f32) {
    for y in (cy - r) as i32..(cy + r) as i32 {
        for x in (cx - r) as i32..(cx + r) as i32 {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / r;
            if d < 1.0 {
                // in Stufen, wie Pixelgrafik
                g.mix(x, y, c, a * ((1.0 - d) * 4.0).ceil() / 4.0);
            }
        }
    }
}

fn props_elfin(g: &mut Img, f: &Frame, cx: i32) {
    // Regal mit Fischen und Gläsern
    let bx = cx - 150;
    for (row, by) in shelf(g, bx, 54, 56, 70, 4, 0x4c5058, 0x161a24).into_iter().enumerate() {
        let y = by as f32;
        if row % 2 == 0 {
            for k in 0..2 {
                let fx = bx as f32 + 16.0 + k as f32 * 24.0;
                let c = if (row / 2 + k) % 2 == 0 { 0x8ca8b4 } else { 0x6c9488 };
                g.ell(fx, y - 4.0, 8.0, 3.2, c);
                g.poly(&[(fx + 7.0, y - 4.0), (fx + 12.0, y - 8.0), (fx + 12.0, y - 1.0)], c);
                g.rect(fx as i32 - 5, by - 3, 9, 1, 0xd0dce0);
                g.put(fx as i32 - 5, by - 5, OUT);
            }
        } else {
            for (k, c) in [0x68c070, 0xb84858, 0x4c80a0, 0xc8a850].iter().enumerate() {
                let jx = bx + 5 + k as i32 * 12;
                g.boxed(jx, by - 10, 9, 10, 0x34404c);
                g.rect(jx + 1, by - 6, 7, 5, *c);
                g.rect(jx + 2, by - 8, 1, 6, 0xc8dce0);
                g.rect(jx + 2, by - 11, 5, 1, 0x8c9098);
            }
        }
    }
    black_cat(g, bx + 14, 54, f.t);
    // Terminal an der Wand
    let x = cx - 134;
    g.boxed(x, 13, 42, 27, 0x2c3c3c);
    g.rect(x + 3, 16, 36, 21, 0x08180f);
    let sc = (f.t * 1.5) as i32;
    for l in 0..6 {
        let r = rnd(l + sc, 3);
        let mut px = x + 5;
        for k in 0..4 {
            let n = 2 + (r >> (k * 4)) as i32 % 7;
            if px + n < x + 37 {
                g.rect(px, 18 + l * 3, n, 1, if (r >> k) & 3 == 0 { 0xa0f4b0 } else { 0x3cb468 });
            }
            px += n + 2;
        }
    }
    plant(g, cx - 82, 36, f.t, 0x58a860, 0x2c6448);
    // Plakatwand mit Geistern
    let p = cx + 80;
    corkboard(g, p, 11, 0x3c4a48, 0x20262e);
    g.rect(p + 6, 15, 17, 20, 0xd8d4c0);
    g.ell(p as f32 + 14.0, 22.0, 4.5, 5.0, 0x20242c);
    g.rect(p + 11, 21, 2, 2, 0xd8d4c0);
    g.rect(p + 15, 21, 2, 2, 0xd8d4c0);
    g.rect(p + 9, 30, 11, 1, 0x20242c);
    g.rect(p + 9, 32, 8, 1, 0x20242c);
    g.rect(p + 27, 15, 21, 8, 0x1c4030);
    g.rect(p + 29, 17, 14, 1, 0x78e498);
    g.rect(p + 29, 19, 10, 1, 0x78e498);
    g.rect(p + 27, 26, 9, 9, 0xb84050);
    g.rect(p + 39, 26, 9, 9, 0x6cac64);
    // Kabel
    for (a, b, sag) in [(cx + 66, cx + 150, 12.0), (cx - 180, cx - 66, 9.0)] {
        for xx in a..b {
            let u = (xx - a) as f32 / (b - a) as f32;
            g.put(xx, 46 + (sag * 4.0 * u * (1.0 - u)) as i32, 0x10121a);
        }
    }
    // Infusionsständer mit Spendenbeutel
    let l = cx + 96;
    g.rect(l, 56, 2, 64, 0x8890a0);
    g.rect(l - 7, 56, 16, 2, 0x8890a0);
    g.rect(l - 8, 120, 18, 2, OUT);
    g.boxed(l - 11, 60, 15, 23, 0xe0e0e8);
    let lvl = 14 + ((f.t * 0.8).sin() * 1.4) as i32;
    g.rect(l - 10, 82 - lvl, 13, lvl, 0xc82840);
    g.rect(l - 10, 82 - lvl, 13, 1, 0xf06878);
    g.rect(l - 8, 69, 9, 6, 0xf4f0e8);
    g.rect(l - 6, 71, 5, 1, 0x505868);
    g.rect(l - 6, 73, 3, 1, 0x505868);
    g.rect(l - 4, 83, 1, 4, 0xc82840);
    let dr = (f.t * 9.0) as i32 % 24;
    g.rect(l - 4, 87 + dr, 1, 2, 0xe84058);
    g.rect(l - 7, 115, 7, 6, 0x586070);
    // Grüner Geistermopp, der auf und ab wippt
    let hop = ((f.t * 2.4).sin().abs() * 3.0) as i32;
    let mut c = Img::new(30, 26);
    c.ell(14.0, 14.0, 9.0, 8.0, 0xe4e8e0);
    c.rect(5, 14, 19, 8, 0xe4e8e0);
    for k in 0..5 {
        c.rect(5 + k * 4, 21, 2, 2, 0xe4e8e0);
    }
    c.ell(14.0, 7.0, 6.0, 2.5, 0x4c9c58);
    c.rect(13, 2, 2, 5, 0x4c9c58);
    c.ell(16.0, 3.0, 2.5, 1.5, 0x78c474);
    c.outline(OUT);
    c.rect(9, 12, 3, 4, OUT);
    c.rect(17, 12, 3, 4, OUT);
    c.rect(13, 17, 3, 1, OUT);
    g.blit(&c, cx + 114, 99 - hop);
    if f.style == Style::Xmas2 {
        // auch die Katze hat eine Mütze
        g.poly(&[((bx + 19) as f32, 41.0), ((bx + 23) as f32, 35.0), ((bx + 28) as f32, 37.0), ((bx + 27) as f32, 41.0)], 0xc42434);
        g.rect(bx + 18, 41, 11, 2, 0xf6f2f8);
        g.rect(bx + 28, 37, 3, 3, 0xf6f2f8);
    }
}

/// Schwarze Katze mit gelben Augen, sitzt auf `y`
fn black_cat(g: &mut Img, x: i32, y: i32, t: f32) {
    let mut c = Img::new(30, 22);
    c.ell(16.0, 13.0, 7.0, 4.5, 0x1c1c28);
    c.ell(9.0, 9.0, 5.0, 4.2, 0x24242f);
    c.poly(&[(4.0, 7.0), (5.0, 2.0), (8.0, 5.0)], 0x24242f);
    c.poly(&[(10.0, 5.0), (13.0, 2.0), (14.0, 7.0)], 0x24242f);
    let tw = (t * 1.4).sin() * 2.0;
    c.line((22.0, 13.0), (26.0, 16.0 + tw), 0x1c1c28);
    c.line((22.0, 14.0), (26.0, 17.0 + tw), 0x1c1c28);
    c.outline(0x4a4c60);
    if t % 6.0 > 0.2 {
        c.rect(6, 9, 2, 2, 0xf0e060);
        c.rect(11, 9, 2, 2, 0xf0e060);
        c.put(7, 9, OUT);
        c.put(11, 9, OUT);
    }
    g.blit(&c, x, y - 18);
}

fn props_winter(g: &mut Img, f: &Frame, cx: i32) {
    // Kamin mit Strümpfen
    let x = cx - 154;
    g.boxed(x + 8, 6, 46, 64, 0x8c5450);
    for j in 0..7 {
        for i in 0..5 {
            let xx = x + 9 + i * 9 + (j % 2) * 4;
            g.rect(xx, 12 + j * 8, 8.min(x + 53 - xx), 1, 0x643838);
            g.rect(xx, 12 + j * 8, 1, 8, 0x643838);
        }
    }
    g.boxed(x, 72, 62, 51, 0x94605a);
    for j in 0..6 {
        g.rect(x + 1, 79 + j * 8, 60, 1, 0x6c4040);
        for i in 0..7 {
            g.rect(x + 3 + i * 9 + (j % 2) * 4, 79 + j * 8, 1, 8, 0x6c4040);
        }
    }
    g.boxed(x - 4, 66, 70, 7, 0xb87848);
    g.rect(x - 3, 67, 68, 1, 0xe8a870);
    g.boxed(x + 11, 84, 40, 38, 0x1c1018);
    glow(g, x as f32 + 31.0, 108.0, 46.0, 0xff9840, 0.28);
    for (k, (c, wd)) in [(0xd83c20, 13), (0xf88028, 10), (0xffd050, 6), (0xfff4c0, 3)].into_iter().enumerate() {
        for i in -wd..=wd {
            let u = 1.0 - (i as f32 / wd as f32).abs();
            let hh = u * (27.0 - k as f32 * 6.0) * (0.75 + 0.25 * (f.t * 9.0 + i as f32 * 1.3 + k as f32).sin());
            for j in 0..hh as i32 {
                g.put(x + 31 + i, 116 - j, c);
            }
        }
    }
    for k in 0..6 {
        let u = (f.t * 0.7 + k as f32 * 0.17).fract();
        g.put(x + 26 + k * 2 + ((f.t * 3.0 + k as f32).sin() * 2.0) as i32, 112 - (u * 26.0) as i32, 0xffc060);
    }
    g.boxed(x + 16, 114, 30, 5, 0x6c4028);
    g.boxed(x + 20, 111, 22, 4, 0x84502c);
    for (k, c) in [0xd84050, 0x4c9c60, 0x5c84c8].into_iter().enumerate() {
        let sx = x + 5 + k as i32 * 21;
        g.rect(sx - 1, 72, 8, 13, OUT);
        g.rect(sx - 1, 81, 11, 6, OUT);
        g.rect(sx, 72, 6, 10, c);
        g.rect(sx, 80, 9, 6, c);
        g.rect(sx, 72, 6, 3, 0xf8f4f0);
    }
    // Kerzen auf dem Sims
    for (k, dx) in [4, 52].into_iter().enumerate() {
        g.boxed(x + dx, 57, 5, 9, 0xf4ecd8);
        g.rect(x + dx + 2, 53 + ((f.t * 8.0 + k as f32).sin() > 0.4) as i32, 1, 3, 0xffd060);
        glow(g, (x + dx + 2) as f32, 54.0, 9.0, 0xffc060, 0.25);
    }
    // Weihnachtsbaum mit Geschenken
    let t = cx + 118;
    let mut s = Img::new(70, 110);
    s.rect(32, 96, 6, 8, 0x6c4028);
    for (k, (yy, hw)) in [(12.0, 13.0), (30.0, 19.0), (50.0, 25.0), (72.0, 30.0)].into_iter().enumerate() {
        let c = [0x2f8458, 0x2a7850, 0x266c48, 0x205c40][k];
        s.poly(&[(35.0, yy - 10.0), (35.0 + hw, yy + 24.0), (35.0 - hw, yy + 24.0)], c);
        for i in (-(hw as i32)..hw as i32).step_by(5) {
            s.rect(35 + i, yy as i32 + 23, 3, 2, 0x18482f);
            s.rect(35 + i + 1, yy as i32 + 21, 3, 1, 0xe4f0f8);
        }
    }
    s.outline(OUT);
    g.blit(&s, t - 35, 17);
    for k in 0..30 {
        let r = rnd(k, 66);
        let yy = 14 + (r % 78) as i32;
        let hw = 3 + yy * 24 / 90;
        let xx = (r >> 9) as i32 % (hw * 2) - hw;
        let c = [0xff5068, 0xffd860, 0x68d8ff, 0xff90d0, 0xf8f4ec][k as usize % 5];
        if (k + (f.t * 1.6) as i32) % 4 != 0 {
            glow(g, (t + xx) as f32 + 0.5, (17 + yy) as f32 + 0.5, 4.0, c, 0.4);
            g.rect(t + xx, 17 + yy, 2, 2, c);
        } else {
            g.rect(t + xx, 17 + yy, 2, 2, 0x8c5058);
        }
    }
    glow(g, t as f32, 18.0, 13.0, 0xffe070, 0.4);
    g.bits(t - 4, 13, &["....#....", "....#....", "...###...", "#########", ".#######.", "..#####..", "..##.##..", ".##...##."], 0xffe070);
    for (dx, w, h, c, b) in [(-34, 15, 12, 0xd84858, 0xfff0c0), (16, 18, 10, 0x5888d0, 0xf8f4ff), (-16, 11, 8, 0xe8c060, 0xd84858)] {
        g.boxed(t + dx, 124 - h, w, h, c);
        g.rect(t + dx + w / 2 - 1, 125 - h, 2, h - 2, b);
        g.rect(t + dx + w / 2 - 3, 123 - h, 2, 2, b);
        g.rect(t + dx + w / 2 + 1, 123 - h, 2, 2, b);
    }
}

/// Sehschlitz mit Winterlandschaft; das Bild ruckelt mit dem Motor
fn slit(g: &mut Img, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
    g.boxed(x - 9, y - 7, w + 18, h + 14, 0x5c6852);
    g.rect(x - 8, y - 6, w + 16, 1, 0x88947c);
    for i in 0..12 {
        for yy in [y - 5, y + h + 3] {
            g.rect(x - 5 + i * 12, yy, 2, 2, 0x9ca890);
        }
    }
    g.rect(x - 2, y - 2, w + 4, h + 4, OUT);
    let mut v = Img::new(w, h);
    let j = ((f.t * 17.0).sin() * 0.8 + (f.t * 1.1).sin() * 1.2) as i32;
    dither(&mut v, 0, 0, w, h, &[0x7c90a4, 0x98a8b4, 0xb4c0c8, 0xd0d8dc, 0xe4e8ec]);
    // Landschaft zieht vorbei
    let go = (f.t * 5.0) as i32;
    for i in 0..w {
        let far = 11.0 - ((i + go / 3) as f32 * 0.06).sin() * 2.5 - ((i + go / 3) as f32 * 0.021).sin() * 2.0;
        v.rect(i, far as i32 + j, 1, h, 0xa0b0bc);
        let near = 15.0 - ((i + go) as f32 * 0.045).sin() * 1.6;
        v.rect(i, near as i32 + j, 1, h, 0xecf0f6);
    }
    for k in 0..12 {
        let r = rnd(k, 88);
        let tx = (k * 17 + (r % 9) as i32 - go).rem_euclid(204) - 20;
        let s = 6 + (r >> 5) as i32 % 5;
        for q in 0..s {
            v.rect(tx - q / 3, 16 - s + q + j, q / 3 * 2 + 1, 1, if q % 4 == 0 { 0xf4f8ff } else { 0x3c5850 });
        }
    }
    snow(&mut v, f, 0, 0, w, h, 50);
    // Zielstrichplatte
    for i in 0..9 {
        v.rect(w / 2 - 16 + i * 4, h / 2, 1, if i == 4 { 4 } else { 2 }, 0x202820);
    }
    for i in 0..w {
        v.mix(i, 0, OUT, 0.5);
        v.mix(i, h - 1, OUT, 0.4);
    }
    g.blit(&v, x, y);
    // Stirnpolster
    g.boxed(x + 30, y + h + 6, w - 60, 5, 0x6c4830);
    g.rect(x + 31, y + h + 7, w - 62, 1, 0x9c7050);
}

fn props_kv1(g: &mut Img, f: &Frame, cx: i32) {
    // Munitionsregal: Böden der Granaten von hinten, darunter stehend
    let x = cx - 154;
    g.boxed(x, 54, 60, 70, 0x4c5844);
    g.rect(x + 3, 57, 54, 64, 0x1c221c);
    for r in 0..2 {
        for c in 0..4 {
            let (px, py) = ((x + 10 + c * 13) as f32, (65 + r * 13) as f32);
            g.ell(px, py, 5.6, 5.6, 0x7c5c24);
            g.ell(px, py, 4.8, 4.8, 0xd4a848);
            g.ell(px, py, 2.0, 2.0, 0x8c6828);
            g.put(px as i32 - 2, py as i32 - 3, 0xfff0b0);
        }
    }
    g.rect(x + 2, 85, 56, 2, 0x6c7860);
    for c in 0..5 {
        let px = x + 6 + c * 11;
        g.rect(px, 100, 7, 20, 0xd0a444);
        g.rect(px + 1, 100, 1, 20, 0xf8dc88);
        g.rect(px + 6, 100, 1, 20, 0x8c6828);
        g.poly(&[(px as f32, 99.0), (px as f32 + 3.0, 88.0), (px as f32 + 6.0, 99.0)], if c % 2 == 0 { 0x4c5c4c } else { 0x3c4048 });
        g.rect(px, 98, 7, 2, 0x9c5c34);
    }
    // Funkgerät
    let u = cx - 148;
    g.boxed(u, 13, 54, 27, 0x46503f);
    g.rect(u + 1, 14, 52, 1, 0x6c7860);
    for (k, dx) in [10.0f32, 26.0].into_iter().enumerate() {
        let c = (u as f32 + dx, 25.0);
        g.ell(c.0, c.1, 6.5, 6.5, OUT);
        g.ell(c.0, c.1, 5.5, 5.5, 0xf0e4b8);
        let a = -1.6 + (f.t * (2.0 + k as f32)).sin() * 0.8 + (f.t * 13.0).sin() * 0.08;
        g.line(c, (c.0 + a.cos() * 4.5, c.1 + a.sin() * 4.5), 0xb03028);
    }
    for k in 0..3 {
        g.boxed(u + 37 + k * 5, 32, 4, 4, 0x9ca48c);
    }
    g.rect(u + 38, 18, 12, 8, OUT);
    let wv = (f.t * 6.0) as i32;
    for k in 0..10 {
        g.rect(u + 39 + k, 22 + ((k + wv) as f32 * 1.1).sin() as i32 * 2, 1, 1, 0xf8b050);
    }
    g.put(u + 4, 36, if (f.t * 2.0) as i32 % 2 == 0 { 0xff5040 } else { 0x702820 });
    // Kanonenverschluss, ragt von rechts herein
    let b = cx + 92;
    g.boxed(b + 22, 62, 60, 26, 0x5c6458);
    g.rect(b + 23, 64, 58, 3, 0x98a090);
    g.boxed(b + 2, 57, 28, 36, 0x78806c);
    g.rect(b + 3, 58, 26, 2, 0xacb49c);
    g.ell(b as f32 + 15.0, 75.0, 9.0, 9.0, OUT);
    g.ell(b as f32 + 15.0, 75.0, 8.0, 8.0, 0xa4aca0);
    g.ell(b as f32 + 15.0, 75.0, 5.0, 5.0, 0x1c201c);
    g.ell(b as f32 + 15.0, 75.0, 3.6, 3.6, 0xd4a848);
    g.rect(b + 26, 50, 3, 12, 0x3c4038);
    g.ell(b as f32 + 27.0, 49.0, 2.8, 2.8, 0xb83428);
    g.line((b as f32 + 8.0, 93.0), (b as f32 + 8.0, 106.0), 0x5c6458);
    g.boxed(b + 5, 99, 24, 4, 0x4c5444);
    // Trommelmagazine an der Wand
    for k in 0..3 {
        let c = (cx as f32 + 90.0 + k as f32 * 20.0, 24.0);
        g.ell(c.0, c.1, 8.5, 8.5, OUT);
        g.ell(c.0, c.1, 7.5, 7.5, 0x4c5054);
        g.ell(c.0, c.1, 5.5, 5.5, 0x6c7478);
        g.ell(c.0, c.1, 2.0, 2.0, 0x2c3034);
        g.line((c.0 - 4.0, c.1 - 4.0), (c.0 - 2.0, c.1 - 5.0), 0xb0b8bc);
    }
    // Schriftzug und Stern
    let c = 0xe8e4d0;
    g.bits(b + 32, 98, &["#..#.####......#", "#.#..#..#.....##", "##...###..##.#.#", "#.#..#..#......#", "#..#.####......#"], c);
    g.bits(b + 14, 107, &["....#....", "....#....", "#########", ".#######.", "..#####..", ".##...##.", ".#.....#."], 0xd03830);
    // Panzerhaube am Haken schaukelt
    let sw = (f.t * 2.3).sin() * 1.5;
    let h = (cx as f32 - 78.0, 48.0);
    g.line(h, (h.0 + sw, 56.0), 0x2c302c);
    g.ell(h.0 + sw, 62.0, 8.0, 7.0, OUT);
    g.ell(h.0 + sw, 62.0, 7.0, 6.0, 0x3c3430);
    for k in -1..=1 {
        g.rect((h.0 + sw) as i32 + k * 5 - 1, 57 + k.abs(), 2, 8, 0x5c5048);
    }
    g.rect((h.0 + sw) as i32 - 9, 63, 4, 7, 0x3c3430);
    g.rect((h.0 + sw) as i32 + 6, 63, 4, 7, 0x3c3430);
    // rote Kampfbeleuchtung
    let l = (cx as f32 + 80.0, 50.0);
    g.boxed(l.0 as i32 - 4, 47, 9, 6, 0x4c5444);
    g.rect(l.0 as i32 - 2, 49, 5, 3, 0xff6848);
    glow(g, l.0, l.1, 26.0, 0xff5030, 0.2);
}

fn neon(g: &mut Img, x: i32, y: i32, rows: &[&str], c: C, on: bool) {
    if on {
        let w = rows[0].len() as f32;
        glow(g, x as f32 + w / 2.0, y as f32 + rows.len() as f32 / 2.0, w.max(rows.len() as f32) * 0.9, c, 0.25);
    }
    g.bits(x, y, rows, if on { c } else { 0x3c3848 });
}

const KANA: [&[&str]; 3] = [
    &["#######", "......#", "...#.#.", "...##..", "...#...", "..#....", ".#....."],
    &["..#....", "..#....", "#######", "..#...#", "..#..#.", "..#....", "...####"],
    &[".#####.", ".......", "#######", "......#", ".....#.", "....#..", "..##..."],
];

fn props_blade(g: &mut Img, f: &Frame, cx: i32) {
    // Senkrechtes Neonschild
    let x = cx - 118;
    g.boxed(x, 12, 15, 42, 0x101820);
    for (k, r) in KANA.iter().enumerate() {
        let on = !(k == 1 && (f.t * 9.0) as i32 % 37 < 3);
        neon(g, x + 4, 16 + k as i32 * 12, r, 0xff4868, on);
    }
    // Turm aus Röhrenfernsehern
    let bx = cx - 152;
    for (k, (dx, y, w, h)) in [(2, 98, 40, 25), (0, 76, 32, 23), (6, 57, 26, 20)].into_iter().enumerate() {
        g.boxed(bx + dx, y, w, h, 0x4c4c50);
        g.boxed(bx + dx + 3, y + 3, w - 11, h - 7, 0x0c2424);
        let c = [0x48c0b8, 0xe89040, 0x68d0a0][k];
        let (sw, sh) = (w - 13, h - 9);
        for j in 0..sh {
            for i in 0..sw {
                let a = match k {
                    // Rauschen, Wellenform, Foto-Raster
                    0 => (rnd(i + (f.t * 12.0) as i32 * 31, j) % 100) as f32 / 180.0,
                    1 => if ((i as f32 * 0.5 + f.t * 4.0).sin() * 4.0) as i32 + sh / 2 == j { 1.0 } else { 0.12 },
                    _ => if i % 6 == 0 || j % 5 == 0 || (i == (f.t * 4.0) as i32 % sw) { 0.6 } else { 0.15 },
                };
                g.mix(bx + dx + 4 + i, y + 4 + j, c, a);
            }
        }
        g.rect(bx + dx + w - 6, y + 5, 3, 2, 0x8c8c88);
        g.rect(bx + dx + w - 6, y + 9, 3, 2, 0x8c8c88);
        glow(g, (bx + dx + w / 2) as f32, (y + h / 2) as f32, 22.0, c, 0.1);
    }
    // Bonsai auf Säule
    let l = cx + 112;
    g.boxed(l - 9, 96, 20, 27, 0x344850);
    g.rect(l - 7, 99, 16, 1, 0x4c6870);
    g.boxed(l - 11, 89, 24, 7, 0x9c4c30);
    g.line((l as f32, 88.0), (l as f32 - 4.0, 80.0), 0x6c4830);
    g.line((l as f32 + 1.0, 88.0), (l as f32 - 3.0, 80.0), 0x4c3020);
    g.line((l as f32 - 4.0, 80.0), (l as f32 + 6.0, 72.0), 0x6c4830);
    for (dx, y, r) in [(-8.0, 77.0, 7.0), (7.0, 71.0, 8.0), (-1.0, 66.0, 6.0)] {
        g.ell(l as f32 + dx, y + 1.0, r + 1.0, 4.0, OUT);
        g.ell(l as f32 + dx, y, r, 3.4, 0x2c6c50);
        g.ell(l as f32 + dx - 1.0, y - 1.0, r * 0.6, 1.6, 0x58a070);
    }
    // Drachen-Neon und Regenschirm mit Leuchtstab
    let on = (f.t * 11.0) as i32 % 53 > 2;
    neon(g, cx + 100, 18, &[
        "......####..........", "....##....##....#...", "...#..#.....#..##...", "...#.......#..#.#...", "....##...##..#..#...", "......#.#...#...#...", ".....#..#..#...#....", "....#...###...#.....", "...#.........#......", "...#...##...#.......", "....#.#..#.#........", ".....#....#.........",
    ], 0x40e0d0, on);
    let u = cx + 142;
    g.line((u as f32, 122.0), (u as f32 + 3.0, 74.0), 0xb0f0ff);
    g.line((u as f32 + 1.0, 122.0), (u as f32 + 4.0, 74.0), 0x58a0b8);
    glow(g, u as f32 + 2.0, 98.0, 24.0, 0x80e8ff, 0.18);
    g.poly(&[(u as f32 - 4.0, 104.0), (u as f32 + 2.0, 78.0), (u as f32 + 8.0, 105.0)], 0x1c242c);
    // Licht durch Lamellen wandert über die Wand
    let off = (f.t * 0.25).sin() * 34.0;
    for y in 74..124 {
        if y % 6 < 3 {
            for i in 0..92 {
                let xx = cx - 60 + i + off as i32 - (y - 74) / 2;
                g.mix(xx, y, 0xf0a050, 0.13);
            }
        }
    }
    // Deckenventilator
    g.rect(cx - 1, 0, 3, 8, OUT);
    let a = (f.t * 5.0).cos();
    for d in [-1.0f32, 1.0] {
        let e = d * a * 30.0;
        g.line((cx as f32, 7.0), (cx as f32 + e, 7.0 + (f.t * 5.0).sin() * d), 0x0c0c12);
        g.line((cx as f32, 8.0), (cx as f32 + e, 8.0 + (f.t * 5.0).sin() * d), 0x3c3430);
    }
}

fn props_city(g: &mut Img, f: &Frame, cx: i32) {
    // Getränkeautomat
    let x = cx - 150;
    g.boxed(x, 52, 40, 71, 0xc8283c);
    g.rect(x + 1, 53, 2, 69, 0xf05868);
    g.boxed(x + 4, 62, 25, 42, 0x101c30);
    for r in 0..4 {
        for c in 0..4 {
            let col = [0xf8e828, 0x28e8f0, 0xff3c98, 0x70e860][((r * 3 + c) % 4) as usize];
            g.rect(x + 7 + c * 5, 65 + r * 10, 3, 6, col);
            g.put(x + 7 + c * 5, 65 + r * 10, 0xffffff);
        }
        g.rect(x + 5, 72 + r * 10, 23, 1, 0x4c6888);
    }
    let blink = (f.t * 2.0) as i32 % 5 != 0;
    g.rect(x + 5, 55, 30, 5, if blink { 0xf8f4e0 } else { 0x8c6c70 });
    g.rect(x + 8, 57, 8, 1, 0xc8283c);
    g.rect(x + 18, 57, 14, 1, 0xc8283c);
    g.rect(x + 31, 66, 6, 8, 0x181020);
    g.rect(x + 32, 67, 4, 2, 0x40f090);
    g.boxed(x + 6, 108, 21, 9, 0x100c18);
    glow(g, x as f32 + 17.0, 84.0, 34.0, 0x40d0ff, 0.14);
    // Oni-Maske in Neon
    let on = (f.t * 10.0) as i32 % 61 > 3;
    neon(g, cx - 134, 12, &[
        "#...................#", "##.................##", ".##...............##.", ".###..#########..###.", "..####.........####..", "..##.............##..", "..#..##.......##..#..", "..#...###...###...#..", "..#....##...##....#..", "..#.......#.......#..", "..##.....###.....##..", "...#..#########..#...", "...#..#.#.#.#.#..#...", "...##.#.......#.##...", "....#.#########.#....", ".....##.......##.....", "......#########......",
    ], 0xff3058, on);
    // Leuchtreklame rechts
    let n = cx + 100;
    g.boxed(n, 12, 46, 20, 0xf4e020);
    g.rect(n + 2, 14, 42, 16, 0x14101c);
    let sh = (f.t * 5.0) as i32;
    for i in 0..40 {
        for (j, row) in KANA[((i + sh) / 9 % 3) as usize].iter().enumerate() {
            let c = (i + sh) % 9;
            if c < 7 && row.as_bytes()[c as usize] == b'#' {
                g.put(n + 3 + i, 18 + j as i32, 0xf8e828);
            }
        }
    }
    // Spielautomat
    let a = cx + 108;
    g.poly(&[(a as f32, 46.0), (a as f32 + 36.0, 46.0), (a as f32 + 36.0, 123.0), (a as f32 - 4.0, 123.0), (a as f32 - 4.0, 88.0), (a as f32, 82.0)], OUT);
    g.rect(a + 1, 47, 34, 75, 0x3c2c78);
    g.rect(a - 3, 92, 38, 30, 0x3c2c78);
    g.rect(a + 2, 49, 32, 8, if blink { 0xff3c98 } else { 0x9c2c68 });
    g.bits(a + 7, 51, &["#.#.###.##..#.#.#.##..", "###.#.#.#.#.#.###.#.#.", "#.#.###.##..#.#.#.##.."], 0xffffff);
    g.boxed(a + 4, 60, 28, 23, 0x080818);
    // kleines Spiel: Schiff schießt auf Gegner
    let sx = a + 16 + ((f.t * 1.3).sin() * 9.0) as i32;
    g.rect(sx - 1, 79, 3, 2, 0x40f0a0);
    g.rect(sx, 78 - (f.t * 30.0) as i32 % 15, 1, 2, 0xffffff);
    for k in 0..8 {
        let (ex, ey) = (a + 8 + k % 4 * 6 + ((f.t * 2.0) as i32 % 3), 63 + k / 4 * 5);
        g.rect(ex, ey, 3, 2, if k < 4 { 0xf8e828 } else { 0x28e8f0 });
    }
    g.boxed(a - 5, 86, 40, 7, 0x584898);
    g.rect(a + 3, 82, 1, 5, 0xd0d0d8);
    g.rect(a + 2, 80, 3, 3, 0xff3040);
    for k in 0..3 {
        g.rect(a + 14 + k * 6, 88, 3, 2, [0xf8e828, 0x28e8f0, 0xff3c98][k as usize]);
    }
    g.boxed(a + 10, 100, 11, 14, 0x181428);
    glow(g, a as f32 + 18.0, 70.0, 30.0, 0xff50b0, 0.12);
    // Warnstreifen am Boden, Neonröhre an der Wand
    for x in 5..g.w - 5 {
        for y in 124..128 {
            g.put(x, y, if (x + y - cx).rem_euclid(12) < 6 { 0xd8c418 } else { 0x181420 });
        }
    }
}

/// Lichterkette vor dem Fenster (Elfin) – hängt über allem an der Decke.
fn fairy(g: &mut Img, f: &Frame) {
    let cols = [0xf8f0e0, 0x78e498, 0xf07888, 0xf8f0e0, 0x88e4c8];
    let step = 13;
    for x in 6..g.w - 6 {
        let u = (x % (step * 4)) as f32 / (step * 4) as f32;
        g.put(x, 6 + (u * std::f32::consts::PI).sin().mul_add(4.0, 0.0) as i32, 0x18241c);
    }
    for (k, x) in (12..g.w - 8).step_by(step as usize).enumerate() {
        let u = (x % (step * 4)) as f32 / (step * 4) as f32;
        let y = 7 + ((u * std::f32::consts::PI).sin() * 4.0) as i32;
        let on = (k as i32 + (f.t * 1.5) as i32) % 3 != 0;
        let c = cols[k % 5];
        g.rect(x, y, 2, 1, 0x2c6c44);
        if on {
            glow(g, x as f32 + 1.0, y as f32 + 3.0, 5.0, c, 0.3);
            g.rect(x, y + 1, 2, 3, c);
        } else {
            g.rect(x, y + 1, 2, 3, 0x586460);
        }
    }
}

// ---------------------------------------------------------------- Tisch

/// Breite der Tischplatte
const DESK_W: i32 = 190;

fn desk(g: &mut Img, f: &Frame, x: i32) {
    let e = f.who == Who::Elfin;
    let (top, front, lip, dr) = match f.place {
        Place::Bunker => (0x8a7464, 0x6a5448, 0xb09880, 0x4c4448),
        Place::Kv1 => (0x7c8468, 0x586048, 0xa0a884, 0x4c5440),
        Place::BladeRunner => (0x4c585c, 0x343e44, 0x7c8c8c, 0x2c363c),
        Place::NightCity => (0x383450, 0x24203a, 0xf4e020, 0x302a50),
        _ => (0xe09c6c, 0xb8704c, 0xf8c494, 0xa05048),
    };
    // Schubladen
    for dx in [6, DESK_W - 38] {
        g.boxed(x + dx, 110, 32, 13, dr);
        g.rect(x + dx + 1, 117, 30, 1, OUT);
        g.rect(x + dx + 11, 114, 10, 1, lip);
        g.rect(x + dx + 11, 119, 10, 1, lip);
    }
    g.rect(x - 1, 90, DESK_W + 2, 23, OUT);
    g.rect(x, 91, DESK_W, 17, top);
    g.rect(x, 91, DESK_W, 1, lip);
    g.rect(x, 108, DESK_W, 4, front);
    g.rect(x, 108, DESK_W, 1, lip);
    for k in 0..12 {
        g.rect(x + 5 + k * 16, 95 + k * 5 % 11, 7, 1, front);
    }
    // Die Figur sitzt etwas rechts der Tischmitte, alles andere richtet sich nach ihr
    let fx = x + DESK_W / 2 + 10;
    // Der Monitor steht links neben dem Mauspad, mit dem Fuß auf der Platte
    monitor(g, f, fx - 81, 59);
    // Topfpflanze und Zettel
    let px = x + 7;
    g.rect(px + 3, 81, 1, 7, 0x3c8c5c);
    for (a, b) in [(0, 80), (4, 77), (1, 84), (5, 83)] {
        g.rect(px + a, b, 3, 3, 0x6cd090);
        g.put(px + a + 2, b + 2, 0x2f8458);
    }
    g.boxed(px - 1, 87, 9, 9, 0xe8c0a0);
    g.rect(x + 14, 99, 15, 7, 0xfae8c8);
    g.rect(x + 16, 101, 10, 1, 0xb08870);
    g.rect(x + 16, 103, 7, 1, 0xb08870);
    // Unter den Händen der Figur; die Maus liegt an ihrer rechten Hand, von uns aus links
    keyboard(g, f, fx - KEYS_W / 2, 93);
    mouse(g, f, fx - KEYS_W / 2 - 21, 94);
    // Rechts: Mitbringsel und Tasse
    let rx = fx + KEYS_W / 2 + 2;
    if e {
        mug(g, x + DESK_W - 17, 90, 0x4c9c58, f.t);
        match f.style {
            Style::Xmas => tank(g, rx + 5, 86),
            Style::Xmas2 => little_tree(g, f, rx + 4, 76),
            Style::Goggles => sherman(g, rx + 1, 81),
            _ => plush(g, rx + 2, 81),
        }
    } else {
        mug(g, x + DESK_W - 17, 90, 0x9cc0e8, f.t);
        for (k, (s, c)) in [(1.0, 0xd84858), (0.68, 0x5890c8)].iter().enumerate() {
            doll(g, (rx + 9 + k as i32 * 11) as f32, 101.0, *s, *c);
        }
    }
}

/// Regenbogenlicht, das langsam durch die Farben läuft
fn rainbow(u: f32) -> C {
    let k = |o: f32| (150.0 + 105.0 * ((u + o) * std::f32::consts::TAU).sin()) as u32;
    k(0.0) << 16 | k(0.67) << 8 | k(0.33)
}

/// Kabellose Gaming-Maus auf einem Mauspad mit Leuchtrand, die Tasten zeigen von der Figur weg, zu uns
fn mouse(g: &mut Img, f: &Frame, x: i32, y: i32) {
    let e = f.who == Who::Elfin;
    let (w, h) = (19, 13);
    g.rect(x, y, w, h, if e { 0x363a50 } else { 0x7a6a98 });
    for i in 0..w {
        for yy in [y, y + h - 1] {
            g.mix(x + i, yy, rainbow(f.t * 0.15 + i as f32 / 40.0), 0.75);
        }
    }
    for j in 1..h - 1 {
        g.mix(x, y + j, rainbow(f.t * 0.15 + j as f32 / 40.0), 0.75);
        g.mix(x + w - 1, y + j, rainbow(f.t * 0.15 + (w + j) as f32 / 40.0), 0.75);
    }
    let (body, light, line) = if e { (0x14151d, 0x5c6280, 0x4a5068) } else { (0xf0ecf4, 0xffffff, 0x9890a4) };
    let mut s = Img::new(11, 13);
    s.ell(5.0, 6.0, 3.3, 4.4, body);
    s.outline(if e { 0x7c84a4 } else { OUT });
    // Glanz auf dem Rücken, leuchtendes Logo, zwei Tasten mit Leuchtrad
    s.rect(3, 4, 1, 2, light);
    s.put(4, 3, light);
    s.put(5, 4, rainbow(f.t * 0.15));
    s.rect(5, 7, 1, 4, line);
    s.rect(5, 8, 1, 2, rainbow(f.t * 0.15 + 0.5));
    g.blit(&s, x + 4, y);
}

/// Matrjoschka
fn doll(g: &mut Img, cx: f32, base: f32, s: f32, c: C) {
    let mut d = Img::new(20, 24);
    let b = 21.0;
    d.ell(9.0, b - 5.0 * s, 5.6 * s, 5.5 * s, c);
    d.ell(9.0, b - 12.0 * s, 4.2 * s, 4.4 * s, c);
    d.outline(OUT);
    d.ell(9.0, b - 12.0 * s, 2.6 * s, 2.6 * s, 0xfce0cc);
    d.put(8, (b - 12.0 * s) as i32, OUT);
    d.put(10, (b - 12.0 * s) as i32, OUT);
    d.ell(9.0, b - 4.5 * s, 2.4 * s, 2.6 * s, 0xf8e0a0);
    d.put(9, (b - 4.5 * s) as i32, c);
    g.blit(&d, cx as i32 - 9, base as i32 - 21);
}

/// Spielzeugpanzer
fn tank(g: &mut Img, x: i32, y: i32) {
    let mut d = Img::new(32, 18);
    d.rect(3, 8, 18, 4, 0xb89c68);
    d.rect(7, 4, 10, 4, 0xccb078);
    d.rect(9, 2, 4, 2, 0xb89c68);
    d.rect(17, 5, 10, 1, 0x9c8050);
    d.rect(2, 11, 20, 4, 0x4c4840);
    d.rect(5, 9, 4, 2, 0x7c8450);
    d.rect(12, 5, 3, 2, 0x7c8450);
    d.outline(OUT);
    for k in 0..5 {
        d.rect(3 + k * 4, 12, 2, 2, 0x9c9484);
    }
    g.blit(&d, x - 3, y);
}

/// Kleiner Weihnachtsbaum mit Stern und blinkenden Kugeln
fn little_tree(g: &mut Img, f: &Frame, x: i32, y: i32) {
    let mut d = Img::new(25, 30);
    d.rect(10, 23, 5, 4, 0x7c5034);
    for (k, (top, hw)) in [(4.0, 5.0), (9.0, 7.5), (14.0, 10.0)].into_iter().enumerate() {
        d.poly(&[(12.0, top), (12.0 + hw, top + 8.0), (12.0 - hw, top + 8.0)], [0x74a87c, 0x5c9468, 0x4a8058][k]);
        // heller Schnee auf den Zweigen
        for i in (-(hw as i32) + 2..hw as i32 - 1).step_by(4) {
            d.rect(12 + i, top as i32 + 7, 2, 1, 0xe0f0e4);
        }
    }
    d.outline(OUT);
    for (k, (a, b, c)) in [(11, 9, 0xff5068), (14, 14, 0x68b8ff), (9, 15, 0xffd860), (6, 20, 0x68b8ff), (12, 19, 0xff5068), (17, 20, 0xffd860)].into_iter().enumerate() {
        d.put(a, b, if (k + (f.t * 1.6) as usize) % 4 == 0 { 0x3c5444 } else { c });
    }
    d.bits(9, 0, &["...#...", "..###..", ".#####.", "..#.#.."].map(|r| &r[..6]), 0xffe8a0);
    g.blit(&d, x, y);
    glow(g, x as f32 + 12.0, y as f32 + 2.0, 7.0, 0xffe070, 0.3);
}

/// Plüschpanzer in Tarnfarben mit gelbem Stern
fn plush(g: &mut Img, x: i32, y: i32) {
    let mut d = Img::new(32, 24);
    d.ell(14.0, 14.5, 11.0, 5.0, 0x4c7c40);
    d.ell(14.0, 8.5, 7.5, 5.5, 0x78a858);
    d.ell(6.0, 16.0, 4.0, 3.0, 0x6c9850);
    d.ell(22.0, 16.0, 4.0, 3.0, 0x6c9850);
    d.line((7.0, 8.0), (2.0, 6.0), 0x78a858);
    d.line((7.0, 9.0), (2.0, 7.0), 0x4c7c40);
    d.line((7.0, 10.0), (2.0, 8.0), 0x4c7c40);
    for (a, b, w, h, c) in [(8, 5, 4, 2, 0x2c4430), (17, 10, 4, 2, 0x2c4430), (10, 16, 5, 2, 0x2c4430), (18, 15, 3, 2, 0xa8c078), (9, 11, 3, 2, 0xa8c078)] {
        d.rect(a, b, w, h, c);
    }
    d.outline(OUT);
    d.bits(13, 6, &["..#..", "#####", ".###.", ".#.#."], 0xffe040);
    g.blit(&d, x, y);
}

const KEYS_W: i32 = 59;

/// Tastatur mit vier Reihen. Die Leertaste liegt bei der Figur, von uns aus also oben.
/// Elfins ist schwarz mit grauen Randtasten und eisblauem Licht, Alyas hell.
fn keyboard(g: &mut Img, f: &Frame, x: i32, y: i32) {
    const N: i32 = 14;
    let e = f.who == Who::Elfin;
    g.boxed(x, y, KEYS_W, 14, if e { 0x101118 } else { 0xd8d4dc });
    // Reihe und Spalte aus Sicht der Figur: Reihe 0 mit der Leertaste, Spalte 0 links von ihr
    for r in 0..4 {
        for i in 0..N {
            let kx = x + 2 + (N - 1 - i) * 4;
            let yy = y + 1 + r * 3;
            let space = r == 0 && (4..9).contains(&i);
            // Leertaste durchgehend, sonst ein Spalt zwischen den Tasten
            let w = if space && i > 4 { 4 } else { 3 };
            if !e {
                g.rect(kx, yy + 1, w, 1, if space { 0x645c78 } else { 0xf4f0f6 });
                g.rect(kx, yy + 2, w, 1, if space { 0x4c4660 } else { 0x9890a4 });
                continue;
            }
            let grey = i == 0 || i == N - 1 || (r == 0 && !space && i != 9) || (r == 1 && i == N - 2);
            // Licht unter jeder Taste, beim Tippen blitzen einzelne auf
            let hit = f.mood == Mood::Type && rnd(i + (f.t * 6.5) as i32 * 17, r) % 11 == 0;
            let cap = if space { 0x9aa2ba } else if hit { 0xc8f0ff } else if grey { 0xb4b2bc } else { 0x565a6c };
            g.rect(kx, yy, w, 2, cap);
            if !hit {
                g.rect(kx, yy + 1, w, 1, if space { 0x7c84a0 } else if grey { 0x8c8a96 } else { 0x3e4252 });
            }
            g.rect(kx, yy + 2, w, 1, if space { 0x3c7c98 } else { 0x1c3a4c });
            if !space {
                g.put(kx + 1, yy + 2, if hit { 0xffffff } else { 0x5cacc8 });
            }
        }
    }
}

/// Grauer Sherman mit weißem Stern und Winteranstrich
fn sherman(g: &mut Img, x: i32, y: i32) {
    let mut d = Img::new(34, 24);
    // Maschinengewehr auf dem Turm
    d.rect(12, 3, 8, 1, 0x54585c);
    d.rect(17, 4, 2, 3, 0x40444a);
    // Turm und Rohr
    d.poly(&[(11.0, 7.0), (22.0, 7.0), (25.0, 9.0), (25.0, 13.0), (10.0, 13.0), (9.0, 10.0)], 0x747a7c);
    d.rect(12, 7, 10, 1, 0x9ca2a4);
    d.rect(1, 9, 9, 2, 0x6a7072);
    d.rect(1, 9, 8, 1, 0x949a9c);
    // Wanne
    d.poly(&[(6.0, 13.0), (27.0, 13.0), (29.0, 17.0), (3.0, 17.0)], 0x666c6e);
    d.rect(6, 13, 21, 1, 0x8c9294);
    // Ketten
    d.rect(4, 17, 24, 4, 0x34363a);
    d.rect(5, 21, 22, 1, 0x34363a);
    // abgewetzte weiße Farbe
    for (a, b, w) in [(11, 11, 3), (23, 10, 2), (7, 15, 4), (24, 14, 3), (15, 16, 3), (4, 16, 2), (5, 10, 2)] {
        d.rect(a, b, w, 1, 0xc8ced0);
    }
    d.outline(OUT);
    for k in 0..6 {
        d.rect(5 + k * 4, 18, 2, 2, 0x84888c);
    }
    // Aufschrift an der Wanne
    for a in [12, 14, 15, 17, 19, 20, 22] {
        d.put(a, 15, 0xf0f2f4);
    }
    d.bits(16, 8, &["..#..", "#####", ".###.", ".#.#."], 0xfafafa);
    g.blit(&d, x, y);
}

/// Flacher Monitor, leicht zur Figur gedreht: links näher und darum etwas höher.
fn monitor(g: &mut Img, f: &Frame, x: i32, y: i32) {
    let (x, y) = (x + 1, y - 2);
    let mut s = Img::new(SW, SH);
    screen(&mut s, f);
    // Standfuß
    // Mitgedreht wie der Bildschirm: links näher bei uns, also tiefer, nach rechts hinten ansteigend
    // Große eckige Platte: die lange Kante läuft wie der Bildschirm nach rechts hinten, die kurze nach rechts vorn
    let mut foot = Img::new(21, 11);
    for i in 0..19 {
        // obere und untere Kante der Platte in dieser Spalte
        let top = if i < 15 { 4 - i * 4 / 15 } else { i - 14 };
        let low = if i < 4 { 4 + i } else { 7 - (i - 4) * 4 / 15 };
        foot.rect(i + 1, 1 + top, 1, low - top + 1, 0x4c4860);
        foot.put(i + 1, 1 + top, 0x6c6884);
        // vorn die schmale Kante
        foot.put(i + 1, 2 + low, 0x2c283c);
    }
    foot.outline(OUT);
    // Schatten auf der Platte des Tischs
    for i in 4..20 {
        g.mix(x + 8 + i, y + SH + 9 - (i - 4) * 4 / 15, 0x0c0a16, 0.3);
    }
    g.blit(&foot, x + 8, y + SH - 1);
    // Der Hals: schmale dunkle Seite links, hellere Vorderseite, oben im Schatten des Bildschirms
    g.rect(x + 15, y + SH - 2, 8, 6, OUT);
    g.rect(x + 16, y + SH - 2, 2, 5, 0x34304a);
    g.rect(x + 18, y + SH - 2, 4, 5, 0x5c5874);
    g.rect(x + 18, y + SH - 2, 4, 2, 0x34304a);
    // Gehäusekante hinten links
    g.rect(x - 2, y + 2, 2, SH - 4, OUT);
    g.rect(x - 1, y + 2, 1, SH - 4, 0x4c4860);
    // Die Bildfläche wird nach rechts in gleichmäßigen Stufen niedriger. Zeilen werden zur Mitte
    // hin verschoben statt skaliert, so geht keine Textzeile verloren.
    let mid = SH / 2;
    let bg = s.px[(6 * SW + 3) as usize];
    for i in 0..SW {
        let inset = (i * 3 / SW) as f32;
        let mut seen = [false; SH as usize];
        for k in 0..SH {
            // von der Mitte nach außen, der Rahmen zuletzt
            let sy = if k % 2 == 0 { mid - 1 - k / 2 } else { mid + k / 2 };
            let v = (sy as f32 + 0.5 - mid as f32) / mid as f32;
            let dy = sy - (v * inset).round() as i32;
            let c = s.px[(sy * SW + i) as usize];
            if c != bg || !seen[dy as usize] {
                seen[dy as usize] = true;
                g.put(x + i, y + dy, u32::from_be_bytes([0, c[0], c[1], c[2]]));
            }
        }
    }
    if f.mood != Mood::Sleep {
        glow(g, x as f32 + 30.0, (y + mid) as f32, 32.0, if f.who == Who::Elfin { 0x78e498 } else { 0x78c8e8 }, 0.08);
    }
}

/// Bildfläche mit Rahmen
const SW: i32 = 39;
const SH: i32 = 36;

fn screen(g: &mut Img, f: &Frame) {
    let e = f.who == Who::Elfin;
    let (x, y, w, h) = (0, 0, SW, SH);
    g.rect(x, y, w, h, OUT);
    g.rect(x + 1, y + 1, w - 2, h - 2, 0x54506a);
    let bg = match (f.mood, e) {
        (Mood::Error, _) => 0x48182c,
        (Mood::Sleep, _) => 0x10121e,
        _ if f.place == Place::NightCity => 0x1c0c34,
        _ if f.place == Place::BladeRunner => 0x241808,
        (_, true) => 0x0a2016,
        _ => 0x16344a,
    };
    g.rect(x + 2, y + 2, w - 4, h - 5, bg);
    // Betriebslämpchen
    g.put(x + w - 4, y + h - 3, if f.mood == Mood::Sleep { 0xf0a040 } else { 0x78f0a0 });
    if f.mood == Mood::Sleep {
        // Bildschirmschoner
        let u = f.t * 6.0;
        let tri = |v: f32, m: f32| m - (v % (2.0 * m) - m).abs();
        g.boxed(x + 3 + tri(u, 25.0) as i32, y + 4 + tri(u * 0.6, 22.0) as i32, 7, 5, 0x8c7cc0);
        return;
    }
    let pal: [C; 5] = if f.place == Place::NightCity {
        [0x28e8f0, 0xf8e828, 0xff3c98, 0xf4f0ff, 0x9c60f0]
    } else if f.place == Place::BladeRunner {
        [0xf0a040, 0xf8d090, 0x48b8b0, 0xd86838, 0xb87830]
    } else if e && f.style == Style::DeusEx {
        [0xe8c860, 0xc8ccc8, 0x8c9490, 0xf4e8b0, 0x78a878]
    } else if e { [0x78e498, 0x40b870, 0xb8f8c4, 0xe8788c, 0x2c8450] } else { [0x78c8e8, 0xe8a090, 0xf4e8d8, 0x7cd8b0, 0xb898e0] };
    let speed = match f.mood {
        Mood::Type => 5.0,
        Mood::Read => 9.0,
        _ => 0.0,
    };
    let sc = f.t * speed;
    let first = sc as i32;
    for l in 0..9 {
        let ln = l + first;
        let r = rnd(ln, 21);
        let yy = y + 5 + l * 3;
        g.put(x + 4, yy, 0x4c7088);
        if r % 7 == 0 {
            continue;
        }
        let mut px = x + 7 + (r % 3) as i32 * 3;
        // Die letzte Zeile wird gerade getippt
        let end = if f.mood == Mood::Type && l == 8 { x + 7 + ((sc.fract()) * 28.0) as i32 } else { x + w - 4 };
        for k in 0..4 {
            let n = 3 + (r >> (k * 5 + 3)) as i32 % 6;
            let stop = (px + n).min(end);
            if stop > px {
                g.rect(px, yy, stop - px, 1, pal[(r >> (k * 3 + 1)) as usize % 5]);
            }
            px += n + 2;
        }
    }
    match f.mood {
        Mood::Done => {
            let pop = (f.since * 6.0).min(1.0);
            let s = (9.0 * pop) as i32;
            let (mx, my) = (x + w / 2, y + h / 2);
            g.rect(mx - s, my - s, s * 2, s * 2, 0x12283a);
            g.bits(mx - 7, my - 5, &["............##", "...........###", "..........###.", ".##......###..", ".###....###...", "..###..###....", "...######.....", "....####......", ".....##......."], 0x5cf0b0);
        }
        Mood::Error => g.bits(x + 14, y + 13, &["##......##", ".##....##.", "..##..##..", "...####...", "....##....", "...####...", "..##..##..", ".##....##.", "##......##"], 0xff7088),
        Mood::Ask => {
            if (f.t * 2.5) as i32 % 2 == 0 {
                g.boxed(x + 6, y + 11, 26, 14, 0xf4e8d8);
                g.rect(x + 10, y + 15, 18, 1, 0x605878);
                g.rect(x + 10, y + 20, 7, 3, 0x58b888);
                g.rect(x + 21, y + 20, 7, 3, 0xd86878);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- Figur

struct Look {
    hair: C,
    hair_lt: C,
    hair_dk: C,
    skin: C,
    skin_dk: C,
    /// Schatten unter dem Pony
    skin_sh: C,
    iris: C,
    iris_dk: C,
    cloth: C,
    cloth_dk: C,
}

const ALYA: Look = Look {
    hair: 0xdcd6ec,
    hair_lt: 0xfaf6ff,
    hair_dk: 0xa8a0c8,
    skin: 0xfee2d6,
    skin_dk: 0xeeb4ac,
    skin_sh: 0xf8cec4,
    iris: 0x4cb4ec,
    iris_dk: 0x2454a4,
    cloth: 0xf2ecf2,
    cloth_dk: 0xc4b8d0,
};

const ELFIN: Look = Look {
    hair: 0x282a38,
    hair_lt: 0x4a5268,
    hair_dk: 0x171822,
    skin: 0xf6dcd8,
    skin_dk: 0xd8a4ac,
    skin_sh: 0xe4bcc0,
    iris: 0x8ccc94,
    iris_dk: 0x34644c,
    cloth: 0x4a5ca0,
    cloth_dk: 0x303c72,
};

/// Elfin mit dunklerer Haut, sonst gleich
const ELFIN_TAN: Look = Look { skin: 0xdaae98, skin_dk: 0xa87666, skin_sh: 0xc09080, ..ELFIN };

fn look(f: &Frame) -> &'static Look {
    match (f.who, f.tan) {
        (Who::Alya, _) => &ALYA,
        (Who::Elfin, false) => &ELFIN,
        (Who::Elfin, true) => &ELFIN_TAN,
    }
}

/// Elfins Haar wird zu den Spitzen hin aschig; `u` läuft von 0 (Schulter) bis 1 (Spitzen)
fn ash(c: C, u: f32) -> C {
    let u = u.clamp(0.0, 1.0) * 0.55;
    let k = |sh: u32| {
        let (a, b) = ((c >> sh & 255) as f32, (0x76746c >> sh & 255) as f32);
        ((a + (b - a) * u) as u32) << sh
    };
    k(16) | k(8) | k(0)
}

/// Eine gewellte Strähne von oben nach unten, die Spitze biegt nach außen
fn lock(s: &mut Img, (x, y): (f32, f32), len: f32, w: f32, d: f32, sway: f32, col: impl Fn(f32) -> C) {
    let n = len as i32;
    for k in 0..=n {
        let u = k as f32 / len;
        let wave = (u * 7.0 + x * 0.7).sin() * 1.1;
        let cx = x + wave + d * u * u * u * 5.0 + sway * u;
        let r = (w * (1.0 - u * u)).max(0.5);
        let (a, b) = ((cx - r).round() as i32, (cx + r).round() as i32);
        s.rect(a, y as i32 + k, (b - a).max(1), 1, col(u));
    }
}

/// Hüpfer bei „fertig“ und ruhiges Atmen.
fn bob(f: &Frame) -> i32 {
    match f.mood {
        Mood::Done if f.since < 1.2 => -((f.since * 9.0).sin().abs() * 3.0) as i32,
        Mood::Type => ((f.t * 5.0) as i32) % 2,
        Mood::Sleep => 4 + i32::from((f.t * 1.1).sin() > 0.0),
        _ => i32::from((f.t * 1.7).sin() > 0.2),
    }
}

/// Um so viel sitzt die Figur höher, damit Oberkörper und Taille über dem Tisch zu sehen sind
const LIFT: i32 = 5;

fn stool(g: &mut Img, cx: i32) {
    g.rect(cx - 1, 106, 3, 12, 0x4a4660);
    g.rect(cx - 13, 118, 27, 2, 0x4a4660);
    for x in [-14, 11] {
        g.boxed(cx + x, 119, 5, 4, 0x34304a);
    }
}

fn chair(g: &mut Img, f: &Frame, cx: i32) {
    let e = f.who == Who::Elfin;
    g.boxed(cx - 20, 50, 41, 52, if e { 0x2c4038 } else { 0x5c3048 });
    g.rect(cx - 18, 52, 37, 2, if e { 0x48685a } else { 0x8c4c64 });
}

/// Alyas Rock, Beine und Schuhe unter dem Tisch
fn legs(g: &mut Img, f: &Frame, cx: i32) {
    stool(g, cx);
    let mut s = Img::new(40, 24);
    let c = 20;
    for d in [-1i32, 1] {
        // Beine baumeln abwechselnd
        let sw = if f.mood == Mood::Sleep { 0.0 } else { (f.t * 1.8 + d as f32 * 1.2).sin() * 1.6 };
        let (kx, fx) = ((c + d * 4) as f32, (c + d * 4) as f32 + sw);
        let (leg, leg2, shoe, sole) = (0x3c3648, 0x2a2536, 0x7c4c38, 0xc89070);
        for k in 0..12 {
            let x = (kx + (fx - kx) * k as f32 / 11.0).round() as i32;
            let w = 3;
            s.rect(x - 1, 4 + k, w, 1, leg);
            s.put(x - 1, 4 + k, leg2);
        }
        let x = fx.round() as i32;
        s.rect(x - 2, 16, 6, 3, shoe);
        s.rect(x - 2, 18, 6, 1, sole);
    }
    // Karierter Faltenrock
    let (cloth, fold, band) = (0x9c7458, 0x6c4c3c, 0xd0ac88);
    s.poly(&[(c as f32 - 9.0, 0.0), (c as f32 + 9.0, 0.0), (c as f32 + 11.0, 8.0), (c as f32 - 11.0, 8.0)], cloth);
    for x in (c - 9..c + 10).step_by(4) {
        s.rect(x, 1, 1, 8, fold);
    }
    s.rect(c - 10, 4, 21, 1, band);
    s.rect(c - 11, 8, 23, 1, fold);
    s.outline(OUT);
    g.blit(&s, cx - 20, 104);
}

/// Alyas Haar, Oberkörper und Kopf
fn person(g: &mut Img, f: &Frame, cx: i32) {
    let l = look(f);
    let b = bob(f);
    chair(g, f, cx);
    // Körper und Kopf je als eigenes Bild, damit beide eine saubere Kontur bekommen
    const S: i32 = 80;
    let o = S / 2;
    let of = o as f32;
    let sway = (f.t * 1.2).sin() * 0.8;

    // endet hinter der Tischplatte, den Rest zeichnet legs()
    let mut s = Img::new(S, 80);
    // Hinterhaar: lang, fällt neben die Schultern
    let hw = 18.0;
    s.ell(of, 34.0, hw - 1.0, 17.0, l.hair_dk);
    s.poly(&[(of - hw + 1.0, 34.0), (of + hw - 1.0, 34.0), (of + hw + 2.0 + sway, 72.0), (of + hw - 5.0, 78.0), (of - hw + 5.0, 78.0), (of - hw - 2.0 + sway, 72.0)], l.hair_dk);
    for dx in [-1.0f32, 1.0] {
        let x0 = of + dx * (hw - 3.0);
        s.poly(&[(x0 - 2.5, 40.0), (x0 + 2.5, 40.0), (x0 + 3.0 + sway, 70.0), (x0 + dx * 1.0 + sway, 76.0), (x0 - 2.0 + sway, 70.0)], l.hair);
        s.line((x0, 44.0), (x0 + sway + 0.5, 66.0), l.hair_lt);
    }
    s.outline(OUT);
    g.blit(&s, cx - o, 28 + b - LIFT);

    // Oberkörper
    let mut s = Img::new(S, 60);
    // Schmale, runde Schultern, hohe Taille, darunter schwingt der Rock aus
    let p = |x: f32, y: f32| (of + x, y);
    s.poly(&[p(-3.0, 14.0), p(3.0, 14.0), p(7.0, 15.5), p(8.5, 18.0), p(8.0, 22.0), p(6.5, 25.0), p(4.6, 28.5), p(5.0, 30.0), p(-5.0, 30.0), p(-4.6, 28.5), p(-6.5, 25.0), p(-8.0, 22.0), p(-8.5, 18.0), p(-7.0, 15.5)], l.cloth);
    s.poly(&[p(-4.8, 29.5), p(4.8, 29.5), p(7.5, 33.0), p(10.0, 40.0), p(-10.0, 40.0), p(-7.5, 33.0)], 0x9c7458);
    for d in [-1.0f32, 1.0] {
        s.line(p(d * 7.5, 22.0), p(d * 4.5, 28.0), l.cloth_dk);
        // Falten im Schoß
        let fold = 0x6c4c3c;
        s.line(p(d * 2.0, 31.0), p(d * 3.0, 40.0), fold);
        s.line(p(d * 4.5, 31.0), p(d * 7.0, 40.0), fold);
    }
    // Hals
    s.rect(o - 1, 8, 3, 8, l.skin);
    s.rect(o - 1, 11, 3, 2, l.skin_dk);
    // Strickmuster, Bund, Schal
    for y in [20, 23, 26] {
        for x in (-4..=4).step_by(2) {
            s.put(o + x + y % 2, y, 0xe0d8e4);
        }
    }
    s.rect(o - 4, 29, 9, 1, 0x5c3c30);
    s.ell(of, 15.0, 6.6, 3.0, 0xc89cd8);
    s.ell(of, 14.2, 5.4, 1.9, 0xe4c4ec);
    s.poly(&[p(1.0, 17.0), p(4.0, 17.0), p(4.5 + sway, 26.0), p(1.5 + sway, 26.0)], 0xd4aee0);
    s.line(p(2.5, 18.0), p(3.0 + sway, 25.0), 0xb080c4);
    for k in 0..2 {
        s.put(o + 2 + k * 2 + sway as i32, 27, 0xd4aee0);
    }
    s.outline(OUT);
    g.blit(&s, cx - o, 66 + b - LIFT);
    head(g, f, l, cx, b);
}

fn head(g: &mut Img, f: &Frame, l: &Look, cx: i32, b: i32) {
    // Kopfneigung: verschiebt den ganzen Kopf
    let (tx, ty) = match f.mood {
        Mood::Think => (1, 0),
        Mood::Read | Mood::Type => (-1, 1),
        _ => (0, 0),
    };
    let mut s = head_only(f, l, true);
    s.outline(OUT);
    g.blit(&s, cx - s.w / 2 + tx, 24 + b + ty - LIFT);
    mark(g, f, cx + 17 + tx, 24 + 42 + b + ty - LIFT - 13);
}

/// Kopf ohne Kontur, Mitte in der Bildmitte, Augen auf Höhe 42; `horned`: mit Elfins Hörnern
fn head_only(f: &Frame, l: &Look, horned: bool) -> Img {
    let e = f.who == Who::Elfin;
    const S: i32 = 80;
    let o = S / 2;
    let c = o as f32;
    let m = 42; // Augenhöhe im Bild
    // Zum Bildschirm gedreht: Augen, Nase, Mund und Brille rücken nach links
    // Elfins räumliche Figur dreht den Kopf selbst
    let turn = if at_screen(f) && !e { -2 } else { 0 };
    let mf = m as f32;
    let mut s = Img::new(S, 70);

    let xmas = f.style == Style::Xmas;
    // Weihnachten: hell mit Geweih am Haarreif, dunkel mit Weihnachtsmütze
    let (band, santa) = (xmas && !f.tan, xmas && f.tan);
    let cap = f.style.cap();
    if e {
        // große Locke, steht als Bogen zwischen den Hörnern
        let sw = (f.t * 1.5).sin() * 0.7;
        for k in 0..if xmas || cap || f.style == Style::Xmas2 { 0 } else { 24 } {
            let u = k as f32 / 23.0;
            let a = 3.5 - u * 3.9;
            let r = 1.3 - u * 0.7;
            s.ell(c + 0.5 + a.cos() * 5.2 + sw * u, mf - 24.0 - a.sin() * 7.0, r, r, l.hair);
        }
    }
    if e {
        // Geweih
        for d in if band { [-1.0f32, 1.0].as_slice() } else { &[] } {
            for (a, bb) in [((13.0, -12.0), (20.0, -28.0)), ((16.0, -19.0), (25.0, -23.0)), ((18.0, -23.0), (15.0, -31.0))] {
                for k in -1..=1 {
                    let k = k as f32;
                    s.line((c + d * a.0 + k, mf + a.1), (c + d * bb.0 + k, mf + bb.1), if k * d > 0.0 { 0xa02038 } else { 0xe03c50 });
                }
            }
        }
        // spitze Ohren, unter der Haube nicht zu sehen
        for d in if cap { [].as_slice() } else { &[-1.0f32, 1.0] } {
            let tw = if f.mood == Mood::Ask || (f.t * 0.4).fract() < 0.03 { -2.0 } else { 0.0 };
            s.poly(&[(c + d * 11.0, mf - 1.0), (c + d * 24.0, mf - 1.0 + tw), (c + d * 11.0, mf + 5.0)], l.skin);
            s.line((c + d * 13.0, mf + 1.0), (c + d * 20.0, mf + tw * 0.7), l.skin_dk);
        }
    }
    // Gesicht
    // Elfins Kinn läuft wie bei ihrem Modell in einem sanften V zusammen, Alyas ist rund
    let (jaw, tip) = if e { ((9.3, 7.3), (1.2, 11.4)) } else { ((9.0, 8.0), (2.0, 11.0)) };
    let shape = [(c - 12.0, mf - 12.0), (c + 12.0, mf - 12.0), (c + 12.5, mf + 3.0), (c + jaw.0, mf + jaw.1), (c + tip.0, mf + tip.1), (c - tip.0, mf + tip.1), (c - jaw.0, mf + jaw.1), (c - 12.5, mf + 3.0)];
    s.poly(&shape, l.skin);
    // Schatten unter dem Pony
    s.rect(o - 12, m - 6, 25, 3, l.skin_sh);
    eyes(&mut s, f, l, o + turn, m);
    // Haarkappe
    s.ell(c, mf - 7.0, 15.5, 13.0, l.hair);
    // Gesicht unter der Kappe wieder freistellen: alles unterhalb der Ponylinie
    let fringe: &[(f32, f32)] = if e {
        &[(-15.0, -7.0), (-12.5, 2.0), (-10.0, -5.0), (-7.0, -3.0), (-3.0, -6.0), (0.5, 4.0), (2.5, -5.0), (7.0, -3.0), (10.0, -5.0), (12.5, 2.0), (15.0, -7.0)]
    } else {
        &[(-15.0, -7.0), (-12.5, 1.0), (-10.0, -6.0), (-6.5, -4.0), (-2.5, -8.0), (0.5, 0.0), (3.5, -7.0), (8.0, -4.0), (10.5, -6.0), (12.5, 1.0), (15.0, -7.0)]
    };
    let mut face = Img::new(S, 70);
    face.poly(&shape, l.skin);
    face.rect(o - 12, m - 6, 25, 3, l.skin_sh);
    eyes(&mut face, f, l, o + turn, m);
    for y in m - 8..m + 12 {
        for x in o - 13..=o + 13 {
            let i = (y * S + x) as usize;
            if face.px[i][3] > 0 {
                s.px[i] = face.px[i];
            }
        }
    }
    let mut p: Vec<(f32, f32)> = fringe.iter().map(|q| (c + q.0, mf + q.1)).collect();
    p.push((c + 13.0, mf - 13.0));
    p.push((c - 13.0, mf - 13.0));
    s.poly(&p, l.hair);
    // Kanten der Ponysträhnen
    for q in fringe.windows(2) {
        if q[1].1 > q[0].1 {
            s.line((c + q[0].0, mf + q[0].1 - 2.0), (c + q[1].0, mf + q[1].1), l.hair_dk);
        }
    }
    // Seitensträhnen vor dem Gesicht
    let sw = (f.t * 1.2 - 0.6).sin() * 0.8;
    for d in [-1.0f32, 1.0] {
        s.poly(&[(c + d * 11.0, mf - 8.0), (c + d * 16.0, mf - 6.0), (c + d * 16.5, mf + 8.0), (c + d * 14.0 + sw, mf + 18.0), (c + d * 12.0, mf + 8.0)], l.hair);
        s.line((c + d * 12.0, mf - 4.0), (c + d * 12.5, mf + 9.0), l.hair_dk);
        s.line((c + d * 14.5, mf - 4.0), (c + d * 14.5, mf + 9.0), if e { 0x8cc87c } else { l.hair_lt });
        if e {
            s.poly(&[(c + d * 11.0, mf - 11.0), (c + d * 14.0, mf - 9.0), (c + d * 14.5, mf + 6.0), (c + d * 12.0, mf + 13.0), (c + d * 12.5, mf + 2.0)], 0x5c9c60);
            s.line((c + d * 13.0, mf - 7.0), (c + d * 13.5, mf + 7.0), 0x8cc87c);
        }
    }
    // Glanz
    for (x, y, w) in [(-9, -13, 5), (-3, -14, 4), (3, -14, 6), (-11, -12, 2), (9, -13, 2)] {
        s.rect(o + x, m + y, w, 1, l.hair_lt);
    }
    if e {
        // Haarreif, grün-weiß geringelt
        for i in if band { -14..=14i32 } else { 0..=-1 } {
            let u = i as f32 / 15.5;
            let y = mf - 5.0 - 13.0 * (1.0 - u * u).sqrt();
            let col = if (i + 60) / 3 % 2 == 0 { 0x4cac50 } else { 0xf0f4ec };
            s.rect(o + i, y as i32, 1, 3, col);
        }
        // Rollassel als Haarklammer
        let bug = m - if band { 11 } else if f.style == Style::Xmas2 { 10 } else { 12 };
        s.rect(o + 5, bug, 8, 4, 0x0c0c12);
        s.rect(o + 6, bug, 6, 1, 0x70748c);
        for k in 0..3 {
            s.put(o + 6 + k * 2, bug + 4, 0x0c0c12);
            s.put(o + 7 + k * 2, bug + 2, 0x3c4050);
        }
        s.put(o + 4, bug - 1, 0x0c0c12);
        if f.style == Style::Xmas2 {
            // unter dem Pelzrand im dunklen Haar: hellerer Panzer
            s.rect(o + 5, bug + 1, 8, 3, 0x3c4258);
            s.rect(o + 6, bug + 1, 5, 1, 0x8c94b0);
            s.rect(o + 9, bug + 2, 1, 2, 0x14141c);
        }
        // Schaltkreis-Tattoo
        s.bits(o - 9 + turn / 2, m + 5, &["#..", "##.", ".##"], 0x5cb878);
        if f.style == Style::DeusEx {
            // Sonnenbrille; bei manchen Gesichtern rutscht sie auf die Nase, damit man die Augen sieht
            let (o, c) = (o + turn, c + turn as f32);
            let y = m + if matches!(f.face, Face::Surprised | Face::Shy | Face::Sad | Face::Curious) { 4 } else { 0 };
            s.rect(o - 11, y, 23, 2, 0x08080c);
            s.poly(&[(c - 11.0, y as f32), (c - 1.0, y as f32), (c - 2.0, y as f32 + 4.0), (c - 5.0, y as f32 + 6.0), (c - 9.0, y as f32 + 5.0)], 0x0c0c12);
            s.poly(&[(c + 11.0, y as f32), (c + 1.0, y as f32), (c + 2.0, y as f32 + 4.0), (c + 5.0, y as f32 + 6.0), (c + 9.0, y as f32 + 5.0)], 0x0c0c12);
            s.rect(o - 9, y + 1, 4, 1, 0x6c7488);
            s.rect(o + 3, y + 1, 4, 1, 0x6c7488);
            // Lichtreflex wandert über die Gläser
            let gl = (f.t * 14.0) as i32 % 60;
            for k in 0..4 {
                let gx = o - 11 + gl - k;
                if gl < 22 && s.px[((y + 1 + k) * S + gx) as usize] == rgb(0x0c0c12) {
                    s.put(gx, y + 1 + k, 0xe0f0ff);
                }
            }
        }
        if santa {
            // Mütze zwischen den Hörnern, der Zipfel fällt vor das rechte
            s.poly(&[(c - 11.0, mf - 16.0), (c - 7.0, mf - 24.0), (c, mf - 28.0), (c + 7.0, mf - 27.0), (c + 12.0, mf - 21.0), (c + 10.0, mf - 16.0)], 0xc02840);
            s.line((c - 6.0, mf - 23.0), (c + 1.0, mf - 26.0), 0xe04c5c);
            for i in -12..=11i32 {
                let u = i as f32 / 13.0;
                let y = (mf - 13.0 - 5.0 * (1.0 - u * u).sqrt()) as i32;
                s.rect(o + i, y, 1, 4, 0xf6f2f8);
                s.put(o + i, y + 3, 0xc8c4d8);
            }
        }
        if horned {
            horns(&mut s, f, c, mf);
        }
        if cap {
            tanker_cap(&mut s, f, o, m);
            if f.style == Style::Goggles {
                goggles(&mut s, f, o, m);
            }
        }
        if santa {
            let sw = (f.t * 1.2).sin() * 0.8;
            s.poly(&[(c + 5.0, mf - 28.0), (c + 12.0, mf - 25.0), (c + 17.0, mf - 19.0), (c + 19.0 + sw, mf - 11.0), (c + 15.0 + sw, mf - 11.0), (c + 12.0, mf - 18.0), (c + 6.0, mf - 21.0)], 0xc02840);
            s.line((c + 7.0, mf - 22.0), (c + 13.0, mf - 18.0), 0x8c1830);
            s.line((c + 13.0, mf - 18.0), (c + 15.5 + sw, mf - 12.0), 0x8c1830);
            s.ell(c + 17.5 + sw, mf - 9.0, 2.8, 2.8, 0xf6f2f8);
            s.put(o + 18, m - 7, 0xc8c4d8);
        }
        for d in if band { [-1, 1].as_slice() } else { &[] } {
            s.rect(o + d * 13 - 1, m - 14, 3, 3, 0xf0c050);
            s.put(o + d * 13, m - 12, 0x8c5c20);
        }
    } else {
        // Ahoge und rote Schleife
        let a = (f.t * 1.9).sin() * 1.5 + if f.mood == Mood::Ask { -2.0 } else { 0.0 };
        for k in 0..14 {
            let u = k as f32 / 13.0;
            let (ax, ay) = (c + u * 9.0, mf - 19.0 - (u * 3.6).sin() * 5.0 + a * u);
            s.rect(ax as i32, ay as i32, 2, 2, if k % 5 == 2 { l.hair_lt } else { l.hair });
        }
        let r = (o - 15, m - 10);
        s.poly(&[(r.0 as f32, r.1 as f32), (r.0 as f32 - 6.0, r.1 as f32 - 4.0), (r.0 as f32 - 6.0, r.1 as f32 + 3.0)], 0xc83858);
        s.poly(&[(r.0 as f32, r.1 as f32), (r.0 as f32 + 5.0, r.1 as f32 - 4.0), (r.0 as f32 + 5.0, r.1 as f32 + 3.0)], 0xe85070);
        s.rect(r.0 - 1, r.1 - 1, 2, 3, 0x982040);
        s.line((r.0 as f32 - 1.0, r.1 as f32 + 2.0), (r.0 as f32 - 4.0 + sw, r.1 as f32 + 11.0), 0xc83858);
        s.line((r.0 as f32, r.1 as f32 + 2.0), (r.0 as f32 - 1.0 + sw, r.1 as f32 + 12.0), 0xe85070);
    }
    brows(&mut s, f, o + turn, m);
    s
}

/// Technik-Hörner mit grüner Leuchtlinie und Tausendfüßler, vor dem Haar
fn horns(s: &mut Img, f: &Frame, c: f32, mf: f32) {
    // Unten außen, dann senkrecht nach oben
    let lit = if (f.t * 2.0).sin() > -0.7 { 0x68f068 } else { 0x38a048 };
    for d in [-1.0f32, 1.0] {
        s.poly(&[(c + d * 17.0, mf - 9.0), (c + d * 17.0, mf - 14.0), (c + d * 11.0, mf - 21.0), (c + d * 11.0, mf - 40.0), (c + d * 7.0, mf - 38.0), (c + d * 7.0, mf - 18.0), (c + d * 14.0, mf - 8.0)], 0x3c424c);
        s.line((c + d * 11.0, mf - 39.0), (c + d * 11.0, mf - 21.0), 0x8c949c);
        s.line((c + d * 9.0, mf - 37.0), (c + d * 9.0, mf - 20.0), lit);
        s.line((c + d * 9.0, mf - 20.0), (c + d * 16.0, mf - 11.0), lit);
    }
    // Tausendfüßler kriecht ums linke Horn
    for k in 0..15 {
        let y = mf - 36.0 + k as f32;
        let x = c - 9.0 + (k as f32 * 0.6 + f.t * 1.5).sin() * 3.0;
        s.rect(x as i32 - 1, y as i32, 2, 1, 0x2f9c50);
        if k % 2 == 0 {
            s.put(x as i32 - 3, y as i32, 0x78e080);
            s.put(x as i32 + 2, y as i32, 0x78e080);
        }
    }
}

/// Gepolsterte Lederhaube mit Ohrenklappen; das Gesicht bleibt frei, die Hörner ragen oben heraus
fn tanker_cap(s: &mut Img, f: &Frame, o: i32, m: i32) {
    const MID: C = 0x463836;
    const LT: C = 0x68554f;
    const DK: C = 0x2c2224;
    let sw = ((f.t * 1.2 - 0.6).sin() * 0.8).round() as i32;
    for i in -21..=21i32 {
        let a = i.abs();
        let u = i as f32 / 21.5;
        let top = m - 6 - (17.9 * (1.0 - u * u).sqrt()) as i32;
        // innen der Bogen über dem Pony, außen die Klappen bis zu den Schultern
        let end = if a <= 14 { m - 10 + (a * a * a) / 500 } else { m + 15 - (a - 17).abs() * 2 };
        for y in top..=end {
            let c = if y == top || (y == top + 1 && a < 12) {
                LT
            } else if y >= end - 1 && a <= 14 {
                // wulstiger Rand
                if y == end { DK } else { LT }
            } else if a == 20 || a == 21 {
                DK
            } else {
                MID
            };
            s.put(o + i, y, c);
        }
    }
    // Nähte zwischen den Polstern
    for x in [-13i32, -5, 5, 13] {
        for y in m - 22..m - 11 {
            let px = o + x * (y - m + 50) / 38;
            if s.px[(y * s.w + px) as usize] == rgb(MID) {
                s.put(px, y, DK);
                if s.px[(y * s.w + px + 1) as usize] == rgb(MID) {
                    s.put(px + 1, y, LT);
                }
            }
        }
    }
    for d in [-1, 1] {
        let (x, xf) = (o + d * 18, (o + d * 18) as f32);
        // Innenrand der Klappe
        s.rect(o + d * 15, m - 5, 1, 17, DK);
        // Hörmuschel
        s.ell(xf, m as f32, 4.2, 7.0, DK);
        s.ell(xf, m as f32 - 0.5, 3.2, 6.0, MID);
        s.rect(x - 1, m - 5, 2, 1, LT);
        s.rect(x - 2, m - 4, 1, 5, LT);
        s.rect(x - 2, m + 10, 5, 1, DK);
    }
    // offener Kinnriemen
    s.rect(o - 17 + sw, m + 14, 2, 6, 0xa06c40);
    s.rect(o - 17 + sw, m + 18, 2, 1, 0xf0d468);
}

/// Schutzbrille auf der Stirn: breites Band, schwarzer Rahmen, ein durchgehendes graues Glas
fn goggles(s: &mut Img, f: &Frame, o: i32, m: i32) {
    let top = m - 19;
    // Band, zu den Seiten hin etwas tiefer
    for i in -20..=20i32 {
        let y = top + 3 + (i.abs() - 13).max(0) / 3;
        s.rect(o + i, y, 1, 5, 0x1a1a20);
        s.put(o + i, y, 0x3c3e48);
    }
    for d in [-1, 1] {
        // heller Verschluss zwischen Band und Rahmen
        s.rect(o + d * 15, top + 3, 1, 5, 0xb4b8c0);
    }
    // je Zeile die halbe Breite des Rahmens
    for (j, w) in [11i32, 13, 14, 14, 14, 14, 14, 14, 13, 12, 10].into_iter().enumerate() {
        let y = top + j as i32;
        for i in -w..=w {
            let a = i.abs();
            // unten eine Aussparung für die Nase
            if (j == 10 && a < 3) || (j == 9 && a < 1) {
                continue;
            }
            let glass = (2..=8).contains(&j) && a <= w - 2 && !(j == 8 && a < 3) && !(j == 7 && a < 2);
            let c = if glass {
                // zwei schräge Spiegelstreifen, die langsam wandern
                let k = (i + j as i32 + (f.t * 3.0) as i32).rem_euclid(26);
                match k {
                    0..=2 | 5 => 0xe4e8ec,
                    _ if j < 4 => 0xa4a8ae,
                    _ => 0x82868e,
                }
            } else if j == 0 || j == 10 || (j == 9 && a < 3) {
                0x5a5c68
            } else {
                0x24242c
            };
            s.put(o + i, y, c);
        }
    }
    s.rect(o - 1, top, 3, 1, 0x0c0c12);
}

/// Schaut die Figur auf ihren Bildschirm?
fn at_screen(f: &Frame) -> bool {
    if matches!(f.face, Face::Shy | Face::Wink | Face::Happy | Face::Surprised) {
        return false;
    }
    match f.mood {
        Mood::Type | Mood::Read => true,
        // Beim Nachdenken geht der Blick nach oben und immer wieder zurück zum Text
        Mood::Think => f.t % 6.0 > 4.0,
        Mood::Idle => f.look == (0.0, 0.0) && f.t % 14.0 > 5.0,
        _ => false,
    }
}

/// Brauen über dem Pony: sie tragen den größten Teil des Ausdrucks
fn brows(s: &mut Img, f: &Frame, o: i32, m: i32) {
    let e = f.who == Who::Elfin;
    // Höhe innen und außen für das linke und rechte Auge, minus ist höher
    let ((li, lo), (ri, ra)) = match f.face {
        Face::Asleep => return,
        Face::Neutral => ((0, 0), (0, 0)),
        Face::Smile | Face::Happy | Face::Wink => ((-1, -1), (-1, -1)),
        Face::Proud => ((0, -1), (-1, -2)),
        Face::Focus => ((1, 0), (1, 0)),
        Face::Curious => ((0, 0), (-2, -2)),
        Face::Tricky => ((2, 0), (-2, -2)),
        Face::Surprised => ((-3, -2), (-3, -2)),
        Face::Annoyed => ((2, -1), (2, -1)),
        Face::Sad | Face::Shy | Face::Dizzy => ((-2, 1), (-2, 1)),
    };
    let (y, thick, col) = if e { (m - 5, 2, 0x08080c) } else { (m - 6, 1, 0x8278a8) };
    for (d, a, b) in [(-1, li, lo), (1, ri, ra)] {
        for k in 0..5 {
            let h = (a as f32 + (b - a) as f32 * k as f32 / 4.0).round() as i32;
            s.rect(o + d * (4 + k), y + h, 1, thick, col);
        }
    }
}

/// Kleines Zeichen neben dem Kopf: Schweißtropfen, Ärger, Funkeln …
fn mark(g: &mut Img, f: &Frame, x: i32, y: i32) {
    let k = (f.t * 2.5) as i32 % 2;
    let (rows, c, dy): (&[&str], C, i32) = match f.face {
        Face::Tricky => (&["..#.", ".##.", "####", "####", ".##."], 0x7cc8f8, k),
        Face::Annoyed => (&[".#.#.", "##.##", ".....", "##.##", ".#.#."], 0xf05068, k),
        Face::Proud if k == 0 => (&["..#..", "..#..", "#####", "..#..", "..#.."], 0xffe080, 0),
        Face::Proud => (&[".....", "..#..", ".###.", "..#..", "....."], 0xffe080, 0),
        Face::Curious if f.mood != Mood::Think => (&["###.", "...#", "..#.", "....", "..#."], 0xf4ecff, k),
        Face::Smile => (&["..##", "..#.", "..#.", "###.", "##.."], 0xa8e8b8, -k),
        _ => return,
    };
    let mut s = Img::new(9, 9);
    s.bits(2, 2, rows, c);
    s.outline(OUT);
    g.blit(&s, x, y + dy);
}

#[derive(Clone, Copy, PartialEq)]
enum Eye {
    Open,
    /// weit aufgerissen, kleine Iris
    Wide,
    /// so viele Zeilen vom Lid verdeckt, nach innen noch eine mehr
    Lid(i32, bool),
    Laugh,
    Shut,
    Cross,
}

fn eyes(s: &mut Img, f: &Frame, l: &Look, o: i32, m: i32) {
    let e = f.who == Who::Elfin;
    let blink = {
        let p = f.t % 4.3;
        p < 0.13 || (2.0..2.1).contains(&(f.t % 13.0))
    };
    let (lx, ly) = match f.mood {
        _ if f.face == Face::Shy => (1, 1),
        _ if f.face == Face::Sad => (0, 1),
        Mood::Type => (-1, 1),
        Mood::Read => (-1, if (f.t * 3.0) as i32 % 2 == 0 { 0 } else { 1 }),
        _ if at_screen(f) => (-1, 1),
        Mood::Think => (1, -1),
        _ => ((f.look.0 * 1.4).round() as i32, (f.look.1 * 1.2).round() as i32),
    };
    for d in [-1, 1] {
        let ex = o + d * 6;
        // Elfins Augen sind schon in Ruhe halb zu
        let half = if e { 1 } else { 2 };
        let eye = match f.face {
            Face::Asleep => Eye::Shut,
            Face::Dizzy => Eye::Cross,
            Face::Happy => Eye::Laugh,
            Face::Wink if d > 0 => Eye::Laugh,
            Face::Surprised => Eye::Wide,
            Face::Curious if d > 0 && e => Eye::Wide,
            Face::Tricky if d < 0 => Eye::Lid(half + 1, false),
            Face::Proud => Eye::Lid(half, false),
            Face::Annoyed => Eye::Lid(half, true),
            Face::Focus => Eye::Lid(half - 1, true),
            _ => Eye::Open,
        };
        match eye {
            Eye::Laugh => s.bits(ex - 2, m, &[".###.", "#...#"], OUT),
            Eye::Shut => s.bits(ex - 2, m + 2, &["#...#", ".###."], OUT),
            Eye::Cross => s.bits(ex - 2, m - 1, &["#...#", ".#.#.", "..#..", ".#.#.", "#...#"], OUT),
            _ if blink => {
                s.rect(ex - 3, m + 2, 7, 1, OUT);
                s.put(ex + d * 3, m + 1, OUT);
            }
            _ => {
                let wide = eye == Eye::Wide;
                // l Lid, w Weiß, d dunkle Iris, m helle Iris, p Pupille, h Leuchtrand, c Augenring
                let rows: &[&str] = match (e, wide) {
                    (true, false) => &["lllllll", "lllllll", "wddpddw", "wmdpdmw", ".mhhhm.", "..ccc.."],
                    (true, true) => &["lllllll", "wwwwwww", "wwdddww", "wwdpdww", "wwhhhww", ".wwwww.", "..ccc.."],
                    (false, false) => &[".lllll.", "lddddll", "wddpddw", "wddpddw", "wmdpdmw", "wmmmmmw", ".mhhhm.", "..sss.."],
                    (false, true) => &[".lllll.", "lwwwwwl", "wwdddww", "wwdpdww", "wwmpmww", "wwhhhww", ".wwwww.", "..sss.."],
                };
                let top = match (e, wide) {
                    (true, false) => m - 1,
                    (true, true) => m - 2,
                    _ => m - 3,
                };
                let n = rows.len() as i32;
                for (j, row) in rows.iter().enumerate() {
                    for (i, ch) in row.bytes().enumerate() {
                        let (i, j) = (i as i32, j as i32);
                        let px = ex - 3 + if d > 0 { i } else { 6 - i };
                        let fixed = match ch {
                            b'l' => Some(OUT),
                            b'c' => Some(if f.tan { 0x6c4650 } else { 0xb48494 }),
                            b's' => Some(l.skin_dk),
                            b'w' | b'd' | b'm' | b'p' | b'h' => Some(0xfcfcff),
                            _ => None,
                        };
                        if let Some(c) = fixed {
                            s.put(px, top + j, c);
                        }
                    }
                }
                // Iris als eigene Ebene, mit dem Blick verschoben
                let lid = if e && !wide { 2 } else { 1 };
                for (j, row) in rows.iter().enumerate() {
                    for (i, ch) in row.bytes().enumerate() {
                        let (i, j) = (i as i32, j as i32);
                        let px = ex - 3 + if d > 0 { i } else { 6 - i };
                        let c = match ch {
                            b'd' => l.iris_dk,
                            b'm' => l.iris,
                            b'p' => 0x141830,
                            b'h' => if e { 0xc8f4c0 } else { 0x9cecff },
                            _ => continue,
                        };
                        let y = top + (j + ly).clamp(lid, n - 2);
                        if (ex - 3..=ex + 3).contains(&(px + lx)) {
                            s.put(px + lx, y, c);
                        }
                    }
                }
                // Glanzpunkte immer oben links
                if wide {
                    s.put(ex - 1 + lx, top + 2 + ly.max(0), 0xffffff);
                } else {
                    s.rect(ex - 2 + lx, top + 2, 2, if e { 1 } else { 2 }, 0xffffff);
                    s.put(ex + 1 + lx, top + n - 3, 0xffffff);
                }
                // Wimpernschwung außen
                s.put(ex + d * 4, top + if e { 1 } else { 0 }, OUT);
                if let Eye::Lid(cut, slant) = eye {
                    for i in -3..=3 {
                        let y = top + lid - 1 + cut + i32::from(slant && i * d < 0);
                        for j in top..y {
                            s.put(ex + i, j, l.skin_sh);
                        }
                        s.put(ex + i, y, OUT);
                    }
                    s.put(ex + d * 4, top + i32::from(e), l.skin_sh);
                    s.put(ex + d * 4, top + lid + cut - 2, OUT);
                }
            }
        }
        // Wangen
        let red = if matches!(f.face, Face::Happy | Face::Smile | Face::Wink | Face::Surprised | Face::Shy) { if e && f.tan { 0xd87468 } else { 0xf4909c } } else if e && f.tan { 0xce8a78 } else if e { 0xecb4b8 } else { 0xf8b4b0 };
        s.rect(o + d * 9 - 1, m + 6, 3, 1, red);
        s.rect(o + d * 8 - 1, m + 7, 3, 1, red);
        if f.face == Face::Shy {
            // verlegen: rot bis zur Nase, mit Strichen
            s.rect(o + d * 7 - 2, m + 5, 5, 2, red);
            for k in [-2, 0, 2] {
                s.put(o + d * 7 + k, m + 5, 0xd05c70);
                s.put(o + d * 7 + k - 1, m + 6, 0xd05c70);
            }
        }
        if f.face == Face::Sad && d > 0 {
            // eine Träne läuft
            let k = ((f.t * 0.7).fract() * 5.0) as i32;
            s.rect(o + 8, m + 5 + k, 2, 2, 0x7cc8f8);
            s.put(o + 8, m + 5 + k, 0xe0f4ff);
        }
    }
    let o = if at_screen(f) && !e { o - 1 } else { o };
    s.put(o, m + 5, l.skin_dk);
    let my = m + 8;
    let (dark, line) = (0x8c3040, if e && f.tan { 0x74303c } else if e { 0x9c4858 } else { 0xb05060 });
    match f.face {
        Face::Happy | Face::Wink => {
            s.rect(o - 2, my - 1, 5, 1, dark);
            s.rect(o - 1, my, 3, 1, 0xe87080);
            if e {
                s.put(o + 1, my, 0xffffff);
            }
        }
        Face::Smile => s.bits(o - 3, my - 1, &["#.....#", ".#####."], line),
        Face::Surprised => s.rect(o, my - 1, 2, 2, dark),
        Face::Dizzy => s.bits(o - 3, my - 1, &[".#.#.#.", "#.#.#.#"], dark),
        Face::Tricky => s.bits(o - 3, my - 1, &[".##...#", "#..###."], line),
        Face::Annoyed | Face::Sad => s.bits(o - 2, my - 1, &[".###.", "#...#"], line),
        Face::Shy => s.bits(o - 2, my, &[".#.#.", "#.#.#"], line),
        Face::Proud => s.bits(o - 2, my - 1, &["....#", "####."], line),
        Face::Focus => {
            s.rect(o - 2, my, 4, 1, line);
            // Zungenspitze
            s.rect(o + 1, my + 1, 2, 1, 0xf08090);
        }
        Face::Asleep if (f.t * 1.1).sin() > 0.0 => s.rect(o, my, 2, 1, line),
        Face::Curious if !e => s.rect(o, my, 2, 1, line),
        _ if e => {
            // Katzenmund mit Eckzahn
            s.bits(o - 2, my, &["#.#.#", ".#.#."], line);
            s.put(o + 1, my + 2, 0xffffff);
        }
        _ => s.bits(o - 1, my, &["#.#", ".#."], line),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Hand {
    /// liegt auf der Tastatur, Finger nach unten
    Keys,
    Fist,
    Open,
}

/// Ziel der Hand: Abstand nach außen, Höhe (Bild mit Ursprung y=66), Handform
fn reach(mood: Mood, d: i32, f: &Frame) -> (f32, f32, Hand) {
    let t = f.t;
    let side = if d > 0 { 1.0 } else { 0.0 };
    match mood {
        Mood::Think if d > 0 => (4.0, 10.0 + (t * 1.6).sin() * 0.7, Hand::Fist),
        Mood::Done if f.mood != Mood::Done || f.since < 2.5 => (22.0 + (t * 11.0).sin() * 1.5, -2.0 - (t * 11.0).cos().abs() * 2.0, Hand::Open),
        // Winken aus dem Unterarm heraus
        Mood::Ask if d > 0 => (23.0 + (t * 7.0).sin() * 4.0, (t * 7.0).sin().abs(), Hand::Open),
        Mood::Error => (12.0, -4.0 + (t * 9.0).sin() * 0.6, Hand::Fist),
        Mood::Type => {
            // Von Taste zu Taste gleiten, kurz anheben, anschlagen
            let k = t * 6.5 + side * 0.5;
            let (n, u) = (k.floor() as i32, k.fract());
            let key = |n: i32| (rnd(n, 40 + d) % 7) as f32 - 3.0;
            let e = (u * 2.2).min(1.0);
            let e = e * e * (3.0 - 2.0 * e);
            (7.5 + key(n) + (key(n + 1) - key(n)) * e, 31.0 - (u * std::f32::consts::PI).sin() * 2.6, Hand::Keys)
        }
        Mood::Read if d > 0 => (10.0, 31.0 - f32::from((t * 1.4).fract() < 0.15), Hand::Keys),
        // Ab und zu strecken
        Mood::Idle if t % 26.0 > 23.0 => {
            let u = ((t % 26.0 - 23.0) / 3.0 * std::f32::consts::PI).sin();
            let e = (u * 1.8).min(1.0);
            (8.0 + 9.0 * e, 31.0 - 40.0 * e, if e > 0.6 { Hand::Fist } else { Hand::Keys })
        }
        _ => (7.5, 31.0, Hand::Keys),
    }
}

/// Alyas Arme
fn hands(g: &mut Img, f: &Frame, cx: i32) {
    let l = look(f);
    const O: f32 = 40.0;
    /// Platz nach oben für erhobene Hände
    const UP: i32 = 18;
    for d in [-1i32, 1] {
        let df = d as f32;
        // Weich von der vorigen Pose in die neue
        let (x1, y1, shape) = reach(f.mood, d, f);
        let (x0, y0, _) = reach(f.prev, d, f);
        let u = (f.since / 0.45).clamp(0.0, 1.0);
        let u = u * u * (3.0 - 2.0 * u);
        let (mut hx, mut hy) = (O + df * (x0 + (x1 - x0) * u), y0 + (y1 - y0) * u + UP as f32);
        // Schulter, Ellenbogen (Zwei-Knochen-IK), Handgelenk
        let (sx, sy) = (O + df * 6.8, 18.0 + (bob(f) - LIFT + UP) as f32);
        let (up, low) = (9.2f32, 9.2f32);
        let (dx, dy) = (hx - sx, hy - sy);
        let dist = (dx * dx + dy * dy).sqrt().max(0.1);
        let r = dist.min(up + low - 0.3);
        (hx, hy) = (sx + dx / dist * r, sy + dy / dist * r);
        let along = (up * up - low * low + r * r) / (2.0 * r);
        let off = (up * up - along * along).max(0.0).sqrt();
        let (nx, ny) = (dx / dist, dy / dist);
        let mid = (sx + nx * along, sy + ny * along);
        // Der Ellenbogen zeigt nach außen und unten
        let (ea, eb) = ((mid.0 - ny * off, mid.1 + nx * off), (mid.0 + ny * off, mid.1 - nx * off));
        let score = |p: (f32, f32)| df * p.0 + 0.5 * p.1;
        let el = if score(ea) > score(eb) { ea } else { eb };

        let mut s = Img::new(80, 80);
        let bone = |s: &mut Img, a: (f32, f32), b: (f32, f32), ra: f32, rb: f32, c: C| {
            for k in 0..=14 {
                let u = k as f32 / 14.0;
                let r = ra + (rb - ra) * u;
                s.ell(a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u, r, r, c);
            }
        };
        let wrist = (hx - (hx - el.0) * 0.22, hy - (hy - el.1) * 0.22);
        // Erst die Schattenseite, dann der Stoff darüber: so wirkt der Ärmel rund
        bone(&mut s, (sx, sy + 0.6), (el.0, el.1 + 0.6), 2.0, 1.7, l.cloth_dk);
        bone(&mut s, (el.0, el.1 + 0.6), (wrist.0, wrist.1 + 0.4), 1.7, 1.7, l.cloth_dk);
        bone(&mut s, (sx, sy), (el.0, el.1 - 0.3), 1.7, 1.4, l.cloth);
        bone(&mut s, (el.0, el.1 - 0.3), (wrist.0, wrist.1 - 0.2), 1.5, 1.3, l.cloth);
        // Falte in der Armbeuge
        s.put((el.0 - df).round() as i32, el.1.round() as i32, l.cloth_dk);
        // Bündchen
        s.ell(wrist.0, wrist.1, 1.7, 1.7, 0xc89cd8);
        // Hand
        let (ix, iy) = (hx.round() as i32, hy.round() as i32);
        // Für die rechte Bildseite gezeichnet (Daumen links), links gespiegelt
        let (rows, ox, oy): (&[&str], i32, i32) = match shape {
            Hand::Keys => (&[".ssss.", "tsssss", "tsdsds", ".sdsds"], 3, 1),
            Hand::Fist => (&[".s....", ".s....", ".sssss", "tsdsds", "tsssss", ".ssss."], 3, 4),
            Hand::Open => (&["..s.s.s.", "..s.s.s.", "..s.s.s.", "t.sssss.", ".tsssss.", "..sssss.", "...sss.."], 4, 5),
        };
        let at = |i: i32| if d > 0 { ix - ox + i } else { ix + ox - 1 - i };
        for (j, row) in rows.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                let c = match ch {
                    b's' => l.skin,
                    b'd' => l.skin_dk,
                    b't' => l.skin_sh,
                    _ => continue,
                };
                s.put(at(i as i32), iy - oy + j as i32, c);
            }
        }
        if shape == Hand::Keys {
            // Ein Finger schlägt an, die anderen liegen auf
            let tap = if f.mood == Mood::Type { ((f.t * 13.0) as i32 + d).rem_euclid(3) } else { 1 };
            s.put(at(1 + tap * 2), iy + 3, l.skin);
        }
        // Kontur, aber nicht dort, wo der Ärmel in die Schulter übergeht
        let cloth = s.px.clone();
        s.outline(OUT);
        for y in 0..s.h {
            for x in 0..s.w {
                let i = (y * s.w + x) as usize;
                let inside = df * (x as f32 - sx) < 0.8 && (y as f32) < sy + 4.0 && (y as f32) > sy - 4.0;
                if cloth[i][3] == 0 && s.px[i][3] > 0 && inside {
                    s.px[i] = [0; 4];
                }
            }
        }
        g.blit(&s, cx - 40, 66 - UP);
    }
}

fn bubble(g: &mut Img, f: &Frame, x: i32, y: i32) {
    if f.place == Place::Winter || (f.who == Who::Elfin && f.style.festive()) {
        fairy(g, f);
    }
    match f.mood {
        Mood::Think => {
            let w = 25;
            g.rect(x + 1, y, w - 2, 13, OUT);
            g.rect(x, y + 1, w, 11, OUT);
            g.rect(x + 1, y + 1, w - 2, 11, 0xfaf4fc);
            for (a, b, r) in [(1, 14, 2), (-3, 17, 1)] {
                g.boxed(x + a - 1, y + b - 1, r + 3, r + 3, 0xfaf4fc);
            }
            let k = (f.t * 3.0) as i32 % 4;
            for i in 0..3 {
                g.rect(x + 5 + i * 6, y + 6 - i32::from(i == k) * 2, 3, 3, if i == k { 0xb06ad0 } else { 0x9088a8 });
            }
        }
        Mood::Ask => {
            let j = ((f.t * 5.0).sin().abs() * 2.0) as i32;
            let mut s = Img::new(16, 20);
            s.rect(2, 2, 11, 13, 0xffe49c);
            s.poly(&[(3.0, 14.0), (7.0, 14.0), (3.0, 18.0)], 0xffe49c);
            s.outline(OUT);
            s.rect(7, 4, 2, 6, 0xd84858);
            s.rect(7, 12, 2, 2, 0xd84858);
            g.blit(&s, x, y - 2 - j);
        }
        Mood::Sleep => {
            for k in 0..3 {
                let u = (f.t * 0.35 + k as f32 / 3.0).fract();
                let (zx, zy) = (x - 6 + (u * 16.0) as i32, y + 8 - (u * 26.0) as i32);
                let z: &[&str] = if u > 0.45 { &["#####", "...#.", "..#..", ".#...", "#####"] } else { &["###", ".#.", "###"] };
                g.bits(zx + 1, zy + 1, z, OUT);
                g.bits(zx, zy, z, 0xe8e0ff);
            }
        }
        Mood::Done if f.since < 2.5 => {
            for k in 0..14 {
                let r = rnd(k, 9);
                let a = r as f32 % 6.28;
                let d = f.since * (22.0 + (r >> 8) as f32 % 18.0);
                let (sx, sy) = (x as f32 - 26.0 + a.cos() * d, y as f32 + 14.0 + a.sin() * d * 0.7 + f.since * f.since * 6.0);
                let c = [0xffd878, 0x78e4b0, 0xf088b0, 0x88c8f8][k as usize % 4];
                g.rect(sx as i32, sy as i32, 2, 2, c);
            }
        }
        Mood::Error => {
            for k in 0..3 {
                let a = f.t * 4.0 + k as f32 * 2.1;
                g.rect(x - 26 + (a.cos() * 17.0) as i32, y + 3 + (a.sin() * 4.0) as i32, 3, 3, 0xffd878);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- Räumliche Elfin

/// Die Figur aus `elfin glory` (Tanz in Elfin, `elfin/tools/glory.rs`), hier am Schreibtisch.
/// Sie steht räumlich: x nach rechts, y nach unten, z zum Betrachter. Jeder Teil besteht aus Mänteln und Röhren,
/// die gedreht in einen Tiefenpuffer gezeichnet werden. Kleidung und Kinn nach ihrem Referenzblatt.
mod model {
    use super::*;

    const DW: i32 = 116;
    const DH: i32 = 114;
    const PI: f32 = std::f32::consts::PI;
    const TAU: f32 = 2.0 * PI;
    const FLOOR: f32 = 110.0;
    const EYE: i32 = 48;             // Augenhöhe

    type V = [f32; 3];
    fn add(a: V, b: V, k: f32) -> V { [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k] }
    fn unit(a: V) -> V { let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-4); [a[0] / n, a[1] / n, a[2] / n] }
    fn cross(a: V, b: V) -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
    fn lerp(a: f32, b: f32, u: f32) -> f32 { a + (b - a) * u.clamp(0.0, 1.0) }
    fn ease(u: f32) -> f32 { let u = u.clamp(0.0, 1.0); u * u * (3.0 - 2.0 * u) }
    fn shade(c: C, k: f32) -> C { let f = |s: u32| (((c >> s & 255) as f32 * k).min(255.0) as u32) << s; f(16) | f(8) | f(0) }

    /// Ein Arm: Winkel vom Hängen (0) bis senkrecht nach oben (PI), Richtung nach vorn (0 seitlich, PI/2 vorn), je für Ober- und Unterarm
    #[derive(Clone, Copy, Default)]
    struct Arm { up: f32, fwd: f32, low: f32, low_fwd: f32 }

    #[derive(Clone, Copy)]
    struct Pose {
        hip: f32, up: f32, dip: f32, tilt: f32,
        yaw: f32, twist: f32, nod: f32,      // ganzer Körper; Schultern gegen Hüfte; Kopf gegen Schultern
        arm: [Arm; 2],
        foot: [(f32, f32, f32); 2],          // nach außen, angehoben, nach vorn
        keys: [f32; 2],                      // 1: Hand liegt auf der Tastatur
        tap: Option<i32>,
    }

    /// Was der Bewegung hinterherschwingt, aus den Posen davor berechnet
    #[derive(Clone, Copy, Default)]
    struct Lag { hair: f32, spin: f32, hem: f32, sleeve: [V; 2] }

    struct Buf { z: Vec<f32>, c: Vec<C>, id: Vec<u8> }
    impl Buf {
        /// Bildpunkt von `p`, wenn dort noch nichts davor liegt
        fn at(&self, p: V) -> Option<usize> {
            let (x, y) = ((p[0] + DW as f32 / 2.0).round() as i32, p[1].round() as i32);
            if x < 0 || y < 0 || x >= DW || y >= DH { return None; }
            let i = (y * DW + x) as usize;
            (p[2] > self.z[i]).then_some(i)
        }
        fn put(&mut self, p: V, c: C, id: u8) { self.put_with(p, id, || c); }
        /// Die Farbe wird nur berechnet, wo man sie sieht
        fn put_with(&mut self, p: V, id: u8, c: impl FnOnce() -> C) {
            if let Some(i) = self.at(p) { self.z[i] = p[2]; self.c[i] = c(); self.id[i] = id; }
        }
    }
    fn turn(p: V, a: f32) -> V { spun(p, a.sin_cos()) }
    /// Wie `turn`, Sinus und Kosinus schon berechnet: lohnt sich, wo viele Punkte denselben Winkel haben
    fn spun(p: V, (s, c): (f32, f32)) -> V { [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s] }
    /// Sinus und Kosinus von `n` Winkeln
    fn angles<const N: usize>(a: impl Fn(f32) -> f32) -> [(f32, f32); N] { std::array::from_fn(|i| { let a = a(i as f32); (a.sin(), a.cos()) }) }
    fn ring() -> &'static [(f32, f32); 36] {
        static R: std::sync::OnceLock<[(f32, f32); 36]> = std::sync::OnceLock::new();
        R.get_or_init(|| angles(|w| w / 36.0 * TAU))
    }

    /// Röhre von a nach b mit Farbe nach Länge (0..1) und Winkel
    fn tube(g: &mut Buf, a: V, b: V, ra: f32, rb: f32, id: u8, col: impl Fn(f32, f32, V) -> C) {
        let d = unit(add(b, a, -1.0));
        let s = unit(cross(d, if d[1].abs() > 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] }));
        let t = cross(d, s);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
        let n = (len * 3.0) as i32 + 1;
        let ring = ring();
        for k in 0..=n {
            let u = k as f32 / n as f32;
            let r = ra + (rb - ra) * u;
            let mid = add(a, d, len * u);
            for (w, (sin, cos)) in ring.iter().enumerate() {
                let q = w as f32 / 36.0 * TAU;
                let nn = add([s[0] * cos, s[1] * cos, s[2] * cos], t, *sin);
                g.put_with(add(mid, nn, r), id, || col(u, q, nn));
            }
        }
    }
    fn ball(g: &mut Buf, c: V, r: V, id: u8, col: impl Fn(V) -> C) {
        static R: std::sync::OnceLock<([(f32, f32); 25], [(f32, f32); 40])> = std::sync::OnceLock::new();
        let (down, round) = R.get_or_init(|| (angles(|i| i / 24.0 * PI), angles(|k| k / 40.0 * TAU)));
        for a in down { for b in round {
            let n = [a.0 * b.0, -a.1, a.0 * b.1];
            g.put_with([c[0] + n[0] * r[0], c[1] + n[1] * r[1], c[2] + n[2] * r[2]], id, || col(n));
        } }
    }

    /// Langes, offenes, struppiges Haar bis zu den Knöcheln
    fn hair(l: &Look, sway: f32, cap: bool) -> Img {
        const S: i32 = 104;
        let of = S as f32 / 2.0;
        let mut s = Img::new(S, 96);
        s.ell(of, 33.0, 20.0, 18.0, l.hair_dk);
        for y in 34..76 {
            let u = (y - 34) as f32 / 56.0;
            let w = 19.0 + u * 3.0;
            s.rect((of - w) as i32, y, (w * 2.0) as i32 + 1, 1, ash(l.hair_dk, u * 0.55));
        }
        for d in [-1.0f32, 1.0] {
            // abstehende Spitzen am Kopf, außer unter der Haube
            let spikes = [(19.0, 19.0, -4.0), (26.0, 24.0, -1.0), (33.0, 25.0, 5.0)];
            for (y, out, drop) in spikes.into_iter().take(if cap { 0 } else { 3 }) {
                s.poly(&[(of + d * 12.0, y - 3.0), (of + d * out, y + drop + sway * 0.5), (of + d * 14.0, y + 6.0)], l.hair);
            }
            for (x, y, len, w) in [(20.0, 52.0, 34.0, 3.0), (19.0, 38.0, 32.0, 3.2), (17.0, 60.0, 32.0, 3.0), (6.0, 58.0, 31.0, 3.2), (15.0, 34.0, 46.0, 3.4), (11.0, 40.0, 50.0, 3.0)] {
                let at = (of + d * x, y);
                let tone = |c: C| move |u: f32| ash(c, ((y - 34.0 + u * len) / 56.0) * 0.55);
                lock(&mut s, (at.0 + d * 0.8, at.1 + 1.0), len, w + 0.6, d, sway, tone(l.hair_dk));
                lock(&mut s, at, len, w, d, sway, tone(l.hair));
                lock(&mut s, (at.0 - d * 0.6, at.1 + 3.0), len * 0.6, 0.5, d * 0.4, sway, tone(l.hair_lt));
            }
            for (y, out) in [(44.0, 27.0), (53.0, 29.0), (62.0, 29.0)] {
                let tone = ash(l.hair, (y - 34.0) / 56.0 * 0.55);
                s.poly(&[(of + d * 17.0, y - 5.0), (of + d * 22.0, y), (of + d * out + sway, y + 6.0), (of + d * 21.0, y + 5.0), (of + d * 17.0, y + 4.0)], tone);
            }
            lock(&mut s, (of + d * 13.0, 40.0), 30.0, 0.9, d * 0.4, sway, |_| 0x3f7048);
        }
        s
    }

    const JACKET: C = 0x56699c;
    const JACKET_IN: C = 0x36436c;
    const LAPEL: C = 0x6c80b4;
    const YELLOW: C = 0xdcc440;
    const FUR: C = 0xf6f2f8;
    const FUR_DK: C = 0xd0c8dc;
    const GOLD: C = 0xf0b840;
    /// Pelz: hell mit ein paar dunkleren Büscheln, unten im Schatten
    fn fur(a: f32, n: V) -> C {
        if n[1] > 0.6 || (n[1] > -0.2 && ((a * 9.0).sin() + (a * 23.0 + n[1] * 5.0).sin()) > 1.35) { FUR_DK } else { FUR }
    }
    /// Grün karierter Stoff
    fn plaid(x: f32, y: f32) -> C {
        let (a, b) = ((x + 40.0).rem_euclid(5.0) < 1.0, (y + 40.0).rem_euclid(4.0) < 1.0);
        match (a, b) { (true, true) => 0xc0d488, (true, false) | (false, true) => 0x6c9c58, _ => 0x2c6838 }
    }
    /// Schleife aus zwei Flügeln, Knoten und Bändern, `w` breit je Seite; `at` setzt sie an den Körper
    fn bow(g: &mut Buf, w: f32, h: f32, tail: f32, at: impl Fn(V) -> V) {
        let fine = |n: f32| (n * 3.0) as i32;
        for d in [-1.0f32, 1.0] {
            for i in 0..=fine(w) {
                let x = i as f32 / 3.0;
                let hh = lerp(h * 0.12, h, x / w) - if x > w - 1.0 { 1.0 } else { 0.0 };
                for j in -fine(hh)..=fine(hh) {
                    let y = j as f32 / 3.0;
                    let c = if hh - y.abs() < 0.7 || (x < w * 0.4 && y.abs() < 0.5) { 0x16381e } else { plaid(x, y) };
                    g.put(at([d * x, y, 0.9 - x / w * 0.8]), c, BOW);
                }
            }
            for j in 0..=fine(tail) {
                let y = j as f32 / 3.0;
                let mid = 0.8 + y * 0.5;
                let half = 1.0 + y * 0.14;
                // unten schräg abgeschnitten
                for i in -fine(half)..=fine(half) {
                    let x = i as f32 / 3.0;
                    if y > tail - 1.5 && x > half - 1.2 { continue; }
                    g.put(at([d * (mid + x), h * 0.4 + y, 0.2]), plaid(mid + x, y + 1.0), BOW);
                }
            }
        }
    }
    const TROLL: [&str; 8] = ["#.....#", "##...##", ".wwwww.", "wwww##w", "wwwwwww", "w#wwww#", "w#####w", ".wwwww."];

    const HAIR: u8 = 1;
    const BODY: u8 = 2;
    const COAT: u8 = 3;
    const HEAD: u8 = 4;
    const ARM: u8 = 5;               // und 6
    const LEG: u8 = 7;               // und 8
    const SHOE: u8 = 9;              // und 10
    const HORN: u8 = 11;
    const TOY: u8 = 12;
    const BOW: u8 = 13;
    const HAT: u8 = 14;

    const NECK: f32 = 3.0;            // so weit sitzt der Kopf tiefer als im Büro, sonst ist der Hals zu lang

    /// Zeichnet die Figur; dazu die Stellen, an denen ein Arm zu sehen ist (die liegen im Büro vor dem Tisch)
    fn figure(f: &Frame, p: &Pose, lag: &Lag) -> (Img, Vec<bool>) {
        let l = look(f);
        let gown = f.style == Style::Xmas2;
        // Stoff, Futter, Falten, Aufschlag, Nähte
        let (cloth, lining, fold, lapel, seam_col) = if gown { (0xc8202c, 0x7c1624, 0x981828, 0xd83440, FUR) } else { (JACKET, JACKET_IN, 0x48598a, LAPEL, YELLOW) };
        let n = (DW * DH) as usize;
        let mut g = Buf { z: vec![-1e9; n], c: vec![0; n], id: vec![0; n] };
        let lift = p.dip - p.up;
        // seitlicher Versatz und Drehung je nach Höhe: Füße bleiben, Hüfte schwingt, Schultern gleichen aus
        let off = |y: f32| if y > 82.0 { p.hip } else { lerp(p.hip * 0.35 + p.tilt * 0.4, p.hip, (y - 62.0) / 20.0) };
        let yaw = |y: f32| p.yaw + lerp(p.twist, -p.twist * 0.5, (y - 64.0) / 18.0);
        let placed = |q: V, a: (f32, f32)| { let r = spun(q, a); [r[0] + off(q[1]), r[1] + lift, r[2]] };
        let place = |q: V, a: f32| placed(q, a.sin_cos());
        let light = |a: f32| { let s = a.sin(); if s > 0.75 { 0.84 } else if s < -0.9 { 0.9 } else { 1.0 } };   // Licht von links vorn

        // Kopf aus dem Büro: Kontur abschälen, die Figur bekommt am Ende eine neue
        let mut k = Img::new(DW, DH);
        let mut s = head_only(f, l, true);
        s.outline(OUT);
        k.blit(&s, DW / 2 - s.w / 2, EYE - 42);
        // Haube und Mütze sind höher als der Kopf und müssen auch oben rund sein, dort ohne die Hörner
        let cap = f.style.cap();
        let santa = f.style == Style::Xmas && f.tan;
        let crown = if cap { EYE - 24 } else if santa { EYE - 28 } else { EYE - 20 };
        let side = if cap { 21 } else { 17 };
        let hat = if cap || santa { head_only(f, l, false) } else { Img::new(0, 0) };
        let hat = |x: f32, y: i32| { let (x, y) = (hat.w / 2 + x.round() as i32, y - EYE + 42); if x < 0 || x >= hat.w || y < 0 { [0; 4] } else { hat.px[(y * hat.w + x) as usize] } };
        let old = k.px.clone();
        for y in 0..DH { for x in 0..DW {
            let i = (y * DW + x) as usize;
            let open = |x: i32, y: i32| x < 0 || y < 0 || x >= DW || y >= DH || old[(y * DW + x) as usize][3] == 0;
            if old[i] == rgb(OUT) && (open(x - 1, y) || open(x + 1, y) || open(x, y - 1) || open(x, y + 1)) { k.px[i] = [0; 4]; }
        } }
        // Kinn wie bei ihrem Model: weiche Wangen, dann ein sanftes V bis zu einer kleinen Spitze
        for (dy, w) in [(7, 9), (8, 7), (9, 5), (10, 3), (11, 1)] { for x in -11..=11i32 {
            let i = ((EYE + dy) * DW + DW / 2 + x) as usize;
            if x.abs() > w { k.px[i] = [0; 4]; } else if k.px[i][3] == 0 || k.px[i] == rgb(OUT) { k.px[i] = rgb(l.skin); }
        } }
        let ha = yaw(60.0) + p.nod;
        let hs = ha.sin_cos();
        let hp = |q: V| { let r = spun(q, hs); [r[0] + p.tilt + p.hip * 0.35 - (q[1] - 60.0) * p.tilt * 0.03, r[1] + lift + NECK, r[2]] };
        let c = DW / 2;
        let texel = |x: f32, y: i32| { let x = c + x.round() as i32; if x < 0 || x >= DW { [0; 4] } else { k.px[(y * DW + x) as usize] } };
        let num = |q: [u8; 4]| (q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32;
        static HALF: std::sync::OnceLock<[(f32, f32); 441]> = std::sync::OnceLock::new();
        let half = HALF.get_or_init(|| angles(|i| (i / 440.0 - 0.5) * PI));
        for y in 0..EYE + 22 {
            let round = y > EYE - 21;                       // darüber nur Hörner und Locke
            let ext = if round { (0..=side).rev().find(|&x| texel(x as f32, y)[3] > 0 || texel(-x as f32, y)[3] > 0).unwrap_or(0) as f32 + 0.4 } else { 0.0 };
            let skin = |q: [u8; 4]| q[3] > 0 && (num(q) == l.skin || num(q) == l.skin_sh);
            let chin = (EYE + 1..EYE + 22).rev().find(|&y| skin(texel(0.0, y))).unwrap_or(EYE + 12);
            let pull = match chin - y { 0 => 5.6, 1 => 3.8, 2 => 2.4, 3 => 1.3, 4 => 0.5, _ => 0.0 };   // das Kinn tritt weich zurück
            // die Strähne auf der abgewandten Seite verschwindet hinter dem Kinn, sonst verlängert sie es
            let gone = |x: f32| { if cap { return false; } let far = -turn([x.signum(), 0.0, 0.0], ha)[2]; x != 0.0 && far > 0.35 && (y - chin) as f32 > lerp(5.0, -3.0, ((far - 0.35) / 0.35).min(1.0)) };
            // Profil: unter der Nase etwas zurück, dann ein kleines rundes Kinn
            let pull = pull + match y - EYE { 6 | 7 => 0.6, _ => 0.0 };
            if round && ext > 1.0 {
                for i in 0..=440 {                         // vordere Hälfte trägt das Gesicht
                    let a = (i as f32 / 440.0 - 0.5) * PI;
                    let (sin, cos) = half[i];
                    let q = texel(ext * sin, y);
                    if q[3] > 0 && (skin(q) || !gone(sin)) { g.put(hp([ext * sin, y as f32, ext * 0.85 * cos - if sin.abs() * ext < 11.0 { pull } else { 0.0 }]), num(q), HEAD); }
                    if cap || (santa && y < EYE - 13) {    // hintere Hälfte: Leder mit Nähten oder Mütze mit Rand
                        let seam = (a * 4.0).sin().abs() < 0.12;
                        let c = if santa { if y > EYE - 18 { 0xf6f2f8 } else { 0xc02840 } } else if seam || y > EYE + 11 { 0x2c2224 } else { 0x463836 };
                        // der Zipfel vorn zählt für die Breite der Mütze nicht mit
                        let (ext, deep) = if santa { (ext.min(15.4), 1.1) } else { (ext, 0.85) };
                        if y < EYE + 13 { g.put(hp([ext * sin, y as f32, -ext * deep * cos]), c, HEAD); }
                    } else if y < EYE + 9 {                // sonst Haar
                        let s = ((a * 7.0 + (y as f32 * 0.21).sin()) * 1.0).sin();
                        let gloss = (EYE - 14..EYE - 11).contains(&y) && s > -0.3;
                        g.put(hp([ext * sin, y as f32, -ext * 0.85 * cos]), if gloss { l.hair_lt } else if s > 0.86 { l.hair_dk } else { l.hair }, HEAD);
                    }
                }
            }
            // Kiefer: von vorn schmal, von der Seite reicht er bis unter das Ohr. Ohne diese Wand liefe das Gesicht beim Drehen spitz zu.
            if y > EYE && ext > 1.0 {
                let deep = |x: f32| 0.85 * (ext * ext - x * x).max(0.0).sqrt();
                let u = 1.0 - (chin - y) as f32 / 9.0;     // 0 auf der Wange, 1 an der Kinnspitze
                if y <= chin { for d in [-1.0f32, 1.0] {
                    if let Some(w) = (0..=13).rev().find(|&x| skin(texel(d * x as f32, y))) {
                        let front = deep(w as f32).max(11.0) - pull;
                        let back = lerp(1.0, 7.5, u.clamp(0.0, 1.0));
                        let mut z = back;
                        while z <= front {
                            g.put(hp([d * w as f32, y as f32, z]), if y == chin || z < back + 0.8 { l.skin_sh } else { l.skin }, HEAD);
                            z += 0.3;
                        }
                    }
                } }
                if (EYE + 4..=EYE + 5).contains(&y) {      // Nase: nur von der Seite zu sehen
                    let q = texel(0.0, y);
                    for z in 0..5 { g.put(hp([0.0, y as f32, deep(0.0) + z as f32 * 0.3]), num(q), HEAD); }
                }
            }
            if (crown..=EYE - 21).contains(&y) {
                let ext = (0..=side).rev().find(|&x| hat(x as f32, y)[3] > 0 || hat(-x as f32, y)[3] > 0).unwrap_or(0) as f32 + 0.4;
                for i in 0..if ext > 1.0 { 440 } else { 0 } {
                    let a = i as f32 / 440.0 * TAU;
                    // hinten dasselbe Leder oder derselbe Filz wie vorn
                    let q = hat(ext * a.sin(), y);
                    let deep = if santa && a.cos() < 0.0 { 1.1 } else { 0.85 };
                    if q[3] > 0 { g.put(hp([ext * a.sin(), y as f32, ext * deep * a.cos()]), num(q), HEAD); }
                }
            }
            for x in -40..=40i32 {                         // Hörner, Locke und Ohren sind flache Platten
                if round && x.abs() <= side { continue; }
                let q = texel(x as f32, y);
                if q[3] == 0 || (!round && (x.abs() < 11 && num(q) == l.hair || x.abs() < 9 && num(q) == OUT)) { continue; }   // die Locke kommt unten räumlich
                let lean = if round { 0 } else { x.signum() * ((EYE - 17 - y) / 4).min(2) };   // Hörner nach oben auseinander, Platz für die Locke
                for i in 0..4 { for j in 0..7 {
                    let ear = if round { -((x.abs() - 14) as f32) * 0.5 } else { 0.0 };
                    g.put(hp([(x + lean) as f32 - 0.375 + i as f32 * 0.25, y as f32, ear + (j as f32 - 3.0) * if round { 0.3 } else { 0.55 }]), num(q), if round { HEAD } else { HORN });
                } }
            }
        }

        // Locke: eine Strähne aus der Mitte, erst nach links hoch, dann im Bogen nach rechts; das spitze Ende bleibt frei, sonst sieht es wie ein Henkel aus
        let curl = |u: f32| {
            let v = 1.0 - u;
            let b = |p: [f32; 4]| v * v * v * p[0] + 3.0 * v * v * u * p[1] + 3.0 * v * u * u * p[2] + u * u * u * p[3];
            let e = EYE as f32;
            hp([b([-0.5, -7.0, -1.5, 4.0]) + lag.hair * 0.2 * u * u, e + b([-19.0, -28.0, -44.0, -30.0]) + p.up * 0.12 * u * u, b([0.0, 1.0, 2.5, 3.5])])
        };
        for i in 0..if cap || f.style.festive() { 0 } else { 16 } {
            let (u, w) = (i as f32 / 16.0, (i + 1) as f32 / 16.0);
            let r = |u: f32| if u < 0.45 { lerp(0.8, 1.3, u / 0.45) } else { lerp(1.3, 0.2, (u - 0.45) / 0.55) };
            tube(&mut g, curl(u), curl(w), r(u), r(w), HORN, |_, _, n| if n[1] < -0.55 && u > 0.3 && u < 0.7 { l.hair_lt } else { l.hair });
        }

        // Haar: Mantel um die hintere Seite, hängt der Drehung nach und fliegt nach außen
        thread_local!(static KEPT: std::cell::RefCell<Vec<([C; 3], bool, std::rc::Rc<Img>)>> = Default::default());
        let h = KEPT.with(|c| {
            let mut c = c.borrow_mut();
            let cols = [l.hair, l.hair_dk, l.hair_lt];
            let old = c.iter().position(|e| e.0 == cols && e.1 == cap);
            let k = old.unwrap_or_else(|| { c.push((cols, cap, std::rc::Rc::new(hair(l, 0.0, cap)))); c.len() - 1 });
            c[k].2.clone()
        });
        for y in 0..h.h {
            let at = |x: i32| h.px[(y * h.w + x + h.w / 2) as usize];
            let ext = (0..h.w / 2).rev().find(|&x| at(x)[3] > 0 || at(-x)[3] > 0).unwrap_or(0) as f32;
            if ext < 1.0 { continue; }
            let wy = y as f32 + (EYE - 38) as f32;
            if gown && wy < EYE as f32 - 11.0 { continue; }    // steckt unter der Mütze
            let u = ((y - 34).max(0) as f32 / 56.0).min(1.1);
            let fly = 1.0 + lag.spin.abs() * 0.5 * u;
            let a0 = yaw(62.0) - lag.spin * 1.1 * u;
            let rise = lag.spin.abs() * 5.0 * u * u;
            let m = (ext * 7.0) as i32;
            let (a0, wave, sweep) = (a0.sin_cos(), (wy * 0.13).sin() * 1.4, lag.hair * u.powf(1.4));
            for i in 0..=m {
                let a = (i as f32 / m as f32 - 0.5) * PI;
                let x = ext * a.sin();
                let q = at(x.round() as i32);
                if q[3] == 0 { continue; }
                // unten öffnen sich Lücken zwischen den Strähnen, dahinter sieht man die Jacke
                let gap = || (x * 1.25 + wave).sin() * 0.5 + 0.5;
                if wy > 74.0 && x.abs() < 17.0 && gap() < (wy - 68.0) / 28.0 { continue; }
                let r = spun([x * fly, wy - rise, (-ext * 0.5 * a.cos() - 3.0) * fly], a0);
                g.put([r[0] + off(66.0) + sweep, r[1] + lift + NECK * (1.0 - u).max(0.0), r[2]], num(q), HAIR);
            }
        }

        // Hals mit Verband
        tube(&mut g, place([0.0, 57.0, 0.5], yaw(62.0)), place([0.0, 65.0, 0.0], yaw(62.0)), 1.4, 1.7, BODY, |u, _, _| if u > 0.25 && u < 0.8 { if (u * 9.0) as i32 % 2 == 0 { 0xe6e0de } else { 0xb8aeb0 } } else { l.skin_dk });

        // Shirt: grau, oben schwarz abgesetzt, vorn das Trollgesicht
        static WAIST: std::sync::OnceLock<[(f32, f32); 150]> = std::sync::OnceLock::new();
        let waist = WAIST.get_or_init(|| angles(|j| j / 150.0 * TAU - PI));
        for i in 0..=48 {
            let y = 63.0 + i as f32 * 0.5;
            let u = (y - 63.0) / 24.0;
            let r = if y < 66.0 { lerp(3.5, 7.4, (y - 63.0) / 3.0) } else { lerp(7.4, 8.8, (y - 66.0) / 21.0) };
            let ya = yaw(y).sin_cos();
            for (j, &(sin, cos)) in waist.iter().enumerate() {
                let a = j as f32 / 150.0 * TAU - PI;
                let (tx, ty) = (if a.abs() < 1.2 { (r * sin + 3.5).floor() } else { -1.0 }, (y - 69.5).floor());
                let print = if tx >= 0.0 && tx < 7.0 && ty >= 0.0 && ty < 8.0 { TROLL[ty as usize].as_bytes()[tx as usize] } else { b'.' };
                let col = match print {
                    // schulterfrei, darunter weiß mit schwarzem Schrägriemen
                    _ if gown => if (a * 5.0 - (y - 66.0) * 0.55 + 2.0).abs() < 0.8 && y > 64.4 && a.abs() < 1.2 { 0x202028 } else if y < 70.0 { l.skin } else if (a * 5.0).sin() > 0.93 { 0xd0ccd8 } else { 0xf0eef4 },
                    b'w' => 0xf0f0f0,
                    b'#' | b'k' => 0x202028,
                    _ if y < 64.4 => 0xe6e0de,             // Halsverband
                    _ if y < 65.6 && a.abs() < 0.9 => l.skin,
                    _ if y < 67.0 => 0x26262e,
                    _ if y < 71.0 && a.abs() > 0.8 => 0x26262e,
                    _ if u > 0.97 => 0x26262e,
                    _ if ((a * 5.0).sin() > 0.93 && y > 79.0) || a.abs() > 0.85 => 0x9a9aa6,
                    _ => 0xbcbcc6,
                };
                g.put(placed([r * sin, y, r * 0.66 * cos], ya), col, BODY);
            }
        }

        // Offene, übergroße Jacke
        let hem = 95.0;
        for i in 0..=96 {
            let y = 64.0 + i as f32 * (hem - 64.0) / 96.0;
            let u = (y - 64.0) / (hem - 64.0);
            let mut r = if y < 67.5 { lerp(6.0, 9.4, (y - 64.0) / 3.5) } else { lerp(9.4, 14.0, (y - 67.5) / (hem - 67.5)) };
            r *= 1.0 + (lag.spin.abs() * 0.28 + p.up * 0.012) * u * u;
            let open = lerp(0.62, 0.72, u) + lag.spin.abs() * 0.25 * u;
            let ya = yaw(y) - lag.spin * 0.35 * u;
            let ys = ya.sin_cos();
            for j in 0..=260 {
                let a = open + (TAU - 2.0 * open) * j as f32 / 260.0;
                let s = if a > PI { a - TAU } else { a };  // 0 vorn, links negativ
                let q = placed([r * a.sin(), y - lag.spin.abs() * 2.0 * u * u, r * 0.72 * a.cos()], ys);
                let q = [q[0] + lag.hem * u * u, q[1], q[2]];
                if g.at(q).is_none() { continue; }
                let inside = (a + ya).cos() < -0.05;       // Futter
                let edge = s.abs() - open;
                let stitch = y > hem - 2.6 && y < hem - 1.5;
                let near = |b: f32, w: f32| (s - b).abs() < w;
                let out = if gown {
                        // Pelz am Saum und an den Kanten vorn
                        if y > hem - 4.5 || edge < 0.13 { if (a * 21.0 + y * 2.3).sin() > 0.75 { FUR_DK } else { FUR } }
                        else if (a * 4.0 + u).sin() > 0.93 && u > 0.3 { fold }
                        else { shade(cloth, light(a + ya)) }
                    }
                    else if stitch && ((a * r) * 0.5).rem_euclid(2.0) < 1.25 { seam_col }
                    else if edge < 0.34 && y > 65.5 && y < 73.0 - edge * 12.0 { lapel }
                    else if (y - 65.0).abs() < 1.6 && s.abs() > 1.2 { lapel }
                    else if near(-open - 0.16, 0.07) && ((y - 77.0).abs() < 0.8 || (y - 81.0).abs() < 0.8) { seam_col }
                    else if (y - 75.0).abs() < 0.9 && s > open + 0.22 && s < open + 0.85 && ((s - open) * 11.0).rem_euclid(2.0) < 1.3 { 0xc8b43c }   // ELFBI
                    else if near(-1.15, 0.22) && y > 84.0 && y < 85.0 { lining }
                    // Flicken hinten mit gelben Stichen
                    else if near(-2.55, 0.23) && (y - 87.0).abs() < 2.4 { if near(-2.55, 0.13) && (y - 87.0).abs() < 1.4 { 0x5f73a8 } else if (y - 87.0).abs() > 1.5 && near(-2.55, 0.1) { seam_col } else { lining } }
                    else if (s.abs() - PI).abs() < 0.03 && y > 68.0 { fold }
                    else if (a * 4.0 + u).sin() > 0.95 && u > 0.35 { fold }
                    else if edge < 0.05 { fold }
                    else { shade(cloth, light(a + ya)) };
                g.put(q, if inside { if stitch { lining } else { shade(lining, 0.9) } } else { out }, COAT);
            }
        }

        if gown {
            // Pelzkragen, liegt über den Schultern
            let ya = yaw(68.0);
            for i in 0..240 {
                let a = i as f32 / 240.0 * TAU;
                let puff = 2.7 + (a * 11.0).sin() * 0.25;
                let mid = [10.0 * a.sin(), 69.2 + 1.8 * a.cos().max(0.0), 6.2 * a.cos()];
                for &(sin, cos) in ring() {
                    let n = [cos * a.sin(), sin, cos * a.cos()];
                    g.put(place(add(mid, n, puff), ya), fur(a, n), COAT);
                }
            }
            // große Schleife auf der Brust, kleine mit goldenem Stern am Hals
            let at = |q: V| place([q[0], q[1] + 73.0, q[2] + 11.0], ya);
            bow(&mut g, 8.5, 4.4, 8.5, at);
            ball(&mut g, at([0.0, 0.0, 1.0]), [1.6, 1.9, 1.2], BOW, |n| if n[1] < -0.3 { 0x6c9c58 } else { 0x2c6838 });
            let at = |q: V| place([q[0], q[1] + 64.4, q[2] + 6.0], ya);
            bow(&mut g, 5.4, 2.6, 2.6, at);
            for (x, y) in [(0, -1), (-1, 0), (0, 0), (1, 0), (0, 1)] {
                for i in 0..9 { g.put(at([x as f32 + (i % 3 - 1) as f32 * 0.33, y as f32 + (i / 3 - 1) as f32 * 0.33, 1.8]), GOLD, BOW); }
            }

            // Mütze: weicher Beutel, der nach links fällt, Pelzrand mit bunten Sternen, großer Bommel
            let e = EYE as f32;
            let felt = |n: V, k: f32| if (n[0] * 5.0 + n[1] * 4.0 + k).sin() > 0.86 { 0x8c1428 } else if n[1] < -0.55 && n[0] < 0.3 { 0xe03c48 } else if n[0] > 0.7 { 0xa41c2c } else { 0xc42434 };
            for a in 0..=44 { for b in 0..150 {
                let (a, b) = (a as f32 / 44.0 * PI * 0.5, b as f32 / 150.0 * TAU);
                let n = [a.sin() * b.sin(), -a.cos(), a.sin() * b.cos()];
                g.put(hp([n[0] * 18.0 - 1.0 * (1.0 - a.sin()), e - 14.0 + n[1] * 15.5, n[2] * 16.0]), felt(n, 0.4), HAT);
            } }
            let sw = lag.hair * 0.5 + (f.t * 1.2).sin() * 0.5;
            let tip = [-22.0 + sw, e + 0.5, 4.0];
            let path = [[-9.0, e - 22.0, 0.0], [-15.5, e - 19.0, 0.0], [-20.5 + sw * 0.4, e - 12.0, 1.0], tip];
            for (k, r) in [(0usize, (6.0, 6.0)), (1, (6.0, 4.6)), (2, (4.6, 2.4))] {
                tube(&mut g, hp(path[k]), hp(path[k + 1]), r.0, r.1, HAT, |u, _, n| felt(n, k as f32 + u));
                ball(&mut g, hp(path[k]), [r.0; 3], HAT, |n| felt(n, k as f32));
            }
            for i in 0..300 {
                let a = i as f32 / 300.0 * TAU - PI;
                let puff = 2.9 + (a * 13.0).sin() * 0.25;
                let mid = [16.6 * a.sin(), e - 14.5 + 3.2 * a.sin() * a.sin(), 14.4 * a.cos()];
                for &(sin, cos) in ring() {
                    let n = [cos * a.sin(), sin, cos * a.cos()];
                    g.put(hp(add(mid, n, puff)), fur(a, n), HAT);
                }
            }
            for (a, c) in [(-0.98f32, 0x58b0f0), (-0.52, 0x24a03c), (-0.08, 0xb82838), (0.36, GOLD), (0.84, 0x2858d8)] {
                let mid = [16.6 * a.sin(), e - 14.5 + 3.2 * a.sin() * a.sin(), 14.4 * a.cos()];
                for (y, row) in ["..#..", "#####", ".###.", ".#.#."].iter().enumerate() {
                    for (x, ch) in row.bytes().enumerate() { if ch == b'#' {
                        for i in 0..9 {
                            let (dx, dy) = (x as f32 - 2.0 + (i % 3 - 1) as f32 * 0.33, y as f32 - 1.5 + (i / 3 - 1) as f32 * 0.33);
                            g.put(hp([mid[0] + dx * a.cos() + a.sin() * 3.6, mid[1] + dy, mid[2] - dx * a.sin() + a.cos() * 3.6]), c, HAT);
                        }
                    } }
                }
            }
            ball(&mut g, hp(tip), [6.0, 6.0, 6.0], HAT + 1, |n| {
                let k = (n[0] * 11.0 + n[1] * 5.0).sin() + (n[1] * 12.0 - n[0] * 4.0).sin();
                if n[1] > 0.65 || k > 1.3 { FUR_DK } else if k < -1.4 { 0xffffff } else { FUR }
            });
        }

        // Beine: geringelte Strümpfe, Monster-Hausschuhe
        for (i, d) in [(0usize, -1.0f32), (1, 1.0)] {
            let (out, up, fwd) = p.foot[i];
            let a = p.yaw - p.twist * 0.5;
            let hip = place([d * 3.9, 86.0, 0.0], a);
            let t = turn([d * out, 0.0, fwd], p.yaw);
            let ankle = [t[0] + p.hip * 0.15, FLOOR - 4.0 - up - p.up, t[2]];
            // Knie nach vorn, wenn der Weg kürzer ist als das Bein
            let len = 21.0f32;
            let gap = ((ankle[0] - hip[0]).powi(2) + (ankle[1] - hip[1]).powi(2) + (ankle[2] - hip[2]).powi(2)).sqrt().min(len);
            let bend = ((len * len - gap * gap).max(0.0)).sqrt() * 0.5;
            let knee = add(add(hip, add(ankle, hip, -1.0), 0.5), turn([d * 0.35, 0.0, 1.0], p.yaw), bend);
            let col = |v: f32, y: f32, n: V| {                     // v: 0 Hüfte, 1 Knöchel
                let k = if n[0] > 0.6 { 0.84 } else { 1.0 };
                let top = if i == 0 { 0.36 } else { 0.26 };
                if v < top { return shade(if i == 0 && v > 0.1 { if (v * 40.0 + n[0]) as i32 % 3 == 0 { 0xc4a0a0 } else { 0xe8dcdc } } else { l.skin }, k); }
                shade(if ((FLOOR - y) / 2.6) as i32 % 2 == 0 { 0x5a8650 } else { 0x2c2a32 }, k)
            };
            tube(&mut g, hip, knee, 2.7, 2.3, LEG + i as u8, |u, _, n| col(u * 0.5, lerp(hip[1], knee[1], u) - lift, n));
            tube(&mut g, knee, ankle, 2.3, 1.9, LEG + i as u8, |u, _, n| col(0.5 + u * 0.5, lerp(knee[1], ankle[1], u) - lift, n));
            let splay = p.yaw + d * 0.35;
            let at = |q: V| { let r = turn(q, splay); [ankle[0] + r[0], ankle[1] + r[1], ankle[2] + r[2]] };
            let id = SHOE + i as u8;
            for a in 0..=20 { for b in 0..44 {
                let (a, b) = (a as f32 / 20.0 * PI, b as f32 / 44.0 * TAU);
                let n = [a.sin() * b.sin(), -a.cos(), a.sin() * b.cos()];
                let y = 1.6 + n[1] * 2.9;
                let sole = y > 3.0;
                let eye = n[2] > 0.45 && (n[1] + 0.2).abs() < 0.26;
                let c = if sole { 0x2a2c30 } else if eye && (n[0] * d + 0.45).abs() < 0.21 { 0xc03c3c } else if eye && (n[0] * d - 0.42).abs() < 0.2 { 0x24242c } else if n[0].abs() < 0.07 && n[1] < -0.2 { 0x4c7452 } else { shade(0x78a67c, if n[0] > 0.7 { 0.85 } else { 1.0 }) };
                g.put(at([n[0] * 3.7, y.min(3.9), 1.8 + n[2] * 4.6]), c, id);
            } }
            ball(&mut g, at([-d * 2.4, -1.6, 2.2]), [1.3, 1.3, 1.3], id, |_| 0xe0e4e0);
            ball(&mut g, at([d * 2.6, -1.4, 2.0]), [1.2, 1.4, 0.9], id, |_| 0x9cd0a8);
        }

        // Plüschtier in der Tasche
        {
            let y = 85.5;
            let q = |v: V| { let t = place([v[0], v[1], v[2]], yaw(y) - lag.spin * 0.2); [t[0] + lag.hem * 0.4, t[1], t[2]] };
            let o = [12.2, y, 5.4];
            for i in 0..=16 { for k in 0..26 {
                let (a, b) = (i as f32 / 16.0 * PI, k as f32 / 26.0 * TAU);
                let n = [a.sin() * b.sin(), -a.cos(), a.sin() * b.cos()];
                let c = if n[2] > 0.3 && (n[0] - 0.35).abs() < 0.3 && (n[1]).abs() < 0.3 { 0xc03c3c } else if n[2] > 0.3 && (n[0] + 0.45).abs() < 0.22 && n[1].abs() < 0.3 { 0x202028 } else if n[1] < -0.75 { 0xe8f0e8 } else { 0x58bc74 };
                g.put(q([o[0] + n[0] * 2.9, o[1] + n[1] * 2.6, o[2] + n[2] * 2.2]), c, TOY);
            } }
            for d in [-1.0f32, 1.0] { ball(&mut g, q([o[0] + d * 2.6, o[1] - 2.0, o[2]]), [1.2, 1.2, 0.9], TOY, |_| 0x86dca0); }
        }

        // Arme in weiten Ärmeln, die über die Hände reichen
        for (i, d) in [(0usize, -1.0f32), (1, 1.0)] {
            let a = p.arm[i];
            let ya = yaw(66.0);
            let sh = place([d * 7.6, 68.0, 0.0], ya);
            let dir = |up: f32, fwd: f32| turn([d * up.sin() * fwd.cos(), up.cos(), up.sin() * fwd.sin()], ya);
            let (u1, u2) = (dir(a.up, a.fwd), dir(a.low, a.low_fwd));
            let el = add(sh, u1, 9.4);
            let wr = add(el, u2, 8.6);
            let flop = unit(add(add(u2, lag.sleeve[i], 1.0), [0.0, 1.0, 0.0], 0.3));
            let end = add(wr, flop, 5.2);
            let id = ARM + i as u8;
            let col = |n: V| shade(cloth, if n[1] > 0.55 { 0.84 } else if n[1] < -0.7 { 1.08 } else { 1.0 });
            // das erste Stück gehört zur Jacke, damit an der Schulter keine Kante entsteht
            tube(&mut g, sh, add(sh, u1, 3.0), 2.9, 2.9, COAT, |_, _, n| col(n));
            tube(&mut g, add(sh, u1, 2.6), el, 2.9, 2.9, id, |_, _, n| col(n));
            ball(&mut g, el, [2.9, 2.9, 2.9], id, col);
            tube(&mut g, el, wr, 2.9, 3.7, id, |u, _, n| if u < 0.18 && n[1] > 0.0 { fold } else { col(n) });
            ball(&mut g, wr, [3.6, 3.6, 3.6], id, col);
            tube(&mut g, wr, end, 3.7, 4.5, id, |u, q, n| if gown && u > 0.45 { fur(q, n) } else if !gown && u > 0.62 && u < 0.84 && (q / TAU * 12.0).rem_euclid(2.0) < 1.2 { seam_col } else { col(n) });
            // Fingerspitzen, die beim Tippen aus dem Ärmel schauen
            for k in 0..if p.keys[i] > 0.5 { 3 } else { 0 } {
                let side = unit(cross(flop, [0.0, 0.0, 1.0]));
                let tap = if p.tap == Some(k) { 0.9 } else { 0.0 };
                let at = add(end, side, (k as f32 - 1.0) * 2.2);
                tube(&mut g, add(at, flop, -1.0), add(at, flop, 1.3 + tap), 0.8, 0.7, id, |u, _, _| if u > 0.8 { l.skin_sh } else { l.skin });
            }
            for k in 0..9 { tube(&mut g, add(end, flop, -0.3), add(end, flop, 0.0), k as f32 * 0.5, k as f32 * 0.5, id, |_, _, _| lining); }
        }

        // Kontur: außen herum und dort, wo ein Teil deutlich vor einem anderen liegt
        let mut out = Img::new(DW, DH);
        let mut arms = vec![false; n];
        for y in 0..DH { for x in 0..DW {
            let i = (y * DW + x) as usize;
            let arm = |i: usize| g.id[i] == ARM || g.id[i] == ARM + 1;
            arms[i] = arm(i);
            let mut edge = false;
            for (a, b) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let (x, y) = (x + a, y + b);
                if x < 0 || y < 0 || x >= DW || y >= DH { continue; }
                let j = (y * DW + x) as usize;
                let over = g.id[j] > 0 && (g.id[i] == 0 || (g.id[i] != g.id[j] && g.z[j] > g.z[i] + 1.2 && !(g.id[i] == HORN && g.id[j] == HEAD)));
                edge |= over;
                arms[i] |= over && arm(j);
            }
            if edge { out.put(x, y, OUT); } else if g.id[i] > 0 { out.put(x, y, g.c[i]); }
        } }
        (out, arms)
    }

    /// Haltung ohne Übergang. Arme: Winkel wie bei `Arm`
    fn pose(m: Mood, f: &Frame, t: f32, since: f32) -> Pose {
        // Hände auf der Tastatur, Ärmel fallen darüber
        const KEYS: Arm = Arm { up: 0.42, fwd: 0.75, low: 0.62, low_fwd: 1.9 };
        let sway = (t * 1.2).sin();
        let breath = (t * 1.7).sin();
        let mut p = Pose {
            hip: 0.0, up: 0.0, dip: 0.35 + 0.35 * breath, tilt: 0.25 * sway,
            yaw: 0.0, twist: 0.0, nod: f.look.0 * 0.45,
            arm: [KEYS; 2], foot: [(4.4, 0.0, 0.0); 2], keys: [1.0; 2], tap: None,
        };
        // Die Füße baumeln abwechselnd
        for (k, d) in [(0, -1.0f32), (1, 1.0)] {
            p.foot[k] = (4.4, 0.8 + 0.8 * (t * 1.8 + d * 1.2).sin(), 1.5 * (t * 1.8 + d * 1.2).cos());
        }
        // Der Monitor steht links
        if at_screen(f) { p.nod = -0.26; p.twist = -0.06; }
        match m {
            Mood::Type => {
                for (k, d) in [(0, -1i32), (1, 1)] {
                    let q = t * 6.5 + k as f32 * 0.5;
                    let (n, u) = (q.floor() as i32, q.fract());
                    let key = |n: i32| (rnd(n, 40 + d) % 7) as f32 / 3.0 - 1.0;
                    let at = lerp(key(n), key(n + 1), ease(u * 2.2));
                    p.arm[k].low_fwd += at * 0.3;
                    p.arm[k].low += 0.22 * (u * PI).sin();
                }
                p.tap = Some((t * 13.0) as i32 % 3);
                p.dip = 0.6 + 0.3 * (t * 5.0).sin();
            }
            Mood::Read => {
                // eine Hand scrollt, die andere stützt sich auf
                p.arm[1].low += if (t * 1.4).fract() < 0.15 { 0.12 } else { 0.0 };
                p.tilt = -0.8;
            }
            Mood::Think => {
                p.arm[1] = Arm { up: 0.75, fwd: 1.15, low: 2.3 + 0.05 * (t * 1.6).sin(), low_fwd: 2.0 };
                p.keys[1] = 0.0;
                p.tilt = 1.2;
                if !at_screen(f) { p.nod = 0.22; }
            }
            Mood::Ask => {
                // winken aus dem Unterarm, der weite Ärmel schlackert
                p.arm[1] = Arm { up: 1.75, fwd: 0.25, low: 2.55 + 0.5 * (t * 7.0).sin(), low_fwd: 0.2 };
                p.keys[1] = 0.0;
                p.tilt = 0.8;
            }
            Mood::Done if since < 2.6 => {
                // eine Drehung mit fliegendem Haar, dann wiegen sich die Arme wie im Tanz
                let u = ((since - 0.15) / 1.15).clamp(0.0, 1.0);
                p.yaw = TAU * ease(u);
                p.up = 2.4 * (u * PI).sin();
                p.keys = [0.0; 2];
                p.nod = 0.0;
                let w = (t * 7.0).sin();
                for (k, d) in [(0, -1.0f32), (1, 1.0)] {
                    p.arm[k] = Arm { up: 1.95 - 0.2 * d * w, fwd: 0.2, low: 2.5 - 0.35 * d * (t * 7.0 - 0.6).sin(), low_fwd: 0.1 };
                }
                p.tilt = -1.4 * w * u;
            }
            Mood::Error => {
                // Hände an den Kopf
                let w = (t * 9.0).sin() * 0.05;
                p.arm = [Arm { up: 1.75 + w, fwd: 0.5, low: 2.75 - w, low_fwd: 1.7 }; 2];
                p.keys = [0.0; 2];
                p.tilt = 1.2 * (t * 4.0).sin();
            }
            Mood::Sleep => {
                p.dip = 4.0 + 0.6 * (t * 1.1).sin();
                p.tilt = 1.6;
                p.nod = 0.25;
                p.foot = [(4.4, 0.0, 0.0); 2];
            }
            // Ab und zu strecken
            Mood::Idle if t % 26.0 > 23.0 => {
                let e = ease(((t % 26.0 - 23.0) / 3.0 * PI).sin() * 1.8);
                for a in &mut p.arm { *a = mix(*a, Arm { up: 2.3, fwd: 0.2, low: 2.75, low_fwd: 0.5 }, e); }
                p.keys = [1.0 - e; 2];
                p.up = 1.5 * e;
            }
            _ => {}
        }
        p
    }

    fn mix(a: Arm, b: Arm, u: f32) -> Arm {
        Arm { up: lerp(a.up, b.up, u), fwd: lerp(a.fwd, b.fwd, u), low: lerp(a.low, b.low, u), low_fwd: lerp(a.low_fwd, b.low_fwd, u) }
    }

    /// Weich von der vorigen Haltung in die neue; `back` Sekunden früher, daraus ergibt sich der Nachschwung
    fn blend(f: &Frame, back: f32) -> Pose {
        let (t, since) = (f.t - back, (f.since - back).max(0.0));
        let (a, mut p) = (pose(f.prev, f, t, 99.0), pose(f.mood, f, t, since));
        let u = ease(since / 0.45);
        if u >= 1.0 { return p; }
        let l = |a: f32, b: f32| lerp(a, b, u);
        (p.hip, p.up, p.dip, p.tilt, p.twist, p.nod) = (l(a.hip, p.hip), l(a.up, p.up), l(a.dip, p.dip), l(a.tilt, p.tilt), l(a.twist, p.twist), l(a.nod, p.nod));
        for k in 0..2 {
            p.arm[k] = mix(a.arm[k], p.arm[k], u);
            p.keys[k] = l(a.keys[k], p.keys[k]);
            p.foot[k] = (l(a.foot[k].0, p.foot[k].0), l(a.foot[k].1, p.foot[k].1), l(a.foot[k].2, p.foot[k].2));
        }
        p
    }

    /// Die Figur an ihrem Platz: Bild, Armstellen und wohin das Bild gehört
    pub(super) fn at_desk(f: &Frame) -> (Img, Vec<bool>, i32, i32) {
        let p = blend(f, 0.0);
        let q = blend(f, 0.1);
        let hand = |p: &Pose, k: usize| -> V {
            let (a, d) = (p.arm[k], if k == 0 { -1.0 } else { 1.0 });
            let dir = |u: f32, w: f32| [d * u.sin() * w.cos(), u.cos(), u.sin() * w.sin()];
            add(add([0.0, p.dip - p.up, 0.0], dir(a.up, a.fwd), 9.4), dir(a.low, a.low_fwd), 8.6)
        };
        let sleeve = [0, 1].map(|k| {
            let (a, b) = (hand(&p, k), hand(&q, k));
            turn([0, 1, 2].map(|j| (-(a[j] - b[j]) * 0.18).clamp(-0.9, 0.9)), p.yaw)
        });
        let lag = Lag {
            hair: (f.t * 1.2 - 0.8).sin() * 0.8 - (p.tilt - q.tilt) * 2.0,
            spin: ((p.yaw - q.yaw) * 1.3).clamp(-1.0, 1.0),
            hem: -(p.tilt - q.tilt),
            sleeve,
        };
        let (g, arms) = figure(f, &p, &lag);
        (g, arms, -DW / 2, 66 - LIFT - EYE)
    }
}
