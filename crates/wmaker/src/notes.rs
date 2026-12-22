//! Messages from programs (org.freedesktop.Notifications): small panels next to the dock, and what was missed
//! in the root menu.
use crate::config::Config;
use crate::draw::{self, TitleSpec};
use crate::menu::{item, Act, Item};
use crate::panel::{button, Panel};
use crate::state::{tr, Rect, State};
use crate::wallpaper::{Loader, Msg};
use smithay::reexports::calloop::channel::Sender;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wmcommon::image::{with_scale, BLACK};
use wmcommon::texture::{bevel, Relief};
use wmcommon::{desktop, Image, Pl};
use zbus::zvariant::{OwnedValue, Structure, Value};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const W: i32 = 320;
const ICON: i32 = 48;
const SHOWN: usize = 4;
const PAST: usize = 20;

#[derive(Default)]
pub struct Note {
    id: u32,
    app: String,
    /// name of the program's desktop file, if it said so
    entry: String,
    summary: String,
    body: String,
    icon: Option<Image>,
    /// key and text; "default" is a click on the message
    actions: Vec<(String, String)>,
    urgent: bool,
    /// not worth remembering
    passing: bool,
    /// milliseconds; 0 is for ever, -1 leaves it to us
    timeout: i32,
    // set when it is shown
    pub until: Option<Instant>,
    lines: Vec<String>,
    h: i32,
}

pub struct Past {
    time: String,
    app: String,
    summary: String,
    body: String,
}

enum Out {
    /// reason: 1 expired, 2 dismissed by the user, 3 closed by the program
    Closed(u32, u32),
    Token(u32, String),
    Action(u32, String),
}

#[derive(Default)]
pub struct Notes {
    pub shown: Vec<Note>,
    past: Vec<Past>,
    /// dropping it ends the service
    out: Option<mpsc::Sender<Out>>,
}

struct Server {
    tx: Sender<Msg>,
    next: AtomicU32,
}

/// Messages may contain simple markup; nobody wants to read that.
fn plain(s: &str, max: usize) -> String {
    let mut o = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        let tag = rest.strip_prefix('<').and_then(|r| Some((r, r.find('>')?))).filter(|(r, _)| r.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/'));
        if let Some((r, end)) = tag {
            if r.starts_with("br") || r.starts_with("/p") {
                o.push('\n');
            }
            rest = &r[end + 1..];
        } else if let Some((t, r)) = [("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>'), ("&quot;", '"'), ("&apos;", '\''), ("&#39;", '\''), ("&nbsp;", ' ')]
            .iter()
            .find_map(|(e, t)| Some((*t, rest.strip_prefix(e)?)))
        {
            o.push(t);
            rest = r;
        } else {
            o.push(if c == '\t' { ' ' } else { c });
            rest = &rest[c.len_utf8()..];
        }
        if o.len() > max {
            break;
        }
    }
    o.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Picture sent along: width, height, bytes per row, transparency, bits, channels, data
fn pixels(v: &OwnedValue) -> Option<Image> {
    let f = <&Structure>::try_from(v).ok()?.fields();
    let [Value::I32(w), Value::I32(h), Value::I32(row), _, Value::I32(8), Value::I32(ch), Value::Array(d)] = f else { return None };
    let d: Vec<u8> = d.try_clone().ok()?.try_into().ok()?;
    let (w, h, row, ch) = (*w, *h, *row, *ch);
    if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) || !(3..=4).contains(&ch) || row < w * ch || row > 1 << 16 || d.len() < ((h - 1) * row + w * ch) as usize {
        return None;
    }
    let at = |x: i32, y: i32| (y * row + x * ch) as usize;
    let rgba: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .flat_map(|(x, y)| [d[at(x, y)], d[at(x, y) + 1], d[at(x, y) + 2], if ch == 4 { d[at(x, y) + 3] } else { 255 }])
        .collect();
    Some(Image::from_rgba(w as u32, h as u32, &rgba))
}

fn named(n: &str) -> Option<Image> {
    let n = n.strip_prefix("file://").unwrap_or(n);
    if n.starts_with('/') {
        return Image::load(n.as_ref(), ICON);
    }
    desktop::load_icon(n, ICON, None)
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["body", "actions", "icon-static", "persistence"]
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let id = if replaces_id != 0 { replaces_id } else { self.next.fetch_add(1, Ordering::Relaxed) };
        let text = |k: &str| hints.get(k).and_then(|v| v.downcast_ref::<&str>().ok()).unwrap_or("");
        let yes = |k: &str| hints.get(k).and_then(|v| v.downcast_ref::<bool>().ok()).unwrap_or(false);
        let entry = text("desktop-entry").to_string();
        // Twice the pixels, for scaled monitors. Looked up here, as searching the icon themes takes a moment.
        let icon = with_scale(2.0, || {
            let data = ["image-data", "image_data", "icon_data"].iter().find_map(|k| hints.get(*k).and_then(pixels));
            data.or_else(|| ["image-path", "image_path"].iter().map(|k| text(k)).chain([app_icon, &entry]).filter(|n| !n.is_empty()).find_map(named)).map(|i| i.fit(ICON))
        });
        let app = if app_name.is_empty() { &entry } else { app_name };
        let n = Note {
            id,
            app: plain(app, 100).replace('\n', " "),
            summary: plain(summary, 300).replace('\n', " "),
            body: plain(body, 2000),
            icon,
            actions: actions.chunks_exact(2).map(|a| (a[0].clone(), plain(&a[1], 60))).collect(),
            urgent: hints.get("urgency").and_then(|v| v.downcast_ref::<u8>().ok()) == Some(2),
            passing: yes("transient"),
            entry,
            timeout: expire_timeout,
            ..Default::default()
        };
        let _ = self.tx.send(Msg::Do(Box::new(move |s| s.notify(n))));
        id
    }

    fn close_notification(&self, id: u32) {
        let _ = self.tx.send(Msg::Do(Box::new(move |s| s.close_note(id, 3))));
    }

    #[zbus(out_args("name", "vendor", "version", "spec_version"))]
    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("Window Maker Alya", "Alya", env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[zbus(signal)]
    async fn notification_closed(em: &zbus::object_server::SignalEmitter<'_>, id: u32, reason: u32) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn action_invoked(em: &zbus::object_server::SignalEmitter<'_>, id: u32, action_key: &str) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn activation_token(em: &zbus::object_server::SignalEmitter<'_>, id: u32, activation_token: &str) -> zbus::Result<()>;
}

fn serve(tx: Sender<Msg>, rx: &mpsc::Receiver<Out>) -> zbus::Result<()> {
    let c = zbus::blocking::connection::Builder::session()?.serve_at(PATH, Server { tx, next: AtomicU32::new(1) })?.build()?;
    c.request_name_with_flags(NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into())?;
    for o in rx {
        let none = None::<&str>;
        match o {
            Out::Closed(id, why) => c.emit_signal(none, PATH, NAME, "NotificationClosed", &(id, why))?,
            Out::Token(id, t) => c.emit_signal(none, PATH, NAME, "ActivationToken", &(id, t))?,
            Out::Action(id, k) => c.emit_signal(none, PATH, NAME, "ActionInvoked", &(id, k))?,
        }
    }
    Ok(())
}

/// Offers the service until the returned end is dropped.
fn start(l: &Loader) -> mpsc::Sender<Out> {
    let (out, rx) = mpsc::channel();
    let tx = l.sender();
    std::thread::spawn(move || {
        if let Err(e) = serve(tx.clone(), &rx) {
            // Nested in another desktop that is the normal case.
            if !matches!(e, zbus::Error::NameTaken) {
                eprintln!("wmaker: notifications: {e}");
            }
            let _ = tx.send(Msg::Do(Box::new(|s| s.notes.out = None)));
        }
    });
    out
}

impl Note {
    fn lay(&mut self, c: &Config) {
        let f = &c.look.font;
        let w = self.text_width();
        let all: Vec<String> = self.body.lines().flat_map(|l| f.wrap(l, w)).collect();
        self.lines = all.iter().take(5).map(|l| f.shrink(l, w)).collect();
        if all.len() > 5 {
            self.lines[4] = f.shrink(&format!("{} …", all[4]), w);
        }
        let text = c.look.title_font.height + 2 + self.lines.len() as i32 * f.height;
        self.h = draw::menu_title_height(&c.look)
            + 1
            + 16
            + text.max(if self.icon.is_some() { ICON } else { 0 })
            + if self.buttons().next().is_some() { f.height + 18 } else { 0 };
    }
    fn text_x(&self) -> i32 {
        if self.icon.is_some() {
            20 + ICON
        } else {
            12
        }
    }
    fn text_width(&self) -> i32 {
        W - self.text_x() - 12
    }
    fn buttons(&self) -> impl Iterator<Item = &(String, String)> {
        self.actions.iter().filter(|a| a.0 != "default" && !a.1.is_empty()).take(3)
    }
    /// Buttons with their place, relative to the message
    fn places(&self, c: &Config) -> Vec<(Rect, String, String)> {
        let n = self.buttons().count() as i32;
        let (bh, bw) = (c.look.font.height + 10, (W - 16) / n.max(1));
        self.buttons().enumerate().map(|(i, a)| (Rect::new(8 + i as i32 * bw, self.h - bh - 8, bw - 4, bh), a.0.clone(), a.1.clone())).collect()
    }
    pub fn key(&self) -> (u32, &str, &str, &str, i32) {
        (self.id, &self.app, &self.summary, &self.body, self.h)
    }
    pub fn draw(&self, c: &Config) -> Image {
        let th = draw::menu_title_height(&c.look);
        let p = wmcommon::palette::colors();
        let mut o = Image::new(W, self.h, p.back);
        bevel(&mut o, Relief::Raised);
        // Urgent ones wear the title of the active window.
        let i = usize::from(!self.urgent);
        let t = TitleSpec { tex: &c.title_back[i], font: &c.look.title_font, color: wmcommon::palette::legible(c.title_color[i], &c.title_back[i]), text: &self.app, left: None, right: Some(false) };
        o.copy(&draw::title(W - 2, th, &t), 0, 0, W - 2, th, 1, 1);
        let (x, y) = (self.text_x(), th + 1 + 8);
        if let Some(i) = &self.icon {
            o.draw(i, 10 + (ICON - i.w) / 2, y + (ICON - i.h) / 2);
        }
        let b = &c.look.title_font;
        b.draw(&mut o, x, y, &b.shrink(&self.summary, self.text_width()), p.ink);
        for (n, l) in self.lines.iter().enumerate() {
            c.look.font.draw(&mut o, x, y + b.height + 2 + n as i32 * c.look.font.height, l, p.ink);
        }
        for (r, _, t) in self.places(c) {
            button(&mut o, c, r, &t, false);
        }
        o.rect(0, 0, W, self.h, BLACK);
        o
    }
}

impl State {
    /// Starts or ends the service as the settings say.
    pub fn notes_setup(&mut self) {
        let on = self.cfg.flag("Notifications") && self.greeter.is_none();
        if on != self.notes.out.is_some() {
            self.notes.out = on.then(|| start(&self.loader));
            self.notes.shown.clear();
            self.dirty = true;
        }
    }

    fn tell(&self, o: Out) {
        if let Some(t) = &self.notes.out {
            let _ = t.send(o);
        }
    }

    /// Is a game being played that fills a monitor?
    pub fn playing(&self) -> bool {
        (0..self.screens.len()).any(|i| self.fullscreen_on(i).is_some_and(crate::games::is_game))
    }

    fn notify(&mut self, mut n: Note) {
        let t = wmcommon::led::Time::now();
        if !n.passing {
            self.notes.past.insert(0, Past { time: format!("{:02}:{:02}", t.hour, t.min), app: n.app.clone(), summary: n.summary.clone(), body: n.body.clone() });
            self.notes.past.truncate(PAST);
        }
        // Behind the lock nobody may read along. Otherwise only what is urgent disturbs.
        if self.locked() || (!n.urgent && (self.cfg.flag("DoNotDisturb") || self.playing())) {
            self.close_note(n.id, 1);
            return self.tell(Out::Closed(n.id, 1));
        }
        let ms = match n.timeout {
            0 => None,
            t if t > 0 => Some(t.max(1000) as u64),
            _ => (!n.urgent).then(|| self.cfg.num("NotificationTime", 6).clamp(1, 600) as u64 * 1000),
        };
        n.until = ms.map(|m| Instant::now() + Duration::from_millis(m));
        n.lay(&self.cfg);
        match self.notes.shown.iter_mut().find(|o| o.id == n.id) {
            Some(o) => *o = n,
            None => self.notes.shown.push(n),
        }
        while self.notes.shown.len() > SHOWN {
            let old = self.notes.shown.iter().position(|n| !n.urgent).unwrap_or(0);
            self.close_note(self.notes.shown[old].id, 1);
        }
        self.dirty = true;
    }

    pub fn close_note(&mut self, id: u32, why: u32) {
        if let Some(i) = self.notes.shown.iter().position(|n| n.id == id) {
            self.notes.shown.remove(i);
            self.tell(Out::Closed(id, why));
            self.dirty = true;
        }
    }

    pub fn close_notes(&mut self) {
        for id in self.notes.shown.iter().map(|n| n.id).collect::<Vec<_>>() {
            self.close_note(id, 2);
        }
    }

    /// Called about 60 times a second.
    pub fn notes_tick(&mut self, now: Instant) {
        if self.notes.shown.is_empty() {
            return;
        }
        // Whoever points at a message is still reading.
        let under = match self.hit(self.ptr) {
            crate::state::Hit::Note(id) => Some(id),
            _ => None,
        };
        for n in self.notes.shown.iter_mut().filter(|n| Some(n.id) == under) {
            n.until = n.until.map(|u| u.max(now + Duration::from_secs(2)));
        }
        for id in self.notes.shown.iter().filter(|n| n.until.is_some_and(|u| u <= now)).map(|n| n.id).collect::<Vec<_>>() {
            self.close_note(id, 1);
        }
    }

    /// Messages with their places: below each other in the corner next to the dock, or where it would be.
    pub fn note_places(&self) -> Vec<(&Note, i32, i32)> {
        let a = self.area(self.main_screen);
        let x = if self.dock_left && self.dock_on() { a.x + 8 } else { a.x + a.w - W - 8 };
        let mut y = a.y + 8;
        let mut v = vec![];
        for n in &self.notes.shown {
            if y + n.h <= a.y + a.h || v.is_empty() {
                v.push((n, x, y));
            }
            y += n.h + 6;
        }
        v
    }

    pub fn note_hit(&self, x: i32, y: i32) -> Option<u32> {
        self.note_places().into_iter().find(|(n, nx, ny)| Rect::new(*nx, *ny, W, n.h).has(x, y)).map(|(n, ..)| n.id)
    }

    /// A click on a message: the cross, a button or the rest of it.
    pub fn note_click(&mut self, id: u32) {
        let (px, py) = (self.ptr.x as i32, self.ptr.y as i32);
        let Some((n, x, y)) = self.note_places().into_iter().find(|n| n.0.id == id) else { return };
        let (x, y, th) = (px - x, py - y, draw::menu_title_height(&self.cfg.look));
        if y <= th && x >= W - 1 - th {
            return self.close_note(id, 2);
        }
        let button = n.places(&self.cfg).into_iter().find(|b| b.0.has(x, y)).map(|b| b.1);
        let action = button.or_else(|| n.actions.iter().any(|a| a.0 == "default").then(|| "default".to_string()));
        let names = [n.entry.to_lowercase(), n.app.to_lowercase()];
        if let Some(k) = action {
            // With this the program may bring its window to the front.
            let t = self.activation.create_external_token(None).0.as_str().to_string();
            self.tell(Out::Token(id, t));
            self.tell(Out::Action(id, k));
        } else if let Some(w) = self.wins.iter().rev().find(|w| w.mapped && !w.dockapp && !w.app_id.is_empty() && names.contains(&w.app_id.to_lowercase())).map(|w| w.id)
        {
            self.activate(w);
        }
        self.close_note(id, 2);
    }

    /// None while another program shows the messages.
    pub fn note_menu(&self) -> Option<Vec<Item>> {
        self.notes.out.as_ref()?;
        let mut v = vec![item(tr("Nicht stören", "Do not disturb"), Act::Quiet).mark(Some(if self.cfg.flag("DoNotDisturb") { 'x' } else { ' ' }))];
        let f = &self.cfg.look.font;
        v.extend(self.notes.past.iter().enumerate().map(|(i, p)| item(f.shrink(&format!("{}  {}: {}", p.time, p.app, p.summary), 320), Act::Past(i))));
        if !self.notes.past.is_empty() {
            v.push(item(tr("Verlauf leeren", "Clear the history"), Act::PastClear));
        }
        Some(v)
    }

    pub fn note_act(&mut self, a: Act) {
        match a {
            Act::Quiet => {
                let on = self.cfg.flag("DoNotDisturb");
                self.apply(&Pl::Dict(vec![("DoNotDisturb".into(), Pl::s(if on { "NO" } else { "YES" }))]));
            }
            Act::Past(i) => {
                if let Some(p) = self.notes.past.get(i) {
                    let t = if p.body.is_empty() { p.summary.clone() } else { format!("{}: {}", p.summary, p.body.replace('\n', " ")) };
                    self.panel = Some(Panel::Message(format!("{} – {}", p.app, p.time), t));
                }
            }
            _ => self.notes.past.clear(),
        }
    }

    /// For tests
    pub fn note_dump(&self) -> Vec<String> {
        let mut v: Vec<String> = self.note_places().iter().map(|(n, x, y)| format!("note {} {:?} {:?} at {x},{y} {W}x{}", n.id, n.summary, n.lines, n.h)).collect();
        v.push(format!("notes service={} past={:?}", self.notes.out.is_some(), self.notes.past.iter().map(|p| &p.summary).collect::<Vec<_>>()));
        v
    }
}

#[test]
fn markup() {
    assert_eq!(plain("<b>Fett</b> &amp; &lt;gut&gt;<br/>neu", 100), "Fett & <gut>\nneu");
    assert_eq!(plain("1 < 2 > 0 & <a href=\"x\">Link</a>", 100), "1 < 2 > 0 & Link");
    assert_eq!(plain("<", 10), "<");
    let v = Value::from(Structure::from((2i32, 1i32, 8i32, true, 8i32, 4i32, vec![255u8, 0, 0, 255, 0, 0, 255, 255])));
    let i = pixels(&v.try_to_owned().unwrap()).unwrap();
    assert_eq!((i.w, i.h, i.px[0], i.px[1]), (2, 1, 0xffff0000, 0xff0000ff));
    let v = Value::from(Structure::from((2i32, 9i32, 8i32, true, 8i32, 4i32, vec![255u8; 8])));
    assert!(pixels(&v.try_to_owned().unwrap()).is_none());
}
