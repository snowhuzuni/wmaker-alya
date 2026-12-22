//! wmamp: the music player in the look of the nineties: green digits, dancing bars, a title that runs through and
//! a row of small grey buttons. The bars show the real sound.
mod ear;

use dockapp::wmcommon::{text::Font, tr};
use dockapp::{App, Event, Image, Item, Settings, Waker};
use ear::{Ear, BANDS};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use wmtape_player::{Msg, Player, Song};

const KEYS: [&str; 5] = ["Previous", "Play", "Pause", "Stop", "Next"];
/// The black display: x, y, width, height
const LCD: (i32, i32, i32, i32) = (3, 10, 58, 35);
/// Lower edge and height of the bars
const BARS: (i32, i32) = (34, 11);
const GREEN: u32 = 0xff00e436;
const DARK: u32 = 0xff0b3314;
/// Menu entries: where we are, or the time left
const ELAPSED: i32 = 1;
const LEFT: i32 = 2;

/// Which button is at this place?
fn button(x: i32, y: i32) -> Option<usize> {
    ((52..62).contains(&y) && (2..62).contains(&x)).then(|| ((x - 2) / 12) as usize)
}

/// A frame that stands out, or is pressed in
fn bevel(o: &mut Image, (x, y, w, h): (i32, i32, i32, i32), light: u32, dark: u32) {
    o.fill(x, y, w, 1, light);
    o.fill(x, y, 1, h, light);
    o.fill(x, y + h - 1, w, 1, dark);
    o.fill(x + w - 1, y, 1, h, dark);
}

/// Letters of points, as in the title bar
fn dots(o: &mut Image, x: i32, y: i32, rows: &[&str], c: u32) {
    for (dy, r) in rows.iter().enumerate() {
        for (dx, _) in r.bytes().enumerate().filter(|b| b.1 == b'#') {
            o.put(x + dx as i32, y + dy as i32, c);
        }
    }
}

/// A digit of seven strokes, 6 wide and 9 high; the dark ones shine through a little.
fn digit(o: &mut Image, x: i32, y: i32, n: Option<u32>) {
    const ON: [u8; 10] = [0b1110111, 0b0100100, 0b1011101, 0b1101101, 0b0101110, 0b1101011, 0b1111011, 0b0100101, 0b1111111, 0b1101111];
    // From the lowest bit: top, upper left, upper right, middle, lower left, lower right, bottom
    let parts = [(1, 0, 4, 1), (0, 1, 1, 3), (5, 1, 1, 3), (1, 4, 4, 1), (0, 5, 1, 3), (5, 5, 1, 3), (1, 8, 4, 1)];
    let on = n.map_or(0, |n| ON[n as usize % 10]);
    for ((dx, dy, w, h), b) in parts.into_iter().zip(0..) {
        o.fill(x + dx, y + dy, w, h, if on >> b & 1 == 1 { GREEN } else { DARK });
    }
}

/// What the clock shows: hours if there are any, minutes and seconds
fn clock(s: f64) -> (u32, u32, u32) {
    let s = s.clamp(0.0, 359_999.0) as u32;
    (s / 3600, s / 60 % 60, s % 60)
}

struct Amp {
    player: Player,
    rx: Option<Receiver<Msg>>,
    ear: Ear,
    /// the button held down; 5 is the display
    down: Option<usize>,
    /// height of the bars and of the points above them, in rows
    bars: [f32; BANDS],
    tops: [f32; BANDS],
    /// what runs through the display and how far it has run, in pixels
    text: String,
    run: f64,
    last: Instant,
    /// show the time that is left
    left: bool,
    ask: bool,
    set: Settings,
    font: Font,
}

impl Amp {
    fn case(&self, o: &mut Image, s: Option<&Song>) {
        for y in 1..63 {
            let d = (y as u32 * 18) / 63;
            o.fill(1, y, 62, 1, 0xff000000 | (0x4a - d) << 16 | (0x4b - d) << 8 | (0x66 - d));
        }
        bevel(o, (1, 1, 62, 62), 0xff8a8ca8, 0xff15151f);
        // The title bar with its golden lines
        let name = ["#...#..##..#...#.###.", "#...#.#..#.##.##.#..#", "#.#.#.####.#.#.#.###.", ".#.#..#..#.#...#.#..."];
        let w = name[0].len() as i32;
        let x = (64 - w) / 2;
        for y in [4, 6] {
            let c = if y == 4 { 0xffe0c878 } else { 0xff8a7436 };
            o.fill(4, y, x - 6, 1, c);
            o.fill(x + w + 2, y, 60 - x - w - 2, 1, c);
        }
        dots(o, x, 3, &name, 0xffe8e8f4);

        let (x, y, w, h) = LCD;
        o.fill(x, y, w, h, 0xff04060a);
        bevel(o, LCD, 0xff15151f, 0xff7a7c98);
        // Where in the title we are
        o.fill(4, 47, 56, 3, 0xff15151f);
        o.fill(4, 49, 56, 1, 0xff6a6c88);
        if let Some(s) = s.filter(|s| s.length > 0.0) {
            let x = 4 + (s.part() * 49.0).round() as i32;
            o.fill(x, 46, 7, 5, 0xffd8b860);
            bevel(o, (x, 46, 7, 5), 0xfffff0b8, 0xff6a5420);
        }
        let dim = s.is_none();
        for i in 0..5 {
            let b = (2 + i * 12, 52, 12, 10);
            let held = self.down == Some(i as usize);
            o.fill(b.0, b.1, b.2, b.3, if held { 0xff9a9cac } else { 0xffbcbecb });
            let (l, d) = if held { (0xff4a4c58, 0xfff0f0f8) } else { (0xfff6f6fc, 0xff4a4c58) };
            bevel(o, b, l, d);
            let sign: [&str; 5] = match i {
                0 => ["#..#", "#.##", "####", "#.##", "#..#"],
                1 => ["#...", "###.", "####", "###.", "#..."],
                2 => ["#.#.", "#.#.", "#.#.", "#.#.", "#.#."],
                3 => ["####", "####", "####", "####", "...."],
                _ => ["#..#", "##.#", "####", "##.#", "#..#"],
            };
            let p = i32::from(held);
            let x = b.0 + 4 + p;
            dots(o, x, 54 + p + i32::from(i == 3), &sign, if dim { 0xff82848f } else { 0xff20222c });
        }
    }

    fn time(&self, o: &mut Image, s: Option<&Song>) {
        // The sign for playing or pause
        match s {
            Some(s) if s.playing => dots(o, 6, 13, &["#...", "##..", "###.", "####", "###.", "##..", "#..."], GREEN),
            Some(_) => dots(o, 6, 13, &["##.##"; 7], 0xffe8a020),
            None => dots(o, 6, 14, &["####"; 4], DARK),
        }
        let left = self.left && s.is_some_and(|s| s.length > 0.0);
        let t = s.map(|s| clock(if left { s.length - s.now() } else { s.now() }));
        if let Some((h, m, s)) = t.filter(|t| t.0 > 0) {
            // Long videos: closer together, right-aligned, two digits for the hours only if needed
            for (x, n) in [(21, h % 10), (30, m / 10), (37, m % 10), (46, s / 10), (53, s % 10)] {
                digit(o, x, 12, Some(n));
            }
            if h > 9 {
                digit(o, 14, 12, Some(h / 10));
            }
            for (x, y) in [(28, 14), (28, 18), (44, 14), (44, 18)] {
                o.put(x, y, GREEN);
            }
            if left {
                o.fill(if h > 9 { 11 } else { 16 }, 16, if h > 9 { 2 } else { 4 }, 1, GREEN);
            }
            return;
        }
        o.fill(15, 16, 4, 1, if left { GREEN } else { 0xff04060a });
        let d = t.map(|(_, a, b)| [a / 10, a % 10, b / 10, b % 10]);
        for (i, x) in [21, 29, 41, 49].into_iter().enumerate() {
            digit(o, x, 12, d.map(|d| d[i]));
        }
        for y in [14, 18] {
            o.fill(37, y, 2, 1, if t.is_some() { GREEN } else { DARK });
        }
    }

    fn spectrum(&self, o: &mut Image) {
        let (bottom, h) = BARS;
        for i in 0..BANDS {
            let x = 5 + i as i32 * 3;
            o.put(x, bottom, DARK);
            o.put(x + 1, bottom, DARK);
            for r in 0..self.bars[i].round() as i32 {
                // Green at the bottom, then yellow, red at the top
                let v = r * 255 / (h - 1);
                let (red, green) = ((v * 2).min(255) as u32, (230 - (v - 110).max(0) * 3 / 2).max(30) as u32);
                o.fill(x, bottom - r, 2, 1, 0xff000018 | red << 16 | green << 8);
            }
            let t = self.tops[i].round() as i32;
            if t > 0 {
                o.fill(x, bottom - t.min(h - 1), 2, 1, 0xffb8bcc8);
            }
        }
    }

    /// Bars jump up at once and sink; the points above wait longer.
    fn dance(&mut self, dt: f32) -> bool {
        let h = BARS.1 as f32;
        let now = self.ear.bands();
        for i in 0..BANDS {
            self.bars[i] = (now[i] * h).max(self.bars[i] - 26.0 * dt).max(0.0);
            self.tops[i] = self.bars[i].max(self.tops[i] - 5.0 * dt);
        }
        self.tops.iter().any(|t| *t > 0.0)
    }

    /// Short titles stand still, long ones run through while the music does.
    fn title(&mut self, o: &mut Image, s: &Song, dt: f64) {
        let t = match (s.title.is_empty(), s.artist.is_empty()) {
            (true, _) => tr("Ohne Titel", "Untitled").to_string(),
            (_, true) => s.title.clone(),
            _ => format!("{} - {}", s.artist, s.title),
        };
        if t != self.text {
            // Two seconds to read the beginning
            (self.text, self.run) = (t, -30.0);
        }
        let mut strip = Image::new(54, 9, 0);
        let up = (9 - self.font.height) / 2;
        let long = self.font.width(&self.text);
        if long <= strip.w {
            self.font.draw(&mut strip, (54 - long) / 2, up, &self.text, GREEN);
        } else if !self.set.motion {
            self.font.draw(&mut strip, 0, up, &self.text, GREEN);
        } else {
            let gap = "  ***  ";
            let round = (long + self.font.width(gap)) as f64;
            if s.playing {
                self.run = (self.run + dt * 15.0) % round;
            }
            let at = -(self.run.max(0.0) as i32);
            self.font.draw(&mut strip, at, up, &self.text, GREEN);
            self.font.draw(&mut strip, at + long, up, gap, GREEN);
            self.font.draw(&mut strip, at + round as i32, up, &self.text, GREEN);
        }
        o.draw(&strip, 5, 35);
    }

    fn show(&mut self, left: bool) {
        self.left = left;
        self.set.set("TimeLeft", if self.left { "YES" } else { "NO" });
    }
}

impl App for Amp {
    fn start(&mut self, w: Waker) {
        if let Some(rx) = self.rx.take() {
            self.player.start(rx, w);
            self.ear.start();
        }
    }
    fn tick(&mut self, o: &mut Image) -> Duration {
        let t = Instant::now();
        let dt = (t - self.last).as_secs_f64().min(0.15);
        self.last = t;
        let s = self.player.song.lock().unwrap().clone();
        let playing = s.as_ref().is_some_and(|s| s.playing);
        self.ear.want(playing && self.set.motion);
        let mut moves = false;
        if self.set.motion {
            moves = self.dance(dt as f32);
        } else {
            (self.bars, self.tops) = Default::default();
        }
        *o = Image::new(64, 64, 0);
        self.case(o, s.as_ref());
        self.time(o, s.as_ref());
        self.spectrum(o);
        if let Some(s) = &s {
            self.title(o, s, dt);
        }
        // The thread wakes us when something changes.
        Duration::from_millis(match (playing, self.set.motion) {
            (true, true) => 50,
            (true, false) => 1_000,
            // The bars sink to the ground before it rests.
            _ if moves => 50,
            _ => 3_600_000,
        })
    }
    fn grip(&self, x: i32, y: i32) -> bool {
        // The buttons go down at once.
        button(x, y).is_some()
    }
    fn event(&mut self, e: Event) -> bool {
        let spot = |x, y| button(x, y).or(Some(KEYS.len()));
        match e {
            Event::Press(1, x, y) => self.down = spot(x, y),
            Event::Release(1, x, y) => {
                let d = self.down.take();
                // Sliding off a button takes it back, as usual.
                if let Some(i) = d.filter(|_| d == spot(x, y)) {
                    match KEYS.get(i) {
                        Some(k) => self.player.key(k),
                        None => self.show(!self.left),
                    }
                }
            }
            Event::Release(3, ..) => self.ask = true,
            Event::Leave if self.down.is_some() => self.down = None,
            _ => return false,
        }
        true
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        std::mem::take(&mut self.ask).then(|| {
            let s = self.player.song.lock().unwrap().clone();
            let line = |t: String| Item { id: -1, text: t, ..Default::default() };
            let mut v = match s {
                None => vec![line(tr("Es läuft nichts", "Nothing is playing").into())],
                Some(s) => [s.title, s.artist].into_iter().filter(|t| !t.is_empty()).map(|t| line(t.chars().take(60).collect())).collect(),
            };
            let time = |id, text: &str, on| Item { id, text: text.into(), enabled: true, mark: Some(if on { 'o' } else { ' ' }), sub: vec![] };
            v.push(time(ELAPSED, tr("Aktuelle Zeit", "Current time"), !self.left));
            v.push(time(LEFT, tr("Restzeit", "Time left"), self.left));
            v.push(self.set.item());
            (tr("Wiedergabe", "Player").into(), v)
        })
    }
    fn chosen(&mut self, id: Option<i32>) {
        if self.set.chosen(id) {
            self.run = -30.0;
        } else if let Some(i @ (ELAPSED | LEFT)) = id {
            self.show(i == LEFT);
        }
    }
}

fn main() {
    let usage = "wmamp\n  shows and controls the player that is playing (MPRIS), with bars for the sound of the speakers (pw-record or parec);\n  a click on the display switches between elapsed and remaining time, the right button opens the menu";
    dockapp::args(usage, &[], &[]);
    let (player, rx) = Player::new();
    let set = Settings::load("wmamp");
    let a = Amp {
        player,
        rx: Some(rx),
        ear: Ear::default(),
        down: None,
        bars: [0.0; BANDS],
        tops: [0.0; BANDS],
        text: String::new(),
        run: 0.0,
        last: Instant::now(),
        left: set.text("TimeLeft") == "YES",
        ask: false,
        set,
        font: Font::parse("Sans:bold:pixelsize=8"),
    };
    dockapp::main("wmamp", a);
}

#[test]
fn places() {
    assert_eq!([button(3, 55), button(20, 55), button(61, 60), button(30, 40), button(62, 55)], [Some(0), Some(1), Some(4), None, None]);
    assert_eq!([clock(0.0), clock(83.9), clock(3599.0), clock(12147.0), clock(-1.0), clock(1e9)], [(0, 0, 0), (0, 1, 23), (0, 59, 59), (3, 22, 27), (0, 0, 0), (99, 59, 59)]);
}
