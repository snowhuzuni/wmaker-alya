//! wmgpu: load, memory and temperature of the graphics card, as the kernel reports them for amdgpu.
//! The fan turns with the load and rests while there is little to do.
use dockapp::paint::{caption, fade, paint};
use dockapp::wmcommon::{text::Font, tr};
use dockapp::{gigabytes, App, Event, Image, Item, Settings};
use std::f64::consts::TAU;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Gpu {
    load: u64,
    used: u64,
    total: u64,
    temp: Option<i32>,
}

fn num(p: PathBuf) -> Option<u64> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

/// The card with the most memory: next to a real one, the graphics inside the processor does not matter.
fn find(drm: &Path) -> Option<PathBuf> {
    let cards = std::fs::read_dir(drm).ok()?.flatten().map(|e| e.path().join("device"));
    cards.filter(|d| d.join("gpu_busy_percent").exists()).max_by_key(|d| num(d.join("mem_info_vram_total")))
}

fn read(d: &Path) -> Option<Gpu> {
    let asleep = std::fs::read_to_string(d.join("power/runtime_status")).is_ok_and(|s| s.trim() == "suspended");
    if asleep {
        // Asking would wake it up.
        return None;
    }
    let mem = |k: &str| (num(d.join(format!("mem_info_{k}_used"))).unwrap_or(0), num(d.join(format!("mem_info_{k}_total"))).unwrap_or(0));
    let (mut used, mut total) = mem("vram");
    if total < 2 << 30 {
        // Graphics inside the processor: its own part is tiny, the rest comes out of the main memory.
        let (u, t) = mem("gtt");
        (used, total) = (used + u, total + t);
    }
    let hwmon = std::fs::read_dir(d.join("hwmon")).into_iter().flatten().flatten();
    let temp = hwmon.filter_map(|e| num(e.path().join("temp1_input"))).next().map(|t| (t / 1000) as i32);
    Some(Gpu { load: num(d.join("gpu_busy_percent"))?.min(100), used, total, temp })
}

fn heat(t: i32) -> u32 {
    match t {
        ..=74 => 0xff3ddc97,
        75..=89 => 0xfff0a020,
        _ => 0xffff4438,
    }
}

struct Card {
    drm: PathBuf,
    dev: Option<PathBuf>,
    now: Option<Gpu>,
    /// when to read the values again
    next: Instant,
    last: Instant,
    turns: bool,
    angle: f64,
    show: u8,
    ask: bool,
    set: Settings,
    font: Font,
    small: Font,
}

impl Card {
    fn draw(&self, o: &mut Image) {
        let g = self.now.unwrap_or_default();
        let on = self.now.is_some();
        paint(o, |p| {
            for i in 0..14 {
                let gap = if i > 3 { 2.0 } else { 0.0 };
                p.slab((12.0 + i as f64 * 2.0 + gap, 42.0, 1.2, 5.0), 0.0, 0xffe8c050, 0xff9a7420);
            }
            p.slab((1.5, 4.0, 2.5, 42.0), 0.8, 0xffe4e8ec, 0xff8a929a);
            let body = (3.5, 5.0, 57.5, 38.0);
            p.slab(body, 4.0, 0xff4a505c, 0xff181a20);
            p.rim(body, 4.0, 1.0, 0x50ffffff);
            // Slanted edges of the cover, and its strip of light
            p.poly(&[(38.0, 6.0), (41.0, 6.0), (45.0, 42.0), (42.0, 42.0)], 0x28ffffff);
            let c = (23.0, 24.0);
            p.disc(c.0, c.1, 17.0, 0xff0b0c10);
            p.arc(c.0, c.1, 15.6, 0.0, TAU, 2.2, 0xff262b34);
            if on {
                p.gauge(c.0, c.1, 15.6, 3.6, g.load as f64 / 100.0, 0x5035c8e8);
                p.gauge(c.0, c.1, 15.6, 2.2, g.load as f64 / 100.0, 0xff45d8f8);
            }
            for i in 0..9 {
                let a = self.angle + i as f64 * TAU / 9.0;
                p.blade(c, 4.0, 13.4, a, 0.46, if i % 3 == 0 { 0xff9aa4b2 } else { 0xff7d8694 });
            }
            p.disc(c.0, c.1, 4.8, 0xff2a2f38);
            p.disc(c.0, c.1, 2.2, if on { 0xff45d8f8 } else { 0xff4a505c });
            let bar = |x: f64, v: f64, c: u32| {
                for i in 0..7 {
                    let lit = on && v * 7.0 > i as f64 + 0.25;
                    let b = (x, 36.5 - i as f64 * 3.6, 5.5, 2.6);
                    p.slab(b, 0.6, if lit { c } else { 0xff2c313b }, if lit { fade(c, 0.8) } else { 0xff23272f });
                }
            };
            bar(46.5, g.used as f64 / g.total.max(1) as f64, 0xffc77dff);
            let t = g.temp.unwrap_or(0);
            bar(53.5, (t - 20) as f64 / 80.0, heat(t));
        });
        self.small.draw(o, 47, 6, "M", 0xffc9a8e8);
        self.small.draw(o, 54, 6, "T", 0xffa8dcc4);
    }
    fn text(&self) -> String {
        match (self.now, self.show) {
            (None, _) => "- -".into(),
            (Some(g), 0) => format!("{} %", g.load),
            (Some(g), 1) => g.temp.map_or("- -".into(), |t| format!("{t} °C")),
            (Some(g), _) => gigabytes(g.used),
        }
    }
}

impl App for Card {
    fn tick(&mut self, o: &mut Image) -> Duration {
        let t = Instant::now();
        if self.next <= t {
            self.next = t + Duration::from_secs(2);
            if !self.dev.as_ref().is_some_and(|d| d.exists()) {
                self.dev = find(&self.drm);
            }
            self.now = self.dev.as_deref().and_then(read);
            // Not at the same load on and off, or it would stutter around that value.
            let load = self.now.map_or(0, |g| g.load);
            self.turns = load >= if self.turns { 5 } else { 10 };
        }
        let runs = self.turns && self.set.motion;
        if runs {
            // At most 0.3 rad per picture: beyond half the distance of two blades it would seem to turn back.
            let load = self.now.map_or(0, |g| g.load) as f64 / 100.0;
            self.angle = (self.angle + (1.0 + 2.6 * load) * (t - self.last).as_secs_f64().min(0.085)) % TAU;
        }
        self.last = t;
        *o = Image::new(64, 64, 0);
        self.draw(o);
        caption(o, &self.font, &self.text());
        let wait = self.next.saturating_duration_since(Instant::now());
        if runs { wait.min(Duration::from_millis(80)) } else { wait }
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(1, ..) => {
                self.show = (self.show + 1) % 3;
                self.set.set("Show", &self.show.to_string());
                true
            }
            Event::Release(3, ..) => {
                self.ask = true;
                true
            }
            _ => false,
        }
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        std::mem::take(&mut self.ask).then(|| {
            let item = |i: u8, t: &str| Item { id: i as i32, text: t.into(), enabled: true, mark: Some(if self.show == i { 'o' } else { ' ' }), sub: vec![] };
            let v = vec![item(0, tr("Auslastung", "Load")), item(1, tr("Temperatur", "Temperature")), item(2, tr("Grafikspeicher", "Graphics memory")), self.set.item()];
            (tr("Grafikkarte", "Graphics card").into(), v)
        })
    }
    fn chosen(&mut self, id: Option<i32>) {
        if let (false, Some(i)) = (self.set.chosen(id), id) {
            self.show = i as u8;
            self.set.set("Show", &self.show.to_string());
        }
        self.next = Instant::now();
    }
}

fn main() {
    let usage = "wmgpu [--sysfs directory]\n  a click shows load, temperature or memory in turn, the right button opens the menu";
    let mut drm = PathBuf::from("/sys/class/drm");
    for (_, v) in dockapp::args(usage, &[], &["--sysfs"]) {
        drm = v.into();
    }
    let set = Settings::load("wmgpu");
    let t = Instant::now();
    let font = |s| Font::parse(s);
    let show = set.text("Show").parse::<u8>().unwrap_or(0).min(2);
    let c = Card { drm, dev: None, now: None, next: t, last: t, turns: false, angle: 0.3, show, ask: false, set, font: font("Sans:bold:pixelsize=12"), small: font("Sans:bold:pixelsize=6") };
    dockapp::main("wmgpu", c);
}

#[test]
fn cards() {
    let d = std::env::temp_dir().join(format!("wmgpu-test-{}", std::process::id()));
    let put = |f: &str, v: &str| {
        let p = d.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, v).unwrap();
    };
    assert_eq!(find(&d), None);
    for (c, total) in [("card0", 512u64 << 20), ("card1", 16 << 30)] {
        put(&format!("{c}/device/gpu_busy_percent"), "37\n");
        put(&format!("{c}/device/mem_info_vram_total"), &total.to_string());
        put(&format!("{c}/device/mem_info_vram_used"), "1000");
        put(&format!("{c}/device/mem_info_gtt_total"), "5000");
        put(&format!("{c}/device/mem_info_gtt_used"), "70");
    }
    put("card1/device/hwmon/hwmon5/temp1_input", "51000\n");
    let big = find(&d).unwrap();
    assert!(big.starts_with(d.join("card1")));
    assert_eq!(read(&big), Some(Gpu { load: 37, used: 1000, total: 16 << 30, temp: Some(51) }));
    assert_eq!(read(&d.join("card0/device")), Some(Gpu { load: 37, used: 1070, total: (512 << 20) + 5000, temp: None }));
    put("card1/device/power/runtime_status", "suspended\n");
    assert_eq!(read(&big), None);
    std::fs::remove_dir_all(&d).unwrap();
}
