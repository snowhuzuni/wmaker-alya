//! Modal panels: wallpaper chooser, info, exit confirmation, text input.
use crate::config::Config;
use crate::draw::{self, TitleSpec};
use crate::menu::{find_prompt, Act};
use crate::state::{shell_quote, tr, Drag, Rect, State};
use crate::wallpaper::{describe, matches, pictures, texture, user_dir, Loader, Msg, MODES, THUMB};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;
use wmcommon::image::BLACK;
use wmcommon::palette::{colors, face};
use wmcommon::texture::{bevel, Relief};
use wmcommon::{Image, Pl};

const COLS: usize = 4;
const ROWS: usize = 3;

pub enum Panel {
    Info,
    /// with the check box for saving the session
    /// save the session, and what then
    Exit(bool, crate::power::Power),
    Message(String, String),
    Ask {
        title: String,
        prompt: String,
        cmd: String,
        text: String,
    },
    Wall(Wall),
    Launch(crate::launcher::Launch),
}

pub struct Wall {
    /// everything the wallpaper folders contain; None while they are being searched
    all: Option<Vec<PathBuf>>,
    /// folder that is open, None for the collection
    dir: Option<PathBuf>,
    /// number of the request we wait for
    waits: Option<u32>,
    latest: u32,
    query: String,
    /// what is listed: the folders come first
    folders: Vec<PathBuf>,
    files: Vec<PathBuf>,
    thumbs: HashMap<PathBuf, Option<Image>>,
    asked: HashSet<PathBuf>,
    scroll: usize,
    mode: usize,
    only_this: bool,
    current: Option<String>,
    version: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PAct {
    Cancel,
    Ok,
    Pick(PathBuf),
    Mode(usize),
    Scope,
    /// save the session
    Keep,
    /// change the wallpaper every so many minutes
    Turn(i32),
    Shuffle,
    Color,
    Scroll(i32),
    /// open a folder, or the collection
    Dir(Option<PathBuf>),
    /// empty the search field
    Clear,
    /// the program in this row
    Start(usize),
}

impl Wall {
    pub fn new(now: &Pl) -> Wall {
        let d = describe(now);
        Wall {
            all: None,
            dir: None,
            waits: None,
            latest: 0,
            query: String::new(),
            folders: vec![],
            files: vec![],
            thumbs: HashMap::new(),
            asked: HashSet::new(),
            scroll: 0,
            mode: d.as_ref().map(|d| d.0).unwrap_or(0),
            only_this: false,
            current: d.map(|d| d.1),
            version: 0,
        }
    }
    pub fn loaded(&mut self, m: Msg, l: &Loader) {
        self.version += 1;
        match m {
            Msg::List(f) => {
                self.all = Some(f);
                if self.dir.is_none() {
                    self.list(l);
                }
            }
            Msg::Dir(n, d, f) if self.waits == Some(n) => {
                self.waits = None;
                (self.folders, self.files) = (d, f);
                self.files.retain(|p| !matches!(self.thumbs.get(p), Some(None)));
                self.want(l);
            }
            Msg::Thumb(p, i) => {
                if i.is_none() {
                    // Unreadable files are no choice.
                    self.files.retain(|x| *x != p);
                    self.all.iter_mut().for_each(|a| a.retain(|x| *x != p));
                }
                self.thumbs.insert(p, i);
                self.want(l);
            }
            Msg::Dir(..) | Msg::Back(..) | Msg::Do(_) => {}
        }
    }
    /// Fills the list after the folder or the search changed.
    fn list(&mut self, l: &Loader) {
        self.scroll = 0;
        self.version += 1;
        self.folders.clear();
        self.files.clear();
        match &self.dir {
            None => self.files = self.all.iter().flatten().filter(|p| matches(&title(p), &self.query)).cloned().collect(),
            Some(d) => {
                self.latest = l.folder(d.clone(), self.query.clone());
                self.waits = Some(self.latest);
            }
        }
        self.want(l);
    }
    fn open(&mut self, d: Option<PathBuf>, l: &Loader) {
        (self.dir, self.waits) = (d, None);
        self.query.clear();
        self.list(l);
    }
    /// Orders previews for the visible page and the next one.
    fn want(&mut self, l: &Loader) {
        let (from, to) = (self.scroll * COLS, (self.scroll + 2 * ROWS) * COLS);
        let n = self.folders.len();
        for p in self.files.iter().take(to.saturating_sub(n)).skip(from.saturating_sub(n)) {
            if !self.thumbs.contains_key(p) && self.asked.insert(p.clone()) {
                l.thumb(p.clone());
            }
        }
    }
    fn rows(&self) -> usize {
        (self.folders.len() + self.files.len()).div_ceil(COLS)
    }
}

/// KDE packages: the picture is named after its size, the folder after the motif.
fn title(p: &Path) -> String {
    let of = |p: Option<&Path>, f: fn(&Path) -> Option<&std::ffi::OsStr>| p.and_then(f).unwrap_or_default().to_string_lossy().into_owned();
    if p.to_string_lossy().contains("/contents/images/") {
        of(p.ancestors().nth(3), Path::file_name)
    } else {
        of(Some(p), Path::file_stem)
    }
}

/// Places to start from: the collection and the usual folders.
fn places() -> Vec<(String, Option<PathBuf>)> {
    let home = wmcommon::desktop::home();
    let mut v: Vec<(String, Option<PathBuf>)> = vec![(tr("Sammlung", "Collection").into(), None), (tr("Persönlich", "Home").into(), Some(home.clone()))];
    for d in [Some(pictures()), user_dir("DOWNLOAD")].into_iter().flatten().filter(|d| d.is_dir() && *d != home) {
        v.push((d.file_name().unwrap_or_default().to_string_lossy().into_owned(), Some(d)));
    }
    let media = std::env::var("USER").map(|u| PathBuf::from("/run/media").join(u)).unwrap_or_default();
    if std::fs::read_dir(&media).is_ok_and(|mut d| d.next().is_some()) {
        v.push((tr("Laufwerke", "Drives").into(), Some(media)));
    }
    v.push((tr("Dieser Rechner", "Computer").into(), Some("/".into())));
    v
}

fn folder_picture() -> Image {
    let mut i = Image::new(64, 48, 0);
    i.fill(4, 2, 24, 8, 0xffb08830);
    i.rect(4, 2, 24, 8, BLACK);
    i.fill(1, 8, 62, 38, 0xffd8b050);
    i.rect(1, 8, 62, 38, BLACK);
    i.fill(2, 9, 60, 1, 0xfff8e0a0);
    i.fill(2, 9, 1, 36, 0xfff8e0a0);
    i.fill(2, 44, 60, 1, 0xff907028);
    i
}

pub fn button(o: &mut Image, c: &Config, r: Rect, text: &str, down: bool) {
    let mut b = if down { Image::new(r.w, r.h, colors().select) } else { face(r.w, r.h) };
    bevel(&mut b, if down { Relief::Sunken } else { Relief::Raised });
    let t = c.look.font.shrink(text, r.w - 6);
    c.look.font.draw(&mut b, (r.w - c.look.font.width(&t)) / 2, (r.h - c.look.font.height) / 2, &t, if down { colors().select_ink } else { colors().ink });
    o.copy(&b, 0, 0, r.w, r.h, r.x, r.y);
}

/// Check box of 16 units
fn check(o: &mut Image, x: i32, y: i32, on: bool) {
    let mut b = face(16, 16);
    bevel(&mut b, Relief::Raised);
    for d in 0..if on { 2 } else { 0 } {
        b.draw_line(3, 7 + d, 6, 11 + d, colors().ink);
        b.draw_line(6, 11 + d, 12, 3 + d, colors().ink);
    }
    o.copy(&b, 0, 0, 16, 16, x, y);
}

fn window(c: &Config, w: i32, h: i32, title: &str) -> (Image, i32) {
    let th = draw::menu_title_height(&c.look);
    let mut o = Image::new(w, h, colors().back);
    bevel(&mut o, Relief::Raised);
    let t = TitleSpec { tex: &c.title_back[0], font: &c.look.title_font, color: c.title_color[0], text: title, left: None, right: Some(false) };
    o.copy(&draw::title(w - 2, th, &t), 0, 0, w - 2, th, 1, 1);
    o.rect(0, 0, w, h, BLACK);
    (o, th + 1)
}

impl Panel {
    /// For tests: the first visible row of the wallpapers
    pub fn scrolled(&self) -> usize {
        if let Panel::Wall(w) = self { w.scroll } else { 0 }
    }

    /// Height of a row in pixels, so that a list follows the fingers on the touchpad.
    pub fn row(&self) -> f64 {
        match self {
            Panel::Wall(_) => THUMB.1 as f64 + 30.0,
            _ => 30.0,
        }
    }

    /// Cache key: everything that influences the picture.
    pub fn key(&self) -> String {
        match self {
            Panel::Wall(w) => format!("wall{} {} {} {} {:?} {}", w.version, w.scroll, w.mode, w.only_this, w.current, w.query),
            Panel::Launch(l) => l.key(),
            Panel::Ask { title, prompt, text, .. } => format!("ask{title}{prompt}{text}"),
            Panel::Message(a, b) => format!("msg{a}{b}"),
            Panel::Info => "info".into(),
            Panel::Exit(s, p) => format!("exit{s}{p:?}"),
        }
    }

    pub fn draw(&self, c: &Config) -> (Image, Vec<(Rect, PAct)>) {
        let f = &c.look.font;
        let bh = f.height + 10;
        let pal = colors();
        let mut act = vec![];
        let mut o = match self {
            Panel::Launch(l) => {
                let (o, a) = l.draw(c);
                act = a;
                o
            }
            Panel::Info => {
                let (mut o, y) = window(c, 420, 210, "Info");
                if let Some(i) = crate::config::load_pixmap("GNUstep.xpm") {
                    o.draw(&i, 24, y + 24);
                }
                c.big_font.draw(&mut o, 100, y + 18, "Window Maker Alya", pal.ink);
                let lines = [
                    format!("Version {} – Wayland, Rust", env!("CARGO_PKG_VERSION")),
                    tr("Neufassung von Window Maker 0.96.0", "A rewrite of Window Maker 0.96.0").into(),
                    "© 1997-2023 Alfredo K. Kojima, Dan Pascu,".into(),
                    "   Window Maker Team".into(),
                    tr("GNU GPL, Version 2 oder neuer", "GNU GPL, version 2 or later").into(),
                ];
                for (i, l) in lines.iter().enumerate() {
                    f.draw(&mut o, 100, y + 54 + i as i32 * (f.height + 2), l, pal.ink);
                }
                let r = Rect::new(320, 210 - bh - 10, 88, bh);
                button(&mut o, c, r, "OK", false);
                act.push((r, PAct::Cancel));
                o
            }
            Panel::Message(t, m) => {
                let lines = f.wrap(m, 428);
                let h = 120 + (lines.len() as i32 - 1) * f.height;
                let (mut o, y) = window(c, 460, h, t);
                for (i, l) in lines.iter().enumerate() {
                    f.draw(&mut o, 16, y + 20 + i as i32 * f.height, &f.shrink(l, 428), pal.ink);
                }
                let r = Rect::new(360, h - bh - 10, 88, bh);
                button(&mut o, c, r, "OK", false);
                act.push((r, PAct::Cancel));
                o
            }
            Panel::Exit(save, p) => {
                let (title, ask, go) = p.words();
                let h = 136 + f.height;
                let (mut o, y) = window(c, 360, h, title);
                f.draw(&mut o, 16, y + 16, ask, pal.ink);
                f.draw(&mut o, 16, y + 18 + f.height, tr("Alle Programme werden geschlossen.", "All programs will be closed."), pal.ink);
                let cy = y + 26 + 2 * f.height;
                check(&mut o, 16, cy, *save);
                f.draw(&mut o, 38, cy + (16 - f.height) / 2, tr("Sitzung speichern", "Save workspace state"), pal.ink);
                act.push((Rect::new(12, cy - 3, 336, 22), PAct::Keep));
                for (i, (t, a)) in [(tr("Abbrechen", "Cancel"), PAct::Cancel), (go, PAct::Ok)].into_iter().enumerate() {
                    let r = Rect::new(132 + i as i32 * 110, h - bh - 10, 102, bh);
                    button(&mut o, c, r, t, false);
                    act.push((r, a));
                }
                o
            }
            Panel::Ask { title, prompt, text, .. } => {
                let (mut o, y) = window(c, 420, 130, if title.is_empty() { tr("Eingabe", "Input") } else { title });
                f.draw(&mut o, 16, y + 10, prompt, pal.ink);
                let mut e = Image::new(388, f.height + 8, pal.field);
                bevel(&mut e, Relief::Sunken);
                // Keep the end of long input visible.
                let w = f.width(text);
                f.draw(&mut e, 5 - (w - 374).max(0), 4, text, pal.field_ink);
                e.fill((5 + w).min(380), 4, 1, f.height, pal.field_ink);
                o.copy(&e, 0, 0, e.w, e.h, 16, y + 14 + f.height);
                for (i, (t, a)) in [(tr("Abbrechen", "Cancel"), PAct::Cancel), ("OK", PAct::Ok)].into_iter().enumerate() {
                    let r = Rect::new(220 + i as i32 * 96, 130 - bh - 10, 88, bh);
                    button(&mut o, c, r, t, false);
                    act.push((r, a));
                }
                o
            }
            Panel::Wall(w) => {
                let (tw, th) = (THUMB.0 + 12, THUMB.1 + 12 + f.height);
                let pw = COLS as i32 * tw + 44;
                let top = draw::menu_title_height(&c.look) + 10;
                let gy = top + 2 * (bh + 5);
                let ph = gy + ROWS as i32 * th + 3 * bh + 30;
                let (mut o, _) = window(c, pw, ph, tr("Hintergrundbild", "Wallpaper"));
                let (gw, gh) = (COLS as i32 * tw + 4, ROWS as i32 * th + 4);
                let mut g = Image::new(gw, gh, if pal.back == wmcommon::palette::PLAIN.back { 0xff888888 } else { pal.dark });
                bevel(&mut g, Relief::Sunken);
                let places = places();
                let bw = (pw - 20) / places.len() as i32;
                for (i, (t, d)) in places.into_iter().enumerate() {
                    let r = Rect::new(10 + i as i32 * bw, top, bw - 4, bh);
                    button(&mut o, c, r, &t, w.dir == d);
                    act.push((r, PAct::Dir(d)));
                }
                // Way back, where we are, and the search
                let y = top + bh + 5;
                let mut x = 10;
                if let Some(up) = w.dir.as_ref().and_then(|d| d.parent()) {
                    let r = Rect::new(x, y, 88, bh);
                    button(&mut o, c, r, tr("Nach oben", "Up"), false);
                    act.push((r, PAct::Dir(Some(up.to_path_buf()))));
                    x += 96;
                }
                let sx = pw - 14 - 200;
                let st = tr("Suchen:", "Search:");
                let lx = sx - f.width(st) - 8;
                f.draw(&mut o, lx, y + 5, st, pal.ink);
                let mut e = Image::new(200, bh, pal.field);
                bevel(&mut e, Relief::Sunken);
                let tx = 5 - (f.width(&w.query) - 180).max(0);
                f.draw(&mut e, tx, 5, &w.query, pal.field_ink);
                e.fill(tx + f.width(&w.query) + 1, 4, 1, bh - 8, pal.field_ink);
                o.copy(&e, 0, 0, 200, bh, sx, y);
                if !w.query.is_empty() {
                    let r = Rect::new(sx + 200 - bh, y, bh, bh);
                    button(&mut o, c, r, "×", false);
                    act.push((r, PAct::Clear));
                }
                let here = match &w.dir {
                    None => tr("Alle Hintergrundordner zusammen", "All wallpaper folders together").to_string(),
                    Some(d) => match d.strip_prefix(wmcommon::desktop::home()) {
                        Ok(r) => Path::new("~").join(r).display().to_string().trim_end_matches('/').to_string(),
                        Err(_) => d.display().to_string(),
                    },
                };
                // Of a long path the end matters.
                let (mut s, max) = (here.as_str(), lx - x - 12);
                while f.width(s) > max - f.width("…") && s.len() > 1 && f.width(&here) > max {
                    s = &s[s.chars().next().map_or(1, char::len_utf8)..];
                }
                let s = if s.len() < here.len() { format!("…{s}") } else { s.to_string() };
                f.draw(&mut o, x + 2, y + 5, &s, pal.ink);

                let empty = w.folders.is_empty() && w.files.is_empty();
                let msg = if w.waits.is_some() || (w.dir.is_none() && w.all.is_none()) {
                    Some(tr("Bilder werden gesucht…", "Looking for pictures…"))
                } else if !empty {
                    None
                } else if !w.query.is_empty() {
                    Some(tr("Nichts gefunden.", "Nothing found."))
                } else if w.dir.is_some() {
                    Some(tr("Hier sind keine Bilder.", "There are no pictures here."))
                } else {
                    Some(tr("Keine Bilder gefunden. Ordner: ~/Bilder/Wallpapers", "No pictures found. Folder: ~/Pictures/Wallpapers"))
                };
                if let Some(m) = msg.filter(|_| empty) {
                    f.draw(&mut g, 16, 16, m, pal.ink);
                }
                let n = w.folders.len();
                for (i, p) in w.folders.iter().chain(&w.files).enumerate().skip(w.scroll * COLS).take(ROWS * COLS) {
                    let k = i - w.scroll * COLS;
                    let (x, y) = (2 + (k % COLS) as i32 * tw, 2 + (k / COLS) as i32 * th);
                    let name = if i < n {
                        let pic = folder_picture();
                        g.draw(&pic, x + (tw - pic.w) / 2, y + 6 + (THUMB.1 - pic.h) / 2);
                        p.file_name().unwrap_or_default().to_string_lossy().into_owned()
                    } else {
                        if w.current.as_deref() == p.to_str() {
                            g.fill(x, y, tw, th, pal.select);
                        }
                        g.rect(x + 5, y + 5, THUMB.0 + 2, THUMB.1 + 2, BLACK);
                        if let Some(Some(t)) = w.thumbs.get(p) {
                            g.copy(t, 0, 0, t.w, t.h, x + 6, y + 6);
                        }
                        title(p)
                    };
                    let name = f.shrink(&name, tw - 8);
                    f.draw(&mut g, x + (tw - f.width(&name)) / 2, y + THUMB.1 + 9, &name, pal.ink);
                    act.push((Rect::new(10 + x, gy + y, tw, th), if i < n { PAct::Dir(Some(p.clone())) } else { PAct::Pick(p.clone()) }));
                }
                o.copy(&g, 0, 0, gw, gh, 10, gy);
                // Scroller with two arrow buttons.
                let (sx, rows) = (14 + gw, w.rows().max(1) as i32);
                let track = gh - 40;
                let mut s = Image::new(18, gh, if pal.back == wmcommon::palette::PLAIN.back { 0xff777777 } else { pal.dark });
                bevel(&mut s, Relief::Sunken);
                let knob = (track * ROWS as i32 / rows.max(ROWS as i32)).max(12);
                let max = (rows - ROWS as i32).max(0);
                let ky = if max == 0 { 0 } else { (track - knob) * w.scroll as i32 / max };
                let mut k = face(16, knob);
                bevel(&mut k, Relief::Raised);
                s.copy(&k, 0, 0, 16, knob, 1, 1 + ky);
                o.copy(&s, 0, 0, 18, gh, sx, gy);
                for (t, y, d) in [("▲", gh - 38, -1), ("▼", gh - 19, 1)] {
                    let r = Rect::new(sx, gy + y, 18, 18);
                    button(&mut o, c, r, t, false);
                    act.push((r, PAct::Scroll(d)));
                }
                act.push((Rect::new(sx, gy, 18, track / 2), PAct::Scroll(-(ROWS as i32))));
                act.push((Rect::new(sx, gy + track / 2, 18, track / 2), PAct::Scroll(ROWS as i32)));
                let y1 = gy + gh + 6;
                let bw = (pw - 20) / 5;
                for (i, m) in MODES.iter().enumerate() {
                    let r = Rect::new(10 + i as i32 * bw, y1, bw - 4, bh);
                    button(&mut o, c, r, tr(m.0, m.1), i == w.mode);
                    act.push((r, PAct::Mode(i)));
                }
                // The changer takes its pictures from the folder that is open.
                let y2 = y1 + bh + 4;
                let now = c.num("WallpaperInterval", 0);
                let t = tr("Wechseln:", "Change:");
                f.draw(&mut o, 14, y2 + 5, t, pal.ink);
                let mut x = 22 + f.width(t);
                for (n, t) in [(0, tr("Nie", "Never")), (5, "5 min"), (15, "15 min"), (30, "30 min"), (60, "60 min")] {
                    let r = Rect::new(x, y2, 64, bh);
                    button(&mut o, c, r, t, n == now);
                    act.push((r, PAct::Turn(n)));
                    x += 66;
                }
                let t = tr("Zufällig", "Random");
                let r = Rect::new(x + 6, y2, f.width(t) + 24, bh);
                button(&mut o, c, r, t, c.flag("WallpaperRandom"));
                act.push((r, PAct::Shuffle));
                if now > 0 {
                    let from = c.st("WallpaperFolder");
                    let from = Path::new(from).file_name().map_or(tr("allen Ordnern", "all folders").into(), |n| n.to_string_lossy().into_owned());
                    let x = r.x + r.w + 10;
                    f.draw(&mut o, x, y2 + 5, &f.shrink(&format!("{} {from}", tr("aus", "from")), pw - 12 - x), pal.ink);
                }
                let y2 = y2 + bh + 4;
                for (i, (t, down, a)) in [
                    (tr("Nur diese Fläche", "This workspace only"), w.only_this, PAct::Scope),
                    (tr("Ohne Bild", "No picture"), false, PAct::Color),
                    (tr("Schließen", "Close"), false, PAct::Cancel),
                ]
                .into_iter()
                .enumerate()
                {
                    let bw = (pw - 20) / 3;
                    let r = Rect::new(10 + i as i32 * bw, y2, bw - 4, bh);
                    button(&mut o, c, r, t, down);
                    act.push((r, a));
                }
                o
            }
        };
        if !matches!(self, Panel::Info) {
            o.rect(0, 0, o.w, o.h, BLACK);
        }
        let th = draw::menu_title_height(&c.look);
        act.push((Rect::new(o.w - 1 - th, 1, th, th), PAct::Cancel));
        (o, act)
    }
}

impl State {
    /// Where the panel of this size is: in the middle, unless it was dragged away.
    pub fn panel_pos(&self, w: i32, h: i32) -> (i32, i32) {
        let (dx, dy) = self.panel_off;
        (self.at.x + ((self.at.w - w) / 2).max(0) + dx, self.at.y + ((self.at.h - h) / 2).max(0) + dy)
    }

    /// After dragging: the panel belongs to the monitor under the pointer, and its title bar stays within reach.
    pub fn drop_panel(&mut self) {
        let Some(i) = self.panel.as_ref().map(|p| p.draw(&self.cfg).0) else { return };
        let ((x, y), r) = (self.panel_pos(i.w, i.h), self.here());
        self.at = r;
        let th = draw::menu_title_height(&self.cfg.look);
        self.panel_off = (0, 0);
        let (cx, cy) = self.panel_pos(i.w, i.h);
        self.panel_off = (x.clamp(r.x + 80 - i.w, r.x + r.w - 80) - cx, y.clamp(r.y, (r.y + r.h - th - 1).max(r.y)) - cy);
        self.dirty = true;
    }

    pub fn panel_click(&mut self) {
        let Some(p) = &self.panel else { return };
        let (img, acts) = p.draw(&self.cfg);
        let (x, y) = self.panel_pos(img.w, img.h);
        let (x, y) = (self.ptr.x as i32 - x, self.ptr.y as i32 - y);
        if let Some((_, a)) = acts.into_iter().find(|(r, _)| r.has(x, y)) {
            self.panel_act(a);
        } else if matches!(self.panel, Some(Panel::Launch(_))) {
            if !Rect::new(0, 0, img.w, img.h).has(x, y) {
                self.panel_act(PAct::Cancel);
            }
        } else if Rect::new(0, 0, img.w, draw::menu_title_height(&self.cfg.look) + 1).has(x, y) {
            let (ox, oy) = self.panel_off;
            self.drag = Some(Drag::Panel { dx: ox - self.ptr.x as i32, dy: oy - self.ptr.y as i32 });
        }
    }

    pub fn panel_act(&mut self, a: PAct) {
        self.dirty = true;
        let ws = self.ws;
        let set_back = |s: &mut State, p: Pl, only: bool| {
            let ch = s.cfg.background_change(p, only.then_some(ws));
            s.apply(&ch);
        };
        match (a, &mut self.panel) {
            (PAct::Cancel, _) => self.panel = None,
            (PAct::Start(n), Some(Panel::Launch(_))) => self.launch_row(Some(n)),
            (PAct::Ok, Some(Panel::Launch(_))) => self.launch_row(None),
            (PAct::Scroll(d), Some(Panel::Launch(_))) => self.launch_go(d),
            (PAct::Keep, Some(Panel::Exit(on, _))) => *on = !*on,
            (PAct::Ok, Some(Panel::Exit(on, p))) => {
                let (on, p) = (*on, *p);
                self.panel = None;
                if on != self.cfg.flag("SaveSessionOnExit") {
                    if let Err(e) = self.cfg.update(&Pl::Dict(vec![("SaveSessionOnExit".into(), Pl::s(if on { "YES" } else { "NO" }))])) {
                        eprintln!("wmaker: {e}");
                    }
                }
                self.power(p);
            }
            (PAct::Ok, Some(Panel::Ask { .. })) => {
                let Some(Panel::Ask { title, cmd, text, .. }) = self.panel.take() else { return };
                let Some((a, b, ..)) = find_prompt(&cmd) else { return };
                // The run dialog is a command by itself, elsewhere the input is one argument.
                let whole = a == 0 && b == cmd.len();
                let text = if whole { text } else { shell_quote(&text) };
                let cmd = format!("{}{}{}", &cmd[..a], text, &cmd[b..]);
                let _ = title;
                if !cmd.trim().is_empty() {
                    self.run(if !whole && find_prompt(&cmd).is_some() { Act::Ask(cmd) } else { Act::Exec(cmd) });
                }
            }
            (PAct::Pick(f), Some(Panel::Wall(w))) => {
                w.current = f.to_str().map(String::from);
                self.wall_turned = Instant::now();
                let (p, only) = (texture(&f, w.mode), w.only_this);
                set_back(self, p, only);
            }
            (PAct::Mode(m), Some(Panel::Wall(w))) => {
                w.mode = m;
                let (cur, only) = (w.current.clone(), w.only_this);
                if let Some(c) = cur {
                    set_back(self, texture(c.as_ref(), m), only);
                }
            }
            (PAct::Turn(n), Some(Panel::Wall(w))) => {
                w.version += 1;
                let dir = w.dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default();
                let mut v = vec![("WallpaperInterval".to_string(), Pl::s(n.to_string()))];
                if n > 0 {
                    v.push(("WallpaperFolder".into(), Pl::Str(dir)));
                }
                self.wall_turned = Instant::now();
                self.apply(&Pl::Dict(v));
            }
            (PAct::Shuffle, Some(Panel::Wall(w))) => {
                w.version += 1;
                let on = self.cfg.flag("WallpaperRandom");
                self.apply(&Pl::Dict(vec![("WallpaperRandom".into(), Pl::s(if on { "NO" } else { "YES" }))]));
            }
            (PAct::Scope, Some(Panel::Wall(w))) => w.only_this = !w.only_this,
            (PAct::Color, Some(Panel::Wall(w))) => {
                w.current = None;
                let only = w.only_this;
                set_back(self, Pl::Arr(vec![Pl::s("solid"), Pl::s("rgb:50/50/75")]), only);
                // Who wants no picture does not want the next one either.
                if !only && self.cfg.num("WallpaperInterval", 0) > 0 {
                    self.apply(&Pl::Dict(vec![("WallpaperInterval".into(), Pl::s("0"))]));
                }
            }
            (PAct::Scroll(d), Some(Panel::Wall(w))) => {
                let max = w.rows().saturating_sub(ROWS);
                w.scroll = (w.scroll as i32 + d).clamp(0, max as i32) as usize;
                w.want(&self.loader);
            }
            (PAct::Dir(d), Some(Panel::Wall(w))) => w.open(d, &self.loader),
            (PAct::Clear, Some(Panel::Wall(w))) => {
                w.query.clear();
                w.list(&self.loader);
            }
            _ => {}
        }
    }

    /// Keyboard input while a panel is open.
    pub fn panel_key(&mut self, sym: smithay::input::keyboard::Keysym) {
        use smithay::input::keyboard::Keysym;
        self.dirty = true;
        if matches!(self.panel, Some(Panel::Launch(_))) {
            return self.launch_key(sym);
        }
        if let Some(Panel::Wall(w)) = &mut self.panel {
            let old = w.query.clone();
            match sym {
                // First the search, then the window
                Keysym::Escape => w.query.clear(),
                Keysym::BackSpace if old.is_empty() => {
                    if let Some(up) = w.dir.as_ref().and_then(|d| d.parent()).map(Path::to_path_buf) {
                        return w.open(Some(up), &self.loader);
                    }
                }
                Keysym::BackSpace => {
                    w.query.pop();
                }
                _ => w.query.extend(sym.key_char().filter(|c| !c.is_control())),
            }
            if w.query != old {
                return w.list(&self.loader);
            }
        }
        match sym {
            Keysym::Escape => return self.panel_act(PAct::Cancel),
            Keysym::Return | Keysym::KP_Enter => {
                let a = if matches!(self.panel, Some(Panel::Ask { .. } | Panel::Exit(..))) { PAct::Ok } else { PAct::Cancel };
                return self.panel_act(a);
            }
            Keysym::space if matches!(self.panel, Some(Panel::Exit(..))) => return self.panel_act(PAct::Keep),
            Keysym::Down => return self.panel_act(PAct::Scroll(1)),
            Keysym::Up => return self.panel_act(PAct::Scroll(-1)),
            Keysym::Page_Down => return self.panel_act(PAct::Scroll(ROWS as i32)),
            Keysym::Page_Up => return self.panel_act(PAct::Scroll(-(ROWS as i32))),
            _ => {}
        }
        if let Some(Panel::Ask { text, .. }) = &mut self.panel {
            if sym == Keysym::BackSpace {
                text.pop();
            } else if let Some(c) = sym.key_char().filter(|c| !c.is_control()) {
                text.push(c);
            }
        }
    }
}
