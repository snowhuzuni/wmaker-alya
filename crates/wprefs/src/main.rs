//! Preferences for Window Maker Alya, after the original's WPrefs.
mod find;
mod monitors;
mod pages;

use monitors::Monitor;
use std::time::{Duration, Instant};
use wings::widgets::{inside, thumb, Kind, Widget, ROW};
use wings::palette::{self, colors};
use wings::{App, Event, Id, Image, Keysym, Ui};
use wmcommon::image::BLACK;
use wmcommon::look::{self, Look, MenuRow};
use wmcommon::prefs::{read_user, write_atomic, Prefs};
use wmcommon::{saver::Saver, text::Font, tr, Pl};

pub const W: i32 = 790;
pub const H: i32 = 520;
/// where pages begin, below the icons and the name of the section
pub const TOP: i32 = 84;
const TRIAL: Duration = Duration::from_secs(15);

/// What a click does.
#[derive(Clone, Debug)]
pub enum Act {
    None,
    Set(String, Pl),
    /// colour number n of a texture or list setting
    SetAt(String, usize, String),
    Menu(String, Vec<(String, Act)>, usize),
    /// key, smallest, largest, step
    Slide(String, f64, f64, f64),
    /// channel of the colour panel
    Channel(usize),
    Edit(String),
    /// a list by name; its choice is in `sel`
    List(&'static str, usize),
    Page(usize),
    Color(String, usize),
    Dialog(bool),
    Record,
    NoKey,
    Style(std::path::PathBuf),
    Monitors,
    Mon(MonAct),
    Font(FontAct),
    /// the look to the login screen
    Transfer,
    /// saves and shows the screen saver
    ShowSaver,
    Save,
    Revert,
    Close,
    Discard,
}

#[derive(Clone, Debug)]
pub enum FontAct {
    Family(String),
    Size(i32),
    Bold(bool),
    Italic(bool),
}

#[derive(Clone, Debug)]
pub enum MonAct {
    Size(i32, i32),
    Rate(i32),
    Scale(Option<f64>),
    Primary,
    On(bool),
}

pub enum Modal {
    /// new monitor settings are on trial; the old ones
    Keep(Instant, Vec<(String, Option<Pl>)>),
    /// setting, index, colour
    Color(String, usize, [u8; 3]),
    Unsaved,
    Error(String),
}

pub struct Wprefs {
    pub p: Prefs,
    /// the small screen saver on its page, with its name
    saver: Option<(String, Saver)>,
    /// settings changed but not saved
    pub changed: Vec<(String, Pl)>,
    pub page: usize,
    pub win: Id,
    pub font: Font,
    pub bold: Font,
    look: Look,
    icons: Vec<Image>,
    /// by name of the list: selected row, first visible row
    pub sel: std::collections::HashMap<&'static str, (usize, usize)>,
    /// entry being edited
    pub edit: Option<(String, String)>,
    pub modal: Option<Modal>,
    pub recording: bool,
    pub mons: Vec<Monitor>,
    pub mon: usize,
    mons_changed: bool,
    families: Vec<String>,
    /// part of the name of a font
    pub search: String,
    /// words to look for in all sections, and everything that can be found
    pub find: String,
    pub index: Vec<find::Item>,
    /// a setting that was found
    pub mark: Option<(i32, i32, i32, i32)>,
    pub layouts: Vec<(String, String)>,
    pub variants: Vec<(String, String, String)>,
    pub apps: Vec<wmcommon::desktop::Entry>,
    pub styles: Vec<(String, std::path::PathBuf)>,
    /// widget held down: rectangle and action
    down: Option<((i32, i32, i32, i32), Act)>,
    /// monitor being dragged: offset of the pointer from its corner, and the zoom at that time
    drag: Option<(i32, i32, pages::Zoom)>,
    ptr: (i32, i32),
    menu: Option<(Id, String, Vec<(String, Act)>, usize, usize, Option<usize>)>,
}

const MENU_ROWS: usize = 18;

impl Wprefs {
    /// The value as it would be saved.
    pub fn raw(&self, k: &str) -> Option<&Pl> {
        self.changed.iter().find(|c| c.0 == k).map(|c| &c.1).or_else(|| self.p.raw(k))
    }
    pub fn st(&self, k: &str) -> &str {
        self.raw(k).and_then(Pl::str).unwrap_or("")
    }
    pub fn flag(&self, k: &str) -> bool {
        wmcommon::prefs::yes(self.st(k))
    }
    pub fn set(&mut self, k: &str, v: Pl) {
        self.changed.retain(|c| c.0 != k);
        if self.p.raw(k).map(Pl::write) != Some(v.write()) {
            self.changed.push((k.into(), v));
        }
    }

    fn outputs(&mut self, ui: &Ui) {
        let l: Vec<Monitor> = ui
            .outputs()
            .into_iter()
            .map(|o| {
                let cur = o.modes.iter().find(|m| m.current).map(|m| (m.dimensions.0, m.dimensions.1, m.refresh_rate)).unwrap_or_default();
                let size = o.logical_size.unwrap_or(cur_size(cur));
                let at = o.logical_position.unwrap_or(o.location);
                Monitor {
                    name: o.name.clone().unwrap_or_else(|| o.model.clone()),
                    about: format!("{} {}", o.make, o.model).trim().to_string(),
                    modes: o.modes.iter().map(|m| (m.dimensions.0, m.dimensions.1, m.refresh_rate)).collect(),
                    mode: cur,
                    auto_scale: (cur.0 as f64 / size.0.max(1) as f64 * 100.0).round() / 100.0,
                    x: at.0,
                    y: at.1,
                    ..Default::default()
                }
            })
            .collect();
        self.mons = monitors::collect(&l, self.p.raw("Screens"));
        self.mon = self.mon.min(self.mons.len().saturating_sub(1));
        self.mons_changed = false;
    }

    /// Writes these settings into the file, which may have changed since it was read.
    fn write(&mut self, set: &[(String, Option<Pl>)]) -> Result<(), String> {
        let path = Prefs::path();
        let mut u = read_user(&path)
            .ok_or_else(|| format!("{}: {}", path.display(), tr("ist fehlerhaft und wird nicht überschrieben", "is damaged and will not be overwritten")))?;
        for (k, v) in set {
            match v {
                Some(v) => u.set(k, v.clone()),
                None => {
                    if let Pl::Dict(d) = &mut u {
                        d.retain(|e| e.0 != *k);
                    }
                }
            }
        }
        write_atomic(&path, &u.write())?;
        self.p = Prefs::new(&u);
        Ok(())
    }

    fn save(&mut self) -> bool {
        self.end_edit();
        let mut set: Vec<(String, Option<Pl>)> = std::mem::take(&mut self.changed).into_iter().map(|(k, v)| (k, Some(v))).collect();
        let mut old = None;
        if self.mons_changed {
            let user = read_user(&Prefs::path()).and_then(|u| u.get("Screens").cloned());
            set.push(("Screens".into(), Some(monitors::setting(&self.mons, user.as_ref()))));
            old = Some(vec![("Screens".to_string(), user)]);
        }
        if set.is_empty() {
            return true;
        }
        if let Err(e) = self.write(&set) {
            self.changed = set.into_iter().filter(|s| s.0 != "Screens").filter_map(|(k, v)| Some((k, v?))).collect();
            self.modal = Some(Modal::Error(e));
            return false;
        }
        self.mons_changed = false;
        self.look = Look::new(&self.p);
        palette::follow(&self.p);
        (self.font, self.bold) = (self.p.dialog_font(false), self.p.dialog_font(true));
        match old {
            Some(o) => {
                self.modal = Some(Modal::Keep(Instant::now() + TRIAL, o));
                false
            }
            None => true,
        }
    }

    fn undo_screens(&mut self, ui: &Ui) {
        if let Some(Modal::Keep(_, old)) = self.modal.take() {
            if let Err(e) = self.write(&old) {
                self.modal = Some(Modal::Error(e));
            }
            self.outputs(ui);
        }
    }

    pub fn families(&mut self) -> &[String] {
        if self.families.is_empty() {
            use pango::prelude::*;
            self.families = pangocairo::FontMap::default().list_families().iter().map(|f| f.name().to_string()).collect();
            self.families.sort_by_key(|f| f.to_lowercase());
            self.families.dedup();
        }
        &self.families
    }

    fn end_edit(&mut self) {
        if let Some((k, v)) = self.edit.take() {
            self.entered(&k, &v);
        }
    }

    pub fn pending(&self) -> bool {
        !self.changed.is_empty() || self.mons_changed
    }

    fn widgets(&mut self) -> Vec<Widget<Act>> {
        if self.modal.is_some() {
            return self.modal_page();
        }
        let mut v = vec![];
        let n = pages::SECTIONS.len() as i32;
        for (i, icon) in self.icons.iter().enumerate() {
            v.push(Widget { r: ((W - n * 49) / 2 + i as i32 * 49, 6, 49, 52), kind: Kind::Icon(icon.clone(), i == self.page), act: Act::Page(i), on: true });
        }
        let q = self.query();
        v.push(Widget { r: (find::ENTRY.0 - 66, find::ENTRY.1, 60, find::ENTRY.3), kind: Kind::Label(tr("Suchen:", "Search:").into()), act: Act::None, on: true });
        let e = self.edit.as_ref().filter(|e| e.0 == "find");
        v.push(Widget { r: find::ENTRY, kind: Kind::Entry(e.map_or_else(|| self.find.clone(), |e| e.1.clone()), e.is_some()), act: Act::Edit("find".into()), on: true });
        v.extend(if q.is_empty() { self.page_widgets() } else { self.find_page() });
        for (i, (t, a)) in
            [(tr("Zurücksetzen", "Revert"), Act::Revert), (tr("Speichern", "Save"), Act::Save), (tr("Schließen", "Close"), Act::Close)].into_iter().enumerate()
        {
            let on = matches!(a, Act::Close) || self.pending();
            v.push(Widget { r: (W - 390 + i as i32 * 128, H - 36, 120, 26), kind: Kind::Button(t.into()), act: a, on });
        }
        v
    }

    fn open_menu(&mut self, ui: &mut Ui, r: (i32, i32, i32, i32), title: String, v: Vec<(String, Act)>, cur: usize) {
        let vis = v.len().min(MENU_ROWS);
        let off = cur.saturating_sub(vis / 2).min(v.len() - vis);
        let (w, rh, th) = (self.menu_width(&title, &v), look::menu_row_height(&self.look), look::menu_title_height(&self.look));
        match ui.popup(self.win, r, false, w + 2, th + rh * vis as i32 + 2, true) {
            Ok(id) => self.menu = Some((id, title, v, cur, off, None)),
            Err(e) => eprintln!("wprefs: {e}"),
        }
    }
    fn menu_width(&self, title: &str, v: &[(String, Act)]) -> i32 {
        look::menu_width(&self.look, title, &rows(v, usize::MAX))
    }

    fn menu_event(&mut self, ui: &mut Ui, e: &Event) -> bool {
        let (rh, th) = (look::menu_row_height(&self.look), look::menu_title_height(&self.look));
        let Some((id, _, v, _, off, hot)) = &mut self.menu else { return false };
        let (id, n) = (*id, v.len());
        let row = |y: i32, off: usize| (y > th).then(|| off + ((y - th - 1) / rh) as usize).filter(|r| *r < n);
        match *e {
            Event::Motion(i, _, y) if i == id => *hot = row(y, *off),
            Event::Leave(i) if i == id => *hot = None,
            Event::Wheel(i, d, _, y) if i == id => {
                *off = (*off as i32 + d * 3).clamp(0, n.saturating_sub(MENU_ROWS) as i32) as usize;
                *hot = row(y, *off);
            }
            Event::Release(i, 1, _, y) if i == id => {
                let a = row(y, *off).map(|r| v[r].1.clone());
                if let Some(a) = a {
                    ui.close(id);
                    self.menu = None;
                    self.act(ui, a, (0, 0, 0, 0));
                }
                ui.redraw_all();
                return true;
            }
            Event::Closed(i) if i == id => {
                self.menu = None;
                return true;
            }
            Event::Key { sym: Keysym::Escape, .. } => {
                ui.close(id);
                self.menu = None;
                return true;
            }
            _ => return matches!(e, Event::Press(..) | Event::Key { .. }),
        }
        ui.redraw(id);
        true
    }

    fn act(&mut self, ui: &mut Ui, a: Act, r: (i32, i32, i32, i32)) {
        if !matches!(a, Act::Edit(_)) {
            self.end_edit();
        }
        match a {
            Act::None | Act::Slide(..) | Act::Channel(_) | Act::List(..) | Act::Monitors => {}
            Act::Set(k, v) => self.set(&k, v),
            Act::SetAt(k, i, v) => self.set_at(&k, i, &v),
            Act::Menu(t, v, cur) => self.open_menu(ui, r, t, v, cur),
            Act::Edit(k) => {
                if self.edit.as_ref().is_none_or(|e| e.0 != k) {
                    self.end_edit();
                    let v = self.entry_text(&k);
                    self.edit = Some((k, v));
                }
            }
            Act::Page(i) => {
                self.stop_search();
                self.page = i;
            }
            Act::Color(k, i) => {
                let c = self.color_at(&k, i);
                self.modal = Some(Modal::Color(k, i, [(c >> 16) as u8, (c >> 8) as u8, c as u8]));
            }
            Act::Dialog(ok) => match self.modal.take() {
                Some(Modal::Color(k, i, c)) if ok => self.set_at(&k, i, &format!("rgb:{:02x}/{:02x}/{:02x}", c[0], c[1], c[2])),
                m @ Some(Modal::Keep(..)) if !ok => {
                    self.modal = m;
                    self.undo_screens(ui);
                }
                _ => {}
            },
            Act::Record => {
                self.recording = true;
                ui.take_shortcuts(self.win, true);
            }
            Act::NoKey => self.set_key("None"),
            Act::Style(p) => self.load_style(&p),
            Act::Mon(m) => {
                self.mon_act(m);
                self.mons_changed = true;
            }
            Act::Font(f) => self.font_act(&f),
            Act::Transfer => {
                // Window Maker does it when it sees a new number.
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                self.set("GreeterTransfer", Pl::s(t.to_string()));
                self.save();
            }
            Act::ShowSaver => {
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
                self.set("SaverTest", Pl::s(t.to_string()));
                self.save();
            }
            Act::Save => {
                // From the question before closing: leave only when nothing is left to answer.
                let leave = matches!(self.modal.take(), Some(Modal::Unsaved));
                if self.save() && leave {
                    ui.quit();
                }
            }
            Act::Revert => {
                self.changed.clear();
                self.p = Prefs::load();
                palette::follow(&self.p);
                self.outputs(ui);
            }
            Act::Close if self.pending() => self.modal = Some(Modal::Unsaved),
            Act::Close | Act::Discard => ui.quit(),
        }
    }

    /// Sliders, lists and the monitor picture follow the pointer while the button is held.
    fn follow(&mut self, r: (i32, i32, i32, i32), a: &Act, x: i32, y: i32, first: bool) {
        match a {
            Act::Slide(k, lo, hi, step) => {
                let f = ((x - r.0 - 12) as f64 / (r.2 - 86) as f64).clamp(0.0, 1.0);
                let v = lo + (f * (hi - lo) / step).round() * step;
                self.set(k, Pl::s(if *step < 1.0 { format!("{v:.1}") } else { format!("{v:.0}") }));
            }
            Act::Channel(i) => {
                if let Some(Modal::Color(_, _, c)) = &mut self.modal {
                    c[*i] = ((x - r.0 - 12) as f64 / (r.2 - 86) as f64 * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
            Act::List(id, n) => {
                let vis = ((r.3 - 2) / ROW) as usize;
                let s = self.sel.entry(id).or_default();
                if x >= r.0 + r.2 - 18 {
                    if *n > vis {
                        let len = thumb(r.3, *n, 0).1;
                        s.1 = ((y - r.1 - len / 2) as f64 / (r.3 - 2 - len).max(1) as f64 * (n - vis) as f64).round().clamp(0.0, (n - vis) as f64) as usize;
                    }
                } else if first {
                    let i = s.1 + ((y - r.1 - 1) / ROW).max(0) as usize;
                    if i < *n {
                        s.0 = i;
                        self.list_chosen(id);
                    }
                }
            }
            Act::Monitors => {
                if first {
                    let z = self.zoom(r);
                    let hit = (0..self.mons.len()).rev().find(|i| inside(self.mon_rect(&z, *i), x, y));
                    if let Some(i) = hit {
                        self.mon = i;
                        let q = self.mon_rect(&z, i);
                        self.drag = Some((x - q.0, y - q.1, z));
                    }
                } else if let Some((dx, dy, z)) = self.drag {
                    let m = &mut self.mons[self.mon];
                    let n = z.back(x - dx, y - dy);
                    if m.on && ((m.x - n.0).abs() > 8 || (m.y - n.1).abs() > 8) {
                        (m.x, m.y) = n;
                        self.mons_changed = true;
                    }
                }
            }
            _ => {}
        }
    }

    fn key(&mut self, ui: &mut Ui, sym: Keysym, text: Option<String>, m: wings::Modifiers) {
        if self.recording {
            if sym.is_modifier_key() {
                return;
            }
            self.recording = false;
            ui.take_shortcuts(self.win, false);
            let plain = !(m.ctrl || m.alt || m.logo || m.shift);
            if sym == Keysym::Escape && plain {
                return;
            }
            let Some(n) = sym.name().map(|n| n.trim_start_matches("XK_").to_string()) else { return };
            let n = if n.chars().count() == 1 { n.to_uppercase() } else { n };
            let mut s = String::new();
            for (on, t) in [(m.logo, "Mod4+"), (m.alt, "Mod1+"), (m.ctrl, "Control+"), (m.shift, "Shift+")] {
                if on {
                    s += t;
                }
            }
            return self.set_key(&(s + &n));
        }
        if let Some((k, v)) = &mut self.edit {
            if k == "search" {
                // The list changes with every letter.
                self.sel.remove("families");
            }
            if k == "find" {
                let n = self.sel.get("found").map_or(0, |s| s.0);
                let to = match sym {
                    Keysym::Return | Keysym::KP_Enter => return self.go(),
                    Keysym::Escape => return self.stop_search(),
                    Keysym::Down => n + 1,
                    Keysym::Up => n.saturating_sub(1),
                    _ => 0,
                };
                let off = self.sel.get("found").map_or(0, |s| s.1);
                self.sel.insert("found", (to, off.clamp((to + 1).saturating_sub(find::ROWS), to)));
            }
            match sym {
                Keysym::Return | Keysym::KP_Enter | Keysym::Tab => self.end_edit(),
                Keysym::Escape => self.edit = None,
                Keysym::BackSpace => {
                    v.pop();
                }
                _ => v.extend(text.unwrap_or_default().chars().filter(|c| !c.is_control() && !m.ctrl)),
            }
            return;
        }
        match (sym, &self.modal) {
            (Keysym::Escape, Some(_)) => self.act(ui, Act::Dialog(false), (0, 0, 0, 0)),
            (Keysym::f | Keysym::F, None) if m.ctrl => self.edit = Some(("find".into(), self.find.clone())),
            (Keysym::Escape, None) => self.stop_search(),
            // Just typing starts the search.
            (_, None) if !(m.ctrl || m.alt || m.logo) => {
                let t: String = text.unwrap_or_default().chars().filter(|c| !c.is_control() && !c.is_whitespace()).collect();
                if !t.is_empty() {
                    self.mark = None;
                    self.edit = Some(("find".into(), self.find.clone() + &t));
                }
            }
            (Keysym::Return | Keysym::KP_Enter, Some(Modal::Keep(..) | Modal::Color(..) | Modal::Error(_))) => self.act(ui, Act::Dialog(true), (0, 0, 0, 0)),
            _ => {}
        }
    }
}

fn cur_size(m: monitors::Mode) -> (i32, i32) {
    (m.0, m.1)
}

fn rows(v: &[(String, Act)], cur: usize) -> Vec<MenuRow<'_>> {
    v.iter().enumerate().map(|(i, r)| MenuRow { text: &r.0, right: "", sub: false, mark: Some(if i == cur { 'o' } else { ' ' }), enabled: true }).collect()
}

impl App for Wprefs {
    fn start(&mut self, ui: &mut Ui) {
        self.outputs(ui);
        match ui.window(tr("Einstellungen", "Preferences"), "WPrefs", W, H) {
            Ok(id) => self.win = id,
            Err(e) => {
                eprintln!("wprefs: {e}");
                std::process::exit(1);
            }
        }
    }

    fn event(&mut self, ui: &mut Ui, e: Event) {
        if self.menu_event(ui, &e) {
            ui.redraw(self.win);
            return;
        }
        match e {
            Event::Closed(i) if i == self.win => match self.modal {
                // Gone without an answer: the safe choice is the old setting.
                Some(Modal::Keep(..)) => {
                    self.undo_screens(ui);
                    ui.quit();
                }
                _ if self.pending() => self.modal = Some(Modal::Unsaved),
                _ => ui.quit(),
            },
            Event::Press(i, 1, x, y) if i == self.win => {
                self.ptr = (x, y);
                self.mark = None;
                if self.recording {
                    self.recording = false;
                    ui.take_shortcuts(self.win, false);
                }
                let hit = self.widgets().into_iter().rev().find(|w| w.on && !matches!(w.act, Act::None) && inside(w.r, x, y));
                if let Some(w) = hit {
                    if !matches!(&w.act, Act::Edit(k) if self.edit.as_ref().is_some_and(|e| e.0 == *k)) {
                        self.end_edit();
                    }
                    self.follow(w.r, &w.act, x, y, true);
                    self.down = Some((w.r, w.act));
                } else {
                    self.end_edit();
                }
            }
            Event::Motion(i, x, y) if i == self.win => {
                self.ptr = (x, y);
                let Some((r, a)) = self.down.take() else { return };
                self.follow(r, &a, x, y, false);
                self.down = Some((r, a));
            }
            Event::Release(i, 1, x, y) if i == self.win => {
                if self.drag.take().is_some() && self.mons_changed {
                    monitors::snap(&mut self.mons, self.mon);
                }
                if let Some((r, a)) = self.down.take().filter(|d| inside(d.0, x, y)) {
                    self.act(ui, a, r);
                }
            }
            Event::Wheel(i, d, x, y) if i == self.win => {
                let hit = self.widgets().into_iter().rev().find(|w| matches!(w.act, Act::List(..)) && inside(w.r, x, y));
                if let Some(Widget { r, act: Act::List(id, n), .. }) = hit {
                    let max = n.saturating_sub(((r.3 - 2) / ROW) as usize) as i32;
                    let s = self.sel.entry(id).or_default();
                    s.1 = (s.1 as i32 + d * 3).clamp(0, max) as usize;
                }
            }
            Event::Key { sym, text, mods } => self.key(ui, sym, text, mods),
            // Not while something is being arranged; saving a new arrangement also leads here.
            Event::Outputs if !self.mons_changed => self.outputs(ui),
            _ => return,
        }
        ui.redraw(self.win);
    }

    fn draw(&mut self, id: Id, o: &mut Image) {
        if let Some((i, title, v, cur, off, hot)) = &self.menu {
            if *i == id {
                let all = rows(v, *cur);
                let vis = &all[*off..(*off + MENU_ROWS).min(all.len())];
                let m = look::menu(&self.look, title, vis, hot.and_then(|h| h.checked_sub(*off)));
                // Rows further down may be wider than the visible ones.
                o.fill(0, 0, o.w, o.h, BLACK);
                o.fill(1, 1, o.w - 2, o.h - 2, colors().back);
                o.copy(&m, 0, 0, m.w, m.h, 0, 0);
                return;
            }
        }
        let c = colors();
        o.fill(0, 0, W, H, c.back);
        let modal = self.modal.take();
        let (f, b) = (self.font.clone(), self.bold.clone());
        let down = self.down.as_ref().filter(|d| inside(d.0, self.ptr.0, self.ptr.1)).map(|d| d.0);
        for w in self.widgets() {
            w.draw(o, &f, &b, modal.is_none() && down == Some(w.r));
        }
        let t = pages::SECTIONS[self.page];
        let searching = !self.query().is_empty();
        self.bold.draw(o, 14, 63, if searching { tr("Suche in allen Einstellungen", "Search in all settings") } else { tr(t.2, t.3) }, c.ink);
        if self.page == pages::SAVER && !searching {
            self.draw_saver(o);
        }
        if self.page == pages::SCREENS && modal.is_none() && !searching {
            self.draw_monitors(o);
        }
        if let Some(r) = self.mark.filter(|_| !searching) {
            for i in 2..4 {
                o.rect(r.0 - i, r.1 - i, r.2 + 2 * i, r.3 + 2 * i, c.warn);
            }
        }
        if self.pending() {
            self.font.draw(o, 14, H - 30, tr("Änderungen sind noch nicht gespeichert.", "Changes are not saved yet."), c.soft);
        }
        self.modal = modal;
        if self.modal.is_some() {
            let r = pages::DIALOG;
            o.fill(r.0 + 4, r.1 + 4, r.2, r.3, c.dark);
            o.fill(r.0, r.1, r.2, r.3, c.back);
            o.rect(r.0, r.1, r.2, r.3, BLACK);
            o.rect(r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2, c.light);
            for w in self.widgets() {
                w.draw(o, &f, &b, down == Some(w.r));
            }
        }
    }

    fn tick(&mut self, ui: &mut Ui) -> Duration {
        if let Some(Modal::Keep(t, _)) = &self.modal {
            if *t <= Instant::now() {
                self.undo_screens(ui);
            }
            ui.redraw(self.win);
            return Duration::from_millis(250);
        }
        if self.page == pages::SAVER && self.query().is_empty() {
            ui.redraw(self.win);
            return Duration::from_millis(wmcommon::saver::PACE);
        }
        Duration::from_millis(500)
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let page = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => Some(0),
        ["--page", p] => pages::SECTIONS.iter().position(|s| s.0 == p),
        _ => None,
    };
    let Some(page) = page else {
        println!("wprefs [--page {}]", pages::SECTIONS.map(|s| s.0).join("|"));
        return;
    };
    let p = Prefs::load();
    palette::follow(&p);
    let look = Look::new(&p);
    let (layouts, variants) = pages::keyboards();
    let mut w = Wprefs {
        changed: vec![],
        saver: None,
        page,
        win: 0,
        font: p.dialog_font(false),
        bold: p.dialog_font(true),
        look,
        icons: pages::icons(),
        sel: Default::default(),
        edit: None,
        modal: None,
        recording: false,
        mons: vec![],
        mon: 0,
        mons_changed: false,
        families: vec![],
        layouts,
        variants,
        styles: pages::styles(),
        apps: wmcommon::desktop::entries(),
        down: None,
        drag: None,
        ptr: (0, 0),
        menu: None,
        search: String::new(),
        find: String::new(),
        index: vec![],
        mark: None,
        p,
    };
    wings::main("wprefs", &mut w);
}
