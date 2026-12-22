//! Arrangement of the monitors: what is known about them, snapping, and the "Screens" setting.
use wmcommon::{tr, Pl};

/// width, height, refresh in mHz
pub type Mode = (i32, i32, i32);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Monitor {
    pub name: String,
    /// make and model
    pub about: String,
    pub modes: Vec<Mode>,
    pub mode: Mode,
    /// None: chosen by Window Maker
    pub scale: Option<f64>,
    /// scale in use when the window opened
    pub auto_scale: f64,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
    pub on: bool,
}

impl Monitor {
    /// Size in the common coordinate space.
    pub fn size(&self) -> (i32, i32) {
        let s = self.scale.unwrap_or(self.auto_scale).max(0.1);
        ((self.mode.0 as f64 / s).round() as i32, (self.mode.1 as f64 / s).round() as i32)
    }
    /// Resolutions, largest first.
    pub fn sizes(&self) -> Vec<(i32, i32)> {
        let mut v: Vec<(i32, i32)> = self.modes.iter().map(|m| (m.0, m.1)).collect();
        v.sort_by_key(|s| (-(s.0 as i64 * s.1 as i64), -s.0));
        v.dedup();
        v
    }
    /// Refresh rates of the current resolution, fastest first.
    pub fn rates(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.modes.iter().filter(|m| (m.0, m.1) == (self.mode.0, self.mode.1)).map(|m| m.2).collect();
        v.sort_by_key(|r| -r);
        v.dedup();
        v
    }
}

pub fn hz(mhz: i32) -> String {
    let h = mhz as f64 / 1000.0;
    if (h - h.round()).abs() < 0.005 {
        format!("{h:.0} Hz")
    } else {
        format!("{h:.2} Hz")
    }
}

fn overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn rect(m: &Monitor) -> (i32, i32, i32, i32) {
    let (w, h) = m.size();
    (m.x, m.y, w, h)
}

/// Puts monitor `i` to the nearest place where it touches another one without covering any.
pub fn snap(l: &mut [Monitor], i: usize) {
    let (x, y, w, h) = rect(&l[i]);
    let others: Vec<_> = l.iter().enumerate().filter(|(k, m)| *k != i && m.on).map(|(_, m)| rect(m)).collect();
    if others.is_empty() || !l[i].on {
        return normalize(l);
    }
    // Along the shared side: free, but level with an edge when close to it.
    let slide = |p: i32, len: i32, o: i32, olen: i32| {
        let p = p.clamp(o - len + 100.min(len), o + olen - 100.min(olen));
        [o, o + olen - len, o + (olen - len) / 2].into_iter().find(|e| (e - p).abs() < 80).unwrap_or(p)
    };
    let mut best: Option<(i64, i32, i32)> = None;
    for o in &others {
        let (sx, sy) = (slide(x, w, o.0, o.2), slide(y, h, o.1, o.3));
        for (nx, ny) in [(o.0 - w, sy), (o.0 + o.2, sy), (sx, o.1 - h), (sx, o.1 + o.3)] {
            let d = (nx - x) as i64 * (nx - x) as i64 + (ny - y) as i64 * (ny - y) as i64;
            if !others.iter().any(|o| overlap((nx, ny, w, h), *o)) && best.is_none_or(|b| d < b.0) {
                best = Some((d, nx, ny));
            }
        }
    }
    if let Some((_, nx, ny)) = best {
        (l[i].x, l[i].y) = (nx, ny);
    }
    normalize(l);
}

/// The arrangement starts at 0,0.
pub fn normalize(l: &mut [Monitor]) {
    let on = || l.iter().filter(|m| m.on);
    let (x, y) = (on().map(|m| m.x).min().unwrap_or(0), on().map(|m| m.y).min().unwrap_or(0));
    for m in l {
        (m.x, m.y) = (m.x - x, m.y - y);
    }
}

/// Changes something about a monitor and moves its neighbours along with its edges.
pub fn change(l: &mut [Monitor], i: usize, f: impl FnOnce(&mut Monitor)) {
    let old = rect(&l[i]);
    f(&mut l[i]);
    let new = rect(&l[i]);
    for (k, m) in l.iter_mut().enumerate() {
        if k != i {
            if m.x >= old.0 + old.2 {
                m.x += new.2 - old.2;
            }
            if m.y >= old.1 + old.3 {
                m.y += new.3 - old.3;
            }
        }
    }
    // Whatever still overlaps or lost contact is placed again, one after the other.
    for k in 0..l.len() {
        if k != i && l[k].on {
            snap(l, k);
        }
    }
    normalize(l);
}

pub fn setting(l: &[Monitor], old: Option<&Pl>) -> Pl {
    // Monitors that are not connected keep their settings.
    let mut d = old.filter(|o| matches!(o, Pl::Dict(_))).cloned().unwrap_or(Pl::Dict(vec![]));
    let many = l.iter().filter(|m| m.on).count() > 1;
    for m in l {
        let mut v = vec![];
        if m.mode.0 > 0 {
            v.push(("Mode".to_string(), Pl::s(format!("{}x{}@{}", m.mode.0, m.mode.1, m.mode.2 as f64 / 1000.0))));
        }
        if let Some(s) = m.scale {
            v.push(("Scale".into(), Pl::s(s.to_string())));
        }
        if many && m.on {
            v.push(("Position".into(), Pl::s(format!("{},{}", m.x, m.y))));
        }
        if m.primary {
            v.push(("Primary".into(), Pl::s("YES")));
        }
        if !m.on {
            v.push(("Disabled".into(), Pl::s("YES")));
        }
        d.set(&m.name, Pl::Dict(v));
    }
    d
}

/// Combines what the compositor reports with the settings; switched off monitors are only in the latter.
pub fn collect(out: &[Monitor], conf: Option<&Pl>) -> Vec<Monitor> {
    let g = |n: &str, k: &str| conf.and_then(|c| c.get(n)).and_then(|c| c.get(k)).and_then(Pl::str).map(String::from);
    let yes = |n: &str, k: &str| g(n, k).is_some_and(|v| v.eq_ignore_ascii_case("yes"));
    let mut v: Vec<Monitor> = out.to_vec();
    for m in &mut v {
        m.scale = g(&m.name, "Scale").and_then(|s| s.parse().ok());
        m.primary = yes(&m.name, "Primary");
        m.on = true;
    }
    if let Some(Pl::Dict(d)) = conf {
        for (n, _) in d.iter().filter(|(n, _)| yes(n, "Disabled") && !out.iter().any(|m| m.name == *n)) {
            let mode = g(n, "Mode").and_then(|m| {
                let (s, r) = m.split_once('@')?;
                let (w, h) = s.split_once('x')?;
                Some((w.parse().ok()?, h.parse().ok()?, (r.parse::<f64>().ok()? * 1000.0).round() as i32))
            });
            v.push(Monitor {
                name: n.clone(),
                about: tr("ausgeschaltet", "switched off").into(),
                modes: mode.into_iter().collect(),
                mode: mode.unwrap_or_default(),
                auto_scale: 1.0,
                scale: g(n, "Scale").and_then(|s| s.parse().ok()),
                ..Default::default()
            });
        }
    }
    if !v.iter().any(|m| m.primary) {
        // The same choice as the compositor: the largest one, the first of several.
        let best = (0..v.len()).rev().filter(|i| v[*i].on).max_by_key(|i| v[*i].size().0 as i64 * v[*i].size().1 as i64);
        if let Some(i) = best {
            v[i].primary = true;
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(n: &str, x: i32, y: i32, w: i32, h: i32) -> Monitor {
        Monitor { name: n.into(), x, y, mode: (w, h, 60000), modes: vec![(w, h, 60000)], auto_scale: 1.0, on: true, ..Default::default() }
    }
    #[test]
    fn arrangement() {
        // dropped roughly to the right: touches, level at the top
        let mut l = vec![m("a", 0, 0, 1920, 1080), m("b", 2100, 40, 1280, 1024)];
        snap(&mut l, 1);
        assert_eq!((l[1].x, l[1].y), (1920, 0));
        // dropped on top of the other one
        l[1].x = 100;
        l[1].y = -600;
        snap(&mut l, 1);
        assert!(!overlap(rect(&l[0]), rect(&l[1])));
        assert_eq!((l[0].y, l[1].y), (1024, 0));
        // a higher scale makes the left monitor smaller, its neighbour follows
        let mut l = vec![m("a", 0, 0, 3840, 2160), m("b", 3840, 0, 1920, 1080)];
        change(&mut l, 0, |m| m.scale = Some(2.0));
        assert_eq!((l[1].x, l[1].y), (1920, 0));
    }
    #[test]
    fn settings_round_trip() {
        let mut l = vec![m("DP-1", 0, 0, 2560, 1440), m("DP-2", 2560, 0, 1920, 1080)];
        l[0].mode.2 = 143970;
        l[1].on = false;
        l[0].primary = true;
        let p = setting(&l, Some(&Pl::parse("{ old = { Scale = \"2\"; }; }").unwrap()));
        assert_eq!(p.get("DP-1").unwrap().get("Mode").unwrap().str(), Some("2560x1440@143.97"));
        assert!(p.get("old").is_some() && p.get("DP-1").unwrap().get("Position").is_none());
        let c = collect(&l[..1], Some(&p));
        assert_eq!((c.len(), c[1].on, c[1].mode.0, c[0].primary), (2, false, 1920, true));
    }
}
