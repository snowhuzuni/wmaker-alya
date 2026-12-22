//! Pictures of monitors and windows for other programs: screen sharing in Discord, browsers and OBS,
//! and screenshot tools. Programs get them through xdg-desktop-portal and xdg-desktop-portal-wlr,
//! which ask the user with wmshare what to share.
use crate::render::{Cursor, Piece, CLEAR};
use crate::state::State;
use smithay::backend::allocator::{dmabuf::Dmabuf, Fourcc, Modifier};
use smithay::backend::egl::EGLDevice;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::output::{Output, WeakOutput};
use smithay::reexports::wayland_server::protocol::{wl_buffer::WlBuffer, wl_shm::Format};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::utils::{Point, Rectangle, Transform};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::foreign_toplevel_list::{ForeignToplevelHandle, ForeignToplevelListHandler, ForeignToplevelListState, ForeignToplevelWeakHandle};
use smithay::wayland::image_capture_source::{
    ImageCaptureSource, ImageCaptureSourceHandler, OutputCaptureSourceHandler, OutputCaptureSourceState, ToplevelCaptureSourceHandler, ToplevelCaptureSourceState,
};
use smithay::wayland::image_copy_capture::{
    BufferConstraints, CaptureFailureReason, DmabufConstraints, Frame, FrameRef, ImageCopyCaptureHandler, ImageCopyCaptureState, Session, SessionRef,
};
use smithay::wayland::shm::with_buffer_contents_mut;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct Share {
    outputs: OutputCaptureSourceState,
    toplevels: ToplevelCaptureSourceState,
    copy: ImageCopyCaptureState,
    list: ForeignToplevelListState,
    /// what other programs know about each window
    known: HashMap<u32, ForeignToplevelHandle>,
    casts: Vec<Cast>,
    dma: Option<DmabufConstraints>,
}

struct Cast {
    session: Session,
    frame: Option<Frame>,
    /// something changed since the last picture
    fresh: bool,
    last: Option<Instant>,
}

enum What {
    Screen(usize),
    Window(u32),
}

impl Share {
    pub fn new(dh: &DisplayHandle, r: &GlesRenderer) -> Share {
        let node = EGLDevice::device_for_display(r.egl_context().display()).ok().and_then(|d| d.try_get_render_node().ok().flatten());
        let of = |c: Fourcc| -> (Fourcc, Vec<Modifier>) { (c, r.egl_context().dmabuf_render_formats().iter().filter(|f| f.code == c).map(|f| f.modifier).collect()) };
        let formats: Vec<_> = [Fourcc::Xrgb8888, Fourcc::Argb8888].into_iter().map(of).filter(|f| !f.1.is_empty()).collect();
        Share {
            outputs: OutputCaptureSourceState::new::<State>(dh),
            toplevels: ToplevelCaptureSourceState::new::<State>(dh),
            copy: ImageCopyCaptureState::new::<State>(dh),
            list: ForeignToplevelListState::new::<State>(dh),
            known: HashMap::new(),
            casts: vec![],
            dma: node.filter(|_| !formats.is_empty()).map(|node| DmabufConstraints { node, formats }),
        }
    }
    pub fn active(&self) -> bool {
        !self.casts.is_empty()
    }
    pub fn stop(&mut self) {
        // Dropping a session tells the program that it is over.
        self.casts.clear();
    }
}

fn pixels(v: i32, scale: f64) -> i32 {
    ((v as f64 * scale).round() as i32).max(1)
}

impl State {
    fn captured(&self, s: &ImageCaptureSource) -> Option<What> {
        let d = s.user_data();
        if let Some(o) = d.get::<WeakOutput>().and_then(|o| o.upgrade()) {
            return self.screens.iter().position(|s| s.output == o).map(What::Screen);
        }
        let h = d.get::<ForeignToplevelWeakHandle>()?.upgrade()?;
        let id = *self.share.known.iter().find(|k| k.1.matches(&h))?.0;
        self.win(id).filter(|w| w.mapped).map(|_| What::Window(id))
    }

    /// Size in pixels and scale
    fn cast_size(&self, w: &What) -> Option<((i32, i32), f64)> {
        let (size, scale) = match w {
            What::Screen(i) => self.screens.get(*i).map(|s| ((s.r.w, s.r.h), s.scale))?,
            What::Window(id) => (self.win(*id)?.size(), self.screens.get(self.screen_of(*id))?.scale),
        };
        Some(((pixels(size.0, scale), pixels(size.1, scale)), scale))
    }

    fn constraints(&self, size: (i32, i32)) -> BufferConstraints {
        BufferConstraints { size: size.into(), shm: vec![Format::Xrgb8888, Format::Argb8888], dma: self.share.dma.clone() }
    }

    /// Is this window being shared? It has to go on drawing even where nobody sees it.
    pub fn is_cast(&self, id: u32) -> bool {
        self.share.casts.iter().any(|c| matches!(self.captured(&c.session.source()), Some(What::Window(i)) if i == id))
    }

    /// Keeps the list of windows for other programs up to date.
    fn list_windows(&mut self) {
        let wins = &self.wins;
        let Share { known, list, .. } = &mut self.share;
        known.retain(|id, h| {
            let keep = wins.iter().any(|w| w.id == *id && w.mapped);
            if !keep {
                list.remove_toplevel(h);
            }
            keep
        });
        for w in wins.iter().filter(|w| w.mapped && !w.dockapp) {
            match known.get(&w.id) {
                None => {
                    known.insert(w.id, list.new_toplevel::<State>(w.title.as_str(), w.app_id.as_str()));
                }
                Some(h) if h.title() != w.title || h.app_id() != w.app_id => {
                    h.send_title(&w.title);
                    h.send_app_id(&w.app_id);
                    h.send_done();
                }
                _ => {}
            }
        }
    }

    /// Delivers pictures. They are only made when something changed, and not faster than anyone can look.
    pub fn share(&mut self) {
        if self.greeter.is_some() {
            return;
        }
        self.list_windows();
        if !self.share.active() {
            return;
        }
        let changed = self.dirty || self.screens.iter().any(|s| s.dirty);
        let mut casts = std::mem::take(&mut self.share.casts);
        casts.retain_mut(|c| {
            c.fresh |= changed;
            // The window is closed or the monitor is gone.
            let Some(what) = self.captured(&c.session.source()) else { return false };
            let Some((size, scale)) = self.cast_size(&what) else { return false };
            if c.session.current_constraints().is_none_or(|k| k.size != size.into()) {
                c.session.update_constraints(self.constraints(size));
                c.fresh = true;
                if let Some(f) = c.frame.take() {
                    f.fail(CaptureFailureReason::BufferConstraints);
                }
                return true;
            }
            // Behind the locked screen windows stay private. A shared monitor shows the locker.
            if matches!(what, What::Window(_)) && self.locked() {
                return true;
            }
            if c.fresh && c.frame.is_some() && c.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(6)) {
                let Some(f) = c.frame.take() else { return true };
                (c.fresh, c.last) = (false, Some(Instant::now()));
                match self.cast(&what, size, scale, c.session.draw_cursor(), &f.buffer()) {
                    Ok(()) => {
                        f.success(Transform::Normal, Some(vec![Rectangle::from_size(size.into())]), smithay::utils::Clock::<smithay::utils::Monotonic>::new().now())
                    }
                    Err(e) => {
                        eprintln!("wmaker: sharing the screen: {e}");
                        f.fail(CaptureFailureReason::Unknown);
                    }
                }
            }
            true
        });
        self.share.casts.extend(casts);
    }

    fn cast(&mut self, what: &What, size: (i32, i32), scale: f64, cursor: bool, to: &WlBuffer) -> Result<(), String> {
        let (i, scene) = match what {
            What::Screen(i) => (*i, self.scene(*i, if cursor { Cursor::All } else { Cursor::None })),
            What::Window(id) => {
                let i = self.screen_of(*id);
                let r = self.screens[i].r;
                let w = self.win(*id).ok_or("window is gone")?;
                let (win, at, (cw, ch)) = (w.window.clone(), (w.x, w.y), w.size());
                let mut v = vec![];
                // The pointer belongs into the picture only while it is over this window.
                let over = self.hover == Some(*id) && self.visible(w) && crate::state::Rect::new(at.0, at.1, cw, ch).has(self.ptr.x as i32, self.ptr.y as i32);
                if cursor && over {
                    let old = self.ptr;
                    self.ptr = Point::from((old.x - (at.0 - r.x) as f64, old.y - (at.1 - r.y) as f64));
                    self.cursor_piece(i, Cursor::All, &mut v);
                    self.ptr = old;
                }
                v.push(Piece::Popups(win.clone(), r.x, r.y));
                v.push(Piece::Win(win, r.x, r.y));
                (i, v)
            }
        };
        let mut b = self.backend.take().ok_or("no backend")?;
        let r = b.renderer();
        let els = self.elements(i, scene, r);
        let res = draw(r, &els, size, scale, to);
        self.backend = Some(b);
        res
    }
}

fn draw(r: &mut GlesRenderer, els: &[crate::render::Element], size: (i32, i32), scale: f64, to: &WlBuffer) -> Result<(), String> {
    let e = |e: smithay::backend::renderer::gles::GlesError| e.to_string();
    let mut dt = OutputDamageTracker::new(size, scale, Transform::Normal);
    if let Ok(d) = get_dmabuf(to) {
        let mut d: Dmabuf = d.clone();
        let mut fb = r.bind(&mut d).map_err(e)?;
        let sync = dt.render_output(r, &mut fb, 0, els, CLEAR).map_err(|e| e.to_string())?.sync;
        return sync.wait().map_err(|_| "interrupted".to_string());
    }
    let mut tex: GlesTexture = Offscreen::<GlesTexture>::create_buffer(r, Fourcc::Abgr8888, size.into()).map_err(e)?;
    let mut fb = r.bind(&mut tex).map_err(e)?;
    dt.render_output(r, &mut fb, 0, els, CLEAR).map_err(|e| e.to_string())?;
    let map = r.copy_framebuffer(&fb, Rectangle::from_size(size.into()), Fourcc::Abgr8888).map_err(e)?;
    let data = r.map_texture(&map).map_err(e)?;
    with_buffer_contents_mut(to, |ptr, len, d| {
        let (w, h, stride, off) = (size.0 as usize * 4, size.1 as usize, d.stride as usize, d.offset as usize);
        if stride < w || off + stride * (h - 1) + w > len || data.len() < w * h {
            return Err("buffer is too small".to_string());
        }
        for (y, row) in data.chunks_exact(w).take(h).enumerate() {
            // SAFETY: the range was checked against the length of the pool above.
            let out = unsafe { std::slice::from_raw_parts_mut(ptr.add(off + y * stride), w) };
            for (o, p) in out.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                o.copy_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?
}

impl ForeignToplevelListHandler for State {
    fn foreign_toplevel_list_state(&mut self) -> &mut ForeignToplevelListState {
        &mut self.share.list
    }
}
impl ImageCaptureSourceHandler for State {}
impl OutputCaptureSourceHandler for State {
    fn output_capture_source_state(&mut self) -> &mut OutputCaptureSourceState {
        &mut self.share.outputs
    }
    fn output_source_created(&mut self, s: ImageCaptureSource, o: &Output) {
        s.user_data().insert_if_missing(|| o.downgrade());
    }
}
impl ToplevelCaptureSourceHandler for State {
    fn toplevel_capture_source_state(&mut self) -> &mut ToplevelCaptureSourceState {
        &mut self.share.toplevels
    }
    fn toplevel_source_created(&mut self, s: ImageCaptureSource, t: ForeignToplevelHandle) {
        s.user_data().insert_if_missing(|| t.downgrade());
    }
}
impl ImageCopyCaptureHandler for State {
    fn image_copy_capture_state(&mut self) -> &mut ImageCopyCaptureState {
        &mut self.share.copy
    }
    fn capture_constraints(&mut self, s: &ImageCaptureSource) -> Option<BufferConstraints> {
        let (size, _) = self.cast_size(&self.captured(s)?)?;
        Some(self.constraints(size))
    }
    fn new_session(&mut self, session: Session) {
        self.share.casts.push(Cast { session, frame: None, fresh: true, last: None });
    }
    fn frame(&mut self, s: &SessionRef, f: Frame) {
        match self.share.casts.iter_mut().find(|c| c.session == *s) {
            Some(c) => c.frame = Some(f),
            None => f.fail(CaptureFailureReason::Stopped),
        }
    }
    fn frame_aborted(&mut self, f: FrameRef) {
        for c in &mut self.share.casts {
            if c.frame.as_ref().is_some_and(|x| *x == f) {
                c.frame = None;
            }
        }
    }
    fn session_destroyed(&mut self, s: SessionRef) {
        self.share.casts.retain(|c| c.session != s);
    }
}
