//! What games need beyond ordinary programs: no waiting for their graphics, pictures that go to the monitor
//! without a detour, an adaptive refresh rate, and the tricks of old X11 games.
use crate::backend::Backend;
use crate::state::{Rect, State, Win};
use smithay::desktop::utils::{take_presentation_feedback_surface_tree, OutputPresentationFeedback};
use smithay::output::Output;
use smithay::reexports::calloop::Interest;
use smithay::reexports::wayland_protocols::wp::content_type::v1::server::wp_content_type_v1::Type as Content;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind as Shown;
use smithay::reexports::wayland_server::protocol::{wl_pointer::WlPointer, wl_surface::WlSurface};
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Clock, Logical, Monotonic, Point, Serial};
use smithay::wayland::compositor::{
    add_blocker, add_pre_commit_hook, with_states, with_surface_tree_downward, BufferAssignment, CompositorHandler, SurfaceAttributes, TraversalAction,
};
use smithay::wayland::content_type::{ContentTypeState, ContentTypeSurfaceCachedState};
use smithay::wayland::dmabuf::{get_dmabuf, DmabufFeedback, SurfaceDmabufFeedbackState};
use smithay::wayland::drm_syncobj::{supports_syncobj_eventfd, DrmSyncobjCachedState, DrmSyncobjHandler, DrmSyncobjState};
use smithay::wayland::pointer_warp::{PointerWarpHandler, PointerWarpManager};
use smithay::wayland::presentation::{PresentationState, Refresh};
use smithay::xwayland::X11Surface;
use std::time::Duration;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

pub struct Games {
    syncobj: Option<DrmSyncobjState>,
    /// what surfaces are told that do not cover a monitor
    pub plain: Option<DmabufFeedback>,
    /// window past the window manager that covers a monitor, as old games open them; it gets the keyboard
    pub over: Option<X11Surface>,
    /// place and size X11 windows asked for that are not open yet; the X server confirms them too late
    pub asked: std::collections::HashMap<u32, smithay::utils::Rectangle<i32, Logical>>,
    /// our own connection to the X server, and the atom with the resolutions it pretends to have
    x: Option<(x11rb::rust_connection::RustConnection, u32)>,
}

impl Games {
    pub fn new(dh: &smithay::reexports::wayland_server::DisplayHandle, plain: Option<DmabufFeedback>) -> Games {
        PresentationState::new::<State>(dh, libc::CLOCK_MONOTONIC as u32);
        ContentTypeState::new::<State>(dh);
        PointerWarpManager::new::<State>(dh);
        Games { syncobj: None, plain, over: None, asked: Default::default(), x: None }
    }
    pub fn x_gone(&mut self) {
        self.x = None;
        self.over = None;
        self.asked.clear();
    }
}

impl DrmSyncobjHandler for State {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.games.syncobj.as_mut()
    }
}

impl PointerWarpHandler for State {
    fn warp_pointer(&mut self, s: WlSurface, _: WlPointer, at: Point<f64, Logical>, serial: Serial) {
        if self.locked() || self.drag.is_some() || self.seat.get_pointer().and_then(|p| p.last_enter()) != Some(serial) {
            return;
        }
        // Only the window under the pointer may move it, and only within itself.
        let Some((_, org)) = self.pointer_target(&self.hit(self.ptr)).filter(|t| t.0 == s) else { return };
        if self.pointer_target(&self.hit(org + at)).is_some_and(|t| t.0 == s) {
            self.move_to(org + at, (0.0, 0.0).into(), (0.0, 0.0).into(), smithay::backend::input::InputTime::now());
        }
    }
}

/// Games, as far as one can tell from outside.
pub fn is_game(w: &Win) -> bool {
    let a = w.app_id.to_ascii_lowercase();
    let told =
        || w.surface().is_some_and(|s| with_states(&s, |st| matches!(st.cached_state.get::<ContentTypeSurfaceCachedState>().current().content_type(), Content::Game)));
    a.starts_with("steam_app_") || a.ends_with(".exe") || a == "gamescope" || told()
}

/// Has the graphics card finished the picture? Otherwise the old one stays until then. Without this the whole
/// desktop, pointer included, would wait for a game that keeps the card busy.
pub fn wait_for_picture(s: &WlSurface) {
    add_pre_commit_hook::<State, _>(s, |st, _, s| {
        let (buf, point) = with_states(s, |d| {
            let point = d.cached_state.get::<DrmSyncobjCachedState>().pending().acquire_point.clone();
            let buf = match d.cached_state.get::<SurfaceAttributes>().pending().buffer.as_ref() {
                Some(BufferAssignment::NewBuffer(b)) => get_dmabuf(b).cloned().ok(),
                _ => None,
            };
            (buf, point)
        });
        let (Some(buf), Some(client)) = (buf, s.client()) else { return };
        let ready = move |st: &mut State| {
            let dh = st.dh.clone();
            st.client_compositor_state(&client).blocker_cleared(st, &dh);
        };
        if let Some((blocker, src)) = point.and_then(|p| p.generate_blocker().ok()) {
            let ready = ready.clone();
            if st
                .handle
                .insert_source(src, move |_, _, st| {
                    ready(st);
                    Ok(())
                })
                .is_ok()
            {
                return add_blocker(s, blocker);
            }
        }
        if let Ok((blocker, src)) = buf.generate_blocker(Interest::READ) {
            if st
                .handle
                .insert_source(src, move |_, _, st| {
                    ready(st);
                    Ok(())
                })
                .is_ok()
            {
                add_blocker(s, blocker);
            }
        }
    });
}

impl State {
    /// Explicit synchronisation with the graphics card; only where the driver can do it.
    pub fn start_syncobj(&mut self) {
        let Some(Backend::Drm(d)) = &self.backend else { return };
        let fd = d.fd();
        if supports_syncobj_eventfd(&fd) {
            self.games.syncobj = Some(DrmSyncobjState::new::<State>(&self.dh, fd));
        }
    }

    /// Collects who wants to know when the picture on this monitor was shown.
    pub fn feedback(&self, i: usize) -> OutputPresentationFeedback {
        let o = self.screens[i].output.clone();
        let mut f = OutputPresentationFeedback::new(&o);
        let mut take = |s: &WlSurface| take_presentation_feedback_surface_tree(s, &mut f, |_, _| Some(o.clone()), |_, _| Shown::empty());
        for w in self.wins.iter().filter(|w| self.visible(w) && self.screen_of(w.id) == i) {
            if let Some(s) = w.surface() {
                take(&s);
            }
        }
        self.layers_on(i).iter().for_each(|l| take(l.wl_surface()));
        if i == self.main_screen {
            self.over.iter().filter_map(X11Surface::wl_surface).for_each(|s| take(&s));
        }
        f
    }

    /// For pictures nobody reports back about, for example because nothing had to be drawn.
    pub fn shown_now(&self, i: usize) {
        shown(&mut self.feedback(i), Clock::<Monotonic>::new().now().into(), 0, false, Shown::empty());
    }

    /// A program that covers a monitor learns which kinds of pictures can go there directly.
    pub fn tell_formats(&self, id: u32, f: Option<&DmabufFeedback>) {
        let (Some(s), Some(f)) = (self.win(id).and_then(Win::surface), f.or(self.games.plain.as_ref())) else { return };
        with_surface_tree_downward(
            &s,
            (),
            |_, _, _| TraversalAction::DoChildren(()),
            |_, d, _| {
                if let Some(t) = SurfaceDmabufFeedbackState::from_states(d) {
                    t.set_feedback(f);
                }
            },
            |_, _, _| true,
        );
    }

    // ---- X11 -----------------------------------------------------------------------------

    /// An X11 game may change the resolution. Nothing really changes then: the X server enlarges the picture,
    /// provided that the window has exactly the size it pretends the monitor has.
    pub fn x_mode(&mut self, x: &X11Surface, r: Rect) -> Rect {
        use x11rb::connection::Connection;
        if self.games.x.is_none() {
            self.games.x = self.xdisplay.and_then(|n| {
                let (c, _) = x11rb::connect(Some(&format!(":{n}"))).ok()?;
                let a = c.intern_atom(false, b"_XWAYLAND_RANDR_EMU_MONITOR_RECTS").ok()?.reply().ok()?.atom;
                c.flush().ok()?;
                Some((c, a))
            });
        }
        let Some((c, a)) = &self.games.x else { return r };
        let Some(p) = c.get_property(false, x.window_id(), *a, AtomEnum::CARDINAL, 0, 256).ok().and_then(|p| p.reply().ok()) else { return r };
        let v: Vec<i32> = p.value32().map(|v| v.map(|n| n as i32).collect()).unwrap_or_default();
        pretended(&v, r, self.x_scale)
    }

    /// Does the window fill a whole monitor, or what the X server pretends to be one?
    pub fn x_covers(&mut self, x: &X11Surface, w: i32, h: i32) -> bool {
        let rs: Vec<Rect> = self.screens.iter().map(|s| s.r).collect();
        rs.into_iter().any(|r| (w, h) == (r.w, r.h) || Some(self.x_mode(x, r)).is_some_and(|e| (e.w, e.h) == (w, h)))
    }

    /// The monitor an X11 window wants to cover, judged by the place and size it asks for.
    pub fn x_asks(&mut self, x: &X11Surface, g: Rect) -> Option<usize> {
        let rs: Vec<Rect> = self.screens.iter().map(|s| s.r).collect();
        rs.into_iter().position(|r| (g.x, g.y) == (r.x, r.y) && ((g.w, g.h) == (r.w, r.h) || Some(self.x_mode(x, r)).is_some_and(|e| (e.w, e.h) == (g.w, g.h))))
    }
    /// The monitor for a new X11 window, if it has an opinion. Windows games name the place they want; at 0,0
    /// are those that do not care.
    pub fn x_opens(&mut self, id: u32, x: &X11Surface, g: Rect) -> Option<usize> {
        if !self.win(id).is_some_and(is_game) {
            return None;
        }
        self.x_asks(x, g).or_else(|| ((g.x, g.y) != (0, 0)).then(|| self.screen_at(g.x + g.w / 2, g.y + g.h / 2)))
    }

    /// Once per second: has a game in fullscreen changed the resolution?
    pub fn x_modes(&mut self) {
        let full: Vec<(u32, X11Surface)> = self.wins.iter().filter(|w| w.full && self.visible(w)).filter_map(|w| Some((w.id, w.x11()?.clone()))).collect();
        for (id, x) in full {
            self.x_refit(id, &x);
        }
    }
    pub fn x_refit(&mut self, id: u32, x: &X11Surface) {
        // While the only monitor is switched off there is none.
        let Some(r) = self.screens.get(self.screen_of(id)).map(|s| s.r) else { return };
        let want = self.x_mode(x, r);
        // Not the size of the window on the monitor: that one is already enlarged.
        let g = x.last_configure();
        if (g.size.w, g.size.h, g.loc.x, g.loc.y) != (want.w, want.h, want.x, want.y) {
            self.set_geometry(id, r);
        }
    }
}

/// Picks the pretended rectangle of the monitor at `r` from what the X server says, all in its pixels.
fn pretended(v: &[i32], r: Rect, scale: f64) -> Rect {
    let px = |n: i32| (n as f64 * scale).round() as i32;
    let l = |n: i32| (n as f64 / scale).round() as i32;
    v.chunks_exact(4).find(|e| (e[0], e[1]) == (px(r.x), px(r.y)) && e[2] > 0 && e[3] > 0).map_or(r, |e| Rect::new(r.x, r.y, l(e[2]), l(e[3])))
}

/// Answers everybody who asked when the picture was shown.
pub fn shown(f: &mut OutputPresentationFeedback, at: Duration, seq: u64, vrr: bool, how: Shown) {
    let hz = f.output().and_then(|o: Output| o.current_mode()).map_or(60_000, |m| m.refresh.max(1000)) as u64;
    let t = Duration::from_nanos(1_000_000_000_000 / hz);
    f.presented::<_, Monotonic>(at, if vrr { Refresh::variable(t) } else { Refresh::fixed(t) }, seq, how);
}

#[test]
fn resolutions() {
    let r = Rect::new(1920, 0, 1920, 1080);
    assert_eq!(pretended(&[0, 0, 1920, 1080, 1920, 0, 1024, 768], r, 1.0), Rect::new(1920, 0, 1024, 768));
    assert_eq!(pretended(&[], r, 1.0), r);
    assert_eq!(pretended(&[3840, 0, 1280, 960], r, 2.0), Rect::new(1920, 0, 640, 480));
}
