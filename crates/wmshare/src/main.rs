//! Asks what to share when a program such as Discord or a browser wants to show the screen.
//! xdg-desktop-portal-wlr starts it: the choices come line by line on standard input, the chosen line goes to
//! standard output. No output means no.
use std::time::{Duration, Instant};
use wings::widgets::{inside, thumb, Kind, Widget, ROW};
use wings::{App, Event, Id, Image, Keysym, Ui};
use wmcommon::prefs::Prefs;
use wmcommon::{text::Font, tr};

const W: i32 = 460;
const H: i32 = 330;
const LIST: (i32, i32, i32, i32) = (14, 50, W - 28, 12 * ROW + 2);

#[derive(Clone, Copy, PartialEq)]
enum Act {
    None,
    List,
    Share,
    Cancel,
}

struct Share {
    /// line as it goes back, and what is shown
    rows: Vec<(String, (String, String))>,
    sel: usize,
    off: usize,
    last: Option<(usize, Instant)>,
    down: Option<Act>,
    /// the same thing was chosen a moment ago
    again: bool,
    /// the scroll bar is held
    scroll: bool,
    font: Font,
    bold: Font,
    win: Id,
}

/// Where the last choice is kept for a short time. Browsers ask twice for a window. Answering by itself
/// would let any program in, so the choice is only offered first.
fn last_file() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("wmshare-last"))
}
/// Titles change, the identifier of a window does not.
fn ident(l: &str) -> &str {
    if l.starts_with("Window: ") {
        l.rsplit_once(" (").map_or(l, |t| t.1)
    } else {
        l
    }
}

fn shown(l: &str) -> Option<(String, String)> {
    if let Some(m) = l.strip_prefix("Monitor: ") {
        let (n, about) = m.split_once(' ').unwrap_or((m, ""));
        return Some((format!("{} {n}", tr("Bildschirm", "Monitor")), about.chars().take(30).collect()));
    }
    let w = l.strip_prefix("Window: ")?;
    // The identifier at the end means nothing to anybody.
    let t = w.rsplit_once(" (").map_or(w, |t| t.0);
    Some((if t.trim().is_empty() { tr("Fenster ohne Titel", "Untitled window").into() } else { t.to_string() }, tr("Fenster", "Window").into()))
}

impl Share {
    fn vis() -> usize {
        ((LIST.3 - 2) / ROW) as usize
    }
    fn max_off(&self) -> usize {
        self.rows.len().saturating_sub(Share::vis())
    }
    fn widgets(&self) -> Vec<Widget<Act>> {
        let w = |r, kind, act| Widget { r, kind, act, on: true };
        let rows = self.rows.iter().map(|r| (self.bold.shrink(&r.1 .0, LIST.2 - 60 - self.font.width(&r.1 .1)), r.1 .1.clone())).collect();
        vec![
            w(
                (14, 10, W - 28, 34),
                Kind::Note(
                    if self.again {
                        tr(
                            "Das Programm fragt noch einmal nach, erst für die Vorschau, dann für die Übertragung. Eingabetaste: wie eben.",
                            "The program asks again, first for the preview, then for sharing. Return: same as before.",
                        )
                    } else {
                        tr(
                            "Ein Programm möchte deinen Bildschirm oder ein Fenster übertragen. Was darf es sehen?",
                            "A program wants to share your screen or a window. What may it see?",
                        )
                    }
                    .into(),
                ),
                Act::None,
            ),
            w(LIST, Kind::List(rows, Some(self.sel), self.off), Act::List),
            w((W - 260, H - 36, 120, 26), Kind::Button(tr("Nichts zeigen", "Show nothing").into()), Act::Cancel),
            w((W - 134, H - 36, 120, 26), Kind::Button(tr("Übertragen", "Share").into()), Act::Share),
        ]
    }
    fn finish(&self, ui: &mut Ui, a: Act) {
        if a == Act::Share {
            if let Some(r) = self.rows.get(self.sel) {
                println!("{}", r.0);
                if let Some(f) = last_file() {
                    let _ = std::fs::write(f, ident(&r.0));
                }
            }
        }
        if a != Act::None && a != Act::List {
            ui.quit();
        }
    }
    fn bar(&mut self, y: i32) {
        let (n, vis) = (self.rows.len(), Share::vis());
        if n > vis {
            let len = thumb(LIST.3, n, 0).1;
            let f = (y - LIST.1 - len / 2) as f64 / (LIST.3 - 2 - len).max(1) as f64;
            self.off = (f * (n - vis) as f64).round().clamp(0.0, (n - vis) as f64) as usize;
        }
    }
}

impl App for Share {
    fn start(&mut self, ui: &mut Ui) {
        match ui.window(tr("Bildschirm übertragen", "Share the screen"), "WMShare", W, H) {
            Ok(id) => self.win = id,
            Err(e) => {
                eprintln!("wmshare: {e}");
                std::process::exit(1);
            }
        }
    }
    fn event(&mut self, ui: &mut Ui, e: Event) {
        match e {
            Event::Closed(_) => ui.quit(),
            Event::Press(_, 1, x, y) => {
                self.down = self.widgets().into_iter().find(|w| w.act != Act::None && inside(w.r, x, y)).map(|w| w.act);
                if self.down == Some(Act::List) {
                    if x >= LIST.0 + LIST.2 - 18 {
                        self.scroll = true;
                        self.bar(y);
                    } else {
                        let i = self.off + ((y - LIST.1 - 1) / ROW).max(0) as usize;
                        if i < self.rows.len() {
                            self.sel = i;
                            if self.last.is_some_and(|(n, t)| n == i && t.elapsed() < Duration::from_millis(400)) {
                                self.finish(ui, Act::Share);
                            }
                            self.last = Some((i, Instant::now()));
                        }
                    }
                }
            }
            Event::Motion(_, _, y) if self.scroll => self.bar(y),
            Event::Release(_, 1, x, y) => {
                self.scroll = false;
                if let Some(a) = self.down.take() {
                    if self.widgets().iter().any(|w| w.act == a && inside(w.r, x, y)) {
                        self.finish(ui, a);
                    }
                }
            }
            Event::Wheel(_, d, ..) => self.off = (self.off as i32 + d * 3).clamp(0, self.max_off() as i32) as usize,
            Event::Key { sym, .. } => {
                match sym {
                    Keysym::Escape => self.finish(ui, Act::Cancel),
                    Keysym::Return | Keysym::KP_Enter => self.finish(ui, Act::Share),
                    Keysym::Down => self.sel = (self.sel + 1).min(self.rows.len().saturating_sub(1)),
                    Keysym::Up => self.sel = self.sel.saturating_sub(1),
                    _ => {}
                }
                self.off = self.off.clamp((self.sel + 1).saturating_sub(Share::vis()), self.sel);
            }
            _ => return,
        }
        ui.redraw(self.win);
    }
    fn draw(&mut self, _: Id, o: &mut Image) {
        o.fill(0, 0, W, H, wings::palette::colors().back);
        for w in self.widgets() {
            w.draw(o, &self.font, &self.bold, self.down == Some(w.act));
        }
    }
    fn tick(&mut self, _: &mut Ui) -> Duration {
        Duration::from_secs(3600)
    }
}

fn main() {
    if std::env::args().len() > 1 {
        println!("wmshare: started by xdg-desktop-portal-wlr, reads choices from standard input");
        return;
    }
    let rows: Vec<_> = std::io::stdin().lines().map_while(Result::ok).filter_map(|l| shown(&l).map(|s| (l, s))).collect();
    if rows.is_empty() {
        return;
    }
    let recent = last_file().filter(|f| f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(120))));
    let last = recent.and_then(|f| std::fs::read_to_string(f).ok());
    let sel = last.and_then(|l| rows.iter().position(|r| ident(&r.0) == l));
    let p = Prefs::load();
    wings::palette::follow(&p);
    let mut a = Share {
        rows,
        sel: sel.unwrap_or(0),
        again: sel.is_some(),
        off: sel.unwrap_or(0).saturating_sub(Share::vis() - 1),
        last: None,
        down: None,
        scroll: false,
        font: p.dialog_font(false),
        bold: p.dialog_font(true),
        win: 0,
    };
    wings::main("wmshare", &mut a);
}

#[test]
fn labels() {
    assert_eq!(shown("Monitor: DP-1 Iiyama PL2783Q").unwrap().1, "Iiyama PL2783Q");
    assert_eq!(shown("Window: a (b) - Firefox (Xy12)").unwrap().0, "a (b) - Firefox");
    assert_eq!(ident("Window: a (b) - Firefox (Xy12)"), "Xy12)");
    assert!(shown("x").is_none());
}
