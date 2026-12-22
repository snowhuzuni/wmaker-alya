//! wmwalk: the music player as a portable cassette player. The sister of wmtape: the cassette stands upright
//! behind the window of the door, the keys are at the side and the title runs through a display.
use dockapp::paint::{paint, Pen};
use dockapp::wmcommon::{text::Font, tr};
use dockapp::{App, Event, Image, Item, Settings, Waker};
use std::f64::consts::TAU;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use wmtape_player::{Msg, Player, Song};

const KEYS: [&str; 3] = ["Previous", "PlayPause", "Next"];
/// Upper edge of the first key, distance between two, height
const KEY: (i32, i32, i32) = (5, 14, 13);
/// The text in the display: x, y, width, height
const TEXT: (i32, i32, i32, i32) = (8, 49, 48, 9);

/// Which key is at this place?
fn button(x: i32, y: i32) -> Option<usize> {
    ((46..61).contains(&x) && (KEY.0..KEY.0 + 3 * KEY.1).contains(&y)).then(|| ((y - KEY.0) / KEY.1) as usize)
}

struct Walk {
    player: Player,
    rx: Option<Receiver<Msg>>,
    /// the key held down; 3 is the rest of the device
    down: Option<usize>,
    angle: f64,
    /// what stands in the display and how far it has run, in pixels
    text: String,
    run: f64,
    last: Instant,
    ask: bool,
    set: Settings,
    font: Font,
}

fn cassette(p: &Pen, s: &Song, angle: f64) {
    let shell = (10.0, 8.0, 30.0, 35.0);
    p.slab(shell, 2.0, 0xfff4ead6, 0xffd9c9aa);
    // The stripes of the label run from top to bottom, as the cassette stands upright.
    for (i, c) in [0xffe4572e, 0xfff3a712, 0xff2a9d8f].into_iter().enumerate() {
        p.slab((11.6 + i as f64 * 1.8, 8.0, 1.8, 35.0), 0.0, c, c);
    }
    let window = (18.0, 9.5, 20.0, 32.0);
    p.slab(window, 3.0, 0xff2b2523, 0xff171312);
    let hubs = [(28.0, 17.2), (28.0, 33.8)];
    p.inside(window, 3.0, || {
        let part = s.part();
        for ((x, y), r) in hubs.into_iter().zip([1.0 - part, part]) {
            // The area of the tape is what wanders, not the radius.
            let r = (4.8f64.powi(2) + r * (10.5f64.powi(2) - 4.8f64.powi(2))).sqrt();
            p.disc(x, y, r, 0xff8a5238);
            p.arc(x, y, r - 0.5, 0.0, TAU, 0.8, 0xffb8775a);
        }
    });
    for (x, y) in hubs {
        p.disc(x, y, 4.4, 0xfff7f3ea);
        p.disc(x, y, 2.5, 0xff2b2523);
        for i in 0..3 {
            let a = angle + i as f64 * TAU / 3.0;
            p.line((x + 3.2 * a.cos(), y + 3.2 * a.sin()), (x + 1.3 * a.cos(), y + 1.3 * a.sin()), 1.3, 0xfff7f3ea);
        }
    }
}

fn device(p: &Pen, s: Option<&Song>, angle: f64, down: Option<usize>) {
    // Brushed metal, and the blue door in it
    let body = (2.0, 2.0, 60.0, 60.0);
    p.slab(body, 5.0, 0xffdfe4ea, 0xff8c95a1);
    p.rim(body, 5.0, 1.0, 0xff4a525e);
    let door = (4.0, 4.0, 41.5, 42.5);
    p.slab(door, 3.0, 0xff3f78c8, 0xff1c3f80);
    p.rim(door, 3.0, 0.8, 0xff142c5a);
    let window = (8.0, 6.5, 34.0, 38.0);
    p.slab(window, 3.0, 0xff0b0f17, 0xff1a2130);
    if let Some(s) = s {
        cassette(p, s, angle);
    } else {
        // The two spindles wait for a cassette.
        for y in [17.2, 33.8] {
            p.disc(28.0, y, 3.0, 0xff5b6678);
            p.disc(28.0, y, 1.3, 0xff0b0f17);
        }
    }
    // Light on the pane
    p.inside(window, 3.0, || p.poly(&[(8.0, 6.5), (25.0, 6.5), (8.0, 29.0)], 0x1effffff));
    p.rim(window, 3.0, 0.8, 0xff0e2148);

    let playing = s.is_some_and(|s| s.playing);
    for i in 0..3 {
        let held = down == Some(i);
        let y = (KEY.0 + i as i32 * KEY.1) as f64;
        let b = (47.5, y, 12.5, KEY.2 as f64);
        let (top, bottom, ink) = match (i, held) {
            (1, false) => (0xffff9a4a, 0xffe2611a, 0xffffffff),
            (1, true) => (0xffb84a10, 0xffe87830, 0xffffffff),
            (_, false) => (0xff4a525e, 0xff262b33, 0xffeef1f5),
            (_, true) => (0xff1a1e24, 0xff363c46, 0xffeef1f5),
        };
        p.slab(b, 2.5, top, bottom);
        p.rim(b, 2.5, 0.8, if held { 0x60000000 } else { 0x50ffffff });
        let ink = if s.is_some() { ink } else { dockapp::paint::fade(ink, 0.5) };
        let (mx, my) = (53.75, y + 6.5 + if held { 0.6 } else { 0.0 });
        let tri = |x: f64, d: f64| p.poly(&[(x - 1.9 * d, my - 3.2), (x + 2.3 * d, my), (x - 1.9 * d, my + 3.2)], ink);
        match i {
            1 if playing => [-2.6, 0.7].iter().for_each(|d| p.slab((mx + d, my - 3.3, 1.9, 6.6), 0.3, ink, ink)),
            1 => tri(mx, 1.3),
            _ => {
                let d = if i == 0 { -1.0 } else { 1.0 };
                tri(mx - 2.0 * d, d);
                tri(mx + 2.0 * d, d);
            }
        }
    }

    let lcd = (5.0, 48.5, 54.0, 11.5);
    let (top, bottom) = if s.is_some() { (0xffa9c08c, 0xffc3d6a4) } else { (0xff7c8a70, 0xff8d9b80) };
    p.slab(lcd, 2.0, top, bottom);
    p.rim(lcd, 2.0, 1.0, 0xff39414a);
    if let Some(s) = s.filter(|s| s.length > 0.0) {
        p.slab((7.0, 58.0, 50.0, 1.0), 0.0, 0x301c2a18, 0x301c2a18);
        p.slab((7.0, 58.0, 50.0 * s.part(), 1.0), 0.0, 0xff1c2a18, 0xff1c2a18);
    }
}

impl Walk {
    /// The display: short titles stand still, long ones run through while the tape does.
    fn display(&mut self, o: &mut Image, s: &Song, dt: f64) {
        let t = match (s.title.is_empty(), s.artist.is_empty()) {
            (true, _) => tr("Ohne Titel", "Untitled").to_string(),
            (_, true) => s.title.clone(),
            _ => format!("{} – {}", s.title, s.artist),
        };
        if t != self.text {
            // Two seconds to read the beginning
            (self.text, self.run) = (t, -30.0);
        }
        let (x, y, w, h) = TEXT;
        let mut strip = Image::new(w, h, 0);
        let up = (h - self.font.height) / 2;
        let long = self.font.width(&self.text);
        let ink = 0xff1c2a18;
        if long <= w {
            self.font.draw(&mut strip, (w - long) / 2, up, &self.text, ink);
        } else if !self.set.motion {
            self.font.draw(&mut strip, 0, up, &self.text, ink);
        } else {
            let round = (long + 16) as f64;
            if s.playing {
                self.run += dt * 15.0;
                if self.run >= round {
                    self.run -= round;
                }
            }
            let at = -(self.run.max(0.0) as i32);
            self.font.draw(&mut strip, at, up, &self.text, ink);
            self.font.draw(&mut strip, at + round as i32, up, &self.text, ink);
        }
        o.draw(&strip, x, y);
    }
}

impl App for Walk {
    fn start(&mut self, w: Waker) {
        if let Some(rx) = self.rx.take() {
            self.player.start(rx, w);
        }
    }
    fn tick(&mut self, o: &mut Image) -> Duration {
        let t = Instant::now();
        let dt = (t - self.last).as_secs_f64().min(0.15);
        self.last = t;
        let s = self.player.song.lock().unwrap().clone();
        let playing = s.as_ref().is_some_and(|s| s.playing);
        if playing && self.set.motion {
            self.angle = (self.angle + 2.4 * dt) % TAU;
        }
        *o = Image::new(64, 64, 0);
        paint(o, |p| device(p, s.as_ref(), self.angle, self.down));
        if let Some(s) = &s {
            self.display(o, s, dt);
        }
        // The thread wakes us when something changes.
        Duration::from_millis(match (playing, self.set.motion) {
            (true, true) => 80,
            (true, false) => 5_000,
            _ => 3_600_000,
        })
    }
    fn grip(&self, x: i32, y: i32) -> bool {
        // The keys go down at once.
        button(x, y).is_some()
    }
    fn event(&mut self, e: Event) -> bool {
        let spot = |x, y| button(x, y).or(Some(3));
        match e {
            Event::Press(1, x, y) => self.down = spot(x, y),
            Event::Release(1, x, y) => {
                let d = self.down.take();
                // Sliding off a key takes it back, as usual.
                if let Some(i) = d.filter(|_| d == spot(x, y)) {
                    self.player.key(KEYS.get(i).copied().unwrap_or("PlayPause"));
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
                None => vec![line(tr("Kein Musikprogramm läuft", "No player is running").into())],
                Some(s) => [s.title, s.artist].into_iter().filter(|t| !t.is_empty()).map(|t| line(t.chars().take(60).collect())).collect(),
            };
            v.push(self.set.item());
            ("Walkman".into(), v)
        })
    }
    fn chosen(&mut self, id: Option<i32>) {
        if self.set.chosen(id) {
            self.run = -30.0;
        }
    }
}

fn main() {
    dockapp::args("wmwalk\n  shows and controls the player that is playing (MPRIS); a click on the cassette is play or pause,\n  the right button opens the menu", &[], &[]);
    let (player, rx) = Player::new();
    let font = Font::parse("Sans:bold:pixelsize=8");
    let w = Walk { player, rx: Some(rx), down: None, angle: 0.0, text: String::new(), run: 0.0, last: Instant::now(), ask: false, set: Settings::load("wmwalk"), font };
    dockapp::main("wmwalk", w);
}

#[test]
fn keys() {
    assert_eq!([button(50, 6), button(50, 25), button(59, 40), button(30, 20), button(50, 50)], [Some(0), Some(1), Some(2), None, None]);
}
