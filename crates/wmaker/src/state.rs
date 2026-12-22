//! Window management: windows, workspaces, focus, dock and everything on screen.
use crate::config::{Config, MAX_B, MAX_H, MAX_L, MAX_R, MAX_T, MAX_V};
use crate::dock::{DockItem, Drawer, GUEST};
use crate::draw::{Buf, ICON, RESIZEBAR};
use crate::focus::KeyboardFocus;
use crate::menu::Menu;
use crate::panel::Panel;
use crate::screen::Screen;
use crate::wallpaper::{Loader, Msg};
use smithay::desktop::{PopupManager, Window, WindowSurfaceType};
use smithay::input::{pointer::CursorImageStatus, Seat, SeatState};
use smithay::reexports::calloop::{LoopHandle, LoopSignal};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as XdgState;
use smithay::reexports::wayland_server::{protocol::wl_surface::WlSurface, DisplayHandle, Resource};
use smithay::utils::{Logical, Point, Rectangle, Size, SERIAL_COUNTER};
use smithay::wayland::compositor::with_states;
use smithay::wayland::idle_notify::IdleNotifierState;
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState;
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::session_lock::SessionLockManagerState;
use smithay::wayland::shell::wlr_layer::Layer;
use smithay::wayland::xdg_activation::XdgActivationState;
use smithay::wayland::xwayland_shell::XWaylandShellState;
use smithay::wayland::{
    compositor::CompositorState, dmabuf::DmabufState, output::OutputManagerState, selection::data_device::DataDeviceState,
    selection::primary_selection::PrimarySelectionState, shell::kde::decoration::KdeDecorationState, shell::xdg::XdgShellState, shm::ShmState,
};
use smithay::xwayland::{X11Surface, X11Wm};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
pub use wmcommon::tr;
use wmcommon::{desktop, Image, Pl};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn overlap(&self, o: &Rect) -> i64 {
        let w = (self.x + self.w).min(o.x + o.w) - self.x.max(o.x);
        let h = (self.y + self.h).min(o.y + o.h) - self.y.max(o.y);
        w.max(0) as i64 * h.max(0) as i64
    }
}

pub struct Win {
    pub id: u32,
    pub window: Window,
    /// top left of the client area
    pub x: i32,
    pub y: i32,
    pub title: String,
    pub app_id: String,
    pub cmd: String,
    pub ws: usize,
    pub omni: bool,
    pub shaded: bool,
    pub mini: bool,
    pub hidden: bool,
    pub max: u8,
    pub saved: Option<Rect>,
    /// its monitor was pulled out: where the window belongs when that comes back
    pub away: Option<crate::screen::Away>,
    pub full: bool,
    /// an X11 window that covers a monitor without having asked for it in the modern way
    pub legacy: bool,
    /// monitor it asked for before it had a place
    pub want: Option<usize>,
    pub framed: bool,
    pub mapped: bool,
    pub dockapp: bool,
    /// right/bottom edge kept in place while resizing from the left/top
    pub anchor: (Option<i32>, Option<i32>),
    /// size at the last commit
    pub last: (i32, i32),
}

impl Win {
    pub fn size(&self) -> (i32, i32) {
        let s = self.window.geometry().size;
        (s.w.max(1), s.h.max(1))
    }
    /// None for X11 windows that have no Wayland surface yet
    pub fn surface(&self) -> Option<WlSurface> {
        self.window.wl_surface().map(|s| s.into_owned())
    }
    pub fn is(&self, s: &WlSurface) -> bool {
        self.window.wl_surface().is_some_and(|w| *w == *s)
    }
    pub fn x11(&self) -> Option<&X11Surface> {
        self.window.x11_surface()
    }
    pub fn focus(&self) -> Option<KeyboardFocus> {
        match self.x11() {
            Some(x) => Some(KeyboardFocus::X11(x.clone())),
            None => self.surface().map(KeyboardFocus::Wl),
        }
    }
    /// Asks the client for a size. X11 windows also learn their position.
    pub fn configure(&self, w: i32, h: i32) {
        let (w, h) = (w.max(1), h.max(1));
        if let Some(t) = self.window.toplevel() {
            t.with_pending_state(|s| s.size = Some((w, h).into()));
            t.send_pending_configure();
        } else if let Some(x) = self.x11() {
            // The geometry of an X11 window includes the shadow some toolkits draw around it.
            let e = x.frame_extents();
            let r = Rectangle::new((self.x - e.left, self.y - e.top).into(), (w + e.left + e.right, h + e.top + e.bottom).into());
            let _ = x.configure(r);
        }
    }
    /// X11 programs place their menus relative to where they believe their window is.
    pub fn sync_pos(&self) {
        if let Some(x) = self.x11() {
            let (e, mut r) = (x.frame_extents(), x.last_configure());
            r.loc = (self.x - e.left, self.y - e.top).into();
            let _ = x.configure(r);
        }
    }
    /// Minimum and maximum size the client asks for; 0 means unlimited.
    pub fn limits(&self) -> ((i32, i32), (i32, i32)) {
        if let Some(x) = self.x11() {
            let g = |s: Option<Size<i32, Logical>>| s.map_or((0, 0), |s| (s.w, s.h));
            return (g(x.min_size()), g(x.max_size()));
        }
        let Some(s) = self.surface() else { return ((0, 0), (0, 0)) };
        with_states(&s, |st| {
            let mut g = st.cached_state.get::<smithay::wayland::shell::xdg::SurfaceCachedState>();
            let c = g.current();
            ((c.min_size.w, c.min_size.h), (c.max_size.w, c.max_size.h))
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Client,
    Title,
    Mini,
    Close,
    Left,
    Bottom,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tile {
    /// the logo on top of the dock
    Logo,
    /// drawer in this dock slot
    Drawer(i32),
    Dock(usize),
    App(String),
    /// dockapp that is not in the dock
    Loose(u32),
    Mini(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Panel,
    /// choosing what to take a picture of
    Shot,
    /// a message from a program
    Note(u32),
    /// X11 menu or tooltip (its window id)
    Over(u32),
    /// bar, launcher or the like of another program
    Layer(WlSurface),
    /// menu of a dockapp (its window)
    Popup(u32),
    /// menu level and entry (None is its title)
    Menu(usize, Option<usize>),
    Win(u32, Part),
    Tile(Tile),
    /// -1 previous, 1 next workspace, 0 the rest of the Clip
    Clip(i32),
    Root,
    /// the screen is locked
    Locked,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    Move {
        id: u32,
        dx: i32,
        dy: i32,
        moved: bool,
    },
    /// bits: 1 left, 2 right, 4 top, 8 bottom
    Resize {
        id: u32,
        edges: u8,
        start: Rect,
        px: i32,
        py: i32,
    },
    Button {
        id: u32,
        part: Part,
        inside: bool,
    },
    /// the whole dock, by its topmost tile: where in the tile it was taken
    Dock {
        px: i32,
        py: i32,
        dy: i32,
        moved: bool,
    },
    Tile {
        tile: Tile,
        px: i32,
        py: i32,
        moved: bool,
    },
    /// one of its two buttons
    Clip(i32),
    /// the Clip itself: where it was pressed, and where in the tile
    ClipMove {
        px: i32,
        py: i32,
        dx: i32,
        dy: i32,
        moved: bool,
    },
    Menu {
        level: usize,
        dx: i32,
        dy: i32,
    },
    /// the open panel, by its title bar: what to add to the pointer for `panel_off`
    Panel {
        dx: i32,
        dy: i32,
    },
}

pub struct Switcher {
    pub list: Vec<u32>,
    pub sel: usize,
    /// opened with Shift and no other modifier, such as Shift+Tab
    pub shift: bool,
}

pub struct State {
    pub dh: DisplayHandle,
    pub signal: LoopSignal,
    pub socket: String,
    pub start: Instant,
    pub compositor: CompositorState,
    pub xdg: XdgShellState,
    pub layer_shell: smithay::wayland::shell::wlr_layer::WlrLayerShellState,
    pub kde: KdeDecorationState,
    pub shm: ShmState,
    pub dmabuf: DmabufState,
    pub _outputs: OutputManagerState,
    pub seats: SeatState<State>,
    pub data_device: DataDeviceState,
    pub primary: PrimarySelectionState,
    pub popups: PopupManager,
    pub seat: Seat<State>,
    pub handle: LoopHandle<'static, State>,
    pub activation: XdgActivationState,
    pub xwl_shell: XWaylandShellState,
    pub xwm: Option<X11Wm>,
    pub xdisplay: Option<u32>,
    /// X11 menus and tooltips, which place themselves; bottom to top
    pub over: Vec<X11Surface>,
    pub lock: Option<crate::lock::Lock>,
    pub lock_manager: SessionLockManagerState,
    pub shortcuts: KeyboardShortcutsInhibitState,
    pub idle: IdleNotifierState<State>,
    /// surfaces that keep the screen awake
    pub inhibitors: Vec<WlSurface>,
    pub last_input: Instant,
    /// scrolling that has not made a whole step yet, and when it came
    pub wheel_rest: (f64, Instant),
    pub awake: crate::awake::Awake,
    /// scale at which X11 programs draw
    pub x_scale: f64,
    pub x_client: Option<smithay::reexports::wayland_server::Client>,
    pub lock_hint: Option<(WlSurface, Point<f64, Logical>)>,
    /// the game that had to let go of the pointer, and where the pointer was
    pub let_go: Option<(u32, Point<f64, Logical>)>,
    pub backend: Option<crate::backend::Backend>,

    pub cfg: Config,
    pub screens: Vec<Screen>,
    /// rectangle of the monitor with the dock
    pub main: Rect,
    pub main_screen: usize,
    /// bottom to top
    pub wins: Vec<Win>,
    next_id: u32,
    pub focused: Option<u32>,
    pub ws: usize,
    pub last_ws: usize,
    pub ws_names: Vec<String>,
    pub dock: Vec<DockItem>,
    pub drawers: Vec<Drawer>,
    /// the icons at the Clip are unfolded
    pub clip_open: bool,
    /// they do so under the pointer and fold again when it leaves
    pub clip_auto: bool,
    /// since when the pointer calls for the other state
    pub clip_since: Option<Instant>,
    /// bar that was clicked and takes keys, and the one that has the keyboard now
    pub layer_focus: Option<WlSurface>,
    pub layer_keys: Option<WlSurface>,
    /// where the Clip was dragged to, see `clip_pos`; None: the corner away from the dock
    pub clip_at: Option<(i32, i32)>,
    pub dock_left: bool,
    /// how far below the top of the monitor the dock begins, see `dock_top`
    pub dock_y: i32,
    /// the dock and its icons cannot be dragged, see `pinned`
    pub dock_lock: bool,
    /// the same for the Clip and its icons
    pub clip_lock: bool,
    /// windows leave room for the Clip as they do for the dock, see `beside_clip`
    pub clip_keep: bool,
    /// the Clip, its icons, running programs and miniwindows lie above the windows, otherwise all of them below
    pub clip_top: bool,
    /// room for windows on the main monitor when maximized ones were last fitted
    pub fitted: Option<Rect>,
    pub started: bool,
    /// commands to run once the session is up
    pub exec: Vec<String>,
    /// environment for every program started from here
    pub env: Vec<(String, String)>,
    /// window to raise after RaiseDelay
    pub raise_at: Option<(u32, Instant)>,
    /// hot corner under the pointer, since when, already triggered
    pub corner: Option<(usize, Instant, bool)>,
    /// since when a dragged window pushes against the edge, and the direction
    pub push: Option<(i32, Instant)>,
    pub themes: crate::cursor::Cursors,
    pub menus: Vec<Menu>,
    pub panel: Option<Panel>,
    /// how far the panel was dragged from the middle
    pub panel_off: (i32, i32),
    /// programs started with the launcher, the latest first
    pub recent: Vec<String>,
    pub switcher: Option<Switcher>,
    pub drag: Option<Drag>,
    /// what makes room for the tile that is dragged
    pub room: Option<crate::dock::Room>,
    pub ptr: Point<f64, Logical>,
    pub last_click: Option<(Hit, Instant)>,
    pub forwarded: HashSet<u32>,
    pub eaten: HashSet<u32>,
    pub cursor: CursorImageStatus,
    pub dnd_icon: Option<WlSurface>,
    pub osd: Option<(String, Instant)>,
    /// volume or brightness after a key
    pub level: Option<crate::levels::Level>,
    pub levels: std::sync::mpsc::Sender<(crate::levels::Kind, i32)>,
    pub media: std::sync::mpsc::Sender<crate::media::Media>,
    /// such a key while it is held: which, what it does, when again
    pub held: Option<(u32, crate::config::KeyAct, Instant)>,
    pub shot: Option<crate::shot::Shot>,
    pub shot_plan: Option<crate::shot::Plan>,
    pub clips: Vec<std::sync::Arc<crate::clip::Clip>>,
    pub notes: crate::notes::Notes,
    pub saver: Option<crate::saver::Running>,
    /// the monitors are switched off; how far the pointer was moved since then
    pub asleep: Option<f64>,
    /// value of SaverTest that was seen last
    pub saver_test: String,
    /// since when nobody has used the computer, also while it is locked
    pub quiet_since: Instant,
    /// windows of the last session that have not come back yet
    pub session: Vec<crate::session::Saved>,
    pub session_saved: Instant,
    /// when the wallpaper changed by itself, or began to wait for it
    pub wall_turned: Instant,
    /// last click in the menu of the dockapps
    pub dockapp_click: Instant,
    pub apps: Vec<desktop::Entry>,
    pub apps_stamp: Vec<Option<std::time::SystemTime>>,
    pub launches: Vec<crate::launch::Launch>,
    pub icons: HashMap<(String, i32), Option<Image>>,
    pub loader: Loader,
    pub backs: HashMap<String, Buf>,
    pub pending: HashSet<String>,
    pub dirty: bool,
    /// when `pulse` did its work last, and whether a timer will call it again
    pub pulsed: Instant,
    pub pulse_due: bool,
    /// monitor that shows panels, the window switcher and messages
    pub at: Rect,
    /// last absolute pointer position from the device
    pub raw: Option<Point<f64, Logical>>,
    /// window the pointer was over
    pub hover: Option<u32>,
    /// layout, variant and options in use from the settings
    pub xkb: (String, String, String),
    /// keyboard layout of the system, used unless the settings name one
    pub host_layout: String,
    pub share: crate::share::Share,
    pub games: crate::games::Games,
    /// command of the login screen when this is not a session but greetd's greeter
    pub greeter: Option<String>,
    pub greeter_tried: Instant,
    /// pointer and time when the menu was opened
    pub menu_from: Option<(Point<f64, Logical>, Instant)>,
    /// the settings may differ from what the login screen knows
    pub look_stale: bool,
    pub look_shared: String,
    /// the wish for dark or light programs that was passed on last
    pub app_theme: Option<String>,
    /// file manager that was passed on last, see files.rs
    pub files: Option<String>,
    /// what $TERMINAL says
    pub term: Option<String>,
}

pub struct Protocols {
    pub compositor: CompositorState,
    pub xdg: XdgShellState,
    pub layer_shell: smithay::wayland::shell::wlr_layer::WlrLayerShellState,
    pub kde: KdeDecorationState,
    pub shm: ShmState,
    pub dmabuf: DmabufState,
    pub outputs: OutputManagerState,
    pub seats: SeatState<State>,
    pub data_device: DataDeviceState,
    pub primary: PrimarySelectionState,
    pub seat: Seat<State>,
    pub activation: XdgActivationState,
    pub xwl_shell: XWaylandShellState,
    pub lock: SessionLockManagerState,
    pub shortcuts: KeyboardShortcutsInhibitState,
    pub idle: IdleNotifierState<State>,
    pub share: crate::share::Share,
    pub games: crate::games::Games,
}

impl State {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        dh: DisplayHandle,
        signal: LoopSignal,
        socket: String,
        p: Protocols,
        handle: LoopHandle<'static, State>,
        loader: Loader,
        exec: Vec<String>,
        host_layout: String,
    ) -> State {
        let cfg = Config::load();
        let mut s = State {
            dh,
            signal,
            socket,
            start: Instant::now(),
            compositor: p.compositor,
            xdg: p.xdg,
            layer_shell: p.layer_shell,
            layer_focus: None,
            layer_keys: None,
            asleep: None,
            clip_open: true,
            clip_auto: false,
            clip_since: None,
            kde: p.kde,
            shm: p.shm,
            dmabuf: p.dmabuf,
            _outputs: p.outputs,
            seats: p.seats,
            data_device: p.data_device,
            primary: p.primary,
            popups: PopupManager::default(),
            seat: p.seat,
            handle,
            activation: p.activation,
            xwl_shell: p.xwl_shell,
            xwm: None,
            xdisplay: None,
            over: vec![],
            lock: None,
            lock_manager: p.lock,
            shortcuts: p.shortcuts,
            idle: p.idle,
            inhibitors: vec![],
            last_input: Instant::now(),
            wheel_rest: (0.0, Instant::now()),
            awake: {
                crate::shot::serve(&loader);
                crate::awake::start(&loader)
            },
            x_scale: 1.0,
            x_client: None,
            lock_hint: None,
            let_go: None,
            backend: None,
            level: None,
            levels: crate::levels::start(&loader),
            media: crate::media::start(&loader),
            pulsed: Instant::now(),
            pulse_due: false,
            held: None,
            shot: None,
            shot_plan: None,
            clips: vec![],
            notes: Default::default(),
            saver: None,
            saver_test: cfg.st("SaverTest").into(),
            quiet_since: Instant::now(),
            session: vec![],
            session_saved: Instant::now(),
            wall_turned: Instant::now(),
            dockapp_click: Instant::now(),
            cfg,
            screens: vec![],
            main: Rect::new(0, 0, 640, 480),
            main_screen: 0,
            wins: vec![],
            next_id: 1,
            focused: None,
            ws: 0,
            last_ws: 0,
            ws_names: vec![],
            dock: vec![],
            drawers: vec![],
            clip_at: None,
            dock_left: false,
            dock_y: 0,
            dock_lock: false,
            clip_lock: false,
            clip_keep: false,
            clip_top: true,
            fitted: None,
            started: false,
            exec,
            env: vec![],
            raise_at: None,
            corner: None,
            push: None,
            themes: crate::cursor::Cursors::load(),
            menus: vec![],
            panel: None,
            panel_off: (0, 0),
            recent: vec![],
            switcher: None,
            drag: None,
            room: None,
            ptr: (0.0, 0.0).into(),
            last_click: None,
            forwarded: HashSet::new(),
            eaten: HashSet::new(),
            cursor: CursorImageStatus::default_named(),
            dnd_icon: None,
            osd: None,
            apps: vec![],
            apps_stamp: vec![],
            launches: vec![],
            icons: HashMap::new(),
            loader,
            backs: HashMap::new(),
            pending: HashSet::new(),
            dirty: true,
            at: Rect::default(),
            raw: None,
            hover: None,
            xkb: Default::default(),
            host_layout,
            share: p.share,
            games: p.games,
            greeter: None,
            menu_from: None,
            greeter_tried: Instant::now(),
            look_stale: true,
            look_shared: String::new(),
            app_theme: None,
            files: None,
            term: None,
        };
        s.load_state();
        s.refresh_apps();
        s
    }

    // ---- lookup and geometry -------------------------------------------------------------

    pub fn win(&self, id: u32) -> Option<&Win> {
        self.wins.iter().find(|w| w.id == id)
    }
    pub fn win_mut(&mut self, id: u32) -> Option<&mut Win> {
        self.wins.iter_mut().find(|w| w.id == id)
    }
    pub fn by_surface(&mut self, s: &WlSurface) -> Option<&mut Win> {
        self.wins.iter_mut().find(|w| w.is(s))
    }
    /// Is the window drawn on the current workspace?
    pub fn visible(&self, w: &Win) -> bool {
        w.mapped && !w.dockapp && !w.mini && !w.hidden && (w.omni || w.ws == self.ws)
    }
    /// Title bar height, or 0 without a frame.
    pub fn th(&self, w: &Win) -> i32 {
        if w.framed && !w.full {
            self.cfg.title_height()
        } else {
            0
        }
    }
    /// Outer rectangle including the frame.
    pub fn frame(&self, w: &Win) -> Rect {
        let (cw, ch) = w.size();
        if !w.framed || w.full {
            return Rect::new(w.x, w.y, cw, ch);
        }
        let th = self.th(w);
        Rect::new(w.x - 1, w.y - th - 1, cw + 2, th + 2 + if w.shaded { 0 } else { ch + RESIZEBAR })
    }
    fn extra(&self, w: &Win) -> (i32, i32) {
        if w.framed {
            (2, self.cfg.title_height() + RESIZEBAR + 2)
        } else {
            (0, 0)
        }
    }

    pub fn hit(&self, p: Point<f64, Logical>) -> Hit {
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        if self.locked() {
            return Hit::Locked;
        }
        if self.shot.is_some() {
            return Hit::Shot;
        }
        if self.panel.is_some() {
            return Hit::Panel;
        }
        for (i, m) in self.menus.iter().enumerate().rev() {
            if let Some(r) = m.hit(&self.cfg, x, y) {
                return Hit::Menu(i, r);
            }
        }
        if let Some((s, _)) = self.layer_under(p, Layer::Overlay) {
            return Hit::Layer(s);
        }
        for o in self.over.iter().rev() {
            let g = o.last_configure();
            if o.surface_under(p, g.loc, WindowSurfaceType::ALL).is_some() {
                return Hit::Over(o.window_id());
            }
        }
        for w in self.wins.iter().filter(|w| w.dockapp && w.mapped) {
            if self.popup_under(w, p).is_some() {
                return Hit::Popup(w.id);
            }
        }
        if let Some(id) = self.note_hit(x, y) {
            return Hit::Note(id);
        }
        if let Some((s, _)) = self.layer_under(p, Layer::Top).filter(|_| self.fullscreen_on(self.screen_at(x, y)).is_none()) {
            return Hit::Layer(s);
        }
        if self.fullscreen_on(self.main_screen).is_none() {
            if let Some(h) = self.dock_hit(x, y).filter(|h| self.clip_top || !self.of_clip(h)) {
                return h;
            }
            if let Some(t) = self.icon_hit(x, y, true) {
                return Hit::Tile(t);
            }
        }
        for w in self.wins.iter().rev().filter(|w| self.visible(w)) {
            if let Some(part) = self.win_part(w, p) {
                return Hit::Win(w.id, part);
            }
        }
        // Wallpapers of other programs get no input: the root menu must stay reachable.
        if let Some((s, _)) = self.layer_under(p, Layer::Bottom) {
            return Hit::Layer(s);
        }
        if self.fullscreen_on(self.main_screen).is_none() {
            if let Some(h) = self.dock_hit(x, y) {
                return h;
            }
        }
        if let Some(t) = self.icon_hit(x, y, false) {
            return Hit::Tile(t);
        }
        Hit::Root
    }

    /// The topmost window of a monitor, if it covers all of it.
    pub fn fullscreen_on(&self, screen: usize) -> Option<&Win> {
        let on = |w: &&Win| self.visible(w) && self.screen_of(w.id) == screen;
        self.wins.iter().rev().find(on).filter(|w| w.full)
    }

    fn win_part(&self, w: &Win, p: Point<f64, Logical>) -> Option<Part> {
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        if !w.shaded && self.surface_at(w, p).is_some() {
            return Some(Part::Client);
        }
        if !w.framed || w.full {
            return None;
        }
        let ((cw, ch), th) = (w.size(), self.th(w));
        if !self.frame(w).has(x, y) {
            return None;
        }
        if y < w.y {
            return Some(if x < w.x + th && cw >= th * 4 {
                Part::Mini
            } else if x >= w.x + cw - th && cw >= th * 2 {
                Part::Close
            } else {
                Part::Title
            });
        }
        if y >= w.y + ch {
            return Some(if x < w.x + crate::draw::CORNER {
                Part::Left
            } else if x >= w.x + cw - crate::draw::CORNER {
                Part::Right
            } else {
                Part::Bottom
            });
        }
        Some(Part::Client)
    }

    /// Surface (including popups) under a point, with its position on screen.
    pub fn surface_at(&self, w: &Win, p: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let org = Point::<i32, Logical>::from((w.x, w.y)) - w.window.geometry().loc;
        w.window.surface_under(p - org.to_f64(), WindowSurfaceType::ALL).map(|(s, l)| (s, (l + org).to_f64()))
    }

    /// The tile a dockapp sits in
    pub fn tile_of(&self, w: &Win) -> Tile {
        match self.dock.iter().position(|d| d.app_id == w.app_id) {
            Some(i) if self.housed(&self.dock[i]) => Tile::Dock(i),
            _ => Tile::Loose(w.id),
        }
    }

    /// Where the contents of a window are on screen; dockapps sit in the middle of their tile.
    pub fn contents_pos(&self, w: &Win) -> Option<(i32, i32)> {
        if !w.dockapp {
            return Some((w.x, w.y));
        }
        let ((x, y), (cw, ch)) = (self.tile_pos(&self.tile_of(w))?, w.size());
        Some((x + (ICON - cw) / 2, y + (ICON - ch) / 2))
    }

    fn popup_under(&self, w: &Win, p: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let org = Point::<i32, Logical>::from(self.contents_pos(w)?) - w.window.geometry().loc;
        w.window
            .surface_under(p - org.to_f64(), WindowSurfaceType::POPUP | WindowSurfaceType::SUBSURFACE)
            .filter(|(s, _)| Some(crate::input::root_of(s)) != w.surface())
            .map(|(s, l)| (s, (l + org).to_f64()))
    }

    /// Client surface that should get pointer events.
    pub fn pointer_target(&self, h: &Hit) -> Option<(WlSurface, Point<f64, Logical>)> {
        match h {
            Hit::Locked => {
                let i = self.screen_at(self.ptr.x as i32, self.ptr.y as i32);
                let r = self.screens.get(i)?.r;
                self.lock_surface(i).map(|s| (s, (r.x as f64, r.y as f64).into()))
            }
            Hit::Win(id, Part::Client) => self.surface_at(self.win(*id)?, self.ptr),
            Hit::Layer(root) => [Layer::Overlay, Layer::Top, Layer::Bottom].into_iter().filter_map(|l| self.layer_under(self.ptr, l)).find(|l| l.0 == *root).map(|l| l.1),
            Hit::Popup(id) => self.popup_under(self.win(*id)?, self.ptr),
            Hit::Over(id) => {
                let o = self.over.iter().find(|o| o.window_id() == *id)?;
                o.surface_under(self.ptr, o.last_configure().loc, WindowSurfaceType::ALL).map(|(s, l)| (s, l.to_f64()))
            }
            Hit::Tile(t @ (Tile::Dock(_) | Tile::Loose(_))) => {
                let w = self.tile_win(t).filter(|w| w.dockapp)?;
                let org = Point::<i32, Logical>::from(self.contents_pos(w)?) - w.window.geometry().loc;
                w.window.surface_under(self.ptr - org.to_f64(), WindowSurfaceType::ALL).map(|(s, l)| (s, (l + org).to_f64()))
            }
            _ => None,
        }
    }

    // ---- window life cycle ---------------------------------------------------------------

    pub fn add_window(&mut self, window: Window) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.wins.push(Win {
            id,
            window,
            x: 0,
            y: 0,
            title: String::new(),
            app_id: String::new(),
            cmd: String::new(),
            ws: self.ws,
            omni: false,
            shaded: false,
            mini: false,
            hidden: false,
            max: 0,
            saved: None,
            away: None,
            legacy: false,
            want: None,
            full: false,
            framed: false,
            mapped: false,
            dockapp: false,
            anchor: (None, None),
            last: (0, 0),
        });
        id
    }

    /// First buffer arrived: give the window a place.
    pub fn map(&mut self, id: u32) {
        let cmd = self.win(id).map(|w| command_of(&self.dh, w)).unwrap_or_default();
        let (ws, area) = (self.ws, self.area(self.opens_on(id)));
        let Some(w) = self.win_mut(id) else { return };
        w.want = None;
        w.mapped = true;
        w.ws = ws;
        w.cmd = cmd;
        let (app, is_dockapp) = (w.app_id.clone(), w.dockapp);
        self.dirty = true;
        self.dock.iter_mut().filter(|d| d.app_id == app).for_each(|d| d.launched = None);
        if is_dockapp {
            let cmd = self.win(id).map(|w| w.cmd.clone()).unwrap_or_default();
            if app != GUEST && self.dock.iter().all(|d| d.app_id != app) {
                if let Some(slot) = self.free_slot() {
                    self.dock.push(DockItem { slot, app_id: app.clone(), cmd: cmd.clone(), auto: true, ..Default::default() });
                    self.save_state();
                }
            }
            self.seat_guest((app == GUEST).then_some(cmd));
            self.update_outputs();
            return;
        }
        let w = self.win(id).expect("just mapped");
        if w.full || w.max != 0 {
            let (full, max) = (w.full, w.max);
            if let Some(w) = self.win_mut(id) {
                w.full = false;
                w.max = 0;
            }
            self.place(id, area);
            if max != 0 {
                self.maximize(id, max);
            }
            if full {
                self.set_fullscreen(id, true);
            }
        } else {
            self.place(id, area);
            self.restore_place(id);
        }
        self.update_outputs();
        if self.win(id).is_some_and(|w| !self.visible(w)) {
            // Back on another workspace, or as an icon: it must not take the keyboard.
            return self.set_focus(self.focused);
        }
        // Dialogs of the focused program always get the focus.
        let parent = self.win(id).and_then(|w| self.parent_of(w));
        if self.cfg.flag("AutoFocus") || self.focused.is_none() || (parent.is_some() && parent == self.focused) {
            self.focus(Some(id));
        } else {
            self.raise(id);
            self.set_focus(self.focused);
        }
    }

    /// Monitor for a new window: the one it asked for, the main one for games, else where the pointer is.
    pub fn opens_on(&self, id: u32) -> usize {
        let w = self.win(id);
        match w.and_then(|w| w.want).filter(|i| *i < self.screens.len()) {
            Some(i) => i,
            None if w.is_some_and(crate::games::is_game) => self.main_screen,
            None => self.screen_at(self.ptr.x as i32, self.ptr.y as i32),
        }
    }

    pub fn parent_of(&self, w: &Win) -> Option<u32> {
        if let Some(x) = w.x11() {
            let p = x.is_transient_for()?;
            return self.wins.iter().find(|o| o.x11().is_some_and(|o| o.window_id() == p)).map(|o| o.id);
        }
        let p = w.window.toplevel()?.parent()?;
        self.wins.iter().find(|o| o.is(&p)).map(|o| o.id)
    }

    fn place(&mut self, id: u32, area: Rect) {
        let Some(w) = self.win(id) else { return };
        let f = self.frame(w);
        // A window that is not to be seen has no place to open over.
        let parent = self.parent_of(w).and_then(|p| self.win(p)).filter(|p| self.visible(p)).map(|p| self.frame(p));
        let prompt = is_prompt(w);
        let (mut x, mut y);
        if let Some(p) = parent {
            (x, y) = (p.x + (p.w - f.w) / 2, p.y + (p.h - f.h) / 2);
        } else {
            let others: Vec<Rect> = self.wins.iter().filter(|o| o.id != id && self.visible(o)).map(|o| self.frame(o)).collect();
            let (mx, my) = ((area.w - f.w).max(0), (area.h - f.h).max(0));
            let spread = |n: i32, max: i32| if max == 0 { 0 } else { n.rem_euclid(max + 1) };
            (x, y) = match self.cfg.st("WindowPlacement") {
                _ if prompt => (mx / 2, my / 2),
                "center" => {
                    // Not exactly over another one, its title bar stays in reach.
                    let (mut x, mut y) = (mx / 2, my / 2);
                    while others.iter().any(|o| (o.x - area.x - x).abs() < 12 && (o.y - area.y - y).abs() < 12) && x + 24 <= mx && y + 24 <= my {
                        (x, y) = (x + 24, y + 24);
                    }
                    (x, y)
                }
                "cascade" => (spread(others.len() as i32 * 24, mx), spread(others.len() as i32 * 24, my)),
                "random" => {
                    let n = self.start.elapsed().subsec_nanos() as i32;
                    (spread(n / 7, mx), spread(n / 1013, my))
                }
                _ => {
                    // The spot with the least overlap, leaving room for the Clip and the icon row.
                    let home = area.overlap(&self.main) > 0;
                    let (x0, my) = if home { (if self.clip_keep { 0 } else { ICON.min(mx) }, (my - ICON).max(0)) } else { (0, my) };
                    let mut best = (i64::MAX, x0, 0);
                    'scan: for cy in (0..=my).step_by(24) {
                        for cx in (x0..=mx.max(x0)).step_by(24) {
                            let r = Rect::new(area.x + cx, area.y + cy, f.w, f.h);
                            let o: i64 = others.iter().map(|o| r.overlap(o)).sum();
                            if o < best.0 {
                                best = (o, cx, cy);
                                if o == 0 {
                                    break 'scan;
                                }
                            }
                        }
                    }
                    (best.1, best.2)
                }
            };
            (x, y) = (x + area.x, y + area.y);
        }
        // Dialogs belong on the monitor of their window, wherever the pointer is.
        let area = if parent.is_some() { self.area(self.screen_at(x + f.w / 2, y + f.h / 2)) } else { area };
        x = x.clamp(area.x, area.x + (area.w - f.w).max(0));
        y = y.clamp(area.y, area.y + (area.h - f.h).max(0));
        let th = self.th(w);
        let b = i32::from(th > 0);
        if let Some(w) = self.win_mut(id) {
            (w.x, w.y) = (x + b, y + th + b);
            w.sync_pos();
        }
    }

    pub fn unmap(&mut self, id: u32) {
        if let Some(w) = self.win_mut(id) {
            w.mapped = false;
        }
        self.after_gone(id);
    }

    pub fn remove(&mut self, s: &WlSurface) {
        if let Some(i) = self.wins.iter().position(|w| w.is(s)) {
            let id = self.wins.remove(i).id;
            self.after_gone(id);
        }
    }

    pub fn remove_id(&mut self, id: u32) {
        self.wins.retain(|w| w.id != id);
        self.after_gone(id);
    }

    fn after_gone(&mut self, id: u32) {
        self.dirty = true;
        self.guest_gone();
        if matches!(&self.drag, Some(Drag::Move { id: i, .. } | Drag::Resize { id: i, .. } | Drag::Button { id: i, .. }) if *i == id) {
            self.drag = None;
        }
        if let Some(sw) = &mut self.switcher {
            sw.list.retain(|i| *i != id);
            sw.sel = sw.sel.min(sw.list.len().saturating_sub(1));
            if sw.list.is_empty() {
                self.switcher = None;
            }
        }
        if self.focused == Some(id) {
            self.focused = None;
            self.focus_top();
        }
    }

    // ---- actions -------------------------------------------------------------------------

    pub fn focus_top(&mut self) {
        let next = self.wins.iter().rev().find(|w| self.visible(w)).map(|w| w.id);
        self.focus(next);
    }

    /// Focuses and raises a window, bringing it back from wherever it is.
    pub fn activate(&mut self, id: u32) {
        let Some(w) = self.win_mut(id) else { return };
        (w.mini, w.hidden) = (false, false);
        let (ws, omni) = (w.ws, w.omni);
        if !omni && ws != self.ws {
            self.goto(ws);
        }
        self.focus(Some(id));
    }

    pub fn focus(&mut self, id: Option<u32>) {
        let id = id.filter(|i| self.win(*i).is_some_and(|w| !w.dockapp));
        if let Some(id) = id {
            self.raise(id);
        }
        self.set_focus(id);
    }

    pub fn set_focus(&mut self, id: Option<u32>) {
        self.dirty = true;
        self.focused = id;
        self.raise_at = None;
        for w in &self.wins {
            let vis = self.visible(w);
            w.window.set_activated(Some(w.id) == id);
            if let Some(t) = w.window.toplevel().filter(|t| t.is_initial_configure_sent()) {
                t.send_pending_configure();
            }
            if let Some(x) = w.x11().filter(|x| w.mapped && x.is_hidden() == vis) {
                let _ = x.set_hidden(!vis);
            }
        }
        if self.locked() {
            return self.focus_lock();
        }
        // A game that covers everything past the window manager would otherwise never see a key.
        let over = self.games.over.as_ref().filter(|x| x.wl_surface().is_some()).map(|x| crate::focus::KeyboardFocus::X11(x.clone()));
        self.layer_keys = self.layer_wants();
        let bar = self.layer_keys.clone().map(crate::focus::KeyboardFocus::Wl);
        let f = over.or(bar).or_else(|| id.and_then(|i| self.win(i)).and_then(Win::focus));
        if let Some(k) = self.seat.get_keyboard() {
            k.set_focus(self, f, SERIAL_COUNTER.next_serial());
        }
        self.release_pointer();
    }

    /// Keeps the X server's idea of the stacking order in step with ours. It decides by it which window gets a click.
    /// Bottom to top: the description in Smithay says the opposite of what its code does.
    pub fn restack_x11(&mut self) {
        if let Some(x) = &mut self.xwm {
            let _ = x.update_stacking_order_upwards(self.wins.iter().filter_map(|w| w.window.x11_surface()));
        }
    }

    pub fn raise(&mut self, id: u32) {
        self.raise_inner(id, 0);
        self.restack_x11();
        self.dirty = true;
    }
    fn raise_inner(&mut self, id: u32, depth: u32) {
        if let Some(i) = self.wins.iter().position(|w| w.id == id) {
            let w = self.wins.remove(i);
            self.wins.push(w);
            // Dialogs stay above their window. Broken clients may claim to be their own ancestor.
            let kids: Vec<u32> = self.wins.iter().filter(|w| self.parent_of(w) == Some(id)).map(|w| w.id).collect();
            for k in kids.into_iter().filter(|_| depth < 8) {
                self.raise_inner(k, depth + 1);
            }
        }
    }

    pub fn lower(&mut self, id: u32) {
        if let Some(i) = self.wins.iter().position(|w| w.id == id) {
            let w = self.wins.remove(i);
            self.wins.insert(0, w);
            self.restack_x11();
            self.focus_top();
        }
    }

    pub fn goto(&mut self, ws: usize) {
        if ws >= self.ws_names.len() || ws == self.ws {
            return;
        }
        self.last_ws = self.ws;
        self.ws = ws;
        // A window being dragged comes along.
        if let Some(Drag::Move { id, .. }) = self.drag {
            if let Some(w) = self.win_mut(id) {
                w.ws = ws;
            }
        }
        if self.cfg.st("WorkspaceNameDisplayPosition") != "none" {
            self.osd = Some((self.ws_names[ws].clone(), Instant::now() + Duration::from_millis(900)));
        }
        self.request_backgrounds();
        self.focus_top();
    }

    pub fn goto_rel(&mut self, d: i32) {
        let n = self.ws as i32 + d;
        let cycle = self.cfg.flag("CycleWorkspaces");
        if n == self.ws_names.len() as i32 && self.cfg.flag("AdvanceToNewWorkspace") {
            self.add_ws();
        }
        let len = self.ws_names.len() as i32;
        if cycle || (0..len).contains(&n) {
            self.goto(n.rem_euclid(len) as usize);
        }
    }

    pub fn move_to_ws(&mut self, id: u32, ws: usize) {
        if ws < self.ws_names.len() {
            if let Some(w) = self.win_mut(id) {
                w.ws = ws;
            }
            self.focus_top();
        }
    }

    pub fn add_ws(&mut self) {
        self.ws_names.push(format!("{} {}", tr("Arbeitsfläche", "Workspace"), self.ws_names.len() + 1));
        self.save_state();
        self.request_backgrounds();
        self.dirty = true;
    }

    pub fn del_ws(&mut self) {
        let last = self.ws_names.len() - 1;
        if last == 0 || self.wins.iter().any(|w| w.mapped && !w.dockapp && !w.omni && w.ws == last) {
            return;
        }
        if self.ws == last {
            self.goto(last - 1);
        }
        self.last_ws = self.last_ws.min(last - 1);
        self.clip_leaves(last);
        self.ws_names.pop();
        self.save_state();
        self.dirty = true;
    }

    pub fn miniaturize(&mut self, id: u32) {
        if let Some(w) = self.win_mut(id) {
            w.mini = true;
        }
        self.focus_top();
    }

    pub fn shade(&mut self, id: u32) {
        if let Some(w) = self.win_mut(id).filter(|w| w.framed && !w.full) {
            w.shaded = !w.shaded;
        }
        self.dirty = true;
    }

    pub fn hide_app(&mut self, app: &str, hide: bool) {
        for w in self.wins.iter_mut().filter(|w| w.app_id == app && !w.dockapp) {
            w.hidden = hide;
        }
        self.focus_top();
    }

    pub fn hide_others(&mut self, app: &str) {
        for w in self.wins.iter_mut().filter(|w| w.app_id != app && !w.dockapp) {
            w.hidden = true;
        }
        self.focus_top();
    }

    pub fn show_all(&mut self) {
        for w in &mut self.wins {
            w.hidden = false;
        }
        self.focus_top();
    }

    /// Brings an application to the front, or unhides it.
    pub fn raise_app(&mut self, app: &str) {
        for w in self.wins.iter_mut().filter(|w| w.app_id == app) {
            w.hidden = false;
        }
        let ids: Vec<u32> = self.wins.iter().filter(|w| w.app_id == app && w.mapped && !w.dockapp).map(|w| w.id).collect();
        for id in &ids {
            self.raise(*id);
        }
        if let Some(id) = ids.last() {
            self.activate(*id);
        }
    }

    pub fn running(&self, app: &str) -> bool {
        self.wins.iter().any(|w| w.mapped && w.app_id == app)
    }

    /// Sets the client size; x/y are applied right away.
    pub fn set_geometry(&mut self, id: u32, mut r: Rect) {
        if let Some(x) = self.win(id).filter(|w| w.full).and_then(Win::x11).cloned() {
            r = self.x_mode(&x, r);
        }
        if let Some(w) = self.win_mut(id) {
            w.anchor = (None, None);
            (w.x, w.y) = (r.x, r.y);
            w.configure(r.w, r.h);
        }
        self.update_outputs();
        self.dirty = true;
    }

    /// Toggles a maximized state; `how` combines the MAX_ bits.
    pub fn maximize(&mut self, id: u32, how: u8) {
        self.maximize_on(id, how, self.screen_of(id));
    }
    pub fn maximize_on(&mut self, id: u32, how: u8, screen: usize) {
        let area = self.area(screen);
        let Some(w) = self.win(id).filter(|w| !w.full && !w.dockapp) else { return };
        let now = Rect::new(w.x, w.y, w.size().0, w.size().1);
        let (ew, eh) = self.extra(w);
        let (bx, by) = if w.framed { (1, self.cfg.title_height() + 1) } else { (0, 0) };
        if w.max == how {
            let r = w.saved.unwrap_or(now);
            if let Some(w) = self.win_mut(id) {
                (w.max, w.saved) = (0, None);
                set_flag(w, XdgState::Maximized, false);
            }
            return self.set_geometry(id, r);
        }
        let base = w.saved.unwrap_or(now);
        let mut r = Rect::new(base.x - bx, base.y - by, base.w + ew, base.h + eh);
        if how & (MAX_H | MAX_L | MAX_R) != 0 {
            (r.x, r.w) = (area.x, area.w);
        }
        if how & (MAX_V | MAX_T | MAX_B) != 0 {
            (r.y, r.h) = (area.y, area.h);
        }
        if how & (MAX_L | MAX_R) != 0 {
            r.w = area.w / 2;
            r.x = area.x + if how & MAX_R != 0 { area.w - r.w } else { 0 };
        }
        if how & (MAX_T | MAX_B) != 0 {
            r.h = area.h / 2;
            r.y = area.y + if how & MAX_B != 0 { area.h - r.h } else { 0 };
        }
        if let Some(w) = self.win_mut(id) {
            (w.max, w.saved, w.shaded) = (how, Some(base), false);
            set_flag(w, XdgState::Maximized, how == MAX_H | MAX_V);
        }
        self.set_geometry(id, Rect::new(r.x + bx, r.y + by, r.w - ew, r.h - eh));
    }

    /// Puts a window on another monitor. It stays fullscreen or maximized there.
    pub fn to_screen(&mut self, id: u32, i: usize) {
        let from = self.screen_of(id);
        let Some(to) = self.screens.get(i).map(|s| s.r).filter(|_| i != from) else { return };
        let (a, b) = (self.area(from), self.area(i));
        let Some(w) = self.win(id).filter(|w| w.mapped && !w.dockapp) else { return };
        let (full, max, th) = (w.full, w.max, if w.framed { self.cfg.title_height() + 1 } else { 0 });
        // The same distance from the corner, as far as there is room.
        let shift = |r: Rect| {
            let x = b.x + (r.x - a.x).clamp(0, (b.w - r.w).max(0));
            let y = b.y + (r.y - a.y).clamp(th, (b.h - r.h).max(th));
            Rect::new(x, y, r.w, r.h)
        };
        let here = shift(Rect::new(w.x, w.y, w.size().0, w.size().1));
        let saved = w.saved.map(shift);
        if let Some(w) = self.win_mut(id) {
            w.saved = saved;
        }
        if full {
            self.set_geometry(id, to);
        } else if max != 0 {
            if let Some(w) = self.win_mut(id) {
                w.max = 0;
            }
            self.maximize_on(id, max, i);
        } else {
            self.set_geometry(id, here);
        }
    }

    pub fn set_fullscreen(&mut self, id: u32, on: bool) {
        let r = self.screens.get(self.screen_of(id)).map_or(self.main, |s| s.r);
        let Some(w) = self.win_mut(id).filter(|w| w.full != on && !w.dockapp) else { return };
        w.full = on;
        w.legacy &= on;
        set_flag(w, XdgState::Fullscreen, on);
        if on {
            if w.saved.is_none() {
                w.saved = Some(Rect::new(w.x, w.y, w.size().0, w.size().1));
            }
            w.shaded = false;
            self.set_geometry(id, r);
            self.focus(Some(id));
        } else if w.max != 0 {
            let m = std::mem::take(&mut w.max);
            self.maximize(id, m);
        } else if let Some(r) = w.saved.take() {
            self.set_geometry(id, r);
        }
    }

    pub fn close(&mut self, id: u32) {
        if let Some(t) = self.win(id).and_then(|w| w.window.toplevel()) {
            t.send_close();
        } else if let Some(x) = self.win(id).and_then(Win::x11) {
            let _ = x.close();
        }
    }

    pub fn kill(&mut self, id: u32) {
        if let Some(x) = self.win(id).and_then(Win::x11) {
            // All X11 programs share one Wayland client, so only the process itself may die.
            match x.pid().or_else(|| x.get_client_pid().ok()).filter(|p| *p > 1) {
                // SAFETY: plain system call with a pid the X server reported.
                Some(p) => unsafe {
                    libc::kill(p as i32, libc::SIGKILL);
                },
                None => {
                    let _ = x.close();
                }
            }
            return;
        }
        let client = self.win(id).and_then(Win::surface).and_then(|s| s.client());
        if let Some(c) = client {
            c.kill(
                &self.dh,
                smithay::reexports::wayland_server::backend::protocol::ProtocolError {
                    code: 0,
                    object_id: 0,
                    object_interface: "wl_display".into(),
                    message: "killed by the user".into(),
                },
            );
        }
    }

    /// Number of windows opened since the start.
    pub fn window_count(&self) -> u32 {
        self.next_id
    }

    // ---- icons, backgrounds, settings ----------------------------------------------------

    pub fn icon(&mut self, app: &str) -> Option<Image> {
        let key = (app.to_string(), (wmcommon::image::scale_now() * 120.0) as i32);
        if let Some(i) = self.icons.get(&key) {
            return i.clone();
        }
        let name = desktop::find_entry(&self.apps, app).map(|e| e.icon.clone()).unwrap_or_else(|| app.to_string());
        let i = desktop::load_icon(&name, 48, None)
            .or_else(|| crate::config::load_pixmap(&format!("{app}.xpm")))
            .or_else(|| crate::config::load_pixmap("defaultAppIcon.xpm"));
        self.icons.insert(key, i.clone());
        i
    }

    pub fn loaded(&mut self, m: Msg) {
        match m {
            Msg::Do(f) => f(self),
            Msg::Back(k, i) => {
                self.pending.remove(&k);
                self.backs.insert(k, crate::draw::buffer(&i));
                self.request_backgrounds();
            }
            m => {
                if let Some(Panel::Wall(w)) = &mut self.panel {
                    w.loaded(m, &self.loader);
                    self.dirty = true;
                }
            }
        }
    }

    pub fn apply(&mut self, changes: &Pl) {
        if let Err(e) = self.cfg.update(changes) {
            eprintln!("wmaker: {e}");
            self.panel = Some(Panel::Message(tr("Einstellung nicht gespeichert", "Setting not saved").into(), e));
        }
        self.look_changed();
    }

    /// Loads a .style file or a .themed directory.
    pub fn load_theme(&mut self, p: &std::path::Path) {
        let f = if p.is_dir() { p.join("style") } else { p.to_path_buf() };
        match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|s| Pl::parse(&s)) {
            Ok(Pl::Dict(mut v)) => {
                // Many styles do not name these colours. What the last one set must not stay behind.
                let base = Pl::parse(wmcommon::prefs::DEFAULTS).expect("shipped defaults");
                for k in ["FrameBorderColor", "FrameFocusedBorderColor", "FrameSelectedBorderColor", "IconTitleColor", "IconTitleBack", "ResizebarBack"] {
                    if let Some(d) = base.get(k).filter(|_| v.iter().all(|x| x.0 != k)) {
                        v.push((k.into(), d.clone()));
                    }
                }
                self.apply(&Pl::Dict(v))
            }
            Ok(_) => eprintln!("wmaker: {}: not a style", f.display()),
            Err(e) => eprintln!("wmaker: {}: {e}", f.display()),
        }
    }

    pub fn look_changed(&mut self) {
        self.look_stale = true;
        self.screens.iter_mut().for_each(|s| s.cache.clear());
        self.request_backgrounds();
    }

    /// Once per second: things nobody notifies us about.
    pub fn housekeeping(&mut self) {
        if self.cfg.refresh() {
            self.settings_changed();
        }
        self.expire_launches();
        self.idle_check();
        self.saver_check();
        self.saver_lock_check();
        self.sleep_check();
        self.session_tick();
        self.dockapp_marks();
        self.turn_wallpaper();
        self.check_launches();
        self.share_look();
        self.app_theme();
        self.file_manager();
        self.export_terminal();
        self.x_modes();
        // Hidden windows still get a slow heartbeat, some programs hang without one.
        self.frames_hidden();
    }

    pub fn settings_changed(&mut self) {
        self.look_changed();
        self.apply_input_settings();
        self.apply_screen_settings();
        self.layout();
        self.notes_setup();
        // The preferences ask for a look at the screen saver with a new number.
        if self.cfg.st("SaverTest") != self.saver_test {
            self.saver_test = self.cfg.st("SaverTest").into();
            self.start_saver();
        }
    }
}

pub fn set_flag(w: &Win, f: XdgState, on: bool) {
    if let Some(t) = w.window.toplevel() {
        t.with_pending_state(|s| if on { s.states.set(f) } else { s.states.unset(f) });
    } else if let Some(x) = w.x11() {
        let _ = match f {
            XdgState::Fullscreen => x.set_fullscreen(on),
            _ => x.set_maximized(on),
        };
    }
}

pub fn pid_of(dh: &DisplayHandle, w: &Win) -> Option<i32> {
    let pid = match w.x11() {
        Some(x) => x.pid().or_else(|| x.get_client_pid().ok()).map(|p| p as i32),
        None => w.surface().and_then(|s| s.client()).and_then(|c| c.get_credentials(dh).ok()).map(|c| c.pid),
    };
    pid.filter(|p| *p > 1)
}

/// Command line of the client behind a surface, quoted for the shell.
fn command_of(dh: &DisplayHandle, w: &Win) -> String {
    let Some(pid) = pid_of(dh, w) else { return String::new() };
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    raw.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| shell_quote(&String::from_utf8_lossy(a))).collect::<Vec<_>>().join(" ")
}

pub fn shell_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=,+@%".contains(c)) {
        return s.into();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[test]
fn quoting() {
    assert_eq!(shell_quote("/usr/bin/a-b"), "/usr/bin/a-b");
    assert_eq!(shell_quote("it's"), "'it'\\''s'");
}

/// Password prompts and other small dialogs without a window of their own program. They open in the middle of the monitor.
fn is_prompt(w: &Win) -> bool {
    const NAMES: [&str; 8] = ["gcr-prompter", "pinentry", "polkit", "ksecretd", "kwallet", "askpass", "lxqt-sudo", "seahorse"];
    let app = w.app_id.to_lowercase();
    if NAMES.iter().any(|n| app.contains(n)) {
        return true;
    }
    let fixed = |min: Size<i32, Logical>, max: Size<i32, Logical>| min.w > 0 && min.h > 0 && min == max;
    if let Some(x) = w.x11() {
        use smithay::xwayland::xwm::WmWindowType::{Dialog, Splash};
        return x.is_modal() || matches!(x.window_type(), Some(Dialog | Splash)) || x.min_size().zip(x.max_size()).is_some_and(|(a, b)| fixed(a, b));
    }
    w.surface().is_some_and(|s| {
        with_states(&s, |st| {
            let mut g = st.cached_state.get::<smithay::wayland::shell::xdg::SurfaceCachedState>();
            let c = g.current();
            fixed(c.min_size, c.max_size)
        })
    })
}
