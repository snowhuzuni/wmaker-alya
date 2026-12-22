//! Bars, launchers and wallpapers of other programs (wlr-layer-shell). Dock, Clip and windows keep clear of bars.
use crate::render::Piece;
use crate::state::{Rect, State};
use smithay::backend::renderer::utils::with_renderer_surface_state;
use smithay::desktop::{layer_map_for_output, LayerSurface, WindowSurfaceType};
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use smithay::utils::{Logical, Point};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer, LayerSurface as Raw, LayerSurfaceData, WlrLayerShellHandler, WlrLayerShellState};
use smithay::wayland::shell::xdg::PopupSurface;

impl State {
    /// The surfaces of a monitor in one layer with their positions, topmost first.
    fn layers_of(&self, i: usize, layer: Layer) -> Vec<(LayerSurface, (i32, i32))> {
        let Some(s) = self.screens.get(i) else { return vec![] };
        let map = layer_map_for_output(&s.output);
        let at = |l: &LayerSurface| map.layer_geometry(l).map(|g| (l.clone(), (s.r.x + g.loc.x, s.r.y + g.loc.y)));
        map.layers_on(layer).rev().filter_map(at).collect()
    }

    pub fn layer_scene(&self, i: usize, layer: Layer, v: &mut Vec<Piece>) {
        for (l, (x, y)) in self.layers_of(i, layer) {
            v.push(Piece::LayerPopups(l.wl_surface().clone(), x, y));
            v.push(Piece::Layer(l.wl_surface().clone(), x, y));
        }
    }

    /// The program surface under a point: first what it belongs to, then the surface itself and its position.
    pub fn layer_under(&self, p: Point<f64, Logical>, layer: Layer) -> Option<(WlSurface, (WlSurface, Point<f64, Logical>))> {
        let i = self.screen_at(p.x.floor() as i32, p.y.floor() as i32);
        self.layers_of(i, layer).into_iter().find_map(|(l, at)| {
            let at = Point::<i32, Logical>::from(at);
            let (s, o) = l.surface_under(p - at.to_f64(), WindowSurfaceType::ALL)?;
            Some((l.wl_surface().clone(), (s, (o + at).to_f64())))
        })
    }

    /// Monitor and position of the bar this surface is.
    pub fn layer_at(&self, s: &WlSurface) -> Option<(usize, (i32, i32))> {
        (0..self.screens.len()).find_map(|i| {
            let o = &self.screens[i];
            let map = layer_map_for_output(&o.output);
            let g = map.layer_geometry(map.layer_for_surface(s, WindowSurfaceType::TOPLEVEL)?)?;
            Some((i, (o.r.x + g.loc.x, o.r.y + g.loc.y)))
        })
    }

    pub fn layers_on(&self, i: usize) -> Vec<LayerSurface> {
        self.screens.get(i).map_or(vec![], |s| layer_map_for_output(&s.output).layers().cloned().collect())
    }

    /// Which of them gets the keyboard instead of the focused window: one that insists, or the one clicked last.
    pub fn layer_wants(&self) -> Option<WlSurface> {
        let shown = |l: &LayerSurface| with_renderer_surface_state(l.wl_surface(), |s| s.buffer().is_some()).unwrap_or(false);
        let how = |l: &LayerSurface| l.cached_state().keyboard_interactivity;
        for layer in [Layer::Overlay, Layer::Top] {
            for i in 0..self.screens.len() {
                if layer == Layer::Top && self.fullscreen_on(i).is_some() {
                    continue;
                }
                if let Some((l, _)) = self.layers_of(i, layer).into_iter().find(|(l, _)| how(l) == KeyboardInteractivity::Exclusive && shown(l)) {
                    return Some(l.wl_surface().clone());
                }
            }
        }
        let s = self.layer_focus.as_ref()?;
        (0..self.screens.len()).flat_map(|i| self.layers_on(i)).find(|l| l.wl_surface() == s && how(l) != KeyboardInteractivity::None && shown(l)).map(|_| s.clone())
    }

    /// Called about 60 times a second: a launcher came or went.
    pub fn layers_tick(&mut self) {
        if !self.locked() && self.layer_wants() != self.layer_keys {
            self.set_focus(self.focused);
        }
    }

    /// The program drew, or asks for its size. Returns false if this is none of them.
    pub fn layer_commit(&mut self, s: &WlSurface) -> bool {
        let Some((i, _)) = self.layer_at(s) else { return false };
        let sent = with_states(s, |d| d.data_map.get::<LayerSurfaceData>().and_then(|d| Some(d.lock().ok()?.initial_configure_sent))).unwrap_or(true);
        {
            let mut map = layer_map_for_output(&self.screens[i].output);
            map.arrange();
            if let Some(l) = map.layer_for_surface(s, WindowSurfaceType::TOPLEVEL).filter(|_| !sent) {
                l.layer_surface().send_configure();
            }
        }
        self.keep_clear(i);
        true
    }

    /// Finds out what the bars leave of a monitor. Returns true if that changed.
    pub fn measure_zone(&mut self, i: usize) -> bool {
        let s = &mut self.screens[i];
        let z = layer_map_for_output(&s.output).non_exclusive_zone();
        let z = Rect::new(s.r.x + z.loc.x, s.r.y + z.loc.y, z.size.w, z.size.h);
        // Bars that want nearly everything get nothing.
        let z = if z.w < s.r.w / 2 || z.h < s.r.h / 2 { s.r } else { z };
        std::mem::replace(&mut s.zone, z) != z
    }

    fn keep_clear(&mut self, i: usize) {
        if self.measure_zone(i) {
            self.rescue_windows(&Default::default());
        }
        self.dirty = true;
    }

    /// After the size, scale or place of the monitors changed.
    pub fn layout_layers(&mut self) {
        for i in 0..self.screens.len() {
            layer_map_for_output(&self.screens[i].output).arrange();
            self.measure_zone(i);
            for l in self.layers_on(i) {
                self.set_scale(l.wl_surface(), self.screens[i].scale);
            }
        }
    }

    /// The monitor is gone, and they with it.
    pub fn close_layers(&self, o: &Output) {
        layer_map_for_output(o).layers().for_each(|l| l.layer_surface().send_close());
    }
}

impl WlrLayerShellHandler for State {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell
    }
    fn new_layer_surface(&mut self, s: Raw, o: Option<WlOutput>, _: Layer, name: String) {
        let named = o.and_then(|o| Output::from_resource(&o)).and_then(|o| self.screens.iter().position(|s| s.output == o));
        let i = named.unwrap_or_else(|| self.screen_at(self.ptr.x as i32, self.ptr.y as i32));
        let Some(m) = self.screens.get(i) else { return s.send_close() };
        self.set_scale(s.wl_surface(), m.scale);
        if let Err(e) = layer_map_for_output(&m.output).map_layer(&LayerSurface::new(s, name)) {
            eprintln!("wmaker: {e}");
        }
    }
    fn new_popup(&mut self, _: Raw, p: PopupSurface) {
        self.place_popup(&p);
    }
    fn layer_destroyed(&mut self, s: Raw) {
        for i in 0..self.screens.len() {
            let gone = self.layers_on(i).into_iter().find(|l| l.layer_surface() == &s);
            if let Some(l) = gone {
                layer_map_for_output(&self.screens[i].output).unmap_layer(&l);
                self.keep_clear(i);
            }
        }
    }
}
