//! wmram: how much memory is in use. A memory module whose eight chips fill with light one after the other.
use dockapp::wmcommon::text::Font;
use dockapp::{gigabytes, App, Event, Image};
use std::path::PathBuf;
use std::time::Duration;

/// The board: x, y, width, height without the contacts
const BOARD: (i32, i32, i32, i32) = (3, 5, 58, 34);
const CHIP: (i32, i32) = (10, 12);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Mem {
    /// in KiB; what programs could still get counts as free, the file cache included
    used: u64,
    total: u64,
}

fn parse(s: &str) -> Option<Mem> {
    let get = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(':')?.split_whitespace().next()?.parse::<u64>().ok());
    let total = get("MemTotal").filter(|t| *t > 0)?;
    Some(Mem { used: total.saturating_sub(get("MemAvailable")?), total })
}

/// Rows of light in each chip, the first chip fills first.
fn fill(m: Mem, chips: i32, rows: i32) -> Vec<i32> {
    let n = (m.used as f64 / m.total as f64 * (chips * rows) as f64).round() as i32;
    (0..chips).map(|i| (n - i * rows).clamp(0, rows)).collect()
}

fn percent(m: Mem) -> u64 {
    (m.used * 100 + m.total / 2) / m.total
}

/// Light and its upper edge: calm while there is room, then a warning.
fn light(p: u64) -> (u32, u32) {
    match p {
        0..=74 => (0xff35c8e8, 0xffc4f6ff),
        75..=89 => (0xfff0a020, 0xffffe6a0),
        _ => (0xffe83a2c, 0xffffb8a8),
    }
}

struct Ram {
    file: PathBuf,
    percent: bool,
    font: Font,
}

impl Ram {
    fn module(&self, o: &mut Image, m: Option<Mem>) {
        let (x, y, w, h) = BOARD;
        o.fill(x, y, w, h, 0xff146b3c);
        o.fill(x, y, w, 1, 0xff4fb27c);
        o.fill(x, y, 1, h, 0xff3a9a68);
        o.fill(x + w - 1, y, 1, h, 0xff0a3d21);
        // The notches at the sides, where the socket holds it
        for nx in [x, x + w - 2] {
            o.fill(nx, y + 14, 2, 5, 0);
        }
        // Contacts with the gap that keeps it from being put in the wrong way round
        for i in 0..w / 2 {
            let cx = x + 1 + i * 2;
            if !(33..36).contains(&(cx - x)) {
                o.fill(cx, y + h, 1, 4, 0xffe8c050);
                o.put(cx, y + h + 3, 0xff8a6a1c);
            }
            if i > 0 && i < w / 2 - 1 && i % 3 != 0 {
                o.put(cx, y + h - 2, 0xff2f8f5c);
            }
        }
        let (cw, ch) = CHIP;
        let (glow, edge) = light(m.map_or(0, percent));
        let lit = m.map_or(vec![0; 8], |m| fill(m, 8, ch - 2));
        for (i, n) in lit.into_iter().enumerate() {
            let (cx, cy) = (x + 4 + (i as i32 % 4) * (cw + 3) + i32::from(i % 4 > 1), y + 3 + (i as i32 / 4) * (ch + 3));
            // Legs, then the black case
            for l in (1..ch).step_by(2) {
                o.put(cx - 1, cy + l, 0xffb8c4bc);
                o.put(cx + cw, cy + l, 0xff7c8a82);
            }
            o.fill(cx, cy, cw, ch, 0xff15171a);
            o.fill(cx, cy, cw, 1, 0xff454a50);
            if n > 0 {
                let top = cy + ch - 1 - n;
                o.fill(cx + 1, top, cw - 2, n, glow);
                o.fill(cx + 1, top, cw - 2, 1, edge);
            }
        }
    }
}

impl App for Ram {
    fn tick(&mut self, o: &mut Image) -> Duration {
        let m = std::fs::read_to_string(&self.file).ok().and_then(|s| parse(&s));
        *o = Image::new(64, 64, 0);
        self.module(o, m);
        let t = m.map_or("- -".into(), |m| if self.percent { format!("{} %", percent(m)) } else { gigabytes(m.used * 1024) });
        dockapp::paint::caption(o, &self.font, &t);
        Duration::from_secs(2)
    }
    fn event(&mut self, e: Event) -> bool {
        let click = matches!(e, Event::Press(1, ..));
        self.percent ^= click;
        click
    }
}

fn main() {
    let usage = "wmram [-p] [--meminfo file]\n  -p  percent instead of GB, as after a click";
    let mut r = Ram { file: "/proc/meminfo".into(), percent: false, font: Font::parse("Sans:bold:pixelsize=12") };
    for (k, v) in dockapp::args(usage, &["-p"], &["--meminfo"]) {
        match k.as_str() {
            "-p" => r.percent = true,
            _ => r.file = v.into(),
        }
    }
    dockapp::main("wmram", r);
}

#[test]
fn numbers() {
    let m = parse("MemTotal:       1000 kB\nMemFree:  10 kB\nMemAvailable:    250 kB\n").unwrap();
    assert_eq!((m, percent(m)), (Mem { used: 750, total: 1000 }, 75));
    assert_eq!(fill(m, 8, 10), [10, 10, 10, 10, 10, 10, 0, 0]);
    assert_eq!(fill(Mem { used: 0, total: 5 }, 8, 10), [0; 8]);
    assert_eq!(parse("MemTotal: 0 kB\nMemAvailable: 0 kB"), None);
}
