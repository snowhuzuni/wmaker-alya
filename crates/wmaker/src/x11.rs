//! X11 programs through Xwayland; Window Maker is their window manager.
use crate::clip::Sel;
use crate::config::{MAX_H, MAX_V};
use crate::handlers::ClientState;
use crate::state::{Drag, Rect, State, Win};
use smithay::desktop::Window;
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::selection::data_device::{
    clear_data_device_selection, current_data_device_selection_userdata, request_data_device_client_selection, set_data_device_selection,
};
use smithay::wayland::selection::primary_selection::{
    clear_primary_selection, current_primary_selection_userdata, request_primary_client_selection, set_primary_selection,
};
use smithay::wayland::selection::SelectionTarget;
use smithay::wayland::xwayland_shell::{XWaylandShellHandler, XWaylandShellState};
use smithay::xwayland::xwm::{Reorder, ResizeEdge, WmWindowProperty, WmWindowType, XwmId};
use smithay::xwayland::{X11Surface, X11Wm, XWayland, XWaylandEvent, XwmHandler};
use std::os::fd::OwnedFd;
use std::process::Stdio;

impl State {
    /// Starts the X server. The session's programs wait for it, so that they find their DISPLAY.
    pub fn start_xwayland(&mut self) {
        let r = XWayland::spawn(&self.dh, None, std::iter::empty::<(String, String)>(), std::iter::empty::<String>(), true, Stdio::null(), Stdio::null(), |_| ());
        let (x, client) = match r {
            Ok(v) => v,
            Err(e) => {
                eprintln!("wmaker: no X11 programs, Xwayland does not start: {e}");
                return self.autostart();
            }
        };
        let dh = self.dh.clone();
        let r = self.handle.insert_source(x, move |e, _, s: &mut State| match e {
            XWaylandEvent::Ready { x11_socket, display_number } => {
                match X11Wm::start_wm(s.handle.clone(), &dh, x11_socket, client.clone()) {
                    Ok(mut wm) => {
                        s.x_client = Some(client.clone());
                        let (i, h) = s.themes.raw(s.x_want());
                        if let Err(e) = wm.set_cursor(&i.bytes(), (i.w as u16, i.h as u16).into(), (h.0 as u16, h.1 as u16).into()) {
                            eprintln!("wmaker: X11 cursor: {e}");
                        }
                        s.xwm = Some(wm);
                        s.xdisplay = Some(display_number);
                        s.x_scale = 0.0;
                        eprintln!("wmaker: DISPLAY=:{display_number}");
                        s.layout();
                    }
                    Err(e) => eprintln!("wmaker: no X11 programs: {e}"),
                }
                s.autostart();
            }
            XWaylandEvent::Error => {
                eprintln!("wmaker: no X11 programs, Xwayland failed to start");
                s.autostart();
            }
        });
        if let Err(e) = r {
            eprintln!("wmaker: Xwayland: {e}");
            self.autostart();
        }
    }

    /// Scale at which X11 programs draw. There is one for all of them, so the sharpest monitor decides.
    fn x_want(&self) -> f64 {
        if self.cfg.flag("X11ScaledByCompositor") {
            return 1.0;
        }
        self.screens.iter().map(|s| s.scale).fold(1.0, f64::max)
    }

    /// Lets X11 programs draw in real pixels instead of enlarging their picture. Call before the
    /// monitors are announced.
    pub fn x_rescale(&mut self) {
        let (Some(c), want) = (&self.x_client, self.x_want()) else { return };
        if self.x_scale == want {
            return;
        }
        compositor_state(c).set_client_scale(want);
        self.x_scale = want;
        // Toolkits know whole steps for the interface and take the rest from the font size.
        let step = want.floor().max(1.0);
        let cursor = (self.themes.size as f64 * want).round() as i32;
        let dpi = |f: f64| ((96.0 * 1024.0 * f).round() as i32).into();
        let set: Vec<(String, smithay::xwayland::xwm::settings::Value)> = vec![
            ("Xft/DPI".into(), dpi(want)),
            ("Gdk/UnscaledDPI".into(), dpi(want / step)),
            ("Gdk/WindowScalingFactor".into(), (step as i32).into()),
            ("Gtk/CursorThemeSize".into(), cursor.into()),
            ("Gtk/CursorThemeName".into(), self.themes.name.clone().into()),
        ];
        let (i, h) = self.themes.raw(want);
        if let Some(x) = &mut self.xwm {
            if let Err(e) = x.set_xsettings(set.into_iter()) {
                eprintln!("wmaker: X11 settings: {e}");
            }
            let _ = x.set_cursor(&i.bytes(), (i.w as u16, i.h as u16).into(), (h.0 as u16, h.1 as u16).into());
        }
        if let Some(n) = self.xdisplay {
            std::thread::spawn(move || {
                if let Err(e) = resources(n, &[("Xft.dpi", (96.0 * want).round() as i32), ("Xcursor.size", cursor)]) {
                    eprintln!("wmaker: X11 resources: {e}");
                }
            });
        }
        // Same place and size as before, in the new pixels.
        for x in self.wins.iter().filter_map(|w| w.x11()) {
            let _ = x.configure(x.last_configure());
        }
    }

    fn x_win(&mut self, x: &X11Surface) -> Option<&mut Win> {
        self.wins.iter_mut().find(|w| w.window.x11_surface() == Some(x))
    }
    fn x_id(&self, x: &X11Surface) -> Option<u32> {
        self.wins.iter().find(|w| w.x11() == Some(x)).map(|w| w.id)
    }
    /// Maximizing and fullscreen from the program's side; `on` None toggles nothing.
    fn x_max(&mut self, x: &X11Surface, on: bool) {
        let Some(id) = self.x_id(x) else { return };
        if self.win(id).is_some_and(|w| w.mapped && (w.max == MAX_H | MAX_V) != on) {
            self.maximize(id, MAX_H | MAX_V);
        }
    }
    fn x_full(&mut self, x: &X11Surface, on: bool) {
        match self.x_id(x) {
            Some(id) => self.set_fullscreen(id, on),
            // Not mapped yet: map_window_request looks at the flag.
            None => {
                let _ = x.set_fullscreen(on);
            }
        }
    }
    fn refresh_frame(&mut self, x: &X11Surface) {
        let bare = matches!(
            x.window_type(),
            Some(
                WmWindowType::Splash
                    | WmWindowType::Notification
                    | WmWindowType::Desktop
                    | WmWindowType::Dock
                    | WmWindowType::Tooltip
                    | WmWindowType::DropdownMenu
                    | WmWindowType::PopupMenu
            )
        );
        let framed = !x.is_decorated() && !bare;
        if let Some(w) = self.x_win(x).filter(|w| w.framed != framed) {
            w.framed = framed;
            self.dirty = true;
        }
    }
    /// Old games just open a window without a frame that is as large as the monitor. It belongs above the dock.
    fn x_old_full(&mut self, id: u32, x: &X11Surface, w: i32, h: i32) -> bool {
        let plain = matches!(x.window_type(), None | Some(WmWindowType::Normal));
        plain && self.win(id).is_some_and(|w| !w.framed && !w.full && !w.dockapp) && self.x_covers(x, w, h)
    }
    fn x_names(&mut self, x: &X11Surface) {
        let (title, mut class) = (no_nul(&x.title()), no_nul(&x.class()));
        if class.is_empty() {
            class = Some(no_nul(&x.instance())).filter(|i| !i.is_empty()).unwrap_or_else(|| title.clone());
        }
        if let Some(w) = self.x_win(x) {
            w.title = title;
            w.app_id = class;
        }
        self.dirty = true;
    }
}

/// X11 text may contain NUL bytes, Wayland text must not: sending it on would end the whole session.
fn no_nul(s: &str) -> String {
    s.trim_end_matches('\0').replace('\0', " ")
}

impl XWaylandShellHandler for State {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwl_shell
    }
    fn surface_associated(&mut self, _: XwmId, _: smithay::reexports::wayland_server::protocol::wl_surface::WlSurface, x: X11Surface) {
        // Only now can the window receive keyboard events and learn its monitor.
        if let Some(id) = self.x_id(&x) {
            if self.focused == Some(id) {
                self.set_focus(Some(id));
            }
            self.update_outputs();
        }
        if self.games.over.as_ref() == Some(&x) {
            self.set_focus(self.focused);
        }
        self.dirty = true;
    }
}

impl XwmHandler for State {
    fn xwm_state(&mut self, _: XwmId) -> &mut X11Wm {
        self.xwm.as_mut().expect("X11 events only arrive while the window manager runs")
    }
    fn new_window(&mut self, _: XwmId, _: X11Surface) {}
    fn new_override_redirect_window(&mut self, _: XwmId, _: X11Surface) {}

    fn map_window_request(&mut self, _: XwmId, x: X11Surface) {
        if x.set_mapped(true).is_err() {
            return;
        }
        if let Some(id) = self.x_id(&x) {
            return self.activate(id);
        }
        let asked = self.games.asked.remove(&x.window_id()).unwrap_or_else(|| x.last_configure());
        // A position is only honoured if the user gave it, for example with -geometry.
        let fixed = x.size_hints().and_then(|h| h.position).filter(|p| format!("{:?}", p.0).contains("User"));
        let id = self.add_window(Window::new_x11_window(x.clone()));
        self.x_names(&x);
        self.refresh_frame(&x);
        let (mut full, max) = (x.is_fullscreen(), x.is_maximized());
        let old = !full && !max && self.x_old_full(id, &x, asked.size.w, asked.size.h);
        full |= old;
        let want = self.x_opens(id, &x, Rect::new(asked.loc.x, asked.loc.y, asked.size.w, asked.size.h));
        if let Some(w) = self.win_mut(id) {
            w.full = full;
            w.legacy = old;
            w.want = want;
            w.max = if max { MAX_H | MAX_V } else { 0 };
            w.configure(asked.size.w, asked.size.h);
        }
        self.map(id);
        if let Some((_, px, py)) = fixed.filter(|_| !full && !max) {
            let q = self.clamp((px as f64 / self.x_scale, py as f64 / self.x_scale).into());
            let th = self.win(id).map_or(0, |w| self.th(w));
            if let Some(w) = self.win_mut(id) {
                // The position means the corner of the frame, not of the contents.
                let b = i32::from(th > 0);
                (w.x, w.y) = (q.x as i32 + b, q.y as i32 + th + b);
                w.sync_pos();
            }
        }
    }

    fn map_window_notify(&mut self, _: XwmId, _: X11Surface) {
        // Only now does the X server's list know the window.
        self.restack_x11();
    }

    fn mapped_override_redirect_window(&mut self, _: XwmId, x: X11Surface) {
        self.over.retain(|o| *o != x);
        // Holds a tray icon whose picture is in the tile; nobody should see or hit it here.
        if x.class() == "wmsystemtray-xembed" {
            return;
        }
        let g = x.last_configure().size;
        if matches!(x.window_type(), None | Some(WmWindowType::Normal)) && self.x_covers(&x, g.w, g.h) {
            self.games.over = Some(x.clone());
            self.set_focus(self.focused);
        }
        self.over.push(x);
        self.dirty = true;
    }

    fn unmapped_window(&mut self, _: XwmId, x: X11Surface) {
        self.over.retain(|o| *o != x);
        if self.games.over.take_if(|o| *o == x).is_some() {
            self.set_focus(self.focused);
        }
        if let Some(id) = self.x_id(&x) {
            self.remove_id(id);
        }
        if !x.is_override_redirect() {
            let _ = x.set_mapped(false);
        }
        self.dirty = true;
    }

    fn destroyed_window(&mut self, x_id: XwmId, x: X11Surface) {
        self.games.asked.remove(&x.window_id());
        self.unmapped_window(x_id, x);
    }

    #[allow(clippy::too_many_arguments)]
    fn configure_request(&mut self, _: XwmId, x: X11Surface, px: Option<i32>, py: Option<i32>, w: Option<u32>, h: Option<u32>, _: Option<Reorder>) {
        let mut g = self.games.asked.get(&x.window_id()).copied().unwrap_or_else(|| x.last_configure());
        if let Some(w) = w {
            g.size.w = (w as i32).max(1);
        }
        if let Some(h) = h {
            g.size.h = (h as i32).max(1);
        }
        // A program that names the place of a monitor wants to go there, also in fullscreen.
        let there = match (px, py) {
            (Some(x0), Some(y0)) => self.x_asks(&x, Rect::new(x0, y0, g.size.w, g.size.h)),
            _ => None,
        };
        let busy = self.x_win(&x).is_some_and(|w| w.full || w.max != 0);
        match self.x_id(&x) {
            // Windows we manage keep their place, unless a dialog-like program moves itself.
            Some(id) => {
                if let Some((true, legacy)) = self.win(id).map(|w| (w.full, w.legacy)) {
                    // The resolution may have changed just now, or an old game goes back to a window.
                    if !legacy || self.x_covers(&x, g.size.w, g.size.h) {
                        if let Some(i) = there {
                            self.to_screen(id, i);
                        }
                        self.x_refit(id, &x);
                        let _ = x.configure(None);
                        return;
                    }
                    self.set_fullscreen(id, false);
                } else if busy {
                    let _ = x.configure(None);
                    return;
                } else if self.x_old_full(id, &x, g.size.w, g.size.h) {
                    if let Some(w) = self.win_mut(id) {
                        w.legacy = true;
                    }
                    if let Some(i) = there {
                        self.to_screen(id, i);
                    }
                    return self.set_fullscreen(id, true);
                }
                let e = x.frame_extents();
                if let (Some(nx), Some(ny)) = (px, py) {
                    let th = self.win(id).map_or(0, |w| self.th(w));
                    let q = self.clamp(((nx + e.left) as f64, (ny + e.top).max(0) as f64).into());
                    if let Some(w) = self.win_mut(id) {
                        (w.x, w.y) = (q.x as i32, (q.y as i32).max(th));
                    }
                }
                if let Some(w) = self.win(id) {
                    g.loc = (w.x - e.left, w.y - e.top).into();
                }
            }
            None => {
                g.loc = (px.unwrap_or(g.loc.x), py.unwrap_or(g.loc.y)).into();
                self.games.asked.insert(x.window_id(), g);
            }
        }
        let _ = x.configure(g);
        self.dirty = true;
    }

    fn configure_notify(&mut self, _: XwmId, _: X11Surface, _: Rectangle<i32, Logical>, _: Option<u32>) {
        self.dirty = true;
    }

    fn property_notify(&mut self, _: XwmId, x: X11Surface, p: WmWindowProperty) {
        match p {
            WmWindowProperty::Title | WmWindowProperty::Class => self.x_names(&x),
            WmWindowProperty::MotifHints | WmWindowProperty::WindowType => self.refresh_frame(&x),
            _ => {}
        }
    }

    fn maximize_request(&mut self, _: XwmId, x: X11Surface) {
        self.x_max(&x, true);
    }
    fn unmaximize_request(&mut self, _: XwmId, x: X11Surface) {
        self.x_max(&x, false);
    }
    fn fullscreen_request(&mut self, _: XwmId, x: X11Surface) {
        self.x_full(&x, true);
    }
    fn unfullscreen_request(&mut self, _: XwmId, x: X11Surface) {
        self.x_full(&x, false);
    }
    fn minimize_request(&mut self, _: XwmId, x: X11Surface) {
        if let Some(id) = self.x_id(&x) {
            self.miniaturize(id);
        }
    }
    fn unminimize_request(&mut self, _: XwmId, x: X11Surface) {
        if let Some(id) = self.x_id(&x) {
            self.activate(id);
        }
    }
    fn active_window_request(&mut self, _: XwmId, x: X11Surface, _: u32, _: Option<X11Surface>) {
        if let Some(id) = self.x_id(&x) {
            self.activate(id);
        }
    }

    fn resize_request(&mut self, _: XwmId, x: X11Surface, _: u32, e: ResizeEdge) {
        let edges = match e {
            ResizeEdge::Left => 1,
            ResizeEdge::Right => 2,
            ResizeEdge::Top => 4,
            ResizeEdge::Bottom => 8,
            ResizeEdge::TopLeft => 5,
            ResizeEdge::TopRight => 6,
            ResizeEdge::BottomLeft => 9,
            ResizeEdge::BottomRight => 10,
        };
        if let Some(id) = self.x_id(&x).filter(|_| self.take_button()) {
            self.start_resize(id, edges);
        }
    }
    fn move_request(&mut self, _: XwmId, x: X11Surface, _: u32) {
        if let Some(id) = self.x_id(&x).filter(|_| self.take_button()) {
            let (px, py) = (self.ptr.x as i32, self.ptr.y as i32);
            if let Some(w) = self.win(id) {
                self.drag = Some(Drag::Move { id, dx: px - w.x, dy: py - w.y, moved: false });
            }
        }
    }

    // ---- clipboard -----------------------------------------------------------------------

    fn allow_selection_access(&mut self, _: XwmId, _: SelectionTarget) -> bool {
        // Only the focused program may read the clipboard, as on Wayland.
        !self.locked() && self.focused.and_then(|f| self.win(f)).is_some_and(|w| w.x11().is_some())
    }
    fn send_selection(&mut self, _: XwmId, t: SelectionTarget, mime: String, fd: OwnedFd) {
        let own = current_data_device_selection_userdata(&self.seat).filter(|_| t == SelectionTarget::Clipboard).map(|u| u.clone());
        if let Some(Sel::Own(c)) = own {
            return crate::clip::serve(&c, fd);
        }
        let r = match t {
            SelectionTarget::Clipboard => request_data_device_client_selection(&self.seat, mime, fd).map_err(|e| e.to_string()),
            SelectionTarget::Primary => request_primary_client_selection(&self.seat, mime, fd).map_err(|e| e.to_string()),
        };
        if let Err(e) = r {
            eprintln!("wmaker: clipboard to X11: {e}");
        }
    }
    fn new_selection(&mut self, _: XwmId, t: SelectionTarget, mimes: Vec<String>) {
        match t {
            SelectionTarget::Clipboard => {
                set_data_device_selection(&self.dh, &self.seat, mimes.clone(), Sel::X11);
                self.copied(&mimes);
            }
            SelectionTarget::Primary => set_primary_selection(&self.dh, &self.seat, mimes, Sel::X11),
        }
    }
    fn cleared_selection(&mut self, _: XwmId, t: SelectionTarget) {
        match t {
            SelectionTarget::Clipboard if matches!(current_data_device_selection_userdata(&self.seat).as_deref(), Some(Sel::X11)) => {
                clear_data_device_selection(&self.dh, &self.seat)
            }
            SelectionTarget::Primary if current_primary_selection_userdata(&self.seat).is_some() => clear_primary_selection(&self.dh, &self.seat),
            _ => {}
        }
    }

    fn disconnected(&mut self, _: XwmId) {
        eprintln!("wmaker: the X server is gone");
        self.xwm = None;
        self.x_client = None;
        self.xdisplay = None;
        self.games.x_gone();
        self.over.clear();
        let gone: Vec<u32> = self.wins.iter().filter(|w| w.x11().is_some()).map(|w| w.id).collect();
        gone.into_iter().for_each(|id| self.remove_id(id));
    }
}

/// Xwayland is started by us and carries no ClientState of ours.
pub fn compositor_state(c: &smithay::reexports::wayland_server::Client) -> &smithay::wayland::compositor::CompositorClientState {
    if let Some(d) = c.get_data::<ClientState>() {
        return &d.compositor;
    }
    &c.get_data::<smithay::xwayland::XWaylandClientData>().expect("client of unknown origin").compositor_state
}

/// Replaces entries of the X resource database, which programs like xterm and those using Qt read at their start.
fn resources(display: u32, set: &[(&str, i32)]) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::{connection::Connection, protocol::xproto::*, wrapper::ConnectionExt as _};
    let (c, n) = x11rb::connect(Some(&format!(":{display}")))?;
    let root = c.setup().roots[n].root;
    let old = c.get_property(false, root, AtomEnum::RESOURCE_MANAGER, AtomEnum::STRING, 0, 1 << 20)?.reply()?.value;
    let old = String::from_utf8_lossy(&old).into_owned();
    let mut new: String = old.lines().filter(|l| !set.iter().any(|s| l.split(':').next() == Some(s.0))).map(|l| format!("{l}\n")).collect();
    for (k, v) in set {
        new += &format!("{k}:\t{v}\n");
    }
    c.change_property8(PropMode::REPLACE, root, AtomEnum::RESOURCE_MANAGER, AtomEnum::STRING, new.as_bytes())?.check()?;
    Ok(())
}
