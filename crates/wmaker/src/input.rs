//! Mouse and keyboard, following Window Maker's bindings.
use crate::backend::Backend;
use crate::config::{KeyAct, Mods};
use crate::draw::ICON;
use crate::menu::{item, Act};
use crate::state::{tr, Drag, Hit, Part, Rect, State, Switcher, Tile};
use smithay::backend::input::{Axis, AxisSource, ButtonState, InputTime, KeyState, Keycode};
use smithay::input::keyboard::{xkb, FilterResult, Keysym};
use smithay::input::pointer::{AxisFrame, ButtonEvent, CursorIcon, MotionEvent, PointerHandle, RelativeMotionEvent};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::pointer_constraints::{with_pointer_constraint, PointerConstraint};
use std::time::{Duration, Instant};

pub const LEFT: u32 = 0x110;
pub const RIGHT: u32 = 0x111;
pub const MIDDLE: u32 = 0x112;

impl State {
    pub fn mods(&self) -> Mods {
        self.seat.get_keyboard().map(|k| Mods::from(&k.modifier_state())).unwrap_or_default()
    }

    /// The pointer is at `p`, as tablets and the surrounding desktop report it.
    pub fn motion(&mut self, p: Point<f64, Logical>, time: InputTime) {
        let d = self.raw.replace(p).map_or((0.0, 0.0).into(), |r| p - r);
        self.move_to(p, d, d, time);
    }
    pub fn motion_rel(&mut self, d: Point<f64, Logical>, unaccel: Point<f64, Logical>, time: InputTime) {
        self.move_to(self.ptr + d, d, unaccel, time);
    }

    pub fn move_to(&mut self, p: Point<f64, Logical>, delta: Point<f64, Logical>, delta_unaccel: Point<f64, Logical>, time: InputTime) {
        if self.saver_motion(delta) {
            return;
        }
        self.activity();
        let Some(ptr) = self.seat.get_pointer() else { return };
        let old = self.ptr;
        let mut p = self.clamp(p);
        let free = self.drag.is_none() && !ptr.is_grabbed();
        if self.drag.is_none() {
            let under = self.pointer_target(&self.hit(old));
            if delta != Point::from((0.0, 0.0)) {
                ptr.relative_motion(self, under.clone(), &RelativeMotionEvent { delta, delta_unaccel, time });
            }
            // Games hold the pointer in place or inside their window.
            if let Some((s, org)) = under.filter(|_| free || ptr.is_grabbed()) {
                let held = with_pointer_constraint(&s, &ptr, |c| {
                    let c = c.filter(|c| c.is_active())?;
                    let region = c.region().cloned();
                    if region.as_ref().is_some_and(|r| !r.contains((old - org).to_i32_round())) {
                        return None;
                    }
                    Some((matches!(&*c, PointerConstraint::Locked(_)), region))
                });
                match held {
                    Some((true, _)) => return ptr.frame(self),
                    Some((false, region)) => {
                        let inside = |s2: &State, q: Point<f64, Logical>| {
                            let q_ok = region.as_ref().is_none_or(|r| r.contains((q - org).to_i32_round()));
                            q_ok && s2.pointer_target(&s2.hit(q)).is_some_and(|t| t.0 == s)
                        };
                        // Along the edge the other direction stays free.
                        p = [p, (p.x, old.y).into(), (old.x, p.y).into()].into_iter().find(|q| inside(self, *q)).unwrap_or(old);
                    }
                    None => {}
                }
            }
        }
        self.ptr = p;
        // The frame around what would be photographed follows.
        self.dirty |= self.shot.is_some();
        if self.locked() {
            self.focus_lock();
        }
        if self.panel.is_none() && self.switcher.is_none() && self.osd.is_none() && self.level.is_none() {
            self.at = self.here();
        }
        let mut target = None;
        if self.drag.is_some() {
            self.drag_motion();
        } else {
            let h = self.hit(p);
            if free {
                match h {
                    Hit::Menu(l, r) => self.menu_hover(l, r),
                    _ => {
                        if let Some(m) = self.menus.last_mut().filter(|m| m.sel.is_some()) {
                            m.sel = None;
                            self.dirty = true;
                        }
                    }
                }
                if !self.locked() {
                    self.hover_drawers(p);
                }
                self.hover_focus(&h);
            }
            target = self.pointer_target(&h);
        }
        if self.is_drm() || self.dnd_icon.is_some() || matches!(self.cursor, smithay::input::pointer::CursorImageStatus::Surface(_)) {
            // Only the monitors the pointer left or entered need a new frame.
            for q in [old, p] {
                let i = self.screen_at(q.x as i32, q.y as i32);
                if let Some(s) = self.screens.get_mut(i) {
                    s.dirty = true;
                }
            }
        }
        self.point_at(target.clone(), time);
        if let Some((s, org)) = target.filter(|_| free) {
            self.constrain(&s, p - org);
        }
        self.hover_corner();
    }

    /// Tells the clients where the pointer is.
    fn point_at(&mut self, target: Option<(WlSurface, Point<f64, Logical>)>, time: InputTime) {
        let Some(ptr) = self.seat.get_pointer() else { return };
        let fresh = target.is_some() && ptr.current_focus() != target.as_ref().map(|t| t.0.clone());
        // X11 programs ignore a click that follows directly on entering, without any motion.
        for _ in 0..if fresh { 2 } else { 1 } {
            ptr.motion(self, target.clone(), &MotionEvent { location: self.ptr, serial: SERIAL_COUNTER.next_serial(), time });
            ptr.frame(self);
        }
    }

    /// Switches on a lock or confinement the surface under the pointer asked for.
    pub fn constrain(&mut self, s: &WlSurface, at: Point<f64, Logical>) {
        let Some(ptr) = self.seat.get_pointer() else { return };
        // Only the window the user works with may hold the pointer.
        let ok = self.focused.and_then(|f| self.win(f)).and_then(|w| w.surface()).is_some_and(|f| root_of(s) == f);
        with_pointer_constraint(s, &ptr, |c| {
            if let Some(c) = c.filter(|c| ok && !c.is_active() && c.region().is_none_or(|r| r.contains(at.to_i32_round()))) {
                c.activate();
            }
        });
    }

    /// A game may hold the pointer only as long as it has the focus. After Alt+Tab the pointer comes along to the
    /// new window, and back to its old place with the game.
    pub fn release_pointer(&mut self) {
        let Some(ptr) = self.seat.get_pointer() else { return };
        let now = self.focused.and_then(|f| self.win(f)).and_then(|w| w.surface());
        let mut to = None;
        if let Some(s) = ptr.current_focus().filter(|s| now.as_ref() != Some(&root_of(s))) {
            let held = with_pointer_constraint(&s, &ptr, |c| c.filter(|c| c.is_active()).map(|c| c.deactivate()).is_some());
            if held {
                self.lock_hint = None;
                let root = root_of(&s);
                self.let_go = self.wins.iter().find(|w| w.is(&root)).map(|w| (w.id, self.ptr));
                to = self.focused.and_then(|f| self.win(f)).filter(|w| self.visible(w)).map(|w| {
                    let r = self.frame(w);
                    (r.x as f64 + r.w as f64 / 2.0, r.y as f64 + r.h as f64 / 2.0).into()
                });
            }
        }
        if let Some((_, at)) = self.let_go.filter(|l| Some(l.0) == self.focused) {
            self.let_go = None;
            to = Some(at);
        }
        let here = self.pointer_target(&self.hit(self.ptr)).map(|t| root_of(&t.0));
        if let Some(p) = to.filter(|_| self.drag.is_none() && (here.is_none() || here != now)) {
            self.move_to(p, (0.0, 0.0).into(), (0.0, 0.0).into(), InputTime::now());
        }
    }

    /// FocusMode other than "manual": the focus follows the pointer.
    fn hover_focus(&mut self, h: &Hit) {
        let now = match h {
            Hit::Win(id, _) => Some(*id),
            _ => None,
        };
        if std::mem::replace(&mut self.hover, now) == now || matches!(self.cfg.st("FocusMode").to_ascii_lowercase().as_str(), "manual" | "clicktofocus" | "") {
            return;
        }
        if let Some(id) = now.filter(|i| self.focused != Some(*i) && self.menus.is_empty() && self.switcher.is_none()) {
            self.set_focus(Some(id));
            let ms = self.cfg.num("RaiseDelay", 0);
            if ms > 0 {
                self.raise_at = Some((id, Instant::now() + Duration::from_millis(ms as u64)));
            }
        }
    }

    fn hover_corner(&mut self) {
        if !self.cfg.flag("HotCorners") || self.locked() {
            return;
        }
        let (r, e) = (self.here(), self.cfg.num("HotCornerEdge", 2).clamp(1, 50) as f64);
        let (x, y) = (self.ptr.x - r.x as f64, self.ptr.y - r.y as f64);
        let (left, right, top, bottom) = (x < e, x >= r.w as f64 - e, y < e, y >= r.h as f64 - e);
        let now = match (top, bottom, left, right) {
            (true, _, true, _) => Some(0),
            (true, _, _, true) => Some(1),
            (_, true, true, _) => Some(2),
            (_, true, _, true) => Some(3),
            _ => None,
        };
        if self.corner.map(|c| c.0) != now {
            self.corner = now.map(|n| (n, Instant::now(), false));
        }
    }

    /// Does something have to happen soon without any event? Whatever `tick` waits for belongs here.
    pub fn busy(&self) -> bool {
        let edge = || {
            let (r, y) = (self.here(), self.ptr.y as i32);
            y <= r.y + 2 || y >= r.y + r.h - 3
        };
        self.osd.is_some()
            || self.level.is_some()
            || self.held.is_some()
            || self.raise_at.is_some()
            || self.push.is_some()
            || self.shot_plan.is_some()
            || self.clip_since.is_some()
            || matches!(self.corner, Some((.., false)))
            || (self.saver.is_some() && self.asleep.is_none())
            || self.lock.as_ref().is_some_and(|l| l.confirm.is_some())
            || self.notes.shown.iter().any(|n| n.until.is_some())
            || self.share.active()
            || (!self.menus.is_empty() && edge())
            || (self.dirty && !self.is_drm())
    }

    /// Called after every event, at most about 60 times a second, and on its own only while `busy`.
    pub fn tick(&mut self) {
        self.lock_tick();
        let now = Instant::now();
        self.level_tick(now);
        self.notes_tick(now);
        self.saver_tick(now);
        self.layers_tick();
        self.shot_tick(now);
        self.clip_tick(now);
        self.room_tick();
        if self.osd.as_ref().is_some_and(|o| o.1 <= now) {
            self.osd = None;
            self.dirty = true;
        }
        if let Some((id, _)) = self.raise_at.filter(|r| r.1 <= now) {
            self.raise_at = None;
            if self.focused == Some(id) {
                self.raise(id);
            }
        }
        if let Some((n, since, false)) = self.corner {
            if since.elapsed().as_millis() as i64 >= self.cfg.num("HotCornerDelay", 250) as i64 {
                self.corner = Some((n, since, true));
                let act = self.cfg.pl.get("HotCornerActions").and_then(wmcommon::Pl::arr).and_then(|a| a.get(n)?.str()).unwrap_or("None").to_string();
                if !act.is_empty() && !act.eq_ignore_ascii_case("none") && self.drag.is_none() {
                    self.spawn(&act);
                }
            }
        }
        if let Some((d, since)) = self.push {
            if since.elapsed() > Duration::from_millis(500) {
                self.push = Some((d, now));
                if matches!(self.drag, Some(Drag::Move { moved: true, .. })) {
                    self.goto_rel(d);
                }
            }
        }
    }

    /// A program wants to move or resize its window with the button that is held. Ends its claim on the pointer.
    pub fn take_button(&mut self) -> bool {
        let Some(ptr) = self.seat.get_pointer() else { return false };
        if !self.forwarded.contains(&LEFT) || self.drag.is_some() {
            return false;
        }
        ptr.unset_grab(self, SERIAL_COUNTER.next_serial(), InputTime::now());
        true
    }

    /// Where a dragged window would snap to: its future frame and the matching maximize flags.
    pub fn snap_zone(&self) -> Option<(Rect, u8)> {
        use crate::config::{MAX_B, MAX_H, MAX_L, MAX_R, MAX_T, MAX_V};
        if !matches!(self.drag, Some(Drag::Move { moved: true, .. })) || !self.cfg.flag("WindowSnapping") {
            return None;
        }
        let (r, x, y) = (self.here(), self.ptr.x as i32, self.ptr.y as i32);
        let (e, c) = (self.cfg.num("SnapEdgeDetect", 1).max(1), self.cfg.num("SnapCornerDetect", 10).max(1));
        // Between two monitors there is no edge.
        let edge = |dx: i32, dy: i32| !self.screens.iter().any(|s| s.r.has(x + dx, y + dy));
        let near = |d: i32| (x < r.x + d, x >= r.x + r.w - d, y < r.y + d, y >= r.y + r.h - d);
        let (cl, cr, ct, cb) = near(c);
        let (l, ri, t, b) = near(e);
        let (l, ri, t, b) = (l && edge(-e, 0), ri && edge(e, 0), t && edge(0, -e), b && edge(0, e));
        let how = match () {
            _ if (l && ct) || (t && cl) => MAX_L | MAX_T,
            _ if (ri && ct) || (t && cr) => MAX_R | MAX_T,
            _ if (l && cb) || (b && cl) => MAX_L | MAX_B,
            _ if (ri && cb) || (b && cr) => MAX_R | MAX_B,
            _ if l => MAX_V | MAX_L,
            _ if ri => MAX_V | MAX_R,
            _ if t && self.cfg.flag("SnapToTopMaximizesFullscreen") => MAX_H | MAX_V,
            _ if t => MAX_H | MAX_T,
            _ if b => MAX_H | MAX_B,
            _ => return None,
        };
        let mut z = self.area(self.screen_at(x, y));
        if how & (MAX_L | MAX_R) != 0 {
            let w = z.w / 2;
            z.x += if how & MAX_R != 0 { z.w - w } else { 0 };
            z.w = w;
        }
        if how & (MAX_T | MAX_B) != 0 {
            let h = z.h / 2;
            z.y += if how & MAX_B != 0 { z.h - h } else { 0 };
            z.h = h;
        }
        Some((z, how))
    }

    /// Edges of the monitor and of other windows hold a dragged frame for a few pixels, or attract it.
    fn stick(&self, id: u32, f: Rect) -> Rect {
        let n = self.cfg.num("EdgeResistance", 30).clamp(0, 200);
        if n == 0 {
            return f;
        }
        let pull = self.cfg.flag("Attraction");
        let a = self.area(self.screen_at(self.ptr.x as i32, self.ptr.y as i32));
        let hold = |d: i32| if pull { d.abs() < n } else { d > 0 && d < n };
        let (mut dx, mut dy): (Vec<i32>, Vec<i32>) = (vec![], vec![]);
        // How far a side went beyond the edge, and the direction back.
        dx.extend([(a.x - f.x, 1), (f.x + f.w - a.x - a.w, -1)].into_iter().filter(|d| hold(d.0)).map(|d| d.0 * d.1));
        dy.extend([(a.y - f.y, 1), (f.y + f.h - a.y - a.h, -1)].into_iter().filter(|d| hold(d.0)).map(|d| d.0 * d.1));
        for o in self.wins.iter().filter(|w| w.id != id && self.visible(w)).map(|w| self.frame(w)) {
            if f.y < o.y + o.h && o.y < f.y + f.h {
                dx.extend([(f.x + f.w - o.x, -1), (o.x + o.w - f.x, 1)].into_iter().filter(|d| hold(d.0)).map(|d| d.0 * d.1));
            }
            if f.x < o.x + o.w && o.x < f.x + f.w {
                dy.extend([(f.y + f.h - o.y, -1), (o.y + o.h - f.y, 1)].into_iter().filter(|d| hold(d.0)).map(|d| d.0 * d.1));
            }
        }
        let least = |v: Vec<i32>| v.into_iter().min_by_key(|d| d.abs()).unwrap_or(0);
        Rect::new(f.x + least(dx), f.y + least(dy), f.w, f.h)
    }

    /// Cursor shape the interface wants, or None over client surfaces.
    pub fn own_cursor(&self) -> Option<CursorIcon> {
        Some(match &self.drag {
            Some(Drag::Move { moved: true, .. } | Drag::Dock { moved: true, .. } | Drag::ClipMove { moved: true, .. }) => CursorIcon::Move,
            Some(Drag::Resize { edges, .. }) => edge_cursor(*edges),
            Some(_) => CursorIcon::Default,
            None => match self.hit(self.ptr) {
                Hit::Shot => CursorIcon::Crosshair,
                h if self.pointer_target(&h).is_some() => return None,
                Hit::Win(_, Part::Left) => CursorIcon::SwResize,
                Hit::Win(_, Part::Right) => CursorIcon::SeResize,
                Hit::Win(_, Part::Bottom) => CursorIcon::SResize,
                _ => CursorIcon::Default,
            },
        })
    }

    fn drag_motion(&mut self) {
        let (x, y) = (self.ptr.x as i32, self.ptr.y as i32);
        let Some(mut d) = self.drag.take() else { return };
        self.dirty = true;
        match &mut d {
            Drag::Move { id, dx, dy, moved } => {
                let here = self.screens.get(self.screen_at(x, y)).map_or(self.main, |s| s.zone);
                let edge = self.here();
                let Some(w) = self.win_mut(*id) else { return };
                if *moved || (x - *dx - w.x).abs() + (y - *dy - w.y).abs() > 3 {
                    if !*moved && w.max != 0 {
                        // Taking a maximized window away gives its old size back.
                        if let Some(s) = w.saved.take() {
                            w.max = 0;
                            *dx = (*dx * s.w / w.size().0.max(1)).clamp(0, s.w);
                            let r = Rect::new(x - *dx, y - *dy, s.w, s.h);
                            crate::state::set_flag(w, smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized, false);
                            self.set_geometry(*id, r);
                        }
                    }
                    *moved = true;
                    let Some((f, w)) = self.win(*id).map(|w| (self.frame(w), w)) else { return };
                    let (ox, oy) = (w.x - f.x, w.y - f.y);
                    let g = self.stick(*id, Rect::new(x - *dx - ox, y - *dy - oy, f.w, f.h));
                    if let Some(w) = self.win_mut(*id) {
                        w.anchor = (None, None);
                        w.x = g.x + ox;
                        // The title bar must stay reachable.
                        w.y = (g.y + oy).clamp(here.y + oy.max(0), here.y + here.h - 4 + oy);
                    }
                    if self.screens.len() > 1 {
                        if let Some(w) = self.win(*id) {
                            self.update_output_of(w);
                        }
                    }
                    let d = if x <= edge.x { -1 } else { i32::from(x >= edge.x + edge.w - 1) };
                    let outer = d != 0 && !self.screens.iter().any(|s| s.r.has(x + d * 2, y));
                    if !outer || self.cfg.flag("DontLinkWorkspaces") {
                        self.push = None;
                    } else if self.push.map(|p| p.0) != Some(d) {
                        self.push = Some((d, Instant::now()));
                    }
                }
            }
            Drag::Resize { id, edges, start, px, py } => {
                let (ddx, ddy) = (x - *px, y - *py);
                let mut r = *start;
                if *edges & 1 != 0 {
                    r.w -= ddx;
                }
                if *edges & 2 != 0 {
                    r.w += ddx;
                }
                if *edges & 4 != 0 {
                    r.h -= ddy;
                }
                if *edges & 8 != 0 {
                    r.h += ddy;
                }
                let (min, max) = self.win(*id).map(|w| w.limits()).unwrap_or(((1, 1), (0, 0)));
                r.w = r.w.max(min.0.max(40));
                r.h = r.h.max(min.1.max(20));
                if max.0 > 0 {
                    r.w = r.w.min(max.0);
                }
                if max.1 > 0 {
                    r.h = r.h.min(max.1);
                }
                let anchor = ((*edges & 1 != 0).then_some(start.x + start.w), (*edges & 4 != 0).then_some(start.y + start.h));
                if let Some(w) = self.win_mut(*id) {
                    w.anchor = anchor;
                    if w.x11().is_some() {
                        // X11 windows have their new size at once.
                        w.x = anchor.0.map_or(w.x, |a| a - r.w);
                        w.y = anchor.1.map_or(w.y, |a| a - r.h);
                    }
                    w.configure(r.w, r.h);
                }
            }
            Drag::Button { id, part, inside } => *inside = self.hit(self.ptr) == Hit::Win(*id, *part),
            Drag::Tile { tile, px, py, moved } => {
                *moved |= !self.pinned(tile) && (x - *px).abs() + (y - *py).abs() > 6;
                if *moved {
                    self.preview(tile, x, y);
                }
            }
            Drag::Dock { px, py, dy, moved } => {
                *moved |= !self.dock_lock && (x - *px).abs() + (y - *py).abs() > 6;
                if *moved {
                    self.move_dock(x, y - *dy);
                }
            }
            Drag::Clip(_) => {}
            Drag::ClipMove { px, py, dx, dy, moved } => {
                *moved |= !self.clip_lock && (x - *px).abs() + (y - *py).abs() > 6;
                if *moved {
                    self.move_clip(x - *dx, y - *dy);
                }
            }
            Drag::Menu { level, dx, dy } => {
                if let Some(m) = self.menus.get_mut(*level) {
                    (m.x, m.y) = (x - *dx, y - *dy);
                }
            }
            Drag::Panel { dx, dy } => self.panel_off = (x + *dx, y + *dy),
        }
        self.drag = Some(d);
    }

    pub fn button(&mut self, b: u32, down: bool, time: InputTime) {
        // Letting go after the click that started the saver does not end it.
        if (self.saver.is_some() || self.asleep.is_some()) && (!down || self.wake()) {
            return;
        }
        self.activity();
        self.dirty = true;
        if self.shot.is_some() {
            return self.shot_button(b == LEFT, down);
        }
        let Some(ptr) = self.seat.get_pointer() else { return };
        let serial = SERIAL_COUNTER.next_serial();
        let state = if down { ButtonState::Pressed } else { ButtonState::Released };
        let ev = ButtonEvent { button: b, state, serial, time };
        if !down {
            if self.forwarded.remove(&b) {
                ptr.button(self, &ev);
                ptr.frame(self);
            }
            return self.release(b);
        }
        // A client popup or drag and drop is active: it decides what happens.
        if ptr.is_grabbed() {
            self.forwarded.insert(b);
            ptr.button(self, &ev);
            ptr.frame(self);
            return;
        }
        if self.drag.is_some() {
            return;
        }
        let h = self.hit(self.ptr);
        if !self.menus.is_empty() && !matches!(h, Hit::Menu(..)) {
            self.menus.clear();
            return;
        }
        let dbl = b == LEFT && self.last_click.take().is_some_and(|(o, t)| o == h && t.elapsed() < Duration::from_millis(self.cfg.dbl_ms as u64));
        if b == LEFT && !dbl {
            self.last_click = Some((h.clone(), Instant::now()));
        }
        if self.press(b, h.clone(), dbl) {
            // The window may have appeared under a pointer that did not move.
            let t = self.pointer_target(&self.hit(self.ptr));
            if t.as_ref().map(|t| &t.0) != ptr.current_focus().as_ref() {
                self.point_at(t, time);
            }
            self.forwarded.insert(b);
            ptr.button(self, &ev);
            ptr.frame(self);
        }
    }

    /// Handles a press. Returns true if the client should get it.
    fn press(&mut self, b: u32, h: Hit, dbl: bool) -> bool {
        let (x, y) = (self.ptr.x as i32, self.ptr.y as i32);
        let m = self.mods();
        let special = m == self.cfg.drag_mod;
        if !matches!(h, Hit::Layer(_)) && self.layer_focus.take().is_some() {
            self.set_focus(self.focused);
        }
        match h {
            Hit::Panel => {
                if b == LEFT {
                    self.panel_click();
                }
            }
            Hit::Shot => {}
            Hit::Note(id) => match b {
                LEFT => self.note_click(id),
                RIGHT => {
                    let mut v = vec![item(tr("Schließen", "Close"), Act::CloseNote(id)), item(tr("Alle schließen", "Close all"), Act::CloseNotes)];
                    v.extend(self.note_menu().into_iter().flatten().take(1));
                    self.open_menu(tr("Meldung", "Message"), v, x, y);
                }
                _ => self.close_note(id, 2),
            },
            Hit::Menu(l, None) => {
                if let Some(me) = self.menus.get(l) {
                    self.drag = Some(Drag::Menu { level: l, dx: x - me.x, dy: y - me.y });
                }
            }
            Hit::Menu(..) => {}
            Hit::Over(_) | Hit::Popup(_) | Hit::Locked => return true,
            Hit::Layer(s) => {
                self.layer_focus = Some(s);
                self.layers_tick();
                return true;
            }
            Hit::Win(id, part) => {
                let Some(w) = self.win(id) else { return false };
                let (wx, wy, full, (cw, ch)) = (w.x, w.y, w.full, w.size());
                if special && !full && matches!(b, LEFT | RIGHT) {
                    self.focus(Some(id));
                    if b == LEFT {
                        self.drag = Some(Drag::Move { id, dx: x - wx, dy: y - wy, moved: false });
                    } else {
                        // The corner nearest to the pointer follows it.
                        let e = if x < wx + cw / 2 { 1 } else { 2 } | if y < wy + ch / 2 { 4 } else { 8 };
                        self.start_resize(id, e);
                    }
                    return false;
                }
                let fresh = self.focused != Some(id);
                if fresh || self.wins.last().map(|w| w.id) != Some(id) {
                    self.focus(Some(id));
                }
                match (part, b) {
                    (Part::Client, _) => return !(fresh && self.cfg.flag("IgnoreFocusClick")),
                    (Part::Mini | Part::Close, LEFT) => self.drag = Some(Drag::Button { id, part, inside: true }),
                    (Part::Title, LEFT) if dbl => {
                        use crate::config::{MAX_H, MAX_V};
                        // Double click rolls up; with Control/Shift it maximizes vertically/horizontally.
                        match (m.ctrl, m.shift) {
                            (false, false) => self.shade(id),
                            (c, s) => self.maximize(id, if c { MAX_V } else { 0 } | if s { MAX_H } else { 0 }),
                        }
                    }
                    (Part::Title, LEFT) => self.drag = Some(Drag::Move { id, dx: x - wx, dy: y - wy, moved: false }),
                    (Part::Left, LEFT) => self.start_resize(id, 9),
                    (Part::Bottom, LEFT) => self.start_resize(id, 8),
                    (Part::Right, LEFT) => self.start_resize(id, 10),
                    (Part::Title | Part::Mini, RIGHT) => {
                        let (items, t) = (self.win_menu(id), self.win(id).map(|w| self.cfg.look.title_font.shrink(&w.title, 200)).unwrap_or_default());
                        self.open_menu(t, items, x, y);
                    }
                    (Part::Close, RIGHT) => self.close(id),
                    (Part::Title, MIDDLE) => self.lower(id),
                    _ => {}
                }
            }
            Hit::Tile(t) => {
                let app = self.tile_win(&t).filter(|w| w.dockapp).is_some();
                // The rim of a dockapp belongs to the dock, the surface to the dockapp.
                let rim = self.tile_pos(&t).is_some_and(|(tx, ty)| !Rect::new(tx + 3, ty + 3, ICON - 6, ICON - 6).has(x, y));
                if app && !special && !rim && b != RIGHT {
                    return true;
                }
                match b {
                    LEFT if dbl => self.tile_open(&t),
                    LEFT if t == Tile::Logo => self.drag = Some(Drag::Dock { px: x, py: y, dy: y - self.dock_pos(0, 0).1, moved: false }),
                    LEFT => self.drag = Some(Drag::Tile { tile: t, px: x, py: y, moved: false }),
                    // Only these do something with a right click of their own.
                    RIGHT
                        if app
                            && !special
                            && !rim
                            && !m.ctrl
                            && self.tile_win(&t).is_some_and(|w| {
                                matches!(
                                    w.app_id.as_str(),
                                    "dockapp.wmsystemtray" | "dockapp.wmalsamixer" | "dockapp.wmacpi" | "dockapp.wmwireless" | "dockapp.wmsound" | "dockapp.wmvolume"
                                        | "dockapp.wmgpu" | "dockapp.wmtape" | "dockapp.wmwalk" | "dockapp.wmamp" | "dockapp.wmdisk" | "dockapp.wmtemp" | "dockapp.wmmoon" | "dockapp.wmweather" | "dockapp.wmchibi"
                                )
                            }) =>
                    {
                        return true
                    }
                    RIGHT => {
                        let (title, items) = self.tile_menu(&t);
                        self.open_menu(title, items, x, y);
                    }
                    _ => {}
                }
            }
            Hit::Clip(p) => match b {
                LEFT if p != 0 => self.drag = Some(Drag::Clip(p)),
                LEFT if dbl => self.fold_clip(),
                LEFT => {
                    if let Some((cx, cy)) = self.clip_pos() {
                        self.drag = Some(Drag::ClipMove { px: x, py: y, dx: x - cx, dy: y - cy, moved: false });
                    }
                }
                RIGHT => {
                    let (t, i) = self.ws_title_menu();
                    self.open_menu(t, i, x, y);
                }
                _ => {}
            },
            Hit::Root => match b {
                RIGHT => {
                    let (t, i) = self.root_menu();
                    self.open_menu(t, i, x, y);
                }
                MIDDLE => {
                    let l = self.window_list();
                    self.open_menu(tr("Fenster", "Windows"), l, x, y);
                }
                _ => self.set_focus(None),
            },
        }
        false
    }

    fn tile_open(&mut self, t: &Tile) {
        match t {
            Tile::Logo => self.run(Act::Info),
            Tile::Drawer(_) => {}
            Tile::Mini(id) => self.activate(*id),
            Tile::App(a) => self.raise_app(&a.clone()),
            Tile::Dock(i) => {
                let Some(a) = self.dock.get(*i).map(|d| d.app_id.clone()) else { return };
                if self.running(&a) {
                    self.raise_app(&a);
                } else if self.dock[*i].launched.is_none() {
                    self.launch(*i);
                }
            }
            Tile::Loose(_) => {}
        }
    }

    fn release(&mut self, b: u32) {
        if let Hit::Menu(l, Some(r)) = self.hit(self.ptr) {
            if self.drag.is_none() {
                // Near the edge of the monitor the menu opens below the pointer. The click that opened it chooses nothing.
                let same = |p: Point<f64, Logical>| (p.x - self.ptr.x).hypot(p.y - self.ptr.y) < 6.0;
                if self.menu_from.take().is_some_and(|(p, t)| same(p) && t.elapsed() < std::time::Duration::from_millis(500)) {
                    return;
                }
                // Press, drag to an entry and let go works as well as clicking.
                return self.menu_click(l, r);
            }
        }
        if b != LEFT && !matches!(self.drag, Some(Drag::Resize { .. })) {
            return;
        }
        let (x, y) = (self.ptr.x as i32, self.ptr.y as i32);
        let snap = self.snap_zone();
        match self.drag.take() {
            Some(Drag::Button { id, part, inside: true }) => match part {
                Part::Mini => self.miniaturize(id),
                _ => self.close(id),
            },
            Some(Drag::Clip(p)) => {
                if self.hit(self.ptr) == Hit::Clip(p) {
                    self.goto_rel(p);
                }
            }
            Some(Drag::Dock { moved: true, .. } | Drag::ClipMove { moved: true, .. }) => {
                self.save_state();
                self.look_changed();
            }
            Some(Drag::Tile { tile, moved: true, .. }) => {
                if !self.drop_tile(&tile, x, y) {
                    if let Tile::Dock(i) = tile {
                        self.undock(i);
                    }
                }
            }
            // One click folds a drawer out or in.
            Some(Drag::Tile { tile: Tile::Drawer(s), .. }) => self.with_drawer(s, |d| d.open = !d.open),
            Some(Drag::Move { id, moved, .. }) => {
                self.push = None;
                // Dropping a window far outside would lose it.
                let r = self.here();
                if let Some(w) = self.win_mut(id) {
                    let cw = w.size().0;
                    w.x = w.x.clamp(r.x + 40 - cw, r.x + r.w - 40);
                    w.sync_pos();
                }
                if let Some((_, how)) = snap.filter(|_| moved) {
                    self.maximize(id, how);
                }
                self.update_outputs();
            }
            Some(Drag::Resize { .. }) => self.update_outputs(),
            Some(Drag::Panel { .. }) => self.drop_panel(),
            _ => {}
        }
    }

    /// Two or more fingers on the touchpad, for the program under the pointer. Returns None if it only woke the monitors.
    pub fn gesture(&mut self) -> Option<PointerHandle<State>> {
        if self.wake() {
            return None;
        }
        self.activity();
        self.seat.get_pointer()
    }

    /// Whole steps in a scroll event: wheel notches, or `row` pixels of finger movement. A touchpad sends more than
    /// a hundred small events a second and fine wheels parts of a notch, so the rest is kept for the next event.
    fn wheel_steps(&mut self, (amount, v120): (f64, Option<f64>), row: f64) -> i32 {
        let d = v120.filter(|d| *d != 0.0).map_or(amount / row, |d| d / 120.0);
        let now = std::time::Instant::now();
        let (rest, at) = self.wheel_rest;
        // Another direction or a new movement starts afresh
        let sum = if rest * d < 0.0 || now - at > std::time::Duration::from_millis(400) { d } else { rest + d };
        let n = (sum + sum.signum() * 0.001).trunc();
        self.wheel_rest = (sum - n, now);
        n as i32
    }

    pub fn wheel(&mut self, h: (f64, Option<f64>), v: (f64, Option<f64>), src: AxisSource, time: InputTime) {
        if self.wake() {
            return;
        }
        self.activity();
        if let Some(p) = &self.panel {
            let row = p.row();
            let d = self.wheel_steps(v, row);
            if d != 0 {
                self.panel_act(crate::panel::PAct::Scroll(d));
            }
            return;
        }
        let hit = self.hit(self.ptr);
        if v.0 != 0.0 && (matches!(hit, Hit::Clip(_)) || hit == Hit::Root && self.cfg.st("MouseWheelAction").eq_ignore_ascii_case("SwitchWorkspaces")) {
            let d = self.wheel_steps(v, 100.0);
            if d != 0 {
                self.goto_rel(d.signum());
            }
            return;
        }
        let Some(ptr) = self.seat.get_pointer() else { return };
        let mut f = AxisFrame::new(time).source(src);
        for (a, (amount, v120)) in [(Axis::Horizontal, h), (Axis::Vertical, v)] {
            if amount != 0.0 {
                f = f.value(a, amount);
                if let Some(d) = v120 {
                    f = f.v120(a, d as i32);
                }
            } else if src == AxisSource::Finger {
                f = f.stop(a);
            }
        }
        ptr.axis(self, f);
        ptr.frame(self);
    }

    pub fn key(&mut self, code: Keycode, down: bool, time: InputTime) {
        enum Got {
            Key(KeyAct),
            Panel(Keysym),
            MenuKey(Keysym),
            CancelSwitch,
            Shot(Keysym),
            Console(i32),
            Eat,
        }
        let waking = down && self.wake();
        self.activity();
        if !down && self.held.is_some_and(|h| h.0 == code.raw()) {
            self.held = None;
        }
        let Some(kb) = self.seat.get_keyboard() else { return };
        let st = if down { KeyState::Pressed } else { KeyState::Released };
        let got = kb.input(self, code, st, SERIAL_COUNTER.next_serial(), time, |s, m, h| {
            let raw = h.raw_code().raw();
            if !down {
                // Releases follow their press, or clients would see half a key stroke.
                return if s.eaten.remove(&raw) { FilterResult::Intercept(Got::Eat) } else { FilterResult::Forward };
            }
            let sym = h.modified_sym();
            let is_mod = sym.is_modifier_key();
            let drm = s.is_drm();
            let (wanted, locked, greeter) = (s.keys_wanted(), s.locked(), s.greeter.is_some());
            let mut take = |g| {
                s.eaten.insert(raw);
                FilterResult::Intercept(g)
            };
            let base = h.raw_latin_sym_or_raw_current_sym().unwrap_or(sym);
            let found = s.cfg.keys.iter().find(|(mo, k, _)| *mo == Mods::from(m) && (*k == base || *k == sym)).map(|k| k.2);
            let vt = sym.raw().wrapping_sub(xkb::keysyms::KEY_XF86Switch_VT_1);
            if vt < 12 && drm {
                take(Got::Console(vt as i32 + 1))
            } else if waking {
                take(Got::Eat)
            } else if let Some(a @ (KeyAct::Level(..) | KeyAct::Media(_))) = found.filter(|_| !greeter && !wanted) {
                take(Got::Key(a))
            } else if is_mod || locked {
                FilterResult::Forward
            } else if s.shot.is_some() {
                take(Got::Shot(sym))
            } else if let Some(a @ (KeyAct::Shot | KeyAct::ShotWindow | KeyAct::ShotPick)) = found.filter(|_| !wanted) {
                // Also with a menu or panel open, which may be what the picture is about
                take(Got::Key(a))
            } else if found == Some(KeyAct::Launcher) && matches!(s.panel, Some(crate::panel::Panel::Launch(_))) {
                take(Got::Key(KeyAct::Launcher))
            } else if s.panel.is_some() {
                take(Got::Panel(sym))
            } else if !s.menus.is_empty() {
                take(Got::MenuKey(sym))
            } else if s.switcher.is_some() && sym == Keysym::Escape {
                take(Got::CancelSwitch)
            } else if wanted {
                FilterResult::Forward
            } else if let Some(a) = found {
                take(Got::Key(a))
            } else {
                FilterResult::Forward
            }
        });
        match got {
            Some(Got::Key(a)) if self.level_key(a) => {
                // Muting does not repeat, nor do the keys for players.
                if matches!(a, KeyAct::Level(_, d) if d != 0) {
                    self.held = Some((code.raw(), a, Instant::now() + Duration::from_millis(400)));
                }
            }
            Some(Got::Key(a)) => self.key_act(a),
            Some(Got::Shot(k)) => self.shot_key(k),
            Some(Got::Panel(k)) => self.panel_key(k),
            Some(Got::MenuKey(k)) => self.menu_key(k),
            Some(Got::Console(n)) => {
                if let Some(Backend::Drm(d)) = &mut self.backend {
                    d.change_vt(n);
                }
            }
            Some(Got::CancelSwitch) => {
                self.switcher = None;
                self.dirty = true;
            }
            _ => {}
        }
        // Letting go of the modifier picks the window.
        let m = self.mods();
        if !down && self.switcher.as_ref().is_some_and(|s| !(m.alt || m.logo || m.ctrl || s.shift && m.shift)) {
            if let Some(id) = self.switcher.take().and_then(|s| s.list.get(s.sel).copied()) {
                self.activate(id);
            }
            self.dirty = true;
        }
    }

    /// Does the focused program want the window manager's shortcuts as well?
    fn keys_wanted(&self) -> bool {
        use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitorSeat;
        let f = self.focused.and_then(|f| self.win(f)).and_then(|w| w.surface());
        f.and_then(|s| self.seat.keyboard_shortcuts_inhibitor_for_surface(&s)).is_some_and(|i| i.is_active())
    }

    fn menu_key(&mut self, k: Keysym) {
        let Some(l) = self.menus.len().checked_sub(1) else { return };
        // The keyboard works on the deepest menu that has a selection.
        let l = (0..=l).rev().find(|i| self.menus[*i].sel.is_some()).unwrap_or(l);
        let n = self.menus[l].items.len();
        let sel = self.menus[l].sel;
        match k {
            Keysym::Escape => {
                self.menus.pop();
                self.dirty = true;
            }
            Keysym::Down => self.menu_hover(l, Some(sel.map_or(0, |s| (s + 1) % n))),
            Keysym::Up => self.menu_hover(l, Some(sel.map_or(n - 1, |s| (s + n - 1) % n))),
            Keysym::Right if self.menus.len() > l + 1 => self.menu_hover(l + 1, Some(0)),
            Keysym::Left if l > 0 => {
                self.menus.truncate(l + 1);
                self.menus[l].sel = None;
                self.dirty = true;
            }
            Keysym::Return | Keysym::KP_Enter => {
                if let Some(s) = sel {
                    self.menu_click(l, s);
                }
            }
            _ => {}
        }
    }

    fn key_act(&mut self, a: KeyAct) {
        self.dirty = true;
        let cur = self.focused.filter(|f| self.win(*f).is_some());
        let (x, y) = (self.ptr.x as i32, self.ptr.y as i32);
        match a {
            KeyAct::RootMenu => {
                let (t, i) = self.root_menu();
                self.open_menu(t, i, x, y);
            }
            KeyAct::WindowList => {
                let l = self.window_list();
                self.open_menu(tr("Fenster", "Windows"), l, x, y);
            }
            KeyAct::Lock => self.start_lock(),
            KeyAct::Run => self.run(Act::Run),
            KeyAct::Launcher => self.toggle_launcher(),
            KeyAct::Terminal => self.run(Act::Terminal),
            KeyAct::Files => match wmcommon::desktop::file_manager(self.cfg.st("FileManager"), &self.apps) {
                Some(c) => self.run(Act::Exec(c)),
                None => eprintln!("wmaker: no file manager is installed"),
            },
            KeyAct::Exit => self.run(Act::Exit(crate::power::Power::Logout)),
            KeyAct::NextWs => self.goto_rel(1),
            KeyAct::PrevWs => self.goto_rel(-1),
            KeyAct::Ws(n) => self.goto(n),
            KeyAct::FocusNext => self.switch(1),
            KeyAct::FocusPrev => self.switch(-1),
            KeyAct::Shot => self.screenshot(None, false, false),
            KeyAct::ShotPick => self.start_shot(false, self.cfg.flag("ScreenshotWindow")),
            KeyAct::Lucyna(film) => self.lucyna_shot(film),
            KeyAct::Saver => self.start_saver(),
            KeyAct::ClipMenu => {
                let l = self.clip_menu();
                self.open_menu(tr("Zwischenablage", "Clipboard"), l, x, y);
                self.menu_hover(0, Some(0));
            }
            KeyAct::NoteMenu => {
                if let Some(l) = self.note_menu() {
                    self.open_menu(tr("Meldungen", "Messages"), l, x, y);
                }
            }
            KeyAct::ShotWindow => {
                let r = cur.and_then(|c| self.win(c)).map(|w| self.frame(w));
                self.screenshot(r, false, false);
            }
            a => {
                let Some(id) = cur else { return };
                let (app, ws) = self.win(id).map(|w| (w.app_id.clone(), w.ws)).unwrap_or_default();
                match a {
                    KeyAct::WindowMenu => {
                        let f = self.win(id).map(|w| self.frame(w)).unwrap_or_default();
                        let i = self.win_menu(id);
                        self.open_menu(app, i, f.x, f.y + self.cfg.title_height());
                    }
                    KeyAct::Mini => self.miniaturize(id),
                    KeyAct::Hide => self.hide_app(&app, true),
                    KeyAct::HideOthers => self.hide_others(&app),
                    KeyAct::Close => self.close(id),
                    KeyAct::Max(f) => self.maximize(id, f),
                    KeyAct::Full => self.run(Act::Full(id)),
                    KeyAct::Shade => self.shade(id),
                    KeyAct::Omni => self.run(Act::Omni(id)),
                    KeyAct::Raise => self.raise(id),
                    KeyAct::Lower => self.lower(id),
                    KeyAct::MoveWs(n) => self.move_to_ws(id, n),
                    KeyAct::MoveNextWs => {
                        self.move_to_ws(id, ws + 1);
                        self.goto(ws + 1);
                    }
                    KeyAct::MovePrevWs if ws > 0 => {
                        self.move_to_ws(id, ws - 1);
                        self.goto(ws - 1);
                    }
                    _ => {}
                }
            }
        }
    }

    fn switch(&mut self, d: i32) {
        if self.switcher.is_none() {
            let mut list: Vec<u32> = self.wins.iter().rev().filter(|w| w.mapped && !w.dockapp && (w.omni || w.ws == self.ws)).map(|w| w.id).collect();
            // Start from the focused window, which need not be the topmost.
            if let Some(i) = self.focused.and_then(|f| list.iter().position(|l| *l == f)) {
                let f = list.remove(i);
                list.insert(0, f);
            }
            if list.is_empty() {
                return;
            }
            let m = self.mods();
            self.switcher = Some(Switcher { list, sel: 0, shift: m.shift && !(m.alt || m.logo || m.ctrl) });
        }
        if let Some(s) = &mut self.switcher {
            s.sel = (s.sel as i32 + d).rem_euclid(s.list.len() as i32) as usize;
        }
    }
}

fn edge_cursor(e: u8) -> CursorIcon {
    match e {
        1 => CursorIcon::WResize,
        2 => CursorIcon::EResize,
        4 => CursorIcon::NResize,
        8 => CursorIcon::SResize,
        5 => CursorIcon::NwResize,
        6 => CursorIcon::NeResize,
        9 => CursorIcon::SwResize,
        _ => CursorIcon::SeResize,
    }
}

/// The surface a subsurface or popup belongs to in the end.
pub fn root_of(s: &WlSurface) -> WlSurface {
    let mut r = s.clone();
    while let Some(p) = smithay::wayland::compositor::get_parent(&r) {
        r = p;
    }
    r
}
