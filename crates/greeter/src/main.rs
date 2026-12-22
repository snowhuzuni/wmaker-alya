//! Login screen for greetd in Window Maker's look. Runs inside "wmaker-alya --greeter".
//! Each user sees the wallpaper and the colours of his or her own desktop, see crates/wmaker/src/greeter.rs.
mod greetd;
mod system;

use greetd::{Ask, Reply};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use system::{Memory, Session, User};
use wings::cover::{set_locale, wipe, Cover};
use wings::widgets::{inside, Kind, Widget};
use wings::{App, Event, Id, Image, Keysym, Ui};
use wmcommon::image::{BLACK, WHITE};
use wmcommon::look::{self, title, Look, MenuRow, TitleSpec};
use wmcommon::palette::{self, colors};
use wmcommon::prefs::{load_pixmap, set_root, Prefs};
use wmcommon::texture::{bevel, Relief};
use wmcommon::{led, text::Font, tr};

const W: i32 = 460;
const H: i32 = 350;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    None,
    Users,
    Name,
    Entry,
    Sessions,
    Login,
    Suspend,
    Reboot,
    Off,
}
/// in the order of the Tab key
const ORDER: [Act; 7] = [Act::Users, Act::Name, Act::Entry, Act::Sessions, Act::Login, Act::Suspend, Act::Reboot];

#[derive(Debug, PartialEq)]
enum Stage {
    Idle,
    /// greetd works on it
    Busy,
    /// PAM asks for something; secret or not
    Asked(bool),
    Starting,
}

struct Menu {
    of: Act,
    rows: Vec<String>,
    cur: usize,
    hot: Option<usize>,
    /// first visible row
    off: usize,
}
const MENU_ROWS: usize = 12;

struct Greeter {
    prefs: Prefs,
    look: Look,
    font: Font,
    bold: Font,
    cover: Cover,
    host: String,
    users: Vec<User>,
    /// index; behind the last one: the name is typed
    user: usize,
    name: String,
    face: Option<Image>,
    sessions: Vec<Session>,
    session: usize,
    memory: Memory,
    pass: Vec<u8>,
    /// typed before greetd asked for it
    early: Option<Vec<u8>>,
    prompt: String,
    stage: Stage,
    info: Vec<String>,
    bad: bool,
    /// message that fades
    until: Option<Instant>,
    caps: bool,
    focus: Act,
    down: Option<Act>,
    menu: Option<Menu>,
    asks: Option<mpsc::Sender<Ask>>,
    replies: Option<mpsc::Receiver<Reply>>,
    clock: led::Time,
}

impl Greeter {
    fn typed(&self) -> bool {
        self.user >= self.users.len()
    }
    fn login(&self) -> String {
        self.users.get(self.user).map_or_else(|| self.name.trim().to_string(), |u| u.name.clone())
    }

    /// Takes over the look and the last session of the chosen user.
    fn pick_user(&mut self, i: usize) {
        self.user = i;
        self.clear();
        self.info.clear();
        self.focus = if self.typed() { Act::Name } else { Act::Entry };
        self.user_changed();
    }
    fn user_changed(&mut self) {
        let n = self.login();
        if let Some(d) = system::look(&n) {
            set_root(d);
            self.prefs = Prefs::load();
            self.look = Look::new(&self.prefs);
            palette::follow(&self.prefs);
            self.cover = Cover::new(&self.prefs);
            (self.font, self.bold) = (self.prefs.dialog_font(false), self.prefs.dialog_font(true));
        }
        let icon = [system::base().join("looks").join(&n).join("face"), std::path::Path::new("/var/lib/AccountsService/icons").join(&n)];
        self.face = icon.iter().filter(|p| !n.is_empty() && !n.contains('/') && p.is_file()).find_map(|p| Image::load(p, 48)).map(|i| i.fit(48));
        if let Some(i) = self.memory.session(&n).and_then(|s| self.sessions.iter().position(|x| x.id == s)) {
            self.session = i;
        }
    }

    fn clear(&mut self) {
        wipe(&mut self.pass);
        self.pass.clear();
        if let Some(mut e) = self.early.take() {
            wipe(&mut e);
        }
    }
    fn ask(&mut self, a: Ask) {
        if let Some(s) = &self.asks {
            let _ = s.send(a);
        }
    }
    fn say(&mut self, t: impl Into<String>, bad: bool) {
        self.info = vec![t.into()];
        self.bad = bad;
        self.until = Some(Instant::now() + Duration::from_secs(8));
    }

    fn submit(&mut self) {
        let typed = std::mem::take(&mut self.pass);
        match self.stage {
            Stage::Idle if self.sessions.is_empty() => self.say(tr("Keine Sitzung installiert", "No session is installed"), true),
            Stage::Idle if self.login().is_empty() => self.focus = Act::Name,
            Stage::Idle => {
                self.info.clear();
                self.early = Some(typed);
                self.stage = Stage::Busy;
                let u = self.login();
                self.ask(Ask::Login(u));
            }
            Stage::Asked(_) => {
                self.info.clear();
                self.stage = Stage::Busy;
                self.ask(Ask::Answer(typed));
            }
            _ => self.pass = typed,
        }
    }

    fn reply(&mut self, ui: &mut Ui, r: Reply) {
        match r {
            Reply::Prompt(secret, text) => {
                // The password was typed already; any further question is shown.
                match self.early.take() {
                    Some(p) if secret => self.ask(Ask::Answer(p)),
                    _ => {
                        self.prompt = text;
                        self.stage = Stage::Asked(secret);
                        self.focus = Act::Entry;
                    }
                }
            }
            Reply::Info(t) => {
                self.info.push(t);
                self.bad = false;
                self.until = None;
            }
            Reply::Failed(wrong, why) => {
                self.clear();
                self.stage = Stage::Idle;
                self.prompt.clear();
                self.focus = Act::Entry;
                // PAM may have said more, for example that the account is blocked for a while.
                let more = std::mem::take(&mut self.info).join(" ");
                let t = match (wrong, more.is_empty()) {
                    (_, false) => more,
                    (true, _) => tr("Anmeldung fehlgeschlagen. Passwort falsch?", "Login failed. Wrong password?").into(),
                    _ => why,
                };
                self.say(t, true);
            }
            Reply::Ready => {
                let (u, s) = (self.login(), self.sessions[self.session].clone());
                self.memory.save(&u, &s.id);
                self.stage = Stage::Starting;
                self.ask(Ask::Start(s.cmd, s.env));
            }
            Reply::Started => {
                ui.unlock();
                ui.quit();
            }
        }
    }

    fn open_menu(&mut self, of: Act) {
        if self.stage != Stage::Idle {
            return;
        }
        let (rows, cur) = if of == Act::Users {
            let mut v: Vec<String> = self.users.iter().map(|u| if u.full == u.name { u.name.clone() } else { format!("{} ({})", u.full, u.name) }).collect();
            v.push(tr("Anderer Name…", "Another name…").into());
            (v, self.user)
        } else {
            (self.sessions.iter().map(|s| s.name.clone()).collect(), self.session)
        };
        self.focus = of;
        if !rows.is_empty() {
            let off = cur.saturating_sub(MENU_ROWS / 2).min(rows.len().saturating_sub(MENU_ROWS));
            self.menu = Some(Menu { of, hot: Some(cur), cur, off, rows });
        }
    }
    fn choose(&mut self, row: Option<usize>) {
        let Some(m) = self.menu.take() else { return };
        match (m.of, row) {
            (Act::Users, Some(r)) => self.pick_user(r),
            (_, Some(r)) => {
                self.session = r;
                self.focus = Act::Entry;
            }
            _ => {}
        }
    }

    fn act(&mut self, a: Act) {
        match a {
            Act::None => {}
            Act::Users | Act::Sessions => self.open_menu(a),
            Act::Name | Act::Entry => self.focus = a,
            Act::Login => self.submit(),
            Act::Suspend | Act::Reboot | Act::Off => {
                let verb = match a {
                    Act::Suspend => "suspend",
                    Act::Reboot => "reboot",
                    _ => "poweroff",
                };
                // systemd has the one, elogind the other.
                let tool = if std::path::Path::new("/run/systemd/system").exists() { "systemctl" } else { "loginctl" };
                match std::process::Command::new(tool).arg(verb).stdin(std::process::Stdio::null()).output() {
                    Ok(o) if o.status.success() => {}
                    Ok(o) => self.say(String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or(tr("Nicht erlaubt", "Not allowed")), true),
                    Err(e) => self.say(format!("{tool}: {e}"), true),
                }
            }
        }
    }

    fn widgets(&self) -> Vec<Widget<Act>> {
        let f = &self.font;
        let (x, w) = (158, W - 178);
        let idle = self.stage == Stage::Idle;
        let mut v = vec![];
        let mut add = |r, kind, act, on| v.push(Widget { r, kind, act, on });
        let label = |t: &str| Kind::Label(t.to_string());
        let y = look::menu_title_height(&self.look) + 92;
        add((90, y, 64, 26), label(tr("Benutzer:", "User:")), Act::None, true);
        if self.typed() {
            add((x, y, w - 30, 26), Kind::Entry(self.name.clone(), self.focus == Act::Name), Act::Name, idle);
            add((x + w - 28, y, 28, 26), Kind::Pop(String::new()), Act::Users, idle);
        } else {
            add((x, y, w, 26), Kind::Pop(self.users[self.user].full.clone()), Act::Users, idle);
        }
        let secret = !matches!(self.stage, Stage::Asked(false));
        // Long questions of PAM need a line of their own.
        let asked = matches!(self.stage, Stage::Asked(_)) && !self.prompt.is_empty() && !self.prompt.to_lowercase().starts_with("pass");
        add((90, y + 36, 64, 26), label(if asked { tr("Antwort:", "Answer:") } else { tr("Passwort:", "Password:") }), Act::None, true);
        let n = String::from_utf8_lossy(&self.pass).into_owned();
        let shown = if secret { "•".repeat(n.chars().count()) } else { n };
        add(
            (x, y + 36, w, 26),
            Kind::Entry(shown, self.focus == Act::Entry && matches!(self.stage, Stage::Idle | Stage::Asked(_))),
            Act::Entry,
            !matches!(self.stage, Stage::Busy | Stage::Starting),
        );
        let note = match self.stage {
            Stage::Starting => tr("Sitzung startet…", "Starting the session…").to_string(),
            Stage::Busy if self.info.is_empty() => tr("Wird geprüft…", "Checking…").into(),
            _ if asked => self.prompt.clone(),
            _ if !self.info.is_empty() => self.info.join(" "),
            _ if self.caps => tr("Feststelltaste ist an", "Caps Lock is on").into(),
            _ => String::new(),
        };
        add((x, y + 70, w, 2 * f.height), Kind::Note(note), Act::None, true);
        let y = y + 76 + 2 * f.height;
        add((90, y, 64, 26), label(tr("Sitzung:", "Session:")), Act::None, true);
        add((x, y, w, 26), Kind::Pop(self.sessions.get(self.session).map_or("–".into(), |s| s.name.clone())), Act::Sessions, idle);
        let y = H - 40;
        add((W - 130, y, 112, 26), Kind::Button(tr("Anmelden", "Log in").into()), Act::Login, !matches!(self.stage, Stage::Busy | Stage::Starting));
        let w3 = 94;
        for (i, (t, a)) in
            [(tr("Ruhezustand", "Suspend"), Act::Suspend), (tr("Neustart", "Restart"), Act::Reboot), (tr("Ausschalten", "Switch off"), Act::Off)].into_iter().enumerate()
        {
            add((18 + i as i32 * (w3 + 6), y, w3, 26), Kind::Button(t.into()), a, self.stage != Stage::Starting);
        }
        v
    }

    fn panel(&self) -> Image {
        let th = look::menu_title_height(&self.look);
        let c = colors();
        let mut o = Image::new(W, H, c.back);
        bevel(&mut o, Relief::Raised);
        let t = format!("{} {}", tr("Anmelden an", "Log in to"), self.host);
        let t = TitleSpec { tex: &self.look.title_back, font: &self.look.title_font, color: self.look.title_color, text: &t, left: None, right: None };
        o.copy(&title(W - 2, th, &t), 0, 0, W - 2, th, 1, 1);
        let logo = self.face.clone().or_else(|| load_pixmap("GNUstep.xpm")).unwrap_or_else(|| Image::new(1, 1, 0));
        Cover::tile(&mut o, &self.prefs, 14, th + 92, &logo);
        led::clock(&mut o, 14, th + 12, W - 28, 66, &self.clock, &self.cover.tiny);
        // A groove above the buttons
        o.fill(12, H - 54, W - 24, 1, c.dark);
        o.fill(12, H - 53, W - 24, 1, c.light);
        for w in self.widgets() {
            w.draw(&mut o, &self.font, &self.bold, self.down == Some(w.act) && w.act != Act::None);
            if w.act == self.focus && w.act != Act::None && !matches!(w.kind, Kind::Entry(..)) {
                o.rect(w.r.0 + 3, w.r.1 + 3, w.r.2 - 6, w.r.3 - 6, c.off);
            }
        }
        if self.bad && !self.info.is_empty() {
            o.fill(148, th + 92 + 72, 4, 2 * self.font.height - 4, c.warn);
        }
        o.rect(0, 0, W, H, BLACK);
        o
    }

    /// Place of the open menu on a monitor, and the picture of it.
    fn menu_at(&self, w: i32, h: i32) -> Option<(i32, i32, Image)> {
        let m = self.menu.as_ref()?;
        let (px, py) = Cover::place(w, h, W, H);
        let b = self.widgets().into_iter().find(|b| b.act == m.of)?.r;
        let rows: Vec<MenuRow> = m
            .rows
            .iter()
            .enumerate()
            .skip(m.off)
            .take(MENU_ROWS)
            .map(|(i, t)| MenuRow { text: t, right: "", sub: false, mark: Some(if i == m.cur { 'o' } else { ' ' }), enabled: true })
            .collect();
        let i =
            look::menu(&self.look, if m.of == Act::Users { tr("Benutzer", "User") } else { tr("Sitzung", "Session") }, &rows, m.hot.and_then(|r| r.checked_sub(m.off)));
        Some(((px + b.0).min(w - i.w).max(0), (py + b.1 + b.3).min(h - i.h).max(0), i))
    }
    fn menu_row(&self, w: i32, h: i32, x: i32, y: i32) -> Option<usize> {
        let ((mx, my, i), m) = (self.menu_at(w, h)?, self.menu.as_ref()?);
        let top = my + 1 + look::menu_title_height(&self.look);
        let r = (y >= top && inside((mx, my, i.w, i.h), x, y)).then(|| ((y - top) / look::menu_row_height(&self.look)) as usize + m.off)?;
        (r < m.rows.len()).then_some(r)
    }

    fn key(&mut self, sym: Keysym, text: Option<String>, m: wings::Modifiers) {
        if let Some(n) = &mut self.menu {
            let (len, hot) = (n.rows.len(), n.hot.unwrap_or(n.cur));
            match sym {
                Keysym::Down => n.hot = Some((hot + 1) % len),
                Keysym::Up => n.hot = Some((hot + len - 1) % len),
                Keysym::Return | Keysym::KP_Enter | Keysym::space => return self.choose(Some(hot)),
                Keysym::Escape | Keysym::Tab | Keysym::F3 => return self.choose(None),
                _ => {}
            }
            if let Some(h) = n.hot {
                n.off = n.off.clamp((h + 1).saturating_sub(MENU_ROWS), h);
            }
            return;
        }
        let back = sym == Keysym::ISO_Left_Tab || sym == Keysym::Tab && m.shift;
        match sym {
            Keysym::Tab | Keysym::ISO_Left_Tab => {
                let mut v: Vec<Act> = ORDER.to_vec();
                v.push(Act::Off);
                v.retain(|a| *a != Act::Name || self.typed());
                let i = v.iter().position(|a| *a == self.focus).unwrap_or(0);
                if self.focus == Act::Name {
                    self.user_changed();
                }
                self.focus = v[(i + if back { v.len() - 1 } else { 1 }) % v.len()];
            }
            Keysym::F2 => self.open_menu(Act::Users),
            Keysym::F3 => self.open_menu(Act::Sessions),
            Keysym::Escape => {
                self.clear();
                if matches!(self.stage, Stage::Asked(_)) {
                    self.ask(Ask::Cancel);
                    self.stage = Stage::Idle;
                }
                self.info.clear();
            }
            Keysym::Return | Keysym::KP_Enter => match self.focus {
                Act::Name => {
                    self.user_changed();
                    self.focus = Act::Entry;
                }
                Act::Entry => self.submit(),
                a => self.act(a),
            },
            Keysym::space if !matches!(self.focus, Act::Name | Act::Entry) => self.act(self.focus),
            Keysym::Down if matches!(self.focus, Act::Users | Act::Sessions) => self.open_menu(self.focus),
            _ if matches!(self.stage, Stage::Busy | Stage::Starting) => {}
            _ => {
                // Typing always reaches a field, wherever the focus is.
                let name = self.focus == Act::Name;
                if !name {
                    self.focus = Act::Entry;
                }
                match sym {
                    Keysym::BackSpace if name => drop(self.name.pop()),
                    Keysym::BackSpace => {
                        while let Some(b) = self.pass.pop() {
                            if b & 0xc0 != 0x80 {
                                break;
                            }
                        }
                    }
                    Keysym::u | Keysym::U if m.ctrl && name => self.name.clear(),
                    Keysym::u | Keysym::U if m.ctrl => self.clear(),
                    _ => {
                        let Some(t) = text.filter(|t| !t.chars().any(char::is_control)) else { return };
                        if name && self.name.len() < 64 {
                            self.name += &t;
                        } else if !name && self.pass.len() < 512 {
                            // Grown in one go, so no copies of the secret stay behind.
                            self.pass.reserve(512usize.saturating_sub(self.pass.len()) + t.len());
                            self.pass.extend_from_slice(t.as_bytes());
                        }
                    }
                }
            }
        }
    }
}

impl App for Greeter {
    fn start(&mut self, ui: &mut Ui) {
        if let Err(e) = ui.lock() {
            eprintln!("alya-wmaker-greetd: {e}");
            std::process::exit(1);
        }
        self.caps = ui.mods().caps_lock;
        let ((a, asks), (replies, r), w) = (mpsc::channel(), mpsc::channel(), ui.waker());
        (self.asks, self.replies) = (Some(a), Some(r));
        let path = std::env::var("GREETD_SOCK").unwrap_or_default();
        std::thread::spawn(move || greetd::run(&path, asks, replies, w));
    }

    fn event(&mut self, ui: &mut Ui, e: Event) {
        let local = |id: Id, x: i32, y: i32| {
            let (w, h) = ui.size(id);
            let (px, py) = Cover::place(w, h, W, H);
            (w, h, x - px, y - py)
        };
        match e {
            Event::LockFinished => ui.quit(),
            Event::Mods(m) => self.caps = m.caps_lock,
            Event::Motion(id, x, y) => {
                let (w, h, ..) = local(id, x, y);
                let hot = self.menu_row(w, h, x, y);
                match &mut self.menu {
                    Some(m) if m.hot != hot => m.hot = hot,
                    _ => return,
                }
            }
            Event::Wheel(_, d, ..) => {
                if let Some(m) = &mut self.menu {
                    m.off = (m.off as i32 + d * 3).clamp(0, m.rows.len().saturating_sub(MENU_ROWS) as i32) as usize;
                }
            }
            Event::Press(id, 1, x, y) => {
                let (w, h, lx, ly) = local(id, x, y);
                if self.menu.is_some() {
                    let r = self.menu_row(w, h, x, y);
                    self.choose(r);
                } else {
                    let hit = self.widgets().into_iter().find(|b| b.on && b.act != Act::None && inside(b.r, lx, ly)).map(|b| b.act);
                    match hit {
                        // These react at once, buttons when they are released.
                        Some(a @ (Act::Users | Act::Sessions | Act::Name | Act::Entry)) => self.act(a),
                        a => self.down = a,
                    }
                }
            }
            Event::Release(id, 1, x, y) => {
                let (.., lx, ly) = local(id, x, y);
                if let Some(a) = self.down.take() {
                    if self.widgets().iter().any(|b| b.act == a && b.on && inside(b.r, lx, ly)) {
                        self.act(a);
                    }
                }
            }
            Event::Key { sym, text, mods } => self.key(sym, text, mods),
            _ => {}
        }
        ui.redraw_all();
    }

    fn draw(&mut self, _: Id, o: &mut Image) {
        let p = self.panel();
        self.cover.draw(o, &self.prefs, &p);
        if let Some((x, y, i)) = self.menu_at(o.w, o.h) {
            o.copy(&i, 0, 0, i.w, i.h, x, y);
            o.draw_line(x, y, x + i.w - 1, y, WHITE);
        }
    }

    fn tick(&mut self, ui: &mut Ui) -> Duration {
        while let Some(r) = self.replies.as_ref().and_then(|r| r.try_recv().ok()) {
            self.reply(ui, r);
            ui.redraw_all();
        }
        if self.until.is_some_and(|t| t <= Instant::now()) {
            (self.until, self.bad) = (None, false);
            self.info.clear();
            ui.redraw_all();
        }
        let c = led::Time::now();
        if c != self.clock {
            self.clock = c;
            ui.redraw_all();
        }
        Duration::from_secs(1)
    }
}

fn main() {
    if std::env::args().len() > 1 || std::env::var_os("GREETD_SOCK").is_none() {
        println!("alya-wmaker-greetd: login screen for greetd, started by alya-wmaker-greetd-session.\nSet it up with \"sudo alya-wmaker-greetd-setup\".");
        std::process::exit(1);
    }
    set_locale();
    let memory = Memory::load();
    let users = system::users();
    let sessions = system::sessions();
    let user = memory.user().and_then(|n| users.iter().position(|u| u.name == n)).unwrap_or(0);
    // Window Maker unless another session was used before
    let session = sessions.iter().position(|s| s.id == "wmaker-alya").unwrap_or(0);
    let prefs = Prefs::load();
    palette::follow(&prefs);
    let mut g = Greeter {
        look: Look::new(&prefs),
        font: prefs.dialog_font(false),
        bold: prefs.dialog_font(true),
        cover: Cover::new(&prefs),
        prefs,
        host: std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim().to_string(),
        users,
        user: 0,
        name: String::new(),
        face: None,
        sessions,
        session,
        memory,
        pass: vec![],
        early: None,
        prompt: String::new(),
        stage: Stage::Idle,
        info: vec![],
        bad: false,
        until: None,
        caps: false,
        focus: Act::Entry,
        down: None,
        menu: None,
        asks: None,
        replies: None,
        clock: led::Time::now(),
    };
    g.pick_user(user);
    wings::main("alya-wmaker-greetd", &mut g);
}
