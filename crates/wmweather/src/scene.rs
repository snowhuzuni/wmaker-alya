//! The weather as a small moving picture. Everything follows from the time, nothing is remembered between two pictures.
use dockapp::paint::{fade, Pen};
use dockapp::wmcommon::tr;
use std::f64::consts::TAU;

pub const W: f64 = 56.0;
pub const H: f64 = 42.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Clear,
    Fair,
    Overcast,
    Fog,
    Drizzle,
    Rain,
    Pour,
    Sleet,
    Snow,
    Blizzard,
    Thunder,
    Hail,
}
use Kind::*;

/// Everything there is to see, with the word for `--scene` and the speed of the wind in km/h. The storm is wind under clouds.
pub const ALL: [(&str, Kind, f64); 13] = [
    ("clear", Clear, 8.0),
    ("fair", Fair, 12.0),
    ("overcast", Overcast, 12.0),
    ("fog", Fog, 4.0),
    ("drizzle", Drizzle, 8.0),
    ("rain", Rain, 15.0),
    ("pour", Pour, 30.0),
    ("sleet", Sleet, 15.0),
    ("snow", Snow, 8.0),
    ("blizzard", Blizzard, 35.0),
    ("thunder", Thunder, 25.0),
    ("hail", Hail, 25.0),
    ("storm", Overcast, 85.0),
];

/// From here on the wind itself is shown.
pub const STORM: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scene {
    pub kind: Kind,
    pub day: bool,
    pub wind: f64,
}

impl Scene {
    pub fn test(i: usize, day: bool) -> Scene {
        let (_, kind, wind) = ALL[i % ALL.len()];
        Scene { kind, day, wind }
    }
    pub fn name(&self) -> &'static str {
        match self.kind {
            Clear | Fair | Overcast if self.wind >= STORM => tr("Sturm", "Storm"),
            Clear if self.day => tr("Sonnig", "Sunny"),
            Clear => tr("Klar", "Clear"),
            Fair => tr("Leicht bewölkt", "Partly cloudy"),
            Overcast => tr("Bedeckt", "Overcast"),
            Fog => tr("Nebel", "Fog"),
            Drizzle => tr("Nieselregen", "Drizzle"),
            Rain => tr("Regen", "Rain"),
            Pour => tr("Starker Regen", "Heavy rain"),
            Sleet => tr("Gefrierender Regen", "Freezing rain"),
            Snow => tr("Schnee", "Snow"),
            Blizzard => tr("Starker Schneefall", "Heavy snow"),
            Thunder => tr("Gewitter", "Thunderstorm"),
            Hail => tr("Gewitter mit Hagel", "Thunderstorm with hail"),
        }
    }
}

/// Weather code of the WMO as Open-Meteo gives it
pub fn kind(code: i64) -> Option<Kind> {
    Some(match code {
        0 => Clear,
        1 | 2 => Fair,
        3 => Overcast,
        45 | 48 => Fog,
        51 | 53 | 55 => Drizzle,
        56 | 57 | 66 | 67 => Sleet,
        61 | 63 | 80 | 81 => Rain,
        65 | 82 => Pour,
        71 | 73 | 77 | 85 => Snow,
        75 | 86 => Blizzard,
        95 => Thunder,
        96 | 99 => Hail,
        _ => return None,
    })
}

/// The same "random" number from 0 to 1 every time
fn rnd(i: usize, salt: u32) -> f64 {
    ((i as f64 * 127.1 + salt as f64 * 311.7).sin() * 43758.5453).rem_euclid(1.0)
}

fn sky(s: &Scene) -> (u32, u32) {
    match (s.kind, s.day) {
        _ if s.day && s.wind >= STORM && matches!(s.kind, Clear | Fair | Overcast) => (0xff55626f, 0xff9aa7b0),
        (Clear | Fair, true) => (0xff2f7fd6, 0xffa6d8f8),
        (Clear | Fair, false) => (0xff050818, 0xff1d2d5c),
        (Overcast, true) => (0xff77848f, 0xffb4bdc4),
        (Fog, true) => (0xff939c9f, 0xffc6cac8),
        (Drizzle, true) => (0xff6b7987, 0xffa3afb8),
        (Rain | Sleet, true) => (0xff4c5a68, 0xff8894a0),
        (Pour, true) => (0xff35414e, 0xff67747f),
        (Snow, true) => (0xff8696ab, 0xffcfd9e5),
        (Blizzard, true) => (0xff76859a, 0xffb9c5d3),
        (Thunder | Hail, true) => (0xff232838, 0xff565c74),
        (Fog, false) => (0xff1b2025, 0xff3b4247),
        (Snow | Blizzard, false) => (0xff10172a, 0xff36425c),
        _ => (0xff080b13, 0xff252c3b),
    }
}

fn white(k: Kind) -> bool {
    matches!(k, Snow | Blizzard)
}

/// A star of rays around a warm disc
fn sun(p: &Pen, x: f64, y: f64, r: f64, t: f64) {
    for (d, a) in [(3.0, 0.10), (2.3, 0.14), (1.6, 0.22)] {
        p.disc(x, y, r * (d + 0.12 * (t * 1.3).sin()), fade(0xfffff2a0, a));
    }
    for i in 0..10 {
        let a = i as f64 * TAU / 10.0 + t * 0.35;
        let far = r * if i % 2 == 0 { 2.1 } else { 1.75 } + 0.5 * (t * 2.2 + i as f64).sin();
        let at = |r: f64, a: f64| (x + r * a.cos(), y + r * a.sin());
        p.poly(&[at(r * 1.25, a - 0.17), at(far, a), at(r * 1.25, a + 0.17)], 0xffffd84a);
    }
    p.disc(x, y, r, 0xffffb81c);
    p.disc(x - r * 0.12, y - r * 0.12, r * 0.8, 0xffffdc5e);
}

fn moon(p: &Pen, x: f64, y: f64, r: f64) {
    p.disc(x, y, r * 1.9, 0x14dfe6ff);
    p.disc(x, y, r * 1.45, 0x1edfe6ff);
    // Outer edge down one side, inner edge back up
    let edge = |k: f64| (0..=16).map(move |i| (i as f64 / 16.0 * TAU / 2.0 - TAU / 4.0, k));
    let v: Vec<(f64, f64)> = edge(1.0).chain(edge(0.35).collect::<Vec<_>>().into_iter().rev()).map(|(a, k)| (a.cos() * k * r, a.sin() * r)).collect();
    let (c, s) = (0.87, 0.5);
    p.poly(&v.iter().map(|(a, b)| (x - a * c - b * s, y - a * s + b * c)).collect::<Vec<_>>(), 0xfff6efc8);
}

fn stars(p: &Pen, t: f64) {
    for i in 0..17 {
        let (x, y) = (rnd(i, 1) * W, rnd(i, 2) * 29.0);
        let v = 0.55 + 0.45 * (t * (0.8 + 1.7 * rnd(i, 3)) + 9.0 * rnd(i, 4)).sin();
        p.disc(x, y, 0.45 + 0.35 * rnd(i, 5), fade(0xffffffff, v));
    }
    // now and then one falls
    let (n, u) = ((t / 11.0).floor() as usize, t % 11.0 - 6.0);
    if (0.0..0.7).contains(&u) {
        let (x, y) = (8.0 + 22.0 * rnd(n, 6) + u * 34.0, 3.0 + 6.0 * rnd(n, 7) + u * 15.0);
        p.line((x - 7.0, y - 3.1), (x, y), 0.7, fade(0xffffffff, 0.35 * (1.0 - u)));
        p.line((x - 3.0, y - 1.3), (x, y), 0.9, fade(0xffffffff, 1.0 - u));
    }
}

fn cloud(p: &Pen, x: f64, y: f64, s: f64, light: u32, dark: u32) {
    const PUFFS: [(f64, f64, f64); 5] = [(-8.0, 0.6, 4.0), (-3.4, -2.6, 5.2), (3.0, -1.6, 4.8), (8.2, 1.0, 3.6), (0.0, 1.0, 4.4)];
    for (dy, k, c) in [(0.9, 1.0, dark), (-0.5, 0.88, light)] {
        for (a, b, r) in PUFFS {
            p.disc(x + a * s, y + (b + dy) * s, r * s * k, c);
        }
    }
}

/// Clouds that drift with the wind, each at its own height and speed. `cover` is the number of them.
fn clouds(p: &Pen, s: &Scene, t: f64, cover: usize) {
    let (light, dark) = match (s.kind, s.day) {
        (Clear | Fair, true) => (0xffffffff, 0xffd3e2ef),
        (Clear | Fair, false) => (0xff5d6b90, 0xff3b466a),
        (Thunder | Hail, true) => (0xff5b6178, 0xff3b4055),
        (Pour, true) => (0xff77838f, 0xff55616d),
        (Snow | Blizzard, true) => (0xffe9eef5, 0xffb7c3d2),
        (_, true) => (0xffd0d7dc, 0xff98a4ae),
        (Thunder | Hail | Pour, false) => (0xff343a4d, 0xff20253a),
        (_, false) => (0xff4a5468, 0xff2f384b),
    };
    let v = 0.8 + s.wind.clamp(0.0, 120.0) * 0.11;
    for i in 0..cover {
        let size = 0.8 + 0.35 * rnd(i, 11);
        // Evenly spread, so that there is always one to see
        let x = ((i as f64 + 0.35) / cover as f64 * 84.0 + t * v * (0.75 + 0.5 * (i % 3) as f64 / 2.0)).rem_euclid(84.0) - 14.0;
        cloud(p, x, 6.5 + 5.0 * rnd(i, 12) + (t * 0.5 + i as f64).sin() * 0.4, size, light, dark);
    }
}

/// How large the place is, by the number of people
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
    Farm,
    Village,
    Town,
    City,
    Metropolis,
}
use Size::*;

pub const SIZES: [(&str, Size); 5] = [("farm", Farm), ("village", Village), ("town", Town), ("city", City), ("metropolis", Metropolis)];

impl Size {
    pub fn of(people: u64) -> Size {
        match people {
            0..=499 => Farm,
            500..=9_999 => Village,
            10_000..=99_999 => Town,
            100_000..=999_999 => City,
            _ => Metropolis,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Farm => tr("Einzelnes Haus", "Single house"),
            Village => tr("Dorf", "Village"),
            Town => tr("Kleinstadt", "Town"),
            City => tr("Großstadt", "City"),
            Metropolis => tr("Millionenstadt", "Metropolis"),
        }
    }
}

fn area(p: &Pen, x: f64, y: f64, w: f64, h: f64, c: u32) {
    p.poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], c);
}

/// What the houses need to know
struct Street<'a> {
    p: &'a Pen,
    day: bool,
    /// lights are on
    dark: bool,
    white: bool,
    wind: f64,
    t: f64,
}

impl Street<'_> {
    fn snow(&self) -> u32 {
        if self.day {
            0xffffffff
        } else {
            0xffaab6cb
        }
    }
    /// Somebody switches this light on or off every now and then.
    fn window(&self, id: usize) -> u32 {
        let turn = (self.t / (7.0 + 9.0 * rnd(id, 81)) + rnd(id, 82)).floor() as usize % 97;
        match (self.dark, rnd(id + 211 * turn, 83) < 0.6) {
            (true, true) if id % 5 == 0 => 0xffbfe0ff,
            (true, true) => 0xffffd870,
            (true, false) if self.day => 0xff46505c,
            (true, false) => 0xff20242f,
            _ => 0xff5b7f9c,
        }
    }
    fn smoke(&self, x: f64, y: f64) {
        for i in 0..5 {
            let u = (self.t * 0.28 + i as f64 / 5.0 + x * 0.13).rem_euclid(1.0);
            let c = fade(if self.day { 0xffeef0f2 } else { 0xff8890a0 }, 0.42 * (1.0 - u));
            self.p.disc(x + (self.wind * 0.12 + 1.0) * u * u * 4.0 + (self.t + i as f64).sin() * 0.4, y - 9.0 * u, 0.7 + 1.6 * u, c);
        }
    }
    /// The farm house, seen from near
    fn farm(&self) {
        let (p, day) = (self.p, self.day);
        let (wall, roof) = if day { (0xffe6d5b8, 0xffa3452f) } else { (0xff4d4a52, 0xff3a2529) };
        self.smoke(46.3, 28.0);
        area(p, 45.4, 28.4, 1.7, 3.6, if day { 0xff8a4a3a } else { 0xff33262b });
        area(p, 38.6, 33.5, 9.8, 5.5, wall);
        p.poly(&[(37.0, 34.0), (43.5, 29.2), (50.0, 34.0)], if self.white { self.snow() } else { roof });
        area(p, 40.2, 35.2, 2.4, 2.3, if self.dark { 0xffffd870 } else { 0xff5b7f9c });
        area(p, 44.6, 35.2, 2.1, 3.8, if day { 0xff7a4b32 } else { 0xff2b2226 });
    }
    /// A small house with a gable; `y` is the edge of the roof.
    fn house(&self, x: f64, y: f64, w: f64, id: usize) {
        let walls = if self.day { [0xffe6d5b8, 0xffd9c0a0, 0xffe9e2d4, 0xffcfae90] } else { [0xff4d4a52, 0xff45434d, 0xff504d58, 0xff403c44] };
        let roofs = if self.day { [0xffa3452f, 0xff8c4a38, 0xff6f4a42, 0xffb0553a] } else { [0xff3a2529, 0xff33262b, 0xff2c2429, 0xff3d282b] };
        area(self.p, x, y, w, 42.0 - y, walls[id % 4]);
        self.p.poly(&[(x - 0.7, y + 0.2), (x + w / 2.0, y - w * 0.5), (x + w + 0.7, y + 0.2)], if self.white { self.snow() } else { roofs[id % 4] });
        for i in 0..(w / 2.6) as usize {
            area(self.p, x + 1.0 + 2.5 * i as f64, y + 1.2, 1.3, 1.4, self.window(id * 13 + i));
        }
    }
    fn church(&self, x: f64, y: f64) {
        let (wall, roof) = if self.day { (0xffe9e2d4, 0xff55707a) } else { (0xff56535d, 0xff27333b) };
        let roof = if self.white { self.snow() } else { roof };
        area(self.p, x + 3.0, y + 5.5, 7.0, 42.0 - y, wall);
        self.p.poly(&[(x + 3.0, y + 5.7), (x + 4.5, y + 2.6), (x + 9.2, y + 2.6), (x + 10.6, y + 5.7)], roof);
        area(self.p, x, y, 3.6, 42.0 - y, wall);
        self.p.poly(&[(x - 0.4, y + 0.2), (x + 1.8, y - 7.5), (x + 4.0, y + 0.2)], roof);
        self.p.line((x + 1.8, y - 9.4), (x + 1.8, y - 7.0), 0.5, 0xffd9b04a);
        self.p.disc(x + 1.8, y + 2.2, 0.9, if self.dark { 0xffffe9a8 } else { 0xff3b4650 });
    }
    /// A block with flat roof and rows of windows
    fn block(&self, x: f64, y: f64, w: f64, id: usize) {
        let walls = if self.day { [0xffa9b3bd, 0xffc2b8a8, 0xff8c9aa8, 0xffb39c8a, 0xff75889a] } else { [0xff2c3342, 0xff343340, 0xff252d3c, 0xff38323a, 0xff202939] };
        let c = walls[id % 5];
        area(self.p, x, y, w, 42.0 - y, c);
        area(self.p, x + w - 0.8, y, 0.8, 42.0 - y, 0x30000000);
        if self.white {
            area(self.p, x, y - 0.5, w, 1.1, self.snow());
        }
        let n = ((w - 0.8) / 1.9) as usize;
        let gap = (w - n as f64 * 1.1) / (n + 1) as f64;
        for r in 0..((37.5 - y) / 2.3).max(0.0) as usize {
            for i in 0..n {
                area(self.p, x + gap + i as f64 * (1.1 + gap), y + 1.3 + 2.3 * r as f64, 1.1, 1.3, self.window(id * 131 + r * 11 + i));
            }
        }
    }
    /// A red light on top, against aircraft
    fn beacon(&self, x: f64, y: f64, phase: f64) {
        if (self.t * 0.7 + phase).rem_euclid(1.0) < 0.5 {
            self.p.disc(x, y, 1.7, 0x50ff3020);
            self.p.disc(x, y, 0.7, 0xffff4030);
        }
    }
    fn tower(&self, x: f64) {
        let c = if self.day { 0xffd5dbe0 } else { 0xff4a5266 };
        self.p.poly(&[(x - 1.3, 42.0), (x - 0.5, 14.0), (x + 0.5, 14.0), (x + 1.3, 42.0)], c);
        self.p.line((x, 5.0), (x, 14.0), 0.6, if self.day { 0xffc05040 } else { 0xff5a4650 });
        self.p.disc(x, 15.5, 2.6, if self.day { 0xffb4c0ca } else { 0xff3b435a });
        area(self.p, x - 2.4, 15.2, 4.8, 0.9, if self.dark { 0xffffd870 } else { 0xff5b7f9c });
        self.beacon(x, 4.6, 0.0);
    }
    /// Cars in both directions
    fn traffic(&self, n: usize) {
        area(self.p, 0.0, 38.4, W, 4.0, if self.day { 0xff5a6068 } else { 0xff151921 });
        if self.white {
            area(self.p, 0.0, 38.0, W, 0.8, self.snow());
        }
        for i in 0..n {
            let right = i % 2 == 0;
            let far = (rnd(i, 91) * 70.0 + self.t * (6.0 + 5.0 * rnd(i, 92))).rem_euclid(70.0) - 7.0;
            let (x, y, d) = if right { (far, 40.6, 1.0) } else { (W - far, 39.1, -1.0) };
            let c = [0xffd04a3a, 0xff3f78c0, 0xffe8e8e8, 0xffe0b030, 0xff404650][i % 5];
            area(self.p, x - 1.5, y, 3.0, 1.0, if self.day { c } else { 0xff2c323e });
            area(self.p, x - 0.8, y - 0.6, 1.6, 0.7, if self.day { 0xff31404e } else { 0xff252b36 });
            if self.dark {
                self.p.poly(&[(x + 1.5 * d, y + 0.3), (x + 6.0 * d, y - 0.5), (x + 6.0 * d, y + 1.5)], 0x38fff0b0);
                self.p.disc(x + 1.5 * d, y + 0.5, 0.5, 0xfffff4c8);
                self.p.disc(x - 1.5 * d, y + 0.5, 0.45, 0xffff3828);
            }
        }
    }
}

fn ground(p: &Pen, s: &Scene, t: f64, size: Size) {
    let (far, near) = match (white(s.kind), s.day) {
        (true, true) => (0xffd3dde8, 0xfff4f7fb),
        (true, false) => (0xff66748f, 0xff8e9cb5),
        (_, true) if matches!(s.kind, Clear | Fair) => (0xff5c9e55, 0xff3f8147),
        (_, true) => (0xff4d7350, 0xff375a3f),
        (_, false) => (0xff16281f, 0xff0f1c18),
    };
    let st = Street { p, day: s.day, dark: !s.day || matches!(s.kind, Thunder | Hail | Pour), white: white(s.kind), wind: s.wind, t };
    let hill = || p.disc(40.0, 80.0, 42.8, near);
    p.disc(12.0, 80.0, 45.0, far);
    match size {
        Farm => {
            st.farm();
            hill();
        }
        Village => {
            st.church(27.0, 30.0);
            st.smoke(43.0, 31.0);
            for (i, (x, y, w)) in [(20.0, 35.6, 5.6), (39.5, 34.0, 6.2), (48.0, 34.8, 6.0)].into_iter().enumerate() {
                st.house(x, y, w, i);
            }
            hill();
        }
        Town => {
            for (i, (x, y, w)) in [(23.0, 27.0, 6.5), (42.5, 25.0, 7.0)].into_iter().enumerate() {
                st.block(x, y, w, i);
            }
            st.church(31.0, 26.0);
            st.smoke(21.0, 30.0);
            for (i, (x, y, w)) in [(17.0, 34.2, 5.4), (24.5, 34.6, 5.4), (32.0, 34.0, 5.6), (39.6, 34.4, 5.2), (46.6, 33.8, 6.0)].into_iter().enumerate() {
                st.house(x, y, w, i);
            }
            hill();
        }
        City => {
            for (i, (x, y, w)) in [(-1.0, 28.0, 7.0), (17.0, 25.0, 6.5), (33.0, 17.0, 7.5), (47.0, 21.0, 7.0)].into_iter().enumerate() {
                st.block(x, y, w, i);
            }
            st.beacon(36.7, 16.2, 0.3);
            for (i, (x, y, w)) in [(5.5, 32.0, 5.5), (23.0, 29.0, 9.0), (40.0, 27.0, 8.0), (52.0, 30.0, 6.0)].into_iter().enumerate() {
                st.block(x, y, w, i + 7);
            }
            st.traffic(5);
        }
        Metropolis => {
            for (i, (x, y, w)) in [(-1.0, 25.0, 6.0), (11.0, 23.5, 6.0), (24.0, 13.0, 6.5), (36.5, 9.5, 6.5), (50.0, 15.0, 7.0)].into_iter().enumerate() {
                st.block(x, y, w, i);
            }
            st.beacon(39.7, 8.7, 0.5);
            st.beacon(27.2, 12.2, 0.2);
            st.tower(47.0);
            for (i, (x, y, w)) in [(4.0, 30.0, 8.0), (16.0, 26.0, 8.5), (30.0, 22.0, 7.5), (41.5, 26.0, 8.0), (50.5, 29.0, 6.0)].into_iter().enumerate() {
                st.block(x, y, w, i + 7);
            }
            st.traffic(8);
        }
    }
    if size == Metropolis {
        return;
    }
    // a tree that bows to the wind
    let bow = (s.wind / 28.0).min(3.0) * (0.75 + 0.25 * (t * (1.5 + s.wind / 14.0)).sin()) + 0.25 * (t * 1.4).sin();
    let at = |h: f64, x: f64| (12.0 + x + bow * h * h, 37.5 - 10.0 * h);
    p.line(at(0.0, 0.0), at(0.35, 0.0), 1.3, if s.day { 0xff6b4a2f } else { 0xff241c1a });
    let (leaf, top) = match (white(s.kind), s.day) {
        (true, true) => (0xff3f6b55, 0xffffffff),
        (true, false) => (0xff24382f, 0xffa5b2c8),
        (_, true) => (0xff2f7040, 0xff469455),
        (_, false) => (0xff13241b, 0xff1c3427),
    };
    for (h, w) in [(0.25, 4.2), (0.55, 3.3), (0.85, 2.3)] {
        p.poly(&[at(h, -w), at(h + 0.42, 0.0), at(h, w)], leaf);
        p.poly(&[at(h + 0.2, -w * 0.52), at(h + 0.42, 0.0), at(h + 0.2, w * 0.52)], top);
    }
}

fn rain(p: &Pen, s: &Scene, t: f64, n: usize, len: f64, speed: f64) {
    let lean = (s.wind * 0.012).min(0.9);
    let c = if s.day { 0xffd6ecff } else { 0xff8fb4e0 };
    for i in 0..n {
        let u = t * speed * (0.85 + 0.3 * rnd(i, 21)) + rnd(i, 22);
        let (round, u) = (u.floor() as usize % 97, u.rem_euclid(1.0));
        let end = 35.0 + 6.0 * rnd(i, 23);
        // Another place each time
        let x = rnd(i + 53 * round, 24) * (W + 20.0) - 14.0;
        let y = 9.0 + u * 1.12 * (end - 9.0);
        if y < end {
            p.line((x + lean * (y - 9.0), y), (x + lean * (y - 9.0 - len), y - len), if len > 4.0 { 0.9 } else { 0.7 }, fade(c, 0.8));
        } else {
            let (q, x) = ((y - end) / (0.12 * (end - 9.0)), x + lean * (end - 9.0));
            p.arc(x, end, 0.5 + 1.6 * q, TAU / 2.0, TAU, 0.6, fade(c, 0.8 * (1.0 - q)));
        }
    }
}

fn snow(p: &Pen, s: &Scene, t: f64, n: usize, speed: f64) {
    for i in 0..n {
        let near = rnd(i, 31);
        let y = ((t * speed * (0.6 + 0.6 * near) + rnd(i, 32)).rem_euclid(1.0)) * (H + 4.0) - 2.0;
        let x = (rnd(i, 33) * 70.0 + t * s.wind * 0.45 * (0.6 + 0.6 * near) + 2.2 * (t * (0.7 + near) + 7.0 * rnd(i, 34)).sin()).rem_euclid(70.0) - 7.0;
        p.disc(x, y, 0.55 + 0.85 * near, fade(0xffffffff, 0.65 + 0.35 * near));
    }
}

fn hail(p: &Pen, t: f64) {
    for i in 0..15 {
        let u = t * (1.5 + 0.4 * rnd(i, 41)) + rnd(i, 42);
        let (round, u) = (u.floor() as usize % 97, u.rem_euclid(1.0));
        let end = 36.0 + 5.0 * rnd(i, 43);
        let x = rnd(i + 53 * round, 44) * (W + 8.0) - 8.0;
        // falls for two thirds of the time, then jumps
        let (x, y) = if u < 0.67 {
            (x + u * 6.0, 10.0 + (end - 10.0) * u / 0.67)
        } else {
            let q = (u - 0.67) / 0.33;
            (x + 4.0 + q * 4.0, end - 6.0 * 4.0 * q * (1.0 - q) * 0.7)
        };
        p.disc(x, y, 1.15, 0xffb9c8d8);
        p.disc(x - 0.2, y - 0.2, 0.8, 0xffffffff);
    }
}

/// How bright the sky flashes, and the bolt while it stands
fn lightning(p: &Pen, t: f64) -> f64 {
    let (n, u) = ((t / 4.2).floor() as usize, t % 4.2);
    if u >= 0.5 {
        return 0.0;
    }
    let mut x = 12.0 + 24.0 * rnd(n, 51);
    let mut y = 11.0;
    let mut v = vec![(x, y)];
    for i in 0..5 {
        x += (rnd(n * 7 + i, 52) - 0.5) * 9.0;
        y += 5.0;
        v.push((x, y));
    }
    for (w, c) in [(4.0, 0x40a9b8ff), (2.2, 0x90d8deff), (1.1, 0xffffffff)] {
        let c = fade(c, (c >> 24) as f64 / 255.0 * (1.0 - u));
        for k in v.windows(2) {
            p.line(k[0], k[1], w, c);
        }
        let (a, b) = (v[2], (v[2].0 + if n % 2 == 0 { 6.0 } else { -6.0 }, v[2].1 + 6.5));
        p.line(a, b, w * 0.6, c);
    }
    (0.55 * (1.0 - u / 0.5)).max(0.0)
}

fn fog(p: &Pen, s: &Scene, t: f64) {
    let c = if s.day { 0xfff1f3f1 } else { 0xff8b949b };
    for i in 0..7 {
        let y = 7.0 + i as f64 * 5.0;
        let x = 9.0 * (t * (0.22 + 0.06 * (i % 3) as f64) + i as f64 * 1.9).sin();
        let w = 40.0 + 20.0 * rnd(i, 61);
        for (d, a) in [(0.0, 0.17), (1.2, 0.2)] {
            p.slab((x + 28.0 - w / 2.0 + 2.0 * d, y + d, w - 4.0 * d, 5.4 - 2.0 * d), 2.7 - d, fade(c, a), fade(c, a));
        }
    }
}

/// Gusts and torn leaves
fn gusts(p: &Pen, t: f64) {
    for i in 0..11 {
        let u = t * (0.8 + 0.4 * rnd(i, 71)) + rnd(i, 72);
        let (round, u) = (u.floor() as usize % 97, u.rem_euclid(1.0));
        let (x, y) = (u * 90.0 - 20.0, 13.0 + 20.0 * rnd(i + 31 * round, 73));
        p.line((x - 12.0, y), (x, y), 0.8, fade(0xffffffff, 0.7 * (u * TAU / 2.0).sin()));
        let (lx, ly, a) = (x + 5.0, y + 3.0 * (u * 9.0).sin(), u * 21.0);
        let q = |r: f64, d: f64| (lx + r * (a + d).cos(), ly + r * (a + d).sin());
        p.poly(&[q(1.7, 0.0), q(0.8, TAU / 4.0), q(1.7, TAU / 2.0), q(0.8, -TAU / 4.0)], if i % 2 == 0 { 0xffc9772b } else { 0xff8f9a3a });
    }
}

/// Draws the scene with its upper left corner at 0, 0.
pub fn draw(p: &Pen, s: &Scene, size: Size, t: f64) {
    let (top, bottom) = sky(s);
    p.slab((0.0, 0.0, W, H), 0.0, top, bottom);
    if matches!(s.kind, Clear | Fair) {
        match s.day {
            true => sun(p, 17.0, 14.0, 6.2, t),
            false => {
                stars(p, t);
                moon(p, 17.0, 13.0, 6.5);
            }
        }
    }
    let flash = if matches!(s.kind, Thunder | Hail) { lightning(p, t) } else { 0.0 };
    let storm = s.wind >= STORM;
    match s.kind {
        Clear if storm => clouds(p, s, t, 2),
        Clear | Fog => {}
        Fair => clouds(p, s, t, 3),
        Drizzle | Snow => clouds(p, s, t, 6),
        _ => clouds(p, s, t, 8),
    }
    ground(p, s, t, size);
    match s.kind {
        Drizzle => rain(p, s, t, 12, 1.8, 0.9),
        Rain => rain(p, s, t, 22, 3.6, 1.6),
        Pour => rain(p, s, t, 46, 5.5, 2.3),
        Thunder => rain(p, s, t, 26, 4.5, 2.0),
        Sleet => {
            rain(p, s, t, 13, 3.2, 1.5);
            snow(p, s, t, 13, 0.4);
        }
        Snow => snow(p, s, t, 30, 0.2),
        Blizzard => snow(p, s, t, 75, 0.38),
        Hail => hail(p, t),
        Fog => fog(p, s, t),
        _ => {}
    }
    if storm {
        gusts(p, t);
    }
    if flash > 0.0 {
        p.slab((0.0, 0.0, W, H), 0.0, fade(0xffe4e8ff, flash), fade(0xffe4e8ff, flash * 0.5));
    }
}

/// A pin on a map: no place has been chosen yet.
pub fn pin(p: &Pen, t: f64) {
    p.slab((0.0, 0.0, W, H), 0.0, 0xff101820, 0xff1d2c36);
    for i in 0..4 {
        p.line((0.0, 8.0 + 9.0 * i as f64), (W, 5.0 + 9.0 * i as f64), 0.5, 0x3064c0a0);
        p.line((8.0 + 14.0 * i as f64, 0.0), (5.0 + 14.0 * i as f64, H), 0.5, 0x3064c0a0);
    }
    let y = 15.0 - 2.5 * (t * 2.6).sin().abs();
    p.disc(28.0, 33.0, 2.2, 0x60000000);
    p.poly(&[(21.6, y + 3.0), (28.0, y + 17.0), (34.4, y + 3.0)], 0xffd8402f);
    p.disc(28.0, y, 7.0, 0xffe4523f);
    p.disc(28.0, y, 2.8, 0xfffff4e8);
}

/// A crossed out cloud: there is no weather to show.
pub fn nothing(p: &Pen) {
    p.slab((0.0, 0.0, W, H), 0.0, 0xff15181c, 0xff22272d);
    cloud(p, 28.0, 21.0, 1.35, 0xff5a626b, 0xff434a52);
    p.line((14.0, 33.0), (42.0, 9.0), 3.6, 0xff1a1e22);
    p.line((14.0, 33.0), (42.0, 9.0), 1.6, 0xffb04a3c);
}

#[test]
fn codes() {
    for c in [0, 1, 2, 3, 45, 48, 51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 71, 73, 75, 77, 80, 81, 82, 85, 86, 95, 96, 99] {
        assert!(kind(c).is_some(), "{c}");
    }
    assert_eq!((kind(4), kind(-1)), (None, None));
}

#[test]
fn sizes() {
    let v = [0, 499, 500, 9_999, 10_000, 99_999, 100_000, 3_426_354].map(Size::of);
    assert_eq!(v, [Farm, Farm, Village, Village, Town, Town, City, Metropolis]);
}
