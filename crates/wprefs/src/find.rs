//! Search through all sections. It reads the pages themselves, so every setting that is shown can be found,
//! in German and in English.
use crate::pages::SECTIONS;
use crate::{Act, Wprefs, H, TOP, W};
use wings::widgets::{Kind, Widget, ROW};
use wmcommon::{prefs::in_other_language, tr};

type Rect = (i32, i32, i32, i32);
pub const ENTRY: Rect = (W - 224, 61, 210, 23);
const LIST: Rect = (14, TOP + 34, W - 28, 18 * ROW + 2);
pub const ROWS: usize = 18;

/// Lists whose rows are settings, not values
const ROWS_OF: [&str; 3] = ["keys", "fontfor", "parts"];
/// Other words people look for
const ALIAS: [(&str, &str); 25] = [
    ("XdgAutostart", "autostart updater anmeldung login tray cachy arch-update"),
    ("Volumes", "usb stick sd karte laufwerk drive mount auswerfen eject"),
    ("Launcher", "rofi spotlight krunner suche search starten menu"),
    ("AppTheme", "nachtmodus night theme thema farbschema gtk qt adwaita breeze"),
    ("AdaptiveSync", "vrr g-sync variable gaming game fps"),
    ("KeyboardLayout", "sprache language qwertz qwerty"),
    ("LockAfter", "passwort password"),
    ("SaverLockAfter", "passwort password screensaver sperre lock"),
    ("Saver", "screensaver matrix"),
    ("SaverWhenLocked", "screensaver sperre sperren lock super+l"),
    ("ScreenOff", "dpms strom energie power standby display bildschirm abschalten"),
    ("Notifications", "benachrichtigungen notifications notify popup"),
    ("LevelDisplay", "osd volume ton helligkeit"),
    ("ClipboardHistory", "clipboard copy paste kopieren einfügen"),
    ("SaveSessionOnExit", "session autostart restore wiederherstellen"),
    ("PointerSpeed", "sensitivity empfindlichkeit"),
    ("PointerFlat", "acceleration beschleunigung"),
    ("DisableDock", "leiste panel taskbar"),
    ("X11ScaledByCompositor", "xwayland hidpi unscharf blurry"),
    ("Terminal", "konsole console shell"),
    ("ScreenshotWindow", "bildschirmfoto screenshot aufnahme druck markieren spectacle wmshot"),
    ("FileManager", "dateimanager dateien ordner explorer files folder dolphin standard default"),
    ("GreeterSync", "login greetd greeter"),
    ("WindowSnapping", "tiling kacheln"),
    ("DialogFont", "greeter login lock"),
];

#[derive(Clone)]
pub struct Item {
    title: String,
    /// more words, all in small letters
    more: String,
    page: usize,
    r: Rect,
    row: Option<(&'static str, usize)>,
}

fn text(k: &Kind) -> Option<&str> {
    match k {
        Kind::Group(t) | Kind::Label(t) | Kind::Check(t, _) | Kind::Radio(t, _) | Kind::Button(t) => Some(t),
        _ => None,
    }
}

/// Names of the settings and the choices behind a widget
fn words(a: &Act, out: &mut String) {
    let mut key = |k: &str| {
        *out += &format!(" {k} ");
        *out += ALIAS.iter().find(|a| a.0 == k).map_or("", |a| a.1);
    };
    match a {
        Act::Set(k, _) | Act::Slide(k, ..) | Act::Edit(k) | Act::Color(k, _) => key(k),
        Act::Menu(t, v, _) => {
            if let Some((_, Act::Set(k, _))) = v.first() {
                key(k);
            }
            *out += t;
            for (n, _) in v.iter().take(40) {
                *out += " ";
                *out += n;
            }
        }
        _ => {}
    }
}

/// 0 is best; None does not match.
fn rank(i: &Item, q: &str) -> Option<u8> {
    let has = |t: &str, w: &str| t.contains(w) || t.replace([' ', '-'], "").contains(w);
    let title = i.title.to_lowercase();
    let mut r = 0;
    for w in q.split_whitespace() {
        if !has(&title, w) {
            has(&i.more, w).then_some(())?;
            r = 1;
        }
    }
    Some(r)
}

impl Wprefs {
    fn index(&mut self) -> Vec<Item> {
        let (page, sel) = (self.page, self.sel.clone());
        let mut v: Vec<Item> = vec![];
        for (p, s) in SECTIONS.iter().enumerate() {
            self.page = p;
            let here = self.page_widgets();
            let there = in_other_language(|| self.page_widgets());
            let section = format!("{} {} {}", s.0, s.2, s.3);
            v.push(Item { title: tr(s.2, s.3).into(), more: section.to_lowercase(), page: p, r: (0, 0, 0, 0), row: None });
            let same = here.len() == there.len();
            let mut group = None;
            for (i, w) in here.iter().enumerate() {
                let other = there.get(i).filter(|_| same);
                let mut more = String::from(" ");
                words(&w.act, &mut more);
                if let Some(o) = other {
                    more += text(&o.kind).unwrap_or("");
                    words(&o.act, &mut more);
                }
                match (&w.kind, &w.act) {
                    (Kind::List(rows, ..), Act::List(id, _)) if ROWS_OF.contains(id) => {
                        let o = other.and_then(|o| match &o.kind {
                            Kind::List(r, ..) => Some(r),
                            _ => None,
                        });
                        for (n, r) in rows.iter().enumerate() {
                            let t = o.and_then(|o| o.get(n)).map_or("", |r| r.0.as_str());
                            v.push(Item { title: r.0.trim().into(), more: t.into(), page: p, r: w.r, row: Some((id, n)) });
                        }
                    }
                    (Kind::Note(t), _) => {
                        // Small print explains the group above it, or the last setting.
                        let t = format!(
                            " {t} {}",
                            other.map_or("", |o| match &o.kind {
                                Kind::Note(t) => t,
                                _ => "",
                            })
                        );
                        let last = v.len() - 1;
                        v[group.unwrap_or(last)].more += &t;
                    }
                    (k, _) => match text(k).map(|t| t.trim().trim_end_matches(':')).filter(|t| t.chars().count() > 1) {
                        Some(t) => {
                            if matches!(k, Kind::Group(_)) {
                                group = Some(v.len());
                            }
                            v.push(Item { title: t.into(), more, page: p, r: w.r, row: None });
                        }
                        // The menu, slider or entry next to a label
                        None => v.last_mut().expect("the section itself").more += &more,
                    },
                }
            }
        }
        (self.page, self.sel) = (page, sel);
        v.iter_mut().for_each(|i| i.more = i.more.to_lowercase());
        v
    }

    /// What is typed at the moment, in small letters
    pub fn query(&self) -> String {
        self.edit.as_ref().filter(|e| e.0 == "find").map_or(&self.find, |e| &e.1).trim().to_lowercase()
    }

    pub fn hits(&mut self) -> Vec<Item> {
        let q = self.query();
        if self.index.is_empty() {
            self.index = self.index();
        }
        let mut v: Vec<(u8, &Item)> = self.index.iter().filter_map(|i| Some((rank(i, &q)?, i))).collect();
        v.sort_by_key(|i| i.0);
        let mut out: Vec<Item> = vec![];
        for (_, i) in v {
            if !out.iter().any(|o| o.page == i.page && o.title == i.title) {
                out.push(i.clone());
            }
        }
        out
    }

    pub fn find_page(&mut self) -> Vec<Widget<Act>> {
        let v = self.hits();
        let n = v.len();
        let s = self.sel.entry("found").or_default();
        s.0 = s.0.min(n.saturating_sub(1));
        let s = *s;
        let t = match n {
            0 => tr("Nichts gefunden.", "Nothing found.").to_string(),
            1 => tr("Ein Treffer:", "One result:").into(),
            _ => format!("{n} {}", tr("Treffer:", "results:")),
        };
        let rows = v.into_iter().map(|i| (self.font.shrink(&i.title, LIST.2 - 220), tr(SECTIONS[i.page].2, SECTIONS[i.page].3).to_string())).collect();
        let w = |r, kind, act| Widget { r, kind, act, on: true };
        vec![
            w((14, TOP + 8, W - 28, 22), Kind::Label(t), Act::None),
            w(LIST, Kind::List(rows, Some(s.0), s.1), Act::List("found", n)),
            w(
                (14, H - 78, W - 28, 34),
                Kind::Note(
                    tr("Klick oder Eingabetaste öffnet die Seite und umrahmt die Einstellung.", "A click or Return opens the page and frames the setting.").into(),
                ),
                Act::None,
            ),
        ]
    }

    /// Opens the page of the selected result.
    pub fn go(&mut self) {
        let i = self.sel.get("found").map_or(0, |s| s.0);
        let Some(i) = self.hits().into_iter().nth(i) else { return };
        self.stop_search();
        self.page = i.page;
        self.mark = Some(i.r).filter(|r| r.2 > 0);
        if let Some((id, n)) = i.row {
            let vis = ((i.r.3 - 2) / ROW) as usize;
            self.sel.insert(id, (n, n.saturating_sub(vis / 2)));
            self.list_chosen(id);
            // The frame belongs around the row alone.
            let off = self
                .page_widgets()
                .into_iter()
                .find_map(|w| match (w.kind, w.act) {
                    (Kind::List(v, _, o), Act::List(l, _)) if l == id => Some(o.min(v.len().saturating_sub(vis))),
                    _ => None,
                })
                .unwrap_or(0);
            self.sel.insert(id, (n, off));
            self.mark = Some((i.r.0 + 1, i.r.1 + 1 + (n - off.min(n)) as i32 * ROW, i.r.2 - 18, ROW));
        }
    }

    pub fn stop_search(&mut self) {
        if self.edit.as_ref().is_some_and(|e| e.0 == "find") {
            self.edit = None;
        }
        self.find.clear();
        self.index.clear();
        self.sel.remove("found");
    }
}

#[test]
fn ranks() {
    let i = Item { title: "Dunkelmodus".into(), more: " apptheme dark mode: nachtmodus".into(), page: 0, r: (0, 0, 0, 0), row: None };
    assert_eq!((rank(&i, "dunkel"), rank(&i, "dark mode"), rank(&i, "darkmode"), rank(&i, "dark maus")), (Some(0), Some(1), Some(1), None));
}
