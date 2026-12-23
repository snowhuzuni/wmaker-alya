//! The sections. Only settings that Window Maker Alya really knows are offered.
use crate::monitors::{self, hz, Monitor};
use crate::{Act, FontAct, Modal, MonAct, Wprefs, H, TOP, W};
use std::path::{Path, PathBuf};
use wings::widgets::{Kind, Widget, DARK, ROW};
use wings::Image;
use wmcommon::image::{color, BLACK, WHITE};
use wmcommon::prefs::{data_roots, load_pixmap};
use wmcommon::saver::Saver;
use wmcommon::texture::{bevel, Relief, Texture};
use wmcommon::{
    text::{font_parts, font_spec, Font},
    tr, Pl,
};

type Wd = Widget<Act>;
type Rect = (i32, i32, i32, i32);

/// name for --page, icon, title
pub const SECTIONS: [(&str, &str, &str, &str); 16] = [
    ("focus", "windowfocus", "Fokus", "Window focus"),
    ("windows", "whandling", "Fenster", "Window handling"),
    ("workspaces", "workspace", "Arbeitsflächen", "Workspaces"),
    ("dock", "dockclipdrawersection", "Dock, Clip und Icons", "Dock, Clip and icons"),
    ("screens", "", "Bildschirme", "Monitors"),
    ("appearance", "appearance", "Erscheinungsbild", "Appearance"),
    ("fonts", "fonts", "Schriften", "Fonts"),
    ("keyboard", "keyboardprefs", "Tastatur", "Keyboard"),
    ("shortcuts", "keyshortcuts", "Tastenkürzel", "Keyboard shortcuts"),
    ("mouse", "mousesettings", "Maus und Touchpad", "Mouse and touchpad"),
    ("corners", "hotcorners", "Aktive Ecken", "Hot corners"),
    ("notices", "", "Meldungen und Anzeigen", "Messages and displays"),
    ("saver", "", "Bildschirmschoner", "Screen saver"),
    ("lock", "", "Bildschirmsperre", "Screen lock"),
    ("login", "", "Anmeldebildschirm", "Login screen"),
    ("expert", "expert", "Sonstiges", "Miscellaneous"),
];
pub const SCREENS: usize = 4;
pub const SAVER: usize = 12;
/// the little monitor on the page of the screen saver
const TUBE: Rect = (34, TOP + 32, 320, 200);
pub const DIALOG: Rect = ((W - 400) / 2, 150, 400, 210);

const KEYS: [(&str, &str, &str); 52] = [
    ("RootMenuKey", "Hauptmenü öffnen", "Open applications menu"),
    ("WindowListKey", "Fensterliste öffnen", "Open window list"),
    ("WindowMenuKey", "Fenstermenü öffnen", "Open window commands menu"),
    ("RunKey", "Programm ausführen", "Run a program"),
    ("LauncherKey", "Anwendungsstarter", "Program launcher"),
    ("TerminalKey", "Terminal öffnen", "Open a terminal"),
    ("FileManagerKey", "Dateimanager öffnen", "Open the file manager"),
    ("CloseKey", "Fenster schließen", "Close window"),
    ("FullscreenKey", "Vollbild an und aus", "Fullscreen on and off"),
    ("LockKey", "Bildschirm sperren", "Lock the screen"),
    ("ExitKey", "Abmelden (Window Maker beenden)", "Log out (exit Window Maker)"),
    ("PartialCaptureKey", "Bildschirmfoto: Bereich oder Fenster wählen", "Screenshot: pick an area or window"),
    ("PartialCaptureKey2", "Bildschirmfoto: Bereich oder Fenster, zweite Taste", "Screenshot: area or window, second key"),
    ("LucynaShotKey", "Lucyna Shot: Bereich fotografieren", "Lucyna Shot: capture an area"),
    ("LucynaRecordKey", "Lucyna Shot: Bereich filmen, noch einmal beendet", "Lucyna Shot: record an area, again to stop"),
    ("ScreenCaptureKey", "Bildschirmfoto: alles", "Screenshot: everything"),
    ("WindowCaptureKey", "Bildschirmfoto: aktives Fenster", "Screenshot: focused window"),
    ("ClipboardKey", "Verlauf der Zwischenablage", "Clipboard history"),
    ("NotificationsKey", "Verlauf der Meldungen", "Message history"),
    ("SaverKey", "Bildschirmschoner starten", "Start the screen saver"),
    ("VolumeUpKey", "Lauter", "Volume up"),
    ("VolumeDownKey", "Leiser", "Volume down"),
    ("MuteKey", "Ton aus und an", "Mute and unmute"),
    ("MicMuteKey", "Mikrofon aus und an", "Mute and unmute the microphone"),
    ("BrightnessUpKey", "Heller", "Brightness up"),
    ("BrightnessDownKey", "Dunkler", "Brightness down"),
    ("MediaPlayKey", "Musik und Video: Wiedergabe und Pause", "Players: play and pause"),
    ("MediaStopKey", "Musik und Video: Stopp", "Players: stop"),
    ("MediaNextKey", "Musik und Video: nächster Titel", "Players: next title"),
    ("MediaPrevKey", "Musik und Video: voriger Titel", "Players: previous title"),
    ("FocusNextKey", "Nächstes Fenster", "Focus next window"),
    ("FocusPrevKey", "Voriges Fenster", "Focus previous window"),
    ("MiniaturizeKey", "Fenster verkleinern", "Miniaturize window"),
    ("HideKey", "Programm ausblenden", "Hide application"),
    ("HideOthersKey", "Andere ausblenden", "Hide others"),
    ("MaximizeKey", "Maximieren", "Maximize"),
    ("VMaximizeKey", "Vertikal maximieren", "Maximize vertically"),
    ("HMaximizeKey", "Horizontal maximieren", "Maximize horizontally"),
    ("LHMaximizeKey", "Linke Hälfte", "Left half"),
    ("RHMaximizeKey", "Rechte Hälfte", "Right half"),
    ("THMaximizeKey", "Obere Hälfte", "Top half"),
    ("BHMaximizeKey", "Untere Hälfte", "Bottom half"),
    ("TLCMaximizeKey", "Ecke oben links", "Top left corner"),
    ("TRCMaximizeKey", "Ecke oben rechts", "Top right corner"),
    ("BLCMaximizeKey", "Ecke unten links", "Bottom left corner"),
    ("BRCMaximizeKey", "Ecke unten rechts", "Bottom right corner"),
    ("ShadeKey", "Fenster einrollen", "Shade window"),
    ("OmnipresentKey", "Auf allen Arbeitsflächen", "Show on all workspaces"),
    ("RaiseKey", "Fenster nach vorn", "Raise window"),
    ("LowerKey", "Fenster nach hinten", "Lower window"),
    ("NextWorkspaceKey", "Nächste Arbeitsfläche", "Next workspace"),
    ("PrevWorkspaceKey", "Vorige Arbeitsfläche", "Previous workspace"),
];

const FONTS: [(&str, &str, &str); 7] = [
    ("WindowTitleFont", "Fenstertitel", "Window title"),
    ("MenuTitleFont", "Menütitel", "Menu title"),
    ("MenuTextFont", "Menütext", "Menu text"),
    ("IconTitleFont", "Icontitel", "Icon title"),
    ("ClipTitleFont", "Clip-Titel", "Clip title"),
    ("LargeDisplayFont", "Arbeitsflächenname", "Workspace name"),
    ("DialogFont", "Dialoge, Sperre und Anmeldung", "Dialogs, lock and login"),
];

/// Parts of the screen: texture and colour of its text.
const PARTS: [(&str, &str, &str, &str); 7] = [
    ("FTitleBack", "FTitleColor", "Titel des aktiven Fensters", "Title of the focused window"),
    ("UTitleBack", "UTitleColor", "Titel anderer Fenster", "Title of other windows"),
    ("ResizebarBack", "", "Größenleiste", "Resize bar"),
    ("MenuTitleBack", "MenuTitleColor", "Menütitel", "Menu title"),
    ("MenuTextBack", "MenuTextColor", "Menüeinträge", "Menu items"),
    ("IconBack", "IconTitleColor", "Icons und Dock", "Icons and dock"),
    ("WorkspaceBack", "", "Arbeitsfläche", "Workspace"),
];

fn w(r: Rect, kind: Kind, act: Act) -> Wd {
    Widget { r, kind, act, on: true }
}

pub fn icons() -> Vec<Image> {
    let find = |n: &str| data_roots().iter().find_map(|r| Image::load(&r.join(format!("WPrefs/{n}.xpm")), 48));
    SECTIONS
        .iter()
        .map(|s| match s.0 {
            "screens" => {
                let mut i = Image::new(48, 48, 0);
                i.fill(3, 6, 42, 30, 0xff666666);
                i.rect(3, 6, 42, 30, BLACK);
                i.fill(7, 10, 34, 22, 0xff505075);
                i.rect(7, 10, 34, 22, BLACK);
                i.fill(10, 13, 14, 10, 0xffaaaaaa);
                i.fill(10, 13, 14, 3, BLACK);
                i.fill(36, 12, 3, 18, 0xffa6a6b6);
                i.fill(20, 36, 8, 5, 0xff555555);
                i.fill(13, 41, 22, 3, 0xff666666);
                i.rect(13, 40, 22, 4, BLACK);
                i
            }
            "saver" => {
                let mut i = Image::new(48, 48, 0);
                i.fill(3, 4, 42, 34, 0xff666666);
                i.rect(3, 4, 42, 34, BLACK);
                i.fill(7, 8, 34, 26, BLACK);
                for (x, y, s) in
                    [(11, 12, 1), (18, 25, 1), (23, 20, 1), (27, 16, 2), (14, 18, 2), (34, 11, 2), (33, 26, 3), (21, 11, 1), (10, 28, 2), (26, 29, 1), (37, 20, 1)]
                {
                    i.fill(x, y, s, s, if s == 1 { 0xffaaaaaa } else { WHITE });
                }
                i.fill(20, 38, 8, 4, 0xff555555);
                i.fill(13, 41, 22, 3, 0xff666666);
                i.rect(13, 40, 22, 4, BLACK);
                i
            }
            "notices" => {
                let mut i = Image::new(48, 48, 0);
                // A message, and below it the green bars of the level
                i.fill(5, 5, 38, 23, 0xffaaaaaa);
                i.rect(5, 5, 38, 23, BLACK);
                i.fill(6, 6, 36, 5, BLACK);
                i.fill(38, 7, 3, 3, 0xffaaaaaa);
                i.fill(10, 14, 8, 10, 0xffc8a040);
                i.rect(10, 14, 8, 10, BLACK);
                for (y, w) in [(15, 17), (18, 13), (21, 15)] {
                    i.fill(22, y, w, 1, BLACK);
                }
                i.fill(5, 32, 38, 12, 0xffa0a0a0);
                i.rect(5, 32, 38, 12, BLACK);
                i.fill(7, 34, 34, 8, 0xff040806);
                for n in 0..8 {
                    i.fill(9 + n * 4, 36, 3, 4, if n < 5 { 0xff50ffa0 } else { 0xff103020 });
                }
                i
            }
            "login" => {
                let mut i = Image::new(48, 48, 0);
                i.fill(3, 4, 42, 34, 0xff505075);
                i.rect(3, 4, 42, 34, BLACK);
                i.fill(10, 12, 28, 19, 0xffaaaaaa);
                i.rect(10, 12, 28, 19, BLACK);
                i.fill(11, 13, 26, 4, BLACK);
                i.fill(14, 21, 20, 6, WHITE);
                i.rect(14, 21, 20, 6, 0xff555555);
                for n in 0..3 {
                    i.fill(17 + n * 4, 23, 2, 2, BLACK);
                }
                i.fill(20, 38, 8, 4, 0xff555555);
                i.fill(13, 41, 22, 3, 0xff666666);
                i.rect(13, 40, 22, 4, BLACK);
                i
            }
            "lock" => {
                let mut i = Image::new(48, 48, 0);
                for d in 0..5 {
                    let c = if d == 0 || d == 4 { BLACK } else { 0xffc8c8c8 };
                    i.rect(14 + d, 6 + d, 20 - 2 * d, 24, c);
                }
                i.fill(9, 20, 30, 23, 0xffc8a040);
                i.rect(9, 20, 30, 23, BLACK);
                i.fill(10, 21, 28, 2, 0xfff0d080);
                i.fill(22, 27, 4, 5, BLACK);
                i.fill(23, 32, 2, 6, BLACK);
                i
            }
            _ => find(s.1).unwrap_or_else(|| Image::new(48, 48, 0)),
        })
        .collect()
}

/// Layouts and variants as X knows them: (name, description), (layout, variant, description)
pub fn keyboards() -> (Vec<(String, String)>, Vec<(String, String, String)>) {
    let s = std::fs::read_to_string("/usr/share/X11/xkb/rules/base.lst").or_else(|_| std::fs::read_to_string("/usr/share/X11/xkb/rules/evdev.lst")).unwrap_or_default();
    let (mut l, mut v, mut sec) = (vec![], vec![], "");
    for line in s.lines() {
        if let Some(n) = line.strip_prefix("! ") {
            sec = n.trim();
        } else if let Some((a, d)) = line.trim().split_once(char::is_whitespace) {
            match sec {
                "layout" if a != "custom" => l.push((a.to_string(), d.trim().to_string())),
                "variant" => {
                    if let Some((lay, t)) = d.trim().split_once(": ") {
                        v.push((lay.to_string(), a.to_string(), t.to_string()));
                    }
                }
                _ => {}
            }
        }
    }
    if tr("de", "en") == "de" {
        let mo = std::fs::read("/usr/share/locale/de/LC_MESSAGES/xkeyboard-config.mo").unwrap_or_default();
        let t = translations(&mo).unwrap_or_default();
        for d in l.iter_mut().map(|e| &mut e.1).chain(v.iter_mut().map(|e| &mut e.2)) {
            if let Some(n) = t.get(d.as_str()) {
                *d = n.clone();
            }
        }
    }
    l.sort_by_key(|e| e.1.to_lowercase());
    l.insert(0, (String::new(), tr("Wie im System eingestellt", "As set in the system").into()));
    (l, v)
}

/// Reads a compiled gettext catalogue.
fn translations(b: &[u8]) -> Option<std::collections::HashMap<String, String>> {
    let n = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize);
    if n(0)? != 0x950412de {
        return None;
    }
    let (count, ids, strs) = (n(8)?, n(12)?, n(16)?);
    let text = |table: usize, i: usize| -> Option<String> {
        let (len, at) = (n(table + i * 8)?, n(table + i * 8 + 4)?);
        Some(String::from_utf8_lossy(b.get(at..at.checked_add(len)?)?).into_owned())
    };
    (0..count).map(|i| Some((text(ids, i)?, text(strs, i)?))).collect()
}

pub fn styles() -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = vec![];
    for r in data_roots() {
        for e in ["Styles", "Themes"].iter().flat_map(|d| std::fs::read_dir(r.join(d)).into_iter().flatten().flatten()) {
            let n = e.file_name().to_string_lossy().into_owned();
            if let Some(b) = n.strip_suffix(".style").or_else(|| n.strip_suffix(".themed")) {
                if v.iter().all(|x| x.0 != b) {
                    v.push((b.into(), e.path()));
                }
            }
        }
    }
    v.sort_by_key(|x| x.0.to_lowercase());
    v
}

/// Translation between the picture and the arrangement.
#[derive(Clone, Copy)]
pub struct Zoom {
    x: i32,
    y: i32,
    f: f64,
}
impl Zoom {
    pub fn back(&self, x: i32, y: i32) -> (i32, i32) {
        (((x - self.x) as f64 / self.f) as i32, ((y - self.y) as f64 / self.f) as i32)
    }
}

impl Wprefs {
    /// The chosen screen saver at work in a little monitor.
    pub fn draw_saver(&mut self, o: &mut Image) {
        let (x, y, w, h) = TUBE;
        o.fill(x - 14, y - 14, w + 28, h + 28, 0xff666666);
        o.rect(x - 14, y - 14, w + 28, h + 28, BLACK);
        o.fill(x - 13, y - 13, w + 26, 1, 0xffaaaaaa);
        o.rect(x - 1, y - 1, w + 2, h + 2, BLACK);
        o.fill(x + w / 2 - 30, y + h + 14, 60, 10, 0xff555555);
        o.fill(x + w / 2 - 70, y + h + 24, 140, 6, 0xff666666);
        o.rect(x + w / 2 - 70, y + h + 24, 140, 6, BLACK);
        let (kind, pw, ph) = (self.st("Saver").to_string(), o.p(w), o.p(h));
        if !self.saver.as_ref().is_some_and(|s| s.0 == kind && (s.1.w, s.1.h) == (pw, ph)) {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
            self.saver = Some((kind.clone(), Saver::new(&kind, pw, ph, t, &self.bold)));
        }
        if let Some((_, s)) = &mut self.saver {
            s.step();
            let at = (o.p(x), o.p(y));
            o.draw_px(&s.px, pw, at.0, at.1);
        }
    }
}

fn lock_times() -> [(&'static str, &'static str); 8] {
    [
        ("0", tr("Nie", "Never")),
        ("1", tr("1 Minute", "1 minute")),
        ("3", tr("3 Minuten", "3 minutes")),
        ("5", tr("5 Minuten", "5 minutes")),
        ("10", tr("10 Minuten", "10 minutes")),
        ("15", tr("15 Minuten", "15 minutes")),
        ("30", tr("30 Minuten", "30 minutes")),
        ("60", tr("1 Stunde", "1 hour")),
    ]
}

/// Counted from the lock. Without a time of its own the usual one counts there too.
fn locked_saver_times() -> [(&'static str, &'static str); 7] {
    [
        ("0", tr("Wie sonst", "As usual")),
        ("1", tr("1 Minute", "1 minute")),
        ("2", tr("2 Minuten", "2 minutes")),
        ("5", tr("5 Minuten", "5 minutes")),
        ("10", tr("10 Minuten", "10 minutes")),
        ("15", tr("15 Minuten", "15 minutes")),
        ("30", tr("30 Minuten", "30 minutes")),
    ]
}

/// Counted from the start of the saver.
fn saver_lock_times() -> [(&'static str, &'static str); 8] {
    [
        ("0", tr("Nie", "Never")),
        ("now", tr("Sofort", "At once")),
        ("1", tr("1 Minute", "1 minute")),
        ("2", tr("2 Minuten", "2 minutes")),
        ("5", tr("5 Minuten", "5 minutes")),
        ("10", tr("10 Minuten", "10 minutes")),
        ("15", tr("15 Minuten", "15 minutes")),
        ("30", tr("30 Minuten", "30 minutes")),
    ]
}

const PICTURE: Rect = (14, TOP + 6, W - 28, 200);

impl Wprefs {
    fn check(&self, r: Rect, k: &str, t: &str) -> Wd {
        w(r, Kind::Check(t.into(), self.flag(k)), Act::Set(k.into(), Pl::s(if self.flag(k) { "NO" } else { "YES" })))
    }
    /// A check box that is on when the setting is off.
    fn uncheck(&self, r: Rect, k: &str, t: &str) -> Wd {
        w(r, Kind::Check(t.into(), !self.flag(k)), Act::Set(k.into(), Pl::s(if self.flag(k) { "NO" } else { "YES" })))
    }
    fn radio(&self, r: Rect, k: &str, v: &str, t: &str) -> Wd {
        w(r, Kind::Radio(t.into(), self.st(k).eq_ignore_ascii_case(v)), Act::Set(k.into(), Pl::s(v)))
    }
    fn slider(&self, r: Rect, k: &str, range: (f64, f64, f64), default: f64, unit: &str) -> Wd {
        let v = self.st(k).parse::<f64>().unwrap_or(default);
        let t = if range.2 < 1.0 { format!("{v:.1}{unit}") } else { format!("{v:.0}{unit}") };
        w(r, Kind::Slider((v - range.0) / (range.1 - range.0), t), Act::Slide(k.into(), range.0, range.1, range.2))
    }
    /// A menu of fixed values for one setting.
    fn choice(&self, r: Rect, k: &str, title: &str, v: &[(&str, &str)]) -> Wd {
        let cur = v.iter().position(|o| o.0.eq_ignore_ascii_case(self.st(k)));
        let t = cur.map_or(self.st(k), |c| v[c].1).to_string();
        w(r, Kind::Pop(t), Act::Menu(title.into(), v.iter().map(|o| (o.1.to_string(), Act::Set(k.into(), Pl::s(o.0)))).collect(), cur.unwrap_or(usize::MAX)))
    }
    fn entry(&self, r: Rect, k: &str) -> Wd {
        let e = self.edit.as_ref().filter(|e| e.0 == k);
        w(r, Kind::Entry(e.map_or_else(|| self.entry_text(k), |e| e.1.clone()), e.is_some()), Act::Edit(k.into()))
    }
    fn list(&self, r: Rect, id: &'static str, v: Vec<(String, String)>, sel: bool) -> Wd {
        let s = self.sel.get(id).copied().unwrap_or_default();
        let n = v.len();
        w(r, Kind::List(v, sel.then_some(s.0), s.1), Act::List(id, n))
    }
    fn chosen(&self, id: &'static str) -> usize {
        self.sel.get(id).map_or(0, |s| s.0)
    }
    /// Selects a row once, when the page is first shown.
    fn preselect(&mut self, id: &'static str, i: Option<usize>, vis: usize) {
        self.sel.entry(id).or_insert_with(|| i.map_or((usize::MAX, 0), |i| (i, i.saturating_sub(vis / 2))));
    }

    /// Text of an entry; corners and colours are parts of a list.
    pub fn entry_text(&self, k: &str) -> String {
        match k.split_once('#') {
            Some(("HotCornerActions", n)) => {
                let t = self.raw("HotCornerActions").and_then(Pl::arr).and_then(|a| a.get(n.parse::<usize>().ok()?)?.str()).unwrap_or("");
                if t.eq_ignore_ascii_case("none") {
                    String::new()
                } else {
                    t.into()
                }
            }
            Some(("color", _)) => match &self.modal {
                Some(Modal::Color(_, _, c)) => format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
                _ => String::new(),
            },
            _ if k == "search" => self.search.clone(),
            _ if k == "find" => self.find.clone(),
            _ => self.st(k).to_string(),
        }
    }
    pub fn entered(&mut self, k: &str, v: &str) {
        match k.split_once('#') {
            Some(("HotCornerActions", n)) => {
                let mut a: Vec<Pl> = (0..4).map(|i| self.raw("HotCornerActions").and_then(Pl::arr).and_then(|a| a.get(i).cloned()).unwrap_or(Pl::s("None"))).collect();
                a[n.parse::<usize>().unwrap_or(0).min(3)] = Pl::s(if v.trim().is_empty() { "None" } else { v.trim() });
                self.set("HotCornerActions", Pl::Arr(a));
            }
            Some(("color", _)) => {
                if let (Some(c), Some(Modal::Color(_, _, o))) = (color(v.trim()), &mut self.modal) {
                    *o = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
                }
            }
            // Only for trying out the keyboard
            _ if k == "test" => {}
            _ if k == "search" => self.search = v.into(),
            _ if k == "find" => self.find = v.into(),
            _ => self.set(k, Pl::s(v)),
        }
    }

    // ---- textures, fonts and shortcuts

    fn parts(&self, k: &str) -> Vec<String> {
        match self.raw(k) {
            Some(Pl::Arr(a)) => a.iter().map(|e| e.str().unwrap_or("").to_string()).collect(),
            Some(Pl::Str(s)) => vec![s.clone()],
            _ => vec![],
        }
    }
    pub fn color_at(&self, k: &str, i: usize) -> u32 {
        self.parts(k).get(i).and_then(|c| color(c)).unwrap_or(0xffaaaaaa)
    }
    pub fn set_at(&mut self, k: &str, i: usize, v: &str) {
        if matches!(self.raw(k), Some(Pl::Arr(_))) {
            let mut a = self.parts(k);
            if i < a.len() {
                a[i] = v.into();
            }
            self.set(k, Pl::Arr(a.into_iter().map(Pl::s).collect()));
        } else {
            self.set(k, Pl::s(v));
        }
    }
    pub fn load_style(&mut self, p: &Path) {
        let f = if p.is_dir() { p.join("style") } else { p.to_path_buf() };
        match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|s| Pl::parse(&s)) {
            Ok(Pl::Dict(d)) => d.into_iter().for_each(|(k, v)| self.set(&k, v)),
            Ok(_) => self.modal = Some(Modal::Error(format!("{}: {}", f.display(), tr("kein Stil", "not a style")))),
            Err(e) => self.modal = Some(Modal::Error(format!("{}: {e}", f.display()))),
        }
    }
    /// The settings the chosen row stands for; the first row is all of them.
    fn font_keys(&self) -> Vec<&'static str> {
        match self.chosen("fontfor") {
            0 => FONTS.iter().map(|f| f.0).collect(),
            i => vec![FONTS[i.min(FONTS.len()) - 1].0],
        }
    }
    fn font_of(&self) -> (String, i32, bool, bool) {
        font_parts(self.st(self.font_keys().first().copied().unwrap_or("MenuTextFont")))
    }
    pub fn font_act(&mut self, c: &FontAct) {
        for k in self.font_keys() {
            let (mut f, mut px, mut b, mut i) = font_parts(self.st(k));
            match c {
                FontAct::Family(n) => f = n.clone(),
                FontAct::Size(n) => px = *n,
                FontAct::Bold(on) => b = *on,
                FontAct::Italic(on) => i = *on,
            }
            self.set(k, Pl::s(font_spec(&f, px, b, i)));
        }
    }
    /// Families that contain every word of the search.
    fn found(&mut self) -> Vec<String> {
        let q = self.edit.as_ref().filter(|e| e.0 == "search").map_or(&self.search, |e| &e.1).to_lowercase();
        let hit = |f: &&String| q.split_whitespace().all(|w| f.to_lowercase().contains(w));
        self.families().iter().filter(hit).cloned().collect()
    }
    fn key_name(&self, i: usize) -> String {
        match i.checked_sub(KEYS.len()) {
            None => KEYS[i].0.into(),
            Some(n) if n < 10 => format!("Workspace{}Key", n + 1),
            Some(n) if n < 20 => format!("MoveToWorkspace{}Key", n - 9),
            Some(20) => "MoveToNextWorkspaceKey".into(),
            Some(_) => "MoveToPrevWorkspaceKey".into(),
        }
    }
    fn key_title(i: usize) -> String {
        match i.checked_sub(KEYS.len()) {
            None => tr(KEYS[i].1, KEYS[i].2).into(),
            Some(n) if n < 10 => format!("{} {}", tr("Zur Arbeitsfläche", "Go to workspace"), n + 1),
            Some(n) if n < 20 => format!("{} {}", tr("Fenster auf Arbeitsfläche", "Move window to workspace"), n - 9),
            Some(20) => tr("Fenster auf die nächste Arbeitsfläche", "Move window to next workspace").into(),
            Some(_) => tr("Fenster auf die vorige Arbeitsfläche", "Move window to previous workspace").into(),
        }
    }
    const KEY_COUNT: usize = KEYS.len() + 22;
    pub fn set_key(&mut self, v: &str) {
        let k = self.key_name(self.chosen("keys").min(Self::KEY_COUNT - 1));
        if v != "None" {
            // A shortcut can do only one thing.
            for i in 0..Self::KEY_COUNT {
                let o = self.key_name(i);
                if o != k && self.st(&o).eq_ignore_ascii_case(v) {
                    self.set(&o, Pl::s("None"));
                }
            }
        }
        self.set(&k, Pl::s(v));
    }
    pub fn list_chosen(&mut self, id: &str) {
        match id {
            "layouts" => {
                let l = self.layouts[self.chosen("layouts")].0.clone();
                self.set("KeyboardLayout", Pl::s(l));
                self.set("KeyboardVariant", Pl::s(""));
            }
            "families" => {
                if let Some(f) = self.found().get(self.chosen("families")).cloned() {
                    self.font_act(&FontAct::Family(f));
                }
            }
            "found" => self.go(),
            "fontfor" => {
                self.sel.remove("families");
            }
            _ => {}
        }
    }
    /// Replaces the keyboard option that starts with one of these prefixes.
    fn options(&self, group: &[&str], new: &str) -> String {
        let mut v: Vec<&str> = self.st("KeyboardOptions").split(',').map(str::trim).filter(|o| !o.is_empty() && !group.iter().any(|g| o.starts_with(g))).collect();
        if !new.is_empty() {
            v.push(new);
        }
        v.join(",")
    }
    fn option_choice(&self, r: Rect, title: &str, group: &[&str], v: &[(&str, &str)]) -> Wd {
        let cur = self.st("KeyboardOptions").split(',').map(str::trim).find(|o| group.iter().any(|g| o.starts_with(g))).unwrap_or("");
        let i = v.iter().position(|o| o.0 == cur);
        let l = v.iter().map(|o| (o.1.to_string(), Act::Set("KeyboardOptions".into(), Pl::s(self.options(group, o.0))))).collect();
        w(r, Kind::Pop(i.map_or(cur, |i| v[i].1).into()), Act::Menu(title.into(), l, i.unwrap_or(usize::MAX)))
    }

    // ---- monitors

    pub fn mon_act(&mut self, a: MonAct) {
        let i = self.mon;
        match a {
            MonAct::Size(x, y) => monitors::change(&mut self.mons, i, |m| {
                // The rate closest to the present one, the faster of two.
                let old = m.mode.2;
                m.mode = (x, y, 0);
                m.mode.2 = m.rates().into_iter().min_by_key(|r| (r - old).abs()).unwrap_or(old);
            }),
            MonAct::Rate(r) => self.mons[i].mode.2 = r,
            MonAct::Scale(s) => monitors::change(&mut self.mons, i, |m| m.scale = s),
            MonAct::Primary => self.mons.iter_mut().enumerate().for_each(|(k, m)| m.primary = k == i),
            MonAct::On(on) => {
                if !on && self.mons.iter().filter(|m| m.on).count() < 2 {
                    return;
                }
                self.mons[i].on = on;
                if on {
                    // To the right of the others
                    let right = self.mons.iter().enumerate().filter(|(k, m)| *k != i && m.on).map(|(_, m)| m.x + m.size().0).max().unwrap_or(0);
                    (self.mons[i].x, self.mons[i].y) = (right, 0);
                    monitors::snap(&mut self.mons, i);
                } else {
                    if std::mem::take(&mut self.mons[i].primary) {
                        if let Some(m) = self.mons.iter_mut().find(|m| m.on) {
                            m.primary = true;
                        }
                    }
                    for k in 0..self.mons.len() {
                        if self.mons[k].on {
                            monitors::snap(&mut self.mons, k);
                        }
                    }
                }
            }
        }
    }

    pub fn zoom(&self, r: Rect) -> Zoom {
        let on: Vec<&Monitor> = self.mons.iter().filter(|m| m.on).collect();
        let (aw, ah) = (on.iter().map(|m| m.x + m.size().0).max().unwrap_or(1).max(1), on.iter().map(|m| m.y + m.size().1).max().unwrap_or(1).max(1));
        let off = self.mons.len() - on.len();
        // Switched off monitors wait at the right side.
        let rw = r.2 - if off > 0 { 130 } else { 0 };
        let f = ((rw - 60) as f64 / aw as f64).min((r.3 - 40) as f64 / ah as f64).min(0.12);
        Zoom { x: r.0 + (rw - (aw as f64 * f) as i32) / 2, y: r.1 + (r.3 - (ah as f64 * f) as i32) / 2, f }
    }
    pub fn mon_rect(&self, z: &Zoom, i: usize) -> Rect {
        let m = &self.mons[i];
        if !m.on {
            let n = self.mons[..i].iter().filter(|m| !m.on).count() as i32;
            return (PICTURE.0 + PICTURE.2 - 124, PICTURE.1 + 14 + n * 62, 108, 54);
        }
        let (w, h) = m.size();
        let p = |v: i32| (v as f64 * z.f).round() as i32;
        (z.x + p(m.x), z.y + p(m.y), p(m.x + w) - p(m.x), p(m.y + h) - p(m.y))
    }
    pub fn draw_monitors(&self, o: &mut Image) {
        let mut b = Image::new(PICTURE.2, PICTURE.3, DARK);
        bevel(&mut b, Relief::Sunken);
        o.copy(&b, 0, 0, b.w, b.h, PICTURE.0, PICTURE.1);
        let z = self.zoom(PICTURE);
        let order = (0..self.mons.len()).filter(|i| *i != self.mon).chain([self.mon]).filter(|i| *i < self.mons.len());
        for i in order {
            let m = &self.mons[i];
            let r = self.mon_rect(&z, i);
            let sel = i == self.mon;
            let mut b = Image::new(
                r.2,
                r.3,
                if !m.on {
                    0xff777777
                } else if sel {
                    0xff505075
                } else {
                    0xff8c8ca0
                },
            );
            bevel(&mut b, Relief::Raised);
            if sel {
                b.rect(1, 1, r.2 - 2, r.3 - 2, WHITE);
            }
            if m.primary && m.on {
                // The dock marks the main monitor.
                b.fill(r.2 - 10, 4, 6, (r.3 - 8).min(40), 0xffa6a6b6);
                b.rect(r.2 - 10, 4, 6, (r.3 - 8).min(40), BLACK);
            }
            let lines =
                [m.name.clone(), if m.on { format!("{}x{}", m.mode.0, m.mode.1) } else { tr("aus", "off").into() }, if m.on { hz(m.mode.2) } else { String::new() }];
            let n = (r.3 / self.font.height).clamp(1, 3);
            for (k, t) in lines.iter().take(n as usize).enumerate() {
                let t = self.font.shrink(t, r.2 - 8);
                self.font.draw(&mut b, (r.2 - self.font.width(&t)) / 2, (r.3 - n * self.font.height) / 2 + k as i32 * self.font.height, &t, WHITE);
            }
            o.copy(&b, 0, 0, r.2, r.3, r.0, r.1);
        }
    }

    fn screens_page(&self) -> Vec<Wd> {
        let mut v = vec![w(PICTURE, Kind::Area, Act::Monitors)];
        let Some(m) = self.mons.get(self.mon) else { return v };
        let y = PICTURE.1 + PICTURE.3 + 10;
        let label = |x: i32, y: i32, t: &str| w((x, y, 120, 24), Kind::Label(t.into()), Act::None);
        v.push(w((14, y, W - 28, 144), Kind::Group(format!("{}  {}", m.name, m.about)), Act::None));
        v.push(label(30, y + 24, tr("Auflösung:", "Resolution:")));
        let sizes = m.sizes();
        let cur = sizes.iter().position(|s| *s == (m.mode.0, m.mode.1)).unwrap_or(usize::MAX);
        let mut p = w(
            (150, y + 24, 170, 24),
            Kind::Pop(format!("{} x {}", m.mode.0, m.mode.1)),
            Act::Menu(tr("Auflösung", "Resolution").into(), sizes.iter().map(|s| (format!("{} x {}", s.0, s.1), Act::Mon(MonAct::Size(s.0, s.1)))).collect(), cur),
        );
        p.on = m.on && sizes.len() > 1;
        v.push(p);
        v.push(label(30, y + 54, tr("Bildwiederholrate:", "Refresh rate:")));
        let rates = m.rates();
        let cur = rates.iter().position(|r| *r == m.mode.2).unwrap_or(usize::MAX);
        let mut p = w(
            (150, y + 54, 170, 24),
            Kind::Pop(hz(m.mode.2)),
            Act::Menu(tr("Bildwiederholrate", "Refresh rate").into(), rates.iter().map(|r| (hz(*r), Act::Mon(MonAct::Rate(*r)))).collect(), cur),
        );
        p.on = m.on && rates.len() > 1;
        v.push(p);
        v.push(label(30, y + 84, tr("Skalierung:", "Scale:")));
        let steps = [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
        let auto = tr("Automatisch", "Automatic").to_string();
        let name = |s: f64| format!("{:.0} %", s * 100.0);
        let mut l = vec![(auto.clone(), Act::Mon(MonAct::Scale(None)))];
        l.extend(steps.iter().map(|s| (name(*s), Act::Mon(MonAct::Scale(Some(*s))))));
        let cur = m.scale.map_or(Some(0), |s| steps.iter().position(|x| *x == s).map(|i| i + 1)).unwrap_or(usize::MAX);
        let mut p = w((150, y + 84, 170, 24), Kind::Pop(m.scale.map_or(auto, name)), Act::Menu(tr("Skalierung", "Scale").into(), l, cur));
        p.on = m.on;
        v.push(p);
        let many = self.mons.len() > 1;
        let mut c = w((370, y + 24, 280, 24), Kind::Check(tr("Eingeschaltet", "Switched on").into(), m.on), Act::Mon(MonAct::On(!m.on)));
        // Never the last one: nobody could switch it on again.
        c.on = !m.on || self.mons.iter().filter(|m| m.on).count() > 1;
        v.push(c);
        let mut c =
            w((370, y + 54, 280, 24), Kind::Check(tr("Hauptbildschirm (Dock und Clip)", "Main monitor (Dock and Clip)").into(), m.primary), Act::Mon(MonAct::Primary));
        c.on = m.on && many && !m.primary;
        v.push(c);
        let nested = self.mons.iter().any(|m| m.name.starts_with("WMAKER"));
        let t = if nested {
            tr("Window Maker läuft hier als Fenster: Nur die Skalierung wirkt.", "Window Maker runs in a window here: only the scale has an effect.")
        } else if many {
            tr(
                "Bildschirme im Bild mit der Maus anordnen. Nach dem Speichern wird gefragt, ob alles zu sehen ist.",
                "Arrange the monitors in the picture with the mouse. After saving you are asked whether all is visible.",
            )
        } else {
            tr(
                "Nach dem Speichern wird gefragt, ob alles zu sehen ist. Sonst kommt die alte Einstellung zurück.",
                "After saving you are asked whether all is visible. Otherwise the old setting returns.",
            )
        };
        v.push(w((370, y + 84, 290, 50), Kind::Note(t.into()), Act::None));
        v
    }

    // ---- pages

    pub fn page_widgets(&mut self) -> Vec<Wd> {
        let (l, rx, half) = (14, W / 2 + 6, W / 2 - 20);
        let y = TOP + 6;
        let group = |r: Rect, t: &str| w(r, Kind::Group(t.into()), Act::None);
        let label = |r: Rect, t: &str| w(r, Kind::Label(t.into()), Act::None);
        let note = |r: Rect, t: &str| w(r, Kind::Note(t.into()), Act::None);
        match SECTIONS[self.page].0 {
            "focus" => {
                let manual = matches!(self.st("FocusMode").to_ascii_lowercase().as_str(), "manual" | "clicktofocus" | "");
                let mut delay = self.slider((rx + 16, y + 46, half - 32, 24), "RaiseDelay", (0.0, 2000.0, 50.0), 0.0, " ms");
                delay.on = !manual;
                vec![
                    group((l, y, half, 120), tr("Fokus", "Focus")),
                    w(
                        (l + 16, y + 24, half - 32, 24),
                        Kind::Radio(tr("Klick auf das Fenster", "Click on the window").into(), manual),
                        Act::Set("FocusMode".into(), Pl::s("manual")),
                    ),
                    self.radio((l + 16, y + 52, half - 32, 24), "FocusMode", "sloppy", tr("Maus über dem Fenster", "Pointer over the window")),
                    group((rx, y, half, 120), tr("Fenster nach vorn holen", "Raise window")),
                    label((rx + 16, y + 22, half - 32, 20), tr("Verzögerung bei Mausfokus (0: nie)", "Delay with pointer focus (0: never)")),
                    delay,
                    group((l, y + 140, W - 28, 90), tr("Verhalten", "Behaviour")),
                    self.check((l + 16, y + 164, W - 60, 24), "AutoFocus", tr("Neue Fenster erhalten den Fokus", "New windows get the focus")),
                    self.check(
                        (l + 16, y + 192, W - 60, 24),
                        "IgnoreFocusClick",
                        tr("Der Klick, der ein Fenster aktiviert, erreicht das Programm nicht", "Do not pass the activating click to the program"),
                    ),
                ]
            }
            "windows" => vec![
                group((l, y, half, 150), tr("Platzierung neuer Fenster", "Placement of new windows")),
                self.radio((l + 16, y + 24, half - 32, 24), "WindowPlacement", "auto", tr("Automatisch", "Automatic")),
                self.radio((l + 16, y + 50, half - 32, 24), "WindowPlacement", "cascade", tr("Versetzt", "Cascade")),
                self.radio((l + 16, y + 76, half - 32, 24), "WindowPlacement", "center", tr("Mitte", "Center")),
                self.radio((l + 16, y + 102, half - 32, 24), "WindowPlacement", "random", tr("Zufällig", "Random")),
                group((rx, y, half, 150), tr("Widerstand an Kanten", "Edge resistance")),
                self.slider((rx + 16, y + 28, half - 32, 24), "EdgeResistance", (0.0, 200.0, 5.0), 30.0, ""),
                self.check((rx + 16, y + 60, half - 32, 24), "Attraction", tr("Kanten ziehen Fenster an", "Edges attract windows")),
                group((l, y + 166, W - 28, 150), tr("Einrasten am Bildschirmrand", "Snapping at the edges of the monitor")),
                self.check(
                    (l + 16, y + 190, W - 60, 24),
                    "WindowSnapping",
                    tr("Fenster rasten beim Ziehen an Rändern und Ecken ein", "Windows snap to edges and corners while dragging"),
                ),
                self.check(
                    (l + 16, y + 216, W - 60, 24),
                    "SnapToTopMaximizesFullscreen",
                    tr("Am oberen Rand maximieren statt obere Hälfte", "Maximize at the top edge instead of the top half"),
                ),
                label((l + 16, y + 246, 150, 24), tr("Abstand zum Rand:", "Distance to an edge:")),
                self.slider((l + 170, y + 246, 330, 24), "SnapEdgeDetect", (1.0, 50.0, 1.0), 1.0, " px"),
                label((l + 16, y + 274, 150, 24), tr("Abstand zur Ecke:", "Distance to a corner:")),
                self.slider((l + 170, y + 274, 330, 24), "SnapCornerDetect", (1.0, 100.0, 1.0), 10.0, " px"),
            ],
            "workspaces" => {
                let name = !self.st("WorkspaceNameDisplayPosition").eq_ignore_ascii_case("none");
                let wheel = self.st("MouseWheelAction").eq_ignore_ascii_case("SwitchWorkspaces");
                vec![
                    group((l, y, W - 28, 180), tr("Wechsel der Arbeitsfläche", "Switching workspaces")),
                    self.check(
                        (l + 16, y + 24, W - 60, 24),
                        "CycleWorkspaces",
                        tr("Von der letzten zur ersten Arbeitsfläche weitergehen", "Continue from the last to the first workspace"),
                    ),
                    self.check(
                        (l + 16, y + 50, W - 60, 24),
                        "AdvanceToNewWorkspace",
                        tr("Hinter der letzten eine neue Arbeitsfläche anlegen", "Create a new workspace after the last one"),
                    ),
                    self.uncheck(
                        (l + 16, y + 76, W - 60, 24),
                        "DontLinkWorkspaces",
                        tr("Fenster über den Bildschirmrand auf die nächste Arbeitsfläche ziehen", "Drag windows over the edge to the next workspace"),
                    ),
                    w(
                        (l + 16, y + 102, W - 60, 24),
                        Kind::Check(tr("Name der Arbeitsfläche beim Wechsel zeigen", "Show the name of the workspace").into(), name),
                        Act::Set("WorkspaceNameDisplayPosition".into(), Pl::s(if name { "none" } else { "center" })),
                    ),
                    w(
                        (l + 16, y + 128, W - 60, 24),
                        Kind::Check(tr("Mausrad auf dem Hintergrund wechselt die Arbeitsfläche", "The wheel switches workspaces on the background").into(), wheel),
                        Act::Set("MouseWheelAction".into(), Pl::s(if wheel { "None" } else { "SwitchWorkspaces" })),
                    ),
                    group((l, y + 196, W - 28, 90), tr("Sitzung", "Session")),
                    self.check((l + 16, y + 220, W - 60, 24), "SaveSessionOnExit", tr("Beim Beenden die Sitzung speichern", "Save the session on exit")),
                    note(
                        (l + 16, y + 248, W - 60, 34),
                        tr(
                            "Beim nächsten Start kommen die Programme wieder, jedes Fenster an seinen Platz. Der Haken steht auch in der Rückfrage beim Abmelden.",
                            "At the next start the programs come back, every window in its place. The check box is also in the question before logging out.",
                        ),
                    ),
                ]
            }
            "dock" => {
                let p = self.st("IconPosition").to_string();
                let (c, dir) = (p.get(..2).unwrap_or("bl").to_string(), p.get(2..3).unwrap_or("h").to_string());
                let mut v = vec![
                    group((l, y, W - 28, 130), tr("Anzeigen", "Show")),
                    self.uncheck((l + 16, y + 24, 300, 24), "DisableDock", "Dock"),
                    self.uncheck((l + 16, y + 48, 300, 24), "DisableClip", "Clip"),
                    self.uncheck((l + 16, y + 72, 300, 24), "DisableDrawers", tr("Schubladen", "Drawers")),
                    self.uncheck((l + 16, y + 96, W - 60, 24), "DisableMiniwindows", tr("Miniaturfenster", "Miniwindows")),
                    group((l, y + 146, W - 28, 130), tr("Ecke für Icons und Miniaturfenster", "Corner for icons and miniwindows")),
                ];
                for (i, (k, t)) in [
                    ("tl", tr("Oben links", "Top left")),
                    ("tr", tr("Oben rechts", "Top right")),
                    ("bl", tr("Unten links", "Bottom left")),
                    ("br", tr("Unten rechts", "Bottom right")),
                ]
                .into_iter()
                .enumerate()
                {
                    let i = i as i32;
                    v.push(w(
                        (l + 16 + i % 2 * 160, y + 170 + i / 2 * 26, 150, 24),
                        Kind::Radio(t.into(), c == k),
                        Act::Set("IconPosition".into(), Pl::s(format!("{k}{dir}"))),
                    ));
                }
                for (i, (k, t)) in [("h", tr("Nebeneinander", "Side by side")), ("v", tr("Untereinander", "One below the other"))].into_iter().enumerate() {
                    v.push(w((l + 16 + i as i32 * 160, y + 236, 150, 24), Kind::Radio(t.into(), dir == k), Act::Set("IconPosition".into(), Pl::s(format!("{c}{k}")))));
                }
                let k = self.st("LauncherKey");
                let k = if k.is_empty() || k.eq_ignore_ascii_case("none") { tr("kein Kürzel", "no shortcut").to_string() } else { pretty(k) };
                v.push(group((l, y + 284, W - 28, 108), tr("Neue Helfer", "New helpers")));
                v.push(self.check((l + 16, y + 300, W - 60, 22), "Launcher", &format!("{} ({k})", tr("Programme über ihren Namen starten", "Start programs by name"))));
                v.push(self.check(
                    (l + 16, y + 322, W - 60, 22),
                    "Volumes",
                    tr("USB-Sticks und Speicherkarten im Dock zeigen", "Show USB sticks and memory cards in the dock"),
                ));
                v.push(self.check(
                    (l + 16, y + 344, W - 60, 22),
                    "XdgAutostart",
                    tr("Autostart-Programme des Systems starten, etwa Updater", "Start the system's autostart programs, such as updaters"),
                ));
                v.push(note(
                    (l + 16, y + 369, W - 60, 18),
                    tr(
                        "Das gibt es im ursprünglichen Window Maker nicht. Sticks und Autostart gelten ab der nächsten Anmeldung.",
                        "The original Window Maker has none of these. Sticks and autostart take effect at the next login.",
                    ),
                ));
                v
            }
            "screens" => self.screens_page(),
            "appearance" => self.appearance_page(),
            "fonts" => {
                self.preselect("fontfor", Some(0), 1);
                let all = self.chosen("fontfor") == 0;
                let (fam, px, bold, italic) = self.font_of();
                let found = self.found();
                let i = found.iter().position(|f| f.eq_ignore_ascii_case(&fam));
                self.preselect("families", i, 12);
                let mut img = Image::new(half, 72, WHITE);
                let spec = font_spec(&fam, if all { 16 } else { px }, bold, italic);
                let f = Font::parse(&spec);
                let t = "Window Maker 0123 äöü";
                f.draw(&mut img, 12, (72 - f.height) / 2, &f.shrink(t, half - 20), BLACK);
                bevel(&mut img, Relief::Sunken);
                let sizes: Vec<i32> = vec![8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 24, 28, 32, 40, 48];
                let cur = sizes.iter().position(|s| *s == px).unwrap_or(usize::MAX);
                let mut rows = vec![(tr("Alles auf einmal", "Everything at once").to_string(), String::new())];
                rows.extend(FONTS.iter().map(|f| (tr(f.1, f.2).to_string(), String::new())));
                // Titles differ in size and weight, so these stay as they are when everything is changed.
                let mut size = w(
                    (l + 64, y + 258, 90, 24),
                    Kind::Pop(if all { "–".into() } else { format!("{px} px") }),
                    Act::Menu(tr("Größe", "Size").into(), sizes.iter().map(|s| (format!("{s} px"), Act::Font(FontAct::Size(*s)))).collect(), cur),
                );
                let mut b = w((l + 170, y + 258, 70, 24), Kind::Check(tr("Fett", "Bold").into(), bold && !all), Act::Font(FontAct::Bold(!bold)));
                let mut k = w((l + 240, y + 258, 80, 24), Kind::Check(tr("Kursiv", "Italic").into(), italic && !all), Act::Font(FontAct::Italic(!italic)));
                (size.on, b.on, k.on) = (!all, !all, !all);
                let none = found.is_empty();
                let mut v = vec![
                    label((l, y, half, 20), tr("Schrift für:", "Font for:")),
                    self.list((l, y + 22, half, 8 * ROW + 2), "fontfor", rows, true),
                    w((l, y + 34 + 8 * ROW, half, 72), Kind::Picture(img), Act::None),
                    label((l, y + 258, 60, 24), tr("Größe:", "Size:")),
                    size,
                    b,
                    k,
                    note(
                        (l, y + 290, half, 60),
                        if all {
                            tr(
                                "Größe und Fettschrift bleiben dabei, wie sie sind. Einzeln ändern: links einen Eintrag wählen.",
                                "Sizes and weights are kept. Choose a single entry above to change them.",
                            )
                        } else {
                            ""
                        },
                    ),
                    label((rx, y, 60, 24), tr("Suchen:", "Search:")),
                    self.entry((rx + 62, y, half - 62, 24), "search"),
                    self.list((rx, y + 30, half, H - y - 30 - 54), "families", found.into_iter().map(|f| (f, String::new())).collect(), i.is_some()),
                ];
                if none {
                    v.push(note((rx + 10, y + 40, half - 40, 30), tr("Keine Schrift heißt so.", "No font has this name.")));
                }
                v
            }
            "keyboard" => {
                let lay = self.st("KeyboardLayout").to_string();
                let i = self.layouts.iter().position(|k| k.0 == lay);
                self.preselect("layouts", i, 14);
                let cur = self.st("KeyboardVariant").to_string();
                let std = tr("Standard", "Default").to_string();
                let mut vars = vec![(std.clone(), Act::Set("KeyboardVariant".into(), Pl::s("")))];
                vars.extend(self.variants.iter().filter(|v| v.0 == lay).map(|v| (v.2.clone(), Act::Set("KeyboardVariant".into(), Pl::s(v.1.clone())))));
                let at = if cur.is_empty() { Some(0) } else { self.variants.iter().filter(|v| v.0 == lay).position(|v| v.1 == cur).map(|i| i + 1) };
                let title = at.map_or(cur, |i| vars[i].0.clone());
                let mut var = w((rx, y + 22, half, 24), Kind::Pop(title), Act::Menu(tr("Variante", "Variant").into(), vars, at.unwrap_or(usize::MAX)));
                var.on = i.is_some_and(|i| i > 0);
                let rows = self.layouts.iter().map(|k| (k.1.clone(), k.0.clone())).collect();
                vec![
                    label((l, y, half, 20), tr("Belegung:", "Layout:")),
                    self.list((l, y + 22, half, H - y - 22 - 54), "layouts", rows, i.is_some()),
                    label((rx, y, half, 20), tr("Variante:", "Variant:")),
                    var,
                    label((rx, y + 56, half, 20), tr("Feststelltaste:", "Caps Lock key:")),
                    self.option_choice(
                        (rx, y + 76, half, 24),
                        tr("Feststelltaste", "Caps Lock"),
                        &["caps:", "ctrl:"],
                        &[
                            ("", tr("Wie beschriftet", "As labelled")),
                            ("ctrl:nocaps", tr("Zusätzliche Strg-Taste", "Additional Ctrl")),
                            ("caps:escape", "Escape"),
                            ("caps:swapescape", tr("Mit Escape getauscht", "Swapped with Escape")),
                            ("caps:none", tr("Ohne Funktion", "Disabled")),
                        ],
                    ),
                    label((rx, y + 108, half, 20), tr("Compose-Taste:", "Compose key:")),
                    self.option_choice(
                        (rx, y + 128, half, 24),
                        "Compose",
                        &["compose:"],
                        &[
                            ("", tr("Keine", "None")),
                            ("compose:menu", tr("Menütaste", "Menu")),
                            ("compose:rctrl", tr("Rechte Strg-Taste", "Right Ctrl")),
                            ("compose:rwin", tr("Rechte Super-Taste", "Right Super")),
                            ("compose:caps", tr("Feststelltaste", "Caps Lock")),
                        ],
                    ),
                    group((rx, y + 166, half, 90), tr("Tastenwiederholung", "Key repeat")),
                    label((rx + 12, y + 186, 96, 24), tr("Verzögerung:", "Delay:")),
                    self.slider((rx + 110, y + 186, half - 118, 24), "KeyRepeatDelay", (100.0, 1000.0, 20.0), 300.0, " ms"),
                    label((rx + 12, y + 218, 96, 24), tr("Pro Sekunde:", "Per second:")),
                    self.slider((rx + 110, y + 218, half - 118, 24), "KeyRepeatRate", (0.0, 80.0, 1.0), 30.0, ""),
                    label((rx, y + 264, half, 20), tr("Zum Ausprobieren (nach dem Speichern):", "Try it here (after saving):")),
                    self.entry((rx, y + 286, half, 26), "test"),
                    note(
                        (rx, y + 318, half, 40),
                        tr(
                            "Wirkt in der eigenen Sitzung. Als Fenster gilt die Tastatur des Desktops außen.",
                            "For a session of its own. In a window the outer desktop decides.",
                        ),
                    ),
                ]
            }
            "shortcuts" => {
                self.preselect("keys", Some(0), 1);
                let rows = (0..Self::KEY_COUNT)
                    .map(|i| {
                        let k = self.st(&self.key_name(i)).to_string();
                        (Self::key_title(i), if k.eq_ignore_ascii_case("none") { String::new() } else { pretty(&k) })
                    })
                    .collect();
                let b = if self.recording {
                    tr("Jetzt Tasten drücken… (Esc: abbrechen)", "Press the keys now… (Esc: cancel)")
                } else {
                    tr("Neue Tasten aufnehmen", "Record new keys")
                };
                vec![
                    self.list((l, y, W - 28, H - y - 88), "keys", rows, true),
                    w((l, H - 74, 300, 26), Kind::Button(b.into()), Act::Record),
                    w((l + 310, H - 74, 140, 26), Kind::Button(tr("Kürzel löschen", "Remove shortcut").into()), Act::NoKey),
                ]
            }
            "mouse" => vec![
                group((l, y, W - 28, 100), tr("Zeiger", "Pointer")),
                label((l + 16, y + 24, 150, 24), tr("Geschwindigkeit:", "Speed:")),
                self.slider((l + 170, y + 24, 330, 24), "PointerSpeed", (-1.0, 1.0, 0.1), 0.0, ""),
                self.check((l + 16, y + 54, W - 60, 24), "PointerFlat", tr("Ohne Beschleunigung (für Spiele)", "Without acceleration (for games)")),
                group((l, y + 114, W - 28, 112), tr("Tasten und Rad", "Buttons and wheel")),
                self.check((l + 16, y + 136, 300, 24), "LeftHanded", tr("Für Linkshänder", "Left-handed")),
                self.check((l + 16, y + 162, 300, 24), "NaturalScroll", tr("Umgekehrtes Scrollen", "Natural scrolling")),
                {
                    let on = !self.st("TapToClick").eq_ignore_ascii_case("no");
                    w(
                        (l + 16, y + 188, W - 60, 24),
                        Kind::Check(tr("Tippen auf das Touchpad klickt", "Tapping the touchpad clicks").into(), on),
                        Act::Set("TapToClick".into(), Pl::s(if on { "NO" } else { "YES" })),
                    )
                },
                group((l, y + 240, W - 28, 90), "Window Maker"),
                label((l + 16, y + 262, 150, 24), tr("Doppelklick:", "Double click:")),
                self.slider((l + 170, y + 262, 330, 24), "DoubleClickTime", (100.0, 800.0, 10.0), 250.0, " ms"),
                label((l + 16, y + 292, 150, 24), tr("Fenster ziehen mit:", "Drag windows with:")),
                self.choice((l + 170, y + 292, 170, 24), "ModifierKey", tr("Taste", "Key"), &[("Mod1", "Alt"), ("Mod4", "Super"), ("Control", tr("Strg", "Ctrl"))]),
                note((l + 360, y + 290, 290, 34), tr("und der Maustaste irgendwo im Fenster", "and the mouse button anywhere in the window")),
            ],
            "corners" => {
                let on = self.flag("HotCorners");
                let mut v = vec![
                    self.check(
                        (l, y, W - 28, 24),
                        "HotCorners",
                        tr("Befehl ausführen, wenn der Zeiger in eine Ecke fährt", "Run a command when the pointer enters a corner"),
                    ),
                    group((l, y + 34, W - 28, 160), tr("Befehle", "Commands")),
                ];
                for (i, t) in [tr("Oben links:", "Top left:"), tr("Oben rechts:", "Top right:"), tr("Unten links:", "Bottom left:"), tr("Unten rechts:", "Bottom right:")]
                    .into_iter()
                    .enumerate()
                {
                    let i32i = i as i32;
                    v.push(label((l + 16, y + 56 + i32i * 32, 120, 26), t));
                    let mut e = self.entry((l + 140, y + 56 + i32i * 32, W - 184, 26), &format!("HotCornerActions#{i}"));
                    e.on = on;
                    v.push(e);
                }
                v.push(label((l + 16, y + 206, 120, 24), tr("Verzögerung:", "Delay:")));
                v.push(self.slider((l + 140, y + 206, 360, 24), "HotCornerDelay", (0.0, 2000.0, 50.0), 250.0, " ms"));
                v.push(label((l + 16, y + 236, 120, 24), tr("Größe der Ecke:", "Size of a corner:")));
                v.push(self.slider((l + 140, y + 236, 360, 24), "HotCornerEdge", (1.0, 50.0, 1.0), 2.0, " px"));
                v
            }
            "notices" => {
                let key = |k: &str| {
                    let k = self.st(k);
                    if k.is_empty() || k.eq_ignore_ascii_case("none") {
                        tr("kein Kürzel", "no shortcut").to_string()
                    } else {
                        pretty(k)
                    }
                };
                let on = self.flag("Notifications");
                let mut quiet = self.check(
                    (l + 16, y + 54, W - 60, 24),
                    "DoNotDisturb",
                    tr("Nicht stören: nur Dringendes zeigen, alles andere steht im Verlauf", "Do not disturb: only show what is urgent, the rest is in the history"),
                );
                let mut time = self.slider((l + 200, y + 84, 330, 24), "NotificationTime", (2.0, 30.0, 1.0), 6.0, " s");
                (quiet.on, time.on) = (on, on);
                vec![
                    group((l, y, W - 28, 156), tr("Meldungen von Programmen", "Messages from programs")),
                    self.check((l + 16, y + 24, W - 60, 24), "Notifications", tr("Window Maker zeigt die Meldungen", "Window Maker shows the messages")),
                    quiet,
                    label((l + 16, y + 84, 180, 24), tr("Sichtbar für:", "Visible for:")),
                    time,
                    note(
                        (l + 16, y + 114, W - 60, 36),
                        tr(
                            "Beim Spielen im Vollbild kommt nur Dringendes, über der Bildschirmsperre nichts. Der Verlauf steht im Hauptmenü unter „Meldungen“.",
                            "While a game fills the screen only urgent ones appear, and none over the screen lock. The history is in the root menu under “Messages”.",
                        ),
                    ),
                    group((l, y + 170, W - 28, 60), tr("Lautstärke und Helligkeit", "Volume and brightness")),
                    self.check(
                        (l + 16, y + 194, W - 60, 24),
                        "LevelDisplay",
                        tr("Bei den Tasten dafür den neuen Wert zeigen", "Show the new value when their keys are pressed"),
                    ),
                    group((l, y + 244, W - 28, 100), tr("Zwischenablage", "Clipboard")),
                    self.check(
                        (l + 16, y + 268, W - 60, 24),
                        "ClipboardHistory",
                        tr("Die letzten 20 kopierten Texte und Bilder merken", "Remember the last 20 texts and pictures that were copied"),
                    ),
                    note(
                        (l + 16, y + 298, W - 60, 36),
                        &format!(
                            "{} {}. {}",
                            tr("Öffnen mit:", "Open with:"),
                            key("ClipboardKey"),
                            tr(
                                "Was ein Passwortmanager als geheim kennzeichnet, wird nicht gemerkt. Nichts davon wird gespeichert, beim Abmelden ist alles weg.",
                                "What a password manager marks as secret is not remembered. Nothing is written to disk, logging out forgets it all."
                            )
                        ),
                    ),
                ]
            }
            "saver" => {
                let o = [
                    ("0", tr("Nie", "Never")),
                    ("1", tr("1 Minute", "1 minute")),
                    ("2", tr("2 Minuten", "2 minutes")),
                    ("5", tr("5 Minuten", "5 minutes")),
                    ("10", tr("10 Minuten", "10 minutes")),
                    ("15", tr("15 Minuten", "15 minutes")),
                    ("30", tr("30 Minuten", "30 minutes")),
                ];
                let (x, w2) = (TUBE.0 + TUBE.2 + 36, W - TUBE.0 - TUBE.2 - 36 - 14);
                let mut v = vec![group((x, y, w2, 112), tr("Bild", "Picture"))];
                for (i, (k, de, en)) in wmcommon::saver::KINDS.into_iter().enumerate() {
                    let (col, row) = (i as i32 / 3, i as i32 % 3);
                    v.push(self.radio((x + 16 + col * (w2 / 2), y + 18 + row * 27, w2 / 2 - 24, 22), "Saver", k, tr(de, en)));
                }
                v.push(group((x, y + 126, w2, 126), tr("Start", "Start")));
                v.push(label((x + 16, y + 142, 190, 24), tr("Ohne Eingabe nach:", "Without input after:")));
                v.push(self.choice((x + 210, y + 142, 130, 24), "SaverAfter", tr("Starten nach", "Start after"), &o));
                v.push(label((x + 16, y + 168, 190, 24), tr("Nach dem Sperren:", "After locking:")));
                v.push(self.choice((x + 210, y + 168, 130, 24), "SaverWhenLocked", tr("Schoner nach dem Sperren", "Saver after locking"), &locked_saver_times()));
                v.push(self.check((x + 16, y + 194, 190, 24), "ScreenOff", tr("Monitor ausschalten nach:", "Switch the monitor off after:")));
                v.push(self.choice((x + 210, y + 194, 130, 24), "ScreenOffAfter", tr("Monitor ausschalten nach", "Monitor off after"), &o[1..]));
                v.push(w((x + 16, y + 221, 220, 26), Kind::Button(tr("Speichern und ansehen", "Save and watch").into()), Act::ShowSaver));
                v.push(group((l, y + 262, W - 28, 56), tr("Bildschirm mit Passwort sperren", "Lock the screen with the password")));
                v.push(label((l + 16, y + 284, 160, 24), tr("Im Schoner nach:", "In the saver after:")));
                v.push(self.choice((l + 180, y + 284, 130, 24), "SaverLockAfter", tr("Sperren im Schoner nach", "Lock in the saver after"), &saver_lock_times()));
                v.push(label((l + 372, y + 284, 220, 24), tr("Ohne Schoner, ohne Eingabe nach:", "Without saver, without input after:")));
                v.push(self.choice((l + 600, y + 284, 130, 24), "LockAfter", tr("Sperren nach", "Lock after"), &lock_times()));
                let num = |k: &str| self.st(k).parse::<f64>().unwrap_or(0.0);
                let (s, lock) = (num("SaverAfter"), num("LockAfter"));
                let t = if s > 0.0 && lock > 0.0 && lock <= s {
                    tr(
                        "Der Bildschirm wird gesperrt, bevor der Schoner startet. Der Schoner läuft dann über der Sperre.",
                        "The screen is locked before the saver starts. The saver then runs over the lock.",
                    )
                } else if lock > 0.0 || self.st("SaverLockAfter") != "0" {
                    tr(
                        "Ab dem Sperren fragt er beim Aufwecken nach dem Passwort. Vorher geht es ohne Passwort weiter.",
                        "Once locked, waking up asks for the password. Before that it goes on without one.",
                    )
                } else {
                    tr(
                        "So wird nie von selbst gesperrt: Wer die Maus bewegt, ist sofort wieder am Desktop.",
                        "This never locks by itself: whoever moves the mouse is back at the desktop at once.",
                    )
                };
                v.push(note((l, y + 326, W - 28, 20), t));
                v.push(note(
                    (l, y + 350, W - 28, 34),
                    tr(
                        "Maus, Taste oder Klick beenden ihn und schalten den Monitor wieder ein. Bei Musik, Filmen und Spielen passiert beides nicht.",
                        "The mouse, a key or a click ends it and switches the monitor on again. Neither happens during music, films and games.",
                    ),
                ));
                v
            }
            "lock" => {
                let k = self.st("LockKey");
                let k = if k.is_empty() || k.eq_ignore_ascii_case("none") { tr("keins", "none").to_string() } else { pretty(k) };
                vec![
                    group((l, y, W - 28, 162), tr("Automatisch sperren", "Lock automatically")),
                    label((l + 16, y + 26, 180, 24), tr("Ohne Eingabe nach:", "Without input after:")),
                    self.choice((l + 200, y + 26, 170, 24), "LockAfter", tr("Sperren nach", "Lock after"), &lock_times()),
                    label((l + 16, y + 58, 180, 24), tr("Im Bildschirmschoner nach:", "In the screen saver after:")),
                    self.choice((l + 200, y + 58, 170, 24), "SaverLockAfter", tr("Sperren im Schoner nach", "Lock in the saver after"), &saver_lock_times()),
                    self.check((l + 16, y + 90, W - 60, 24), "LockOnSleep", tr("Vor dem Ruhezustand sperren", "Lock before the computer sleeps")),
                    note(
                        (l + 16, y + 122, W - 60, 34),
                        tr(
                            "Solange Musik, ein Film oder ein Stream läuft, wird nicht von selbst gesperrt.",
                            "It never locks by itself while music, a film or a stream is playing.",
                        ),
                    ),
                    group((l, y + 176, W - 28, 100), tr("Bildschirmschoner über der Sperre", "Screen saver over the lock")),
                    label((l + 16, y + 202, 180, 24), tr("Nach dem Sperren:", "After locking:")),
                    self.choice((l + 200, y + 202, 170, 24), "SaverWhenLocked", tr("Schoner nach dem Sperren", "Saver after locking"), &locked_saver_times()),
                    note(
                        (l + 16, y + 234, W - 60, 34),
                        tr(
                            "Ohne Eingabe startet er nach dieser Zeit, auch bei Musik. Maus oder Taste bringen das Passwortfeld zurück.",
                            "Without input it starts after this time, also during music. The mouse or a key brings back the password field.",
                        ),
                    ),
                    label(
                        (l, y + 292, W - 28, 24),
                        &format!(
                            "{} {k}. {}",
                            tr("Sofort sperren: im Hauptmenü oder mit dem Kürzel", "Lock now: in the root menu or with the shortcut"),
                            tr("Ändern unter Tastenkürzel.", "Change it under Keyboard shortcuts.")
                        ),
                    ),
                ]
            }
            "login" => {
                let dir = wmcommon::prefs::greeter_dir();
                let mut v = vec![
                    group((l, y, W - 28, 80), "alya-wmaker-greetd"),
                    self.check(
                        (l + 16, y + 22, W - 60, 24),
                        "GreeterSync",
                        tr("Anmeldebildschirm folgt dem Desktop von selbst", "The login screen follows the desktop by itself"),
                    ),
                    note(
                        (l + 16, y + 50, W - 60, 24),
                        tr(
                            "Jede gespeicherte Änderung hier und jedes neue Hintergrundbild gilt dann auch dort.",
                            "Every change saved here and every new wallpaper is then used there too.",
                        ),
                    ),
                    group((l, y + 92, W - 28, 130), tr("Was übertragen wird", "What is transferred")),
                ];
                let parts = [
                    ("GreeterWallpaper", tr("Hintergrundbild", "Wallpaper")),
                    ("GreeterColors", tr("Farben und Verläufe", "Colours and gradients")),
                    ("GreeterFonts", tr("Schriften", "Fonts")),
                    ("GreeterCursor", tr("Mauszeiger", "Mouse pointer")),
                    ("GreeterScreens", tr("Bildschirme und Skalierung", "Monitors and scaling")),
                    ("GreeterInput", tr("Tastatur, Maus und Touchpad", "Keyboard, mouse and touchpad")),
                    ("GreeterFace", tr("Benutzerbild (~/.face)", "User picture (~/.face)")),
                ];
                for (i, (k, t)) in parts.into_iter().enumerate() {
                    let i = i as i32;
                    v.push(self.check((l + 16 + i % 2 * 320, y + 114 + i / 2 * 25, 300, 24), k, t));
                }
                v.push(group((l, y + 234, W - 28, 60), tr("Eigenes Hintergrundbild für die Anmeldung", "Another wallpaper for the login screen")));
                v.push(self.entry((l + 16, y + 256, 360, 24), "GreeterBack"));
                v.push(note((l + 388, y + 252, W - 28 - 400, 34), tr("Pfad zu einem Bild. Leer: wie auf dem Desktop.", "Path of a picture. Empty: as on the desktop.")));
                let state = match &dir {
                    None => tr("Noch nicht eingerichtet. Im Terminal: sudo alya-wmaker-greetd-setup", "Not set up yet. In a terminal: sudo alya-wmaker-greetd-setup")
                        .to_string(),
                    Some(d) => match std::fs::metadata(d.join("Defaults/WindowMaker")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()) {
                        None => tr("Eingerichtet, noch nichts übertragen.", "Set up, nothing transferred yet.").into(),
                        Some(t) if t.as_secs() < 60 => tr("Gerade eben übertragen.", "Transferred just now.").into(),
                        Some(t) if t.as_secs() < 7200 => format!("{} {} min", tr("Zuletzt übertragen vor", "Last transferred, ago:"), t.as_secs() / 60),
                        Some(t) => format!("{} {} h", tr("Zuletzt übertragen vor", "Last transferred, ago:"), t.as_secs() / 3600),
                    },
                };
                v.push(note((l, y + 312, 420, 34), &state));
                let mut b = w((W - 14 - 200, y + 304, 200, 26), Kind::Button(tr("Jetzt übertragen", "Transfer now").into()), Act::Transfer);
                b.on = dir.is_some();
                v.push(b);
                v
            }
            _ => {
                let cur = self.st("Terminal").to_string();
                let auto = wmcommon::desktop::terminal("", &self.apps).unwrap_or_default();
                let mut ts = vec![(format!("{} ({auto})", tr("Automatisch", "Automatic")), String::new())];
                ts.extend(wmcommon::desktop::terminals(&self.apps));
                let at = ts.iter().position(|t| t.1 == cur);
                let rows = ts.iter().map(|t| (t.0.clone(), Act::Set("Terminal".into(), Pl::s(t.1.clone())))).collect();
                let missing = !cur.is_empty() && !wmcommon::desktop::installed(cur.split_whitespace().next().unwrap_or(""));
                let hint = if missing {
                    tr(
                        "Dieses Terminal ist nicht installiert. Bis dahin gilt die automatische Wahl.",
                        "This terminal is not installed. The automatic choice is used until it is.",
                    )
                } else {
                    tr(
                        "Das Terminal gilt für Hauptmenü, Tastenkürzel und Programme, die eins brauchen ($TERMINAL); laufende erst nach ihrem Neustart. Der Dateimanager öffnet Ordner und USB-Sticks; er gilt nur unter Window Maker, andere Desktops behalten ihren.",
                        "The terminal is used for the root menu, its shortcut and programs that need one ($TERMINAL), running ones after a restart. The file manager opens folders and USB sticks; it applies to Window Maker only, other desktops keep theirs.",
                    )
                };
                let fm = self.st("FileManager").to_string();
                let mut fs = vec![(tr("Automatisch (System entscheidet)", "Automatic (system decides)").to_string(), String::new())];
                fs.extend(wmcommon::desktop::file_managers(&self.apps));
                let fat = fs.iter().position(|f| f.1 == fm);
                let frows = fs.iter().map(|f| (f.0.clone(), Act::Set("FileManager".into(), Pl::s(f.1.clone())))).collect();
                let y2 = y + 152;
                vec![
                group((l, y, W - 28, 136), tr("Standardprogramme", "Default programs")),
                label((l + 16, y + 24, 100, 24), "Terminal:"),
                w((l + 120, y + 24, 260, 24), Kind::Pop(at.map_or_else(|| cur.clone(), |i| ts[i].0.clone())), Act::Menu("Terminal".into(), rows, at.unwrap_or(usize::MAX))),
                label((l + 396, y + 24, 70, 24), tr("Befehl:", "Command:")),
                self.entry((l + 470, y + 24, 270, 24), "Terminal"),
                label((l + 16, y + 56, 100, 24), tr("Dateimanager:", "File manager:")),
                w((l + 120, y + 56, 260, 24), Kind::Pop(fat.map_or_else(|| fm.clone(), |i| fs[i].0.clone())), Act::Menu(tr("Dateimanager", "File manager").into(), frows, fat.unwrap_or(usize::MAX))),
                note((l + 16, y + 90, W - 60, 34), hint),
                group((l, y2, W - 28, 110), tr("X11-Programme", "X11 programs")),
                self.uncheck((l + 16, y2 + 24, W - 60, 24), "X11ScaledByCompositor", tr("Auf skalierten Bildschirmen selbst scharf zeichnen lassen", "Let them draw sharply themselves on scaled monitors")),
                note((l + 16, y2 + 52, W - 60, 50), tr("Ausschalten, wenn ein altes Programm winzig erscheint. Dann werden alle X11-Programme vergrößert und etwas unscharf. Wirkt für Programme, die danach starten.", "Switch off if an old program appears tiny. All X11 programs are then enlarged and slightly blurred. Affects programs started afterwards.")),
                group((l, y2 + 116, W - 28, 50), tr("Spiele", "Games")),
                self.check((l + 16, y2 + 134, W - 60, 24), "AdaptiveSync", tr("Bildwiederholrate folgt Vollbildprogrammen (FreeSync), wenn der Bildschirm es kann", "Refresh rate follows fullscreen programs (FreeSync) if the monitor can do it")),
                group((l, y2 + 172, W - 28, 50), tr("Bildschirmfotos", "Screenshots")),
                self.check((l + 16, y2 + 190, W - 60, 24), "ScreenshotWindow", tr("Gewählten Bereich danach in einem Fenster zeigen, zum Markieren und Speichern", "Show a picked area in a window afterwards, to mark and save it")),
                note((l, y2 + 226, W - 28, 20), &format!("{} {}", tr("Alle Einstellungen stehen in", "All settings are in"), wmcommon::prefs::Prefs::path().display())),
                ]
            }
        }
    }

    fn appearance_page(&mut self) -> Vec<Wd> {
        let (l, rx, half) = (14, 250, W - 250 - 14);
        let y = TOP + 6;
        self.preselect("parts", Some(0), 1);
        self.preselect("styles", None, 1);
        let label = |r: Rect, t: &str| w(r, Kind::Label(t.into()), Act::None);
        let sty = self.chosen("styles");
        let styles: Vec<(String, String)> = self.styles.iter().map(|s| (s.0.clone(), String::new())).collect();
        let mut v = vec![
            label((l, y, 220, 20), tr("Stile und Themes:", "Styles and themes:")),
            self.list((l, y + 22, 220, H - y - 22 - 88), "styles", styles, sty != usize::MAX),
        ];
        let mut b =
            w((l, H - 74, 220, 26), Kind::Button(tr("Diesen Stil nehmen", "Use this style").into()), self.styles.get(sty).map_or(Act::None, |s| Act::Style(s.1.clone())));
        b.on = sty < self.styles.len();
        v.push(b);

        let (back, ink, ..) = PARTS[self.chosen("parts").min(PARTS.len() - 1)];
        v.push(label((rx, y, half, 20), tr("Einzelne Teile:", "Single parts:")));
        v.push(self.list((rx, y + 22, half, 7 * 18 + 2), "parts", PARTS.iter().map(|p| (tr(p.2, p.3).into(), String::new())).collect(), true));
        let p = self.parts(back);
        let kind = p.first().map(|k| k.to_ascii_lowercase()).unwrap_or_default();
        let kinds = [
            ("solid", tr("Einfarbig", "Solid")),
            ("hgradient", tr("Verlauf waagerecht", "Horizontal gradient")),
            ("vgradient", tr("Verlauf senkrecht", "Vertical gradient")),
            ("dgradient", tr("Verlauf diagonal", "Diagonal gradient")),
        ];
        let cur = kinds.iter().position(|k| k.0 == kind);
        // A changed kind keeps the colours.
        let c1 = p.get(1).filter(|c| color(c).is_some()).cloned().unwrap_or("rgb:aa/aa/aa".into());
        let c2 = p.get(2).filter(|c| color(c).is_some()).cloned().unwrap_or("rgb:55/55/55".into());
        let menu = kinds
            .iter()
            .map(|(k, t)| {
                let mut a = vec![Pl::s(*k), Pl::s(c1.clone())];
                if *k != "solid" {
                    a.push(Pl::s(c2.clone()));
                }
                (t.to_string(), Act::Set(back.into(), Pl::Arr(a)))
            })
            .collect();
        let y2 = y + 164;
        v.push(label((rx, y2, 90, 26), tr("Füllung:", "Fill:")));
        v.push(w(
            (rx + 100, y2, 190, 26),
            Kind::Pop(cur.map_or(tr("Bild oder Muster", "Picture or pattern"), |i| kinds[i].1).into()),
            Act::Menu(tr("Füllung", "Fill").into(), menu, cur.unwrap_or(usize::MAX)),
        ));
        v.push(label((rx, y2 + 34, 90, 26), tr("Farben:", "Colours:")));
        for i in 1..3usize {
            let mut s = w((rx + 100 + (i as i32 - 1) * 64, y2 + 34, 58, 26), Kind::Swatch(self.color_at(back, i)), Act::Color(back.into(), i));
            s.on = cur.is_some_and(|c| i == 1 || c > 0);
            v.push(s);
        }
        v.push(label((rx + 240, y2 + 34, 60, 26), tr("Schrift:", "Text:")));
        let mut s = w(
            (rx + 300, y2 + 34, 58, 26),
            Kind::Swatch(if ink.is_empty() { 0 } else { self.color_at(ink, 0) }),
            if ink.is_empty() { Act::None } else { Act::Color(ink.into(), 0) },
        );
        s.on = !ink.is_empty();
        v.push(s);
        // A sample of the chosen part
        let t = self.raw(back).and_then(Texture::parse).unwrap_or(Texture::Solid(0xffaaaaaa));
        let (sw, sh) = match back {
            "IconBack" => (64, 64),
            "WorkspaceBack" => (100, 56),
            _ => (half, 24),
        };
        let mut i = t.render(sw, sh, if back == "IconBack" { Relief::Icon } else { Relief::Raised }, &load_pixmap);
        if !ink.is_empty() && sh < 30 {
            let f = &self.bold;
            f.draw(&mut i, (sw - f.width("Window Maker")) / 2, (sh - f.height) / 2, "Window Maker", self.color_at(ink, 0));
        }
        v.push(w((rx + (half - sw) / 2, y2 + 76, sw, sh), Kind::Picture(i), Act::None));
        v.push(label((rx, y2 + 146, 90, 26), tr("Dunkelmodus:", "Dark mode:")));
        v.push(self.choice(
            (rx + 100, y2 + 146, 190, 26),
            "AppTheme",
            tr("Programme", "Programs"),
            &[
                ("", tr("Nicht festlegen", "Do not set")),
                ("Dark", tr("An: dunkle Programme", "On: dark programs")),
                ("Light", tr("Aus: helle Programme", "Off: light programs")),
            ],
        ));
        let t = tr(
            "Gilt für GTK, Qt, Browser und Discord, bei manchen erst nach einem Neustart. Das Hintergrundbild steht im Hauptmenü unter Erscheinungsbild.",
            "For GTK, Qt, browsers and Discord, some need a restart. The wallpaper is in the root menu under Appearance.",
        );
        v.push(w((rx, H - 90, half, 50), Kind::Note(t.into()), Act::None));
        v
    }

    pub fn modal_page(&self) -> Vec<Wd> {
        let (x, y, ww, h) = DIALOG;
        let title = |t: &str| w((x + 20, y + 16, ww - 40, 20), Kind::Label(t.into()), Act::None);
        let note = |t: String| w((x + 20, y + 50, ww - 40, 80), Kind::Note(t), Act::None);
        let button = |i: i32, t: &str, a: Act| w((x + ww - 20 - 120 * (i + 1) - 8 * i, y + h - 40, 120, 26), Kind::Button(t.into()), a);
        match &self.modal {
            Some(Modal::Keep(t, _)) => {
                let s = t.saturating_duration_since(std::time::Instant::now()).as_secs() + 1;
                vec![
                    title(tr("Ist alles gut zu sehen?", "Is everything visible?")),
                    note(format!(
                        "{} {s} {}",
                        tr("Ohne Antwort kommen die alten Bildschirmeinstellungen in", "Without an answer the old monitor settings return in"),
                        tr("Sekunden zurück.", "seconds.")
                    )),
                    button(0, tr("Behalten", "Keep"), Act::Dialog(true)),
                    button(1, tr("Zurück", "Go back"), Act::Dialog(false)),
                ]
            }
            Some(Modal::Color(_, _, c)) => {
                let mut v = vec![title(tr("Farbe", "Colour"))];
                for (i, t) in [tr("Rot:", "Red:"), tr("Grün:", "Green:"), tr("Blau:", "Blue:")].into_iter().enumerate() {
                    let i32i = i as i32;
                    v.push(w((x + 20, y + 46 + i32i * 30, 60, 24), Kind::Label(t.into()), Act::None));
                    v.push(w((x + 80, y + 46 + i32i * 30, 220, 24), Kind::Slider(c[i] as f64 / 255.0, c[i].to_string()), Act::Channel(i)));
                }
                let rgb = BLACK | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
                v.push(w((x + 310, y + 46, 70, 50), Kind::Swatch(rgb), Act::None));
                v.push(self.entry((x + 304, y + 106, 82, 24), "color#"));
                v.push(button(0, "OK", Act::Dialog(true)));
                v.push(button(1, tr("Abbrechen", "Cancel"), Act::Dialog(false)));
                v
            }
            Some(Modal::Unsaved) => vec![
                title(tr("Änderungen speichern?", "Save the changes?")),
                note(tr("Es gibt Änderungen, die noch nicht gespeichert sind.", "Some changes are not saved yet.").into()),
                button(0, tr("Speichern", "Save"), Act::Save),
                button(1, tr("Verwerfen", "Discard"), Act::Discard),
                button(2, tr("Abbrechen", "Cancel"), Act::Dialog(false)),
            ],
            Some(Modal::Error(e)) => vec![title(tr("Das hat nicht geklappt", "That did not work")), note(e.clone()), button(0, "OK", Act::Dialog(true))],
            None => vec![],
        }
    }
}

/// "Mod4+Control+L" as it is printed on the keys
fn pretty(k: &str) -> String {
    k.split('+')
        .map(|p| match p.to_ascii_lowercase().as_str() {
            "mod1" => "Alt".into(),
            "mod4" => "Super".into(),
            "control" => tr("Strg", "Ctrl").into(),
            "shift" => tr("Umschalt", "Shift").into(),
            "print" => tr("Druck", "Print").into(),
            "xf86audioraisevolume" => tr("Lauter-Taste", "Volume up key").into(),
            "xf86audiolowervolume" => tr("Leiser-Taste", "Volume down key").into(),
            "xf86audiomute" => tr("Stumm-Taste", "Mute key").into(),
            "xf86audiomicmute" => tr("Mikrofon-Taste", "Microphone key").into(),
            "xf86monbrightnessup" => tr("Heller-Taste", "Brightness up key").into(),
            "xf86monbrightnessdown" => tr("Dunkler-Taste", "Brightness down key").into(),
            "up" => tr("Hoch", "Up").into(),
            "down" => tr("Runter", "Down").into(),
            "left" => tr("Links", "Left").into(),
            "right" => tr("Rechts", "Right").into(),
            _ => p.to_string(),
        })
        .collect::<Vec<String>>()
        .join("+")
}
