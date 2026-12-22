//! Starting programs by name: a small panel with a search field and a list. Can be switched off (Launcher = NO).
use crate::config::{load_pixmap, Config};
use crate::draw::{self, TitleSpec};
use crate::menu::Act;
use crate::panel::{PAct, Panel};
use crate::state::{tr, Rect, State};
use crate::wallpaper::Msg;
use std::collections::{HashMap, HashSet};
use wmcommon::desktop::{self, Entry};
use wmcommon::image::with_scale;
use wmcommon::texture::{bevel, Relief};
use wmcommon::Image;

pub const ROWS: usize = 9;
const ROW: i32 = 30;
const WIDTH: i32 = 420;
/// How many programs are remembered as used lately
const RECENT: usize = 12;

pub struct Launch {
    /// what can be started, those used lately first
    all: Vec<Entry>,
    recent: usize,
    pub query: String,
    /// numbers in `all`
    found: Vec<usize>,
    sel: usize,
    scroll: usize,
    icons: HashMap<String, Option<Image>>,
    asked: HashSet<String>,
}

/// How well a program fits what was typed: 0 is best, None not at all.
fn rank(e: &Entry, query: &str) -> Option<u8> {
    let name = e.name.to_lowercase();
    let more = format!("{} {} {}", e.keywords, e.id, e.exec.split_whitespace().next().unwrap_or("").rsplit('/').next().unwrap_or("")).to_lowercase();
    let starts = |t: &str, q: &str| t.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q));
    let q = query.trim().to_lowercase();
    if name.starts_with(&q) {
        return Some(0);
    }
    let mut worst = 1;
    for w in q.split_whitespace() {
        worst = worst.max(match () {
            _ if starts(&name, w) => 1,
            _ if name.contains(w) => 2,
            _ if starts(&more, w) => 3,
            _ if w.len() > 2 && more.contains(w) => 4,
            _ => return None,
        });
    }
    Some(worst)
}

/// Can this colour hardly be told from the picture behind it?
fn alike(i: &Image, c: u32) -> bool {
    let part = |c: u32, k: u32| (c >> k & 255) as i32;
    let far = (0..8).map(|n| i.get(i.w * (2 * n + 1) / 16, i.h / 2)).map(|p| [0, 8, 16].iter().map(|k| (part(p, *k) - part(c, *k)).abs()).sum::<i32>());
    far.sum::<i32>() / 8 < 60
}

impl Launch {
    fn new(apps: &[Entry], recent: &[String]) -> Launch {
        let shown = || apps.iter().filter(|e| !e.hidden);
        let mut all: Vec<Entry> = recent.iter().filter_map(|r| shown().find(|e| e.id == *r)).cloned().collect();
        let n = all.len();
        all.extend(shown().filter(|e| !recent.contains(&e.id)).cloned());
        let mut l = Launch { all, recent: n, query: String::new(), found: vec![], sel: 0, scroll: 0, icons: HashMap::new(), asked: HashSet::new() };
        l.search();
        l
    }
    fn search(&mut self) {
        let mut v: Vec<(u8, usize)> = self.all.iter().enumerate().filter_map(|(i, e)| Some((rank(e, &self.query)?, i))).collect();
        // Within one rank the order stays: used lately, then by name.
        v.sort();
        self.found = v.into_iter().map(|v| v.1).collect();
        (self.sel, self.scroll) = (0, 0);
    }
    /// Nothing is called like that, but it is a command.
    fn command(&self) -> Option<&str> {
        let q = self.query.trim();
        (self.found.is_empty() && desktop::installed(q.split_whitespace().next()?)).then_some(q)
    }
    pub fn go(&mut self, d: i32) {
        let n = self.found.len();
        if n > 0 {
            self.sel = (self.sel as i32 + d).clamp(0, n as i32 - 1) as usize;
            self.scroll = self.scroll.clamp((self.sel + 1).saturating_sub(ROWS), self.sel);
        }
    }
    pub fn key(&self) -> String {
        format!("launch{} {} {} {}", self.query, self.sel, self.scroll, self.icons.len())
    }
    pub fn dump(&self) -> String {
        let l: Vec<&str> = self.found.iter().take(ROWS).map(|i| self.all[*i].name.as_str()).collect();
        format!("launcher {:?} sel={} of {} command={:?} {l:?}", self.query, self.sel, self.found.len(), self.command())
    }

    pub fn draw(&self, c: &Config) -> (Image, Vec<(Rect, PAct)>) {
        // The colours and textures of the menus, so that it goes with every style.
        let look = &c.look;
        let f = &look.font;
        let back = |w: i32, h: i32, r: Relief| look.back.render(w, h, r, &load_pixmap);
        let th = draw::menu_title_height(look);
        let (top, eh) = (th + 11, f.height + 10);
        let (lw, lh) = (WIDTH - 20 - 20, ROWS as i32 * ROW + 2);
        let mut o = back(WIDTH, top + eh + 8 + lh + 10, Relief::Raised);
        let t = TitleSpec {
            tex: &look.title_back,
            font: &look.title_font,
            color: look.title_color,
            text: tr("Programm starten", "Start a program"),
            left: None,
            right: Some(false),
        };
        o.copy(&draw::title(WIDTH - 2, th, &t), 0, 0, WIDTH - 2, th, 1, 1);
        let mut act = vec![];

        // One texture for all rows, like in the menus
        let plain = back(lw - 2, ROW, Relief::MenuEntry);
        // Some styles mark with black on almost black. There a thin frame shows the place.
        let faint = alike(&plain, look.select_back);
        let mut e = Image::new(WIDTH - 20, eh, look.select_back);
        // Keep the end of long input visible.
        let x = 6 - (f.width(&self.query) - (WIDTH - 40)).max(0);
        f.draw(&mut e, x, 5, &self.query, look.select_color);
        e.fill(x + f.width(&self.query) + 1, 4, 1, eh - 8, look.select_color);
        bevel(&mut e, Relief::Sunken);
        if faint {
            e.rect(0, 0, e.w, e.h, look.color);
        }
        o.copy(&e, 0, 0, e.w, e.h, 10, top);

        let ly = top + eh + 8;
        let mut g = back(lw, lh, Relief::Flat);
        let row = |g: &mut Image, y: i32, hot: bool| {
            g.copy(&plain, 0, 0, plain.w, plain.h, 1, y);
            if hot {
                g.fill(2, y + 1, lw - 4, ROW - 3, look.select_back);
                if faint {
                    g.rect(2, y + 1, lw - 4, ROW - 3, look.select_color);
                }
                look.select_color
            } else {
                look.color
            }
        };
        for (k, i) in self.found.iter().skip(self.scroll).take(ROWS).enumerate() {
            let (p, y) = (&self.all[*i], 1 + k as i32 * ROW);
            let color = row(&mut g, y, k + self.scroll == self.sel);
            if let Some(Some(i)) = self.icons.get(&p.id) {
                g.draw(i, 6 + (24 - i.w) / 2, y + (ROW - 1 - i.h) / 2);
            }
            f.draw(&mut g, 38, y + (ROW - f.height) / 2, &f.shrink(&p.name, lw - 46), color);
            // A line below those used lately
            if self.query.is_empty() && i + 1 == self.recent && self.recent < self.all.len() {
                g.fill(1, y + ROW - 2, lw - 2, 2, look.disabled);
            }
            act.push((Rect::new(10, ly + y, lw, ROW), PAct::Start(k + self.scroll)));
        }
        if self.found.is_empty() {
            let (t, color) = match self.command() {
                Some(q) => {
                    act.push((Rect::new(10, ly + 1, lw, ROW), PAct::Ok));
                    (format!("{} {q}", tr("Befehl ausführen:", "Run command:")), row(&mut g, 1, true))
                }
                None => (tr("Nichts gefunden.", "Nothing found.").into(), row(&mut g, 1, false)),
            };
            f.draw(&mut g, 10, 1 + (ROW - f.height) / 2, &f.shrink(&t, lw - 20), color);
        }
        bevel(&mut g, Relief::Sunken);
        o.copy(&g, 0, 0, lw, lh, 10, ly);

        let (sx, n) = (10 + lw + 2, self.found.len().max(1) as i32);
        let rows = ROWS as i32;
        let mut s = back(18, lh, Relief::Flat);
        s.lighten(-40);
        bevel(&mut s, Relief::Sunken);
        let knob = ((lh - 2) * rows / n.max(rows)).max(16);
        let max = (n - rows).max(0);
        let k = back(16, knob, Relief::Raised);
        let ky = if max == 0 { 0 } else { (lh - 2 - knob) * self.scroll as i32 / max };
        s.copy(&k, 0, 0, 16, knob, 1, 1 + ky);
        o.copy(&s, 0, 0, 18, lh, sx, ly);
        act.push((Rect::new(sx, ly, 18, ky + knob / 2), PAct::Scroll(-rows)));
        act.push((Rect::new(sx, ly + ky + knob / 2, 18, lh - ky - knob / 2), PAct::Scroll(rows)));
        (o, act)
    }
}

impl State {
    /// Opens the panel, or closes it again.
    pub fn toggle_launcher(&mut self) {
        self.dirty = true;
        if matches!(self.panel, Some(Panel::Launch(_))) {
            self.panel = None;
            return;
        }
        self.menus.clear();
        self.switcher = None;
        self.refresh_apps();
        self.panel = Some(Panel::Launch(Launch::new(&self.apps, &self.recent)));
        self.launch_icons();
    }

    /// Fetches the icons of the rows on view. Looking through the icon themes takes a while, so another thread does it.
    fn launch_icons(&mut self) {
        let scale = self.screens.get(self.screen_at(self.at.x, self.at.y)).map_or(1.0, |s| s.scale);
        let Some(Panel::Launch(l)) = &mut self.panel else { return };
        let mut want = vec![];
        for i in l.found.iter().skip(l.scroll).take(ROWS) {
            let e = &l.all[*i];
            if l.asked.insert(e.id.clone()) {
                want.push((e.id.clone(), e.icon.clone()));
            }
        }
        if want.is_empty() {
            return;
        }
        let tx = self.loader.sender();
        std::thread::spawn(move || {
            for (id, name) in want {
                let i = with_scale(scale, || desktop::load_icon(&name, 24, None).or_else(|| Some(load_pixmap("defaultAppIcon.xpm")?.fit(24))));
                let done = move |s: &mut State| {
                    if let Some(Panel::Launch(l)) = &mut s.panel {
                        l.icons.insert(id, i);
                        s.dirty = true;
                    }
                };
                if tx.send(Msg::Do(Box::new(done))).is_err() {
                    break;
                }
            }
        });
    }

    /// Starts the program in this row, or the command if there is none.
    pub fn launch_row(&mut self, row: Option<usize>) {
        let Some(Panel::Launch(l)) = &self.panel else { return };
        let Some(e) = l.found.get(row.unwrap_or(l.sel)).map(|i| l.all[*i].clone()) else {
            if let Some(c) = l.command().map(String::from) {
                self.panel = None;
                self.run(Act::Exec(c));
            }
            return;
        };
        self.panel = None;
        self.recent.retain(|r| *r != e.id);
        self.recent.insert(0, e.id.clone());
        self.recent.truncate(RECENT);
        self.save_state();
        let cmd = self.start_command(&e);
        self.run(Act::Exec(cmd));
    }

    pub fn launch_key(&mut self, k: smithay::input::keyboard::Keysym) {
        use smithay::input::keyboard::Keysym;
        let m = self.mods();
        let Some(Panel::Launch(l)) = &mut self.panel else { return };
        match k {
            Keysym::Escape if l.query.is_empty() => return self.panel_act(PAct::Cancel),
            Keysym::Return | Keysym::KP_Enter => return self.launch_row(None),
            Keysym::Down | Keysym::Tab => l.go(1),
            Keysym::Up | Keysym::ISO_Left_Tab => l.go(-1),
            Keysym::Page_Down => l.go(ROWS as i32),
            Keysym::Page_Up => l.go(-(ROWS as i32)),
            Keysym::Escape => {
                l.query.clear();
                l.search();
            }
            Keysym::BackSpace => {
                l.query.pop();
                l.search();
            }
            _ => {
                if let Some(c) = k.key_char().filter(|c| !c.is_control() && !m.ctrl && !m.alt && !m.logo) {
                    l.query.push(c);
                    l.search();
                }
            }
        }
        self.launch_icons();
    }
    pub fn launch_go(&mut self, d: i32) {
        if let Some(Panel::Launch(l)) = &mut self.panel {
            l.go(d);
        }
        self.launch_icons();
    }
}

#[test]
fn ranking() {
    let e =
        |id: &str, name: &str, keywords: &str, exec: &str| Entry { id: id.into(), name: name.into(), keywords: keywords.into(), exec: exec.into(), ..Default::default() };
    let l = [
        e("gimp", "GNU Image Manipulation Program", "Bildbearbeitung", "gimp-3.0"),
        e("firefox", "Firefox", "Internet Browser Webbrowser", "/usr/bin/firefox"),
        e("org.kde.filelight", "Filelight", "Speicherplatz", "filelight"),
    ];
    let mut s = Launch::new(&l, &["org.kde.filelight".into()]);
    let mut q = |t: &str| {
        s.query = t.into();
        s.search();
        s.found.iter().map(|i| s.all[*i].id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(q("fi"), ["org.kde.filelight", "firefox"]);
    assert_eq!(q("BROWSER"), ["firefox"]);
    assert_eq!(q("gimp"), ["gimp"]);
    assert_eq!(q("image gnu"), ["gimp"]);
    assert_eq!(q("image fire"), [""; 0]);
    assert_eq!(q(""), ["org.kde.filelight", "gimp", "firefox"]);
}
