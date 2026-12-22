//! wmtape: the music player as a cassette deck. The tape winds from one reel to the other as the title goes on.
use dockapp::paint::{paint, Pen};
use dockapp::wmcommon::{text::Font, tr};
use dockapp::{App, Event, Image, Item, Settings, Waker};
use std::f64::consts::TAU;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use wmtape_player::{Msg, Player, Song};

/// Width of the label
const LABEL: i32 = 50;
const KEYS: [&str; 3] = ["Previous", "PlayPause", "Next"];

/// Which button is at this place?
fn button(x: i32, y: i32) -> Option<usize> {
    (y >= 47 && (3..61).contains(&x)).then(|| ((x - 3) / 20).min(2) as usize)
}

struct Tape {
    player: Player,
    rx: Option<Receiver<Msg>>,
    /// the button held down; 3 is the cassette itself
    down: Option<usize>,
    angle: f64,
    /// what stands on the label and how far it has run, in pixels
    text: String,
    run: f64,
    last: Instant,
    ask: bool,
    set: Settings,
    font: Font,
}

fn deck(p: &Pen, s: Option<&Song>, angle: f64, down: Option<usize>) {
    let body = (2.0, 3.0, 60.0, 42.0);
    p.slab(body, 4.0, 0xff3a3f4a, 0xff14161b);
    p.rim(body, 4.0, 1.0, 0x40ffffff);
    let hubs = [(21.5, 31.0), (42.5, 31.0)];
    let hub = |p: &Pen, (x, y): (f64, f64), c: u32| {
        p.disc(x, y, 4.2, c);
        p.disc(x, y, 2.9, 0xff14161b);
        for i in 0..6 {
            let a = angle + i as f64 * TAU / 6.0;
            p.line((x + 3.4 * a.cos(), y + 3.4 * a.sin()), (x + 1.9 * a.cos(), y + 1.9 * a.sin()), 0.9, c);
        }
    };
    match s {
        // An empty compartment
        None => {
            p.slab((5.0, 6.0, 54.0, 36.0), 2.5, 0xff08090b, 0xff16181d);
            hubs.iter().for_each(|h| hub(p, *h, 0xff565d68));
        }
        Some(s) => {
            let shell = (4.5, 5.5, 55.0, 37.0);
            p.slab(shell, 3.0, 0xff5b6372, 0xff2d323c);
            p.rim(shell, 3.0, 0.8, 0x50ffffff);
            p.slab((7.0, 8.0, 50.0, 29.0), 2.0, 0xfff6efe0, 0xffe4d8c0);
            for (i, c) in [0xffe8486a, 0xfff59a3c, 0xff2fb5c4].into_iter().enumerate() {
                p.slab((7.0, 19.4 + i as f64 * 1.7, 50.0, 1.7), 0.0, c, c);
            }
            let window = (12.0, 25.5, 40.0, 11.0);
            p.slab(window, 5.0, 0xff1b1e24, 0xff0c0e11);
            p.inside(window, 5.0, || {
                let part = s.part();
                for ((x, y), r) in hubs.into_iter().zip([1.0 - part, part]) {
                    // The area of the tape is what wanders, not the radius.
                    p.disc(x, y, (5.2f64.powi(2) + r * (13.0f64.powi(2) - 5.2f64.powi(2))).sqrt(), 0xff5a3a2a);
                    p.arc(x, y, 6.6, 0.0, TAU, 0.4, 0x28ffffff);
                }
            });
            hubs.iter().for_each(|h| hub(p, *h, 0xfff2f4f6));
            p.rim(window, 5.0, 0.8, 0x70000000);
            // Where the heads of the recorder reach in
            p.poly(&[(17.0, 42.5), (19.0, 38.5), (45.0, 38.5), (47.0, 42.5)], 0xff232730);
            for x in [24.0, 32.0, 40.0] {
                p.disc(x, 40.6, 0.9, 0xff0c0e11);
            }
        }
    }
    let playing = s.is_some_and(|s| s.playing);
    for i in 0..3 {
        let x = 3.0 + i as f64 * 20.0;
        let held = down == Some(i);
        let b = (x, 47.0, 18.0, 14.0);
        let (top, bottom) = if held { (0xff23272f, 0xff3a404b) } else { (0xff5c6472, 0xff2a2f38) };
        p.slab(b, 2.5, top, bottom);
        p.rim(b, 2.5, 0.8, if held { 0x30ffffff } else { 0x60ffffff });
        let c = match (s.is_some(), i) {
            (false, _) => 0xff7a828e,
            (_, 1) if playing => 0xff4df0b0,
            _ => 0xffeef1f5,
        };
        let (mx, my) = (x + 9.0, 54.0 + if held { 0.6 } else { 0.0 });
        let tri = |x: f64, d: f64| p.poly(&[(x - 2.2 * d, my - 3.4), (x + 2.6 * d, my), (x - 2.2 * d, my + 3.4)], c);
        match i {
            1 if playing => [-2.4, 0.8].iter().for_each(|d| p.slab((mx + d, my - 3.4, 1.9, 6.8), 0.4, c, c)),
            1 => tri(mx, 1.2),
            _ => {
                let d = if i == 0 { -1.0 } else { 1.0 };
                tri(mx - 2.2 * d, d);
                tri(mx + 2.2 * d, d);
            }
        }
    }
}

impl Tape {
    /// The label: short titles stand still, long ones run through while the tape does.
    fn label(&mut self, o: &mut Image, s: &Song, dt: f64) {
        let t = match (s.title.is_empty(), s.artist.is_empty()) {
            (true, _) => tr("Ohne Titel", "Untitled").to_string(),
            (_, true) => s.title.clone(),
            _ => format!("{} – {}", s.title, s.artist),
        };
        if t != self.text {
            // Two seconds to read the beginning
            (self.text, self.run) = (t, -30.0);
        }
        let mut strip = Image::new(LABEL - 4, 12, 0);
        let y = (12 - self.font.height) / 2;
        let w = self.font.width(&self.text);
        let ink = 0xff2a2430;
        if w <= strip.w {
            self.font.draw(&mut strip, (LABEL - 4 - w) / 2, y, &self.text, ink);
        } else if !self.set.motion {
            self.font.draw(&mut strip, 0, y, &self.text, ink);
        } else {
            let round = (w + 16) as f64;
            if s.playing {
                self.run += dt * 15.0;
                if self.run >= round {
                    self.run -= round;
                }
            }
            let x = -(self.run.max(0.0) as i32);
            self.font.draw(&mut strip, x, y, &self.text, ink);
            self.font.draw(&mut strip, x + round as i32, y, &self.text, ink);
        }
        o.draw(&strip, 9, 8);
    }
}

impl App for Tape {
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
        paint(o, |p| deck(p, s.as_ref(), self.angle, self.down));
        if let Some(s) = &s {
            self.label(o, s, dt);
        }
        // The thread wakes us when something changes.
        Duration::from_millis(match (playing, self.set.motion) {
            (true, true) => 80,
            (true, false) => 5_000,
            _ => 3_600_000,
        })
    }
    fn grip(&self, x: i32, y: i32) -> bool {
        // The buttons go down at once.
        button(x, y).is_some()
    }
    fn event(&mut self, e: Event) -> bool {
        let spot = |x, y| button(x, y).or((y < 46).then_some(3));
        match e {
            Event::Press(1, x, y) => self.down = spot(x, y),
            Event::Release(1, x, y) => {
                let d = self.down.take();
                // Sliding off a button takes it back, as usual.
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
            (tr("Musik", "Music").into(), v)
        })
    }
    fn chosen(&mut self, id: Option<i32>) {
        if self.set.chosen(id) {
            self.run = -30.0;
        }
    }
}

fn main() {
    dockapp::args("wmtape\n  shows and controls the player that is playing (MPRIS); a click on the cassette is play or pause,\n  the right button opens the menu", &[], &[]);
    let (player, rx) = Player::new();
    let font = Font::parse("Sans:bold:pixelsize=9");
    let t = Tape { player, rx: Some(rx), down: None, angle: 0.0, text: String::new(), run: 0.0, last: Instant::now(), ask: false, set: Settings::load("wmtape"), font };
    dockapp::main("wmtape", t);
}

#[test]
fn buttons() {
    assert_eq!([button(4, 50), button(30, 50), button(59, 60), button(30, 40), button(62, 50)], [Some(0), Some(1), Some(2), None, None]);
}
