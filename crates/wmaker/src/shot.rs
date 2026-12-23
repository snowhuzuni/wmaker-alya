//! Pictures of the screen: an area, a window or a whole monitor. The window that shows them afterwards is a program
//! of its own, wmshot; it asks for new pictures and for the clipboard over D-Bus.
use crate::clip::Clip;
use crate::render::Cursor;
use crate::state::{tr, Rect, State};
use crate::wallpaper::{Loader, Msg};
use smithay::reexports::calloop::channel::Sender;
use smithay::input::keyboard::Keysym;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The user is choosing what to take.
pub struct Shot {
    /// where the button went down
    from: Option<(i32, i32)>,
    /// with the pointer in it, and shown in a window afterwards
    pointer: bool,
    open: bool,
}

/// A picture wmshot has asked for
pub struct Plan {
    at: Instant,
    mode: String,
    pointer: bool,
}

struct Server(Mutex<Sender<Msg>>);

impl Server {
    fn send(&self, f: impl FnOnce(&mut State) + Send + 'static) {
        let _ = self.0.lock().unwrap().send(Msg::Do(Box::new(f)));
    }
}

/// Old programs in the tray want to know where they were clicked.
struct Where(Mutex<Sender<Msg>>);

#[zbus::interface(name = "org.windowmaker.Alya.Pointer")]
impl Where {
    /// Position of the pointer as X11 programs count it
    fn get(&self) -> zbus::fdo::Result<(i32, i32)> {
        let (tx, rx) = std::sync::mpsc::channel();
        let f = move |s: &mut State| {
            let _ = tx.send(((s.ptr.x * s.x_scale) as i32, (s.ptr.y * s.x_scale) as i32));
        };
        if let Ok(q) = self.0.lock() {
            let _ = q.send(Msg::Do(Box::new(f)));
        }
        rx.recv_timeout(Duration::from_secs(1)).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }
}

#[zbus::interface(name = "org.windowmaker.Alya.Shot")]
impl Server {
    /// mode: pick, monitor, all or window; delay in seconds
    fn take(&self, mode: String, delay: u32, pointer: bool) -> zbus::fdo::Result<()> {
        if !["pick", "monitor", "all", "window"].contains(&mode.as_str()) {
            return Err(zbus::fdo::Error::InvalidArgs(mode));
        }
        // Even without a delay the window that asked needs a moment to disappear.
        let at = Instant::now() + Duration::from_secs(delay.min(60).into()).max(Duration::from_millis(350));
        self.send(move |s| {
            if !s.locked() && s.greeter.is_none() {
                s.shot_plan = Some(Plan { at, mode, pointer });
            }
        });
        Ok(())
    }
    /// Puts a PNG picture into the clipboard, where it stays when the program ends.
    fn copy(&self, png: Vec<u8>) -> zbus::fdo::Result<()> {
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(zbus::fdo::Error::InvalidArgs("not a PNG picture".into()));
        }
        self.send(move |s| s.offer(Arc::new(Clip::png(png))));
        Ok(())
    }
}

/// Offers the service on the session bus as long as this process runs.
pub fn serve(l: &Loader) {
    let (tx, tx2) = (l.sender(), l.sender());
    std::thread::spawn(move || {
        let run = || {
            zbus::blocking::connection::Builder::session()?
                .serve_at("/org/windowmaker/Alya/Shot", Server(Mutex::new(tx)))?
                .serve_at("/org/windowmaker/Alya/Pointer", Where(Mutex::new(tx2)))?
                .name("org.windowmaker.Alya")?
                .build()
        };
        match run() {
            // It answers from threads of its own.
            Ok(c) => std::mem::forget(c),
            Err(e) => eprintln!("wmaker: screenshots over D-Bus: {e}"),
        }
    });
}

impl State {
    /// Starts Lucyna Shot, which is installed on its own. The session does not always look into ~/.local/bin.
    pub fn lucyna_shot(&mut self, film: bool) {
        let home = wmcommon::desktop::home().join(".local/bin");
        let path = std::env::var_os("PATH").unwrap_or_default();
        let p = std::env::split_paths(&path).chain([home]).map(|d| d.join("lucyna-shot")).find(|p| p.is_file());
        match p {
            Some(p) => self.spawn(&format!("exec {} {}", crate::state::shell_quote(&p.to_string_lossy()), if film { "-R region" } else { "-r" })),
            None => {
                self.osd = Some((tr("Lucyna Shot ist nicht installiert", "Lucyna Shot is not installed").into(), Instant::now() + Duration::from_millis(1800)));
                self.dirty = true;
            }
        }
    }

    /// Once the time has come; counts down until then.
    pub fn shot_tick(&mut self, now: Instant) {
        let Some(p) = &self.shot_plan else { return };
        let left = p.at.saturating_duration_since(now);
        if !left.is_zero() {
            let t = (left.as_millis() as u64).div_ceil(1000).to_string();
            if left > Duration::from_millis(400) && self.osd.as_ref().is_none_or(|o| o.0 != t) {
                (self.osd, self.at, self.dirty) = (Some((t, now + Duration::from_millis(1100))), self.here(), true);
            }
            return;
        }
        let Some(p) = self.shot_plan.take().filter(|_| !self.locked() && self.saver.is_none()) else { return };
        match p.mode.as_str() {
            "pick" => {
                self.osd = None;
                self.start_shot(p.pointer, true);
            }
            "all" => self.screenshot(None, p.pointer, true),
            m => {
                let w = self.focused.filter(|_| m == "window").and_then(|f| self.win(f)).map(|w| self.frame(w));
                self.screenshot(Some(w.unwrap_or_else(|| self.here())), p.pointer, true);
            }
        }
    }

    pub fn start_shot(&mut self, pointer: bool, open: bool) {
        self.at = self.here();
        (self.shot, self.drag, self.switcher) = (Some(Shot { from: None, pointer, open }), None, None);
        self.dirty = true;
    }

    /// What would be taken now: the area pulled open, the window under the pointer, or the monitor.
    pub fn shot_rect(&self) -> Option<Rect> {
        let s = self.shot.as_ref()?;
        let (x, y) = (self.ptr.x as i32, self.ptr.y as i32);
        if let Some((fx, fy)) = s.from.filter(|f| (f.0 - x).abs() > 4 || (f.1 - y).abs() > 4) {
            return Some(Rect::new(fx.min(x), fy.min(y), (fx - x).abs() + 1, (fy - y).abs() + 1));
        }
        let win = self.wins.iter().rev().filter(|w| self.visible(w)).map(|w| self.frame(w)).find(|f| f.has(x, y));
        Some(win.unwrap_or_else(|| self.here()))
    }

    pub fn shot_button(&mut self, left: bool, down: bool) {
        let Some(s) = &mut self.shot else { return };
        match (left, down, s.from) {
            (true, true, _) => s.from = Some((self.ptr.x as i32, self.ptr.y as i32)),
            (true, false, Some(_)) => self.take_shot(self.shot_rect()),
            (false, true, _) => self.shot = None,
            _ => {}
        }
    }

    pub fn shot_key(&mut self, k: Keysym) {
        self.dirty = true;
        match k {
            Keysym::Escape => self.shot = None,
            Keysym::Return | Keysym::KP_Enter | Keysym::Print => self.take_shot(Some(self.here())),
            _ => {}
        }
    }

    fn take_shot(&mut self, r: Option<Rect>) {
        if let Some(s) = self.shot.take() {
            self.screenshot(r, s.pointer, s.open);
        }
    }

    /// Saves a picture and puts it into the clipboard. None takes all monitors. With `open` a window shows it.
    pub fn screenshot(&mut self, part: Option<Rect>, pointer: bool, open: bool) {
        self.dirty = true;
        // The message about the last picture does not belong into this one.
        (self.osd, self.level) = (None, None);
        let img = match self.capture(if pointer { Cursor::All } else { Cursor::None }) {
            Ok(i) => match part {
                // Windows may stick out of the screen.
                Some(r) => {
                    let (x, y) = (r.x.max(0), r.y.max(0));
                    i.crop(x, y, (r.x + r.w).min(i.w) - x, (r.y + r.h).min(i.h) - y)
                }
                None => i,
            },
            Err(e) => return eprintln!("wmaker: screenshot: {e}"),
        };
        let name = {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as libc::time_t;
            // SAFETY: localtime_r only writes the struct it is given.
            let tm = unsafe {
                let mut tm: libc::tm = std::mem::zeroed();
                libc::localtime_r(&t, &mut tm);
                tm
            };
            format!("screenshot_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
        };
        let dir = wmcommon::desktop::shots();
        let tx = self.loader.sender();
        std::thread::spawn(move || {
            // Two within the same second must not overwrite each other.
            let file = (0..).map(|n| dir.join(if n == 0 { format!("{name}.png") } else { format!("{name}_{n}.png") })).find(|f| !f.exists()).expect("endless");
            let r =
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| img.save_png(&file)).and_then(|_| std::fs::read(&file).map_err(|e| e.to_string()));
            let _ = tx.send(Msg::Do(Box::new(move |s| {
                let t = match r {
                    Ok(b) => {
                        s.offer(Arc::new(Clip::png(b)));
                        if open {
                            let f = crate::state::shell_quote(&file.to_string_lossy());
                            return s.spawn(&format!("exec {} --new {f}", crate::menu::own("wmshot")));
                        }
                        tr("Bildschirmfoto gespeichert", "Screenshot saved")
                    }
                    Err(e) => {
                        eprintln!("wmaker: screenshot: {}: {e}", file.display());
                        tr("Bildschirmfoto nicht gespeichert", "Screenshot not saved")
                    }
                };
                s.osd = Some((t.into(), Instant::now() + Duration::from_millis(900)));
                s.dirty = true;
            })));
        });
    }
}
