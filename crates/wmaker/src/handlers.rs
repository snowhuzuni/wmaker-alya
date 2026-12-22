//! Wayland protocol glue.
use crate::clip::Sel;
use crate::focus::KeyboardFocus;
use crate::state::{Drag, Rect, State};
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::renderer::{
    utils::{on_commit_buffer_handler, with_renderer_surface_state},
    ImportDma,
};
use smithay::desktop::{find_popup_root_surface, get_popup_toplevel_coords, PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, Window};
use smithay::input::dnd::{DnDGrab, DndGrabHandler, DndTarget, GrabType, Source};
use smithay::input::keyboard::LedState;
use smithay::input::pointer::{CursorImageStatus, Focus, PointerHandle};
use smithay::input::tablet::TabletSeatHandler;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge;
use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::{Mode as KdeMode, OrgKdeKwinServerDecoration};
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::{wl_buffer, wl_output, wl_seat, wl_surface::WlSurface};
use smithay::reexports::wayland_server::{Client, Resource, WEnum};
use smithay::utils::{Logical, Point, Rectangle, Serial};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler, CompositorState};
use smithay::wayland::dmabuf::{DmabufFeedback, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier};
use smithay::wayland::fractional_scale::{with_fractional_scale, FractionalScaleHandler};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::pointer_constraints::{with_pointer_constraint, ConstraintRemove, PointerConstraint, PointerConstraintsHandler};
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::selection::data_device::{set_data_device_focus, DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler};
use smithay::wayland::selection::primary_selection::{set_primary_focus, PrimarySelectionHandler, PrimarySelectionState};
use smithay::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};
use smithay::wayland::shell::kde::decoration::{KdeDecorationHandler, KdeDecorationState};
use smithay::wayland::shell::xdg::{
    decoration::XdgDecorationHandler, PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState, XdgToplevelSurfaceData,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::xdg_activation::{XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData};
use smithay::wayland::xwayland_keyboard_grab::XWaylandKeyboardGrabHandler;
use std::os::fd::OwnedFd;
use std::sync::atomic::{AtomicBool, Ordering};

/// Kept at a surface: its program asked us to draw the frame.
#[derive(Default)]
struct WantsFrame(AtomicBool);

#[derive(Default)]
pub struct ClientState {
    pub compositor: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

impl CompositorHandler for State {
    fn new_surface(&mut self, s: &WlSurface) {
        crate::games::wait_for_picture(s);
    }
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }
    fn client_compositor_state<'a>(&self, c: &'a Client) -> &'a CompositorClientState {
        crate::x11::compositor_state(c)
    }
    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.dirty = true;
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(p) = get_parent(&root) {
                root = p;
            }
            if let Some(w) = self.by_surface(&root) {
                w.window.on_commit();
            } else {
                self.layer_commit(&root);
            }
        }
        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(p)) = self.popups.find_popup(surface) {
            if !p.is_initial_configure_sent() {
                let _ = p.send_configure();
            }
        }
        self.commit_window(surface);
    }
}

impl State {
    fn commit_window(&mut self, surface: &WlSurface) {
        let Some(w) = self.by_surface(surface) else { return };
        if w.mapped && w.last != w.size() {
            w.last = w.size();
            let id = w.id;
            if let Some(w) = self.win(id) {
                self.update_output_of(w);
            }
        }
        let Some(w) = self.by_surface(surface) else { return };
        let Some(t) = w.window.toplevel().cloned() else { return };
        let id = w.id;
        if !t.is_initial_configure_sent() {
            let app = app_id(surface);
            w.dockapp = app.starts_with("dockapp.");
            w.framed &= !w.dockapp;
            let dock = w.dockapp;
            let title = with_states(surface, |st| st.data_map.get::<XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.title.clone())).unwrap_or_default();
            if let Some(s) = self.saved_size(&app, &title).filter(|_| !dock && t.parent().is_none()) {
                t.with_pending_state(|p| p.size = Some(s.into()));
            }
            t.send_configure();
            return;
        }
        let has_buffer = with_renderer_surface_state(surface, |s| s.buffer().is_some()).unwrap_or(false);
        let (mapped, (cw, ch)) = (w.mapped, w.size());
        if let Some(r) = w.anchor.0 {
            w.x = r - cw;
        }
        if let Some(b) = w.anchor.1 {
            w.y = b - ch;
        }
        match (has_buffer, mapped) {
            (true, false) => self.map(id),
            (false, true) => self.unmap(id),
            _ => {}
        }
    }

    fn decorate(&mut self, s: &WlSurface, on: bool) {
        self.dirty = true;
        // Ghostty asks before its window exists; new_toplevel looks it up.
        with_states(s, |d| d.data_map.get_or_insert_threadsafe(WantsFrame::default).0.store(on, Ordering::Relaxed));
        if let Some(w) = self.by_surface(s) {
            w.framed = on && !w.dockapp;
        }
    }

    /// The client asks to be moved or resized; only valid while it holds a button press.
    fn client_drag(&mut self, t: &ToplevelSurface, serial: Serial) -> Option<u32> {
        let ptr = self.seat.get_pointer()?;
        if !ptr.has_grab(serial) {
            return None;
        }
        let start = ptr.grab_start_data()?;
        if !start.focus.as_ref()?.0.id().same_client_as(&t.wl_surface().id()) {
            return None;
        }
        let id = self.by_surface(t.wl_surface())?.id;
        ptr.unset_grab(self, serial, smithay::backend::input::InputTime::now());
        Some(id)
    }

    pub fn place_popup(&self, p: &PopupSurface) {
        let kind = PopupKind::Xdg(p.clone());
        let Ok(root) = find_popup_root_surface(&kind) else { return };
        let w = self.wins.iter().find(|w| w.is(&root));
        let at = match w {
            Some(w) => self.contents_pos(w).map(|(x, y)| (self.screen_at(x + w.size().0 / 2, y + w.size().1 / 2), (x, y))),
            None => self.layer_at(&root),
        };
        let Some((i, (x, y))) = at else { return };
        // Menus of dockapps may cover the dock, those of windows keep clear of it.
        let a = if w.is_none_or(|w| w.dockapp || w.full) { self.screens.get(i).map_or(self.main, |s| s.r) } else { self.area(i) };
        let mut t: Rectangle<i32, Logical> = Rectangle::new((a.x, a.y).into(), (a.w, a.h).into());
        t.loc -= get_popup_toplevel_coords(&kind) + Point::from((x, y));
        p.with_pending_state(|s| s.geometry = s.positioner.get_unconstrained_geometry(t));
        self.set_scale(p.wl_surface(), self.screens.get(i).map_or(1.0, |s| s.scale));
    }

    /// Scale at which a surface should draw.
    fn scale_for(&self, s: &WlSurface) -> f64 {
        let mut root = crate::input::root_of(s);
        if let Some(r) = self.popups.find_popup(&root).and_then(|p| find_popup_root_surface(&p).ok()) {
            root = r;
        }
        let i = match self.wins.iter().find(|w| w.is(&root)) {
            Some(w) if w.mapped && !w.dockapp => self.screen_of(w.id),
            Some(w) if !w.dockapp => self.opens_on(w.id),
            _ => self.layer_at(&root).map_or(self.main_screen, |l| l.0),
        };
        self.screens.get(i).map_or(1.0, |s| s.scale)
    }
}

fn app_id(s: &WlSurface) -> String {
    with_states(s, |st| st.data_map.get::<XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.app_id.clone()).unwrap_or_default())
}

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg
    }
    fn new_toplevel(&mut self, s: ToplevelSurface) {
        self.set_scale(s.wl_surface(), self.scale_for(s.wl_surface()));
        let framed = with_states(s.wl_surface(), |d| d.data_map.get::<WantsFrame>().is_some_and(|f| f.0.load(Ordering::Relaxed)));
        let id = self.add_window(Window::new_wayland_window(s));
        if let Some(w) = self.win_mut(id) {
            w.framed = framed;
        }
    }
    fn toplevel_destroyed(&mut self, s: ToplevelSurface) {
        self.remove(s.wl_surface());
    }
    fn new_popup(&mut self, p: PopupSurface, _: PositionerState) {
        self.place_popup(&p);
        let _ = self.popups.track_popup(PopupKind::Xdg(p));
    }
    fn popup_destroyed(&mut self, _: PopupSurface) {
        self.dirty = true;
    }
    fn reposition_request(&mut self, p: PopupSurface, pos: PositionerState, token: u32) {
        p.with_pending_state(|s| {
            s.geometry = pos.get_geometry();
            s.positioner = pos;
        });
        self.place_popup(&p);
        p.send_repositioned(token);
    }
    fn grab(&mut self, p: PopupSurface, _: wl_seat::WlSeat, serial: Serial) {
        if self.locked() {
            return;
        }
        let kind = PopupKind::Xdg(p);
        let Ok(root) = find_popup_root_surface(&kind) else { return };
        let seat = self.seat.clone();
        let Ok(mut grab) = self.popups.grab_popup(KeyboardFocus::Wl(root), kind, &seat, serial) else { return };
        let prev = grab.previous_serial().unwrap_or(serial);
        if let Some(k) = seat.get_keyboard() {
            if k.is_grabbed() && !(k.has_grab(serial) || k.has_grab(prev)) {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            k.set_focus(self, grab.current_grab(), serial);
            k.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }
        if let Some(ptr) = seat.get_pointer() {
            if ptr.is_grabbed() && !(ptr.has_grab(serial) || ptr.has_grab(prev)) {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            ptr.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        }
    }
    fn move_request(&mut self, t: ToplevelSurface, _: wl_seat::WlSeat, serial: Serial) {
        // In a locked dock the pointer stays with the dockapp.
        if self.wins.iter().any(|w| w.dockapp && w.is(t.wl_surface()) && self.pinned(&self.tile_of(w))) {
            return;
        }
        if let Some(id) = self.client_drag(&t, serial) {
            let (px, py) = (self.ptr.x as i32, self.ptr.y as i32);
            // A dockapp noticed that it is being dragged: its tile moves.
            if let Some(tile) = self.win(id).filter(|w| w.dockapp).map(|w| self.tile_of(w)) {
                self.preview(&tile, px, py);
                self.drag = Some(Drag::Tile { tile, px, py, moved: true });
                self.dirty = true;
            } else if let Some(w) = self.win(id) {
                self.drag = Some(Drag::Move { id, dx: px - w.x, dy: py - w.y, moved: false });
            }
        }
    }
    fn resize_request(&mut self, t: ToplevelSurface, _: wl_seat::WlSeat, serial: Serial, e: ResizeEdge) {
        let edges = match e {
            ResizeEdge::Left => 1,
            ResizeEdge::Right => 2,
            ResizeEdge::Top => 4,
            ResizeEdge::Bottom => 8,
            ResizeEdge::TopLeft => 5,
            ResizeEdge::TopRight => 6,
            ResizeEdge::BottomLeft => 9,
            ResizeEdge::BottomRight => 10,
            _ => return,
        };
        if let Some(id) = self.client_drag(&t, serial) {
            self.start_resize(id, edges);
        }
    }
    fn maximize_request(&mut self, t: ToplevelSurface) {
        self.client_max(&t, true);
    }
    fn unmaximize_request(&mut self, t: ToplevelSurface) {
        self.client_max(&t, false);
    }
    fn fullscreen_request(&mut self, t: ToplevelSurface, o: Option<wl_output::WlOutput>) {
        let i = o.and_then(|o| self.screens.iter().position(|s| s.output.owns(&o)));
        if let (Some(i), Some(w)) = (i, self.by_surface(t.wl_surface())) {
            let (id, mapped) = (w.id, w.mapped);
            if mapped {
                self.to_screen(id, i);
            } else {
                w.want = Some(i);
            }
        }
        self.client_full(&t, true);
    }
    fn unfullscreen_request(&mut self, t: ToplevelSurface) {
        self.client_full(&t, false);
    }
    fn minimize_request(&mut self, t: ToplevelSurface) {
        if let Some(id) = self.by_surface(t.wl_surface()).filter(|w| w.mapped && !w.dockapp).map(|w| w.id) {
            self.miniaturize(id);
        }
    }
    fn show_window_menu(&mut self, t: ToplevelSurface, _: wl_seat::WlSeat, _: Serial, p: Point<i32, Logical>) {
        if let Some((id, x, y)) = self.by_surface(t.wl_surface()).map(|w| (w.id, w.x, w.y)) {
            let (items, title) = (self.win_menu(id), self.win(id).map(|w| w.app_id.clone()).unwrap_or_default());
            self.open_menu(title, items, x + p.x, y + p.y);
        }
    }
    fn app_id_changed(&mut self, t: ToplevelSurface) {
        let a = app_id(t.wl_surface());
        if let Some(w) = self.by_surface(t.wl_surface()) {
            w.app_id = a;
        }
        self.dirty = true;
    }
    fn title_changed(&mut self, t: ToplevelSurface) {
        let s = with_states(t.wl_surface(), |st| st.data_map.get::<XdgToplevelSurfaceData>().and_then(|d| d.lock().ok()?.title.clone())).unwrap_or_default();
        if let Some(w) = self.by_surface(t.wl_surface()) {
            w.title = s;
        }
        self.dirty = true;
    }
}

impl State {
    fn client_max(&mut self, t: &ToplevelSurface, on: bool) {
        use crate::config::{MAX_H, MAX_V};
        let Some(w) = self.by_surface(t.wl_surface()) else { return };
        let (id, mapped, is) = (w.id, w.mapped, w.max == MAX_H | MAX_V);
        if !mapped {
            // Remembered until the window has a place.
            w.max = if on { MAX_H | MAX_V } else { 0 };
        } else if is != on {
            self.maximize(id, MAX_H | MAX_V);
        }
        if t.is_initial_configure_sent() {
            t.send_configure();
        }
    }
    fn client_full(&mut self, t: &ToplevelSurface, on: bool) {
        let Some(w) = self.by_surface(t.wl_surface()) else { return };
        let (id, mapped) = (w.id, w.mapped);
        if mapped {
            self.set_fullscreen(id, on);
        } else {
            w.full = on;
        }
        if t.is_initial_configure_sent() {
            t.send_configure();
        }
    }
    pub fn start_resize(&mut self, id: u32, edges: u8) {
        let (px, py) = (self.ptr.x as i32, self.ptr.y as i32);
        if let Some(w) = self.win_mut(id).filter(|w| !w.full && !w.shaded && !w.dockapp) {
            let (cw, ch) = w.size();
            (w.max, w.saved) = (0, None);
            let start = Rect::new(w.x, w.y, cw, ch);
            self.drag = Some(Drag::Resize { id, edges, start, px, py });
        }
    }
}

impl XdgDecorationHandler for State {
    fn new_decoration(&mut self, t: ToplevelSurface) {
        XdgDecorationHandler::request_mode(self, t, Mode::ServerSide);
    }
    fn request_mode(&mut self, t: ToplevelSurface, _: Mode) {
        // Window Maker always draws the frame itself.
        t.with_pending_state(|s| s.decoration_mode = Some(Mode::ServerSide));
        if t.is_initial_configure_sent() {
            t.send_pending_configure();
        }
        self.decorate(t.wl_surface(), true);
    }
    fn unset_mode(&mut self, t: ToplevelSurface) {
        XdgDecorationHandler::request_mode(self, t, Mode::ServerSide);
    }
    fn decoration_destroyed(&mut self, t: ToplevelSurface) {
        self.decorate(t.wl_surface(), false);
    }
}

impl KdeDecorationHandler for State {
    fn kde_decoration_state(&self) -> &KdeDecorationState {
        &self.kde
    }
    fn request_mode(&mut self, s: &WlSurface, d: &OrgKdeKwinServerDecoration, m: WEnum<KdeMode>) {
        if let WEnum::Value(m) = m {
            // GTK programs with their own header bar insist on drawing it; respect that.
            d.mode(m);
            self.decorate(s, m == KdeMode::Server);
        }
    }
    fn release(&mut self, _: &OrgKdeKwinServerDecoration, s: &WlSurface) {
        self.decorate(s, false);
    }
}

impl SeatHandler for State {
    type KeyboardFocus = KeyboardFocus;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;
    fn seat_state(&mut self) -> &mut SeatState<State> {
        &mut self.seats
    }
    fn led_state_changed(&mut self, _: &Seat<Self>, l: LedState) {
        self.set_leds(l);
    }
    fn cursor_image(&mut self, _: &Seat<Self>, i: CursorImageStatus) {
        if let CursorImageStatus::Surface(s) = &i {
            let k = self.screen_at(self.ptr.x as i32, self.ptr.y as i32);
            self.set_scale(s, self.screens.get(k).map_or(1.0, |s| s.scale));
        }
        self.cursor = i;
        self.dirty = true;
    }
    fn focus_changed(&mut self, seat: &Seat<Self>, f: Option<&KeyboardFocus>) {
        let c = f.and_then(WaylandFocus::wl_surface).and_then(|s| self.dh.get_client(s.id()).ok());
        set_data_device_focus(&self.dh, seat, c.clone());
        set_primary_focus(&self.dh, seat, c);
    }
}

impl DmabufHandler for State {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf
    }
    fn dmabuf_imported(&mut self, _: &DmabufGlobal, d: Dmabuf, n: ImportNotifier) {
        let ok = self.backend.as_mut().is_some_and(|b| b.renderer().import_dmabuf(&d, None).is_ok());
        if ok {
            let _ = n.successful::<State>();
        } else {
            n.failed();
        }
    }
    fn new_surface_feedback(&mut self, s: &WlSurface, _: &DmabufGlobal) -> Option<DmabufFeedback> {
        let root = crate::input::root_of(s);
        let w = self.wins.iter().find(|w| w.full && w.is(&root))?;
        let o = &self.screens.get(self.screen_of(w.id))?.output;
        match &self.backend {
            Some(crate::backend::Backend::Drm(d)) => d.direct_for(o),
            _ => None,
        }
    }
}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}
impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}
impl PointerConstraintsHandler for State {
    fn new_constraint(&mut self, s: &WlSurface, ptr: &PointerHandle<Self>) {
        if ptr.current_focus().as_ref() == Some(s) {
            if let Some((_, org)) = self.pointer_target(&self.hit(self.ptr)) {
                self.constrain(s, self.ptr - org);
            }
        }
    }
    fn cursor_position_hint(&mut self, s: &WlSurface, ptr: &PointerHandle<Self>, at: Point<f64, Logical>) {
        if with_pointer_constraint(s, ptr, |c| c.is_some_and(|c| c.is_active())) {
            self.lock_hint = Some((s.clone(), at));
        }
    }
    fn remove_constraint(&mut self, _: &WlSurface, ptr: &PointerHandle<Self>, why: ConstraintRemove) {
        // Taken in any case, or the hint would move the pointer much later.
        let Some((s, at)) = self.lock_hint.take() else { return };
        if matches!(why, ConstraintRemove::Destroyed(PointerConstraint::Locked(_))) {
            let Some((t, org)) = self.pointer_target(&self.hit(self.ptr)).filter(|t| t.0 == s) else { return };
            let q = self.clamp(org + at);
            if self.pointer_target(&self.hit(q)).is_some_and(|n| n.0 == t) {
                self.ptr = q;
                ptr.set_location(q);
                self.dirty = true;
            }
        }
    }
}
impl SelectionHandler for State {
    type SelectionUserData = Sel;
    fn new_selection(&mut self, t: SelectionTarget, src: Option<SelectionSource>, _: Seat<Self>) {
        if let Some(s) = src.as_ref().filter(|_| t == SelectionTarget::Clipboard) {
            self.copied(&s.mime_types());
        }
        if let Some(x) = &mut self.xwm {
            if let Err(e) = x.new_selection(t, src.map(|s| s.mime_types())) {
                eprintln!("wmaker: clipboard for X11: {e}");
            }
        }
    }
    fn send_selection(&mut self, t: SelectionTarget, mime: String, fd: OwnedFd, _: Seat<Self>, d: &Sel) {
        if let Sel::Own(c) = d {
            return crate::clip::serve(c, fd);
        }
        if let Some(x) = &mut self.xwm {
            if let Err(e) = x.send_selection(t, mime, fd) {
                eprintln!("wmaker: clipboard from X11: {e}");
            }
        }
    }
}
impl TabletSeatHandler for State {
    type ToolFocus = WlSurface;
}
impl FractionalScaleHandler for State {
    fn new_fractional_scale(&mut self, s: WlSurface) {
        let scale = self.scale_for(&s);
        with_states(&s, |st| with_fractional_scale(st, |f| f.set_preferred_scale(scale)));
    }
}
impl XdgActivationHandler for State {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.activation
    }
    fn token_created(&mut self, _: XdgActivationToken, d: XdgActivationTokenData) -> bool {
        // Only a program the user just worked with may pass on the focus.
        let Some((serial, _)) = d.serial else { return false };
        let k = self.seat.get_keyboard().and_then(|k| k.last_enter());
        let p = self.seat.get_pointer().and_then(|p| p.last_enter());
        k.into_iter().chain(p).any(|l| serial.is_no_older_than(&l))
    }
    fn request_activation(&mut self, t: XdgActivationToken, d: XdgActivationTokenData, s: WlSurface) {
        if d.timestamp.elapsed().as_secs() < 10 {
            if let Some(id) = self.by_surface(&s).filter(|w| w.mapped && !w.dockapp).map(|w| w.id) {
                self.activate(id);
            }
        }
        self.activation.remove_token(&t);
    }
}
impl XWaylandKeyboardGrabHandler for State {
    fn keyboard_focus_for_xsurface(&self, s: &WlSurface) -> Option<KeyboardFocus> {
        if self.locked() {
            return None;
        }
        // Old fullscreen games use windows that bypass the window manager and take the keyboard themselves.
        let over = || self.over.iter().find(|x| x.wl_surface().is_some_and(|w| w == *s)).map(|x| KeyboardFocus::X11(x.clone()));
        self.wins.iter().find(|w| w.is(s)).and_then(|w| w.focus()).or_else(over)
    }
}
impl DataDeviceHandler for State {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.data_device
    }
}
impl PrimarySelectionHandler for State {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.primary
    }
}
impl DndGrabHandler for State {
    fn dropped(&mut self, _: Option<DndTarget<'_, Self>>, _: bool, _: Seat<Self>, _: Point<f64, Logical>) {
        self.dnd_icon = None;
        self.dirty = true;
    }
}
impl WaylandDndGrabHandler for State {
    fn dnd_requested<S: Source>(&mut self, src: S, icon: Option<WlSurface>, seat: Seat<Self>, serial: Serial, t: GrabType) {
        let start = seat.get_pointer().and_then(|p| Some((p.clone(), p.grab_start_data()?)));
        match (t, start) {
            (GrabType::Pointer, Some((p, start))) => {
                self.dnd_icon = icon;
                let g = DnDGrab::new_pointer(&self.dh, start, src, seat);
                p.set_grab(self, g, serial, Focus::Keep);
            }
            _ => src.cancel(),
        }
    }
}
impl OutputHandler for State {}

smithay::delegate_dispatch2!(State);
