//! Screen lock: while it is on, only the surfaces of the locker (normally `wmlock`) are shown and get input.
use crate::render::Piece;
use crate::state::{tr, Rect, State};
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{IsAlive, SERIAL_COUNTER};
use smithay::wayland::idle_inhibit::IdleInhibitHandler;
use smithay::wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState};
use smithay::wayland::keyboard_shortcuts_inhibit::{KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor};
use smithay::wayland::session_lock::{LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker};
use std::time::{Duration, Instant};

pub struct Lock {
    /// the lock object of the program that asked; gone when it crashed
    owner: smithay::reexports::wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1,
    /// answered once every monitor has had time to show a blank picture
    pub confirm: Option<(SessionLocker, Instant)>,
    pub surfaces: Vec<(Output, LockSurface)>,
    restarted: Instant,
    pub since: Instant,
}

impl State {
    /// Is everything but the locker (or the login screen) shut out?
    pub fn locked(&self) -> bool {
        self.lock.is_some() || self.greeter.is_some()
    }

    /// Starts the login screen instead of a session.
    pub fn start_greeter(&mut self) {
        if let Some(g) = self.greeter.clone() {
            self.greeter_tried = Instant::now();
            self.spawn(&format!("exec {g}"));
        }
    }

    /// Starts the locker. The session counts as locked once that program asks for it.
    pub fn start_lock(&mut self) {
        if self.lock.is_none() {
            let dir = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("wmlock"))).filter(|p| p.is_file());
            match dir {
                Some(p) => self.spawn(&format!("exec {}", crate::state::shell_quote(&p.to_string_lossy()))),
                None => self.osd = Some((tr("wmlock ist nicht installiert", "wmlock is not installed").into(), Instant::now() + Duration::from_secs(2))),
            }
        }
    }

    /// Locks before the computer sleeps. Only for a session of its own: around a nested one the host does that.
    pub fn watch_sleep(&self) {
        if let Some(p) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("wmlock"))).filter(|p| self.is_drm() && p.is_file()) {
            self.spawn(&format!("exec {} --watch", crate::state::shell_quote(&p.to_string_lossy())));
        }
    }

    /// The lock surface of a monitor, ready to be shown.
    pub fn lock_surface(&self, screen: usize) -> Option<WlSurface> {
        let o = &self.screens.get(screen)?.output;
        let l = self.lock.as_ref()?.surfaces.iter().find(|s| s.0 == *o && s.1.alive())?;
        Some(l.1.wl_surface().clone())
    }

    pub fn lock_scene(&mut self, i: usize, v: &mut Vec<Piece>) {
        let r = self.screens[i].r;
        if let Some(s) = self.lock_surface(i) {
            v.push(Piece::Surface(s, r.x, r.y));
        }
        // Whatever the locker leaves uncovered stays black.
        let b = crate::draw::buffer(&wmcommon::Image::new(1, 1, 0xff000000));
        v.push(Piece::Buf { buf: b, at: (r.x, r.y), off: (0, 0), size: (r.w, r.h) });
    }

    /// Keyboard input goes to the monitor with the pointer.
    pub fn focus_lock(&mut self) {
        let i = self.screen_at(self.ptr.x as i32, self.ptr.y as i32);
        let s = self.lock_surface(i).or_else(|| (0..self.screens.len()).find_map(|i| self.lock_surface(i)));
        if let Some(k) = self.seat.get_keyboard() {
            let f = s.map(crate::focus::KeyboardFocus::Wl);
            if k.current_focus() != f {
                k.set_focus(self, f, SERIAL_COUNTER.next_serial());
            }
        }
    }

    /// Sizes of the lock surfaces after the monitors changed.
    pub fn layout_lock(&mut self) {
        let sizes: Vec<(Output, Rect, f64)> = self.screens.iter().map(|s| (s.output.clone(), s.r, s.scale)).collect();
        let Some(l) = &mut self.lock else { return };
        l.surfaces.retain(|s| s.1.alive() && sizes.iter().any(|o| o.0 == s.0));
        let all: Vec<(LockSurface, Rect, f64)> = l.surfaces.iter().filter_map(|s| sizes.iter().find(|o| o.0 == s.0).map(|o| (s.1.clone(), o.1, o.2))).collect();
        for (s, r, scale) in all {
            s.with_pending_state(|p| p.size = Some((r.w as u32, r.h as u32).into()));
            s.send_configure();
            self.set_scale(s.wl_surface(), scale);
        }
        self.focus_lock();
    }

    /// Called about 60 times a second.
    pub fn lock_tick(&mut self) {
        if self.greeter.is_some() && self.lock.as_ref().is_none_or(|l| !l.owner.is_alive()) {
            // The login screen crashed, or it has not come up yet.
            if self.greeter_tried.elapsed() > Duration::from_secs(5) {
                self.start_greeter();
            }
            return;
        }
        let Some(l) = &mut self.lock else { return };
        if l.confirm.as_ref().is_some_and(|c| c.1 <= Instant::now()) {
            if let Some((c, _)) = l.confirm.take() {
                c.lock();
            }
        }
        // A crashed locker must not open the session. Give the user a new one to unlock with.
        if !l.owner.is_alive() && l.restarted.elapsed() > Duration::from_secs(2) {
            l.restarted = Instant::now();
            let Some(p) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("wmlock"))) else { return };
            self.spawn(&format!("exec {}", crate::state::shell_quote(&p.to_string_lossy())));
        }
    }

    /// The user did something.
    pub fn activity(&mut self) {
        self.last_input = Instant::now();
        self.quiet_since = self.last_input;
        let seat = self.seat.clone();
        self.idle.notify_activity(&seat);
    }

    /// Once per second: lock after LockAfter minutes without input, unless music or a film is playing.
    pub fn idle_check(&mut self) {
        self.inhibitors.retain(|s| s.alive());
        // Also from windows nobody sees: a stream goes on on another workspace.
        let held = self.lock.is_none() && (!self.inhibitors.is_empty() | self.media_plays());
        // Nobody reports the use of a gamepad, so a game that fills the monitor counts as one being played.
        let game = self.lock.is_none() && self.focused.and_then(|f| self.win(f)).is_some_and(|w| w.full && self.visible(w) && crate::games::is_game(w));
        let held = held || game;
        self.idle.set_is_inhibited(held);
        if held {
            self.last_input = Instant::now();
            self.quiet_since = self.last_input;
            self.awake.last = self.last_input;
        }
        let min = self.cfg.st("LockAfter").parse::<f64>().unwrap_or(0.0);
        if min > 0.0 && !self.locked() && self.last_input.elapsed().as_secs_f64() >= min * 60.0 {
            // Not again every second if the locker does not start.
            self.last_input = Instant::now();
            self.start_lock();
        }
    }
}

impl SessionLockHandler for State {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.lock_manager
    }
    fn lock(&mut self, c: SessionLocker) {
        // Dropping the request tells a second locker that it is not needed.
        if self.lock.as_ref().is_some_and(|l| l.owner.is_alive()) {
            return;
        }
        self.lock = Some(Lock {
            owner: c.ext_session_lock().clone(),
            confirm: Some((c, Instant::now() + Duration::from_millis(80))),
            surfaces: vec![],
            restarted: Instant::now(),
            since: Instant::now(),
        });
        self.menus.clear();
        self.shot = None;
        self.close_notes();
        self.panel = None;
        self.switcher = None;
        self.drag = None;
        self.osd = None;
        self.push = None;
        self.corner = None;
        // Open menus and drags of programs would keep getting the input.
        let t = smithay::backend::input::InputTime::now();
        if let Some(p) = self.seat.get_pointer() {
            p.unset_grab(self, SERIAL_COUNTER.next_serial(), t);
        }
        if let Some(k) = self.seat.get_keyboard() {
            k.unset_grab(self);
        }
        self.forwarded.clear();
        self.focus_lock();
        self.dirty = true;
    }
    fn unlock(&mut self) {
        if self.greeter.is_some() {
            // Logged in. greetd starts the session as soon as this program is gone.
            self.signal.stop();
            return;
        }
        self.lock = None;
        self.last_input = Instant::now();
        self.set_focus(self.focused);
        self.dirty = true;
    }
    fn new_surface(&mut self, s: LockSurface, o: WlOutput) {
        let Some(o) = Output::from_resource(&o) else { return };
        if let Some(l) = &mut self.lock {
            l.surfaces.retain(|x| x.0 != o);
            l.surfaces.push((o, s));
        }
        self.layout_lock();
        self.dirty = true;
    }
}

impl IdleNotifierHandler for State {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle
    }
}

impl KeyboardShortcutsInhibitHandler for State {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.shortcuts
    }
    fn new_inhibitor(&mut self, i: KeyboardShortcutsInhibitor) {
        // Virtual machines, remote desktops and the shortcut recorder of WPrefs. Only counts while focused.
        i.activate();
    }
}

impl IdleInhibitHandler for State {
    fn inhibit(&mut self, s: WlSurface) {
        self.inhibitors.push(s);
    }
    fn uninhibit(&mut self, s: WlSurface) {
        self.inhibitors.retain(|x| *x != s);
    }
}
