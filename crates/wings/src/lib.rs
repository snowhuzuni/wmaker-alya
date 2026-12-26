//! What Window Maker Alya's own programs need from Wayland: windows, menus, lock surfaces, input,
//! and pictures that are sharp at any scale. Named after the toolkit of the original.
use sctk::reexports::protocols::wp::{
    fractional_scale::v1::client::{wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, wp_fractional_scale_v1::WpFractionalScaleV1},
    keyboard_shortcuts_inhibit::zv1::client::{
        zwp_keyboard_shortcuts_inhibit_manager_v1::ZwpKeyboardShortcutsInhibitManagerV1, zwp_keyboard_shortcuts_inhibitor_v1::ZwpKeyboardShortcutsInhibitorV1,
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};
use sctk::reexports::protocols::xdg::shell::client::xdg_positioner::{Anchor, ConstraintAdjustment, Gravity};
pub use sctk::output::OutputInfo;
pub use sctk::seat::keyboard::{Keysym, Modifiers};
use sctk::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_output, delegate_pointer, delegate_registry, delegate_seat, delegate_session_lock, delegate_shm, delegate_xdg_popup,
    delegate_xdg_shell, delegate_xdg_window,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, RawModifiers, RepeatInfo},
        pointer::{cursor_shape::CursorShapeManager, PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    session_lock::{SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface, SessionLockSurfaceConfigure},
    shell::{
        xdg::{
            popup::{Popup, PopupConfigure, PopupHandler},
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgPositioner, XdgShell, XdgSurface,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use smithay_client_toolkit as sctk;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
pub use wmcommon::{self, Image};
pub mod cover;
pub use wmcommon::palette;
pub mod widgets;
use wmcommon::image::with_scale;

pub type Error = Box<dyn std::error::Error>;
/// A window, menu or lock surface.
pub type Id = u32;

#[derive(Debug, Clone)]
pub enum Event {
    /// X button numbers: 1 left, 2 middle, 3 right
    Press(Id, u32, i32, i32),
    Release(Id, u32, i32, i32),
    Motion(Id, i32, i32),
    /// +1 is down, -1 is up
    Wheel(Id, i32, i32, i32),
    Leave(Id),
    Key {
        sym: Keysym,
        text: Option<String>,
        mods: Modifiers,
    },
    /// only for a change of the modifiers
    Mods(Modifiers),
    /// the user closed the window, or the menu went away
    Closed(Id),
    Locked,
    /// refused, or ended by the compositor
    LockFinished,
    /// the monitors changed
    Outputs,
}

pub trait App {
    /// Called once before anything else.
    fn start(&mut self, _ui: &mut Ui) {}
    fn event(&mut self, ui: &mut Ui, e: Event);
    /// Fills a picture that starts out transparent.
    fn draw(&mut self, id: Id, o: &mut Image);
    /// Called when due and after every [`Waker::wake`]; returns the time until the next call.
    fn tick(&mut self, _ui: &mut Ui) -> Duration {
        Duration::from_secs(3600)
    }
}

/// Makes the main loop call `tick` from another thread.
#[derive(Clone)]
pub struct Waker(Arc<OwnedFd>);

impl Waker {
    pub fn wake(&self) {
        let _ = rustix::io::write(&*self.0, &1u64.to_ne_bytes());
    }
}

enum Role {
    Window(Window),
    Popup(Popup),
    Lock(SessionLockSurface, wl_output::WlOutput),
}

struct Surf {
    id: Id,
    role: Role,
    w: i32,
    h: i32,
    scale: f64,
    viewport: Option<WpViewport>,
    frac: Option<WpFractionalScaleV1>,
    ready: bool,
    dirty: bool,
    /// the compositor has not shown the last picture yet
    waiting: bool,
    shown: Option<Image>,
}

impl Surf {
    fn surface(&self) -> &wl_surface::WlSurface {
        match &self.role {
            Role::Window(w) => w.wl_surface(),
            Role::Popup(p) => p.wl_surface(),
            Role::Lock(l, _) => l.wl_surface(),
        }
    }
}

impl Drop for Surf {
    fn drop(&mut self) {
        if let Some(f) = self.frac.take() {
            f.destroy();
        }
        if let Some(v) = self.viewport.take() {
            v.destroy();
        }
    }
}

pub struct Ui {
    qh: QueueHandle<Ui>,
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    comp: CompositorState,
    xdg: Option<XdgShell>,
    shm: Shm,
    pool: SlotPool,
    locks: SessionLockState,
    lock: Option<SessionLock>,
    fractional: Option<WpFractionalScaleManagerV1>,
    viewporter: Option<WpViewporter>,
    shapes: Option<CursorShapeManager>,
    inhibit: Option<ZwpKeyboardShortcutsInhibitManagerV1>,
    inhibitor: Option<ZwpKeyboardShortcutsInhibitorV1>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    /// of the last button or key press, which menus have to prove
    serial: u32,
    surfs: Vec<Surf>,
    next: Id,
    events: Vec<Event>,
    wheel: f64,
    mods: Modifiers,
    repeat: Option<(Duration, Duration)>,
    held: Option<(u32, Event, Instant)>,
    waker: Waker,
    exit: bool,
}

pub struct Loop {
    conn: Connection,
    queue: EventQueue<Ui>,
    pub ui: Ui,
}

pub fn connect() -> Result<Loop, Error> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Ui>(&conn)?;
    let qh = queue.handle();
    let shm = Shm::bind(&globals, &qh)?;
    let pool = SlotPool::new(64 * 64 * 8, &shm)?;
    let fd = rustix::event::eventfd(0, rustix::event::EventfdFlags::NONBLOCK | rustix::event::EventfdFlags::CLOEXEC)?;
    let mut ui = Ui {
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        comp: CompositorState::bind(&globals, &qh)?,
        xdg: XdgShell::bind(&globals, &qh).ok(),
        shm,
        pool,
        locks: SessionLockState::new(&globals, &qh),
        lock: None,
        fractional: globals.bind(&qh, 1..=1, ()).ok(),
        viewporter: globals.bind(&qh, 1..=1, ()).ok(),
        shapes: CursorShapeManager::bind(&globals, &qh).ok(),
        inhibit: globals.bind(&qh, 1..=1, ()).ok(),
        inhibitor: None,
        seat: None,
        pointer: None,
        keyboard: None,
        serial: 0,
        surfs: vec![],
        next: 1,
        events: vec![],
        wheel: 0.0,
        mods: Modifiers::default(),
        repeat: None,
        held: None,
        waker: Waker(Arc::new(fd)),
        exit: false,
        qh,
    };
    // Monitors and input devices are known from here on.
    queue.roundtrip(&mut ui)?;
    queue.roundtrip(&mut ui)?;
    ui.events.clear();
    Ok(Loop { conn, queue, ui })
}

/// The compositor is gone. That is how every session ends, and nothing to report.
fn hung_up(e: &Error) -> bool {
    let mut e: Option<&(dyn std::error::Error + 'static)> = Some(&**e);
    while let Some(x) = e {
        let kind = match x.downcast_ref::<wayland_client::backend::WaylandError>() {
            Some(wayland_client::backend::WaylandError::Io(e)) => Some(e.kind()),
            _ => x.downcast_ref::<std::io::Error>().map(|e| e.kind()),
        };
        if matches!(kind, Some(std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset)) {
            return true;
        }
        e = x.source();
    }
    false
}

/// Entry point for `main`: reports errors and sets the exit code.
pub fn main(name: &str, app: &mut impl App) {
    if let Err(e) = connect().and_then(|l| l.run(app)) {
        if !hung_up(&e) {
            use std::io::Write;
            // In one piece: many programs share the log of the session.
            let _ = std::io::stderr().write_all(format!("{name}: {e}\n").as_bytes());
        }
        std::process::exit(1);
    }
}

#[test]
fn a_lost_connection_is_no_error() {
    use std::io::{Error as Io, ErrorKind};
    use wayland_client::{backend::WaylandError, DispatchError};
    let lost = |k| WaylandError::Io(Io::from(k));
    assert!(hung_up(&lost(ErrorKind::BrokenPipe).into()));
    assert!(hung_up(&DispatchError::Backend(lost(ErrorKind::ConnectionReset)).into()));
    assert!(!hung_up(&lost(ErrorKind::PermissionDenied).into()));
    assert!(!hung_up(&"no compositor".into()));
}

impl Loop {
    pub fn run(mut self, app: &mut impl App) -> Result<(), Error> {
        let ui = &mut self.ui;
        app.start(ui);
        let mut due = Instant::now();
        while !ui.exit {
            self.queue.dispatch_pending(ui)?;
            if let Some((_, e, at)) = &mut ui.held {
                if *at <= Instant::now() {
                    *at = Instant::now() + ui.repeat.map_or(Duration::from_secs(3600), |r| r.1);
                    let e = e.clone();
                    ui.events.push(e);
                }
            }
            for e in std::mem::take(&mut ui.events) {
                app.event(ui, e);
            }
            if Instant::now() >= due {
                due = Instant::now() + app.tick(ui).max(Duration::from_millis(10));
            }
            ui.paint(app)?;
            self.conn.flush()?;
            if ui.exit {
                break;
            }
            let Some(guard) = self.queue.prepare_read() else { continue };
            let until = ui.held.as_ref().map_or(due, |h| h.2.min(due));
            let wait = until.saturating_duration_since(Instant::now());
            let ts = rustix::event::Timespec { tv_sec: wait.as_secs() as _, tv_nsec: wait.subsec_nanos() as _ };
            let fd = guard.connection_fd();
            let wake = ui.waker.clone();
            let mut fds =
                [rustix::event::PollFd::new(&fd, rustix::event::PollFlags::IN), rustix::event::PollFd::from_borrowed_fd(wake.0.as_fd(), rustix::event::PollFlags::IN)];
            match rustix::event::poll(&mut fds, Some(&ts)) {
                Ok(0) | Err(rustix::io::Errno::INTR) => {}
                Ok(_) => {
                    if !fds[1].revents().is_empty() {
                        let _ = rustix::io::read(&*wake.0, &mut [0u8; 8]);
                        due = Instant::now();
                    }
                    if !fds[0].revents().is_empty() {
                        match guard.read() {
                            Ok(_) => {}
                            Err(wayland_client::backend::WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                            Err(e) => return Err(e.into()),
                        }
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        // Destroyed surfaces and a finished lock must reach the compositor.
        self.ui.surfs.clear();
        self.queue.roundtrip(&mut self.ui)?;
        Ok(())
    }
}

impl Ui {
    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }
    pub fn quit(&mut self) {
        self.exit = true;
    }
    pub fn mods(&self) -> Modifiers {
        self.mods
    }
    pub fn outputs(&self) -> Vec<OutputInfo> {
        self.outputs.outputs().filter_map(|o| self.outputs.info(&o)).collect()
    }
    pub fn size(&self, id: Id) -> (i32, i32) {
        self.surfs.iter().find(|s| s.id == id).map_or((0, 0), |s| (s.w, s.h))
    }
    pub fn redraw(&mut self, id: Id) {
        if let Some(s) = self.surfs.iter_mut().find(|s| s.id == id) {
            s.dirty = true;
        }
    }
    pub fn redraw_all(&mut self) {
        self.surfs.iter_mut().for_each(|s| s.dirty = true);
    }

    fn add(&mut self, role: Role, w: i32, h: i32) -> Id {
        let id = self.next;
        self.next += 1;
        let mut s = Surf { id, role, w, h, scale: 1.0, viewport: None, frac: None, ready: false, dirty: true, waiting: false, shown: None };
        if let (Some(f), Some(v)) = (&self.fractional, &self.viewporter) {
            s.frac = Some(f.get_fractional_scale(s.surface(), &self.qh, s.surface().clone()));
            s.viewport = Some(v.get_viewport(s.surface(), &self.qh, ()));
        }
        self.surfs.push(s);
        id
    }

    /// A window of fixed size.
    pub fn window(&mut self, title: &str, app_id: &str, w: i32, h: i32) -> Result<Id, Error> {
        let xdg = self.xdg.as_ref().ok_or("the compositor has no xdg_wm_base")?;
        let win = xdg.create_window(self.comp.create_surface(&self.qh), WindowDecorations::RequestServer, &self.qh);
        win.set_title(title);
        win.set_app_id(app_id);
        win.set_min_size(Some((w as u32, h as u32)));
        win.set_max_size(Some((w as u32, h as u32)));
        win.commit();
        Ok(self.add(Role::Window(win), w, h))
    }

    /// A menu next to a rectangle (x, y, w, h) of another surface. With `grab` it closes when the user
    /// clicks elsewhere; submenus go without.
    pub fn popup(&mut self, parent: Id, at: (i32, i32, i32, i32), side: bool, w: i32, h: i32, grab: bool) -> Result<Id, Error> {
        let xdg = self.xdg.as_ref().ok_or("the compositor has no xdg_wm_base")?;
        let p = XdgPositioner::new(xdg)?;
        p.set_size(w, h);
        p.set_anchor_rect(at.0, at.1, at.2.max(1), at.3.max(1));
        p.set_anchor(if side { Anchor::TopRight } else { Anchor::BottomLeft });
        p.set_gravity(Gravity::BottomRight);
        p.set_constraint_adjustment(ConstraintAdjustment::FlipX | ConstraintAdjustment::FlipY | ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY);
        let up = match self.surfs.iter().find(|s| s.id == parent).map(|s| &s.role) {
            Some(Role::Window(w)) => w.xdg_surface(),
            Some(Role::Popup(p)) => p.xdg_surface(),
            _ => return Err("no parent for the menu".into()),
        };
        let pop = Popup::new(up, &p, &self.qh, &self.comp, xdg)?;
        if let Some(s) = self.seat.as_ref().filter(|_| grab) {
            pop.xdg_popup().grab(s, self.serial);
        }
        pop.wl_surface().commit();
        Ok(self.add(Role::Popup(pop), w, h))
    }

    /// Hands a window over to the window manager to be dragged, while the button is still held.
    pub fn drag(&self, id: Id) {
        if let (Some(Role::Window(w)), Some(seat)) = (self.surfs.iter().find(|s| s.id == id).map(|s| &s.role), &self.seat) {
            w.move_(seat, self.serial);
        }
    }

    /// Closes a surface without an event.
    pub fn close(&mut self, id: Id) {
        self.surfs.retain(|s| s.id != id);
    }

    /// Asks to lock the screen. [`Event::Locked`] or [`Event::LockFinished`] follows.
    pub fn lock(&mut self) -> Result<(), Error> {
        self.lock = Some(self.locks.lock(&self.qh).map_err(|_| "the compositor cannot lock the screen")?);
        self.cover();
        Ok(())
    }
    /// One lock surface for every monitor.
    fn cover(&mut self) {
        let Some(l) = self.lock.clone() else { return };
        for o in self.outputs.outputs().collect::<Vec<_>>() {
            if !self.surfs.iter().any(|s| matches!(&s.role, Role::Lock(_, x) if *x == o)) {
                let s = l.create_lock_surface(self.comp.create_surface(&self.qh), &o, &self.qh);
                self.add(Role::Lock(s, o), 0, 0);
            }
        }
    }
    pub fn unlock(&mut self) {
        if let Some(l) = self.lock.take() {
            l.unlock();
        }
        self.surfs.retain(|s| !matches!(s.role, Role::Lock(..)));
    }

    /// Sends all keys here, also those the window manager normally keeps.
    pub fn take_shortcuts(&mut self, id: Id, on: bool) {
        if let Some(i) = self.inhibitor.take() {
            i.destroy();
        }
        if let (true, Some(m), Some(seat), Some(s)) = (on, &self.inhibit, &self.seat, self.surfs.iter().find(|s| s.id == id)) {
            self.inhibitor = Some(m.inhibit_shortcuts(s.surface(), seat, &self.qh, ()));
        }
    }

    fn paint(&mut self, app: &mut impl App) -> Result<(), Error> {
        for s in &mut self.surfs {
            if !s.ready || !s.dirty || s.waiting || s.w < 1 || s.h < 1 {
                continue;
            }
            s.dirty = false;
            let img = with_scale(s.scale, || {
                let mut i = Image::new(s.w, s.h, 0);
                app.draw(s.id, &mut i);
                i
            });
            if s.shown.as_ref() == Some(&img) {
                continue;
            }
            let (pw, ph) = (img.pw(), img.ph());
            let (buf, mem) = self.pool.create_buffer(pw, ph, pw * 4, wl_shm::Format::Argb8888)?;
            for (d, p) in mem.chunks_exact_mut(4).zip(&img.px) {
                d.copy_from_slice(&p.to_le_bytes());
            }
            let surface = s.surface().clone();
            match &s.viewport {
                Some(v) => v.set_destination(s.w, s.h),
                None => surface.set_buffer_scale(s.scale as i32),
            }
            buf.attach_to(&surface)?;
            surface.damage_buffer(0, 0, pw, ph);
            surface.frame(&self.qh, surface.clone());
            s.waiting = true;
            surface.commit();
            s.shown = Some(img);
        }
        Ok(())
    }

    fn id_of(&self, s: &wl_surface::WlSurface) -> Option<Id> {
        self.surfs.iter().find(|x| x.surface() == s).map(|s| s.id)
    }
    fn rescale(&mut self, s: &wl_surface::WlSurface, scale: f64) {
        if let Some(s) = self.surfs.iter_mut().find(|x| x.surface() == s) {
            if s.scale != scale {
                s.scale = scale;
                s.dirty = true;
            }
        }
    }
}

impl WindowHandler for Ui {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, w: &Window) {
        if let Some(i) = self.id_of(w.wl_surface()) {
            self.events.push(Event::Closed(i));
        }
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, w: &Window, _: WindowConfigure, _: u32) {
        if let Some(s) = self.surfs.iter_mut().find(|s| s.surface() == w.wl_surface()) {
            s.ready = true;
        }
    }
}

impl PopupHandler for Ui {
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, p: &Popup, _: PopupConfigure) {
        if let Some(s) = self.surfs.iter_mut().find(|s| s.surface() == p.wl_surface()) {
            s.ready = true;
        }
    }
    fn done(&mut self, _: &Connection, _: &QueueHandle<Self>, p: &Popup) {
        if let Some(i) = self.id_of(p.wl_surface()) {
            self.events.push(Event::Closed(i));
        }
    }
}

impl SessionLockHandler for Ui {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.events.push(Event::Locked);
    }
    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.lock = None;
        self.events.push(Event::LockFinished);
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, l: SessionLockSurface, c: SessionLockSurfaceConfigure, _: u32) {
        if let Some(s) = self.surfs.iter_mut().find(|s| s.surface() == l.wl_surface()) {
            (s.w, s.h) = (c.new_size.0 as i32, c.new_size.1 as i32);
            (s.ready, s.dirty, s.shown) = (true, true, None);
            // The new size must be answered even if the monitor is asleep.
            s.waiting = false;
        }
    }
}

impl PointerHandler for Ui {
    fn pointer_frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, ptr: &wl_pointer::WlPointer, evs: &[PointerEvent]) {
        for e in evs {
            let Some(id) = self.id_of(&e.surface) else { continue };
            let (x, y) = (e.position.0.floor() as i32, e.position.1.floor() as i32);
            let num = |b: u32| match b {
                0x110 => 1,
                0x112 => 2,
                0x111 => 3,
                b => b,
            };
            match &e.kind {
                PointerEventKind::Press { button, serial, .. } => {
                    self.serial = *serial;
                    self.events.push(Event::Press(id, num(*button), x, y));
                }
                PointerEventKind::Release { button, .. } => self.events.push(Event::Release(id, num(*button), x, y)),
                PointerEventKind::Enter { serial } => {
                    if let Some(m) = &self.shapes {
                        let d = m.get_shape_device(ptr, qh);
                        d.set_shape(*serial, sctk::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape::Default);
                        d.destroy();
                    }
                    self.events.push(Event::Motion(id, x, y));
                }
                PointerEventKind::Motion { .. } => self.events.push(Event::Motion(id, x, y)),
                PointerEventKind::Leave { .. } => self.events.push(Event::Leave(id)),
                PointerEventKind::Axis { vertical, .. } => {
                    // One wheel notch is 15 units of "absolute" scrolling.
                    self.wheel += vertical.absolute / 15.0;
                    while self.wheel.abs() >= 0.99 {
                        let d = self.wheel.signum();
                        self.wheel -= d;
                        self.events.push(Event::Wheel(id, d as i32, x, y));
                    }
                }
            }
        }
    }
}

impl KeyboardHandler for Ui {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        self.held = None;
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, serial: u32, e: KeyEvent) {
        self.serial = serial;
        let ev = Event::Key { sym: e.keysym, text: e.utf8, mods: self.mods };
        self.held = self.repeat.filter(|_| !e.keysym.is_modifier_key()).map(|r| (e.raw_code, ev.clone(), Instant::now() + r.0));
        self.events.push(ev);
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, e: KeyEvent) {
        if self.held.as_ref().is_some_and(|h| h.0 == e.raw_code) {
            self.held = None;
        }
    }
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: RawModifiers, _: u32) {
        self.mods = m;
        self.events.push(Event::Mods(m));
    }
    fn update_repeat_info(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, i: RepeatInfo) {
        self.repeat = match i {
            RepeatInfo::Repeat { rate, delay } => Some((Duration::from_millis(delay as u64), Duration::from_secs(1) / rate.get())),
            RepeatInfo::Disable => None,
        };
    }
}

impl SeatHandler for Ui {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, c: Capability) {
        if c == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seats.get_pointer(qh, &seat).ok();
        }
        if c == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seats.get_keyboard(qh, &seat, None).ok();
        }
        self.seat = Some(seat);
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, c: Capability) {
        if c == Capability::Pointer {
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
        if c == Capability::Keyboard {
            self.held = None;
            if let Some(k) = self.keyboard.take() {
                k.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl CompositorHandler for Ui {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, s: &wl_surface::WlSurface, f: i32) {
        if self.fractional.is_none() || self.viewporter.is_none() {
            self.rescale(s, f as f64);
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, s: &wl_surface::WlSurface, _: u32) {
        if let Some(s) = self.surfs.iter_mut().find(|x| x.surface() == s) {
            s.waiting = false;
        }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for Ui {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.cover();
        self.events.push(Event::Outputs);
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.events.push(Event::Outputs);
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, o: wl_output::WlOutput) {
        self.surfs.retain(|s| !matches!(&s.role, Role::Lock(_, x) if *x == o));
        self.events.push(Event::Outputs);
    }
}

impl ShmHandler for Ui {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Ui {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

impl Dispatch<WpFractionalScaleV1, wl_surface::WlSurface> for Ui {
    fn event(s: &mut Self, _: &WpFractionalScaleV1, e: <WpFractionalScaleV1 as Proxy>::Event, d: &wl_surface::WlSurface, _: &Connection, _: &QueueHandle<Self>) {
        use sctk::reexports::protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::Event as E;
        if let E::PreferredScale { scale } = e {
            s.rescale(d, scale as f64 / 120.0);
        }
    }
}

macro_rules! silent {
    ($($t:ty),*) => {$(
        impl Dispatch<$t, ()> for Ui {
            fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
silent!(WpFractionalScaleManagerV1, WpViewporter, WpViewport, ZwpKeyboardShortcutsInhibitManagerV1, ZwpKeyboardShortcutsInhibitorV1);

delegate_compositor!(Ui);
delegate_output!(Ui);
delegate_shm!(Ui);
delegate_seat!(Ui);
delegate_pointer!(Ui);
delegate_keyboard!(Ui);
delegate_session_lock!(Ui);
delegate_xdg_shell!(Ui);
delegate_xdg_window!(Ui);
delegate_xdg_popup!(Ui);
delegate_registry!(Ui);
