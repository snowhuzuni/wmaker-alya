//! The window for pictures of the screen: shows what was just taken, marks, copies and saves it, and takes new ones.
//! Window Maker Alya takes the pictures and opens this window; it is asked over D-Bus.
mod folder;
mod marks;
mod places;
use folder::Saver;
use marks::{area, flatten, with_cairo, Mark, Shape, Tool, P};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use wings::palette::{self, colors};
use wings::widgets::{inside, Kind, Row, Widget, ROW};
use wings::{App, Event, Id, Image, Keysym, Modifiers, Ui};
use wmcommon::image::{BLACK, WHITE};
use wmcommon::prefs::{read_user, user_root, write_atomic, Prefs};
use wmcommon::proplist::Pl;
use wmcommon::texture::{bevel, Relief};
use wmcommon::{text::Font, tr};

/// The window for a new picture
const ASK: (i32, i32) = (430, 262);
const MIN_W: i32 = 740;
const TOP: i32 = 50;
const BOTTOM: i32 = 66;
const TOOLS: [(Tool, &str, &str); 10] = [
    (Tool::Pen, "Stift", "Pen"),
    (Tool::Marker, "Textmarker", "Highlighter"),
    (Tool::Line, "Linie", "Line"),
    (Tool::Arrow, "Pfeil", "Arrow"),
    (Tool::Rect, "Rechteck", "Rectangle"),
    (Tool::Oval, "Ellipse", "Ellipse"),
    (Tool::Text, "Text: ins Bild klicken und tippen", "Text: click into the picture and type"),
    (Tool::Number, "Nummer", "Number"),
    (Tool::Mosaic, "Verpixeln", "Pixelate"),
    (Tool::Crop, "Zuschneiden", "Crop"),
];
const COLORS: [u32; 8] = [0xffe01b24, 0xffff7800, 0xfff6d32d, 0xff2ec27e, 0xff1c71d8, 0xff9141ac, BLACK, WHITE];
const SIZES: [f64; 3] = [2.0, 4.0, 8.0];
const MODES: [(&str, &str, &str); 4] = [
    ("pick", "Bereich oder Fenster wählen", "Pick an area or window"),
    ("monitor", "Dieser Bildschirm", "This monitor"),
    ("all", "Alle Bildschirme", "All monitors"),
    ("window", "Aktives Fenster", "Focused window"),
];
const DELAYS: [u32; 4] = [0, 3, 5, 10];

#[derive(Debug, Clone, PartialEq)]
enum Act {
    None,
    Tool(usize),
    Color(usize),
    Size(usize),
    Undo,
    Redo,
    New,
    Delete,
    SaveAs,
    Copy,
    Save,
    Mode(usize),
    Delay(usize),
    Pointer,
    Take,
    /// in the window for saving: a row of the places or folders, one up, a new folder, always save here
    Places,
    Folders,
    Up,
    NewFolder,
    Always,
    /// answers of a question
    Yes,
    No,
    Cancel,
}

/// What follows once nothing can get lost any more
#[derive(Debug, Clone, Copy, PartialEq)]
enum Next {
    Quit,
    New,
}

enum Modal {
    Unsaved(Next),
    Delete,
    Name(Box<Saver>),
}

struct Opts {
    mode: usize,
    delay: usize,
    pointer: bool,
    color: usize,
    size: usize,
}

fn opts_file() -> PathBuf {
    user_root().join("Defaults/WMShot")
}
impl Opts {
    fn load() -> Opts {
        let f = opts_file();
        let p = if f.exists() { read_user(&f) } else { None }.unwrap_or(Pl::Dict(vec![]));
        let n = |k: &str, max: usize, d: usize| p.get(k).and_then(Pl::str).and_then(|s| s.parse().ok()).filter(|n| *n < max).unwrap_or(d);
        Opts { mode: n("Mode", MODES.len(), 0), delay: n("Delay", DELAYS.len(), 0), pointer: n("Pointer", 2, 0) == 1, color: n("Color", COLORS.len(), 0), size: n("Size", SIZES.len(), 1) }
    }
    fn save(&self) {
        // The folder stays in there.
        let mut p = read_user(&opts_file()).unwrap_or(Pl::Dict(vec![]));
        for (k, v) in [("Mode", self.mode), ("Delay", self.delay), ("Pointer", self.pointer.into()), ("Color", self.color), ("Size", self.size)] {
            p.set(k, Pl::s(v.to_string()));
        }
        if let Err(e) = write_atomic(&opts_file(), &p.write()) {
            eprintln!("wmshot: {e}");
        }
    }
}
/// New pictures go here from now on; None: the usual folder.
fn keep_folder(d: Option<&Path>) -> Result<(), String> {
    let mut p = read_user(&opts_file()).unwrap_or(Pl::Dict(vec![]));
    if let Pl::Dict(v) = &mut p {
        v.retain(|e| e.0 != "Folder");
    }
    if let Some(d) = d {
        p.set("Folder", Pl::s(d.to_str().ok_or("UTF-8")?));
    }
    write_atomic(&opts_file(), &p.write())
}

/// Window Maker Alya, which takes the pictures and keeps the clipboard
fn ask<B: serde::Serialize + zbus::zvariant::DynamicType>(method: &str, body: &B) -> Result<(), String> {
    let call = || -> zbus::Result<()> {
        let c = zbus::blocking::connection::Builder::session()?.method_timeout(Duration::from_secs(5)).build()?;
        zbus::blocking::Proxy::new(&c, "org.windowmaker.Alya", "/org/windowmaker/Alya/Shot", "org.windowmaker.Alya.Shot")?.call_method(method, body)?;
        Ok(())
    };
    call().map_err(|e| {
        eprintln!("wmshot: {method}: {e}");
        tr("Das geht nur in Window Maker Alya (ab 20.12.2026).", "This works in Window Maker Alya only (since 2026-12-20).").into()
    })
}

/// A name that is still free: picture.png, picture_2.png …
fn free(p: &Path) -> PathBuf {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    std::iter::once(p.to_path_buf()).chain((2..).map(|n| p.with_file_name(format!("{stem}_{n}.png")))).find(|f| !f.exists()).expect("endless")
}

struct Shot {
    opts: Opts,
    font: Font,
    bold: Font,
    win: Id,
    /// the picture as it was opened; None: asks for a new one
    base: Option<Image>,
    path: PathBuf,
    /// just taken, so this file is ours to change
    fresh: bool,
    marks: Vec<Mark>,
    redo: Vec<Mark>,
    /// marks that are in the file
    saved: Vec<Mark>,
    /// picture with all marks, and the same at the size and scale of the window
    flat: Image,
    view: Option<Image>,
    tool: usize,
    /// being drawn or typed
    active: Option<Mark>,
    modal: Option<Modal>,
    note: String,
    hover: Option<usize>,
    down: Option<Act>,
    ptr: (i32, i32),
    size: (i32, i32),
    /// when the settings were last written
    theme: Option<std::time::SystemTime>,
    /// pixels of the monitor per unit of the window
    scale: f64,
    done: (mpsc::Sender<Result<(), String>>, mpsc::Receiver<Result<(), String>>),
}

impl Shot {
    fn dirty(&self) -> bool {
        self.marks != self.saved || self.active.as_ref().is_some_and(|m| !m.empty())
    }
    fn refresh(&mut self) {
        if let Some(b) = &self.base {
            self.flat = flatten(b, &self.marks);
            self.view = None;
        }
    }
    /// Where the picture is shown: in the middle, at most pixel for pixel.
    fn place(&self) -> (i32, i32, i32, i32) {
        let (w, h) = (self.size.0 - 28, self.size.1 - TOP - BOTTOM);
        let f = (w as f64 / self.flat.w as f64).min(h as f64 / self.flat.h as f64).min(1.0 / self.scale);
        let (vw, vh) = (((self.flat.w as f64 * f) as i32).max(1), ((self.flat.h as f64 * f) as i32).max(1));
        (14 + (w - vw) / 2, TOP + (h - vh) / 2, vw, vh)
    }
    fn zoom(&self) -> f64 {
        self.place().2 as f64 / self.flat.w as f64
    }
    /// Point of the window to pixel of the picture
    fn at(&self, x: i32, y: i32) -> P {
        let (r, f) = (self.place(), self.zoom());
        (((x - r.0) as f64 / f).clamp(0.0, self.flat.w as f64), ((y - r.1) as f64 / f).clamp(0.0, self.flat.h as f64))
    }

    fn open_window(&mut self, ui: &mut Ui) {
        if self.win != 0 {
            ui.close(self.win);
        }
        self.size = match &self.base {
            None => ASK,
            Some(b) => {
                let room = |f: fn((i32, i32)) -> i32, d: i32| ui.outputs().iter().filter_map(|o| o.logical_size).map(f).min().unwrap_or(d);
                let (mw, mh) = (room(|s| s.0, 1280) * 4 / 5 - 28, room(|s| s.1, 800) * 4 / 5 - TOP - BOTTOM);
                // The monitor is not known yet, so the least enlarged one counts.
                let scale = |o: &wings::OutputInfo| Some(o.modes.iter().find(|m| m.current)?.dimensions).zip(o.logical_size).map(|(d, l)| d.0.max(d.1) as f64 / l.0.max(l.1).max(1) as f64);
                self.scale = ui.outputs().iter().filter_map(scale).reduce(f64::min).unwrap_or(1.0).max(1.0);
                let f = (mw as f64 / b.w as f64).min(mh as f64 / b.h as f64).min(1.0 / self.scale);
                (((b.w as f64 * f) as i32 + 28).max(MIN_W), ((b.h as f64 * f) as i32).max(folder::SIZE.1 + 12 - TOP - BOTTOM) + TOP + BOTTOM)
            }
        };
        match ui.window(tr("Bildschirmfoto", "Screenshot"), "wmshot", self.size.0, self.size.1) {
            Ok(id) => self.win = id,
            Err(e) => {
                eprintln!("wmshot: {e}");
                std::process::exit(1);
            }
        }
        self.view = None;
    }

    fn dialog(&self) -> (i32, i32, i32, i32) {
        let (w, h) = if matches!(self.modal, Some(Modal::Name(_))) { folder::SIZE } else { (440, 120) };
        ((self.size.0 - w) / 2, (self.size.1 - h) / 2, w, h)
    }

    fn widgets(&self) -> Vec<Widget<Act>> {
        let w = |r, kind, act| Widget { r, kind, act, on: true };
        let button = |x, y, wd, t: &str, act| Widget { r: (x, y, wd, 26), kind: Kind::Button(t.into()), act, on: true };
        let (ww, h) = self.size;
        if let Some(m) = &self.modal {
            let (x, y, dw, dh) = self.dialog();
            let b = y + dh - 36;
            let cancel = button(x + dw - 124, b, 110, tr("Abbrechen", "Cancel"), Act::Cancel);
            let text = |t: &str| w((x + 14, y + 14, dw - 28, 40), Kind::Note(t.into()), Act::None);
            return match m {
                Modal::Unsaved(_) => vec![
                    text(tr("Die Markierungen sind noch nicht gespeichert.", "The marks are not saved yet.")),
                    button(x + 14, b, 110, tr("Verwerfen", "Discard"), Act::No),
                    button(x + dw - 240, b, 110, tr("Speichern", "Save"), Act::Yes),
                    cancel,
                ],
                Modal::Delete => vec![
                    text(tr("Dieses Bildschirmfoto in den Papierkorb werfen?", "Move this screenshot to the trash?")),
                    button(x + dw - 240, b, 110, tr("Löschen", "Delete"), Act::Yes),
                    cancel,
                ],
                Modal::Name(s) => {
                    let folders = s.folders.iter().map(|f| Row { text: f.clone(), glyph: Some(places::FOLDER), head: false }).collect();
                    let places = s.places.iter().map(|p| Row { text: p.name.clone(), glyph: p.glyph, head: p.dir.is_none() }).collect();
                    let (title, dir) = match &s.new {
                        Some(n) => (tr("Neuer Ordner:", "New folder:"), Kind::Entry(n.clone(), true)),
                        None => (tr("Ordner:", "Folder:"), Kind::Entry(s.dir.to_string_lossy().into_owned(), false)),
                    };
                    vec![
                        w((x + 14, y + 12, 90, 26), Kind::Label("Name:".into()), Act::None),
                        w((x + 108, y + 12, dw - 122, 26), Kind::Entry(s.name.clone(), s.new.is_none()), Act::None),
                        w((x + 14, y + 44, 90, 26), Kind::Label(title.into()), Act::None),
                        w((x + 108, y + 44, dw - 122 - 96, 26), dir, Act::None),
                        Widget { on: s.new.is_none() && s.dir.parent().is_some(), ..button(x + dw - 104, y + 44, 90, tr("Nach oben", "Up"), Act::Up) },
                        w((x + 14, y + 78, 180, folder::LIST_H), Kind::Tree(places, s.here(), s.places_off), Act::Places),
                        w((x + 200, y + 78, dw - 214, folder::LIST_H), Kind::Tree(folders, s.sel, s.off), Act::Folders),
                        w((x + 14, y + 84 + folder::LIST_H, dw - 28, 22), Kind::Check(tr("Neue Bildschirmfotos immer hier speichern", "Always save new screenshots here").into(), s.always()), Act::Always),
                        Widget { on: s.new.is_none(), ..button(x + 14, b, 130, tr("Neuer Ordner…", "New folder…"), Act::NewFolder) },
                        button(x + dw - 240, b, 110, if s.new.is_some() { tr("Anlegen", "Create") } else { tr("Speichern", "Save") }, Act::Yes),
                        cancel,
                    ]
                }
            };
        }
        if self.base.is_none() {
            let mut v = vec![w((14, 12, 246, 128), Kind::Group(tr("Aufnehmen", "Take").into()), Act::None), w((270, 12, 146, 128), Kind::Group(tr("Verzögerung", "Delay").into()), Act::None)];
            for (i, m) in MODES.iter().enumerate() {
                v.push(w((28, 34 + i as i32 * 25, 224, 22), Kind::Radio(tr(m.1, m.2).into(), self.opts.mode == i), Act::Mode(i)));
            }
            for (i, d) in DELAYS.iter().enumerate() {
                let t = if *d == 0 { tr("keine", "none").to_string() } else { format!("{d} {}", tr("Sekunden", "seconds")) };
                v.push(w((284, 34 + i as i32 * 25, 124, 22), Kind::Radio(t, self.opts.delay == i), Act::Delay(i)));
            }
            v.push(w((28, 150, ww - 56, 22), Kind::Check(tr("Mauszeiger mit aufnehmen", "Include the mouse pointer").into(), self.opts.pointer), Act::Pointer));
            v.push(w((14, 182, ww - 28, 34), Kind::Note(self.note.clone()), Act::None));
            v.push(button(ww - 260, h - 36, 120, tr("Schließen", "Close"), Act::Cancel));
            v.push(button(ww - 134, h - 36, 120, tr("Aufnehmen", "Take"), Act::Take));
            return v;
        }
        let mut v = vec![];
        let ink = |on| if on { colors().select_ink } else { colors().ink };
        for i in 0..TOOLS.len() {
            v.push(w((14 + i as i32 * 34, 9, 33, 32), Kind::Icon(icon(TOOLS[i].0, ink(self.tool == i)), self.tool == i), Act::Tool(i)));
        }
        for (i, c) in COLORS.iter().enumerate() {
            v.push(w((366 + i as i32 * 24, 13, 24, 24), Kind::Swatch(*c), Act::Color(i)));
        }
        for (i, s) in SIZES.iter().enumerate() {
            v.push(w((568 + i as i32 * 28, 11, 27, 28), Kind::Icon(dot(*s, ink(self.opts.size == i)), self.opts.size == i), Act::Size(i)));
        }
        for (i, (a, on)) in [(Act::Undo, !self.marks.is_empty()), (Act::Redo, !self.redo.is_empty())].into_iter().enumerate() {
            v.push(Widget { r: (660 + i as i32 * 34, 9, 33, 32), kind: Kind::Icon(turn(i == 1, on), false), act: a, on });
        }
        v.push(w((16, h - BOTTOM + 6, ww - 32, 18), Kind::Label(self.line()), Act::None));
        let y = h - 36;
        v.push(button(14, y, 110, tr("Neues Foto…", "New picture…"), Act::New));
        v.push(Widget { on: self.fresh, ..button(130, y, 90, tr("Löschen", "Delete"), Act::Delete) });
        v.push(button(ww - 374, y, 140, tr("Speichern unter…", "Save as…"), Act::SaveAs));
        v.push(button(ww - 228, y, 104, tr("Kopieren", "Copy"), Act::Copy));
        v.push(Widget { on: self.dirty(), ..button(ww - 118, y, 104, tr("Speichern", "Save"), Act::Save) });
        v
    }

    /// The line below the picture
    fn line(&self) -> String {
        if let Some(i) = self.hover {
            return tr(TOOLS[i].1, TOOLS[i].2).into();
        }
        let d = if self.dirty() { tr("  ·  Markierungen nicht gespeichert", "  ·  marks not saved") } else { "" };
        let n = if self.note.is_empty() { String::new() } else { format!("{}  ·  ", self.note) };
        format!("{n}{}  ·  {} x {}{d}", self.path.file_name().unwrap_or_default().to_string_lossy(), self.flat.w, self.flat.h)
    }

    /// Takes over what is being typed.
    fn finish(&mut self) {
        if let Some(m) = self.active.take().filter(|m| !m.empty()) {
            self.marks.push(m);
            self.redo.clear();
            self.refresh();
        }
    }

    fn write(&mut self, to: PathBuf) -> bool {
        self.finish();
        let put = || -> Result<(), String> {
            let e = |e: std::io::Error| e.to_string();
            let tmp = to.with_file_name(format!(".{}.new", to.file_name().unwrap_or_default().to_string_lossy()));
            std::fs::create_dir_all(to.parent().unwrap_or(Path::new("/"))).map_err(e)?;
            std::fs::write(&tmp, self.flat.png()?).map_err(e)?;
            std::fs::rename(&tmp, &to).map_err(|x| {
                let _ = std::fs::remove_file(&tmp);
                x.to_string()
            })
        };
        match put() {
            Ok(()) => {
                (self.saved, self.path, self.fresh) = (self.marks.clone(), to, true);
                self.note = tr("Gespeichert", "Saved").into();
                true
            }
            Err(e) => {
                self.note = format!("{}: {e}", tr("Nicht gespeichert", "Not saved"));
                false
            }
        }
    }
    /// A picture from elsewhere stays as it is, the marks go into a copy.
    fn save(&mut self) -> bool {
        let to = if self.fresh {
            self.path.clone()
        } else {
            free(&self.path.with_file_name(format!("{}_{}.png", self.path.file_stem().unwrap_or_default().to_string_lossy(), tr("markiert", "marked"))))
        };
        self.write(to)
    }
    fn save_as(&mut self, name: &str, dir: &Path) -> bool {
        let n = name.trim();
        if n.is_empty() || n.ends_with('/') {
            return false;
        }
        let p = match n.strip_prefix("~/") {
            Some(r) => wmcommon::desktop::home().join(r),
            // Without a folder it goes into the one that is shown.
            None => dir.join(n),
        };
        let p = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) { p } else { PathBuf::from(format!("{}.png", p.display())) };
        if p.exists() && p != self.path {
            self.note = format!("{}: {}", tr("Gibt es schon", "Already exists"), p.display());
            return false;
        }
        self.write(p)
    }
    fn copy(&mut self, ui: &Ui) {
        self.finish();
        self.note = tr("Kopiere…", "Copying…").into();
        let (img, tx, wake) = (self.flat.clone(), self.done.0.clone(), ui.waker());
        std::thread::spawn(move || {
            let _ = tx.send(img.png().and_then(|b| ask("Copy", &(b,))));
            wake.wake();
        });
    }

    fn go(&mut self, ui: &mut Ui, n: Next) {
        match n {
            Next::Quit => ui.quit(),
            Next::New => {
                (self.base, self.active) = (None, None);
                (self.marks, self.saved, self.redo) = Default::default();
                self.note.clear();
                self.open_window(ui);
            }
        }
    }
    fn leave(&mut self, ui: &mut Ui, n: Next) {
        self.finish();
        if self.base.is_some() && self.dirty() {
            self.modal = Some(Modal::Unsaved(n));
        } else {
            self.go(ui, n);
        }
    }

    fn act(&mut self, ui: &mut Ui, a: Act) {
        if !matches!(a, Act::Color(_) | Act::Size(_) | Act::None) {
            // Colour and size may still change while typing.
            self.finish();
        }
        match a {
            Act::None => {}
            Act::Tool(i) => self.tool = i,
            Act::Color(i) => {
                self.opts.color = i;
                self.opts.save();
            }
            Act::Size(i) => {
                self.opts.size = i;
                self.opts.save();
            }
            Act::Undo => {
                if let Some(m) = self.marks.pop() {
                    self.redo.push(m);
                    self.refresh();
                }
            }
            Act::Redo => {
                if let Some(m) = self.redo.pop() {
                    self.marks.push(m);
                    self.refresh();
                }
            }
            Act::New => self.leave(ui, Next::New),
            Act::Delete => self.modal = Some(Modal::Delete),
            Act::SaveAs => {
                self.note.clear();
                self.modal = Some(Modal::Name(Box::new(Saver::new(&self.path))));
            }
            Act::Copy => self.copy(ui),
            Act::Save => {
                self.save();
            }
            Act::Mode(i) => self.opts.mode = i,
            Act::Delay(i) => self.opts.delay = i,
            Act::Pointer => self.opts.pointer ^= true,
            Act::Take => {
                self.opts.save();
                // The picture is taken a moment later, when this window is gone.
                match ask("Take", &(MODES[self.opts.mode].0, DELAYS[self.opts.delay], self.opts.pointer)) {
                    Ok(()) => ui.quit(),
                    Err(e) => self.note = e,
                }
            }
            Act::Cancel if self.modal.is_none() => ui.quit(),
            Act::Cancel => match &mut self.modal {
                // First only the new folder is given up.
                Some(Modal::Name(s)) if s.new.is_some() => (s.new, s.note) = (None, String::new()),
                _ => self.modal = None,
            },
            Act::Places | Act::Folders | Act::Up | Act::NewFolder | Act::Always => self.browse(a),
            Act::No => {
                if let Some(Modal::Unsaved(n)) = self.modal.take() {
                    self.go(ui, n);
                }
            }
            Act::Yes => match self.modal.take() {
                Some(Modal::Unsaved(n)) => {
                    if self.save() {
                        self.go(ui, n);
                    }
                }
                Some(Modal::Delete) => {
                    let r = std::process::Command::new("gio").arg("trash").arg("--").arg(&self.path).status();
                    if r.is_ok_and(|s| s.success()) {
                        ui.quit();
                    } else {
                        self.note = tr("Der Papierkorb nimmt es nicht an.", "The trash does not take it.").into();
                    }
                }
                Some(Modal::Name(mut s)) if s.new.is_some() => {
                    s.make();
                    self.modal = Some(Modal::Name(s));
                }
                Some(Modal::Name(mut s)) => {
                    self.note.clear();
                    if !self.save_as(&s.name, &s.dir) {
                        s.note = std::mem::take(&mut self.note);
                        self.modal = Some(Modal::Name(s));
                    } else if let Some(c) = s.change(self.path.parent().unwrap_or(Path::new("/"))) {
                        self.note = match keep_folder(c.as_deref()) {
                            Ok(()) => tr("Gespeichert, neuer Ordner gemerkt", "Saved, folder remembered").into(),
                            Err(e) => format!("{}: {e}", tr("Gespeichert, aber der Ordner nicht gemerkt", "Saved, but the folder is not remembered")),
                        };
                    }
                }
                None => {}
            },
        }
        self.restyle();
    }
    /// A click in the window for saving
    fn browse(&mut self, a: Act) {
        let (_, y, _, _) = self.dialog();
        let (px, row) = (self.ptr.0, (self.ptr.1 - y - 79).max(0) / ROW);
        let Some(r) = self.widgets().into_iter().find(|w| w.act == a).map(|w| w.r) else { return };
        let Some(Modal::Name(s)) = &mut self.modal else { return };
        match a {
            Act::Places | Act::Folders if px >= r.0 + r.2 - 18 => {
                // Beside the thumb of the scroll bar: one page
                let d = folder::ROWS as i32 - 1;
                s.scroll(a == Act::Places, if self.ptr.1 < r.1 + r.3 / 2 { -d } else { d });
            }
            Act::Places | Act::Folders if s.just_opened() => {}
            Act::Places => {
                if let Some(p) = s.places.get(s.places_off + row as usize).and_then(|p| p.dir.clone()) {
                    s.open(p);
                }
            }
            Act::Folders => s.enter(s.off + row as usize),
            Act::Up => s.up(),
            Act::NewFolder => (s.new, s.note) = (Some(String::new()), String::new()),
            _ => s.toggle(),
        }
    }
    /// What is being typed follows the chosen colour and size.
    fn restyle(&mut self) {
        if let Some(m) = &mut self.active {
            (m.color, m.size) = (COLORS[self.opts.color], SIZES[self.opts.size]);
        }
    }

    fn press(&mut self, x: i32, y: i32) {
        self.finish();
        let (tool, p) = (TOOLS[self.tool].0, self.at(x, y));
        self.note.clear();
        let number = self.marks.iter().filter(|m| m.tool == Tool::Number).count() as u32 + 1;
        let shape = match tool {
            Tool::Pen | Tool::Marker => Shape::Path(vec![p]),
            Tool::Text => Shape::Text(p, String::new()),
            Tool::Number => Shape::Number(p, number),
            _ => Shape::Span(p, p),
        };
        self.active = Some(Mark { tool, shape, color: COLORS[self.opts.color], size: SIZES[self.opts.size] });
    }
    fn pull(&mut self, x: i32, y: i32, even: bool) {
        let p = self.at(x, y);
        let Some(m) = &mut self.active else { return };
        let tool = m.tool;
        match &mut m.shape {
            Shape::Path(v) => {
                if v.last() != Some(&p) {
                    v.push(p);
                }
            }
            Shape::Span(a, b) => {
                *b = p;
                if even {
                    // Square and circle, or a straight line
                    let (dx, dy) = (p.0 - a.0, p.1 - a.1);
                    if matches!(tool, Tool::Line | Tool::Arrow) {
                        *b = if dx.abs() > 2.0 * dy.abs() {
                            (p.0, a.1)
                        } else if dy.abs() > 2.0 * dx.abs() {
                            (a.0, p.1)
                        } else {
                            let d = dx.abs().min(dy.abs());
                            (a.0 + d * dx.signum(), a.1 + d * dy.signum())
                        };
                    } else {
                        let d = dx.abs().min(dy.abs());
                        *b = (a.0 + d * dx.signum(), a.1 + d * dy.signum());
                    }
                }
            }
            Shape::Number(q, _) => *q = p,
            Shape::Text(..) => {}
        }
    }

    fn key(&mut self, ui: &mut Ui, sym: Keysym, text: Option<String>, m: Modifiers) {
        let typed = || text.clone().unwrap_or_default().chars().filter(|c| !c.is_control() && !(m.ctrl || m.alt || m.logo)).collect::<String>();
        let enter = matches!(sym, Keysym::Return | Keysym::KP_Enter);
        if let Some(d) = &mut self.modal {
            match (sym, d) {
                (Keysym::Escape, _) => self.act(ui, Act::Cancel),
                (_, Modal::Name(_) | Modal::Unsaved(_)) if enter => self.act(ui, Act::Yes),
                // While a new folder gets its name, the lists stay where they are.
                (Keysym::Up | Keysym::Down | Keysym::Left | Keysym::Right, Modal::Name(s)) if s.new.is_some() => {}
                (Keysym::Up, Modal::Name(s)) if m.alt => s.up(),
                (Keysym::Up, Modal::Name(s)) => s.step(-1),
                (Keysym::Down, Modal::Name(s)) => s.step(1),
                (Keysym::Left, Modal::Name(s)) => s.up(),
                (Keysym::Right, Modal::Name(s)) => {
                    if let Some(i) = s.sel {
                        s.enter(i);
                    }
                }
                (Keysym::BackSpace, Modal::Name(s)) => {
                    s.new.as_mut().unwrap_or(&mut s.name).pop();
                }
                (_, Modal::Name(s)) => s.new.as_mut().unwrap_or(&mut s.name).push_str(&typed()),
                _ => {}
            }
            return;
        }
        if self.base.is_none() {
            return match sym {
                Keysym::Escape => ui.quit(),
                _ if enter => self.act(ui, Act::Take),
                _ => {}
            };
        }
        if let Some(Mark { shape: Shape::Text(_, t), .. }) = &mut self.active {
            if !m.ctrl {
                match sym {
                    Keysym::Escape => self.active = None,
                    Keysym::BackSpace => {
                        t.pop();
                    }
                    _ if enter && m.shift => t.push('\n'),
                    _ if enter => self.finish(),
                    _ => t.push_str(&typed()),
                }
                return;
            }
        }
        match sym {
            Keysym::Escape if self.active.is_some() => self.active = None,
            Keysym::Escape => self.leave(ui, Next::Quit),
            Keysym::Delete if self.fresh => self.act(ui, Act::Delete),
            _ if !m.ctrl => {}
            Keysym::Z => self.act(ui, Act::Redo),
            Keysym::z if m.shift => self.act(ui, Act::Redo),
            Keysym::z => self.act(ui, Act::Undo),
            Keysym::y => self.act(ui, Act::Redo),
            Keysym::c => self.act(ui, Act::Copy),
            Keysym::S => self.act(ui, Act::SaveAs),
            Keysym::s if m.shift => self.act(ui, Act::SaveAs),
            Keysym::s if self.dirty() => self.act(ui, Act::Save),
            Keysym::n => self.act(ui, Act::New),
            _ => {}
        }
    }

    fn draw_picture(&mut self, o: &mut Image) {
        let r = self.place();
        let mut back = Image::new(self.size.0 - 22, self.size.1 - TOP - BOTTOM + 6, colors().dark);
        bevel(&mut back, Relief::Sunken);
        o.copy(&back, 0, 0, back.w, back.h, 11, TOP - 3);
        if self.view.as_ref().is_none_or(|v| v.s != o.s) {
            self.view = Some(self.flat.scale(r.2, r.3));
        }
        if let Some(v) = &self.view {
            o.copy(v, 0, 0, r.2, r.3, r.0, r.1);
        }
        let Some(m) = &self.active else { return };
        let (s, f) = (o.s as f64, self.zoom());
        with_cairo(o, |c| {
            c.scale(s, s);
            c.rectangle(r.0 as f64, r.1 as f64, r.2 as f64, r.3 as f64);
            c.clip();
            c.translate(r.0 as f64, r.1 as f64);
            c.scale(f, f);
            match (&m.shape, m.tool) {
                (Shape::Span(a, b), Tool::Crop | Tool::Mosaic) => {
                    let z = area(*a, *b);
                    if m.tool == Tool::Crop {
                        // What will be cut off goes dark.
                        c.set_fill_rule(pangocairo::cairo::FillRule::EvenOdd);
                        c.rectangle(0.0, 0.0, r.2 as f64 / f, r.3 as f64 / f);
                        c.rectangle(z.0, z.1, z.2, z.3);
                        c.set_source_rgba(0.0, 0.0, 0.0, 0.55);
                        let _ = c.fill();
                    }
                    for (w, g) in [(3.0, 0.0), (1.0, 1.0)] {
                        c.set_source_rgb(g, g, g);
                        c.set_line_width(w / f);
                        c.rectangle(z.0, z.1, z.2, z.3);
                        let _ = c.stroke();
                    }
                }
                _ => m.paint(c, true),
            }
        });
    }
}

/// Small pictures for the buttons, drawn with the tools themselves
fn icon(tool: Tool, ink: u32) -> Image {
    let mut o = Image::new(22, 22, 0);
    let s = o.s as f64;
    let m = |tool, shape, size| Mark { tool, shape, color: ink, size };
    let wave = || Shape::Path(vec![(3.0, 17.0), (7.0, 8.0), (11.0, 14.0), (15.0, 5.0), (19.0, 10.0)]);
    let span = || Shape::Span((3.5, 18.5), (18.5, 3.5));
    with_cairo(&mut o, |c| {
        c.scale(s, s);
        match tool {
            Tool::Pen => m(tool, wave(), 1.8).paint(c, false),
            Tool::Marker => {
                Mark { tool, shape: Shape::Path(vec![(5.0, 11.0), (17.0, 11.0)]), color: 0xffffd500, size: 1.5 }.paint(c, false);
                Mark { tool, shape: Shape::Path(vec![(5.0, 11.0), (17.0, 11.0)]), color: 0xffffd500, size: 1.5 }.paint(c, false);
                m(Tool::Pen, Shape::Path(vec![(5.0, 11.0), (17.0, 11.0)]), 1.5).paint(c, false);
            }
            Tool::Line => m(tool, span(), 1.8).paint(c, false),
            Tool::Arrow => m(tool, span(), 1.5).paint(c, false),
            Tool::Rect => m(tool, Shape::Span((3.0, 5.0), (19.0, 17.0)), 1.6).paint(c, false),
            Tool::Oval => m(tool, Shape::Span((2.0, 5.0), (20.0, 17.0)), 1.6).paint(c, false),
            Tool::Text => {
                for p in [vec![(4.0, 5.0), (18.0, 5.0)], vec![(11.0, 5.0), (11.0, 18.0)]] {
                    m(Tool::Pen, Shape::Path(p), 2.4).paint(c, false);
                }
            }
            Tool::Number => m(tool, Shape::Number((11.0, 11.0), 1), 0.0).paint(c, false),
            Tool::Mosaic => {
                for i in 0..16 {
                    let g = [0.0, 0.75, 0.35, 0.55][(i * 7 / 3 + i / 4) % 4];
                    c.set_source_rgb(g, g, g);
                    c.rectangle(3.0 + (i % 4) as f64 * 4.0, 3.0 + (i / 4) as f64 * 4.0, 4.0, 4.0);
                    let _ = c.fill();
                }
            }
            Tool::Crop => {
                for p in [vec![(6.0, 2.0), (6.0, 16.0), (20.0, 16.0)], vec![(2.0, 6.0), (16.0, 6.0), (16.0, 20.0)]] {
                    m(Tool::Pen, Shape::Path(p), 1.8).paint(c, false);
                }
            }
        }
    });
    o
}
fn dot(size: f64, ink: u32) -> Image {
    let mut o = Image::new(18, 18, 0);
    let s = o.s as f64;
    with_cairo(&mut o, |c| {
        c.scale(s, s);
        Mark { tool: Tool::Pen, shape: Shape::Path(vec![(9.0, 9.0)]), color: ink, size: size * 1.3 + 1.0 }.paint(c, false);
    });
    o
}
/// Arrow back, or mirrored forward
fn turn(forward: bool, on: bool) -> Image {
    let mut o = Image::new(22, 22, 0);
    let s = o.s as f64;
    with_cairo(&mut o, |c| {
        c.scale(s, s);
        if forward {
            c.translate(22.0, 0.0);
            c.scale(-1.0, 1.0);
        }
        marks::ink(c, if on { colors().ink } else { colors().off }, 1.0);
        c.set_line_width(2.2);
        c.arc(11.0, 13.0, 6.0, std::f64::consts::PI * 1.15, std::f64::consts::PI * 2.4);
        let _ = c.stroke();
        c.move_to(2.5, 12.5);
        c.line_to(4.0, 4.5);
        c.line_to(10.5, 9.5);
        c.close_path();
        let _ = c.fill();
    });
    o
}

impl App for Shot {
    fn start(&mut self, ui: &mut Ui) {
        self.open_window(ui);
    }

    fn event(&mut self, ui: &mut Ui, e: Event) {
        match e {
            Event::Closed(i) if i == self.win => {
                if self.modal.is_none() {
                    self.leave(ui, Next::Quit);
                }
            }
            Event::Press(i, 1, x, y) if i == self.win => {
                self.ptr = (x, y);
                self.down = self.widgets().into_iter().rev().find(|w| w.on && w.act != Act::None && inside(w.r, x, y)).map(|w| w.act);
                if self.down.is_none() && self.modal.is_none() && self.base.is_some() && inside(self.place(), x, y) {
                    self.press(x, y);
                }
            }
            Event::Motion(i, x, y) if i == self.win => {
                self.ptr = (x, y);
                let over = self.widgets().into_iter().find(|w| inside(w.r, x, y)).and_then(|w| if let Act::Tool(i) = w.act { Some(i) } else { None });
                let drawing = self.down.is_none() && self.active.as_ref().is_some_and(|m| m.tool != Tool::Text);
                if drawing {
                    self.pull(x, y, ui.mods().shift);
                } else if over == self.hover && self.down.is_none() {
                    return;
                }
                self.hover = over.filter(|_| !drawing);
            }
            Event::Release(i, 1, x, y) if i == self.win => {
                if let Some(a) = self.down.take() {
                    if self.widgets().iter().any(|w| w.on && w.act == a && inside(w.r, x, y)) {
                        self.act(ui, a);
                    }
                } else if self.active.as_ref().is_some_and(|m| m.tool != Tool::Text) {
                    self.pull(x, y, ui.mods().shift);
                    self.finish();
                }
            }
            Event::Wheel(i, d, x, y) if i == self.win => {
                let over = self.widgets().into_iter().find(|w| matches!(w.act, Act::Places | Act::Folders) && inside(w.r, x, y)).map(|w| w.act);
                let (Some(a), Some(Modal::Name(s))) = (over, &mut self.modal) else { return };
                s.scroll(a == Act::Places, d * 3);
            }
            Event::Leave(i) if i == self.win => self.hover = None,
            Event::Key { sym, text, mods } => self.key(ui, sym, text, mods),
            _ => return,
        }
        ui.redraw(self.win);
    }

    fn draw(&mut self, _: Id, o: &mut Image) {
        self.scale = o.s as f64;
        let c = colors();
        o.fill(0, 0, o.w, o.h, c.back);
        if self.base.is_some() {
            self.draw_picture(o);
        }
        let modal = self.modal.take();
        for w in self.widgets() {
            let down = modal.is_none() && self.down.as_ref() == Some(&w.act) && inside(w.r, self.ptr.0, self.ptr.1);
            w.draw(o, &self.font, &self.bold, down);
            if w.act == Act::Color(self.opts.color) {
                for i in 0..2 {
                    o.rect(w.r.0 + i, w.r.1 + i, w.r.2 - 2 * i, w.r.3 - 2 * i, if i == 0 { BLACK } else { WHITE });
                }
            }
        }
        self.modal = modal;
        if self.modal.is_some() {
            let r = self.dialog();
            o.fill(r.0 + 4, r.1 + 4, r.2, r.3, c.dark);
            o.fill(r.0, r.1, r.2, r.3, c.back);
            o.rect(r.0, r.1, r.2, r.3, BLACK);
            o.rect(r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2, c.light);
            for w in self.widgets() {
                w.draw(o, &self.font, &self.bold, self.down.as_ref() == Some(&w.act) && inside(w.r, self.ptr.0, self.ptr.1));
            }
            // Why a name or folder was not taken
            if let Some(Modal::Name(s)) = &self.modal {
                self.font.draw(o, r.0 + 14, r.1 + 116 + folder::LIST_H, &self.font.shrink(&s.note, r.2 - 28), c.warn);
            }
        }
    }

    fn tick(&mut self, ui: &mut Ui) -> Duration {
        while let Ok(r) = self.done.1.try_recv() {
            self.note = match r {
                Ok(()) => tr("In die Zwischenablage kopiert", "Copied to the clipboard").into(),
                Err(e) => e,
            };
            ui.redraw(self.win);
        }
        // Another theme was chosen meanwhile.
        let t = changed();
        if t != self.theme {
            self.theme = t;
            palette::follow(&Prefs::load());
            ui.redraw(self.win);
        }
        Duration::from_secs(1)
    }
}

fn changed() -> Option<std::time::SystemTime> {
    std::fs::metadata(Prefs::path()).ok()?.modified().ok()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let fresh = a.first().is_some_and(|a| a == "--new");
    let files = &a[usize::from(fresh)..];
    if files.len() > 1 || files.first().is_some_and(|f| f.starts_with('-')) {
        println!("wmshot [--new] [picture.png]\n  without a picture it asks what to take\n  --new  the picture was just taken: marks go into the same file");
        return;
    }
    let path = files.first().map(|f| std::path::absolute(f).unwrap_or_else(|_| f.into())).unwrap_or_default();
    let base = (!files.is_empty()).then(|| {
        Image::load(&path, 512).unwrap_or_else(|| {
            eprintln!("wmshot: {}: {}", path.display(), tr("kein lesbares Bild", "not a readable picture"));
            std::process::exit(1)
        })
    });
    let p = Prefs::load();
    palette::follow(&p);
    let mut s = Shot {
        opts: Opts::load(),
        font: p.dialog_font(false),
        bold: p.dialog_font(true),
        win: 0,
        flat: base.clone().unwrap_or_default(),
        base,
        path,
        fresh,
        marks: vec![],
        redo: vec![],
        saved: vec![],
        view: None,
        tool: 0,
        active: None,
        modal: None,
        note: if fresh { tr("Gespeichert und kopiert", "Saved and copied").into() } else { String::new() },
        hover: None,
        down: None,
        ptr: (0, 0),
        size: ASK,
        theme: changed(),
        scale: 1.0,
        done: mpsc::channel(),
    };
    wings::main("wmshot", &mut s);
}
