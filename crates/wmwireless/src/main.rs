//! wmwireless: Wi-Fi above, Bluetooth below. Uses NetworkManager and BlueZ. A click on Wi-Fi opens its window, the right
//! button the short menu; Bluetooth has the menu only.
mod blue;
mod panel;
mod wifi;

use blue::Blue;

use dockapp::wmcommon::texture::{bevel, Relief};
use dockapp::wmcommon::{text::Font, tr};
use dockapp::{notify::notify, App, Event, Image, Item, Waker, Window};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use wifi::{Lock, Wifi};
use zbus::blocking::Connection;

const LIT: u32 = 0xff50ffa0;
const DIM: u32 = 0xff0c2a1c;
const BLUE: u32 = 0xff60b0ff;
const DARK_BLUE: u32 = 0xff12243a;
/// Places in the menus; the networks and devices follow from 10 on
const POWER: i32 = 0;
const SEARCH: i32 = 1;
const CUT: i32 = 2;
const PANEL: i32 = 3;
const FIRST: i32 = 10;
const FORGET: i32 = 1000;

/// What the thread for the radio has to do
enum Job {
    /// look again now
    Look,
    Scan,
    WifiPower(bool),
    BluePower(bool),
    Search(bool),
}

#[derive(Default)]
struct Seen {
    wifi: Wifi,
    blue: Blue,
    ready: bool,
}

struct Wireless {
    seen: Arc<Mutex<Seen>>,
    jobs: mpsc::Sender<Job>,
    rx: Option<mpsc::Receiver<Job>>,
    /// menu to open, true for Wi-Fi
    want: Option<bool>,
    shown: Option<(bool, Wifi, Blue)>,
    scanned: Option<Instant>,
    font: Font,
    frame: u32,
    panel: Window,
}

fn say(title: &str, text: &str) {
    notify("wmwireless", 0, "network-wireless", title, text, false);
}

fn look(c: &Connection, seen: &Mutex<Seen>) {
    let (w, b) = (wifi::read(c), blue::read(c));
    let mut s = seen.lock().unwrap();
    match w {
        Ok(w) => s.wifi = w,
        Err(e) => eprintln!("wmwireless: Wi-Fi: {e}"),
    }
    match b {
        Ok(b) => s.blue = b,
        Err(e) => eprintln!("wmwireless: Bluetooth: {e}"),
    }
    s.ready = true;
}

fn work(seen: Arc<Mutex<Seen>>, rx: mpsc::Receiver<Job>, waker: Waker) {
    let c = loop {
        match Connection::system() {
            Ok(c) => break c,
            Err(e) => eprintln!("wmwireless: {e}"),
        }
        std::thread::sleep(Duration::from_secs(10));
    };
    let mut search_ends: Option<Instant> = None;
    loop {
        look(&c, &seen);
        waker.wake();
        let job = match rx.recv_timeout(Duration::from_secs(if search_ends.is_some() { 1 } else { 4 })) {
            Ok(j) => j,
            Err(mpsc::RecvTimeoutError::Timeout) => Job::Look,
            Err(_) => return,
        };
        let b = seen.lock().unwrap().blue.clone();
        let r = match job {
            Job::Look => Ok(()),
            Job::Scan => {
                // Refused when the last one was just a moment ago.
                let _ = wifi::scan(&c);
                Ok(())
            }
            Job::WifiPower(on) => wifi::power(&c, on),
            Job::BluePower(on) => blue::power(&c, &b, on),
            Job::Search(on) => {
                search_ends = on.then(|| Instant::now() + Duration::from_secs(60));
                blue::search(&c, &b, on)
            }
        };
        if let Err(e) = r {
            std::thread::spawn(move || say(tr("Das hat nicht geklappt", "That did not work"), &e.to_string()));
        }
        // Searching costs power and disturbs connections.
        if search_ends.is_some_and(|t| t <= Instant::now()) {
            search_ends = None;
            let _ = blue::search(&c, &b, false);
        }
    }
}

/// Things that take long get a thread each.
fn aside(jobs: &mpsc::Sender<Job>, f: impl FnOnce(&Connection) -> Result<(), (String, String)> + Send + 'static) {
    let jobs = jobs.clone();
    std::thread::spawn(move || {
        let _ = jobs.send(Job::Look);
        let r = Connection::system().map_err(|e| (tr("Das hat nicht geklappt", "That did not work").to_string(), e.to_string())).and_then(|c| f(&c));
        let _ = jobs.send(Job::Look);
        if let Err((t, e)) = r {
            say(&t, &e);
        }
    });
}

fn line(id: i32, text: &str, enabled: bool, mark: Option<char>) -> Item {
    Item { id, text: text.into(), enabled, mark, sub: vec![] }
}

fn wifi_menu(w: &Wifi) -> Vec<Item> {
    let panel = line(PANEL, tr("Netze und Passwort…", "Networks and password…"), true, Some(' '));
    let on = match w.on {
        None => {
            return vec![
                line(-1, tr("NetworkManager läuft nicht", "NetworkManager is not running"), false, None),
                line(PANEL, tr("Was tun?…", "What to do…"), true, None),
            ]
        }
        Some(None) => return vec![line(-1, tr("Kein WLAN-Gerät gefunden", "No Wi-Fi device found"), false, None)],
        Some(Some(on)) => on,
    };
    let mut v = vec![line(POWER, tr("WLAN eingeschaltet", "Wi-Fi switched on"), true, Some(if on { 'x' } else { ' ' })), panel];
    if w.active().is_some() {
        v.push(line(CUT, tr("Verbindung trennen", "Disconnect"), true, Some(' ')));
    }
    for (i, n) in w.nets.iter().enumerate().take(20) {
        let can = n.known.is_some() || n.lock != Lock::Other;
        let hint = match n.lock {
            Lock::Open => tr(", offen", ", open"),
            Lock::Other if !can => tr(", nur mit nmtui", ", needs nmtui"),
            _ => "",
        };
        v.push(line(FIRST + i as i32, &format!("{}  ({} %{hint})", n.name, n.percent), can, Some(if n.active { 'o' } else { ' ' })));
    }
    if on && w.nets.is_empty() {
        v.push(line(-1, tr("Netze werden gesucht…", "Looking for networks…"), false, None));
    }
    v
}

fn blue_menu(b: &Blue) -> Vec<Item> {
    let on = match b.on {
        None => return vec![line(-1, tr("Der Bluetooth-Dienst läuft nicht", "The Bluetooth service is not running"), false, None)],
        Some(None) => return vec![line(-1, tr("Kein Bluetooth-Adapter gefunden", "No Bluetooth adapter found"), false, None)],
        Some(Some(on)) => on,
    };
    let mut v = vec![line(POWER, tr("Bluetooth eingeschaltet", "Bluetooth switched on"), true, Some(if on { 'x' } else { ' ' }))];
    if !on {
        return v;
    }
    let all = || b.devices.iter().enumerate();
    for (i, d) in all().filter(|d| d.1.paired) {
        let t = d.battery.map_or(d.name.clone(), |p| format!("{}  ({p} %)", d.name));
        v.push(line(FIRST + i as i32, &t, true, Some(if d.connected { 'x' } else { ' ' })));
    }
    v.push(line(SEARCH, if b.searching { tr("Suche beenden", "Stop searching") } else { tr("Neue Geräte suchen", "Look for new devices") }, true, Some(' ')));
    // New ones appear here while the search goes on.
    for (i, d) in all().filter(|d| !d.1.paired).take(15) {
        v.push(line(FIRST + i as i32, &format!("{} {}", tr("Koppeln:", "Pair:"), d.name), true, Some(' ')));
    }
    let gone: Vec<Item> = all().filter(|d| d.1.paired).map(|(i, d)| line(FORGET + i as i32, &d.name, true, None)).collect();
    if !gone.is_empty() {
        v.push(Item { id: -1, text: tr("Entfernen", "Remove").into(), enabled: true, mark: Some(' '), sub: gone });
    }
    v
}

/// The Bluetooth rune, 7 x 11
const RUNE: [u8; 11] = [0b0001000, 0b0001100, 0b1001010, 0b0101001, 0b0011010, 0b0001100, 0b0011010, 0b0101001, 0b1001010, 0b0001100, 0b0001000];

impl Wireless {
    fn paint(&self) -> Image {
        let s = self.seen.lock().unwrap();
        let mut o = Image::new(64, 64, 0);
        let blink = self.frame % 2 == 0;
        for y in [4, 33] {
            let mut p = Image::new(56, 27, 0xff040806);
            bevel(&mut p, Relief::Sunken);
            o.draw(&p, 4, y);
        }
        let f = &self.font;
        let text = |o: &mut Image, y: i32, t: &str, c: u32| f.draw(o, 8, y, &f.shrink(t, 48), c);
        let w = &s.wifi;
        let (net, on) = (w.active(), w.on == Some(Some(true)));
        let lit = net.map_or(0, |n| (n.percent as i32 + 19) / 20);
        for i in 0..5 {
            // While connecting the bars run.
            let c = if i < lit || (w.busy && self.frame as i32 % 5 == i) { LIT } else { DIM };
            o.fill(8 + i * 6, 16 - (3 + i * 2), 4, 3 + i * 2, c);
        }
        if let Some(n) = net {
            let t = n.percent.to_string();
            f.draw(&mut o, 56 - f.width(&t), 5, &t, LIT);
        }
        let t = match net {
            Some(n) => n.name.as_str(),
            None if w.busy => tr("verbinde", "joining"),
            None if on => tr("getrennt", "offline"),
            None if matches!(w.on, Some(Some(_))) => tr("aus", "off"),
            None => "- - -",
        };
        text(&mut o, 18, t, if net.is_some() { LIT } else { 0xff2c8058 });
        let b = &s.blue;
        let on = b.on == Some(Some(true));
        let c = if on && (!b.searching || blink) { BLUE } else { DARK_BLUE };
        for (y, r) in RUNE.iter().enumerate() {
            for x in 0..7 {
                if r >> (6 - x) & 1 == 1 {
                    o.put(9 + x, 35 + y as i32, c);
                }
            }
        }
        let con: Vec<_> = b.devices.iter().filter(|d| d.connected).collect();
        // Charge of the device, or how many there are
        let t = match con[..] {
            [d] => d.battery.map(|p| format!("{p}%")).unwrap_or_default(),
            [] => String::new(),
            _ => format!("{}x", con.len()),
        };
        f.draw(&mut o, 56 - f.width(&t), 35, &t, BLUE);
        let t = match con.first() {
            Some(d) => d.name.as_str(),
            None if b.searching => tr("sucht", "search"),
            None if on => tr("bereit", "ready"),
            None if matches!(b.on, Some(Some(_))) => tr("aus", "off"),
            None => "- - -",
        };
        text(&mut o, 47, t, if con.is_empty() { 0xff3a6a9a } else { BLUE });
        o
    }
}

impl App for Wireless {
    fn start(&mut self, w: Waker) {
        if let Some(rx) = self.rx.take() {
            let seen = self.seen.clone();
            std::thread::spawn(move || work(seen, rx, w));
        }
    }
    fn tick(&mut self, o: &mut Image) -> Duration {
        self.frame = self.frame.wrapping_add(1);
        *o = self.paint();
        // Take note when the window was closed.
        self.panel.reap();
        let s = self.seen.lock().unwrap();
        Duration::from_millis(if s.wifi.busy || s.blue.searching { 300 } else { 5000 })
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            // Whoever comes near will want to see the networks of now.
            Event::Motion(..) if self.scanned.is_none_or(|t| t.elapsed() > Duration::from_secs(20)) => {
                self.scanned = Some(Instant::now());
                let _ = self.jobs.send(Job::Scan);
                false
            }
            Event::Release(1, _, y) if y < 32 => {
                self.panel.toggle(&["-w"]);
                false
            }
            Event::Release(1 | 3, _, y) => {
                self.want = Some(y < 32);
                true
            }
            _ => false,
        }
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        let wifi = self.want.take()?;
        let s = self.seen.lock().unwrap();
        self.shown = Some((wifi, s.wifi.clone(), s.blue.clone()));
        Some(if wifi { (tr("WLAN", "Wi-Fi").into(), wifi_menu(&s.wifi)) } else { ("Bluetooth".into(), blue_menu(&s.blue)) })
    }
    fn chosen(&mut self, id: Option<i32>) {
        let (Some((wifi, w, b)), Some(id)) = (self.shown.take(), id) else { return };
        let send = |j: Job| drop(self.jobs.send(j));
        if wifi {
            match id {
                POWER => send(Job::WifiPower(w.on != Some(Some(true)))),
                PANEL => self.panel.open(&["-w"]),
                CUT => aside(&self.jobs, |c| wifi::disconnect(c).map_err(|e| (tr("Nicht getrennt", "Not disconnected").into(), e.to_string()))),
                _ => {
                    let Some(n) = w.nets.get((id - FIRST).max(0) as usize).filter(|n| !n.active && id >= FIRST).cloned() else { return };
                    let panel = self.panel.clone();
                    aside(&self.jobs, move |c| {
                        let key = matches!(n.lock, Lock::Key(_));
                        if n.known.is_none() && key {
                            panel.open(&["--password", &n.name]);
                            return Ok(());
                        }
                        let t = format!("{}: {}", n.name, tr("keine Verbindung", "no connection"));
                        match wifi::connect(c, &n, None) {
                            Ok(true) => Ok(()),
                            // The password may have changed.
                            Ok(false) if key => {
                                panel.open(&["--password", &n.name]);
                                Ok(())
                            }
                            Ok(false) => Err((t, tr("Das Netz antwortet nicht.", "The network does not answer.").into())),
                            Err(e) => Err((t, e.to_string())),
                        }
                    });
                }
            }
            return;
        }
        match id {
            POWER => send(Job::BluePower(b.on != Some(Some(true)))),
            SEARCH => send(Job::Search(!b.searching)),
            _ => {
                let (del, i) = (id >= FORGET, if id >= FORGET { id - FORGET } else { id - FIRST });
                let Some(d) = b.devices.get(i.max(0) as usize).cloned() else { return };
                let jobs = self.jobs.clone();
                aside(&self.jobs, move |c| {
                    let fail = |t: &str, e: zbus::Error| {
                        let why = match &e {
                            zbus::Error::MethodError(_, Some(t), _) => t.clone(),
                            e => e.to_string(),
                        };
                        (format!("{}: {t}", d.name), why)
                    };
                    if del {
                        return blue::forget(c, &b, &d).map_err(|e| fail(tr("nicht entfernt", "not removed"), e));
                    }
                    if d.paired {
                        return blue::connect(c, &d, !d.connected).map_err(|e| fail(tr("keine Verbindung", "no connection"), e));
                    }
                    // A search in progress makes pairing unreliable.
                    let _ = jobs.send(Job::Search(false));
                    let name = d.name.clone();
                    let show = move |k: String| {
                        let t = format!("{} {k} {}", tr("Auf dem Gerät", "Type"), tr("eintippen, dann Eingabe.", "on the device, then Return."));
                        let name = name.clone();
                        std::thread::spawn(move || say(&name, &t));
                    };
                    blue::pair(&d, show).map_err(|e| fail(tr("nicht gekoppelt", "not paired"), e))?;
                    say(&d.name, tr("Gekoppelt und verbunden.", "Paired and connected."));
                    Ok(())
                });
            }
        }
    }
}

fn main() {
    let usage = "wmwireless [-x] [-w] [--password network]\n  a click on the upper half opens Wi-Fi (right button: short menu), on the lower half Bluetooth\n  -w          only the window for Wi-Fi\n  -x          print the status and exit\n  --password  ask for the password of a network and connect";
    for (k, v) in dockapp::args(usage, &["-x", "-w"], &["--password"]) {
        if k == "--password" {
            return panel::run(Some(v));
        }
        if k == "-w" {
            return panel::run(None);
        }
        let s = Mutex::new(Seen::default());
        match Connection::system() {
            Ok(c) => look(&c, &s),
            Err(e) => eprintln!("wmwireless: {e}"),
        }
        let s = s.into_inner().unwrap();
        let on = |o: Option<Option<bool>>| match o {
            None => "no service",
            Some(None) => "no device",
            Some(Some(false)) => "off",
            Some(Some(true)) => "on",
        };
        println!("Wi-Fi: {}{}", on(s.wifi.on), s.wifi.active().map_or(String::new(), |n| format!(", {} {}%", n.name, n.percent)));
        let con: Vec<&str> = s.blue.devices.iter().filter(|d| d.connected).map(|d| d.name.as_str()).collect();
        println!("Bluetooth: {}{}", on(s.blue.on), if con.is_empty() { String::new() } else { format!(", {}", con.join(", ")) });
        return;
    }
    let (jobs, rx) = mpsc::channel();
    dockapp::main(
        "wmwireless",
        Wireless {
            seen: Arc::default(),
            jobs,
            rx: Some(rx),
            want: None,
            shown: None,
            scanned: None,
            font: Font::parse("Sans:pixelsize=9"),
            frame: 0,
            panel: Window::default(),
        },
    );
}
