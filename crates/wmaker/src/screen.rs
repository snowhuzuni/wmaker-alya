//! Monitors: arrangement, scale, backgrounds and which windows are on them.
use crate::draw::{Buf, Cache};
use crate::state::{Rect, State, Win};
use smithay::desktop::utils::output_update;
use smithay::output::{Output, Scale};
use smithay::reexports::wayland_server::{backend::GlobalId, protocol::wl_surface::WlSurface};
use smithay::utils::{Logical, Point, Rectangle};
use smithay::wayland::compositor::{send_surface_state, with_surface_tree_downward, TraversalAction};
use smithay::wayland::fractional_scale::with_fractional_scale;
use std::collections::{HashMap, HashSet};
use wmcommon::{image::color, texture::Texture, Pl};

pub struct Screen {
    pub output: Output,
    /// logical rectangle in the common coordinate space
    pub r: Rect,
    /// what bars of other programs leave of it
    pub zone: Rect,
    pub scale: f64,
    /// used unless the settings name a scale
    pub auto_scale: f64,
    pub cache: Cache,
    pub back: Option<Buf>,
    /// Monitors without a fixed position stand in this order, no matter which was plugged in first.
    rank: u32,
    global: Option<GlobalId>,
    /// something changed since the last frame
    pub dirty: bool,
}

/// Where a window was when its monitor was pulled out
#[derive(Debug, Clone, PartialEq)]
pub struct Away {
    monitor: String,
    /// relative to that monitor
    at: (i32, i32),
    saved: Option<Rect>,
    /// where it was put instead. Once the user has changed that, the window stays.
    put: (i32, i32, u8, bool),
}

/// A window on one of the monitors
struct Place {
    id: u32,
    output: Output,
    at: (i32, i32),
    saved: Option<Rect>,
}

/// Recognizes a monitor at another socket too, if it has a serial number.
fn identity(o: &Output) -> String {
    let p = o.physical_properties();
    if matches!(p.serial_number.trim(), "" | "Unknown" | "0") {
        o.name()
    } else {
        format!("{}/{}/{}", p.make, p.model, p.serial_number)
    }
}

fn shifted(r: Rect, x: i32, y: i32) -> Rect {
    Rect::new(r.x + x, r.y + y, r.w, r.h)
}

/// Settings for one monitor: `Screens = { "DP-1" = { Position = "0,0"; Scale = "1.5"; Mode = "2560x1440@144"; Primary = YES; Disabled = NO; }; }`
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScreenConf {
    pub pos: Option<(i32, i32)>,
    pub scale: Option<f64>,
    /// width, height, refresh in mHz (0: best)
    pub mode: Option<(i32, i32, i32)>,
    pub primary: bool,
    pub disabled: bool,
}

pub fn parse_mode(s: &str) -> Option<(i32, i32, i32)> {
    let (size, hz) = s.split_once('@').unwrap_or((s, "0"));
    let (w, h) = size.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?, (hz.trim().parse::<f64>().ok()? * 1000.0).round() as i32))
}

impl ScreenConf {
    pub fn of(pl: &Pl, name: &str) -> ScreenConf {
        let c = pl.get("Screens").and_then(|s| s.get(name));
        let g = |k: &str| c.and_then(|c| c.get(k)).and_then(Pl::str);
        let yes = |k: &str| g(k).is_some_and(|v| v.eq_ignore_ascii_case("yes"));
        ScreenConf {
            pos: g("Position").and_then(|p| p.split_once(',')).and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?))),
            scale: g("Scale").and_then(|s| s.parse::<f64>().ok()).filter(|s| (0.5..=4.0).contains(s)),
            mode: g("Mode").and_then(parse_mode),
            primary: yes("Primary"),
            disabled: yes("Disabled"),
        }
    }
}

/// Places monitors: fixed positions first, the others to the right; the result starts at 0,0.
pub fn arrange(l: &[(Option<(i32, i32)>, (i32, i32))]) -> Vec<Rect> {
    let mut v: Vec<Rect> = l.iter().map(|(p, s)| Rect::new(p.map_or(i32::MIN, |p| p.0), p.map_or(0, |p| p.1), s.0, s.1)).collect();
    let mut right = v.iter().filter(|r| r.x != i32::MIN).map(|r| r.x + r.w).max().unwrap_or(0);
    for r in &mut v {
        if r.x == i32::MIN {
            r.x = right;
            right += r.w;
        }
    }
    // X11 programs cannot cope with negative coordinates.
    let (mx, my) = (v.iter().map(|r| r.x).min().unwrap_or(0), v.iter().map(|r| r.y).min().unwrap_or(0));
    for r in &mut v {
        r.x -= mx;
        r.y -= my;
    }
    close_gaps(&mut v);
    v
}

/// If the monitor in the middle is missing, the others move together: the pointer cannot jump over a gap.
fn close_gaps(v: &mut [Rect]) {
    let touch = |a: &Rect, b: &Rect| {
        let (w, h) = ((a.x + a.w).min(b.x + b.w) - a.x.max(b.x), (a.y + a.h).min(b.y + b.h) - a.y.max(b.y));
        w >= 0 && h >= 0 && w + h > 0
    };
    let group = |v: &[Rect], first: usize| {
        let mut g = vec![first];
        let mut k = 0;
        while k < g.len() {
            let more: Vec<usize> = (0..v.len()).filter(|i| !g.contains(i) && touch(&v[g[k]], &v[*i])).collect();
            g.extend(more);
            k += 1;
        }
        g
    };
    let bounds = |v: &[Rect], g: &[usize]| {
        let m = |f: &dyn Fn(&Rect) -> i32| g.iter().map(|i| f(&v[*i])).max().unwrap_or(0);
        (-m(&|r| -r.x), -m(&|r| -r.y), m(&|r| r.x + r.w), m(&|r| r.y + r.h))
    };
    let Some(first) = (0..v.len()).min_by_key(|i| (v[*i].x, v[*i].y)) else { return };
    // Every round joins at least two groups, unless their shapes do not allow it.
    for _ in 1..v.len() {
        let home = group(v, first);
        let Some(next) = (0..v.len()).filter(|i| !home.contains(i)).min_by_key(|i| (v[*i].x, v[*i].y)) else { break };
        let other = group(v, next);
        let (a, b) = (bounds(v, &home), bounds(v, &other));
        // How far the other group is away to the right (or left), and below (or above).
        let gap = |a0: i32, a1: i32, b0: i32, b1: i32| if b0 >= a1 { b0 - a1 } else { (b1 - a0).min(0) };
        let (dx, mut dy) = (gap(a.0, a.2, b.0, b.2), gap(a.1, a.3, b.1, b.3));
        if (b.0 >= a.2 || b.2 <= a.0) && (b.1 >= a.3 || b.3 <= a.1) {
            // Only the corners would meet.
            dy = b.1 - a.1;
        }
        for i in other {
            v[i].x -= dx;
            v[i].y -= dy;
        }
    }
    let (mx, my) = (v.iter().map(|r| r.x).min().unwrap_or(0), v.iter().map(|r| r.y).min().unwrap_or(0));
    for r in v {
        r.x -= mx;
        r.y -= my;
    }
}

impl State {
    pub fn add_screen(&mut self, output: Output, auto_scale: f64, rank: u32) {
        let global = Some(output.create_global::<State>(&self.dh));
        let i = self.screens.iter().position(|s| s.rank > rank).unwrap_or(self.screens.len());
        let new =
            Screen { output, r: Rect::default(), zone: Rect::default(), scale: auto_scale, auto_scale, cache: Cache::default(), back: None, global, rank, dirty: true };
        self.screens.insert(i, new);
        self.layout();
    }

    pub fn remove_screen(&mut self, output: &Output) {
        if let Some(i) = self.screens.iter().position(|s| s.output == *output) {
            let places = self.places();
            let s = self.screens.remove(i);
            self.close_layers(&s.output);
            s.output.leave_all();
            if let Some(g) = s.global {
                self.dh.remove_global::<State>(g);
            }
            self.layout_from(places);
        }
    }

    /// Which window is on which monitor
    fn places(&self) -> Vec<Place> {
        let l = self.wins.iter().filter(|w| w.mapped && !w.dockapp).filter_map(|w| {
            let s = self.screens.get(self.screen_of(w.id)).filter(|s| s.r.w > 0)?;
            Some(Place { id: w.id, output: s.output.clone(), at: (w.x - s.r.x, w.y - s.r.y), saved: w.saved.map(|r| shifted(r, -s.r.x, -s.r.y)) })
        });
        l.collect()
    }

    /// Windows remember a monitor that is gone, and forget it when the user has moved them since.
    fn remember(&mut self, places: &[Place]) {
        let gone: Vec<&Place> = places.iter().filter(|p| !self.screens.iter().any(|s| s.output == p.output)).collect();
        for w in &mut self.wins {
            let now = (w.x, w.y, w.max, w.full);
            if w.away.as_ref().is_some_and(|a| a.put != now) {
                w.away = None;
            }
            if let (None, Some(p)) = (&w.away, gone.iter().find(|p| p.id == w.id)) {
                w.away = Some(Away { monitor: identity(&p.output), at: p.at, saved: p.saved, put: now });
            }
        }
    }

    /// Windows move along with their monitor, and back to one that is there again. Returns where they are now.
    fn follow(&mut self, places: &[Place]) -> HashMap<u32, usize> {
        let names: Vec<String> = self.screens.iter().map(|s| identity(&s.output)).collect();
        let mut on = HashMap::new();
        for w in &mut self.wins {
            let back = w.away.as_ref().and_then(|a| Some((names.iter().position(|n| *n == a.monitor)?, a.at, a.saved)));
            let stay = || places.iter().find(|p| p.id == w.id).and_then(|p| Some((self.screens.iter().position(|s| s.output == p.output)?, p.at, p.saved)));
            let Some((i, at, saved)) = back.or_else(stay) else { continue };
            if back.is_some() {
                w.away = None;
            }
            let r = self.screens[i].r;
            let new = (r.x + at.0, r.y + at.1);
            w.saved = saved.map(|s| shifted(s, r.x, r.y));
            if new != (w.x, w.y) {
                (w.x, w.y, w.anchor) = (new.0, new.1, (None, None));
                w.sync_pos();
            }
            on.insert(w.id, i);
        }
        on
    }

    /// Applies modes, scales and positions after anything about the monitors changed.
    pub fn layout(&mut self) {
        self.layout_from(self.places());
    }

    fn layout_from(&mut self, places: Vec<Place>) {
        self.remember(&places);
        if self.screens.is_empty() {
            return;
        }
        let conf: Vec<ScreenConf> = self.screens.iter().map(|s| ScreenConf::of(&self.cfg.pl, &s.output.name())).collect();
        let mut want = vec![];
        for (s, c) in self.screens.iter_mut().zip(&conf) {
            // The protocol transports scales in steps of 1/120.
            s.scale = (c.scale.unwrap_or(s.auto_scale) * 120.0).round() / 120.0;
            let m = s.output.current_mode().map(|m| (m.size.w, m.size.h)).unwrap_or((640, 480));
            want.push((c.pos, ((m.0 as f64 / s.scale).round() as i32, (m.1 as f64 / s.scale).round() as i32)));
        }
        self.x_rescale();
        for (s, r) in self.screens.iter_mut().zip(arrange(&want)) {
            s.r = r;
            s.cache.clear();
            let sc = if s.scale.fract() == 0.0 { Scale::Integer(s.scale as i32) } else { Scale::Fractional(s.scale) };
            s.output.change_current_state(None, None, Some(sc), Some((r.x, r.y).into()));
        }
        let p = conf.iter().position(|c| c.primary).unwrap_or_else(|| {
            let area = |i: usize| self.screens[i].r.w as i64 * self.screens[i].r.h as i64;
            // The largest one; the first of several equal ones.
            (0..self.screens.len()).rev().max_by_key(|i| area(*i)).unwrap_or(0)
        });
        self.main = self.screens[p].r;
        self.main_screen = p;
        self.layout_layers();
        if let Some(x) = &mut self.xwm {
            let _ = x.set_randr_primary_output(Some(&self.screens[p].output));
        }
        self.request_backgrounds();
        let on = self.follow(&places);
        self.rescue_windows(&on);
        for w in &mut self.wins {
            let now = (w.x, w.y, w.max, w.full);
            if let Some(a) = &mut w.away {
                a.put = now;
            }
        }
        self.layout_lock();
        let q = self.clamp(self.ptr);
        self.ptr = q;
        if !self.screens.iter().any(|s| s.r == self.at) {
            self.at = self.here();
            self.panel_off = (0, 0);
        }
        self.dirty = true;
    }

    /// After the monitors changed, every window must be reachable and fit its state.
    /// `on` names the monitor of those for which it is known.
    pub fn rescue_windows(&mut self, on: &HashMap<u32, usize>) {
        let ids: Vec<u32> = self.wins.iter().filter(|w| w.mapped && !w.dockapp).map(|w| w.id).collect();
        for id in ids {
            let Some(w) = self.win(id) else { continue };
            let f = self.frame(w);
            let (max, full) = (w.max, w.full);
            let seen = self.screens.iter().any(|s| {
                let o = Rect::new(f.x, f.y, f.w, 24);
                s.zone.overlap(&o) >= 40 * 12
            });
            if !seen {
                let (a, th, b) = (self.area(self.main_screen), self.th(w), i32::from(self.th(w) > 0));
                if let Some(w) = self.win_mut(id) {
                    w.x = a.x + b + (f.x.rem_euclid(a.w.max(1))).min((a.w - f.w).max(0));
                    w.y = a.y + th + b + (f.y.rem_euclid(a.h.max(1))).min((a.h - f.h).max(0));
                    w.sync_pos();
                }
            }
            let i = on.get(&id).copied().unwrap_or_else(|| self.screen_of(id));
            if full {
                let r = self.screens[i].r;
                self.set_geometry(id, r);
            } else if max != 0 {
                if let Some(w) = self.win_mut(id) {
                    w.max = 0;
                }
                self.maximize_on(id, max, i);
            }
        }
        self.update_outputs();
    }

    /// The monitor under a point, or the nearest one.
    pub fn screen_at(&self, x: i32, y: i32) -> usize {
        let d = |r: &Rect| {
            let dx = (r.x - x).max(x - (r.x + r.w - 1)).max(0) as i64;
            let dy = (r.y - y).max(y - (r.y + r.h - 1)).max(0) as i64;
            dx * dx + dy * dy
        };
        (0..self.screens.len()).min_by_key(|i| d(&self.screens[*i].r)).unwrap_or(0)
    }
    /// Rectangle of the monitor the pointer is on.
    pub fn here(&self) -> Rect {
        self.screens.get(self.screen_at(self.ptr.x as i32, self.ptr.y as i32)).map_or(self.main, |s| s.r)
    }
    pub fn screen_of(&self, id: u32) -> usize {
        let f = self.win(id).map(|w| self.frame(w)).unwrap_or(self.main);
        self.screen_at(f.x + f.w / 2, f.y + f.h / 2)
    }
    /// Monitor without bars, the dock column and, if wanted, the Clip.
    pub fn area(&self, i: usize) -> Rect {
        let mut r = self.screens.get(i).map_or(self.main, |s| s.zone);
        if i == self.main_screen && !self.cfg.flag("DisableDock") {
            r.w -= crate::draw::ICON;
            if self.dock_left {
                r.x += crate::draw::ICON;
            }
        }
        if i == self.main_screen && self.clip_keep {
            r = self.beside_clip(r);
        }
        r
    }
    /// Nearest point that is on a monitor.
    pub fn clamp(&self, p: Point<f64, Logical>) -> Point<f64, Logical> {
        let Some(s) = self.screens.get(self.screen_at(p.x.floor() as i32, p.y.floor() as i32)) else { return p };
        let r = s.r;
        (p.x.clamp(r.x as f64, (r.x + r.w) as f64 - 0.01), p.y.clamp(r.y as f64, (r.y + r.h) as f64 - 0.01)).into()
    }

    pub fn update_outputs(&self) {
        for w in self.wins.iter().filter(|w| w.mapped) {
            self.update_output_of(w);
        }
    }
    /// Tells a client on which monitors its window is, and at which scale to draw.
    pub fn update_output_of(&self, w: &Win) {
        let Some(s) = w.surface() else { return };
        let (cw, ch) = w.size();
        let r = if w.dockapp { self.main } else { Rect::new(w.x, w.y, cw, ch) };
        for o in &self.screens {
            let hit = o.r.overlap(&r) > 0;
            output_update(&o.output, hit.then(|| Rectangle::from_size((cw, ch).into())), &s);
        }
        let scale = self.screens.iter().filter(|o| o.r.overlap(&r) > 0).map(|o| o.scale).fold(0.0, f64::max);
        self.set_scale(&s, if scale > 0.0 { scale } else { self.screens.get(self.main_screen).map_or(1.0, |s| s.scale) });
    }
    pub fn set_scale(&self, s: &WlSurface, scale: f64) {
        with_surface_tree_downward(
            s,
            (),
            |_, _, _| TraversalAction::DoChildren(()),
            |s, st, _| {
                send_surface_state(s, st, scale.ceil() as i32, smithay::utils::Transform::Normal);
                with_fractional_scale(st, |f| f.set_preferred_scale(scale));
            },
            |_, _, _| true,
        );
    }

    // ---- backgrounds ---------------------------------------------------------------------

    fn back_key(&self, screen: usize, ws: usize) -> (String, Pl) {
        let (p, s) = (self.cfg.background(ws), &self.screens[screen]);
        (format!("{p:?} {}x{}@{}", s.r.w, s.r.h, s.scale), p)
    }

    /// Renders missing backgrounds, the current workspace first.
    pub fn request_backgrounds(&mut self) {
        let mut order: Vec<usize> = (0..self.ws_names.len()).collect();
        order.sort_by_key(|w| *w != self.ws);
        let mut keys = HashSet::new();
        for w in order {
            for i in 0..self.screens.len() {
                let (k, p) = self.back_key(i, w);
                if !self.backs.contains_key(&k) && self.pending.insert(k.clone()) {
                    let t = Texture::parse(&p).unwrap_or(Texture::Solid(color("rgb:50/50/75").unwrap()));
                    let s = &self.screens[i];
                    self.loader.background(k.clone(), t, s.r.w, s.r.h, s.scale);
                }
                keys.insert(k);
            }
        }
        self.backs.retain(|k, _| keys.contains(k));
        for i in 0..self.screens.len() {
            if let Some(b) = self.backs.get(&self.back_key(i, self.ws).0) {
                self.screens[i].back = Some(b.clone());
            }
        }
        self.dirty = true;
    }
}

#[test]
fn arrangement() {
    let r = arrange(&[(Some((0, 0)), (1920, 1080)), (None, (1280, 800)), (Some((-100, 1080)), (800, 600))]);
    assert_eq!(r, vec![Rect::new(100, 0, 1920, 1080), Rect::new(2020, 0, 1280, 800), Rect::new(0, 1080, 800, 600)]);
    // The middle one of three is missing, or a whole group is elsewhere.
    let full = |x, y| (Some((x, y)), (1920, 1080));
    assert_eq!(arrange(&[full(3840, 0), full(0, 0)]), vec![Rect::new(1920, 0, 1920, 1080), Rect::new(0, 0, 1920, 1080)]);
    assert_eq!(arrange(&[full(0, 0), full(3840, 1080), full(3840, 0)])[1..], [Rect::new(1920, 1080, 1920, 1080), Rect::new(1920, 0, 1920, 1080)]);
    assert_eq!(arrange(&[full(0, 0), full(0, 2160)])[1], Rect::new(0, 1080, 1920, 1080));
    assert_eq!(arrange(&[full(0, 0), full(1920, 1080)])[1], Rect::new(1920, 0, 1920, 1080));
    assert_eq!(arrange(&[full(0, 0), full(1920, 300)])[1], Rect::new(1920, 300, 1920, 1080));
    assert_eq!(parse_mode("2560x1440@143.97"), Some((2560, 1440, 143970)));
    assert_eq!(parse_mode("800x600"), Some((800, 600, 0)));
    assert_eq!(parse_mode("x"), None);
}
