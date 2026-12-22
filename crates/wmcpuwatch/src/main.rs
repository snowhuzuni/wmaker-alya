//! wmcpuwatch: load of every CPU. Rust/Wayland port of wmcpuwatch 0.2.
use dockapp::{App, Image};
use std::time::Duration;

#[derive(Default)]
struct Cpu {
    master: Image,
    mask: &'static str,
    /// (busy, idle) counters; the first entry is the sum of all CPUs
    last: Vec<(u64, u64)>,
    /// where the counters come from, /proc/stat
    file: String,
}

fn stat(s: &str) -> Vec<(u64, u64)> {
    s.lines()
        .filter(|l| l.starts_with("cpu"))
        .map(|l| {
            let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
            let g = |i: usize| v.get(i).copied().unwrap_or(0);
            (g(0) + g(1) + g(2), g(3))
        })
        .collect()
}

fn width(busy: u64, idle: u64, len: i32) -> i32 {
    if busy == 0 {
        return 0;
    }
    ((busy * len as u64 / (busy + idle)) as i32).clamp(2, len)
}

/// Rows for the CPUs, below one another: y, height and which CPUs. Together they fill the display to its lower edge;
/// with more CPUs than lines neighbours share one.
fn rows(n: usize) -> Vec<(i32, i32, std::ops::Range<usize>)> {
    let r = n.min(39);
    let all = (r * 9).min(39);
    (0..r)
        .map(|i| {
            let y = i * all / r;
            (y as i32, ((i + 1) * all / r - y) as i32, i * n / r..(i + 1) * n / r)
        })
        .collect()
}

impl App for Cpu {
    fn tick(&mut self, o: &mut Image) -> Duration {
        let m = &self.master;
        let now = stat(&std::fs::read_to_string(&self.file).unwrap_or_default());
        *o = m.crop(0, 0, 64, 64);
        o.copy(m, 0, 64, 32, 12, 28, 4);
        o.copy(m, 0, 80, 56, 10, 4, 18);
        for (y, h) in [(27, 9), (36, 9), (45, 9), (54, 4)] {
            o.copy(m, 0, 81, 56, h, 4, y);
        }
        o.copy(m, 0, 75, 56, 1, 4, 58);
        let used: Vec<(u64, u64)> = now
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let l = self.last.get(i).copied().unwrap_or(*c);
                (c.0.saturating_sub(l.0), c.1.saturating_sub(l.1))
            })
            .collect();
        if let Some((all, cpus)) = used.split_first() {
            o.copy(m, 32, 64, width(all.0, all.1, 32), 12, 28, 4);
            for (y, h, who) in rows(cpus.len()) {
                let (b, d) = cpus[who].iter().fold((0, 0), |s, c| (s.0 + c.0, s.1 + c.1));
                o.copy(m, 1, 95, width(b, d, 56), h, 5, 19 + y);
            }
        }
        self.last = now;
        o.mask_xbm(self.mask);
        Duration::from_millis(250)
    }
}

fn main() {
    let mut file = "/proc/stat".to_string();
    for (_, v) in dockapp::args("wmcpuwatch [--stat file]", &[], &["--stat"]) {
        file = v;
    }
    let master = Image::from_xpm(include_str!("../data/wmcpuwatch-master.xpm")).expect("built-in pixmap");
    dockapp::main("wmcpuwatch", Cpu { master, mask: include_str!("../data/wmcpuwatch-mask.xbm"), last: vec![], file });
}

#[test]
fn widths() {
    for n in 1..300 {
        let r = rows(n);
        // Every CPU has its place, without gaps, and from five on down to the lower edge.
        assert_eq!(r.iter().flat_map(|r| r.2.clone()).collect::<Vec<_>>(), (0..n).collect::<Vec<_>>());
        assert!(r.iter().all(|r| (1..10).contains(&r.1)) && r.windows(2).all(|w| w[0].0 + w[0].1 == w[1].0));
        assert_eq!(r.last().map(|r| r.0 + r.1), Some((n as i32 * 9).min(39)));
    }
    assert_eq!(width(0, 10, 56), 0);
    assert_eq!(width(1, 1000, 56), 2);
    assert_eq!(width(10, 0, 56), 56);
    assert_eq!(stat("cpu  1 2 3 4 5\ncpu0 1 1 1 9\nintr 5"), vec![(6, 4), (3, 9)]);
}
