//! Window Maker Alya: Window Maker as a Wayland compositor.
mod apptheme;
mod autostart;
mod awake;
mod files;
mod backend;
mod clip;
mod config;
mod cursor;
mod dock;
mod draw;
mod drm;
mod edid;
mod focus;
mod games;
mod greeter;
mod handlers;
mod input;
mod launch;
mod launcher;
mod layers;
mod levels;
mod lock;
mod media;
mod menu;
mod notes;
mod nvidia;
mod panel;
mod power;
mod render;
mod saver;
mod screen;
mod session;
mod share;
mod shot;
mod state;
mod wallpaper;
mod x11;

use backend::Backend;
use handlers::ClientState;
use smithay::backend::allocator::Fourcc;
use smithay::backend::egl::EGLDevice;
use smithay::backend::renderer::{damage::OutputDamageTracker, gles::GlesRenderer, ImportDma};
use smithay::input::{keyboard::XkbConfig, SeatState};
use smithay::reexports::calloop::{channel, generic::Generic, EventLoop, Interest, Mode as IoMode, PostAction};
use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode as KdeMode;
use smithay::reexports::wayland_server::Display;
use smithay::utils::Transform;
use smithay::wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState};
use smithay::wayland::shell::{
    kde::decoration::KdeDecorationState,
    xdg::{decoration::XdgDecorationState, XdgShellState},
};
use smithay::wayland::{
    compositor::CompositorState, output::OutputManagerState, selection::data_device::DataDeviceState, selection::primary_selection::PrimarySelectionState, shm::ShmState,
    single_pixel_buffer::SinglePixelBufferState, socket::ListeningSocketSource, viewporter::ViewporterState,
};
use smithay::wayland::{
    cursor_shape::CursorShapeManagerState, fractional_scale::FractionalScaleManagerState, idle_inhibit::IdleInhibitManagerState, idle_notify::IdleNotifierState,
    keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState, pointer_constraints::PointerConstraintsState, pointer_gestures::PointerGesturesState,
    relative_pointer::RelativePointerManagerState, session_lock::SessionLockManagerState, xdg_activation::XdgActivationState,
    xwayland_keyboard_grab::XWaylandKeyboardGrabState, xwayland_shell::XWaylandShellState,
};
use state::{Protocols, State};
use std::sync::Arc;

const USAGE: &str = "\
wmaker-alya [options]                  run in a window of the current desktop, or as a
                                       session of its own when started from a text console
  --size WIDTHxHEIGHT                  size of that window (default 1280x800)
  --exec COMMAND                       start a program right away
  --tty                                always as a session of its own
  --headless                           no window; read test commands from standard input;
                                       --size 1920x1080@1.5 may be repeated for several monitors
  --greeter COMMAND                    login screen: show only this program, which locks the
                                       screen, and end as soon as it unlocks
  --control FIFO                       test commands from a named pipe, in any mode

wmaker-alya --set-wallpaper FILE [--mode fill|fit|stretch|center|tile] [--workspace N]
                                       change the wallpaper, also of a running instance";

fn main() {
    if let Err(e) = real_main() {
        eprintln!("wmaker-alya: {e}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<(), String> {
    let (mut size, mut exec, mut headless, mut tty) = (vec![], vec![], false, false);
    let (mut control, mut greeter) = (None, None);
    let (mut wall, mut mode, mut ws) = (None, "fill".to_string(), None);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{a}: value missing"));
        match a.as_str() {
            "--size" => {
                size.push(backend::parse_size(&val()?).ok_or("--size: expected for example 1280x800")?);
            }
            "--tty" => tty = true,
            "--exec" => exec.push(val()?),
            "--greeter" => greeter = Some(val()?),
            "--control" => control = Some(val()?),
            "--headless" => headless = true,
            "--set-wallpaper" => wall = Some(val()?),
            "--mode" => mode = val()?,
            "--workspace" => ws = Some(val()?.parse::<usize>().ok().filter(|n| (1..=100).contains(n)).ok_or("--workspace: expected a number from 1")? - 1),
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("unknown option {a}\n{USAGE}")),
        }
    }
    if let Some(f) = wall {
        return menu::set_wallpaper(&f, &mode, ws);
    }
    if size.is_empty() {
        size.push((1280, 800, 1.0));
    }
    let has = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    let kind = match () {
        _ if headless => Kind::Headless,
        _ if tty || !(has("WAYLAND_DISPLAY") || has("DISPLAY")) => Kind::Tty,
        _ => Kind::Window,
    };
    // Otherwise glibc keeps the memory of every picture that was ever scaled: 200 MB after four wallpapers in 4K.
    #[cfg(target_env = "gnu")]
    // SAFETY: only sets a number, before any other thread starts.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 256 * 1024);
    }
    launch::clean_env();
    run(size, exec, kind, control, greeter)
}

#[derive(PartialEq)]
enum Kind {
    Window,
    Headless,
    Tty,
}

fn run(size: Vec<(i32, i32, f64)>, exec: Vec<String>, kind: Kind, control: Option<String>, greeter: Option<String>) -> Result<(), String> {
    let err = |e: &dyn std::fmt::Display| e.to_string();
    let mut ev: EventLoop<'static, State> = EventLoop::try_new().map_err(|e| err(&e))?;
    let display: Display<State> = Display::new().map_err(|e| err(&e))?;
    let (dh, h) = (display.handle(), ev.handle());

    let (mut winit, mut sources, mut outputs) = (None, None, vec![]);
    let mut back = match kind {
        Kind::Headless => {
            outputs = size.iter().enumerate().map(|(i, s)| (backend::output(i + 1, s.0, s.1), s.2)).collect();
            backend::headless()?
        }
        Kind::Tty => {
            let (d, s) = drm::open()?;
            sources = Some(s);
            Backend::Drm(Box::new(d))
        }
        Kind::Window => {
            use smithay::reexports::winit::{dpi::LogicalSize, platform::wayland::WindowAttributesWayland, window::WindowAttributes};
            let attr = WindowAttributes::default()
                .with_surface_size(LogicalSize::new(size[0].0 as f64, size[0].1 as f64))
                .with_title("Window Maker Alya")
                .with_platform_attributes(Box::new(WindowAttributesWayland::default().with_name("wmaker-alya", "")));
            let (gfx, w) = smithay::backend::winit::init_from_attributes::<GlesRenderer>(attr).map_err(|e| err(&e))?;
            let s = gfx.window_size();
            let o = backend::output(1, s.w, s.h);
            // winit's EGL surface is upside down
            o.change_current_state(None, Some(Transform::Flipped180), None, None);
            winit = Some(w);
            let b = Backend::Winit { damage: OutputDamageTracker::from_output(&o), cursor: None, gfx: Box::new(gfx) };
            if let Backend::Winit { gfx, .. } = &b {
                outputs = vec![(o, gfx.scale_factor())];
            }
            b
        }
    };

    let mut dmabuf = DmabufState::new();
    let r = back.renderer();
    let formats = r.dmabuf_formats();
    let node = EGLDevice::device_for_display(r.egl_context().display()).ok().and_then(|d| {
        use std::os::unix::fs::MetadataExt;
        Some(std::fs::metadata(d.render_device_path().ok()?).ok()?.rdev())
    });
    let plain = node.and_then(|n| DmabufFeedbackBuilder::new(n, formats.clone()).build().ok());
    if let (Backend::Drm(d), Some(n)) = (&mut back, node) {
        d.render_node = Some((n, formats.clone()));
    }
    match plain.clone() {
        Some(f) => {
            dmabuf.create_global_with_default_feedback::<State>(&dh, &f);
        }
        None if formats.iter().next().is_some() => {
            dmabuf.create_global::<State>(&dh, formats);
        }
        None => {}
    }

    let mut seats = SeatState::new();
    let mut seat = seats.new_wl_seat(&dh, "seat0");
    let layout = std::env::var("XKB_DEFAULT_LAYOUT").ok().or_else(host_layout).unwrap_or_default();
    let xkb = XkbConfig { layout: &layout, ..Default::default() };
    if seat.add_keyboard(xkb, 300, 30).is_err() {
        wmcommon::log!("keyboard layout \"{layout}\" not usable, taking the default");
        seat.add_keyboard(XkbConfig::default(), 300, 30).map_err(|e| err(&e))?;
    }
    seat.add_pointer();

    ViewporterState::new::<State>(&dh);
    SinglePixelBufferState::new::<State>(&dh);
    FractionalScaleManagerState::new::<State>(&dh);
    RelativePointerManagerState::new::<State>(&dh);
    PointerGesturesState::new::<State>(&dh);
    PointerConstraintsState::new::<State>(&dh);
    CursorShapeManagerState::new::<State>(&dh);
    XWaylandKeyboardGrabState::new::<State>(&dh);
    XdgDecorationState::new::<State>(&dh);
    IdleInhibitManagerState::new::<State>(&dh);
    let p = Protocols {
        compositor: CompositorState::new::<State>(&dh),
        xdg: XdgShellState::new::<State>(&dh),
        layer_shell: smithay::wayland::shell::wlr_layer::WlrLayerShellState::new::<State>(&dh),
        kde: KdeDecorationState::new::<State>(&dh, KdeMode::Server),
        shm: ShmState::new::<State>(&dh, [Fourcc::Abgr8888, Fourcc::Xbgr8888].iter().filter_map(|f| smithay::wayland::shm::fourcc_to_shm_format(*f)).collect::<Vec<_>>()),
        dmabuf,
        outputs: OutputManagerState::new_with_xdg_output::<State>(&dh),
        seats,
        data_device: DataDeviceState::new::<State>(&dh),
        primary: PrimarySelectionState::new::<State>(&dh),
        seat,
        activation: XdgActivationState::new::<State>(&dh),
        xwl_shell: XWaylandShellState::new::<State>(&dh),
        lock: SessionLockManagerState::new::<State, _>(&dh, |_| true),
        idle: IdleNotifierState::new(&dh, h.clone()),
        shortcuts: KeyboardShortcutsInhibitState::new::<State>(&dh),
        share: share::Share::new(&dh, back.renderer()),
        games: games::Games::new(&dh, plain),
    };

    let sock = ListeningSocketSource::new_auto().map_err(|e| err(&e))?;
    let socket = sock.socket_name().to_string_lossy().into_owned();
    h.insert_source(sock, |stream, _, s: &mut State| {
        if let Err(e) = s.dh.insert_client(stream, Arc::new(ClientState::default())) {
            wmcommon::log!("client refused: {e}");
        }
    })
    .map_err(|e| err(&e))?;
    h.insert_source(Generic::new(display, Interest::READ, IoMode::Level), |_, d, s: &mut State| {
        // SAFETY: the display is never dropped or replaced inside the callback.
        unsafe { d.get_mut().dispatch_clients(s) }?;
        Ok(PostAction::Continue)
    })
    .map_err(|e| err(&e))?;

    let (tx, rx) = channel::channel();
    h.insert_source(rx, |e, _, s: &mut State| {
        if let channel::Event::Msg(m) = e {
            s.loaded(m);
        }
    })
    .map_err(|e| err(&e))?;

    let mut st = State::new(dh, ev.get_signal(), socket.clone(), p, h.clone(), wallpaper::Loader::new(tx), exec, layout);
    st.backend = Some(back);
    st.greeter = greeter;
    for (o, scale) in outputs {
        st.add_screen(o, scale, 0);
    }
    if let Some(w) = winit {
        backend::start_winit(&h, w, ev.get_signal())?;
    }
    if let Some(src) = sources {
        st.env = vec![("XCURSOR_THEME".into(), st.themes.name.clone())];
        // 24 is what everybody assumes; X11 programs need a larger value on scaled monitors, see x11.rs.
        if st.themes.size != 24 {
            st.env.push(("XCURSOR_SIZE".into(), st.themes.size.to_string()));
        }
        drm::attach(&h, src)?;
        st.start_syncobj();
        st.scan_monitors();
        let m = st.main;
        st.ptr = ((m.x + m.w / 2) as f64, (m.y + m.h / 2) as f64).into();
    }
    st.apply_input_settings();
    st.notes_setup();
    State::start_timers(&h);
    if let Some(f) = control {
        // Opened for writing too, so that it stays open when a sender is done.
        let f = std::fs::File::options().read(true).write(true).open(&f).map_err(|e| format!("{f}: {e}"))?;
        State::start_script(&h, Some(f));
    } else if kind == Kind::Headless {
        State::start_script(&h, None);
    }
    wmcommon::log!("WAYLAND_DISPLAY={socket}");
    if st.greeter.is_none() {
        st.start_xwayland();
    } else {
        st.autostart();
    }
    ev.run(None, &mut st, |s| {
        s.pulse();
        // Each monitor asks for its next picture as soon as it has shown the last one.
        if s.is_drm() {
            s.redraw();
        }
        let _ = s.dh.flush_clients();
    })
    .map_err(|e| err(&e))?;
    if st.is_drm() && st.greeter.is_none() {
        stop_services(&mut ev, &mut st);
    }
    Ok(())
}

/// Ends the user services of this session while their windows still have a compositor. Afterwards the portals
/// would break, start once more without a screen and crash; that start also keeps systemd from ending the session.
fn stop_services(ev: &mut EventLoop<'static, State>, st: &mut State) {
    if !std::path::Path::new("/run/systemd/system").exists() {
        return;
    }
    let stop = std::process::Command::new("systemctl")
        // Patterns, as systemctl stops nothing at all when one of several names does not exist.
        .args(["--user", "stop", "xdg-desktop-portal*.service", "plasma-xdg-desktop-portal*.service", "wmaker-alya-session.*"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let Ok(mut stop) = stop else { return };
    // They may still have something to ask before they end, so the loop goes on. Nothing may hold up the logout for long.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while matches!(stop.try_wait(), Ok(None)) && std::time::Instant::now() < until {
        if ev.dispatch(Some(std::time::Duration::from_millis(20)), st).is_err() {
            break;
        }
        let _ = st.dh.flush_clients();
    }
}

/// Keyboard layout of the desktop around us (KDE), then of the system.
fn host_layout() -> Option<String> {
    let find = |f: std::path::PathBuf, key: &str| {
        let s = std::fs::read_to_string(f).ok()?;
        let v = s.lines().find_map(|l| l.trim().strip_prefix(key)?.trim_start().strip_prefix('='))?.trim().trim_matches('"').to_string();
        (!v.is_empty()).then_some(v)
    };
    find(wmcommon::desktop::home().join(".config/kxkbrc"), "LayoutList")
        .or_else(|| find("/etc/vconsole.conf".into(), "XKBLAYOUT"))
        .or_else(|| {
            // Debian and its relatives
            find("/etc/default/keyboard".into(), "XKBLAYOUT")
        })
        .or_else(|| {
            let s = std::fs::read_to_string("/etc/X11/xorg.conf.d/00-keyboard.conf").ok()?;
            Some(s.lines().find(|l| l.contains("XkbLayout"))?.split('"').nth(3)?.to_string())
        })
        .or_else(|| {
            // Console keymaps such as "de-latin1" mostly begin with the name of the layout.
            let k = find("/etc/vconsole.conf".into(), "KEYMAP")?;
            let l = k.split(['-', '_', '.']).next()?.to_string();
            (l.len() == 2).then_some(l)
        })
}
