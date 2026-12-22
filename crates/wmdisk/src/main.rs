//! wmdisk: free space and activity of a drive, drawn as an open hard disk. The rim of the platter shows
//! how full it is; the arm moves while something is read or written.
use dockapp::paint::{caption, fade, paint};
use dockapp::wmcommon::{text::Font, tr};
use dockapp::{gigabytes, App, Event, Image, Item, Settings};
use std::f64::consts::TAU;
use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
struct Drive {
    /// where it is mounted
    at: String,
    /// its name in /proc/diskstats
    dev: String,
}

/// Bytes: free for the user, used, and both together
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Space {
    free: u64,
    used: u64,
}

fn unescape(s: &str) -> String {
    [("\\040", " "), ("\\011", "\t"), ("\\012", "\n"), ("\\134", "\\")].iter().fold(s.into(), |s: String, (a, b)| s.replace(a, b))
}

/// Mounted drives, each once. Network drives are left out: asking one that does not answer takes forever.
fn drives(mounts: &str, real: impl Fn(&str, &str) -> Option<String>) -> Vec<Drive> {
    let mut v: Vec<Drive> = vec![];
    for l in mounts.lines() {
        let mut f = l.split(' ');
        let (Some(dev), Some(at), Some(fs)) = (f.next(), f.next(), f.next()) else { continue };
        let at = unescape(at);
        let own = at.starts_with("/boot") || at.starts_with("/efi") || at.starts_with("/snap/") || matches!(fs, "squashfs" | "iso9660" | "erofs");
        if !dev.starts_with("/dev/") || own {
            continue;
        }
        let Some(dev) = real(&unescape(dev), &at) else { continue };
        match v.iter_mut().find(|d| d.dev == dev) {
            // Subvolumes share their space: the shortest path names it best.
            Some(d) if at.len() < d.at.len() => d.at = at,
            Some(_) => {}
            None => v.push(Drive { at, dev }),
        }
    }
    v.sort_by(|a, b| a.at.cmp(&b.at));
    v
}

/// Follows /dev/mapper and the like; /dev/root has no file, there the number of the device has to do.
fn real(dev: &str, at: &str, stats: &str) -> Option<String> {
    if let Ok(p) = std::fs::canonicalize(dev) {
        return Some(p.file_name()?.to_string_lossy().into());
    }
    let d = std::fs::metadata(at).ok()?.dev();
    let (a, b) = (libc::major(d).to_string(), libc::minor(d).to_string());
    stats.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).find(|f| f.len() > 2 && f[0] == a && f[1] == b).map(|f| f[2].into())
}

fn space(at: &str) -> Option<Space> {
    let p = std::ffi::CString::new(Path::new(at).as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(p.as_ptr(), &mut s) } != 0 || s.f_blocks == 0 {
        return None;
    }
    let b = s.f_frsize as u64;
    Some(Space { free: s.f_bavail as u64 * b, used: (s.f_blocks - s.f_bfree) as u64 * b })
}

/// Bytes read and written since the start
fn traffic(stats: &str, dev: &str) -> Option<u64> {
    let f: Vec<&str> = stats.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).find(|f| f.get(2) == Some(&dev))?;
    Some((f.get(5)?.parse::<u64>().ok()? + f.get(9)?.parse::<u64>().ok()?) * 512)
}

impl Space {
    /// Like df: what is kept for root is neither free nor used.
    fn part(&self) -> f64 {
        self.used as f64 / (self.used + self.free).max(1) as f64
    }
}

fn speed(b: u64) -> String {
    match b as f64 / 1e6 {
        m if m < 9.95 => format!("{m:.1} MB/s").replace('.', tr(",", ".")),
        m if m < 999.5 => format!("{m:.0} MB/s"),
        m => format!("{:.1} GB/s", m / 1000.0).replace('.', tr(",", ".")),
    }
}

/// Where the arm rests, next to the platter
const PARK: f64 = 19.5;
/// Less than this per second is the usual background noise.
const BUSY: u64 = 256 * 1024;

struct Disk {
    proc: PathBuf,
    all: Vec<Drive>,
    sel: usize,
    space: Option<Space>,
    count: Option<u64>,
    /// when `count` was read
    read: Instant,
    rate: u64,
    next: Instant,
    last: Instant,
    /// distance of the head from the middle, and where it wants to go
    head: f64,
    goal: f64,
    jump: Instant,
    angle: f64,
    seed: u32,
    show: u8,
    ask: bool,
    set: Settings,
    font: Font,
}

impl Disk {
    fn select(&mut self, i: usize) {
        self.sel = i % self.all.len().max(1);
        if let Some(d) = self.all.get(self.sel) {
            self.set.set("Drive", &d.at);
        }
        self.count = None;
        self.rate = 0;
    }
    fn sample(&mut self, t: Instant) {
        let file = |f: &str| std::fs::read_to_string(self.proc.join(f)).unwrap_or_default();
        let stats = file("diskstats");
        let at = self.all.get(self.sel).map_or(self.set.text("Drive"), |d| d.at.clone());
        let all = drives(&file("mounts"), |d, at| real(d, at, &stats));
        if all != self.all {
            self.all = all;
            let find = |p: &str| self.all.iter().position(|d| d.at == p);
            // The chosen one may come back later: a stick, for example.
            let sel = find(&self.set.text("Drive")).or_else(|| find(&at)).or_else(|| find("/")).unwrap_or(0);
            self.sel = sel;
            self.count = None;
        }
        let d = self.all.get(self.sel);
        self.space = d.and_then(|d| space(&d.at));
        let n = d.and_then(|d| traffic(&stats, &d.dev));
        let dt = (t - self.read).as_secs_f64();
        self.rate = match (self.count, n) {
            (Some(a), Some(b)) if dt > 0.2 => (b.saturating_sub(a) as f64 / dt) as u64,
            (Some(_), Some(_)) => return,
            _ => 0,
        };
        (self.count, self.read) = (n, t);
    }
    /// One step of the arm. Returns false once everything rests.
    fn step(&mut self, t: Instant) -> bool {
        let dt = (t - self.last).as_secs_f64().min(0.1);
        self.last = t;
        let busy = self.rate >= BUSY;
        if !self.set.motion {
            self.head = PARK;
            return false;
        }
        if !busy {
            self.goal = PARK;
        } else if self.jump <= t {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            self.goal = 7.0 + (self.seed >> 16) as f64 / 65536.0 * 7.0;
            self.jump = t + Duration::from_millis(160 + (self.seed >> 24) as u64);
        }
        self.head += (self.goal - self.head) * (dt * 14.0).min(1.0);
        if busy {
            self.angle = (self.angle + 5.0 * dt) % TAU;
        } else if (self.goal - self.head).abs() < 0.3 {
            self.head = PARK;
        }
        busy || self.head != PARK
    }
    fn draw(&self, o: &mut Image) {
        let part = self.space.map_or(0.0, |s| s.part());
        let glow = match part {
            p if p < 0.80 => 0xff45d8f8,
            p if p < 0.93 => 0xffffb030,
            _ => 0xffff4438,
        };
        paint(o, |p| {
            let case = (3.0, 3.0, 58.0, 42.0);
            p.slab(case, 4.0, 0xffd4d9df, 0xff858d97);
            p.rim(case, 4.0, 1.0, 0x90ffffff);
            p.slab((5.5, 5.5, 53.0, 37.0), 3.0, 0xff14171c, 0xff272c34);
            for (x, y) in [(56.0, 8.0), (8.0, 8.0), (8.0, 40.0), (56.0, 40.0)] {
                p.disc(x, y, 1.3, 0xff9aa2ac);
            }
            let c = (25.5, 24.0);
            p.disc(c.0, c.1, 17.5, 0xffa4acb6);
            // Light on the polished metal
            for (a, w, l) in [(0.5, 0.75, 0x58ffffff), (0.7, 0.35, 0x60ffffff), (2.0, 0.6, 0x24000000), (3.6, 0.75, 0x50ffffff), (3.8, 0.35, 0x58ffffff), (5.1, 0.6, 0x24000000)] {
                p.wedge(c.0, c.1, 17.0, a, a + w, l);
            }
            for r in [8.5, 11.0] {
                p.arc(c.0, c.1, r, 0.0, TAU, 0.5, 0x30000000);
            }
            p.arc(c.0, c.1, 15.7, 0.0, TAU, 3.0, 0xff20262e);
            if part > 0.0 {
                p.gauge(c.0, c.1, 15.7, 2.2, part, glow);
            }
            p.disc(c.0, c.1, 5.6, 0xff5c646e);
            p.disc(c.0, c.1, 4.8, 0xffc6ccd4);
            for i in 0..3 {
                let a = self.angle + i as f64 * TAU / 3.0;
                p.disc(c.0 + 3.0 * a.cos(), c.1 + 3.0 * a.sin(), 0.9, 0xff3a4048);
            }
            // The arm: its length and that of the base line are given, the head is to be `head` away from the middle.
            let pivot = (51.5, 35.0);
            let (dx, dy, l) = (c.0 - pivot.0, c.1 - pivot.1, 25.0);
            let base = f64::hypot(dx, dy);
            let turn = ((base * base + l * l - self.head * self.head) / (2.0 * base * l)).clamp(-1.0, 1.0).acos();
            let a = dy.atan2(dx) + turn;
            let at = |r: f64, side: f64| (pivot.0 + r * a.cos() - side * a.sin(), pivot.1 + r * a.sin() + side * a.cos());
            p.poly(&[at(-3.0, 4.4), at(l - 4.0, 1.5), at(l - 4.0, -0.7), at(-3.0, -2.6)], 0x50000000);
            p.poly(&[at(0.0, 3.2), at(l - 3.0, 0.9), at(l - 3.0, -0.9), at(0.0, -3.2)], 0xffeceff3);
            p.poly(&[at(l - 4.0, 1.5), at(l, 1.3), at(l, -1.3), at(l - 4.0, -1.5)], 0xff30353d);
            p.disc(pivot.0, pivot.1, 4.6, 0xffb4bbc4);
            p.disc(pivot.0, pivot.1, 2.0, 0xff4a5058);
            let on = self.rate >= BUSY;
            if on {
                p.disc(51.5, 12.0, 4.0, fade(0xff3dff8c, 0.3));
            }
            p.disc(51.5, 12.0, 2.0, if on { 0xff6dffac } else { 0xff24483a });
        });
    }
    fn text(&self) -> String {
        match (self.space, self.show) {
            (None, _) => "- -".into(),
            (Some(s), 0) => gigabytes(s.free),
            (Some(s), 1) => format!("{:.0} %", s.part() * 100.0),
            _ => speed(self.rate),
        }
    }
}

const SHOW: i32 = 5000;

impl App for Disk {
    fn tick(&mut self, o: &mut Image) -> Duration {
        let t = Instant::now();
        if self.next <= t {
            self.next = t + Duration::from_secs(1);
            self.sample(t);
        }
        let moves = self.step(t);
        *o = Image::new(64, 64, 0);
        self.draw(o);
        let s = self.text();
        caption(o, &self.font, &s);
        let wait = self.next.saturating_duration_since(Instant::now());
        if moves { wait.min(Duration::from_millis(70)) } else { wait }
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(1, ..) => {
                self.show = (self.show + 1) % 3;
                self.set.set("Show", &self.show.to_string());
            }
            Event::Press(2, ..) => {
                self.select(self.sel + 1);
                self.next = Instant::now();
            }
            Event::Release(3, ..) => self.ask = true,
            _ => return false,
        }
        true
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        if !std::mem::take(&mut self.ask) {
            return None;
        }
        let item = |id: i32, text: String, on: bool| Item { id, text, enabled: true, mark: Some(if on { 'o' } else { ' ' }), sub: vec![] };
        let free = |d: &Drive| space(&d.at).map_or("- -".into(), |s| gigabytes(s.free));
        let mut v: Vec<Item> = self.all.iter().enumerate().map(|(i, d)| item(i as i32, format!("{}: {} {}", d.at, free(d), tr("frei", "free")), i == self.sel)).collect();
        let show = [tr("Freier Platz", "Free space"), tr("Belegt in Prozent", "Used in percent"), tr("Geschwindigkeit", "Speed")];
        let show = show.iter().enumerate().map(|(i, t)| item(SHOW + i as i32, t.to_string(), self.show as usize == i)).collect();
        v.push(Item { id: -1, text: tr("Anzeigen", "Show").into(), enabled: true, mark: None, sub: show });
        v.push(self.set.item());
        Some((tr("Festplatte", "Drive").into(), v))
    }
    fn chosen(&mut self, id: Option<i32>) {
        match id {
            _ if self.set.chosen(id) => {}
            Some(i) if i >= SHOW => {
                self.show = (i - SHOW) as u8;
                self.set.set("Show", &self.show.to_string());
            }
            Some(i) if i >= 0 => self.select(i as usize),
            _ => return,
        }
        self.next = Instant::now();
    }
}

fn main() {
    let usage = "wmdisk [--proc directory]\n  a click shows free space, percentage or speed in turn, the middle button the next drive,\n  the right button opens the menu";
    let mut proc = PathBuf::from("/proc");
    for (_, v) in dockapp::args(usage, &[], &["--proc"]) {
        proc = v.into();
    }
    let set = Settings::load("wmdisk");
    let t = Instant::now();
    let show = set.text("Show").parse::<u8>().unwrap_or(0).min(2);
    let d = Disk {
        proc,
        all: vec![],
        sel: 0,
        space: None,
        count: None,
        read: t,
        rate: 0,
        next: t,
        last: t,
        head: PARK,
        goal: PARK,
        jump: t,
        angle: 0.4,
        seed: std::process::id(),
        show,
        ask: false,
        set,
        font: Font::parse("Sans:bold:pixelsize=12"),
    };
    dockapp::main("wmdisk", d);
}

#[test]
fn lists() {
    let m = "/dev/sda2 /home btrfs rw 0 0\nproc /proc proc rw 0 0\n/dev/sda2 / btrfs rw 0 0\n/dev/sda1 /boot vfat rw 0 0\nnas:/x /nas nfs rw 0 0\n/dev/sdb1 /run/media/Mein\\040Stick vfat rw 0 0\n/dev/loop3 /snap/x/1 squashfs ro 0 0\n";
    let v = drives(m, |d, _| Some(d.trim_start_matches("/dev/").into()));
    let d = |at: &str, dev: &str| Drive { at: at.into(), dev: dev.into() };
    assert_eq!(v, [d("/", "sda2"), d("/run/media/Mein Stick", "sdb1")]);
    let s = "   8       1 sda1 5 0 1 0 5 0 1 0 0 0 0\n   8       2 sda2 101770 18142 100 28910 270810 1598 20 96597 0 14894 126496\n";
    assert_eq!(traffic(s, "sda2"), Some(120 * 512));
    assert_eq!(traffic(s, "sda"), None);
    assert_eq!(Space { free: 25, used: 75 }.part(), 0.75);
}
