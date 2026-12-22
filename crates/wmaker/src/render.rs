//! Puts everything on screen, front to back.
use crate::backend::Backend;
use crate::dock::Home;
use crate::draw::{self, Buf, TileSpec, ICON};
use crate::state::{tr, Drag, Part, Rect, State, Tile};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement};
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::desktop::utils::send_frames_surface_tree;
use smithay::desktop::{PopupManager, Window};
use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale, Transform};
use smithay::wayland::compositor::with_states;
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::shell::wlr_layer::Layer;
use smithay::xwayland::X11Surface;
use std::time::Duration;
use wmcommon::{
    image::with_scale,
    texture::{bevel, Relief},
    Image,
};

smithay::backend::renderer::element::render_elements! {
    pub Element<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Memory=MemoryRenderBufferRenderElement<GlesRenderer>,
}

pub enum Piece {
    Buf {
        buf: Buf,
        /// logical position in the common coordinate space
        at: (i32, i32),
        /// distance from there, rounded on its own so that frame and contents always touch
        off: (i32, i32),
        size: (i32, i32),
    },
    /// Window contents without its popups, then the popups alone
    Win(Window, i32, i32),
    Popups(Window, i32, i32),
    Over(X11Surface),
    /// bar of another program, and its popups
    Layer(WlSurface, i32, i32),
    LayerPopups(WlSurface, i32, i32),
    Surface(WlSurface, i32, i32),
    /// themed pointer with its hot spot
    Pointer(Buf, Point<f64, Logical>, (i32, i32)),
}

fn buf(b: Buf, x: i32, y: i32) -> Piece {
    let size = (b.w, b.h);
    Piece::Buf { buf: b, at: (x, y), off: (0, 0), size }
}
/// In the middle of a monitor.
fn centred(b: Buf, r: Rect) -> Piece {
    let (x, y) = (r.x + ((r.w - b.w) / 2).max(0), r.y + ((r.h - b.h) / 2).max(0));
    buf(b, x, y)
}

/// Which pointer picture belongs into the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cursor {
    None,
    /// only pictures supplied by clients; the host draws the others
    Surface,
    All,
}

pub const CLEAR: [f32; 4] = [0.31, 0.31, 0.46, 1.0];

impl State {
    /// Everything visible on one monitor, topmost first.
    pub fn scene(&mut self, i: usize, cur: Cursor) -> Vec<Piece> {
        let mut cache = std::mem::take(&mut self.screens[i].cache);
        let v = with_scale(self.screens[i].scale, || self.compose(i, cur, &mut cache));
        cache.sweep();
        self.screens[i].cache = cache;
        v
    }

    /// The pointer on top of everything.
    pub fn cursor_piece(&mut self, i: usize, cur: Cursor, v: &mut Vec<Piece>) {
        let (px, py) = (self.ptr.x as i32, self.ptr.y as i32);
        if cur != Cursor::None {
            match (self.own_cursor(), &self.cursor) {
                (None, CursorImageStatus::Surface(s)) => {
                    let hot = with_states(s, |st| st.data_map.get::<CursorImageSurfaceData>().and_then(|d| d.lock().ok().map(|d| d.hotspot)).unwrap_or_default());
                    v.push(Piece::Surface(s.clone(), px - hot.x, py - hot.y));
                }
                (own, c) if cur == Cursor::All => {
                    let icon = match (own, c) {
                        (None, CursorImageStatus::Named(i)) => Some(*i),
                        (own, _) => own,
                    };
                    if let Some(icon) = icon {
                        let (b, hot) = self.themes.get(icon, self.screens[i].scale);
                        v.push(Piece::Pointer(b, self.ptr, hot));
                    }
                }
                _ => {}
            }
        }
    }

    fn compose(&mut self, i: usize, cur: Cursor, cache: &mut draw::Cache) -> Vec<Piece> {
        if self.asleep.is_some() {
            let r = self.screens[i].r;
            let b = cache.get("off".into(), 0, || Image::new(1, 1, 0xff000000));
            return vec![Piece::Buf { buf: b, at: (r.x, r.y), off: (0, 0), size: (r.w, r.h) }];
        }
        if let Some(v) = self.saver_scene(i) {
            return v;
        }
        let mut v = vec![];
        let r = self.screens[i].r;
        let seen = |f: Rect| r.overlap(&f) > 0;
        let (px, py) = (self.ptr.x as i32, self.ptr.y as i32);
        self.cursor_piece(i, cur, &mut v);
        if let Some(l) = self.level.as_ref().filter(|_| seen(self.at)) {
            let b = cache.get("level".into(), (l.kind, l.value), || wmcommon::led::level(360, 78, l.name(), l.value, &self.cfg.look.title_font));
            // Below the middle, where it hides little
            let (x, y) = (self.at.x + (self.at.w - b.w) / 2, self.at.y + (self.at.h - b.h) * 4 / 5);
            v.push(buf(b, x, y));
        }
        self.shot_scene(r, &mut v, cache);
        if self.locked() {
            self.lock_scene(i, &mut v);
            return v;
        }
        if let Some(s) = &self.dnd_icon {
            v.push(Piece::Surface(s.clone(), px, py));
        }
        // Once dragged it may reach over to another monitor.
        if let Some(p) = self.panel.as_ref().filter(|_| seen(self.at) || self.panel_off != (0, 0)) {
            let b = cache.get("panel".into(), p.key(), || p.draw(&self.cfg).0);
            let (x, y) = self.panel_pos(b.w, b.h);
            if seen(Rect::new(x, y, b.w, b.h)) {
                v.push(buf(b, x, y));
            }
        }
        for (i, m) in self.menus.iter().enumerate().rev() {
            let (w, h) = m.size(&self.cfg);
            if seen(Rect::new(m.x, m.y, w, h)) {
                v.push(buf(cache.get(format!("menu{i}"), m.key(), || m.image(&self.cfg)), m.x, m.y));
            }
        }
        self.overlays(r, &mut v, cache);
        self.layer_scene(i, Layer::Overlay, &mut v);
        for o in self.over.iter().rev() {
            let g = o.last_configure();
            if seen(Rect::new(g.loc.x, g.loc.y, g.size.w, g.size.h)) {
                v.push(Piece::Over(o.clone()));
            }
        }
        if let Some(Drag::Tile { tile, moved: true, .. }) = self.drag.clone() {
            self.tile(&tile, px - ICON / 2, py - ICON / 2, &mut v, cache, true);
        }
        let full = self.fullscreen_on(i).map(|w| w.id);
        let main = i == self.main_screen;
        if main {
            // Menus of dockapps reach beyond their tile and lie above everything else.
            for w in self.wins.iter().filter(|w| w.dockapp && w.mapped) {
                if let Some((x, y)) = self.contents_pos(w) {
                    v.push(Piece::Popups(w.window.clone(), x, y));
                }
            }
        }
        for (n, x, y) in self.note_places() {
            if seen(Rect::new(x, y, 1, 1)) {
                v.push(buf(cache.get(format!("note{}", n.key().0), n.key(), || n.draw(&self.cfg)), x, y));
            }
        }
        if full.is_none() {
            self.layer_scene(i, Layer::Top, &mut v);
        }
        if main && full.is_none() {
            if self.dock_on() {
                let (x, y) = self.dock_pos(0, 0);
                self.tile(&Tile::Logo, x, y, &mut v, cache, false);
                if !self.cfg.flag("DisableDrawers") {
                    for k in 0..self.drawers.len() {
                        let s = self.drawers[k].slot;
                        let (x, y) = self.dock_pos(self.shown_slot(s), 0);
                        self.tile(&Tile::Drawer(s), x, y, &mut v, cache, false);
                    }
                }
            }
            self.dock_tiles(false, &mut v, cache);
            if self.clip_top {
                self.clip_scene(&mut v, cache);
            }
            if self.icons_on_top() {
                self.icon_scene(&mut v, cache);
            }
        }
        for w in self.wins.iter().rev().filter(|w| self.visible(w)) {
            let (cw, ch) = w.size();
            // Popups and shadows may stick out of the frame.
            let reach = 600;
            let near = !w.shaded && seen(Rect::new(w.x - reach, w.y - reach, cw + 2 * reach, ch + 2 * reach));
            if near {
                v.push(Piece::Popups(w.window.clone(), w.x, w.y));
            }
            if w.framed && !w.full && seen(self.frame(w)) {
                let (th, foc) = (self.cfg.title_height(), self.focused == Some(w.id));
                let push = |p: Part| matches!(&self.drag, Some(Drag::Button { id, part, inside: true }) if *id == w.id && *part == p);
                let (l, r) = (push(Part::Mini), push(Part::Close));
                let mut add = |b: Buf, at, off, size| v.push(Piece::Buf { buf: b, at, off, size });
                let t = cache.get(format!("top{}", w.id), (cw, &w.title, foc, l, r), || draw::win_top(&self.cfg, cw, &w.title, foc, l, r));
                add(t, (w.x, w.y), (-1, -th - 1), (cw + 2, th + 1));
                let line = || Image::new(1, 1, self.cfg.border[usize::from(!foc)]);
                let edge = cache.get(format!("edge{}", w.id), foc, line);
                if w.shaded {
                    add(edge, (w.x, w.y), (-1, 0), (cw + 2, 1));
                    continue;
                }
                let b = cache.get(format!("bottom{}", w.id), (cw, foc), || draw::win_bottom(&self.cfg, cw, foc));
                let edge2 = cache.get(format!("edger{}", w.id), foc, line);
                add(b, (w.x, w.y + ch), (-1, 0), (cw + 2, draw::RESIZEBAR + 1));
                add(edge, (w.x, w.y), (-1, 0), (1, ch));
                add(edge2, (w.x + cw, w.y), (0, 0), (1, ch));
            }
            if near {
                v.push(Piece::Win(w.window.clone(), w.x, w.y));
            }
            if full == Some(w.id) {
                // Only a translucent window, such as a terminal, lets the wallpaper through. Behind an opaque one the
                // renderer drops it again. Games and windows smaller than the monitor keep their black surroundings.
                if cw < r.w || ch < r.h || crate::games::is_game(w) {
                    return v;
                }
                break;
            }
        }
        if full.is_none() {
            self.layer_scene(i, Layer::Bottom, &mut v);
        }
        if main && full.is_none() {
            if !self.clip_top {
                self.clip_scene(&mut v, cache);
            }
            if !self.icons_on_top() {
                self.icon_scene(&mut v, cache);
            }
        }
        self.layer_scene(i, Layer::Background, &mut v);
        if let Some(b) = &self.screens[i].back {
            v.push(Piece::Buf { buf: b.clone(), at: (r.x, r.y), off: (0, 0), size: (r.w, r.h) });
        }
        v
    }

    /// Icons of the dock and its drawers, or those of the Clip
    fn dock_tiles(&mut self, clip: bool, v: &mut Vec<Piece>, cache: &mut draw::Cache) {
        for k in 0..self.dock.len() {
            let d = Some(&self.dock[k]).filter(|d| (d.home != Home::Dock) == clip && self.dock_shown(d));
            if let Some((x, y)) = d.and_then(|d| self.item_pos(d)) {
                self.tile(&Tile::Dock(k), x, y, v, cache, false);
            }
        }
    }
    fn clip_scene(&mut self, v: &mut Vec<Piece>, cache: &mut draw::Cache) {
        self.dock_tiles(true, v, cache);
        let Some((x, y)) = self.clip_pos() else { return };
        let push = match self.drag {
            Some(Drag::Clip(p)) => p,
            _ => 0,
        };
        let name = self.ws_names[self.ws].clone();
        let b = cache.get("clip".into(), (&name, self.ws, push, self.clip_open), || draw::clip(&self.cfg, &name, self.ws + 1, push < 0, push > 0, self.clip_open));
        v.push(buf(b, x, y));
    }
    /// Running programs and miniwindows
    fn icon_scene(&mut self, v: &mut Vec<Piece>, cache: &mut draw::Cache) {
        for (t, x, y) in self.icon_row() {
            self.tile(&t, x, y, v, cache, false);
        }
    }

    /// Frame around what would be photographed, and how it works.
    fn shot_scene(&mut self, r: Rect, v: &mut Vec<Piece>, cache: &mut draw::Cache) {
        let Some(z) = self.shot_rect() else { return };
        if self.at == r {
            let t = tr(
                "Bereich ziehen oder Fenster anklicken  ·  Eingabe: ganzer Bildschirm  ·  Esc: abbrechen",
                "Drag an area or click a window  ·  Return: whole monitor  ·  Esc: cancel",
            );
            let b = cache.get("shothint".into(), 0, || draw::label(&self.cfg.title_font, t, 10));
            v.push(buf(b.clone(), r.x + (r.w - b.w) / 2, r.y + r.h - b.h - 80));
        }
        // White on black, so that it can be seen on everything
        for (n, (k, col)) in [(1, 0xff000000), (0, 0xffffffff), (2, 0xff000000)].into_iter().enumerate() {
            let z = Rect::new(z.x + k, z.y + k, (z.w - 2 * k).max(1), (z.h - 2 * k).max(1));
            for (i, (x, y, w, h)) in [(z.x, z.y, z.w, 1), (z.x, z.y + z.h - 1, z.w, 1), (z.x, z.y, 1, z.h), (z.x + z.w - 1, z.y, 1, z.h)].into_iter().enumerate() {
                let b = cache.get(format!("shot{n}{i}"), 0, || Image::new(1, 1, col));
                v.push(Piece::Buf { buf: b, at: (x, y), off: (0, 0), size: (w, h) });
            }
        }
    }

    /// Displays in the middle of the monitor the user works on.
    fn overlays(&mut self, r: Rect, v: &mut Vec<Piece>, cache: &mut draw::Cache) {
        if let Some((z, _)) = self.snap_zone() {
            // Outline of the place the dragged window would snap to.
            for (k, (x, y, w, h)) in [(z.x, z.y, z.w, 3), (z.x, z.y + z.h - 3, z.w, 3), (z.x, z.y, 3, z.h), (z.x + z.w - 3, z.y, 3, z.h)].into_iter().enumerate() {
                let b = cache.get(format!("snap{k}"), 0, || Image::new(1, 1, 0xffffffff));
                v.push(Piece::Buf { buf: b, at: (x, y), off: (0, 0), size: (w, h) });
            }
        }
        if self.at != r {
            return;
        }
        if let Some((list, sel)) = self.switcher.as_ref().map(|s| (s.list.clone(), s.sel)) {
            let tiles: Vec<(String, String)> = list.iter().filter_map(|i| self.win(*i)).map(|w| (w.app_id.clone(), w.title.clone())).collect();
            let icons: Vec<Option<Image>> = tiles.iter().map(|t| self.icon(&t.0)).collect();
            let per = ((r.w - 60) / 72).max(1) as usize;
            let b = cache.get("switch".into(), (&tiles, sel), || {
                let (n, rows) = (tiles.len().min(per) as i32, tiles.len().div_ceil(per) as i32);
                let mut o = Image::new((n * 72 + 20).max(240), rows * 72 + 24 + self.cfg.look.font.height, 0xff555555);
                bevel(&mut o, Relief::Raised);
                let x0 = (o.w - n * 72) / 2;
                for (i, ic) in icons.iter().enumerate() {
                    let (x, y) = (x0 + (i % per) as i32 * 72, 8 + (i / per) as i32 * 72);
                    if i == sel {
                        let mut s = Image::new(70, 70, 0xffb0b0c0);
                        bevel(&mut s, Relief::Sunken);
                        o.copy(&s, 0, 0, 70, 70, x + 1, y + 1);
                    }
                    if let Some(ic) = ic {
                        o.draw(ic, x + (72 - ic.w) / 2, y + (72 - ic.h) / 2);
                    }
                }
                let f = &self.cfg.look.font;
                let t = f.shrink(tiles.get(sel).map(|t| t.1.as_str()).unwrap_or(""), o.w - 16);
                let (x, y) = ((o.w - f.width(&t)) / 2, o.h - f.height - 8);
                f.draw(&mut o, x, y, &t, 0xffffffff);
                o
            });
            v.push(centred(b, r));
        }
        let text = match &self.drag {
            Some(Drag::Move { id, moved: true, .. }) => self.win(*id).map(|w| self.frame(w)).map(|f| format!("{:+} {:+}", f.x, f.y)),
            Some(Drag::Resize { id, .. }) => self.win(*id).map(|w| w.size()).map(|s| format!("{} x {}", s.0, s.1)),
            _ => None,
        };
        if let Some(t) = text {
            let b = cache.get("geometry".into(), &t, || draw::label(&self.cfg.title_font, &t, 10));
            v.push(centred(b, r));
        }
        if let Some((t, _)) = &self.osd {
            v.push(centred(cache.get("osd".into(), t, || draw::label(&self.cfg.big_font, t, 18)), r));
        }
    }

    /// One 64x64 tile: icon, miniwindow or dockapp.
    fn tile(&mut self, t: &Tile, x: i32, y: i32, v: &mut Vec<Piece>, cache: &mut draw::Cache, floating: bool) {
        // While it is dragged, its usual place stays empty.
        // The same goes for what is in a dragged drawer.
        let inside = |s: i32| matches!(t, Tile::Dock(i) if self.dock[*i].home == crate::dock::Home::Dock && self.dock[*i].slot == s && self.dock[*i].col > 0);
        if !floating && matches!(&self.drag, Some(Drag::Tile { tile, moved: true, .. }) if tile == t || matches!(tile, Tile::Drawer(s) if inside(*s))) {
            return;
        }
        if let Tile::Drawer(s) = t {
            let (open, left) = (self.drawer(*s).is_some_and(|d| d.open), self.dock_left);
            v.push(buf(cache.get(format!("{t:?}"), (open, left), || draw::drawer(&self.cfg, open, left)), x, y));
            return;
        }
        let mut spec = TileSpec::default();
        let app = match t {
            Tile::Logo | Tile::Drawer(_) => String::new(),
            Tile::App(a) => a.clone(),
            Tile::Loose(id) | Tile::Mini(id) => self.win(*id).map(|w| w.app_id.clone()).unwrap_or_default(),
            Tile::Dock(i) => {
                let d = &self.dock[*i];
                spec.launching = d.launched.is_some();
                spec.dots = !self.running(&d.app_id);
                d.app_id.clone()
            }
        };
        if let Tile::Mini(id) = t {
            spec.title = self.win(*id).map(|w| w.title.clone());
        }
        spec.hidden = matches!(t, Tile::App(_) | Tile::Dock(_)) && self.wins.iter().any(|w| w.app_id == app && w.hidden);
        if let Some(w) = self.tile_win(t).filter(|w| w.dockapp) {
            let (cw, ch) = w.size();
            v.push(Piece::Win(w.window.clone(), x + (ICON - cw) / 2, y + (ICON - ch) / 2));
            let b = cache.get(format!("{t:?}"), 0, || draw::tile(&self.cfg, None, &TileSpec::default()));
            v.push(buf(b, x, y));
            return;
        }
        let key = format!("{t:?}");
        let icon = match t {
            Tile::Logo => None,
            _ => self.icon(&app),
        };
        let b = cache.get(key, (&app, &spec), || {
            let logo = (*t == Tile::Logo).then(|| crate::config::load_pixmap("GNUstep.xpm")).flatten();
            draw::tile(&self.cfg, icon.as_ref().or(logo.as_ref()), &spec)
        });
        v.push(buf(b, x, y));
    }

    /// Turns a scene into what the renderer understands, relative to the monitor.
    pub fn elements(&self, i: usize, scene: Vec<Piece>, r: &mut GlesRenderer) -> Vec<Element> {
        let (o, sc) = (self.screens[i].r, self.screens[i].scale);
        let scale = Scale::from(sc);
        let p = |v: i32| (v as f64 * sc).round() as i32;
        let org = |x: i32, y: i32| Point::<i32, Physical>::from((p(x - o.x), p(y - o.y)));
        let mut v: Vec<Element> = vec![];
        let pic = |r: &mut GlesRenderer, v: &mut Vec<Element>, b: &Buf, at: Point<i32, Physical>, size: (i32, i32), kind: Kind| {
            let src = Rectangle::<f64, Logical>::from_size((b.pw as f64, b.ph as f64).into());
            match MemoryRenderBufferRenderElement::from_buffer(r, at.to_f64(), &b.mem, None, Some(src), Some(size.into()), kind) {
                Ok(e) => v.push(e.into()),
                Err(e) => eprintln!("wmaker: upload: {e}"),
            }
        };
        for piece in scene {
            match piece {
                Piece::Buf { buf, at, off, size } => pic(r, &mut v, &buf, org(at.0, at.1) + Point::from((p(off.0), p(off.1))), size, Kind::Unspecified),
                Piece::Pointer(b, at, hot) => {
                    let l = |a: f64, o: i32, h: i32| ((a - o as f64) * sc).round() as i32 - p(h);
                    pic(r, &mut v, &b, (l(at.x, o.x, hot.0), l(at.y, o.y, hot.1)).into(), (b.w, b.h), Kind::Cursor)
                }
                Piece::Win(w, x, y) => {
                    let g = w.geometry().loc;
                    let at = org(x, y) - Point::from((p(g.x), p(g.y)));
                    match w.wl_surface() {
                        Some(s) => v.extend(render_elements_from_surface_tree::<_, Element>(r, &s, at, scale, 1.0, Kind::ScanoutCandidate)),
                        None => continue,
                    }
                }
                Piece::Popups(w, x, y) => {
                    let Some(s) = w.wl_surface().filter(|_| w.toplevel().is_some()) else { continue };
                    for (pop, l) in PopupManager::popups_for_surface(&s) {
                        let l = l - pop.geometry().loc;
                        v.extend(render_elements_from_surface_tree::<_, Element>(r, pop.wl_surface(), org(x + l.x, y + l.y), scale, 1.0, Kind::Unspecified));
                    }
                }
                Piece::Over(x) => {
                    let g = x.last_configure().loc;
                    if let Some(s) = x.wl_surface() {
                        v.extend(render_elements_from_surface_tree::<_, Element>(r, &s, org(g.x, g.y), scale, 1.0, Kind::Unspecified));
                    }
                }
                Piece::Layer(s, x, y) => v.extend(render_elements_from_surface_tree::<_, Element>(r, &s, org(x, y), scale, 1.0, Kind::Unspecified)),
                Piece::LayerPopups(s, x, y) => {
                    for (pop, l) in PopupManager::popups_for_surface(&s) {
                        let l = l - pop.geometry().loc;
                        v.extend(render_elements_from_surface_tree::<_, Element>(r, pop.wl_surface(), org(x + l.x, y + l.y), scale, 1.0, Kind::Unspecified));
                    }
                }
                Piece::Surface(s, x, y) => {
                    v.extend(render_elements_from_surface_tree::<_, Element>(r, &s, org(x, y), scale, 1.0, Kind::Cursor));
                }
            }
        }
        v
    }

    /// Tells the clients on a monitor that now is a good time to draw the next frame.
    pub fn frames_done(&mut self, i: usize) {
        let (o, t, main) = (self.screens[i].output.clone(), self.start.elapsed(), i == self.main_screen);
        for w in &self.wins {
            let here = match w.mapped && !w.dockapp {
                // A shared window keeps its pace even when it is out of sight.
                // So does a game: a connection to others would break if it stood still.
                true if !self.visible(w) => main && (self.is_cast(w.id) || crate::games::is_game(w)),
                true => self.screen_of(w.id) == i,
                false => main,
            };
            if here {
                w.window.send_frame(&o, t, Some(Duration::ZERO), |_, _| Some(o.clone()));
            }
        }
        for l in self.layers_on(i) {
            l.send_frame(&o, t, Some(Duration::ZERO), |_, _| Some(o.clone()));
        }
        let over = self.over.iter().filter_map(X11Surface::wl_surface);
        let cursor = match &self.cursor {
            CursorImageStatus::Surface(s) => Some(s.clone()),
            _ => None,
        };
        if let Some(s) = self.lock_surface(i) {
            send_frames_surface_tree(&s, &o, t, Some(Duration::ZERO), |_, _| Some(o.clone()));
        }
        for s in over.chain(cursor).chain(self.dnd_icon.clone()).filter(|_| main) {
            send_frames_surface_tree(&s, &o, t, Some(Duration::ZERO), |_, _| Some(o.clone()));
        }
    }

    /// Windows nobody sees get the signal rarely.
    pub fn frames_hidden(&mut self) {
        let Some(o) = self.screens.get(self.main_screen).map(|s| s.output.clone()) else { return };
        let t = self.start.elapsed();
        for w in self.wins.iter().filter(|w| w.mapped && (self.asleep.is_some() || !w.dockapp && !self.visible(w))) {
            w.window.send_frame(&o, t, Some(Duration::ZERO), |_, _| Some(o.clone()));
        }
    }

    /// Renders all monitors into one picture.
    pub fn capture(&mut self, cur: Cursor) -> Result<Image, String> {
        let b = self.backend.take().ok_or("no backend")?;
        let (b, r) = self.capture_with(b, cur);
        self.backend = Some(b);
        r
    }

    fn capture_with(&mut self, mut b: Backend, cur: Cursor) -> (Backend, Result<Image, String>) {
        let best = self.screens.iter().map(|s| s.scale).fold(1.0, f64::max);
        let (w, h) = self.screens.iter().fold((1, 1), |(w, h), s| (w.max(s.r.x + s.r.w), h.max(s.r.y + s.r.h)));
        let mut all = with_scale(best, || Image::new(w, h, 0xff000000));
        for i in 0..self.screens.len() {
            let r = self.screens[i].r;
            match self.capture_one(i, b.renderer(), cur) {
                Ok(p) => all.copy(&p, 0, 0, r.w, r.h, r.x, r.y),
                Err(e) => return (b, Err(e)),
            }
        }
        (b, Ok(all))
    }

    fn capture_one(&mut self, i: usize, r: &mut GlesRenderer, cur: Cursor) -> Result<Image, String> {
        let (scale, l) = (self.screens[i].scale, self.screens[i].r);
        let m = self.screens[i].output.current_mode().ok_or("monitor without a mode")?.size;
        let scene = self.scene(i, cur);
        let els = self.elements(i, scene, r);
        let e = |e: smithay::backend::renderer::gles::GlesError| e.to_string();
        let mut tex: GlesTexture = Offscreen::<GlesTexture>::create_buffer(r, Fourcc::Abgr8888, (m.w, m.h).into()).map_err(e)?;
        let mut fb = r.bind(&mut tex).map_err(e)?;
        let mut dt = OutputDamageTracker::new((m.w, m.h), scale, Transform::Normal);
        dt.render_output(r, &mut fb, 0, &els, CLEAR).map_err(|e| e.to_string())?;
        let map = r.copy_framebuffer(&fb, Rectangle::from_size((m.w, m.h).into()), Fourcc::Abgr8888).map_err(e)?;
        let data = r.map_texture(&map).map_err(e)?;
        Ok(with_scale(scale, || Image::from_rgba(m.w as u32, m.h as u32, data).scale(l.w, l.h)))
    }
}
