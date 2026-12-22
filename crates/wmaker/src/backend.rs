//! Where the picture goes: a window in another desktop, or nowhere (tests).
use crate::input::{LEFT, MIDDLE, RIGHT};
use crate::render::{Cursor, CLEAR};
use crate::state::State;
use smithay::backend::egl::{EGLContext, EGLDevice, EGLDisplay};
use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisSource, Event, GestureBeginEvent, GestureEndEvent, GesturePinchUpdateEvent, GestureSwipeUpdateEvent, InputBackend, InputEvent,
    InputTime, KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
};
use smithay::backend::renderer::{damage::OutputDamageTracker, gles::GlesRenderer};
use smithay::backend::winit::{WinitEvent, WinitEventLoop, WinitGraphicsBackend};
use smithay::input::pointer::{self as gestures, CursorIcon, CursorImageStatus};
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::calloop::{
    channel,
    timer::{TimeoutAction, Timer},
    LoopHandle, LoopSignal,
};
use smithay::utils::{Rectangle, SERIAL_COUNTER};
use std::io::BufRead;
use std::time::{Duration, Instant};

pub enum Backend {
    Winit { gfx: Box<WinitGraphicsBackend<GlesRenderer>>, damage: OutputDamageTracker, cursor: Option<CursorIcon> },
    Headless(Box<GlesRenderer>),
    Drm(Box<crate::drm::Drm>),
}

impl Backend {
    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Backend::Winit { gfx, .. } => gfx.renderer(),
            Backend::Headless(r) => r,
            Backend::Drm(d) => &mut d.renderer,
        }
    }
}

/// "1280x800" or "2560x1600@2": size in pixels and scale
pub fn parse_size(s: &str) -> Option<(i32, i32, f64)> {
    let (size, scale) = s.trim().split_once('@').unwrap_or((s.trim(), "1"));
    let (w, h) = size.split_once('x')?;
    let v = (w.parse().ok()?, h.parse().ok()?, scale.parse::<f64>().ok()?);
    (v.0 >= 320 && v.1 >= 200 && v.0 <= 16384 && v.1 <= 16384 && (0.5..=4.0).contains(&v.2)).then_some(v)
}

pub fn headless() -> Result<Backend, String> {
    let mut last = "no EGL device".to_string();
    for d in EGLDevice::enumerate().map_err(|e| e.to_string())? {
        // SAFETY: display and context stay on this thread and are owned by the renderer.
        let r = unsafe { EGLDisplay::new(d) }.map_err(|e| e.to_string()).and_then(|d| EGLContext::new(&d).map_err(|e| e.to_string()));
        match r.and_then(|c| unsafe { GlesRenderer::new(c) }.map_err(|e| e.to_string())) {
            Ok(r) => return Ok(Backend::Headless(Box::new(r))),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// A monitor for the backends without real hardware.
pub fn output(n: usize, w: i32, h: i32) -> Output {
    let o = Output::new(
        format!("WMAKER-{n}"),
        PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "Window Maker".into(), model: "Alya".into(), serial_number: n.to_string() },
    );
    let m = Mode { size: (w, h).into(), refresh: 60_000 };
    o.change_current_state(Some(m), None, None, None);
    o.set_preferred(m);
    o
}

impl State {
    pub fn redraw(&mut self) {
        self.share();
        if self.panel.is_none() {
            // The next one opens in the middle again.
            self.panel_off = (0, 0);
        }
        if std::mem::take(&mut self.dirty) {
            self.screens.iter_mut().for_each(|s| s.dirty = true);
        }
        if !self.screens.iter().any(|s| s.dirty) {
            return;
        }
        let Some(mut b) = self.backend.take() else { return };
        match &mut b {
            Backend::Drm(d) => self.draw_heads(d),
            Backend::Headless(_) => {
                for i in 0..self.screens.len() {
                    if std::mem::take(&mut self.screens[i].dirty) {
                        self.shown_now(i);
                        self.frames_done(i);
                    }
                }
            }
            Backend::Winit { gfx, damage, cursor } => {
                self.screens[0].dirty = false;
                let want = match (&self.cursor, self.own_cursor()) {
                    (_, Some(i)) => Some(i),
                    (CursorImageStatus::Named(i), None) => Some(*i),
                    _ => None,
                };
                if want != *cursor {
                    gfx.window().set_cursor_visible(want.is_some());
                    if let Some(i) = want {
                        gfx.window().set_cursor(i.into());
                    }
                    *cursor = want;
                }
                let scene = self.scene(0, Cursor::Surface);
                let res = match gfx.bind() {
                    Ok((r, mut fb)) => {
                        // Without this, swapping waits for the host, which never answers while our
                        // window is minimized, and every program in here would freeze.
                        // SAFETY: bind() made the context and its surface current on this thread.
                        unsafe {
                            use smithay::backend::egl::ffi::egl;
                            egl::SwapInterval(egl::GetCurrentDisplay(), 0);
                        }
                        let els = self.elements(0, scene, r);
                        damage.render_output(r, &mut fb, 0, &els, CLEAR).map(|_| ()).map_err(|e| e.to_string())
                    }
                    Err(e) => Err(e.to_string()),
                };
                let all = Rectangle::from_size(gfx.window_size());
                if let Err(e) = res.and_then(|_| gfx.submit(Some(&[all])).map_err(|e| e.to_string())) {
                    eprintln!("wmaker: rendering: {e}");
                }
                self.shown_now(0);
                self.frames_done(0);
            }
        }
        self.backend = Some(b);
    }

    pub fn is_drm(&self) -> bool {
        matches!(self.backend, Some(Backend::Drm(_)))
    }

    /// Everything that happens by itself after some time.
    pub fn start_timers(h: &LoopHandle<'static, State>) {
        // This also calls `pulse` at least once per second, see main.
        let t = h.insert_source(Timer::from_duration(Duration::from_secs(1)), |_, _, s: &mut State| {
            s.housekeeping();
            TimeoutAction::ToDuration(Duration::from_secs(1))
        });
        if t.is_err() {
            eprintln!("wmaker: timers could not be started");
        }
    }

    /// Called after every round of events. Looks after what depends on the time, at most every 16 ms,
    /// and sets a timer only if there is something to wait for: an idle desktop lets the processor sleep.
    pub fn pulse(&mut self) {
        const PACE: Duration = Duration::from_millis(16);
        let wait = PACE.saturating_sub(self.pulsed.elapsed());
        let next = if wait.is_zero() {
            self.pulsed = Instant::now();
            self.menu_scroll();
            self.tick();
            // Real monitors set their own pace, see main.
            if !self.is_drm() {
                self.redraw();
            }
            self.popups.cleanup();
            if !self.busy() {
                return;
            }
            PACE
        } else {
            wait
        };
        if self.pulse_due {
            return;
        }
        let t = self.handle.insert_source(Timer::from_duration(next), |_, _, s: &mut State| {
            s.pulse_due = false;
            TimeoutAction::Drop
        });
        self.pulse_due = t.is_ok();
    }

    pub fn input<I: InputBackend>(&mut self, e: InputEvent<I>) {
        match e {
            InputEvent::Keyboard { event } => self.key(event.key_code(), event.state() == KeyState::Pressed, Event::time(&event)),
            InputEvent::PointerMotion { event } => self.motion_rel(event.delta(), event.delta_unaccel(), Event::time(&event)),
            InputEvent::PointerMotionAbsolute { event } => {
                // Tablets and virtual machines: the device covers the main monitor.
                let r = self.main;
                let p = event.position_transformed((r.w, r.h).into());
                self.motion((p.x + r.x as f64, p.y + r.y as f64).into(), Event::time(&event));
            }
            InputEvent::PointerButton { event } => self.button(event.button_code(), event.state() == smithay::backend::input::ButtonState::Pressed, Event::time(&event)),
            InputEvent::PointerAxis { event } => {
                let get = |a| {
                    let d = event.amount_v120(a);
                    (event.amount(a).unwrap_or_else(|| d.unwrap_or(0.0) * 15.0 / 120.0), d)
                };
                self.wheel(get(Axis::Horizontal), get(Axis::Vertical), event.source(), Event::time(&event));
            }
            e => self.gesture_event(e),
        }
    }

    fn gesture_event<I: InputBackend>(&mut self, e: InputEvent<I>) {
        use InputEvent as E;
        macro_rules! pass {
            ($f:ident, $t:ident { $($k:ident: $v:expr),* }) => {
                if let Some(p) = self.gesture() {
                    p.$f(self, &gestures::$t { $($k: $v),* });
                }
            };
        }
        let serial = SERIAL_COUNTER.next_serial();
        match e {
            E::GestureSwipeBegin { event } => pass!(gesture_swipe_begin, GestureSwipeBeginEvent { serial: serial, time: Event::time(&event), fingers: event.fingers() }),
            E::GestureSwipeUpdate { event } => pass!(gesture_swipe_update, GestureSwipeUpdateEvent { time: Event::time(&event), delta: event.delta() }),
            E::GestureSwipeEnd { event } => pass!(gesture_swipe_end, GestureSwipeEndEvent { serial: serial, time: Event::time(&event), cancelled: event.cancelled() }),
            E::GesturePinchBegin { event } => pass!(gesture_pinch_begin, GesturePinchBeginEvent { serial: serial, time: Event::time(&event), fingers: event.fingers() }),
            E::GesturePinchUpdate { event } => {
                pass!(gesture_pinch_update, GesturePinchUpdateEvent { time: Event::time(&event), delta: event.delta(), scale: event.scale(), rotation: event.rotation() })
            }
            E::GesturePinchEnd { event } => pass!(gesture_pinch_end, GesturePinchEndEvent { serial: serial, time: Event::time(&event), cancelled: event.cancelled() }),
            E::GestureHoldBegin { event } => pass!(gesture_hold_begin, GestureHoldBeginEvent { serial: serial, time: Event::time(&event), fingers: event.fingers() }),
            E::GestureHoldEnd { event } => pass!(gesture_hold_end, GestureHoldEndEvent { serial: serial, time: Event::time(&event), cancelled: event.cancelled() }),
            _ => {}
        }
    }

    /// The window of the nested backend got another size.
    pub fn resized(&mut self, i: usize, w: i32, h: i32, scale: f64) {
        let Some(s) = self.screens.get_mut(i) else { return };
        let m = Mode { size: (w, h).into(), refresh: 60_000 };
        s.output.change_current_state(Some(m), None, None, None);
        s.output.set_preferred(m);
        s.auto_scale = scale;
        self.layout();
    }

    /// Scripted control for tests: one command per line on standard input.
    fn script(&mut self, line: &str) -> Result<(), String> {
        let (cmd, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let n: Vec<f64> = rest.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        let t = InputTime::now();
        let btn = |i: usize| match n.get(i).map(|v| *v as i32) {
            Some(2) => MIDDLE,
            Some(3) => RIGHT,
            _ => LEFT,
        };
        let codes = |s: &State, spec: &str| -> Result<Vec<smithay::backend::input::Keycode>, String> {
            let k = s.seat.get_keyboard().ok_or("no keyboard")?;
            spec.split('+')
                .map(|p| {
                    use smithay::input::keyboard::{xkb, Keysym};
                    if let Some(n) = p.strip_prefix('#').and_then(|n| n.parse::<u32>().ok()) {
                        return Ok(n.into());
                    }
                    let sym = match p {
                        "Mod1" => Keysym::Alt_L,
                        "Mod4" => Keysym::Super_L,
                        "Control" => Keysym::Control_L,
                        "Shift" => Keysym::Shift_L,
                        p => xkb::keysym_from_name(p, xkb::KEYSYM_NO_FLAGS),
                    };
                    k.keycode_for_keysym(sym).ok_or_else(|| format!("no key for {p}"))
                })
                .collect()
        };
        match cmd {
            "" => {}
            "move" if n.len() == 2 => self.motion((n[0], n[1]).into(), t),
            "down" => self.button(btn(0), true, t),
            "up" => self.button(btn(0), false, t),
            "click" | "dbl" if n.len() >= 2 => {
                self.motion((n[0], n[1]).into(), t);
                for _ in 0..if cmd == "dbl" { 2 } else { 1 } {
                    self.button(btn(2), true, t);
                    self.button(btn(2), false, t);
                }
            }
            // Two fingers move apart (more than 1) or together
            "pinch" if n.len() == 1 => {
                if let Some(p) = self.gesture() {
                    let serial = SERIAL_COUNTER.next_serial();
                    p.gesture_pinch_begin(self, &gestures::GesturePinchBeginEvent { serial, time: t, fingers: 2 });
                    p.gesture_pinch_update(self, &gestures::GesturePinchUpdateEvent { time: t, delta: Default::default(), scale: n[0], rotation: 0.0 });
                    p.gesture_pinch_end(self, &gestures::GesturePinchEndEvent { serial, time: t, cancelled: false });
                }
            }
            "wheel" if n.len() == 1 => self.wheel((0.0, None), (n[0] * 15.0, Some(n[0] * 120.0)), AxisSource::Wheel, t),
            // One small movement of two fingers on the touchpad, in pixels
            "finger" if n.len() == 1 => self.wheel((0.0, None), (n[0], None), AxisSource::Finger, t),
            "key" | "keydown" | "keyup" => {
                let c = codes(self, rest)?;
                if cmd != "keyup" {
                    c.iter().for_each(|c| self.key(*c, true, t));
                }
                if cmd != "keydown" {
                    c.iter().rev().for_each(|c| self.key(*c, false, t));
                }
            }
            "theme" => self.load_theme(std::path::Path::new(rest)),
            "lock" => self.start_lock(),
            "activate" if n.len() == 1 => self.activate(n[0] as u32),
            "close" if n.len() == 1 => self.close(n[0] as u32),
            "toscreen" if n.len() == 2 => self.to_screen(n[0] as u32, n[1] as usize),
            "exec" => self.spawn(rest),
            "rel" if n.len() == 2 => self.motion_rel((n[0], n[1]).into(), (n[0], n[1]).into(), t),
            "resize" if n.len() == 2 => {
                let s = self.screens[0].auto_scale;
                self.resized(0, n[0] as i32, n[1] as i32, s);
            }
            "plug" => {
                let (w, h, s) = parse_size(rest).ok_or("plug WIDTHxHEIGHT[@SCALE]")?;
                let n = (1..).find(|n| self.screens.iter().all(|s| s.output.name() != format!("WMAKER-{n}"))).unwrap_or(1);
                self.add_screen(output(n, w, h), s, n as u32);
            }
            "unplug" => {
                let o = self.screens.iter().map(|s| s.output.clone()).find(|o| o.name() == rest).ok_or("no such monitor")?;
                self.remove_screen(&o);
            }
            "shot" => self.capture(Cursor::None)?.save_png(rest.as_ref())?,
            "shotptr" => self.capture(Cursor::All)?.save_png(rest.as_ref())?,
            "dump" => {
                println!(
                    "ws {} of {} focus {:?} panel {} menus {} size {:?}",
                    self.ws,
                    self.ws_names.len(),
                    self.focused,
                    self.panel.is_some(),
                    self.menus.len(),
                    self.main
                );
                println!("ptr {} {} cursor {:?}", self.ptr.x, self.ptr.y, self.own_cursor());
                if let Some(p @ crate::panel::Panel::Wall(_)) = &self.panel {
                    println!("wall row {}", p.scrolled());
                }
                if let Some(crate::panel::Panel::Launch(l)) = &self.panel {
                    println!("{}", l.dump());
                }
                println!("shared {}", self.share.active());
                println!("lock {} surfaces {} xscale {}", self.locked(), self.lock.as_ref().map_or(0, |l| l.surfaces.len()), self.x_scale);
                for (i, s) in self.screens.iter().enumerate() {
                    println!(
                        "screen {} {},{} {}x{} @{} main={} zone={},{},{},{}",
                        s.output.name(),
                        s.r.x,
                        s.r.y,
                        s.r.w,
                        s.r.h,
                        s.scale,
                        i == self.main_screen,
                        s.zone.x,
                        s.zone.y,
                        s.zone.w,
                        s.zone.h
                    );
                    for l in self.layers_on(i) {
                        let (at, g) = (self.layer_at(l.wl_surface()).map(|a| a.1).unwrap_or_default(), l.geometry().size);
                        println!(
                            "layer {} {:?} at {},{} {}x{} keys={}",
                            l.namespace(),
                            l.layer(),
                            at.0,
                            at.1,
                            g.w,
                            g.h,
                            self.layer_keys.as_ref() == Some(l.wl_surface())
                        );
                    }
                }
                for w in self.wins.iter().filter(|w| w.mapped) {
                    let (cw, ch) = w.size();
                    println!(
                        "win {} app={} title={:?} at {},{} {}x{} ws={} max={} mini={} shaded={} hidden={} full={} framed={} dockapp={} x11={}",
                        w.id,
                        w.app_id,
                        w.title,
                        w.x,
                        w.y,
                        cw,
                        ch,
                        w.ws,
                        w.max,
                        w.mini,
                        w.shaded,
                        w.hidden,
                        w.full,
                        w.framed,
                        w.dockapp,
                        w.x11().is_some()
                    );
                }
                for o in &self.over {
                    let g = o.last_configure();
                    println!("over {} at {},{} {}x{}", o.window_id(), g.loc.x, g.loc.y, g.size.w, g.size.h);
                }
                for w in self.wins.iter().filter(|w| w.mapped) {
                    let Some((s, (x, y))) = w.window.toplevel().map(|t| t.wl_surface().clone()).zip(self.contents_pos(w)) else { continue };
                    for (p, l) in smithay::desktop::PopupManager::popups_for_surface(&s) {
                        let g = smithay::desktop::utils::bbox_from_surface_tree(p.wl_surface(), (0, 0));
                        println!("popup {} at {},{} {}x{}", w.id, x + l.x, y + l.y, g.size.w, g.size.h);
                    }
                }
                for d in &self.dock {
                    if let crate::dock::Home::Clip(ws) = d.home {
                        println!("clip {},{} {} ws={ws:?} shown={} pos={:?}", d.col, d.slot, d.app_id, self.dock_shown(d), self.item_pos(d));
                        continue;
                    }
                    let at = if d.col == 0 { d.slot.to_string() } else { format!("{}+{}", d.slot, d.col) };
                    println!("dock {at} {} auto={} pos={:?} cmd={}", d.app_id, d.auto, self.item_pos(d), d.cmd);
                }
                for d in &self.drawers {
                    println!("drawer {} open={} auto={}", d.slot, d.open, d.auto);
                }
                println!("docklock {}", self.dock_lock);
                println!("cliplock {}", self.clip_lock);
                println!("cliptop {} icons {:?}", self.clip_top, self.icon_row());
                println!("clipkeep {} area {:?}", self.clip_keep, self.area(self.main_screen));
                self.note_dump().iter().for_each(|l| println!("{l}"));
                println!("clipstate open={} auto={} off={} at={:?}", self.clip_open, self.clip_auto, self.asleep.is_some(), self.clip_pos());
                println!(
                    "shot {} saver {} level {:?} osd {:?} clips {}",
                    self.shot.is_some(),
                    self.saver.is_some(),
                    self.level.as_ref().map(|l| (l.kind, l.value)),
                    self.osd.as_ref().map(|o| &o.0),
                    self.clips.len()
                );
                for m in &self.menus {
                    let l = &self.cfg.look;
                    println!(
                        "menu {:?} at {},{} rows {} {} {:?}",
                        m.title,
                        m.x,
                        m.y,
                        wmcommon::look::menu_title_height(l) + 1,
                        wmcommon::look::menu_row_height(l),
                        m.items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>()
                    );
                }
            }
            "quit" => self.signal.stop(),
            _ => return Err(format!("unknown command: {line}")),
        }
        Ok(())
    }

    /// Reads test commands from a FIFO, or from standard input.
    pub fn start_script(h: &LoopHandle<'static, State>, fifo: Option<std::fs::File>) {
        let (tx, rx) = channel::channel::<String>();
        std::thread::spawn(move || {
            let src: Box<dyn BufRead> = match fifo {
                Some(f) => Box::new(std::io::BufReader::new(f)),
                None => Box::new(std::io::stdin().lock()),
            };
            for l in src.lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let _ = h.insert_source(rx, |e, _, s: &mut State| {
            // End of input: whoever controls this instance is gone.
            let channel::Event::Msg(l) = e else { return s.signal.stop() };
            {
                // The answer tells the driver that the command is done.
                match s.script(&l) {
                    Ok(()) => println!("ok"),
                    Err(e) => println!("error: {e}"),
                }
                use std::io::Write;
                let _ = std::io::stdout().flush();
            }
        });
    }
}

/// Ends the program when the host desktop goes away: the event source is then dropped without notice.
struct HostGone(LoopSignal);

impl Drop for HostGone {
    fn drop(&mut self) {
        self.0.stop();
        self.0.wakeup();
    }
}

pub fn start_winit(h: &LoopHandle<'static, State>, ev: WinitEventLoop, signal: LoopSignal) -> Result<(), String> {
    let guard = HostGone(signal);
    h.insert_source(ev, move |e, _, s: &mut State| {
        let _ = &guard;
        match e {
            WinitEvent::Resized { size, scale_factor } => s.resized(0, size.w, size.h, scale_factor),
            WinitEvent::Input(i) => s.input(i),
            WinitEvent::Redraw => s.dirty = true,
            WinitEvent::CloseRequested => s.signal.stop(),
            WinitEvent::Focus(false) => {
                // The host swallows key releases from now on.
                s.switcher = None;
                s.eaten.clear();
                s.dirty = true;
            }
            WinitEvent::Focus(true) => s.dirty = true,
        }
    })
    .map(|_| ())
    .map_err(|e| e.to_string())
}
