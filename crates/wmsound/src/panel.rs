//! The mixer: output, microphone and every program with a slider, a check box and its device.
use crate::pw::{self, Cmd, Kind, Node, Sound};
use dockapp::wmcommon::{prefs::Prefs, text::Font, tr};
use dockapp::{Item, Menus};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use wings::widgets::{inside, Kind as K, Widget};
use wings::{App, Event, Id, Image, Keysym, Ui};

const W: i32 = 640;
const H: i32 = 436;
const ROWS: usize = 5;
const ROW_H: i32 = 30;
const APPS: (i32, i32, i32, i32) = (14, 192, W - 28, 30 + ROWS as i32 * ROW_H);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    None,
    Slide(u32),
    Mute(u32),
    /// choose the output or the microphone
    Device(Kind),
    /// choose where a program plays
    Target(u32),
    More,
    Close,
}

struct Panel {
    font: Font,
    bold: Font,
    win: Id,
    s: Arc<Mutex<Sound>>,
    cmd: mpsc::Sender<Cmd>,
    menus: Menus,
    /// what the open menu is for, and its entries
    open: Option<(Act, Vec<Cmd>)>,
    down: Option<Act>,
    /// what the sliders show until PipeWire has followed
    mine: HashMap<u32, (i32, Instant)>,
    off: usize,
    more: bool,
}

/// What to do when there is no sound server.
fn missing() -> Vec<String> {
    let there = |n: &str| ["/usr/bin", "/usr/sbin", "/usr/local/bin"].iter().any(|d| Path::new(d).join(n).exists());
    let systemd = Path::new("/run/systemd/system").exists();
    let root = if there("sudo") { "sudo" } else { "doas" };
    let mut v =
        vec![tr("PipeWire läuft nicht, darum gibt es hier nichts zu regeln.", "PipeWire is not running, so there is nothing to adjust.").to_string(), String::new()];
    if !there("pipewire") || !there("wireplumber") || !there("pw-dump") {
        v.push(tr("Es fehlen Pakete. Im Terminal:", "Some packages are missing. In a terminal:").into());
        v.push(if there("emerge") {
            format!("{root} emerge --ask media-video/pipewire media-video/wireplumber")
        } else {
            format!("{root} pacman -S pipewire pipewire-pulse wireplumber")
        });
        v.push(String::new());
    }
    if systemd {
        v.push(tr("Einschalten, ohne root:", "Switch it on, without root:").into());
        v.push("systemctl --user enable --now pipewire pipewire-pulse wireplumber".into());
    } else {
        v.push(tr("Window Maker startet es mit der Sitzung. Einmal ab- und wieder anmelden.", "Window Maker starts it with the session. Log out and in again.").into());
    }
    v
}

impl Panel {
    fn vol(&self, n: &Node) -> i32 {
        self.mine.get(&n.id).map_or(n.vol, |m| m.0)
    }
    fn max(&self, s: &Sound) -> i32 {
        if self.more || s.nodes.iter().any(|n| n.vol > 100) {
            150
        } else {
            100
        }
    }
    fn slider(&self, s: &Sound, n: &Node, r: (i32, i32, i32, i32)) -> Widget<Act> {
        let v = self.vol(n);
        Widget { r, kind: K::Slider(v as f64 / self.max(s) as f64, format!("{v} %")), act: Act::Slide(n.id), on: !n.muted }
    }

    fn widgets(&self) -> Vec<Widget<Act>> {
        let s = self.s.lock().unwrap();
        let w = |r, kind, act, on| Widget { r, kind, act, on };
        let mut v = vec![w((W - 14 - 110, H - 38, 110, 26), K::Button(tr("Schließen", "Close").into()), Act::Close, true)];
        if s.on != Some(true) {
            let mut y = 20;
            for t in if s.on.is_none() { vec![tr("Einen Moment…", "One moment…").into()] } else { missing() } {
                let n = self.font.wrap(&t, W - 40).len().max(1) as i32;
                v.push(w((20, y, W - 40, n * self.font.height), K::Note(t), Act::None, true));
                y += n * self.font.height + 2;
            }
            return v;
        }
        let mute = |n: &Node, r| w(r, K::Check(tr("Stumm", "Mute").into(), n.muted), Act::Mute(n.id), true);
        for (k, y, t, none) in [
            (Kind::Sink, 8, tr("Ausgabe", "Output"), tr("Kein Ausgabegerät", "No output device")),
            (Kind::Source, 100, tr("Mikrofon", "Microphone"), tr("Kein Mikrofon", "No microphone")),
        ] {
            v.push(w((14, y, W - 28, 84), K::Group(t.into()), Act::None, true));
            let d = s.default(k);
            let t = d.map_or(none, |n| &n.text);
            v.push(w((28, y + 22, W - 56 - 90, 24), K::Pop(t.into()), Act::Device(k), s.all(k).next().is_some()));
            if let Some(n) = d {
                v.push(mute(n, (W - 28 - 78, y + 22, 78, 24)));
                v.push(self.slider(&s, n, (28, y + 52, W - 56, 22)));
            }
        }
        let apps: Vec<&Node> = s.all(Kind::Play).chain(s.all(Kind::Rec)).collect();
        let off = self.off.min(apps.len().saturating_sub(ROWS));
        let mut t = tr("Programme", "Programs").to_string();
        if apps.len() > ROWS {
            t += &format!(" ({}–{} {} {}, {})", off + 1, off + ROWS, tr("von", "of"), apps.len(), tr("Mausrad blättert", "the wheel scrolls"));
        }
        v.push(w(APPS, K::Group(t), Act::None, true));
        if apps.is_empty() {
            v.push(w((28, APPS.1 + 26, W - 56, 22), K::Note(tr("Gerade spielt kein Programm Ton ab.", "No program is playing sound.").into()), Act::None, true));
        }
        for (i, n) in apps.iter().skip(off).take(ROWS).enumerate() {
            let y = APPS.1 + 20 + i as i32 * ROW_H;
            let rec = if n.kind == Kind::Rec { tr("Aufnahme: ", "Recording: ") } else { "" };
            v.push(w((28, y, 130, 24), K::Label(format!("{rec}{}", n.text)), Act::None, true));
            v.push(self.slider(&s, n, (162, y, 190, 24)));
            v.push(mute(n, (358, y, 74, 24)));
            let at = n.at.and_then(|a| s.get(a)).map_or("–", |d| &d.text);
            v.push(w((436, y, W - 28 - 436, 24), K::Pop(at.into()), Act::Target(n.id), true));
        }
        v.push(w(
            (14, H - 38, 300, 26),
            K::Check(tr("Mehr als 100 % zulassen (kann verzerren)", "Allow more than 100 % (may distort)").into(), self.max(&s) > 100),
            Act::More,
            s.nodes.iter().all(|n| n.vol <= 100),
        ));
        v
    }

    fn set(&mut self, id: u32, v: i32) {
        let s = self.s.lock().unwrap();
        let v = v.clamp(0, self.max(&s));
        let Some(n) = s.get(id).filter(|n| self.vol(n) != v) else { return };
        if n.muted && v > self.vol(n) {
            let _ = self.cmd.send(Cmd::Mute(id, false));
        }
        drop(s);
        self.mine.insert(id, (v, Instant::now()));
        let _ = self.cmd.send(Cmd::Vol(id, v));
    }

    fn slide(&mut self, id: u32, x: i32) {
        let Some(r) = self.widgets().into_iter().find(|w| w.act == Act::Slide(id)).map(|w| w.r) else { return };
        let max = self.max(&self.s.lock().unwrap());
        // The knob is 22 wide, the number on the right takes 62; see wings.
        let p = (x - r.0 - 12) as f64 / (r.2 - 62 - 24) as f64;
        self.set(id, (p.clamp(0.0, 1.0) * max as f64).round() as i32);
    }

    /// The entries for a menu of devices
    fn devices(&self, a: Act) -> Option<(String, Vec<Item>, Vec<Cmd>)> {
        let s = self.s.lock().unwrap();
        let item = |id: usize, t: &str, on: bool| Item { id: id as i32, text: t.into(), enabled: true, mark: Some(if on { 'o' } else { ' ' }), sub: vec![] };
        Some(match a {
            Act::Device(k) => {
                let v: Vec<&Node> = s.all(k).collect();
                let t = if k == Kind::Sink { tr("Ausgabe", "Output") } else { tr("Mikrofon", "Microphone") };
                (t.into(), v.iter().enumerate().map(|(i, n)| item(i, &n.text, n.default)).collect(), v.iter().map(|n| Cmd::Default(n.id)).collect())
            }
            Act::Target(id) => {
                let n = s.get(id)?;
                let v: Vec<&Node> = s.all(if n.kind == Kind::Rec { Kind::Source } else { Kind::Sink }).collect();
                let mut items = vec![item(0, tr("Wie oben gewählt", "As chosen above"), !n.pinned)];
                items.extend(v.iter().enumerate().map(|(i, d)| item(i + 1, &d.text, n.pinned && n.at == Some(d.id))));
                (n.text.clone(), items, std::iter::once(Cmd::Move(id, None)).chain(v.iter().map(|d| Cmd::Move(id, Some(d.serial)))).collect())
            }
            _ => return None,
        })
    }
}

impl App for Panel {
    fn start(&mut self, ui: &mut Ui) {
        match ui.window(tr("Ton", "Sound"), "wmsound", W, H) {
            Ok(w) => self.win = w,
            Err(e) => {
                eprintln!("wmsound: {e}");
                return ui.quit();
            }
        }
        pw::watch(self.s.clone(), ui.waker());
    }
    fn event(&mut self, ui: &mut Ui, e: Event) {
        if let Some((_, cmds)) = &self.open {
            if let Some(c) = self.menus.event(ui, &e) {
                if let Some(c) = c.and_then(|c| cmds.get(c as usize)) {
                    let _ = self.cmd.send(c.clone());
                }
                self.open = None;
                return ui.redraw(self.win);
            }
            if !matches!(e, Event::Closed(i) if i == self.win) {
                return;
            }
        }
        let hit = |s: &Self, x, y| s.widgets().into_iter().find(|w| w.act != Act::None && (w.on || matches!(w.act, Act::Slide(_))) && inside(w.r, x, y));
        match e {
            Event::Closed(i) if i == self.win => ui.quit(),
            Event::Key { sym: Keysym::Escape, .. } => ui.quit(),
            Event::Press(_, 1, x, y) => {
                let w = hit(self, x, y);
                self.down = w.as_ref().map(|w| w.act);
                match self.down {
                    Some(Act::Slide(id)) => self.slide(id, x),
                    Some(a @ (Act::Device(_) | Act::Target(_))) => {
                        self.down = None;
                        if let (Some((t, items, cmds)), Some(w)) = (self.devices(a), w) {
                            if self.menus.open(ui, self.win, (w.r.0, w.r.1 + w.r.3), t, items) {
                                self.open = Some((a, cmds));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Motion(_, x, _) => match self.down {
                Some(Act::Slide(id)) => self.slide(id, x),
                _ => return,
            },
            Event::Release(_, 1, x, y) => {
                let a = self.down.take().filter(|d| hit(self, x, y).map(|w| w.act) == Some(*d));
                match a {
                    Some(Act::Mute(id)) => {
                        let on = self.s.lock().unwrap().get(id).is_some_and(|n| n.muted);
                        let _ = self.cmd.send(Cmd::Mute(id, !on));
                    }
                    Some(Act::More) => self.more = !self.more,
                    Some(Act::Close) => ui.quit(),
                    _ => {}
                }
            }
            Event::Wheel(_, d, x, y) => {
                if let Some(Act::Slide(id)) = hit(self, x, y).map(|w| w.act) {
                    let v = self.s.lock().unwrap().get(id).map(|n| self.vol(n));
                    if let Some(v) = v {
                        self.set(id, v - d * 5);
                    }
                } else if inside(APPS, x, y) {
                    let s = self.s.lock().unwrap();
                    let n = s.all(Kind::Play).chain(s.all(Kind::Rec)).count();
                    self.off = (self.off as i32 + d).clamp(0, n.saturating_sub(ROWS) as i32) as usize;
                }
            }
            _ => return,
        }
        ui.redraw(self.win);
    }
    fn draw(&mut self, id: Id, o: &mut Image) {
        if id != self.win {
            return self.menus.draw(id, o);
        }
        o.fill(0, 0, W, H, wings::palette::colors().back);
        // Frames first, they lie below everything else.
        let (g, r): (Vec<_>, Vec<_>) = self.widgets().into_iter().partition(|w| matches!(w.kind, K::Group(_)));
        for w in g.iter().chain(&r) {
            w.draw(o, &self.font, &self.bold, self.down.is_some() && self.down == Some(w.act));
        }
    }
    fn tick(&mut self, ui: &mut Ui) -> Duration {
        let held = if let Some(Act::Slide(i)) = self.down { Some(i) } else { None };
        self.mine.retain(|id, m| Some(*id) == held || m.1.elapsed() < Duration::from_millis(700));
        ui.redraw(self.win);
        Duration::from_millis(if self.mine.is_empty() { 3_600_000 } else { 300 })
    }
}

pub fn run() {
    let p = Prefs::load();
    wings::palette::follow(&p);
    let mut a = Panel {
        font: p.dialog_font(false),
        bold: p.dialog_font(true),
        win: 0,
        s: Arc::default(),
        cmd: pw::commands(),
        menus: Menus::default(),
        open: None,
        down: None,
        mine: HashMap::new(),
        off: 0,
        more: false,
    };
    wings::main("wmsound", &mut a);
}
