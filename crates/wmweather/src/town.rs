//! The window in which the place is chosen.
use crate::net::{self, Place};
use dockapp::wmcommon::{prefs::Prefs, text::Font, tr};
use dockapp::Settings;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wings::widgets::{inside, thumb, Kind, Widget, ROW};
use wings::{App, Event, Id, Image, Keysym, Ui, Waker};

const W: i32 = 420;
const H: i32 = 332;
const ROWS: usize = 9;
const LIST: (i32, i32, i32, i32) = (14, 92, W - 28, ROWS as i32 * ROW + 2);

#[derive(Clone, Copy, PartialEq)]
enum Act {
    None,
    Search,
    List,
    Take,
    Close,
}

#[derive(Default)]
struct Found {
    /// number of the latest search; answers to older ones are dropped
    n: u32,
    busy: bool,
    list: Vec<Place>,
    note: String,
    /// just arrived
    new: bool,
}

struct Town {
    text: String,
    /// what the list belongs to
    asked: String,
    /// the text is still the old place: typing replaces it
    fresh: bool,
    sel: Option<usize>,
    off: usize,
    font: Font,
    bold: Font,
    win: Id,
    waker: Option<Waker>,
    found: Arc<Mutex<Found>>,
    down: Option<Act>,
    drag: bool,
    click: Option<(Instant, usize)>,
}

/// 3.426.354
fn thousands(n: u64) -> String {
    let d = n.to_string();
    let mut s = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            s += tr(".", ",");
        }
        s.push(c);
    }
    s
}

impl Town {
    fn widgets(&self) -> Vec<Widget<Act>> {
        let f = self.found.lock().unwrap();
        let w = |r, kind, act, on| Widget { r, kind, act, on };
        let rows = f.list.iter().map(|p| (p.name.clone(), if p.people > 0 { thousands(p.people) } else { String::new() }));
        vec![
            w((14, 10, W - 28, 20), Kind::Label(tr("Stadt, Postleitzahl oder Koordinaten (52.52, 13.41):", "Town, postal code or coordinates (52.52, 13.41):").into()), Act::None, true),
            w((14, 34, W - 28 - 98, 26), Kind::Entry(self.text.clone(), true), Act::None, true),
            w((W - 14 - 90, 34, 90, 26), Kind::Button(tr("Suchen", "Search").into()), Act::Search, !f.busy && !self.text.trim().is_empty()),
            w((14, 66, W - 28, 22), Kind::Label(if f.busy { tr("Wird gesucht…", "Searching…").into() } else { f.note.clone() }), Act::None, true),
            w(LIST, Kind::List(rows.collect(), self.sel, self.off), Act::List, true),
            w((14, H - 62, W - 28, 20), Kind::Label(tr("Suche und Wetter: Open-Meteo.com, Orte: GeoNames", "Search and weather: Open-Meteo.com, places: GeoNames").into()), Act::None, false),
            w((W - 14 - 218, H - 38, 104, 26), Kind::Button(tr("Übernehmen", "Use").into()), Act::Take, self.sel.is_some() && !f.busy),
            w((W - 14 - 104, H - 38, 104, 26), Kind::Button(tr("Schließen", "Close").into()), Act::Close, true),
        ]
    }

    fn act(&mut self, ui: &mut Ui, a: Act) {
        match a {
            Act::Search => self.search(),
            Act::Take => {
                let Some(p) = self.sel.and_then(|i| self.found.lock().unwrap().list.get(i).cloned()) else { return };
                Settings::load("wmweather").set("Place", &p.write());
                ui.quit();
            }
            Act::Close => ui.quit(),
            Act::None | Act::List => {}
        }
    }

    fn search(&mut self) {
        let t = self.text.trim().to_string();
        let Some(w) = self.waker.clone().filter(|_| !t.is_empty()) else { return };
        let n = {
            let mut f = self.found.lock().unwrap();
            (f.n, f.busy) = (f.n + 1, true);
            f.list.clear();
            f.n
        };
        (self.asked, self.sel, self.off) = (t.clone(), None, 0);
        let found = self.found.clone();
        std::thread::spawn(move || {
            let r = net::search(&t);
            let mut f = found.lock().unwrap();
            if f.n != n {
                return;
            }
            (f.busy, f.new) = (false, true);
            f.note = match r {
                Ok(v) if v.is_empty() => tr("Nichts gefunden.", "Nothing found.").into(),
                Ok(v) => {
                    f.list = v;
                    tr("Ort wählen, dann „Übernehmen“ (rechts die Einwohner):", "Choose one, then “Use” (right: inhabitants):").into()
                }
                Err(e) => format!("{} {e}", tr("Keine Antwort:", "No answer:")),
            };
            w.wake();
        });
    }

    fn select(&mut self, i: usize) {
        let n = self.found.lock().unwrap().list.len();
        if n > 0 {
            let i = i.min(n - 1);
            self.sel = Some(i);
            self.off = self.off.clamp((i + 1).saturating_sub(ROWS), i);
        }
    }
    fn scroll(&mut self, to: i32) {
        let n = self.found.lock().unwrap().list.len();
        self.off = to.clamp(0, n.saturating_sub(ROWS) as i32) as usize;
    }
    /// Moves the bar of the list to the pointer.
    fn pull(&mut self, y: i32) {
        let n = self.found.lock().unwrap().list.len();
        let len = thumb(LIST.3, n, 0).1;
        self.scroll((y - LIST.1 - len / 2) * n.saturating_sub(ROWS) as i32 / (LIST.3 - 2 - len).max(1));
    }
    fn hit(&self, x: i32, y: i32) -> Option<Act> {
        self.widgets().into_iter().find(|w| w.on && w.act != Act::None && inside(w.r, x, y)).map(|w| w.act)
    }
}

impl App for Town {
    fn start(&mut self, ui: &mut Ui) {
        self.waker = Some(ui.waker());
        match ui.window(tr("Ort für das Wetter", "Place for the weather"), "wmweather", W, H) {
            Ok(w) => self.win = w,
            Err(e) => {
                eprintln!("wmweather: {e}");
                ui.quit();
            }
        }
    }
    fn event(&mut self, ui: &mut Ui, e: Event) {
        match e {
            Event::Closed(_) => ui.quit(),
            Event::Press(_, 1, x, y) => {
                self.down = self.hit(x, y);
                if self.down == Some(Act::List) {
                    let i = self.off + ((y - LIST.1 - 1).max(0) / ROW) as usize;
                    if x >= LIST.0 + LIST.2 - 18 {
                        self.drag = true;
                        self.pull(y);
                    } else if self.click.take().is_some_and(|(t, o)| o == i && self.sel == Some(i) && t.elapsed() < Duration::from_millis(400)) {
                        self.act(ui, Act::Take);
                    } else if i < self.found.lock().unwrap().list.len() {
                        self.sel = Some(i);
                        self.click = Some((Instant::now(), i));
                    }
                }
            }
            Event::Motion(_, _, y) if self.drag => self.pull(y),
            Event::Release(_, 1, x, y) => {
                self.drag = false;
                let hit = self.hit(x, y);
                if let Some(a) = self.down.take().filter(|d| hit == Some(*d)) {
                    self.act(ui, a);
                }
            }
            Event::Wheel(_, d, x, y) if inside(LIST, x, y) => self.scroll(self.off as i32 + if d > 0 { 2 } else { -2 }),
            Event::Key { sym, text, mods } => match sym {
                Keysym::Escape => ui.quit(),
                // The first Return searches, the next one takes what is selected.
                Keysym::Return | Keysym::KP_Enter => {
                    if self.sel.is_some() && self.asked == self.text.trim() {
                        self.act(ui, Act::Take);
                    } else if !self.found.lock().unwrap().busy {
                        self.search();
                    }
                }
                Keysym::Down => self.select(self.sel.map_or(0, |i| i + 1)),
                Keysym::Up => self.select(self.sel.map_or(0, |i| i.saturating_sub(1))),
                Keysym::BackSpace => {
                    self.fresh = false;
                    self.text.pop();
                }
                _ if !mods.ctrl && !mods.alt => {
                    let t: String = text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()).collect();
                    if !t.is_empty() {
                        if std::mem::take(&mut self.fresh) {
                            self.text.clear();
                        }
                        if self.text.chars().count() < 80 {
                            self.text += &t;
                        }
                    }
                }
                _ => {}
            },
            _ => return,
        }
        ui.redraw(self.win);
    }
    fn draw(&mut self, _: Id, o: &mut Image) {
        o.fill(0, 0, W, H, wings::palette::colors().back);
        for w in self.widgets() {
            w.draw(o, &self.font, &self.bold, self.down.is_some() && self.down == Some(w.act));
        }
    }
    fn tick(&mut self, ui: &mut Ui) -> Duration {
        if std::mem::take(&mut self.found.lock().unwrap().new) {
            self.select(0);
        }
        ui.redraw(self.win);
        Duration::from_secs(3600)
    }
}

pub fn run() {
    let p = Prefs::load();
    wings::palette::follow(&p);
    let text = Place::read(&Settings::load("wmweather").text("Place")).map_or(String::new(), |p| p.short().into());
    let mut a = Town {
        fresh: !text.is_empty(),
        text,
        asked: String::new(),
        sel: None,
        off: 0,
        font: p.dialog_font(false),
        bold: p.dialog_font(true),
        win: 0,
        waker: None,
        found: Arc::default(),
        down: None,
        drag: false,
        click: None,
    };
    wings::main("wmweather", &mut a);
}
