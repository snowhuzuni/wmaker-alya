//! The window for Wi-Fi: the networks in reach, and a field for the password.
use crate::wifi::{self, Lock, Net, Wifi};
use dockapp::wmcommon::{prefs::Prefs, text::Font, tr};
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use wings::widgets::{inside, thumb, Kind, Widget, ROW};
use wings::{App, Event, Id, Image, Keysym, Ui, Waker};
use zbus::blocking::Connection;

const W: i32 = 440;
const H: i32 = 392;
const ROWS: usize = 10;
const LIST: (i32, i32, i32, i32) = (14, 46, W - 28, ROWS as i32 * ROW + 2);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    None,
    Power,
    Scan,
    List,
    Show,
    Close,
    Go,
}

enum Job {
    Scan,
    Power(bool),
    Cut,
    Connect(Box<Net>, Option<String>),
}

#[derive(Default)]
struct Shared {
    wifi: Wifi,
    ready: bool,
    /// connecting or disconnecting
    busy: bool,
    note: String,
    /// the connection was made
    done: bool,
}

struct Panel {
    sel: Option<String>,
    /// opened for one network only, closes when that is connected
    once: bool,
    key: String,
    plain: bool,
    off: usize,
    font: Font,
    bold: Font,
    win: Id,
    s: Arc<Mutex<Shared>>,
    jobs: Option<mpsc::Sender<Job>>,
    down: Option<Act>,
    /// the bar of the list is being dragged
    drag: bool,
    click: Option<(Instant, usize)>,
}

/// 8 to 63 characters, or the key itself as 64 digits
fn valid(k: &str) -> bool {
    (8..=63).contains(&k.len()) || (k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn work(s: Arc<Mutex<Shared>>, rx: mpsc::Receiver<Job>, waker: Waker) {
    let c = match Connection::system() {
        Ok(c) => c,
        Err(e) => {
            let mut s = s.lock().unwrap();
            (s.ready, s.note) = (true, e.to_string());
            return waker.wake();
        }
    };
    let mut scanned: Option<Instant> = None;
    loop {
        if scanned.is_none_or(|t| t.elapsed() > Duration::from_secs(15)) {
            // Refused when the last one was just a moment ago.
            let _ = wifi::scan(&c);
            scanned = Some(Instant::now());
        }
        match wifi::read(&c) {
            Ok(w) => {
                let mut s = s.lock().unwrap();
                (s.wifi, s.ready) = (w, true);
            }
            Err(e) => eprintln!("wmwireless: Wi-Fi: {e}"),
        }
        waker.wake();
        let r = match rx.recv_timeout(Duration::from_secs(2)) {
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => return,
            Ok(Job::Scan) => {
                scanned = None;
                continue;
            }
            Ok(Job::Power(on)) => wifi::power(&c, on).map(|_| None),
            Ok(Job::Cut) => wifi::disconnect(&c).map(|_| None),
            Ok(Job::Connect(n, key)) => wifi::connect(&c, &n, key.as_deref()).map(|ok| Some((ok, n))),
        };
        let mut s = s.lock().unwrap();
        s.busy = false;
        s.note = match r {
            Ok(None) => String::new(),
            Ok(Some((true, _))) => {
                s.done = true;
                String::new()
            }
            Ok(Some((false, n))) if matches!(n.lock, Lock::Key(_)) => tr("Keine Verbindung. Stimmt das Passwort?", "No connection. Is the password right?").into(),
            Ok(Some(_)) => tr("Keine Verbindung, das Netz antwortet nicht.", "No connection, the network does not answer.").into(),
            Err(zbus::Error::MethodError(_, Some(t), _)) => t,
            Err(e) => e.to_string(),
        };
    }
}

/// What to do when NetworkManager does not run.
fn missing() -> Vec<String> {
    let there = |dirs: &[&str], n: &str| dirs.iter().any(|d| Path::new(d).join(n).exists());
    let bin = ["/usr/bin", "/usr/sbin", "/sbin", "/usr/local/bin"];
    let root = if there(&bin, "sudo") { "sudo" } else { "doas" };
    let systemd = Path::new("/run/systemd/system").exists();
    let mut v = vec![
        tr(
            "NetworkManager läuft nicht. Ohne ihn lassen sich hier keine Netze zeigen. Im Terminal:",
            "NetworkManager is not running. Without it no networks can be shown here. In a terminal:",
        )
        .to_string(),
        String::new(),
    ];
    if !there(&bin, "NetworkManager") {
        if there(&bin, "pacman") {
            v.push(format!("{root} pacman -S networkmanager{}", if systemd { "" } else { " networkmanager-openrc" }));
        } else if there(&bin, "emerge") {
            v.push(format!("{root} emerge --ask net-misc/networkmanager"));
        }
    }
    // Two of them would fight over the adapter.
    // The kernel cuts names after 15 characters.
    let others: Vec<&str> = ["iwd", "dhcpcd", "connmand", "systemd-networkd"]
        .into_iter()
        .filter(|n| running(&n[..n.len().min(15)]))
        .map(|n| if n == "connmand" { "connman" } else { n })
        .collect();
    for o in &others {
        v.push(if systemd { format!("{root} systemctl disable --now {o}") } else { format!("{root} rc-update del {o}; {root} rc-service {o} stop") });
    }
    if systemd {
        v.push(format!("{root} systemctl enable --now NetworkManager"));
    } else {
        v.push(format!("{root} rc-update add NetworkManager default"));
        v.push(format!("{root} rc-service NetworkManager start"));
    }
    if !others.is_empty() {
        v.push(String::new());
        v.push(format!(
            "{} {}. {}",
            tr("Bisher regelt das Netz:", "So far the network is run by:"),
            others.join(", "),
            tr(
                "Dabei reißt die Verbindung kurz ab, WLAN-Passwörter sind dann neu einzugeben.",
                "The connection will drop, and Wi-Fi passwords have to be entered again."
            )
        ));
    }
    v
}

fn running(name: &str) -> bool {
    std::fs::read_dir("/proc").into_iter().flatten().flatten().any(|d| std::fs::read_to_string(d.path().join("comm")).is_ok_and(|c| c.trim() == name))
}

impl Panel {
    fn net<'a>(&self, w: &'a Wifi) -> Option<&'a Net> {
        w.nets.iter().find(|n| Some(&n.name) == self.sel.as_ref())
    }

    fn widgets(&self) -> Vec<Widget<Act>> {
        let s = self.s.lock().unwrap();
        let w = |r, kind, act, on| Widget { r, kind, act, on };
        let on = s.wifi.on == Some(Some(true));
        let mut v = vec![
            w((14, 12, 240, 24), Kind::Check(tr("WLAN eingeschaltet", "Wi-Fi switched on").into(), on), Act::Power, matches!(s.wifi.on, Some(Some(_)))),
            w((W - 14 - 120, 11, 120, 26), Kind::Button(tr("Neu suchen", "Search again").into()), Act::Scan, on),
            w((W - 14 - 110, H - 38, 110, 26), Kind::Button(tr("Schließen", "Close").into()), Act::Close, true),
        ];
        let empty = match s.wifi.on {
            _ if !s.ready => vec![tr("Einen Moment…", "One moment…").to_string()],
            None => missing(),
            Some(None) => vec![tr(
                "Kein WLAN-Gerät gefunden. Bei manchen Karten fehlt die Firmware (Paket linux-firmware).",
                "No Wi-Fi device found. Some cards lack their firmware (package linux-firmware).",
            )
            .into()],
            Some(Some(false)) => vec![tr("WLAN ist ausgeschaltet.", "Wi-Fi is switched off.").into()],
            _ if s.wifi.unmanaged => vec![tr(
                "NetworkManager verwaltet das WLAN-Gerät nicht. Vermutlich ist es in seiner Konfiguration ausgenommen.",
                "NetworkManager does not manage the Wi-Fi device. Its configuration probably leaves it out.",
            )
            .into()],
            _ if s.wifi.nets.is_empty() => vec![tr("Netze werden gesucht…", "Looking for networks…").into()],
            _ => vec![],
        };
        if !empty.is_empty() {
            let mut y = LIST.1 + 8;
            for t in empty {
                let n = self.font.wrap(&t, LIST.2 - 8).len().max(1) as i32;
                v.push(w((LIST.0 + 4, y, LIST.2 - 8, n * self.font.height), Kind::Note(t), Act::None, true));
                y += n * self.font.height + 2;
            }
            if !s.note.is_empty() {
                v.push(w((14, H - 66, W - 28, 22), Kind::Label(s.note.clone()), Act::None, true));
            }
            return v;
        }
        let rows = s.wifi.nets.iter().map(|n| {
            let t = match n.lock {
                _ if n.active => tr("verbunden", "connected"),
                _ if n.known.is_some() => tr("gespeichert", "saved"),
                Lock::Open | Lock::Owe => tr("offen", "open"),
                Lock::Key(_) => tr("Passwort", "password"),
                Lock::Other => tr("nur mit nmtui", "needs nmtui"),
            };
            (n.name.clone(), format!("{t}   {} %", n.percent))
        });
        let net = self.net(&s.wifi);
        v.push(w(LIST, Kind::List(rows.collect(), s.wifi.nets.iter().position(|n| Some(&n.name) == self.sel.as_ref()), self.off), Act::List, true));
        let y = LIST.1 + LIST.3 + 8;
        let Some(n) = net else { return v };
        let key = matches!(n.lock, Lock::Key(_)) && !n.active;
        let title = match n.lock {
            _ if n.active => format!("{} {}", tr("Verbunden mit", "Connected to"), n.name),
            Lock::Key(_) if n.known.is_some() => {
                format!("{} {}", n.name, tr("(Passwort gespeichert, nur zum Ändern eingeben)", "(password saved, type only to change it)"))
            }
            Lock::Key(_) => format!("{} {}", tr("Passwort für", "Password for"), n.name),
            Lock::Other if n.known.is_none() => {
                format!("{}: {}", n.name, tr("Anmeldung mit Benutzername, einmal mit nmtui einrichten", "needs a user name, set it up once with nmtui"))
            }
            _ => format!("{}: {}", n.name, tr("kein Passwort nötig", "no password needed")),
        };
        v.push(w((14, y, W - 28, 20), Kind::Label(title), Act::None, true));
        if key {
            let t = if self.plain { self.key.clone() } else { "•".repeat(self.key.chars().count()) };
            v.push(w((14, y + 22, W - 28, 26), Kind::Entry(t, !s.busy), Act::None, !s.busy));
            v.push(w((14, y + 52, 220, 22), Kind::Check(tr("Passwort anzeigen", "Show the password").into(), self.plain), Act::Show, true));
        }
        let note = if s.busy { tr("Einen Moment, Verbindung wird geändert…", "One moment, changing the connection…") } else { &s.note };
        v.push(w((14, H - 66, W - 28, 22), Kind::Label(note.into()), Act::None, true));
        let t = if n.active { tr("Trennen", "Disconnect") } else { tr("Verbinden", "Connect") };
        v.push(w((W - 14 - 228, H - 38, 110, 26), Kind::Button(t.into()), Act::Go, !s.busy && self.can(n)));
        v
    }

    fn can(&self, n: &Net) -> bool {
        match n.lock {
            _ if n.active => true,
            Lock::Key(_) => valid(&self.key) || (n.known.is_some() && self.key.is_empty()),
            Lock::Other => n.known.is_some(),
            _ => true,
        }
    }

    fn send(&self, j: Job) {
        if let Some(t) = &self.jobs {
            let _ = t.send(j);
        }
    }

    fn act(&mut self, ui: &mut Ui, a: Act) {
        match a {
            Act::Power => {
                let on = self.s.lock().unwrap().wifi.on == Some(Some(true));
                self.send(Job::Power(!on));
            }
            Act::Scan => self.send(Job::Scan),
            Act::Show => self.plain = !self.plain,
            Act::Close => ui.quit(),
            Act::Go => {
                let mut s = self.s.lock().unwrap();
                let Some(n) = self.net(&s.wifi).filter(|n| !s.busy && self.can(n)).cloned() else { return };
                s.busy = true;
                s.note.clear();
                drop(s);
                let key = Some(self.key.clone()).filter(|k| !k.is_empty() && matches!(n.lock, Lock::Key(_)));
                self.send(if n.active { Job::Cut } else { Job::Connect(Box::new(n), key) });
            }
            Act::None | Act::List => {}
        }
    }

    fn select(&mut self, i: usize) {
        let mut s = self.s.lock().unwrap();
        let Some(n) = s.wifi.nets.get(i).map(|n| n.name.clone()) else { return };
        if !s.busy && self.sel.as_ref() != Some(&n) {
            self.sel = Some(n);
            self.key.clear();
            s.note.clear();
            self.off = self.off.clamp((i + 1).saturating_sub(ROWS), i);
        }
    }

    fn scroll(&mut self, to: i32) {
        let n = self.s.lock().unwrap().wifi.nets.len();
        self.off = to.clamp(0, n.saturating_sub(ROWS) as i32) as usize;
    }

    /// Moves the bar of the list to the pointer.
    fn pull(&mut self, y: i32) {
        let n = self.s.lock().unwrap().wifi.nets.len();
        let len = thumb(LIST.3, n, 0).1;
        self.scroll((y - LIST.1 - len / 2) * n.saturating_sub(ROWS) as i32 / (LIST.3 - 2 - len).max(1));
    }
}

impl App for Panel {
    fn start(&mut self, ui: &mut Ui) {
        match ui.window(tr("WLAN", "Wi-Fi"), "wmwireless", W, H) {
            Ok(w) => self.win = w,
            Err(e) => {
                eprintln!("wmwireless: {e}");
                return ui.quit();
            }
        }
        let (tx, rx) = mpsc::channel();
        self.jobs = Some(tx);
        let (s, w) = (self.s.clone(), ui.waker());
        std::thread::spawn(move || work(s, rx, w));
    }
    fn event(&mut self, ui: &mut Ui, e: Event) {
        match e {
            Event::Closed(_) => ui.quit(),
            Event::Press(_, 1, x, y) => {
                self.down = self.widgets().into_iter().find(|w| w.on && w.act != Act::None && inside(w.r, x, y)).map(|w| w.act);
                if self.down == Some(Act::List) {
                    let i = self.off + ((y - LIST.1 - 1).max(0) / ROW) as usize;
                    if x >= LIST.0 + LIST.2 - 18 {
                        self.drag = true;
                        self.pull(y);
                    } else if self.click.take().is_some_and(|(t, o)| o == i && t.elapsed() < Duration::from_millis(400)) {
                        self.act(ui, Act::Go);
                    } else {
                        self.select(i);
                        self.click = Some((Instant::now(), i));
                    }
                }
            }
            Event::Motion(_, _, y) if self.drag => self.pull(y),
            Event::Release(_, 1, x, y) => {
                self.drag = false;
                let hit = self.widgets().into_iter().find(|w| w.on && w.act != Act::None && inside(w.r, x, y)).map(|w| w.act);
                if let Some(a) = self.down.take().filter(|d| hit == Some(*d)) {
                    self.act(ui, a);
                }
            }
            Event::Wheel(_, d, x, y) if inside(LIST, x, y) => self.scroll(self.off as i32 + if d > 0 { 2 } else { -2 }),
            Event::Key { sym, text, mods } => {
                let (at, busy, key) = {
                    let s = self.s.lock().unwrap();
                    let n = self.net(&s.wifi);
                    (s.wifi.nets.iter().position(|n| Some(&n.name) == self.sel.as_ref()), s.busy, n.is_some_and(|n| !n.active && matches!(n.lock, Lock::Key(_))))
                };
                match sym {
                    Keysym::Escape => ui.quit(),
                    _ if busy => {}
                    // Return never cuts a connection: whoever is quick would do it twice.
                    Keysym::Return | Keysym::KP_Enter => {
                        let active = self.net(&self.s.lock().unwrap().wifi).is_some_and(|n| n.active);
                        if !active {
                            self.act(ui, Act::Go);
                        }
                    }
                    Keysym::Down => self.select(at.map_or(0, |i| i + 1)),
                    Keysym::Up => self.select(at.map_or(0, |i| i.saturating_sub(1))),
                    Keysym::BackSpace => {
                        self.key.pop();
                    }
                    _ if key && !mods.ctrl && !mods.alt => self.key.extend(text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control())),
                    _ => {}
                }
            }
            _ => return,
        }
        ui.redraw(self.win);
    }
    fn draw(&mut self, _: Id, o: &mut Image) {
        o.fill(0, 0, W, H, wings::palette::colors().back);
        for w in self.widgets() {
            w.draw(o, &self.font, &self.bold, self.down.is_some() && self.down == Some(w.act));
        }
    }
    fn tick(&mut self, ui: &mut Ui) -> Duration {
        let mut s = self.s.lock().unwrap();
        if std::mem::take(&mut s.done) {
            self.key.clear();
            if self.once {
                ui.quit();
            }
        }
        if self.sel.is_none() {
            let able = |n: &&Net| n.known.is_some() || n.lock != Lock::Other;
            self.sel = s.wifi.active().or_else(|| s.wifi.nets.iter().find(able)).map(|n| n.name.clone());
        }
        let n = s.wifi.nets.len();
        drop(s);
        self.off = self.off.min(n.saturating_sub(ROWS));
        ui.redraw(self.win);
        Duration::from_secs(3600)
    }
}

pub fn run(name: Option<String>) {
    let p = Prefs::load();
    wings::palette::follow(&p);
    let mut a = Panel {
        once: name.is_some(),
        sel: name,
        key: String::new(),
        plain: false,
        off: 0,
        font: p.dialog_font(false),
        bold: p.dialog_font(true),
        win: 0,
        s: Arc::default(),
        jobs: None,
        down: None,
        drag: false,
        click: None,
    };
    wings::main("wmwireless", &mut a);
}

#[test]
fn passwords() {
    assert!(!valid("1234567") && valid("12345678") && valid(&"f".repeat(64)) && !valid(&"g".repeat(64)) && !valid(&"f".repeat(65)));
}
