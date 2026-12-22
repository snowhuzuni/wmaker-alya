//! wmsound: volume above, microphone below. A click opens the mixer, the right button the devices, the middle one
//! mutes, the wheel makes it louder and softer. Uses PipeWire.
mod panel;
mod pw;

use dockapp::wmcommon::texture::{bevel, Relief};
use dockapp::wmcommon::{text::Font, tr};
use dockapp::{App, Event, Image, Item, Waker, Window};
use pw::{Cmd, Kind, Node, Sound};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const GREEN: (u32, u32) = (0xff50ffa0, 0xff0c2a1c);
const AMBER: (u32, u32) = (0xffffb040, 0xff2e200c);
const RED: u32 = 0xffff5040;
const MUTE: i32 = 0;
const PANEL: i32 = 1;
const FIRST: i32 = 10;

/// 9 x 9 each
const SPEAKER: [u16; 9] = [0b000010000, 0b000110010, 0b001110001, 0b111110101, 0b111110101, 0b111110101, 0b001110001, 0b000110010, 0b000010000];
const MIC: [u16; 9] = [0b000111000, 0b000111000, 0b000111000, 0b010111010, 0b010111010, 0b010010010, 0b001111100, 0b000010000, 0b001111100];

struct Tile {
    s: Arc<Mutex<Sound>>,
    cmd: mpsc::Sender<Cmd>,
    /// shown until PipeWire has followed
    mine: Option<(u32, i32, Instant)>,
    want: Option<Kind>,
    shown: Vec<Cmd>,
    panel: Window,
    font: Font,
}

impl Tile {
    fn vol(&self, n: &Node) -> i32 {
        self.mine.filter(|m| m.0 == n.id && m.2.elapsed() < Duration::from_millis(700)).map_or(n.vol, |m| m.1)
    }
}

fn half(y: i32) -> Kind {
    if y < 32 {
        Kind::Sink
    } else {
        Kind::Source
    }
}

impl App for Tile {
    fn start(&mut self, w: Waker) {
        pw::watch(self.s.clone(), w);
    }
    fn tick(&mut self, o: &mut Image) -> Duration {
        self.panel.reap();
        *o = Image::new(64, 64, 0);
        let s = self.s.lock().unwrap();
        for (k, y, icon, (lit, dim)) in [(Kind::Sink, 4, SPEAKER, GREEN), (Kind::Source, 33, MIC, AMBER)] {
            let mut p = Image::new(56, 27, 0xff040806);
            bevel(&mut p, Relief::Sunken);
            o.draw(&p, 4, y);
            let n = s.default(k);
            let on = n.is_some_and(|n| !n.muted);
            for (r, bits) in icon.iter().enumerate() {
                for x in (0..9).filter(|x| bits >> (8 - x) & 1 == 1) {
                    o.put(
                        9 + x,
                        y + 3 + r as i32,
                        if on {
                            lit
                        } else if n.is_some() {
                            RED
                        } else {
                            dim
                        },
                    );
                }
            }
            let t = match n {
                None => "- -".into(),
                Some(n) if n.muted => tr("stumm", "muted").into(),
                Some(n) => self.vol(n).to_string(),
            };
            self.font.draw(
                o,
                56 - self.font.width(&t),
                y + 2,
                &t,
                if on {
                    lit
                } else if n.is_some() {
                    RED
                } else {
                    dim
                },
            );
            let v = n.filter(|n| !n.muted).map_or(0, |n| self.vol(n));
            for i in 0..12 {
                o.fill(8 + i * 4, y + 15, 3, 8, if v > i * 100 / 12 { lit } else { dim });
            }
        }
        Duration::from_millis(if self.mine.take_if(|m| m.2.elapsed() > Duration::from_millis(700)).is_some() || self.mine.is_none() { 60_000 } else { 750 })
    }
    fn event(&mut self, e: Event) -> bool {
        let s = self.s.lock().unwrap();
        match e {
            Event::Release(1, ..) => self.panel.toggle(&["-w"]),
            Event::Release(2, _, y) => {
                if let Some(n) = s.default(half(y)) {
                    let _ = self.cmd.send(Cmd::Mute(n.id, !n.muted));
                }
            }
            Event::Release(3, _, y) => self.want = Some(half(y)),
            Event::Wheel(d, _, y) => {
                let Some(n) = s.default(half(y)) else { return false };
                let now = self.vol(n);
                // As with the keys: not above 100 %, but what is there already stays.
                let v = if d < 0 && now >= 100 { now } else { (now - d * 5).clamp(0, 100.max(now)) };
                if n.muted && d < 0 {
                    let _ = self.cmd.send(Cmd::Mute(n.id, false));
                }
                let _ = self.cmd.send(Cmd::Vol(n.id, v));
                self.mine = Some((n.id, v, Instant::now()));
            }
            _ => return false,
        }
        true
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        let k = self.want.take()?;
        let s = self.s.lock().unwrap();
        let line = |id, t: &str, enabled, m| Item { id, text: t.into(), enabled, mark: Some(m), sub: vec![] };
        let d = s.default(k);
        let mut v =
            vec![line(MUTE, tr("Stumm", "Mute"), d.is_some(), if d.is_some_and(|n| n.muted) { 'x' } else { ' ' }), line(PANEL, tr("Regler…", "Mixer…"), true, ' ')];
        self.shown = d.map(|n| Cmd::Mute(n.id, !n.muted)).into_iter().collect();
        self.shown.resize(1, Cmd::Mute(0, false));
        for (i, n) in s.all(k).enumerate() {
            v.push(line(FIRST + i as i32, &n.text, true, if n.default { 'o' } else { ' ' }));
            self.shown.push(Cmd::Default(n.id));
        }
        Some((if k == Kind::Sink { tr("Ausgabe", "Output") } else { tr("Mikrofon", "Microphone") }.into(), v))
    }
    fn chosen(&mut self, id: Option<i32>) {
        let i = match id {
            Some(PANEL) => return self.panel.open(&["-w"]),
            Some(MUTE) => 0,
            Some(i) => i - FIRST + 1,
            None => return,
        };
        if let Some(c) = self.shown.get(i as usize) {
            let _ = self.cmd.send(c.clone());
        }
    }
}

fn main() {
    let usage = "wmsound [-w] [-x]\n  click: mixer   wheel: volume   middle button: mute   right button: devices\n  upper half: output, lower half: microphone\n  -w  only the mixer window\n  -x  print the devices and programs and exit";
    for (k, _) in dockapp::args(usage, &["-w", "-x"], &[]) {
        if k == "-w" {
            return panel::run();
        }
        let Some(s) = pw::once() else {
            println!("PipeWire: off");
            std::process::exit(1);
        };
        for n in &s.nodes {
            let at = n.at.and_then(|a| s.get(a)).map_or(String::new(), |d| format!(" -> {}{}", d.text, if n.pinned { " (chosen)" } else { "" }));
            println!("{} {:?} {}: {}%{}{}{at}", n.id, n.kind, n.text, n.vol, if n.muted { " muted" } else { "" }, if n.default { " default" } else { "" });
        }
        return;
    }
    dockapp::main(
        "wmsound",
        Tile { s: Arc::default(), cmd: pw::commands(), mine: None, want: None, shown: vec![], panel: Window::default(), font: Font::parse("Sans:pixelsize=9") },
    );
}
