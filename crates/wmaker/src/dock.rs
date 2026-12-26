//! Dock, drawers, Clip and the icons at the edge of the screen, and how they are saved.
use crate::config::{self, user_root};
use crate::draw::ICON;
use crate::state::{shell_quote, tr, Drag, Hit, Rect, State, Tile, Win};
use smithay::utils::{Logical, Point};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wmcommon::{desktop, Pl};

/// Where a kept icon belongs
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Home {
    #[default]
    Dock,
    /// next to the Clip of this workspace, or of all
    Clip(Option<usize>),
}

#[derive(Debug, Clone, Default)]
pub struct DockItem {
    pub home: Home,
    /// counted from the top. At the Clip, `slot` and `col` are the distance from it.
    pub slot: i32,
    /// 0: in the dock itself, from 1: place in the drawer of that slot
    pub col: i32,
    pub app_id: String,
    pub cmd: String,
    pub auto: bool,
    pub launched: Option<Instant>,
}

#[derive(Debug, Clone, Default)]
pub struct Drawer {
    pub slot: i32,
    pub open: bool,
    /// opens under the pointer and closes when it leaves
    pub auto: bool,
}

/// How tiles make room for another one: from which place to which, in the dock itself or in one drawer.
#[derive(Debug, Clone, PartialEq)]
pub struct Room {
    drawer: Option<i32>,
    moves: Vec<(i32, i32)>,
}

impl Room {
    fn to(&self, p: i32) -> i32 {
        self.moves.iter().find(|m| m.0 == p).map_or(p, |m| m.1)
    }
}

fn yes(b: bool) -> String {
    if b { "Yes" } else { "No" }.into()
}

/// Asks for the password when a program wants to do something as root (pkexec, UDisks, NetworkManager). Without one of
/// these, such programs fail without a word.
const AGENTS: &str = r#"if [ -n "${WMAKER_POLKIT_AGENT:-}" ]; then exec $WMAKER_POLKIT_AGENT; fi
for d in /usr/libexec /usr/lib /usr/lib64 /usr/lib/polkit-gnome /usr/lib/mate-polkit /usr/libexec/kf6 /usr/lib/kf6 /usr/lib64/libexec /usr/lib/x86_64-linux-gnu/libexec /usr/bin; do
    for n in polkit-gnome-authentication-agent-1 polkit-mate-authentication-agent-1 lxqt-policykit-agent lxpolkit xfce-polkit hyprpolkitagent polkit-kde-authentication-agent-1; do
        [ ! -x "$d/$n" ] || exec "$d/$n"
    done
done
echo "$(date "+%F %T") wmaker: no polkit agent found, programs cannot ask for the password. Install polkit-gnome." >&2"#;

/// The login (PAM) starts and unlocks gnome-keyring, but it ends after two minutes if no session reports to it.
/// The first program that needs it later would then ask for the password. Without a running one this does nothing.
/// KWallet got the password the same way, but waits until the session hands it the environment. Plasma does that itself.
const KEYRING: &str = r#"if [ -n "${PAM_KWALLET5_LOGIN:-}" ]; then
    for d in /usr/lib /usr/libexec /usr/lib64 /usr/lib64/libexec /usr/lib/x86_64-linux-gnu/libexec; do
        [ ! -x "$d/pam_kwallet_init" ] || { "$d/pam_kwallet_init" & break; }
    done
fi
if [ -S "${XDG_RUNTIME_DIR:-/nonexistent}/keyring/control" ] && command -v gnome-keyring-daemon >/dev/null; then
    exec gnome-keyring-daemon --start --components=secrets >/dev/null
fi"#;

/// The dockapp for USB sticks is only in the dock while one is plugged in: always at the very bottom, never saved.
pub const GUEST: &str = "dockapp.wmvolume";

impl State {
    /// Puts the guest below everything else. With a command it has just come, without it only moves down if it is there.
    pub fn seat_guest(&mut self, came: Option<String>) {
        let Some(cmd) = came.or_else(|| self.dock.iter().find(|d| d.app_id == GUEST).map(|d| d.cmd.clone())) else { return };
        self.dock.retain(|d| d.app_id != GUEST);
        let used = || self.dock.iter().filter(|d| d.home == Home::Dock).map(|d| d.slot).chain(self.drawers.iter().map(|d| d.slot)).chain([0]);
        let (first, last) = (used().min().unwrap_or(0), used().max().unwrap_or(0));
        // The dock moves up for it. Only if the monitor is full it takes a gap, or stays with the icons.
        let slot = if (last - first + 2) * ICON <= self.base().h { Some(last + 1) } else { self.free_slot() };
        if let Some(slot) = slot {
            self.dock.push(DockItem { slot, app_id: GUEST.into(), cmd, ..Default::default() });
        }
        self.dirty = true;
    }

    pub fn guest_gone(&mut self) {
        let Some(i) = self.dock.iter().position(|d| d.app_id == GUEST) else { return };
        if self.wins.iter().any(|w| w.mapped && w.app_id == GUEST) {
            return;
        }
        self.dock.remove(i);
        // Both remember tiles by their number.
        if matches!(self.drag, Some(Drag::Tile { tile: Tile::Dock(_), .. })) {
            self.drag = None;
        }
        self.menus.clear();
    }

    pub fn state_path() -> PathBuf {
        user_root().join("Defaults/WMState")
    }

    pub fn load_state(&mut self) {
        let pl = std::fs::read_to_string(State::state_path()).ok().and_then(|s| Pl::parse(&s).ok()).unwrap_or(Pl::Dict(vec![]));
        let ws = pl.get("Workspaces").and_then(Pl::arr).unwrap_or(&[]);
        self.ws_names = ws.iter().filter_map(|w| Some(w.get("Name")?.str()?.to_string())).collect();
        if self.ws_names.is_empty() {
            self.ws_names = (1..=4).map(|i| format!("{} {i}", tr("Arbeitsfläche", "Workspace"))).collect();
        }
        let coord = |p: &Pl, n: usize| p.get("Position").and_then(Pl::str).and_then(|s| s.split(',').nth(n)?.trim().parse::<i32>().ok());
        let items = |d: Option<&Pl>, slot: Option<i32>| -> Vec<DockItem> {
            let mut v: Vec<DockItem> = vec![];
            for a in d.and_then(|d| d.get("Applications")).and_then(Pl::arr).unwrap_or(&[]) {
                let g = |k: &str| a.get(k).and_then(Pl::str).unwrap_or("").to_string();
                let app_id = if g("AppId").is_empty() { g("Name").split('.').next().unwrap_or("").to_string() } else { g("AppId") };
                let i = DockItem {
                    slot: slot.or(coord(a, 1)).unwrap_or(0),
                    // Drawers on the right edge count to the left.
                    col: if slot.is_some() { coord(a, 0).unwrap_or(0).abs() } else { 0 },
                    app_id,
                    cmd: g("Command"),
                    auto: g("AutoLaunch").eq_ignore_ascii_case("yes"),
                    ..Default::default()
                };
                let free = v.iter().all(|o| (o.slot, o.col) != (i.slot, i.col));
                if i.app_id != GUEST && i.slot != 0 && (slot.is_none() || i.col > 0) && !i.app_id.is_empty() && free {
                    v.push(i);
                }
            }
            v
        };
        self.dock_left = pl.get("Dock").and_then(|d| coord(d, 0)).is_some_and(|x| x == 0);
        self.dock_y = pl.get("Dock").and_then(|d| coord(d, 1)).unwrap_or(0).max(0);
        let lock = |k: &str| pl.get(k).and_then(|d| d.get("Lock")).and_then(Pl::str).map(|v| v.eq_ignore_ascii_case("yes"));
        self.dock_lock = lock("Dock").unwrap_or(false);
        // There used to be one lock for both, kept with the dock.
        self.clip_lock = lock("Clip").unwrap_or(self.dock_lock);
        self.dock = items(pl.get("Dock"), None);
        self.drawers.clear();
        for d in pl.get("Drawers").and_then(Pl::arr).unwrap_or(&[]) {
            let Some(slot) = coord(d, 1).filter(|s| *s != 0 && self.slot_free(*s)) else { continue };
            let is = |k: &str| d.get("Dock").and_then(|d| d.get(k)).and_then(Pl::str).is_some_and(|v| v.eq_ignore_ascii_case("yes"));
            self.drawers.push(Drawer { slot, open: !is("Collapsed"), auto: is("AutoCollapse") });
            self.dock.extend(items(d.get("Dock"), Some(slot)));
        }
        self.recent = pl.get("LauncherRecent").and_then(Pl::arr).unwrap_or(&[]).iter().filter_map(|r| Some(r.str()?.to_string())).collect();
        let clip = pl.get("Clip");
        let is = |k: &str| clip.and_then(|c| c.get(k)).and_then(Pl::str).is_some_and(|v| v.eq_ignore_ascii_case("yes"));
        self.clip_auto = is("AutoCollapse");
        self.clip_keep = is("KeepFree");
        self.clip_top = clip.and_then(|c| c.get("OnTop")).and_then(Pl::str).is_none_or(|v| v.eq_ignore_ascii_case("yes"));
        self.clip_open = !is("Collapsed") && !self.clip_auto;
        self.clip_at = clip.and_then(|c| Some((coord(c, 0)?, coord(c, 1)?)));
        let (dx, dy) = self.clip_dir();
        let homes = std::iter::once((clip, None)).chain(ws.iter().enumerate().map(|(n, w)| (w.get("Clip"), Some(n))));
        for (c, ws) in homes {
            for a in c.and_then(|c| c.get("Applications")).and_then(Pl::arr).unwrap_or(&[]) {
                let g = |k: &str| a.get(k).and_then(Pl::str).unwrap_or("").to_string();
                let app_id = if g("AppId").is_empty() { g("Name").split('.').next().unwrap_or("").to_string() } else { g("AppId") };
                let (Some(x), Some(y)) = (coord(a, 0), coord(a, 1)) else { continue };
                let (col, slot) = (x * dx, y * dy);
                if !app_id.is_empty() && app_id != GUEST && (col, slot) != (0, 0) && !self.clip_taken(col, slot, ws, None) {
                    self.dock.push(DockItem {
                        home: Home::Clip(ws),
                        slot,
                        col,
                        app_id,
                        cmd: g("Command"),
                        auto: g("AutoLaunch").eq_ignore_ascii_case("yes"),
                        launched: None,
                    });
                }
            }
        }
    }

    pub fn save_state(&self) {
        let path = State::state_path();
        let mut pl = match std::fs::read_to_string(&path) {
            Ok(s) => match Pl::parse(&s) {
                Ok(p @ Pl::Dict(_)) => p,
                _ => {
                    wmcommon::log!("{} is damaged, not saving", path.display());
                    return;
                }
            },
            Err(_) => Pl::Dict(vec![]),
        };
        let d = |v: Vec<(&str, String)>| Pl::Dict(v.into_iter().map(|(k, v)| (k.to_string(), Pl::Str(v))).collect());
        let side = if self.dock_left { 1 } else { -1 };
        let apps = |sel: &dyn Fn(&DockItem) -> bool| {
            let l = self.dock.iter().filter(|i| i.app_id != GUEST && sel(i)).map(|i| {
                d(vec![
                    ("Name", format!("{0}.{0}", i.app_id)),
                    ("AppId", i.app_id.clone()),
                    ("Command", i.cmd.clone()),
                    ("AutoLaunch", yes(i.auto)),
                    (
                        "Position",
                        if i.home != Home::Dock {
                            format!("{},{}", i.col * self.clip_dir().0, i.slot * self.clip_dir().1)
                        } else if i.col == 0 {
                            format!("0,{}", i.slot)
                        } else {
                            format!("{},0", i.col * side)
                        },
                    ),
                ])
            });
            Pl::Arr(l.collect())
        };
        let mut dock = pl.get("Dock").cloned().unwrap_or(Pl::Dict(vec![]));
        dock.set("Applications", apps(&|i| i.home == Home::Dock && i.col == 0));
        dock.set("Position", Pl::s(format!("{},{}", if self.dock_left { 0 } else { -64 }, self.dock_y)));
        dock.set("Lock", Pl::Str(yes(self.dock_lock)));
        pl.set("Dock", dock);
        let drawers = self.drawers.iter().map(|w| {
            let mut p = d(vec![("Name", format!("Drawer{}", w.slot)), ("Position", format!("0,{}", w.slot))]);
            let mut k = d(vec![("Collapsed", yes(!w.open || w.auto)), ("AutoCollapse", yes(w.auto))]);
            k.set("Applications", apps(&|i| i.home == Home::Dock && i.col > 0 && i.slot == w.slot));
            p.set("Dock", k);
            p
        });
        pl.set("Drawers", Pl::Arr(drawers.collect()));
        let clip = |ws: Option<usize>| {
            let mut c = d(vec![]);
            c.set("Applications", apps(&|i| i.home == Home::Clip(ws)));
            c
        };
        let names = self.ws_names.iter().enumerate().map(|(i, n)| {
            let mut w = d(vec![("Name", n.clone())]);
            w.set("Clip", clip(Some(i)));
            w
        });
        pl.set("Workspaces", Pl::Arr(names.collect()));
        let mut c = clip(None);
        c.set("Collapsed", Pl::Str(yes(!self.clip_open && !self.clip_auto)));
        c.set("AutoCollapse", Pl::Str(yes(self.clip_auto)));
        c.set("Lock", Pl::Str(yes(self.clip_lock)));
        c.set("KeepFree", Pl::Str(yes(self.clip_keep)));
        c.set("OnTop", Pl::Str(yes(self.clip_top)));
        if let Some((x, y)) = self.clip_at {
            c.set("Position", Pl::s(format!("{x},{y}")));
        }
        pl.set("Clip", c);
        if !self.recent.is_empty() {
            pl.set("LauncherRecent", Pl::Arr(self.recent.iter().map(Pl::s).collect()));
        }
        if let Err(e) = config::write_atomic(&path, &pl.write()) {
            wmcommon::log!("{e}");
        }
    }

    // ---- geometry ------------------------------------------------------------------------

    /// The main monitor without the bars of other programs
    pub fn base(&self) -> Rect {
        self.screens.get(self.main_screen).map_or(self.main, |s| s.zone)
    }
    pub fn dock_on(&self) -> bool {
        !self.cfg.flag("DisableDock")
    }
    pub fn dock_x(&self) -> i32 {
        self.base().x + if self.dock_left { 0 } else { self.base().w - ICON }
    }
    pub fn dock_pos(&self, slot: i32, col: i32) -> (i32, i32) {
        (self.dock_x() + col * ICON * if self.dock_left { 1 } else { -1 }, self.base().y + self.dock_top() + slot * ICON)
    }
    /// Where the dock really begins: all its tiles stay on the monitor, also on a smaller one.
    fn dock_top(&self) -> i32 {
        let used = || self.dock.iter().filter(|d| d.home == Home::Dock).map(|d| d.slot).chain(self.drawers.iter().map(|d| d.slot)).chain([0]);
        let (first, last) = (used().min().unwrap_or(0), used().max().unwrap_or(0));
        self.dock_y.min(self.base().h - (last + 1) * ICON).max(-first * ICON)
    }
    /// Places on the monitor. Above the topmost tile they count down from -1.
    pub fn dock_slots(&self) -> std::ops::Range<i32> {
        let top = self.dock_top();
        -(top / ICON)..((self.base().h - top) / ICON).max(2)
    }
    /// Is this tile held in its place by the lock of the dock or of the Clip?
    pub fn pinned(&self, t: &Tile) -> bool {
        match t {
            Tile::Logo | Tile::Drawer(_) => self.dock_lock,
            Tile::Dock(i) => self.dock.get(*i).is_some_and(|d| if d.home == Home::Dock { self.dock_lock } else { self.clip_lock }),
            _ => false,
        }
    }
    pub fn lock_dock(&mut self) {
        self.dock_lock = !self.dock_lock;
        self.save_state();
    }
    pub fn lock_clip(&mut self) {
        self.clip_lock = !self.clip_lock;
        self.save_state();
    }
    pub fn keep_clip(&mut self) {
        self.clip_keep = !self.clip_keep;
        self.save_state();
        self.dirty = true;
    }
    pub fn raise_clip(&mut self) {
        self.clip_top = !self.clip_top;
        self.save_state();
        self.dirty = true;
    }
    /// What is left of `r` beside the Clip and its icons: a strip along an edge goes, the one that costs the least.
    /// Those of other workspaces count too, so that windows keep their size when the workspace changes.
    pub fn beside_clip(&self, r: Rect) -> Rect {
        let Some((x, y)) = self.clip_pos() else { return r };
        let (mut l, mut t, mut e, mut b) = (x, y, x + ICON, y + ICON);
        // Icons that unfold by themselves do so over the windows.
        if self.clip_open && !self.clip_auto {
            for (x, y) in self.dock.iter().filter(|d| d.home != Home::Dock).filter_map(|d| self.item_pos(d)) {
                (l, t, e, b) = (l.min(x), t.min(y), e.max(x + ICON), b.max(y + ICON));
            }
        }
        let (right, bottom) = (r.x + r.w, r.y + r.h);
        let sides = [
            (l - r.x, e - r.x, r.w, r.h, Rect::new(e, r.y, right - e, r.h)),
            (right - e, right - l, r.w, r.h, Rect::new(r.x, r.y, l - r.x, r.h)),
            (t - r.y, b - r.y, r.h, r.w, Rect::new(r.x, b, r.w, bottom - b)),
            (bottom - b, bottom - t, r.h, r.w, Rect::new(r.x, r.y, r.w, t - r.y)),
        ];
        // In the middle of the monitor there is no strip that would be worth it.
        let good = sides.into_iter().filter(|s| s.0 <= ICON && s.1 > 0 && s.1 * 2 <= s.2);
        good.min_by_key(|s| s.1 as i64 * s.3 as i64).map_or(r, |s| s.4)
    }
    /// Called about 60 times a second: maximized windows follow when the dock or the Clip takes more or less room.
    pub fn room_tick(&mut self) {
        if self.screens.is_empty() || self.drag.is_some() || self.locked() {
            return;
        }
        let now = self.area(self.main_screen);
        if self.fitted.replace(now).is_some_and(|r| r != now) {
            self.rescue_windows(&Default::default());
            self.dirty = true;
        }
    }
    /// The dock is dragged to this height; it snaps to the upper and the lower edge.
    pub fn move_dock(&mut self, x: i32, top: i32) {
        let b = self.base();
        self.dock_left = x < b.x + b.w / 2;
        self.dock_y = i32::MAX / 2;
        let (low, want) = (self.dock_top(), top - b.y);
        self.dock_y = if want < 12 {
            0
        } else if want > low - 12 {
            low
        } else {
            want
        };
        self.dock_y = self.dock_top();
        self.dirty = true;
    }
    /// The guest does not count, it makes room: call seat_guest(None) afterwards.
    pub fn slot_free(&self, slot: i32) -> bool {
        self.dock.iter().all(|d| d.slot != slot || d.app_id == GUEST || d.col > 0 || d.home != Home::Dock) && self.drawers.iter().all(|d| d.slot != slot)
    }
    pub fn free_slot(&self) -> Option<i32> {
        let r = self.dock_slots();
        (1..r.end).chain((r.start..0).rev()).find(|s| self.slot_free(*s))
    }
    pub fn drawer(&self, slot: i32) -> Option<&Drawer> {
        self.drawers.iter().find(|d| d.slot == slot)
    }
    /// Number of places used in a drawer.
    fn drawer_len(&self, slot: i32) -> i32 {
        self.dock.iter().filter(|i| i.home == Home::Dock && i.slot == slot).map(|i| i.col).max().unwrap_or(0)
    }
    /// Is the dock or Clip it belongs to switched on?
    pub fn housed(&self, i: &DockItem) -> bool {
        if i.home == Home::Dock {
            self.dock_on()
        } else {
            self.clip_pos().is_some()
        }
    }
    pub fn item_pos(&self, i: &DockItem) -> Option<(i32, i32)> {
        match i.home {
            Home::Dock => Some(match self.previewed() {
                Some(r) if r.drawer == Some(i.slot) && i.col > 0 => self.dock_pos(i.slot, r.to(i.col)),
                // The guest steps down for whatever takes its place.
                Some(r) if i.app_id == GUEST => self.dock_pos(i.slot + i32::from(r.drawer.is_none() && r.moves.iter().any(|m| m.1 == i.slot)), 0),
                _ => self.dock_pos(self.shown_slot(i.slot), i.col),
            }),
            Home::Clip(_) => self.clip_pos().map(|p| self.clip_place(p, i.col, i.slot)),
        }
    }
    /// Is this item on screen, or folded away in a drawer or the Clip?
    pub fn dock_shown(&self, i: &DockItem) -> bool {
        if !self.housed(i) {
            return false;
        }
        if let Home::Clip(ws) = i.home {
            return self.clip_open && ws.is_none_or(|w| w == self.ws);
        }
        i.col == 0 || (self.drawer(i.slot).is_some_and(|d| d.open) && !self.cfg.flag("DisableDrawers"))
    }
    fn drawer_rect(&self, slot: i32) -> Rect {
        let (n, (x, y)) = (self.drawer_len(slot), self.dock_pos(slot, 0));
        Rect::new(if self.dock_left { x } else { x - n * ICON }, y, (n + 1) * ICON, ICON)
    }

    pub fn clip_pos(&self) -> Option<(i32, i32)> {
        if self.cfg.flag("DisableClip") {
            return None;
        }
        let (b, (x, y)) = (self.clip_range(), self.clip_edge());
        let (x, y) = (self.base().x + if x < 0 { self.base().w + x } else { x }, b.y + if y < 0 { b.h + y } else { y });
        // Its icons stay on the monitor, also on a smaller one, and folded ones have room to unfold.
        let used = |f: &dyn Fn(&DockItem) -> i32| {
            let l = || self.dock.iter().filter(|d| d.home != Home::Dock).map(f).chain([0]);
            (l().min().unwrap_or(0) * ICON, l().max().unwrap_or(0) * ICON)
        };
        let (dx, dy) = self.clip_dir();
        let (cols, rows) = (used(&|d| d.col * dx), used(&|d| d.slot * dy));
        let fit = |p: i32, lo: i32, len: i32, u: (i32, i32)| {
            let hi = lo + (len - ICON).max(0);
            p.min(hi - u.1).max(lo - u.0).clamp(lo, hi)
        };
        Some((fit(x, b.x, b.w, cols), fit(y, b.y, b.h, rows)))
    }
    /// Where it was put, in relation to the nearest edges: negative numbers count from the right and from the bottom.
    fn clip_edge(&self) -> (i32, i32) {
        self.clip_at.unwrap_or(self.clip_corner())
    }
    fn clip_corner(&self) -> (i32, i32) {
        (if self.dock_left && self.dock_on() { -ICON } else { 0 }, 0)
    }
    /// The main monitor without the column of the dock
    fn clip_range(&self) -> Rect {
        let mut b = self.base();
        if self.dock_on() {
            b.w -= ICON;
            b.x += if self.dock_left { ICON } else { 0 };
        }
        b
    }
    /// The Clip is dragged here; it snaps to the edges.
    pub fn move_clip(&mut self, x: i32, y: i32) {
        let (b, r) = (self.base(), self.clip_range());
        let snap = |p: i32, lo: i32, len: i32| {
            let hi = lo + (len - ICON).max(0);
            if p < lo + 12 {
                lo
            } else if p > hi - 12 {
                hi
            } else {
                p
            }
        };
        let (x, y) = (snap(x, r.x, r.w) - b.x, snap(y, r.y, r.h) - b.y);
        let edge = |p: i32, len: i32| if p + ICON / 2 >= len / 2 { (p - len).min(-1) } else { p };
        let at = (edge(x, b.w), edge(y, b.h));
        // In its corner it changes sides with the dock, as long as nobody moves it.
        self.clip_at = (at != self.clip_corner()).then_some(at);
        self.dirty = true;
    }

    pub fn dock_hit(&self, x: i32, y: i32) -> Option<Hit> {
        let at = |(tx, ty): (i32, i32)| Rect::new(tx, ty, ICON, ICON).has(x, y);
        if let Some((cx, cy)) = self.clip_pos().filter(|p| at(*p)) {
            // The corners of the Clip are its two buttons.
            let (x, y) = (x - cx, y - cy);
            return Some(Hit::Clip(if x - y > ICON - 25 {
                1
            } else if y - x > ICON - 25 {
                -1
            } else {
                0
            }));
        }
        if self.dock_on() && at(self.dock_pos(0, 0)) {
            return Some(Hit::Tile(Tile::Logo));
        }
        if self.dock_on() && !self.cfg.flag("DisableDrawers") {
            if let Some(d) = self.drawers.iter().find(|d| at(self.dock_pos(d.slot, 0))) {
                return Some(Hit::Tile(Tile::Drawer(d.slot)));
            }
        }
        let i = self.dock.iter().position(|i| self.dock_shown(i) && self.item_pos(i).is_some_and(at))?;
        Some(Hit::Tile(Tile::Dock(i)))
    }

    /// Do running programs and miniwindows lie above the windows? They form one bar with the Clip.
    pub fn icons_on_top(&self) -> bool {
        self.clip_top && self.clip_pos().is_some()
    }
    /// Is this the Clip or one of its icons?
    pub fn of_clip(&self, h: &Hit) -> bool {
        match h {
            Hit::Clip(_) => true,
            Hit::Tile(Tile::Dock(i)) => self.dock.get(*i).is_some_and(|d| d.home != Home::Dock),
            _ => false,
        }
    }
    /// The application icon or miniwindow at this point, above or below the windows
    pub fn icon_hit(&self, x: i32, y: i32, top: bool) -> Option<Tile> {
        if self.icons_on_top() != top {
            return None;
        }
        self.icon_row().into_iter().find(|(_, tx, ty)| Rect::new(*tx, *ty, ICON, ICON).has(x, y)).map(|r| r.0)
    }

    /// Positions of application icons and miniwindows, starting in the corner set by IconPosition.
    pub fn icon_row(&self) -> Vec<(Tile, i32, i32)> {
        let mut t: Vec<Tile> = vec![];
        let mut ids: Vec<&Win> = self.wins.iter().filter(|w| w.mapped).collect();
        ids.sort_by_key(|w| w.id);
        for w in &ids {
            // A program at the Clip of another workspace still needs an icon here, a dockapp does not.
            let here = |d: &DockItem| w.dockapp || matches!(d.home, Home::Dock | Home::Clip(None)) || d.home == Home::Clip(Some(self.ws));
            let docked = self.dock.iter().any(|d| d.app_id == w.app_id && self.housed(d) && here(d));
            let tile = if w.dockapp { Tile::Loose(w.id) } else { Tile::App(w.app_id.clone()) };
            if !docked && !t.contains(&tile) {
                t.push(tile);
            }
        }
        if !self.cfg.flag("DisableMiniwindows") {
            t.extend(ids.iter().filter(|w| w.mini && !w.hidden && (w.omni || w.ws == self.ws)).map(|w| Tile::Mini(w.id)));
        }
        // Miniwindows belong to the Clip, wherever it is.
        let at_clip = self.clip_pos().is_some();
        let (minis, t): (Vec<Tile>, Vec<Tile>) = t.into_iter().partition(|t| at_clip && matches!(t, Tile::Mini(_)));
        let p = self.cfg.st("IconPosition").as_bytes();
        let (top, right, vert) = (p.first() == Some(&b't'), p.get(1) == Some(&b'r'), p.get(2) == Some(&b'v'));
        let (m, cols, rows) = (self.base(), (self.base().w / ICON).max(1), (self.base().h / ICON).max(1));
        let clip = self.clip_pos();
        let cells = (0..cols * rows).map(|n| if vert { (n / rows, n % rows) } else { (n % cols, n / cols) }).map(|(c, r)| {
            let x = if right { m.x + m.w - ICON * (c + 1) } else { m.x + ICON * c };
            (x, if top { m.y + ICON * r } else { m.y + m.h - ICON * (r + 1) })
        });
        // The dock column and the Clip are taken.
        let dx = self.dock_x();
        let kept = self.clip_icons();
        let free = cells.filter(|(x, y)| {
            let dock = self.dock_on() && (*x - dx).abs() < ICON;
            !dock && clip.iter().chain(&kept).all(|c| (x - c.0).abs() >= ICON || (y - c.1).abs() >= ICON)
        });
        // Running programs come first, the miniwindows go on behind them.
        let apps: Vec<(Tile, (i32, i32))> = t.into_iter().zip(free).collect();
        let beside = self.beside_icons(minis.len(), &apps.iter().map(|a| a.1).collect::<Vec<_>>());
        minis.into_iter().zip(beside).chain(apps).map(|(t, (x, y))| (t, x, y)).collect()
    }
    /// Where the icons at the Clip are that can be seen
    fn clip_icons(&self) -> Vec<(i32, i32)> {
        self.dock.iter().filter(|d| d.home != Home::Dock && self.dock_shown(d)).filter_map(|d| self.item_pos(d)).collect()
    }
    /// Places for `n` miniwindows: they go on where the icons of the Clip end, in the same direction.
    /// Without icons they follow the edge of the monitor. What does not fit goes into the next line.
    /// The places in `taken` belong to running programs.
    fn beside_icons(&self, n: usize, taken: &[(i32, i32)]) -> Vec<(i32, i32)> {
        let Some((cx, cy)) = self.clip_pos().filter(|_| n > 0) else { return vec![] };
        let (b, (dx, dy), mut used) = (self.base(), self.clip_dir(), self.clip_icons());
        let row = used.iter().filter(|p| p.1 == cy).count();
        let column = used.iter().filter(|p| p.0 == cx).count();
        let side = cx - b.x < ICON || b.x + b.w - ICON - cx < ICON;
        let side = side || self.dock_on() && (cx - self.dock_x()).abs() < 2 * ICON;
        let bottom = b.y + b.h - ICON - cy < ICON;
        // The room kept free beside the Clip is a column there, see `beside_clip`.
        let down = if row == column { side && (!bottom || self.clip_keep) } else { column > row };
        used.push((cx, cy));
        used.extend(taken);
        let (cols, rows) = (b.w / ICON + 1, b.h / ICON + 1);
        let cells = (0..cols * rows).map(|n| if down { (n / rows, n % rows) } else { (n % cols, n / cols) }).map(|(c, r)| (cx + c * ICON * dx, cy + r * ICON * dy));
        let free = cells.filter(|(x, y)| {
            let inside = *x >= b.x && *y >= b.y && x + ICON <= b.x + b.w && y + ICON <= b.y + b.h;
            let dock = self.dock_on() && (x - self.dock_x()).abs() < ICON;
            inside && !dock && used.iter().all(|u| (x - u.0).abs() >= ICON || (y - u.1).abs() >= ICON)
        });
        free.take(n).collect()
    }

    /// Window shown inside a tile.
    pub fn tile_win(&self, t: &Tile) -> Option<&Win> {
        match t {
            Tile::Dock(i) => {
                let a = &self.dock.get(*i)?.app_id;
                self.wins.iter().find(|w| w.dockapp && w.mapped && &w.app_id == a)
            }
            Tile::Loose(id) => self.win(*id),
            _ => None,
        }
    }

    pub fn tile_pos(&self, t: &Tile) -> Option<(i32, i32)> {
        match t {
            Tile::Logo => Some(self.dock_pos(0, 0)),
            Tile::Drawer(s) => Some(self.dock_pos(self.shown_slot(*s), 0)),
            Tile::Dock(i) => self.dock.get(*i).and_then(|d| self.item_pos(d)),
            t => self.icon_row().into_iter().find(|r| r.0 == *t).map(|r| (r.1, r.2)),
        }
    }

    // ---- actions -------------------------------------------------------------------------

    /// The place in the dock or in a drawer that belongs to this point.
    fn drop_spot(&self, t: &Tile, x: i32, y: i32) -> Option<(i32, i32)> {
        let m = self.base();
        if !self.dock_on() || !m.has(x, y) {
            return None;
        }
        let slot = (y - m.y - self.dock_top()).div_euclid(ICON);
        let dist = if self.dock_left { x - m.x } else { m.x + m.w - 1 - x };
        if let (Some(d), false) = (self.drawer(slot).filter(|_| !self.cfg.flag("DisableDrawers")), matches!(t, Tile::Drawer(_))) {
            let len = self.drawer_len(slot);
            let col = dist / ICON;
            if col == 0 || (d.open && dist < (len + 1) * ICON + ICON / 2) {
                let free = |c: &i32| !self.taken(t, Some(slot), *c);
                return Some((slot, if col == 0 { (1..).find(free).unwrap_or(len + 1) } else { col.min(len + 1) }));
            }
        }
        (dist < ICON + ICON / 2).then_some((slot, 0))
    }

    /// Is a place in this drawer, or in the dock itself, used by something other than `t`? The guest makes room anyway.
    fn taken(&self, t: &Tile, drawer: Option<i32>, p: i32) -> bool {
        let at = |d: &DockItem| drawer.map_or((d.slot, d.col) == (p, 0), |s| (d.slot, d.col) == (s, p));
        self.dock.iter().enumerate().any(|(k, d)| d.home == Home::Dock && d.app_id != GUEST && *t != Tile::Dock(k) && at(d))
            || (drawer.is_none() && *t != Tile::Drawer(p) && self.drawer(p).is_some())
    }

    /// What has to move so that `t` fits in here. Returns None if there is no place.
    /// The neighbours close up towards the place it came from, so the order stays and no new gap appears.
    fn room(&self, t: &Tile, (slot, col): (i32, i32)) -> Option<Room> {
        let drawer = (col > 0).then_some(slot);
        let at = if col > 0 { col } else { slot };
        let range = self.dock_slots();
        // The topmost tile of the dock keeps its place, the others jump over it.
        let place = |p: i32| if drawer.is_some() { p > 0 } else { p != 0 && range.contains(&p) };
        let next = |p: i32, dir: i32| if drawer.is_none() && p + dir == 0 { dir } else { p + dir };
        if !place(at) {
            return None;
        }
        let push = |dir: i32| {
            let (mut p, mut moves) = (at, vec![]);
            while self.taken(t, drawer, p) {
                let q = next(p, dir);
                if !place(q) {
                    return None;
                }
                moves.push((p, q));
                p = q;
            }
            Some(moves)
        };
        let own = match t {
            Tile::Dock(i) => self.dock.get(*i).filter(|d| d.home == Home::Dock && (d.col > 0) == (col > 0) && (col == 0 || d.slot == slot)).map(|d| if col > 0 { d.col } else { d.slot }),
            Tile::Drawer(s) if col == 0 => Some(*s),
            _ => None,
        };
        let moves = match own {
            Some(o) => push((o - at).signum()),
            // From elsewhere: to the nearest gap, if possible without sending something past the topmost tile.
            None => [push(1), push(-1)].into_iter().flatten().min_by_key(|m| (m.iter().any(|(a, b)| a.signum() != b.signum()), m.len())),
        }?;
        Some(Room { drawer, moves })
    }

    /// While a tile is dragged over the dock, the others show where it would go.
    pub fn preview(&mut self, t: &Tile, x: i32, y: i32) {
        let fits = matches!(t, Tile::Dock(_) | Tile::App(_) | Tile::Loose(_) | Tile::Drawer(_)) && !self.is_guest(t) && self.clip_spot(t, x, y).is_none();
        self.room = if fits { self.drop_spot(t, x, y).and_then(|p| self.room(t, p)) } else { None };
    }
    fn previewed(&self) -> Option<&Room> {
        self.room.as_ref().filter(|_| matches!(self.drag, Some(Drag::Tile { moved: true, .. })))
    }
    /// Where a tile of the dock itself is shown at the moment
    pub fn shown_slot(&self, slot: i32) -> i32 {
        self.previewed().filter(|r| r.drawer.is_none()).map_or(slot, |r| r.to(slot))
    }
    fn is_guest(&self, t: &Tile) -> bool {
        matches!(t, Tile::Dock(i) if self.dock.get(*i).is_some_and(|d| d.app_id == GUEST))
    }

    /// A tile was dropped here. Returns false if this is not part of the dock.
    pub fn drop_tile(&mut self, t: &Tile, x: i32, y: i32) -> bool {
        if self.is_guest(t) || self.drop_on_clip(t, x, y) {
            return true;
        }
        let Some((slot, col)) = self.drop_spot(t, x, y) else { return false };
        // Without a place everything stays as it was.
        self.dock_tile(t, slot, col);
        true
    }

    /// Puts a tile into the dock or a drawer; what is there makes room. Returns false if there is no place.
    pub fn dock_tile(&mut self, t: &Tile, slot: i32, col: i32) -> bool {
        let Some(room) = self.room(t, (slot, col)) else { return false };
        let new = self.new_item(t);
        if !matches!(t, Tile::Dock(_) | Tile::Drawer(_)) && new.is_none() {
            return false;
        }
        // A drawer is nowhere while the others move, with all it contains.
        let shift = |p: i32| if *t == Tile::Drawer(p) { slot } else { room.to(p) };
        for (k, d) in self.dock.iter_mut().enumerate().filter(|(_, d)| d.home == Home::Dock && d.app_id != GUEST) {
            match room.drawer {
                _ if *t == Tile::Dock(k) => {}
                None => d.slot = shift(d.slot),
                Some(s) if d.slot == s && d.col > 0 => d.col = room.to(d.col),
                _ => {}
            }
        }
        if room.drawer.is_none() {
            self.drawers.iter_mut().for_each(|d| d.slot = shift(d.slot));
        }
        match (t, new) {
            (Tile::Dock(i), _) => (self.dock[*i].home, self.dock[*i].slot, self.dock[*i].col) = (Home::Dock, slot, col),
            (_, Some(d)) => self.dock.push(DockItem { slot, col, ..d }),
            _ => {}
        }
        self.seat_guest(None);
        self.save_state();
        self.dirty = true;
        true
    }

    /// What to keep of a program or dockapp that is not in the dock yet
    fn new_item(&self, t: &Tile) -> Option<DockItem> {
        match t {
            Tile::App(a) => {
                let cmd = desktop::find_entry(&self.apps, a).map(|e| self.start_command(e)).or_else(|| Some(self.wins.iter().find(|w| &w.app_id == a)?.cmd.clone()));
                Some(DockItem { app_id: a.clone(), cmd: cmd.unwrap_or_default(), ..Default::default() })
            }
            Tile::Loose(id) => self.win(*id).map(|w| DockItem { app_id: w.app_id.clone(), cmd: w.cmd.clone(), auto: true, ..Default::default() }),
            _ => None,
        }
    }

    // ---- icons at the Clip ---------------------------------------------------------------

    /// They grow away from the nearest edges of the monitor: to the right or left, down or up.
    fn clip_dir(&self) -> (i32, i32) {
        let (x, y) = self.clip_edge();
        (if x < 0 { -1 } else { 1 }, if y < 0 { -1 } else { 1 })
    }
    /// Position of an icon, with the Clip at `p`
    fn clip_place(&self, p: (i32, i32), col: i32, slot: i32) -> (i32, i32) {
        let (dx, dy) = self.clip_dir();
        (p.0 + col * ICON * dx, p.1 + slot * ICON * dy)
    }

    /// Is there an icon at this distance from the Clip on that workspace (or on any)?
    fn clip_taken(&self, col: i32, slot: i32, ws: Option<usize>, except: Option<usize>) -> bool {
        self.dock.iter().enumerate().any(|(k, i)| match i.home {
            Home::Clip(w) => Some(k) != except && (i.col, i.slot) == (col, slot) && (w.is_none() || ws.is_none() || w == ws),
            Home::Dock => false,
        })
    }

    fn clip_fits(&self, col: i32, slot: i32) -> bool {
        let (b, Some(p)) = (self.base(), self.clip_pos()) else { return false };
        let (x, y) = self.clip_place(p, col, slot);
        let dock = self.dock_on() && (x - self.dock_x()).abs() < ICON;
        (col, slot) != (0, 0) && !dock && x >= b.x && y >= b.y && x + ICON <= b.x + b.w && y + ICON <= b.y + b.h
    }

    /// The first free place, below the Clip if possible: windows leave that column free.
    fn clip_free(&self, ws: Option<usize>, except: Option<usize>) -> Option<(i32, i32)> {
        let (w, h) = (self.base().w / ICON, self.base().h / ICON);
        let both = |n: i32| (0..n).chain((1 - n..0).rev());
        both(w).flat_map(|c| both(h).map(move |s| (c, s))).find(|(c, s)| self.clip_fits(*c, *s) && !self.clip_taken(*c, *s, ws, except))
    }

    /// The place next to the Clip or to one of its icons that belongs to this point
    fn clip_spot(&self, t: &Tile, x: i32, y: i32) -> Option<(i32, i32)> {
        let (cx, cy) = self.clip_pos()?;
        if !matches!(t, Tile::Dock(_) | Tile::App(_) | Tile::Loose(_)) {
            return None;
        }
        let (dx, dy) = self.clip_dir();
        let at = ((x - cx).div_euclid(ICON) * dx, (y - cy).div_euclid(ICON) * dy);
        let others = self.dock.iter().enumerate().filter(|(k, i)| *t != Tile::Dock(*k) && i.home != Home::Dock && self.dock_shown(i)).map(|(_, i)| (i.col, i.slot));
        let near = std::iter::once((0, 0)).chain(others).any(|(c, s)| (c - at.0).abs() <= 1 && (s - at.1).abs() <= 1);
        (near && (at == (0, 0) || self.clip_fits(at.0, at.1))).then_some(at)
    }
    fn drop_on_clip(&mut self, t: &Tile, x: i32, y: i32) -> bool {
        let at = self.clip_spot(t, x, y);
        if at.is_some() {
            self.put_on_clip(t, at);
        }
        at.is_some()
    }

    /// Puts an icon next to the Clip; without a place, or if that is taken, to the first free one.
    pub fn put_on_clip(&mut self, t: &Tile, at: Option<(i32, i32)>) {
        let own = if let Tile::Dock(i) = t { Some(*i) } else { None };
        let ws = match own.and_then(|i| self.dock.get(i)).map(|d| d.home) {
            Some(Home::Clip(w)) => w,
            _ => Some(self.ws),
        };
        let at = at.filter(|a| self.clip_fits(a.0, a.1) && !self.clip_taken(a.0, a.1, ws, own)).or_else(|| self.clip_free(ws, own));
        let Some((col, slot)) = at else { return };
        match own {
            Some(i) if i < self.dock.len() => (self.dock[i].home, self.dock[i].col, self.dock[i].slot) = (Home::Clip(ws), col, slot),
            Some(_) => return,
            None => {
                let Some(d) = self.new_item(t) else { return };
                self.dock.push(DockItem { home: Home::Clip(ws), slot, col, ..d });
            }
        }
        self.clip_open = true;
        self.save_state();
        self.dirty = true;
    }

    /// Moves an icon of the Clip to another workspace, or shows it on all.
    pub fn clip_to(&mut self, i: usize, ws: Option<usize>) {
        let Some((col, slot)) = self.dock.get(i).map(|d| (d.col, d.slot)) else { return };
        let at = if self.clip_taken(col, slot, ws, Some(i)) { self.clip_free(ws, Some(i)) } else { Some((col, slot)) };
        if let Some((col, slot)) = at {
            (self.dock[i].home, self.dock[i].col, self.dock[i].slot) = (Home::Clip(ws), col, slot);
            self.save_state();
            self.dirty = true;
        }
    }

    pub fn clip_omni(&mut self, i: usize) {
        let all = self.dock.get(i).is_some_and(|d| d.home == Home::Clip(None));
        self.clip_to(i, all.then_some(self.ws));
    }

    /// The last workspace goes away; its icons move to the one before.
    pub fn clip_leaves(&mut self, ws: usize) {
        for i in 0..self.dock.len() {
            if self.dock[i].home == Home::Clip(Some(ws)) {
                self.clip_to(i, Some(ws - 1));
            }
        }
    }

    pub fn has_clip_icons(&self) -> bool {
        self.dock.iter().any(|d| d.home != Home::Dock)
    }

    pub fn fold_clip(&mut self) {
        if self.has_clip_icons() || !self.clip_open {
            self.clip_open = !self.clip_open;
            self.save_state();
            self.dirty = true;
        }
    }

    pub fn auto_clip(&mut self) {
        self.clip_auto = !self.clip_auto;
        self.clip_open |= !self.clip_auto;
        self.save_state();
        self.dirty = true;
    }

    /// Called about 60 times a second: unfolds under the pointer and folds when it has left.
    pub fn clip_tick(&mut self, now: Instant) {
        if !self.clip_auto || !self.menus.is_empty() || self.drag.is_some() || self.locked() {
            self.clip_since = None;
            return;
        }
        let (x, y) = (self.ptr.x.floor() as i32, self.ptr.y.floor() as i32);
        let has = |p: (i32, i32)| Rect::new(p.0, p.1, ICON, ICON).has(x, y);
        let over = self.fullscreen_on(self.main_screen).is_none()
            && (self.clip_top || self.of_clip(&self.hit(self.ptr)))
            && (self.clip_pos().is_some_and(has) || self.dock.iter().any(|d| d.home != Home::Dock && self.dock_shown(d) && self.item_pos(d).is_some_and(has)));
        if over == self.clip_open {
            self.clip_since = None;
            return;
        }
        let ms = if over { self.cfg.num("ClipAutoexpandDelay", 600) } else { self.cfg.num("ClipAutocollapseDelay", 1000) };
        if self.clip_since.get_or_insert(now).elapsed().as_millis() as i64 >= ms as i64 {
            self.clip_open = over;
            self.clip_since = None;
            self.dirty = true;
        }
    }

    pub fn undock(&mut self, i: usize) {
        if i < self.dock.len() {
            self.dock.remove(i);
            self.seat_guest(None);
            self.save_state();
            self.dirty = true;
        }
    }

    pub fn add_drawer(&mut self) {
        if let Some(slot) = self.free_slot() {
            self.drawers.push(Drawer { slot, open: true, auto: false });
            self.seat_guest(None);
            self.save_state();
            self.dirty = true;
        }
    }

    /// Only empty drawers go away, so no icon is lost by accident.
    pub fn remove_drawer(&mut self, slot: i32) {
        if self.drawer_len(slot) == 0 {
            self.drawers.retain(|d| d.slot != slot);
            self.save_state();
            self.dirty = true;
        }
    }

    pub fn with_drawer(&mut self, slot: i32, f: impl FnOnce(&mut Drawer)) {
        if let Some(d) = self.drawers.iter_mut().find(|d| d.slot == slot) {
            f(d);
            self.save_state();
            self.dirty = true;
        }
    }

    /// Drawers that open by themselves follow the pointer.
    pub fn hover_drawers(&mut self, p: Point<f64, Logical>) {
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        for k in 0..self.drawers.len() {
            let d = &self.drawers[k];
            if !d.auto || !self.menus.is_empty() {
                continue;
            }
            let (tx, ty) = self.dock_pos(d.slot, 0);
            let open = if d.open { self.drawer_rect(d.slot).has(x, y) } else { Rect::new(tx, ty, ICON, ICON).has(x, y) };
            if open != d.open {
                self.drawers[k].open = open;
                self.dirty = true;
            }
        }
    }

    pub fn launch(&mut self, dock: usize) {
        if let Some(d) = self.dock.get_mut(dock) {
            if d.cmd.is_empty() {
                return;
            }
            d.launched = Some(Instant::now());
            let c = d.cmd.clone();
            self.spawn_watched(&c);
        }
        self.dirty = true;
    }

    /// Starts everything that belongs to the session, once.
    pub fn autostart(&mut self) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        if self.greeter.is_some() {
            return self.start_greeter();
        }
        self.export_env();
        self.watch_sleep();
        for i in 0..self.dock.len() {
            if self.dock[i].auto {
                self.launch(i);
            }
        }
        if self.is_drm() {
            // Inside another desktop, that one does both.
            self.spawn(AGENTS);
            self.spawn(KEYRING);
            if self.cfg.flag("Volumes") {
                let p = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("wmvolume"))).filter(|p| p.is_file());
                if let Some(p) = p {
                    self.spawn(&format!("exec {}", shell_quote(&p.to_string_lossy())));
                }
            }
        }
        self.restore_session();
        let f = user_root().join("Library/WindowMaker/autostart");
        if f.is_file() {
            self.spawn(&format!("exec {}", shell_quote(&f.to_string_lossy())));
        }
        // Inside another desktop that one has started them. Tests ask for it.
        if self.cfg.flag("XdgAutostart") && (self.is_drm() || std::env::var_os("WMAKER_TEST_AUTOSTART").is_some()) {
            let have: Vec<String> = self.dock.iter().filter(|d| d.auto).map(|d| d.cmd.clone()).collect();
            for c in crate::autostart::commands(&have) {
                self.spawn(&c);
            }
        }
        for e in std::mem::take(&mut self.exec) {
            self.spawn(&e);
        }
    }

    /// Lets services started by systemd and D-Bus find this session. A nested instance must not:
    /// it would redirect the desktop around it.
    fn export_env(&mut self) {
        if self.is_drm() {
            // Portals left from another desktop would go on with its settings; they start again when needed.
            // Patterns, as systemctl stops nothing at all when one of several names does not exist.
            // The target tells user services that a graphical session is running.
            self.spawn(
                // Without systemd (OpenRC) D-Bus starts the portals itself and only needs the environment.
                "[ -d /run/systemd/system ] && s=--systemd; dbus-update-activation-environment $s WAYLAND_DISPLAY DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_DESKTOP XDG_SESSION_TYPE XDG_MENU_PREFIX QT_QPA_PLATFORMTHEME XCURSOR_THEME XDG_CONFIG_DIRS TERMINAL; \
                 [ -n \"$s\" ] && { systemctl --user stop 'xdg-desktop-portal*.service' 'plasma-xdg-desktop-portal*.service'; systemctl --user start wmaker-alya-session.target; } 2>/dev/null",
            );
        }
    }

    pub fn expire_launches(&mut self) {
        for d in &mut self.dock {
            if d.launched.is_some_and(|t| t.elapsed() > Duration::from_secs(10)) {
                d.launched = None;
                self.dirty = true;
            }
        }
    }
}
