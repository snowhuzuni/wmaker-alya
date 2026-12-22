//! wmacpi: battery monitor. Rust/Wayland port of wmacpi 2.4, reading /sys/class/power_supply.
mod power;

use dockapp::wmcommon::prefs::{read_user, write_atomic, yes, Prefs};
use dockapp::wmcommon::{tr, Pl};
use dockapp::{notify, App, Event, Image, Item, Waker};
use power::Profiles;
use std::sync::{Arc, Mutex};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Default, PartialEq)]
struct Batt {
    name: String,
    present: bool,
    charging: bool,
    discharging: bool,
    percent: i32,
    /// remaining and full in uWh or uAh, rate in uW or uA
    left: f64,
    full: f64,
    rate: f64,
}

fn read(dir: &Path) -> (Vec<Batt>, bool) {
    let (mut b, mut mains, mut online) = (vec![], false, false);
    let mut dirs: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    dirs.sort();
    for d in dirs {
        let s = |f: &str| fs::read_to_string(d.join(f)).map(|s| s.trim().to_string()).unwrap_or_default();
        let n = |a: &str, b: &str| s(a).parse::<f64>().or_else(|_| s(b).parse()).unwrap_or(0.0).abs();
        match s("type").as_str() {
            "Mains" | "USB" => {
                mains = true;
                online |= s("online") == "1";
            }
            // "Device" marks batteries of mice and headsets.
            "Battery" if s("scope") != "Device" => {
                let (left, full) = (n("energy_now", "charge_now"), n("energy_full", "charge_full"));
                let st = s("status");
                b.push(Batt {
                    name: d.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    present: s("present") != "0",
                    charging: st == "Charging",
                    discharging: st == "Discharging",
                    percent: s("capacity").parse().unwrap_or(if full > 0.0 { (left * 100.0 / full) as i32 } else { 0 }).clamp(0, 100),
                    left,
                    full,
                    rate: n("power_now", "current_now"),
                });
            }
            _ => {}
        }
    }
    // Without a mains device the battery status has to tell.
    let ac = if mains { online } else { !b.iter().any(|b| b.discharging) };
    (b, ac)
}

struct Acpi {
    m: Image,
    batts: Vec<Batt>,
    ac: bool,
    sel: usize,
    crit: i32,
    scroll: bool,
    blink: bool,
    rates: VecDeque<f64>,
    began: Instant,
    /// when to look at the battery again, and how often
    next: Instant,
    every: Duration,
    msg: String,
    pos: i32,
    /// how far the text still has to run, in pixels
    run: i32,
    /// the text never rests, as in the original; the menu changes this
    always: bool,
    /// when it comes back after it ran out
    again: Instant,
    dir: PathBuf,
    /// percentage of the last warning since the computer was unplugged, None if there are to be none
    warned: Option<i32>,
    /// number of that message
    note: Arc<Mutex<u32>>,
    waker: Option<Waker>,
    /// answer for the menu a click asked for
    profiles: Arc<Mutex<Option<Option<Profiles>>>>,
    shown: Vec<String>,
}

/// First menu entry of the batteries
const BATT: i32 = 100;
/// Menu entry of the running text
const TEXT: i32 = 50;

/// What the menu changes is kept here, next to the settings of Window Maker.
fn settings() -> PathBuf {
    Prefs::path().with_file_name("wmacpi")
}
fn always() -> bool {
    read_user(&settings()).and_then(|p| Some(yes(p.get("ScrollText")?.str()?))).unwrap_or(true)
}

/// Is a warning due at this charge? `last` is the percentage of the one before, 101 for none yet.
fn due(now: i32, crit: i32, last: i32) -> bool {
    [crit, crit / 2].iter().any(|l| now <= *l && last > *l)
}

impl Acpi {
    fn sample(&mut self) {
        let ac = self.ac;
        (self.batts, self.ac) = read(&self.dir);
        self.sel = self.sel.min(self.batts.len().saturating_sub(1));
        if ac != self.ac {
            self.rates.clear();
        }
        self.warn();
        let r: f64 = self.batts.iter().filter(|b| b.charging || b.discharging).map(|b| b.rate).sum();
        if r > 0.0 {
            self.rates.push_back(r);
            if self.rates.len() > 50 {
                self.rates.pop_front();
            }
        }
    }
    /// All batteries together
    fn charge(&self) -> i32 {
        let (left, full) = self.batts.iter().filter(|b| b.present).fold((0.0, 0.0), |a, b| (a.0 + b.left, a.1 + b.full));
        if full > 0.0 {
            (left * 100.0 / full) as i32
        } else {
            self.batts.iter().map(|b| b.percent).max().unwrap_or(100)
        }
    }
    fn warn(&mut self) {
        let Some(last) = self.warned else { return };
        let id = self.note.clone();
        if self.ac || self.batts.is_empty() {
            if last <= 100 {
                self.warned = Some(101);
                std::thread::spawn(move || notify::close(std::mem::take(&mut *id.lock().unwrap())));
            }
            return;
        }
        let p = self.charge();
        if due(p, self.crit, last) {
            self.warned = Some(p);
            let t = match self.minutes() {
                0 => format!("{} {p} %.", tr("Der Akku hat noch", "The battery is down to")),
                m => format!(
                    "{} {p} %, {} {m} {}.",
                    tr("Der Akku hat noch", "The battery is down to"),
                    tr("das reicht für etwa", "which lasts for about"),
                    tr("Minuten", "minutes")
                ),
            };
            std::thread::spawn(move || {
                let mut id = id.lock().unwrap();
                *id = notify::notify("wmacpi", *id, "battery-caution", tr("Akku fast leer", "Battery low"), &t, true).unwrap_or(0);
            });
        }
    }
    fn minutes(&self) -> i32 {
        let r = self.rates.iter().sum::<f64>() / self.rates.len().max(1) as f64;
        if r <= 0.0 {
            return 0;
        }
        let todo: f64 = if self.batts.iter().any(|b| b.charging) {
            self.batts.iter().filter(|b| b.charging).map(|b| (b.full - b.left).max(0.0)).sum()
        } else if self.batts.iter().any(|b| b.discharging) {
            self.batts.iter().map(|b| b.left).sum()
        } else {
            0.0
        };
        (todo / r * 60.0) as i32
    }
    fn message(&self) -> &'static str {
        match self.batts.get(self.sel) {
            None => "no batteries",
            Some(b) if !b.present => "not present",
            Some(b) if b.charging => "battery charging",
            _ if self.ac => "on ac power",
            Some(b) if b.percent < self.crit => "critical low battery",
            Some(b) if b.percent < 25 => "low battery",
            _ => "on battery",
        }
    }
    fn draw_text(&mut self, o: &mut Image, forever: bool) {
        let msg = self.message();
        if self.msg != msg {
            self.msg = msg.into();
            // Twice through: once to read it, and back to its beginning.
            self.pos = -51;
            self.run = 2 * 51 + self.width();
        }
        let tw = self.width();
        if forever && self.run <= 0 && self.again <= Instant::now() {
            self.pos = -51;
            self.run = 51 + tw;
        }
        o.copy(&self.m, 66, 9, 52, 7, 6, 50);
        for (i, c) in self.msg.to_uppercase().bytes().enumerate() {
            let (sx, sy) = match c {
                b'A'..=b'Z' => ((c - b'A') as i32 * 6, 67),
                b'0'..=b'9' => ((c - b'0') as i32 * 6 + 66, 58),
                _ => continue,
            };
            let x = i as i32 * 6 - self.pos;
            // Clip the glyph to the 52 pixel wide text area.
            let (a, b) = (x.max(0), (x + 6).min(52));
            if a < b {
                o.copy(&self.m, sx + a - x, sy, b - a, 7, 6 + a, 50);
            }
        }
        if self.run > 0 {
            self.run -= 2;
            self.pos = match self.pos + 2 {
                _ if self.run <= 0 && forever => tw,
                _ if self.run <= 0 => 0,
                p if p >= tw => -51,
                p => p,
            };
            self.again = Instant::now() + Duration::from_secs(6);
        }
    }
    fn width(&self) -> i32 {
        self.msg.len() as i32 * 6
    }
    /// Lets the text run once more. It rests otherwise: each step makes the monitor draw a new picture.
    fn read_again(&mut self) -> bool {
        let start = self.scroll && self.run <= 0;
        if start {
            self.run = 51 + self.width();
        }
        start
    }
}

impl App for Acpi {
    fn tick(&mut self, o: &mut Image) -> Duration {
        if self.next <= Instant::now() {
            self.next = Instant::now() + self.every;
            self.sample();
        }
        let on = !self.blink || self.began.elapsed().as_millis() / 500 % 2 == 0;
        *o = self.m.crop(0, 0, 64, 64);
        let b = self.batts.get(self.sel).cloned();
        let crit = b.as_ref().is_some_and(|b| b.percent < self.crit);
        let charging = b.as_ref().is_some_and(|b| b.charging);
        let (pw, bt) = (self.ac && (!charging || on), !self.ac && (!crit || on));
        o.copy(&self.m, 67, if pw { 38 } else { 48 }, 12, 7, 6, 17);
        o.copy(&self.m, 82, if bt { 38 } else { 48 }, 12, 7, 20, 17);
        let mins = self.minutes();
        if mins <= 0 {
            o.copy(&self.m, 122, 14, 31, 11, 7, 32);
        } else {
            let (h, m) = if mins >= 6000 { (99, 59) } else { (mins / 60, mins % 60) };
            for (d, x) in [(h / 10, 7), (h % 10, 14), (m / 10, 25), (m % 10, 32)] {
                o.copy(&self.m, d * 7 + 1, 76, 6, 11, x, 32);
            }
            o.copy(&self.m, 71, 76, 3, 11, 21, 32);
        }
        match b {
            None => {
                o.copy(&self.m, 95, 47, 21, 9, 37, 16);
                o.copy(&self.m, 66, 18, 54, 8, 5, 5);
                o.copy(&self.m, 125, 40, 7, 11, 51, 32);
            }
            Some(b) => {
                let p = b.percent;
                if p < 100 {
                    o.copy(&self.m, 127, 28, 5, 7, 52, 17);
                    o.copy(&self.m, 95, 48, 8, 7, 37, 17);
                    if p >= 10 {
                        o.copy(&self.m, p / 10 * 6 + 67, 28, 5, 7, 40, 17);
                    }
                    o.copy(&self.m, p % 10 * 6 + 67, 28, 5, 7, 46, 17);
                } else {
                    o.copy(&self.m, 95, 37, 21, 9, 37, 16);
                }
                let bar = p * 54 / 100;
                o.copy(&self.m, 66, 0, bar, 8, 5, 5);
                o.copy(&self.m, 66 + bar, 18, 54 - bar, 8, 5 + bar, 5);
                o.copy(&self.m, (self.sel as i32 + 1) * 7, 76, 7, 11, 50, 32);
            }
        }
        // An almost empty battery is worth the power.
        let forever = self.always || (crit && !self.ac);
        if self.scroll {
            self.draw_text(o, forever);
        }
        let blinks = self.blink && (charging || (crit && !self.ac));
        let wait = match () {
            _ if self.scroll && self.run > 0 => 100,
            _ if blinks => 500 - self.began.elapsed().as_millis() as u64 % 500,
            _ => 60_000,
        };
        let back = if self.scroll && forever && self.run <= 0 { self.again.saturating_duration_since(Instant::now()) } else { Duration::MAX };
        Duration::from_millis(wait).min(back).min(self.next.saturating_duration_since(Instant::now()))
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            // Asking may take a moment if the service has to start first.
            Event::Release(1 | 3, ..) => {
                let (p, w) = (self.profiles.clone(), self.waker.clone());
                std::thread::spawn(move || {
                    *p.lock().unwrap() = Some(power::get());
                    w.iter().for_each(Waker::wake);
                });
                false
            }
            Event::Motion(..) => self.read_again(),
            Event::Release(..) => {
                self.sel = (self.sel + 1) % self.batts.len().max(1);
                true
            }
            _ => false,
        }
    }
    fn start(&mut self, w: Waker) {
        self.waker = Some(w);
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        let p = self.profiles.lock().unwrap().take()?;
        let item = |id: i32, text: String, on: bool| Item { id, text, enabled: true, mark: Some(if on { 'o' } else { ' ' }), sub: vec![] };
        let mut v = vec![];
        match &p {
            Some(p) => v.extend(p.all.iter().enumerate().map(|(i, n)| {
                let t = match n.as_str() {
                    "power-saver" => tr("Strom sparen", "Save power"),
                    "balanced" => tr("Ausgeglichen", "Balanced"),
                    "performance" => tr("Volle Leistung", "Full performance"),
                    n => n,
                };
                item(i as i32, t.into(), *n == p.active)
            })),
            None => v.push(Item { id: -1, text: tr("power-profiles-daemon läuft nicht", "power-profiles-daemon is not running").into(), ..Default::default() }),
        }
        self.shown = p.unwrap_or_default().all;
        if self.batts.len() > 1 {
            v.extend(
                self.batts.iter().enumerate().map(|(i, b)| item(BATT + i as i32, format!("{} {}: {} %", tr("Anzeigen:", "Show:"), b.name, b.percent), i == self.sel)),
            );
        }
        if self.scroll {
            v.push(Item {
                id: TEXT,
                text: tr("Laufschrift dauernd", "Text always runs").into(),
                enabled: true,
                mark: Some(if self.always { 'x' } else { ' ' }),
                sub: vec![],
            });
        }
        Some((tr("Energie", "Power").into(), v))
    }
    fn chosen(&mut self, id: Option<i32>) {
        match id {
            Some(i) if i >= BATT => self.sel = (i - BATT) as usize,
            Some(TEXT) => {
                self.always = !self.always;
                if self.run <= 0 {
                    self.pos = 0;
                    self.again = Instant::now();
                }
                let pl = Pl::Dict(vec![("ScrollText".into(), Pl::s(if self.always { "YES" } else { "NO" }))]);
                if let Err(e) = write_atomic(&settings(), &pl.write()) {
                    eprintln!("wmacpi: {e}");
                }
                self.waker.iter().for_each(Waker::wake);
            }
            Some(i) => {
                if let Some(n) = self.shown.get(i as usize).cloned() {
                    std::thread::spawn(move || {
                        if let Err(e) = power::set(&n) {
                            notify::notify("wmacpi", 0, "dialog-error", tr("Energieprofil nicht geändert", "Power profile not changed"), &e.to_string(), false);
                        }
                    });
                }
            }
            None => {}
        }
    }
}

fn main() {
    let usage = "wmacpi [-r] [-n] [-x] [-c percent] [-m battery] [-s samples per minute] [-q] [--sysfs directory]\n  a click with the left or right button opens the power profiles, the middle button shows the next battery\n  -c  charge of the first warning, 10 by default; the second comes at half of it\n  -q  no warnings\n  -r  no scrolling message\n  -n  no blinking\n  -x  print the status and exit";
    let (mut scroll, mut blink, mut cli, mut crit, mut sel, mut rate) = (true, true, false, 10, 0usize, 20u32);
    let (mut quiet, mut dir) = (false, PathBuf::from("/sys/class/power_supply"));
    for (k, v) in dockapp::args(usage, &["-r", "-n", "-x", "-q"], &["-c", "-m", "-s", "--sysfs"]) {
        match k.as_str() {
            "-r" => scroll = false,
            "-n" => blink = false,
            "-x" => cli = true,
            "-q" => quiet = true,
            "--sysfs" => dir = v.into(),
            "-c" => crit = v.parse().unwrap_or(10),
            "-m" => sel = v.parse().unwrap_or(0),
            _ => rate = v.parse().unwrap_or(20).clamp(1, 600),
        }
    }
    let m = Image::from_xpm(include_str!("../data/master.xpm")).expect("built-in pixmap");
    let mut a = Acpi {
        m,
        batts: vec![],
        ac: false,
        sel,
        crit,
        scroll,
        blink,
        rates: VecDeque::new(),
        began: Instant::now(),
        next: Instant::now(),
        every: Duration::from_secs(60) / rate,
        msg: String::new(),
        pos: 0,
        run: 0,
        always: always(),
        again: Instant::now(),
        dir,
        warned: (!quiet && !cli).then_some(101),
        note: Arc::default(),
        waker: None,
        profiles: Arc::default(),
        shown: vec![],
    };
    if cli {
        a.sample();
        print!("{}", if a.ac { "On AC Power" } else { "On Battery" });
        for b in &a.batts {
            print!("; {}{} {}%", b.name, if b.charging { " charging," } else { "" }, b.percent);
        }
        let t = a.minutes();
        println!("{}", if t > 0 { format!("; {}:{:02} remaining", t / 60, t % 60) } else { String::new() });
        return;
    }
    dockapp::main("wmacpi", a);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_fake_battery() {
        let d = std::env::temp_dir().join(format!("wmacpi-test-{}", std::process::id()));
        for (f, v) in [
            ("AC/type", "Mains"),
            ("AC/online", "0"),
            ("BAT0/type", "Battery"),
            ("BAT0/status", "Discharging"),
            ("BAT0/capacity", "42"),
            ("BAT0/energy_now", "20000000"),
            ("BAT0/energy_full", "48000000"),
            ("BAT0/power_now", "10000000"),
            ("mouse/type", "Battery"),
            ("mouse/scope", "Device"),
        ] {
            let p = d.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, format!("{v}\n")).unwrap();
        }
        let (b, ac) = read(&d);
        fs::remove_dir_all(&d).unwrap();
        assert!(!ac);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].percent, 42);
        let mut a = Acpi {
            m: Image::from_xpm(include_str!("../data/master.xpm")).unwrap(),
            batts: b,
            ac,
            sel: 0,
            crit: 10,
            scroll: true,
            blink: true,
            rates: [1e7].into(),
            began: Instant::now(),
            next: Instant::now() + Duration::from_secs(60),
            every: Duration::from_secs(60),
            msg: String::new(),
            pos: 0,
            run: 0,
            always: true,
            again: Instant::now(),
            dir: d,
            warned: None,
            note: Arc::default(),
            waker: None,
            profiles: Arc::default(),
            shown: vec![],
        };
        assert_eq!(a.charge(), 41);
        assert_eq!(a.minutes(), 120);
        let mut o = Image::new(64, 64, 0);
        a.tick(&mut o);
        assert_eq!(a.msg, "on battery");
        // Always running: it leaves, and comes back after a while.
        while a.run > 0 {
            a.tick(&mut o);
        }
        assert_eq!(a.pos, 60);
        a.again = Instant::now();
        a.tick(&mut o);
        assert!(a.run > 0 && a.pos < 0);
        (a.always, a.msg) = (false, String::new());
        a.tick(&mut o);
        // The text comes to rest at its beginning, and starts again for a pointer.
        let steps = (1..500).find(|_| {
            a.tick(&mut o);
            a.run <= 0
        });
        assert_eq!((steps, a.pos), (Some(80), 0));
        assert!(a.tick(&mut o) > Duration::from_secs(1));
        assert!(a.event(Event::Motion(1, 1)) && !a.event(Event::Motion(2, 2)));
        assert!(a.tick(&mut o) <= Duration::from_millis(100));
    }
    #[test]
    fn two_warnings() {
        let mut last = 101;
        let at: Vec<i32> = (0..=100)
            .rev()
            .filter(|p| {
                due(*p, 10, last) && {
                    last = *p;
                    true
                }
            })
            .collect();
        assert_eq!(at, [10, 5]);
        assert!(due(3, 10, 101) && !due(2, 10, 3));
    }
}
