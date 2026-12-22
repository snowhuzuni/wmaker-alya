//! wmbright: how bright the screen of a laptop is. The wheel, or a click into the bar, changes it.
use dockapp::wmcommon::text::Font;
use dockapp::wmcommon::texture::{bevel, Relief};
use dockapp::{App, Event, Image};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LIT: u32 = 0xffffe060;
const DIM: u32 = 0xff2c260c;
/// The bar: x, y, number of segments
const BAR: (i32, i32, i32) = (8, 39, 12);

struct Bright {
    dir: PathBuf,
    drag: bool,
    /// shown until the hardware has followed
    mine: Option<(i32, Instant)>,
    font: Font,
}

fn num(p: PathBuf) -> Option<f64> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

/// With two graphics cards there may be two; the one of the firmware is the last choice.
fn lamp(dir: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v.sort_by_key(|p| std::fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim() == "firmware"));
    v.into_iter().next()
}

fn read(dir: &Path) -> Option<i32> {
    let l = lamp(dir)?;
    Some((num(l.join("brightness"))? * 100.0 / num(l.join("max_brightness"))?.max(1.0)).round() as i32)
}

fn write(dir: &Path, p: i32) -> Result<(), String> {
    let l = lamp(dir).ok_or("no backlight")?;
    let v = (num(l.join("max_brightness")).unwrap_or(1.0) * p as f64 / 100.0).round().max(1.0) as u32;
    if std::fs::write(l.join("brightness"), v.to_string()).is_ok() {
        return Ok(());
    }
    // Only root may write there. logind (or elogind) does it for the session in front.
    let set = || -> zbus::Result<()> {
        let c = zbus::blocking::Connection::system()?;
        let s = zbus::blocking::Proxy::new(&c, "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session")?;
        s.call("SetBrightness", &("backlight", l.file_name().unwrap_or_default().to_string_lossy().as_ref(), v))
    };
    set().map_err(|e| e.to_string())
}

impl Bright {
    fn now(&self) -> Option<i32> {
        self.mine.filter(|m| m.1.elapsed() < Duration::from_millis(500)).map(|m| m.0).or_else(|| read(&self.dir))
    }
    fn set(&mut self, p: i32) {
        // Never completely dark: the way back could not be seen.
        let p = p.clamp(1, 100);
        if self.now().is_none_or(|n| n == p) {
            return;
        }
        match write(&self.dir, p) {
            Ok(()) => self.mine = Some((p, Instant::now())),
            Err(e) => eprintln!("wmbright: {e}"),
        }
    }
    fn at(&mut self, x: i32) {
        self.set(((x - BAR.0) * 100 / (BAR.2 * 4 - 1)).clamp(1, 100));
    }
}

impl App for Bright {
    fn tick(&mut self, o: &mut Image) -> Duration {
        *o = Image::new(64, 64, 0);
        let mut p = Image::new(56, 56, 0xff080703);
        bevel(&mut p, Relief::Sunken);
        o.draw(&p, 4, 4);
        let v = self.now();
        // The sun grows with the light.
        let c = if v.is_some() { LIT } else { DIM };
        let rays = v.map_or(0, |v| 1 + v / 34);
        for y in -4i32..=4 {
            for x in -4i32..=4 {
                if x * x + y * y <= 17 {
                    o.put(20 + x, 21 + y, c);
                }
            }
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            for i in 0..rays {
                let d = if dx != 0 && dy != 0 { 5 + i } else { 7 + i };
                o.put(20 + dx * d, 21 + dy * d, c);
            }
        }
        let t = v.map_or("- -".to_string(), |v| v.to_string());
        self.font.draw(o, 57 - self.font.width(&t), 21 - self.font.height / 2, &t, c);
        let lit = v.map_or(0, |v| (v * BAR.2 + 50) / 100).max(i32::from(v.is_some()));
        for i in 0..BAR.2 {
            o.fill(BAR.0 + i * 4, BAR.1, 3, 14, if i < lit { LIT } else { DIM });
        }
        // Keys and other programs change it too, and nobody tells.
        Duration::from_millis(if v.is_some() { 500 } else { 10_000 })
    }
    fn grip(&self, _: i32, y: i32) -> bool {
        y >= BAR.1 - 4
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(1, x, y) if y >= BAR.1 - 4 => {
                self.drag = true;
                self.at(x);
            }
            Event::Motion(x, _) if self.drag => self.at(x),
            Event::Release(1, ..) => self.drag = false,
            Event::Wheel(d, ..) => {
                if let Some(v) = self.now() {
                    self.set((v - d * 5 + 2).div_euclid(5) * 5);
                }
            }
            _ => return false,
        }
        true
    }
}

fn main() {
    let usage = "wmbright [--sysfs dir]\n  wheel, or a click into the bar: brightness of the laptop's screen";
    let mut dir = PathBuf::from("/sys/class/backlight");
    for (_, v) in dockapp::args(usage, &[], &["--sysfs"]) {
        dir = v.into();
    }
    if lamp(&dir).is_none() {
        eprintln!("wmbright: no backlight in {}", dir.display());
    }
    dockapp::main("wmbright", Bright { dir, drag: false, mine: None, font: Font::parse("Sans:pixelsize=13:weight=200") });
}
