//! Window Maker as a session of its own: monitors through DRM, input through libinput.
use crate::backend::Backend;
use crate::render::{Cursor, Element, CLEAR};
use crate::screen::ScreenConf;
use crate::state::State;
use smithay::backend::allocator::format::FormatSet;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::allocator::Fourcc;
use smithay::backend::drm::compositor::FrameFlags;
use smithay::backend::drm::exporter::gbm::GbmFramebufferExporter;
use smithay::backend::drm::output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmDeviceNotifier, DrmEvent, DrmEventTime, DrmNode, Planes, VrrSupport};
use smithay::backend::egl::{context::ContextPriority, EGLContext, EGLDisplay};
use smithay::backend::input::{InputEvent, Switch, SwitchState, SwitchToggleEvent};
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::session::libseat::{LibSeatSession, LibSeatSessionNotifier};
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{all_gpus, primary_gpu, UdevBackend, UdevEvent};
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::output::{Mode, Output, PhysicalProperties};
use smithay::reexports::calloop::{
    timer::{TimeoutAction, Timer},
    LoopHandle,
};
use smithay::reexports::drm::control::{connector, crtc, Device as _, ModeFlags, ModeTypeFlags};
use smithay::reexports::drm::Device as _;
use smithay::reexports::input::{self, DeviceCapability, Libinput};
use smithay::reexports::rustix::fs::OFlags;
use smithay::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1::TrancheFlags;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback;
use smithay::utils::{Clock, DeviceFd, Monotonic};
use smithay::wayland::dmabuf::{DmabufFeedback, DmabufFeedbackBuilder};
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

type Shown = Option<OutputPresentationFeedback>;
type Manager = DrmOutputManager<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, Shown, DrmDeviceFd>;
type Surface = DrmOutput<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, Shown, DrmDeviceFd>;
type DrmMode = smithay::reexports::drm::control::Mode;

pub struct Head {
    output: Output,
    surface: Surface,
    /// a frame is on its way to the monitor, or nothing changed and we pause for one refresh
    waiting: bool,
    /// switched off because nobody is there
    off: bool,
    /// the monitor can follow the pace of the pictures (FreeSync), and does so now
    vrr_able: bool,
    vrr: bool,
    /// pictures that this monitor can show without copying them
    direct: Option<DmabufFeedback>,
    /// window that covers the monitor and knows about `direct`
    cover: Option<u32>,
}

pub struct Drm {
    pub renderer: GlesRenderer,
    session: LibSeatSession,
    libinput: Libinput,
    devices: Vec<input::Device>,
    manager: Manager,
    scanner: DrmScanner,
    connected: Vec<(connector::Info, crtc::Handle)>,
    heads: HashMap<crtc::Handle, Head>,
    active: bool,
    /// the laptop is closed
    lid: bool,
    device_id: u64,
    /// the kernel driver, for example "nvidia"
    pub driver: Option<String>,
    /// where programs draw, and what we can read from there
    pub render_node: Option<(u64, FormatSet)>,
}

/// Event sources that can only be attached once the state exists.
pub struct Sources {
    session: LibSeatSessionNotifier,
    drm: DrmDeviceNotifier,
    udev: UdevBackend,
    input: LibinputInputBackend,
}

pub fn open() -> Result<(Drm, Sources), String> {
    let (mut session, notifier) = LibSeatSession::new().map_err(|e| format!("no seat ({e}). Start from a text console, not from inside a desktop."))?;
    let seat = session.seat();
    let udev = UdevBackend::new(&seat).map_err(|e| e.to_string())?;
    let (sys, all) = (Path::new("/sys"), all_gpus(&seat).unwrap_or_default());
    let path = match std::env::var_os("WMAKER_DRM_DEVICE") {
        Some(p) => Some(PathBuf::from(p)),
        None => crate::nvidia::pick(sys, primary_gpu(&seat).ok().flatten(), all.clone()),
    };
    crate::nvidia::report(sys, path.as_deref(), &all);
    let path = path.ok_or("no graphics card found")?;
    let fd = session.open(&path, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK).map_err(|e| format!("{}: {e}", path.display()))?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (dev, drm) = DrmDevice::new(fd.clone(), true).map_err(|e| format!("{}: {e}", path.display()))?;
    let gbm = GbmDevice::new(fd).map_err(|e| e.to_string())?;
    // SAFETY: the display keeps its own handle on the GBM device; everything stays on this thread.
    let renderer = unsafe {
        let d = EGLDisplay::new(gbm.clone()).map_err(|e| e.to_string())?;
        let c = EGLContext::new_with_priority(&d, ContextPriority::High).map_err(|e| e.to_string())?;
        GlesRenderer::new(c).map_err(|e| e.to_string())?
    };
    let node = DrmNode::from_path(&path).map_err(|e| e.to_string())?;
    let formats = renderer.egl_context().dmabuf_render_formats().clone();
    let manager = DrmOutputManager::new(
        dev,
        GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT),
        GbmFramebufferExporter::new(gbm.clone(), node.into()),
        Some(gbm),
        [Fourcc::Xrgb8888, Fourcc::Argb8888, Fourcc::Xbgr8888, Fourcc::Abgr8888],
        formats,
    );
    let mut libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    libinput.udev_assign_seat(&seat).map_err(|_| "libinput cannot use this seat")?;
    let input = LibinputInputBackend::new(libinput.clone());
    let d = Drm {
        renderer,
        session,
        libinput,
        devices: vec![],
        manager,
        scanner: DrmScanner::new(),
        connected: vec![],
        heads: HashMap::new(),
        active: true,
        lid: false,
        device_id: node.dev_id(),
        driver: crate::nvidia::driver(sys, &path),
        render_node: None,
    };
    Ok((d, Sources { session: notifier, drm, udev, input }))
}

/// Errors that may come back with every picture: each is written at once, then at most every ten minutes with its number.
#[derive(Default)]
struct Complaints(std::collections::HashMap<String, (std::time::Instant, u32)>);

impl Complaints {
    fn line(&mut self, m: String, now: std::time::Instant) -> Option<String> {
        if self.0.len() > 100 {
            self.0.clear();
        }
        match self.0.get_mut(&m) {
            None => {
                self.0.insert(m.clone(), (now, 0));
                Some(m)
            }
            Some((t, n)) => {
                *n += 1;
                if now.duration_since(*t) < Duration::from_secs(600) {
                    return None;
                }
                let s = format!("{m} (again, {n} times)");
                (*t, *n) = (now, 0);
                Some(s)
            }
        }
    }
}

fn complain(m: String) {
    thread_local!(static SAID: std::cell::RefCell<Complaints> = Default::default());
    if let Some(l) = SAID.with(|s| s.borrow_mut().line(m, std::time::Instant::now())) {
        eprintln!("wmaker: {l}");
    }
}

#[test]
fn errors_do_not_fill_the_log() {
    let (mut c, t) = (Complaints::default(), std::time::Instant::now());
    let n = (0..36000).filter(|i| c.line("DP-1: busy".into(), t + Duration::from_millis(i * 16)).is_some()).count();
    assert_eq!(n, 1);
    assert_eq!(c.line("DP-1: busy".into(), t + Duration::from_secs(601)).as_deref(), Some("DP-1: busy (again, 36000 times)"));
    assert!(c.line("DP-2: busy".into(), t).is_some());
}

pub fn attach(h: &LoopHandle<'static, State>, src: Sources) -> Result<(), String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    h.insert_source(src.drm, |ev, meta, s: &mut State| match ev {
        DrmEvent::VBlank(crtc) => {
            if let Some(Backend::Drm(d)) = &mut s.backend {
                if let Some(h) = d.heads.get_mut(&crtc) {
                    match h.surface.frame_submitted() {
                        Ok(Some(Some(mut f))) => {
                            let (at, seq) = match meta.as_ref() {
                                Some(m) => match m.time {
                                    DrmEventTime::Monotonic(t) => (t, m.sequence),
                                    _ => (now(), m.sequence),
                                },
                                None => (now(), 0),
                            };
                            let how = wp_presentation_feedback::Kind::Vsync | wp_presentation_feedback::Kind::HwClock | wp_presentation_feedback::Kind::HwCompletion;
                            crate::games::shown(&mut f, at, seq as u64, h.vrr, how);
                        }
                        Ok(_) => {}
                        Err(e) => complain(format!("{}: {e}", h.output.name())),
                    }
                    h.waiting = false;
                }
            }
        }
        DrmEvent::Error(e) => complain(format!("DRM: {e}")),
    })
    .map_err(|x| e(&x))?;
    h.insert_source(src.udev, |ev, _, s: &mut State| {
        if let UdevEvent::Changed { device_id } = ev {
            if matches!(&s.backend, Some(Backend::Drm(d)) if d.device_id == device_id) {
                s.scan_monitors();
            }
        }
    })
    .map_err(|x| e(&x))?;
    h.insert_source(src.input, |ev, _, s: &mut State| {
        match &ev {
            InputEvent::DeviceAdded { device } => {
                if let Some(Backend::Drm(d)) = &mut s.backend {
                    d.devices.push(device.clone());
                }
                s.apply_input_settings();
                let led = s.seat.get_keyboard().map(|k| k.led_state());
                if let Some(l) = led {
                    s.set_leds(l);
                }
            }
            InputEvent::DeviceRemoved { device } => {
                if let Some(Backend::Drm(d)) = &mut s.backend {
                    d.devices.retain(|x| x != device);
                }
            }
            InputEvent::SwitchToggle { event } if SwitchToggleEvent::<LibinputInputBackend>::switch(event) == Some(Switch::Lid) => {
                if let Some(Backend::Drm(d)) = &mut s.backend {
                    d.lid = SwitchToggleEvent::<LibinputInputBackend>::state(event) == SwitchState::On;
                }
                s.apply_screen_settings();
            }
            _ => {}
        }
        s.input(ev);
    })
    .map_err(|x| e(&x))?;
    h.insert_source(src.session, |ev, _, s: &mut State| {
        // Key releases go to the other console; nothing may stay pressed here.
        let held = s.seat.get_keyboard().map(|k| k.pressed_keys()).unwrap_or_default();
        for k in held {
            s.key(k, false, smithay::backend::input::InputTime::now());
        }
        let Some(Backend::Drm(d)) = &mut s.backend else { return };
        match ev {
            SessionEvent::PauseSession => {
                d.active = false;
                d.libinput.suspend();
                d.manager.pause();
            }
            SessionEvent::ActivateSession => {
                if d.libinput.resume().is_err() {
                    eprintln!("wmaker: input devices did not come back");
                }
                if let Err(e) = d.manager.lock().activate(false) {
                    eprintln!("wmaker: {e}");
                }
                d.heads.values_mut().for_each(|h| h.waiting = false);
                d.active = true;
                let lost = d.driver.as_deref() == Some("nvidia") && crate::nvidia::forgets(Path::new("/proc"));
                s.dirty = true;
                if lost {
                    s.backs.clear();
                    s.look_changed();
                }
                // Back from another console or from sleep: somebody is there.
                s.wake();
                s.scan_monitors();
            }
        }
    })
    .map_err(|x| e(&x))?;
    Ok(())
}

fn now() -> Duration {
    Clock::<Monotonic>::new().now().into()
}

fn connector_name(c: &connector::Info) -> String {
    format!("{}-{}", c.interface().as_str(), c.interface_id())
}

/// The panel of a laptop. WMAKER_PANEL names one that is connected in an unusual way (and the one in the test VM).
fn built_in(c: &connector::Info) -> bool {
    use connector::Interface as I;
    matches!(c.interface(), I::EmbeddedDisplayPort | I::LVDS | I::DSI) || std::env::var("WMAKER_PANEL").is_ok_and(|n| n == connector_name(c))
}

fn hz(m: &DrmMode) -> i32 {
    Mode::from(*m).refresh
}

/// The configured mode, otherwise the monitor's favourite resolution at its best refresh rate.
pub fn pick_mode(modes: &[DrmMode], want: Option<(i32, i32, i32)>) -> Option<DrmMode> {
    let size = |m: &DrmMode| (m.size().0 as i32, m.size().1 as i32);
    let ok: Vec<&DrmMode> = modes.iter().filter(|m| !m.flags().contains(ModeFlags::INTERLACE)).collect();
    if let Some((w, h, r)) = want {
        let fit = ok.iter().filter(|m| size(m) == (w, h));
        let best = if r == 0 { fit.max_by_key(|m| hz(m)) } else { fit.min_by_key(|m| (hz(m) - r).abs()) };
        if let Some(m) = best {
            return Some(**m);
        }
    }
    let fav = ok.iter().find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED)).or(ok.first())?;
    ok.iter().filter(|m| size(m) == size(fav)).max_by_key(|m| hz(m)).map(|m| **m)
}

/// The panel of a laptop comes first, then the sockets in the order of the graphics card.
fn rank(c: &connector::Info) -> u32 {
    if built_in(c) {
        0
    } else {
        u32::from(c.handle())
    }
}

/// What to try when the cable or the graphics card cannot manage the chosen mode: the same size slower, then smaller ones.
fn fallbacks(modes: &[DrmMode], first: &DrmMode) -> Vec<DrmMode> {
    let area = |m: &DrmMode| m.size().0 as i64 * m.size().1 as i64;
    let load = |m: &DrmMode| area(m) * hz(m) as i64;
    let mut v: Vec<DrmMode> = modes.iter().filter(|m| !m.flags().contains(ModeFlags::INTERLACE) && load(m) < load(first) && area(m) <= area(first)).copied().collect();
    v.sort_by_key(|m| (m.size() != first.size(), -area(m), -hz(m)));
    v.dedup_by_key(|m| (m.size(), hz(m) / 1000));
    v.truncate(12);
    v
}

impl Drm {
    /// What the monitor says about itself
    fn edid(&self, c: connector::Handle) -> Option<Vec<u8>> {
        let d = self.manager.device();
        d.get_properties(c).ok()?.into_iter().find_map(|(p, v)| {
            let i = d.get_property(p).ok().filter(|i| i.name().to_str() == Ok("EDID"))?;
            d.get_property_blob(i.value_type().convert_value(v).as_blob()?).ok()
        })
    }

    fn names(&self, c: connector::Handle) -> (String, String, String) {
        self.edid(c).and_then(|e| crate::edid::names(&e)).unwrap_or_else(|| ("Unknown".into(), "Unknown".into(), "Unknown".into()))
    }

    pub fn fd(&self) -> DrmDeviceFd {
        self.manager.device().device_fd().clone()
    }

    pub fn direct_for(&self, o: &Output) -> Option<DmabufFeedback> {
        self.heads.values().find(|h| h.output == *o)?.direct.clone()
    }

    /// Pictures in these formats need not be copied before they are shown.
    fn direct(&self, s: &Surface) -> Option<DmabufFeedback> {
        let (node, all) = self.render_node.as_ref()?;
        let formats: Vec<_> = s.with_compositor(|c| c.surface().plane_info().formats.iter().copied().filter(|f| all.contains(f)).collect());
        DmabufFeedbackBuilder::new(*node, all.clone()).add_preference_tranche(self.device_id, TrancheFlags::Scanout, formats, 3u32..=6).build().ok()
    }

    pub fn change_vt(&mut self, n: i32) {
        if let Err(e) = self.session.change_vt(n) {
            eprintln!("wmaker: console {n}: {e}");
        }
    }

    /// Overlay planes do not work with NVIDIA's driver. None leaves the choice to smithay.
    fn planes(&self, crtc: crtc::Handle) -> Option<Planes> {
        let d = self.manager.device();
        let name = d.get_driver().ok()?;
        let nvidia = [name.name(), name.description()].iter().any(|s| s.to_string_lossy().to_lowercase().contains("nvidia"));
        let mut p = d.planes(&crtc).ok().filter(|_| nvidia)?;
        p.overlay.clear();
        Some(p)
    }

    fn connect(&mut self, c: &connector::Info, crtc: crtc::Handle, conf: &ScreenConf) -> Result<Option<(Output, f64)>, String> {
        let Some(mut mode) = pick_mode(c.modes(), conf.mode) else { return Ok(None) };
        let (make, model, serial_number) = self.names(c.handle());
        let (mw, mh) = c.size().unwrap_or((0, 0));
        let output =
            Output::new(connector_name(c), PhysicalProperties { size: (mw as i32, mh as i32).into(), subpixel: c.subpixel().into(), make, model, serial_number });
        for m in c.modes() {
            output.add_mode(Mode::from(*m));
        }
        if let Some(p) = c.modes().iter().find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED)) {
            output.set_preferred(Mode::from(*p));
        }
        output.change_current_state(Some(Mode::from(mode)), None, None, None);
        let mut spare = fallbacks(c.modes(), &mode).into_iter();
        let surface = loop {
            let planes = self.planes(crtc);
            let r =
                self.manager.lock().initialize_output::<_, Element>(crtc, mode, &[c.handle()], &output, planes, &mut self.renderer, &DrmOutputRenderElements::default());
            let e = match r {
                Ok(s) => break s,
                Err(e) => e.to_string(),
            };
            let Some(next) = spare.next() else { return Err(e) };
            eprintln!("wmaker: {}: {}x{}@{:.3}: {e}", output.name(), mode.size().0, mode.size().1, hz(&mode) as f64 / 1000.0);
            mode = next;
            output.change_current_state(Some(Mode::from(mode)), None, None, None);
        };
        // Letters get too small beyond this density.
        let dpi = if mw > 0 { mode.size().0 as f64 * 25.4 / mw as f64 } else { 96.0 };
        let vrr_able = surface.with_compositor(|s| matches!(s.vrr_supported(c.handle()), Ok(VrrSupport::Supported)));
        let direct = self.direct(&surface);
        eprintln!(
            "wmaker: {}: {}x{}@{:.3}, adaptive refresh {}",
            output.name(),
            mode.size().0,
            mode.size().1,
            hz(&mode) as f64 / 1000.0,
            if vrr_able { "yes" } else { "no" }
        );
        self.heads.insert(crtc, Head { output: output.clone(), surface, waiting: false, off: false, vrr_able, vrr: false, direct, cover: None });
        Ok(Some((output, if dpi >= 180.0 { 2.0 } else { 1.0 })))
    }
}

impl State {
    /// Looks for monitors that were plugged in or pulled out.
    pub fn scan_monitors(&mut self) {
        let Some(Backend::Drm(d)) = &mut self.backend else { return };
        let events: Vec<DrmScanEvent> = match d.scanner.scan_connectors(d.manager.device()) {
            Ok(r) => r.into_iter().collect(),
            Err(e) => return eprintln!("wmaker: monitors: {e}"),
        };
        for e in events {
            let Some(Backend::Drm(d)) = &mut self.backend else { return };
            let crtc = match e {
                DrmScanEvent::Disconnected { crtc, .. } => crtc,
                // The same socket with other modes: either the monitor was slow to name them, or it is another one now.
                DrmScanEvent::Changed { connector, crtc } => crtc.filter(|k| {
                    let (make, model, serial) = d.names(connector.handle());
                    d.heads.get(k).map(|h| h.output.physical_properties()).is_some_and(|p| (p.make, p.model, p.serial_number) != (make, model, serial))
                }),
                DrmScanEvent::Connected { connector, crtc } => {
                    if crtc.is_none() {
                        eprintln!("wmaker: {}: no free CRTC", connector_name(&connector));
                    }
                    None
                }
            };
            if let Some(h) = crtc.and_then(|c| d.heads.remove(&c)) {
                eprintln!("wmaker: {}: gone", h.output.name());
                let o = h.output.clone();
                // Switches the CRTC off before anything else needs it.
                drop(h);
                // The others may have had to make do with less memory bandwidth.
                if let Err(e) = d.manager.lock().try_to_restore_modifiers::<_, Element>(&mut d.renderer, &DrmOutputRenderElements::default()) {
                    eprintln!("wmaker: {e}");
                }
                self.remove_screen(&o);
            }
        }
        // Read anew each time: modes may have come late, or a CRTC became free for a monitor that had none.
        let Some(Backend::Drm(d)) = &mut self.backend else { return };
        d.connected = d.scanner.crtcs().filter(|(c, _)| c.state() == connector::State::Connected).map(|(c, k)| (c.clone(), k)).collect();
        d.connected.sort_by_key(|(c, _)| rank(c));
        self.apply_screen_settings();
    }

    /// Switches monitors on and off and sets their modes as configured.
    pub fn apply_screen_settings(&mut self) {
        let Some(Backend::Drm(d)) = &mut self.backend else { return };
        let mut want: Vec<_> = d.connected.iter().map(|(c, k)| (c.clone(), *k, ScreenConf::of(&self.cfg.pl, &connector_name(c)))).collect();
        // Never switch off everything: nobody could undo it.
        if want.iter().all(|w| w.2.disabled) {
            want.iter_mut().for_each(|w| w.2.disabled = false);
        }
        // A closed laptop uses the other monitors only, and its own panel again when they are gone.
        let other = want.iter().any(|w| !built_in(&w.0) && !w.2.disabled && !w.0.modes().is_empty());
        if d.lid && other {
            want.iter_mut().filter(|w| built_in(&w.0)).for_each(|w| w.2.disabled = true);
        }
        for (c, crtc, conf) in want {
            let Some(Backend::Drm(d)) = &mut self.backend else { return };
            match d.heads.get_mut(&crtc) {
                Some(_) if conf.disabled => {
                    let h = d.heads.remove(&crtc).expect("just found");
                    let o = h.output.clone();
                    drop(h);
                    self.remove_screen(&o);
                }
                Some(h) => {
                    let Some(m) = pick_mode(c.modes(), conf.mode) else { continue };
                    if h.output.current_mode() != Some(Mode::from(m)) {
                        match h.surface.use_mode::<_, Element>(m, &mut d.renderer, &DrmOutputRenderElements::default()) {
                            Ok(()) => h.output.change_current_state(Some(Mode::from(m)), None, None, None),
                            Err(e) => eprintln!("wmaker: {}: {e}", h.output.name()),
                        }
                        self.layout();
                    }
                }
                None if conf.disabled => {}
                None => match d.connect(&c, crtc, &conf) {
                    Ok(Some((o, s))) => self.add_screen(o, s, rank(&c)),
                    Ok(None) => eprintln!("wmaker: {}: no usable mode", connector_name(&c)),
                    Err(e) => eprintln!("wmaker: {}: {e}", connector_name(&c)),
                },
            }
        }
        // Changes to one monitor switch on the others as well. If all are to be off, do that again.
        if let Some(Backend::Drm(d)) = self.backend.as_mut().filter(|_| self.asleep.is_some()) {
            d.heads.values_mut().for_each(|h| h.off = false);
        }
    }

    pub fn draw_heads(&mut self, d: &mut Drm) {
        if !d.active {
            return;
        }
        if self.asleep.is_some() {
            // One that still waits for its last picture follows in the next round.
            for h in d.heads.values_mut().filter(|h| !h.waiting && !h.off) {
                if let Err(e) = h.surface.with_compositor(|c| c.clear()) {
                    complain(format!("{}: switching off: {e}", h.output.name()));
                }
                h.off = true;
            }
            return;
        }
        let crtcs: Vec<crtc::Handle> = d.heads.iter().filter(|(_, h)| !h.waiting).map(|(c, _)| *c).collect();
        for crtc in crtcs {
            let Some(h) = d.heads.get_mut(&crtc) else { continue };
            let Some(i) = self.screens.iter().position(|s| s.output == h.output && s.dirty) else { continue };
            self.screens[i].dirty = false;
            let cover = self.fullscreen_on(i).map(|w| w.id).filter(|_| !self.locked());
            if cover != h.cover {
                if let Some(old) = h.cover {
                    self.tell_formats(old, None);
                }
                if let Some(new) = cover {
                    self.tell_formats(new, h.direct.as_ref());
                }
                h.cover = cover;
            }
            let vrr = h.vrr_able && cover.is_some() && self.cfg.flag("AdaptiveSync");
            if vrr != h.vrr {
                match h.surface.with_compositor(|c| c.use_vrr(vrr)) {
                    Ok(()) => h.vrr = vrr,
                    Err(e) => {
                        eprintln!("wmaker: {}: adaptive refresh: {e}", h.output.name());
                        h.vrr_able = false;
                    }
                }
            }
            let scene = self.scene(i, Cursor::All);
            let els = self.elements(i, scene, &mut d.renderer);
            h.waiting = true;
            h.off = false;
            // No overlay planes: amdgpu and others drop frames when those come and go.
            let flags = FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT | FrameFlags::ALLOW_CURSOR_PLANE_SCANOUT;
            let mut feedback = Some(self.feedback(i));
            let sent = match h.surface.render_frame(&mut d.renderer, &els, CLEAR, flags) {
                Ok(f) if f.is_empty => false,
                Ok(_) => match h.surface.queue_frame(feedback.take()) {
                    Ok(()) => true,
                    Err(e) => {
                        complain(format!("{}: {e}", h.output.name()));
                        self.screens[i].dirty = true;
                        false
                    }
                },
                Err(e) => {
                    complain(format!("{}: {e}", h.output.name()));
                    self.screens[i].dirty = true;
                    false
                }
            };
            if !sent {
                if let Some(f) = &mut feedback {
                    crate::games::shown(f, now(), 0, h.vrr, wp_presentation_feedback::Kind::empty());
                }
                // No vblank event will come; keep the pace of the monitor anyway.
                let r = h.output.current_mode().map_or(60_000, |m| m.refresh.max(1000)) as u64;
                let _ = self.handle.insert_source(Timer::from_duration(Duration::from_micros(1_000_000_000 / r)), move |_, _, s: &mut State| {
                    if let Some(Backend::Drm(d)) = &mut s.backend {
                        if let Some(h) = d.heads.get_mut(&crtc) {
                            h.waiting = false;
                        }
                    }
                    TimeoutAction::Drop
                });
            }
            self.frames_done(i);
        }
    }

    pub fn set_leds(&mut self, l: smithay::input::keyboard::LedState) {
        if let Some(Backend::Drm(d)) = &mut self.backend {
            for k in d.devices.iter_mut().filter(|k| k.has_capability(DeviceCapability::Keyboard)) {
                k.led_update(l.into());
            }
        }
    }

    /// Mouse, touchpad and keyboard settings.
    pub fn apply_input_settings(&mut self) {
        let (delay, rate) = (self.cfg.num("KeyRepeatDelay", 300).clamp(50, 5000), self.cfg.num("KeyRepeatRate", 30).clamp(0, 200));
        if let Some(k) = self.seat.get_keyboard() {
            k.change_repeat_info(rate, delay);
            let want = (self.cfg.st("KeyboardLayout").to_string(), self.cfg.st("KeyboardVariant").to_string(), self.cfg.st("KeyboardOptions").to_string());
            if want != self.xkb {
                let layout = if want.0.is_empty() { self.host_layout.clone() } else { want.0.clone() };
                let x = smithay::input::keyboard::XkbConfig {
                    layout: &layout,
                    variant: &want.1,
                    options: Some(want.2.clone()).filter(|o| !o.is_empty()),
                    ..Default::default()
                };
                if let Err(e) = k.set_xkb_config(self, x) {
                    eprintln!("wmaker: keyboard layout \"{layout}\": {e}");
                }
                self.xkb = want;
            }
        }
        let speed = self.cfg.st("PointerSpeed").parse::<f64>().unwrap_or(0.0).clamp(-1.0, 1.0);
        let (flat, natural, tap, left) =
            (self.cfg.flag("PointerFlat"), self.cfg.flag("NaturalScroll"), !self.cfg.st("TapToClick").eq_ignore_ascii_case("no"), self.cfg.flag("LeftHanded"));
        let Some(Backend::Drm(d)) = &mut self.backend else { return };
        for v in &mut d.devices {
            // Devices that lack a setting refuse it, which is fine.
            let _ = v.config_accel_set_speed(speed);
            let _ = v.config_accel_set_profile(if flat { input::AccelProfile::Flat } else { input::AccelProfile::Adaptive });
            let _ = v.config_scroll_set_natural_scroll_enabled(natural);
            let _ = v.config_tap_set_enabled(tap);
            let _ = v.config_left_handed_set(left);
        }
    }
}
