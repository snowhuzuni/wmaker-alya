//! Screen locker for Window Maker Alya. Works with every compositor that offers ext-session-lock.
mod pam;
mod watch;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wings::cover::{set_locale, wipe, Cover};
use wings::{App, Event, Id, Image, Keysym, Ui};
use wmcommon::image::BLACK;
use wmcommon::look::{title, Look, TitleSpec};
use wmcommon::palette::{self, colors};
use wmcommon::prefs::{load_pixmap, Prefs};
use wmcommon::texture::{bevel, Relief};
use wmcommon::{led, tr};

#[derive(PartialEq, Clone, Copy)]
enum Status {
    Idle,
    Checking,
    Wrong(Instant),
}

struct Lock {
    prefs: Prefs,
    look: Look,
    cover: Cover,
    user: (String, String),
    service: &'static str,
    pass: Vec<u8>,
    status: Status,
    /// an empty password was already refused
    empty_tried: bool,
    caps: bool,
    result: Arc<Mutex<Option<bool>>>,
    notify: bool,
    clock: led::Time,
}

impl Lock {
    fn submit(&mut self, ui: &Ui) {
        if self.status == Status::Checking || (self.pass.is_empty() && self.empty_tried) {
            return;
        }
        // Each failure counts towards the lockout of the account, so an empty one is tried only once.
        self.empty_tried |= self.pass.is_empty();
        self.status = Status::Checking;
        let (p, u, s, r, w) = (std::mem::take(&mut self.pass), self.user.0.clone(), self.service, self.result.clone(), ui.waker());
        std::thread::spawn(move || {
            let ok = pam::check(s, &u, p);
            *r.lock().unwrap() = Some(ok);
            w.wake();
        });
    }
    fn clear(&mut self) {
        wipe(&mut self.pass);
        self.pass.clear();
    }

    fn panel(&self) -> Image {
        let (f, w, h) = (&self.look.font, 400, 256);
        let th = wmcommon::look::menu_title_height(&self.look);
        let c = colors();
        let mut o = Image::new(w, h, c.back);
        bevel(&mut o, Relief::Raised);
        let t = TitleSpec {
            tex: &self.look.title_back,
            font: &self.look.title_font,
            color: self.look.title_color,
            text: tr("Bildschirm gesperrt", "Screen locked"),
            left: None,
            right: None,
        };
        o.copy(&title(w - 2, th, &t), 0, 0, w - 2, th, 1, 1);
        let logo = load_pixmap("GNUstep.xpm").unwrap_or_else(|| Image::new(1, 1, 0));
        Cover::tile(&mut o, &self.prefs, 14, th + 16, &logo);
        led::clock(&mut o, 14, h - 76, w - 28, 64, &self.clock, &self.cover.tiny);
        self.cover.big.draw(&mut o, 92, th + 16, &self.cover.big.shrink(&self.user.1, w - 110), c.ink);
        f.draw(&mut o, 92, th + 50, tr("Passwort:", "Password:"), c.ink);
        let mut e = Image::new(w - 112, f.height + 10, c.field);
        bevel(&mut e, Relief::Sunken);
        let n = String::from_utf8_lossy(&self.pass).chars().count() as i32;
        let fit = (e.w - 16) / 10;
        for i in 0..n.min(fit) {
            // A round bullet of 6 units
            for (y, (x, l)) in [(1, 4), (0, 6), (0, 6), (0, 6), (0, 6), (1, 4)].into_iter().enumerate() {
                e.fill(6 + i * 10 + x, (e.h - 6) / 2 + y as i32, l, 1, c.field_ink);
            }
        }
        if self.status != Status::Checking {
            e.fill(6 + n.min(fit) * 10, 4, 1, e.h - 8, c.field_ink);
        }
        o.copy(&e, 0, 0, e.w, e.h, 92, th + 54 + f.height);
        let msg = match self.status {
            Status::Checking => tr("Wird geprüft…", "Checking…"),
            Status::Wrong(_) => tr("Falsches Passwort", "Wrong password"),
            Status::Idle if self.caps => tr("Feststelltaste ist an", "Caps Lock is on"),
            Status::Idle => "",
        };
        f.draw(&mut o, 92, th + 72 + 2 * f.height, msg, if matches!(self.status, Status::Wrong(_)) { c.warn } else { c.ink });
        o.rect(0, 0, w, h, BLACK);
        o
    }
}

impl App for Lock {
    fn start(&mut self, ui: &mut Ui) {
        if let Err(e) = ui.lock() {
            eprintln!("wmlock: {e}");
            std::process::exit(1);
        }
        self.caps = ui.mods().caps_lock;
    }

    fn event(&mut self, ui: &mut Ui, e: Event) {
        match e {
            Event::Locked if self.notify => {
                use std::io::Write;
                println!("locked");
                let _ = std::io::stdout().flush();
            }
            // Another locker is active, or the compositor is gone.
            Event::LockFinished => ui.quit(),
            Event::Mods(m) => self.caps = m.caps_lock,
            Event::Key { sym, text, mods } => {
                if self.status == Status::Checking {
                    return;
                }
                if matches!(self.status, Status::Wrong(_)) && !sym.is_modifier_key() {
                    self.status = Status::Idle;
                }
                match sym {
                    Keysym::Return | Keysym::KP_Enter => self.submit(ui),
                    Keysym::Escape => self.clear(),
                    Keysym::u | Keysym::U if mods.ctrl => self.clear(),
                    Keysym::BackSpace => {
                        // One character, which may be several bytes.
                        while let Some(b) = self.pass.pop() {
                            if b & 0xc0 != 0x80 {
                                break;
                            }
                        }
                    }
                    _ => {
                        if let Some(t) = text.filter(|t| !t.chars().any(char::is_control) && self.pass.len() < 512) {
                            // Grown in one go, so no copies of the secret stay behind.
                            self.pass.reserve(512usize.saturating_sub(self.pass.len()) + t.len());
                            self.pass.extend_from_slice(t.as_bytes());
                        }
                    }
                }
            }
            _ => {}
        }
        ui.redraw_all();
    }

    fn draw(&mut self, _: Id, o: &mut Image) {
        let p = self.panel();
        self.cover.draw(o, &self.prefs, &p);
    }

    fn tick(&mut self, ui: &mut Ui) -> Duration {
        if let Some(ok) = self.result.lock().unwrap().take() {
            if ok {
                ui.unlock();
                ui.quit();
                return Duration::ZERO;
            }
            self.status = Status::Wrong(Instant::now());
        }
        if matches!(self.status, Status::Wrong(t) if t.elapsed() > Duration::from_secs(4)) {
            self.status = Status::Idle;
        }
        self.clock = led::Time::now();
        ui.redraw_all();
        Duration::from_secs(1)
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    set_locale();
    let mut notify = false;
    match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["--notify"] => notify = true,
        ["--watch"] => {
            if let Err(e) = watch::run() {
                eprintln!("wmlock: no lock before sleeping: {e}");
                std::process::exit(1);
            }
            return;
        }
        _ => {
            println!("wmlock            lock the screen\nwmlock --notify   the same, writes \"locked\" when done\nwmlock --watch    lock before the computer sleeps and on \"loginctl lock-session\"");
            return;
        }
    }
    let fail = |m: &str| -> ! {
        eprintln!("wmlock: {m}");
        std::process::exit(1)
    };
    // Better not to lock at all than never to open again.
    let Some(service) = pam::service() else { fail("no PAM service found in /etc/pam.d, the screen could never be unlocked") };
    let Some(user) = pam::user() else { fail("the user has no name") };
    let prefs = Prefs::load();
    let look = Look::new(&prefs);
    palette::follow(&prefs);
    let mut l = Lock {
        look,
        cover: Cover::new(&prefs),
        prefs,
        user,
        service,
        pass: vec![],
        status: Status::Idle,
        empty_tried: false,
        caps: false,
        result: Arc::default(),
        notify,
        clock: led::Time::now(),
    };
    wings::main("wmlock", &mut l);
}
