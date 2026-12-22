//! wmtemp: temperatures of processor, graphics card and drives on a digital dashboard as in a car of the eighties.
use dockapp::paint::{fade, paint, Pen};
use dockapp::wmcommon::{text::Font, tr};
use dockapp::{App, Event, Image, Item, Settings};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
struct Sensor {
    name: String,
    file: PathBuf,
    /// from here on orange, and red
    warn: i32,
    hot: i32,
}

/// What a driver measures. Mainboard chips are left out: they report sockets that are not connected.
fn kind(driver: &str) -> Option<(&'static str, i32, i32)> {
    Some(match driver {
        "k10temp" | "zenpower" | "coretemp" | "cpu_thermal" => ("CPU", 75, 90),
        "amdgpu" | "nouveau" | "radeon" => ("GPU", 75, 90),
        "nvme" => ("SSD", 60, 70),
        "drivetemp" => ("HDD", 50, 60),
        _ => return None,
    })
}

fn find(dir: &Path) -> Vec<Sensor> {
    let mut d: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    d.sort();
    let mut v: Vec<Sensor> = vec![];
    for p in d {
        let Some((n, warn, hot)) = std::fs::read_to_string(p.join("name")).ok().and_then(|s| kind(s.trim())) else { continue };
        let file = p.join("temp1_input");
        if file.exists() {
            let same = v.iter().filter(|s| s.name.starts_with(n)).count();
            v.push(Sensor { name: if same > 0 { format!("{n} {}", same + 1) } else { n.into() }, file, warn, hot });
        }
    }
    let order = |s: &Sensor| ["CPU", "GPU", "SSD", "HDD"].iter().position(|k| s.name.starts_with(k));
    v.sort_by_key(order);
    v
}

impl Sensor {
    fn read(&self) -> Option<i32> {
        let t: i32 = std::fs::read_to_string(&self.file).ok()?.trim().parse().ok()?;
        Some((t + 500) / 1000)
    }
    fn color(&self, t: f64) -> u32 {
        match t {
            t if t < self.warn as f64 => 0xff3df0e0,
            t if t < self.hot as f64 => 0xffffb030,
            _ => 0xffff4438,
        }
    }
}

/// Which of the seven segments a digit lights: top, upper right, lower right, bottom, lower left, upper left, middle
const SEG: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

fn digit(p: &Pen, x: f64, y: f64, w: f64, d: Option<usize>, c: u32) {
    let h = 21.0;
    // Leans to the right like the displays of that time
    let at = |px: f64, py: f64| (x + px + (h - py) * 0.1, y + py);
    let (m, g) = (h / 2.0, 1.5);
    let lines = [
        ((g, 0.0), (w - g, 0.0)),
        ((w, g), (w, m - g)),
        ((w, m + g), (w, h - g)),
        ((g, h), (w - g, h)),
        ((0.0, m + g), (0.0, h - g)),
        ((0.0, g), (0.0, m - g)),
        ((g, m), (w - g, m)),
    ];
    for (i, (a, b)) in lines.into_iter().enumerate() {
        let (a, b) = (at(a.0, a.1), at(b.0, b.1));
        if d.is_some_and(|d| SEG[d] >> i & 1 == 1) {
            p.line(a, b, 5.0, fade(c, 0.22));
            p.line(a, b, 2.6, c);
        } else {
            p.line(a, b, 2.4, 0xff14262a);
        }
    }
}

const BARS: i32 = 12;

struct Temp {
    dir: PathBuf,
    all: Vec<Sensor>,
    sel: usize,
    value: Option<i32>,
    /// what is drawn; follows the value
    shown: f64,
    next: Instant,
    last: Instant,
    began: Instant,
    ask: bool,
    set: Settings,
    font: Font,
}

impl Temp {
    fn select(&mut self, i: usize) {
        self.sel = i % self.all.len().max(1);
        if let Some(s) = self.all.get(self.sel) {
            self.set.set("Sensor", &s.name);
        }
        self.next = Instant::now();
    }
    fn sample(&mut self) {
        // Numbers of the sensors change when a drive comes or goes.
        if self.all.get(self.sel).and_then(Sensor::read).is_none() {
            self.all = find(&self.dir);
            let want = self.set.text("Sensor");
            self.sel = self.all.iter().position(|s| s.name == want).unwrap_or(0);
        }
        self.value = self.all.get(self.sel).and_then(Sensor::read);
    }
}

impl App for Temp {
    fn tick(&mut self, o: &mut Image) -> Duration {
        let t = Instant::now();
        if self.next <= t {
            self.next = t + Duration::from_secs(2);
            self.sample();
        }
        let goal = self.value.unwrap_or(0) as f64;
        let dt = (t - self.last).as_secs_f64().min(0.1);
        self.last = t;
        self.shown += (goal - self.shown) * (dt * 7.0).min(1.0);
        if !self.set.motion || (goal - self.shown).abs() < 0.4 {
            self.shown = goal;
        }
        let s = self.all.get(self.sel);
        let hot = self.value.zip(s).is_some_and(|(v, s)| v >= s.hot);
        let dim = hot && self.set.motion && self.began.elapsed().as_millis() / 500 % 2 == 1;
        let c = s.map_or(0, |s| s.color(self.shown));
        *o = Image::new(64, 64, 0);
        paint(o, |p| {
            let b = (2.0, 2.0, 60.0, 60.0);
            p.slab(b, 5.0, 0xff5a626c, 0xff22262c);
            p.slab((4.0, 4.0, 56.0, 56.0), 3.5, 0xff0c1a1e, 0xff04090b);
            let v = self.value.map(|_| self.shown.round().clamp(0.0, 199.0) as usize);
            let full = v.is_some_and(|v| v > 99);
            let (w, x) = (11.0, if full { 17.5 } else { 16.0 });
            if full {
                // Only a narrow one fits in front.
                for (a, b) in [((12.0, 18.5), (11.2, 26.0)), ((10.9, 29.0), (10.1, 36.5))] {
                    p.line(a, b, 5.0, fade(c, 0.22));
                    p.line(a, b, 2.6, c);
                }
            }
            digit(p, x, 17.0, w, v.map(|v| v / 10 % 10), c);
            digit(p, x + 17.0, 17.0, w, v.map(|v| v % 10), c);
            p.arc(if full { 55.5 } else { 53.5 }, 18.5, 1.7, 0.0, std::f64::consts::TAU, 1.2, c | 0xff000000);
            // The row of lights grows towards the dangerous end.
            for i in 0..BARS {
                let at = 20.0 + (i as f64 + 0.5) * 80.0 / BARS as f64;
                let h = 5.0 + (i * i) as f64 * 0.065;
                let r = (7.0 + i as f64 * 4.2, 57.0 - h, 3.2, h);
                let lit = v.is_some() && self.shown >= at;
                let c = s.map_or(0, |s| s.color(at));
                p.slab(r, 0.6, if lit { fade(c, if dim { 0.35 } else { 1.0 }) } else { fade(c, 0.13) }, if lit { fade(c, if dim { 0.25 } else { 0.75 }) } else { fade(c, 0.10) });
            }
            // Glass
            p.poly(&[(5.0, 5.0), (40.0, 5.0), (22.0, 59.0), (5.0, 59.0)], 0x0cffffff);
        });
        self.font.draw(o, 8, 5, s.map_or("- -", |s| &s.name), 0xff8fb8b8);
        let wait = self.next.saturating_duration_since(Instant::now());
        match () {
            _ if self.shown != goal => wait.min(Duration::from_millis(60)),
            _ if hot && self.set.motion => wait.min(Duration::from_millis(500 - self.began.elapsed().as_millis() as u64 % 500)),
            _ => wait,
        }
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(1, ..) => self.select(self.sel + 1),
            Event::Release(3, ..) => self.ask = true,
            _ => return false,
        }
        true
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        if !std::mem::take(&mut self.ask) {
            return None;
        }
        let row = |(i, s): (usize, &Sensor)| {
            let t = s.read().map_or("- -".into(), |t| format!("{t} °C"));
            Item { id: i as i32, text: format!("{}: {t}", s.name), enabled: true, mark: Some(if i == self.sel { 'o' } else { ' ' }), sub: vec![] }
        };
        let mut v: Vec<Item> = self.all.iter().enumerate().map(row).collect();
        if v.is_empty() {
            v.push(Item { id: -1, text: tr("Kein Fühler gefunden", "No sensor found").into(), ..Default::default() });
        }
        v.push(self.set.item());
        Some((tr("Temperatur", "Temperature").into(), v))
    }
    fn chosen(&mut self, id: Option<i32>) {
        match id {
            _ if self.set.chosen(id) => self.next = Instant::now(),
            Some(i) if i >= 0 => self.select(i as usize),
            _ => {}
        }
    }
}

fn main() {
    let usage = "wmtemp [--sysfs directory]\n  a click shows the next sensor, the right button opens the menu";
    let mut dir = PathBuf::from("/sys/class/hwmon");
    for (_, v) in dockapp::args(usage, &[], &["--sysfs"]) {
        dir = v.into();
    }
    let t = Instant::now();
    let font = Font::parse("Sans:bold:pixelsize=8");
    dockapp::main("wmtemp", Temp { dir, all: vec![], sel: 0, value: None, shown: 0.0, next: t, last: t, began: t, ask: false, set: Settings::load("wmtemp"), font });
}

#[test]
fn sensors() {
    let d = std::env::temp_dir().join(format!("wmtemp-test-{}", std::process::id()));
    for (h, n, t) in [("hwmon0", "nvme", "39850"), ("hwmon1", "nvme", "41000"), ("hwmon2", "k10temp", "38875"), ("hwmon3", "asus_wmi_sensors", "216000"), ("hwmon4", "amdgpu", "51000")] {
        std::fs::create_dir_all(d.join(h)).unwrap();
        std::fs::write(d.join(h).join("name"), format!("{n}\n")).unwrap();
        std::fs::write(d.join(h).join("temp1_input"), format!("{t}\n")).unwrap();
    }
    let v = find(&d);
    let r: Vec<_> = v.iter().map(|s| (s.name.as_str(), s.read())).collect();
    assert_eq!(r, [("CPU", Some(39)), ("GPU", Some(51)), ("SSD", Some(40)), ("SSD 2", Some(41))]);
    std::fs::remove_dir_all(&d).unwrap();
}
