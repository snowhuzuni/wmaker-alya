//! Wayland replacement for libdockapp.
//!
//! A dockapp is an ordinary xdg_toplevel whose app id starts with [`APP_ID_PREFIX`]. Window Maker
//! Alya recognises the prefix and puts the surface into a dock tile; other compositors just show a
//! small window.
pub mod date;
mod menu;
#[cfg(feature = "notify")]
pub mod notify;
pub mod paint;
mod settings;
pub use menu::{Item, Menus};
pub use settings::{gigabytes, Settings, MOTION};
use std::time::{Duration, Instant};
pub use wings::Waker;
pub use wings::Keysym;
use wings::{Id, Ui};
pub use wmcommon::{self, Image};

pub const APP_ID_PREFIX: &str = "dockapp.";
pub const SIZE: i32 = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// X button numbers: 1 left, 2 middle, 3 right
    Press(u32, i32, i32),
    Release(u32, i32, i32),
    Motion(i32, i32),
    /// +1 is down, -1 is up
    Wheel(i32, i32, i32),
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaneEvent {
    Press(u32, i32, i32),
    /// +1 is down, -1 is up
    Wheel(i32),
    Key(Keysym),
}

pub trait App {
    /// Called when due. Draws into `out` and returns the time until the next call.
    fn tick(&mut self, out: &mut Image) -> Duration;
    /// While this is false there is no tile. Asked after every `tick`.
    fn visible(&self) -> bool {
        true
    }
    /// Handles input. Return true to have `tick` called right away.
    fn event(&mut self, _ev: Event) -> bool {
        false
    }
    /// Does this spot need the left button at once and while it is held, such as a slider? Everywhere else the dockapp can be
    /// dragged to another place in the dock, and a click arrives when the button is let go.
    fn grip(&self, _x: i32, _y: i32) -> bool {
        false
    }
    /// Other threads use the waker to have `tick` called.
    fn start(&mut self, _w: Waker) {}
    /// A menu to open now: title and entries. Asked after every `tick`.
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        None
    }
    /// An entry was chosen, or None: the menu closed without.
    fn chosen(&mut self, _id: Option<i32>) {}
    /// The size of a picture to unfold beside the tile now. Asked after every `tick`. A click elsewhere folds it.
    fn pane(&mut self) -> Option<(i32, i32)> {
        None
    }
    fn pane_draw(&mut self, _out: &mut Image) {}
    /// Input for that picture. Return false to fold it.
    fn pane_event(&mut self, _ev: PaneEvent) -> bool {
        true
    }
}

impl<A: App> Shell<'_, A> {
    fn show(&mut self, ui: &mut Ui) {
        match (self.app.visible(), self.win) {
            (true, 0) => match ui.window(self.name, &format!("{APP_ID_PREFIX}{}", self.name), SIZE, SIZE) {
                Ok(w) => self.win = w,
                Err(e) => {
                    eprintln!("{}: {e}", self.name);
                    ui.quit();
                }
            },
            (false, w) if w != 0 => {
                self.menus.close(ui, 0);
                self.fold(ui);
                ui.close(w);
                self.win = 0;
            }
            _ => {}
        }
    }
    fn fold(&mut self, ui: &mut Ui) {
        if self.pane != 0 {
            ui.close(self.pane);
            self.pane = 0;
        }
    }
    /// Returns true if the event belonged to the unfolded picture.
    fn pane_event(&mut self, ui: &mut Ui, e: &wings::Event) -> bool {
        use wings::Event as W;
        let p = self.pane;
        let e = match e {
            _ if p == 0 => return false,
            W::Closed(i) if *i == p => {
                self.fold(ui);
                self.folded = Some(Instant::now());
                return true;
            }
            W::Press(i, b, x, y) if *i == p => PaneEvent::Press(*b, *x, *y),
            W::Wheel(i, d, ..) if *i == p => PaneEvent::Wheel(*d),
            W::Key { sym, .. } => PaneEvent::Key(*sym),
            W::Press(i, ..) if *i == self.win => {
                // A click on the tile itself folds it, too.
                self.fold(ui);
                self.folded = Some(Instant::now());
                return false;
            }
            W::Release(i, ..) | W::Motion(i, ..) | W::Leave(i) => return *i == p,
            _ => return false,
        };
        if self.app.pane_event(e) {
            ui.redraw(p);
        } else {
            self.fold(ui);
        }
        true
    }
}

struct Shell<'a, A: App> {
    /// 0 while there is none
    name: &'a str,
    app: A,
    win: Id,
    img: Image,
    due: Instant,
    menus: Menus,
    /// where the last click was
    at: (i32, i32),
    /// the left button went down here and may become a click or a drag
    held: Option<(i32, i32)>,
    /// the unfolded picture, 0 while there is none
    pane: Id,
    /// when a click folded it
    folded: Option<Instant>,
}

impl<A: App> wings::App for Shell<'_, A> {
    fn start(&mut self, ui: &mut Ui) {
        self.show(ui);
        self.app.start(ui.waker());
    }
    fn event(&mut self, ui: &mut Ui, e: wings::Event) {
        use wings::Event as W;
        if let Some(c) = self.menus.event(ui, &e) {
            self.app.chosen(c);
            return ui.waker().wake();
        }
        if self.pane_event(ui, &e) {
            return;
        }
        let w = self.win;
        // The click that folded the picture may arrive here as well. It must not unfold it again.
        if let (wings::Event::Press(i, 1, ..), Some(t)) = (&e, self.folded.take()) {
            if *i == w && t.elapsed() < Duration::from_millis(150) {
                return;
            }
        }
        let e = match e {
            W::Press(i, b, x, y) if i == w => {
                self.at = (x, y);
                Event::Press(b, x, y)
            }
            W::Release(i, b, x, y) if i == w => Event::Release(b, x, y),
            W::Motion(i, x, y) if i == w => Event::Motion(x, y),
            W::Wheel(i, d, x, y) if i == w => Event::Wheel(d, x, y),
            W::Leave(i) if i == w => Event::Leave,
            W::Closed(i) if i == w => return ui.quit(),
            _ => return,
        };
        match (e, self.held) {
            (Event::Press(1, x, y), _) if !self.app.grip(x, y) => {
                self.held = Some((x, y));
                return;
            }
            (Event::Motion(x, y), Some((hx, hy))) => {
                if (x - hx).abs() + (y - hy).abs() > 6 {
                    self.held = None;
                    ui.drag(w);
                }
                return;
            }
            (Event::Leave, _) => self.held = None,
            (Event::Release(1, ..), Some((x, y))) => {
                self.held = None;
                if self.app.event(Event::Press(1, x, y)) {
                    ui.waker().wake();
                }
            }
            _ => {}
        }
        if self.app.event(e) {
            ui.waker().wake();
        }
    }
    fn draw(&mut self, id: Id, o: &mut Image) {
        if id == self.win {
            o.draw(&self.img, 0, 0);
        } else if id == self.pane {
            self.app.pane_draw(o);
        } else {
            self.menus.draw(id, o);
        }
    }
    fn tick(&mut self, ui: &mut Ui) -> Duration {
        self.due = Instant::now() + self.app.tick(&mut self.img);
        self.show(ui);
        ui.redraw(self.win);
        // Never both at once: the protocol ends a program whose popup does not belong to the topmost one.
        if let Some((t, items)) = self.app.menu() {
            self.fold(ui);
            if !self.menus.open(ui, self.win, self.at, t, items) {
                self.app.chosen(None);
            }
        }
        ui.redraw(self.pane);
        if let Some((w, h)) = self.app.pane() {
            self.menus.close(ui, 0);
            self.fold(ui);
            match ui.popup(self.win, (0, 0, SIZE, SIZE), true, w, h, true) {
                Ok(p) => self.pane = p,
                Err(e) => eprintln!("{}: {e}", self.name),
            }
        }
        self.due.saturating_duration_since(Instant::now())
    }
}

/// Runs a dockapp until its window is closed or the compositor goes away. Reports errors and sets the exit code.
pub fn main(name: &str, app: impl App) {
    let img = Image::new(SIZE, SIZE, 0);
    wings::main(name, &mut Shell { name, app, win: 0, img, due: Instant::now(), menus: Menus::default(), at: (0, 0), held: None, pane: 0, folded: None });
}

/// A larger window that belongs to a dockapp: the same program once more, with other arguments.
#[derive(Clone, Default)]
pub struct Window(std::sync::Arc<std::sync::Mutex<Option<std::process::Child>>>);

impl Window {
    /// Forgets a window the user has closed.
    pub fn reap(&self) {
        let mut w = self.0.lock().unwrap();
        if w.as_mut().is_some_and(|c| !matches!(c.try_wait(), Ok(None))) {
            *w = None;
        }
    }
    pub fn is_open(&self) -> bool {
        self.reap();
        self.0.lock().unwrap().is_some()
    }
    fn end(&self) -> bool {
        self.reap();
        self.0.lock().unwrap().take().map(|mut c| (c.kill(), c.wait())).is_some()
    }
    /// Opens it, or again if it is open: that brings it to the front.
    pub fn open(&self, args: &[&str]) {
        self.end();
        match std::env::current_exe().and_then(|me| std::process::Command::new(me).args(args).spawn()) {
            Ok(c) => *self.0.lock().unwrap() = Some(c),
            Err(e) => eprintln!("dockapp: {e}"),
        }
    }
    /// A second click closes it.
    pub fn toggle(&self, args: &[&str]) {
        if !self.end() {
            self.open(args);
        }
    }
}

/// Starts a shell command without waiting for it.
pub fn spawn(cmd: &str) -> bool {
    match std::process::Command::new("sh").arg("-c").arg(cmd).spawn() {
        Ok(mut c) => {
            std::thread::spawn(move || c.wait());
            true
        }
        Err(e) => {
            eprintln!("{cmd}: {e}");
            false
        }
    }
}

/// Minimal option parser: `flags` take no value, `opts` take one. Prints usage on -h or errors.
pub fn args(usage: &str, flags: &[&str], opts: &[&str]) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if flags.contains(&a.as_str()) {
            out.push((a, String::new()));
        } else if opts.contains(&a.as_str()) {
            match it.next() {
                Some(v) => out.push((a, v)),
                None => {
                    eprintln!("{a}: value missing\n{usage}");
                    std::process::exit(2);
                }
            }
        } else if a == "-h" || a == "--help" {
            println!("{usage}");
            std::process::exit(0);
        } else {
            eprintln!("{a}: unknown option\n{usage}");
            std::process::exit(2);
        }
    }
    out
}
