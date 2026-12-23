//! Reads ~/GNUstep/Defaults/WindowMaker on top of the shipped defaults.
use crate::levels::Kind;
use crate::media::Media as Player;
use smithay::input::keyboard::{xkb, Keysym, ModifiersState};
use std::path::PathBuf;
use std::time::SystemTime;
pub use wmcommon::prefs::{data_roots, expand, load_pixmap, read_user, user_root, write_atomic};
use wmcommon::{look::Look, prefs, prefs::Prefs, text::Font, texture::Texture, Pl};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyAct {
    RootMenu,
    WindowList,
    WindowMenu,
    Mini,
    Hide,
    HideOthers,
    Close,
    Max(u8),
    Full,
    Shade,
    Omni,
    Raise,
    Lower,
    FocusNext,
    FocusPrev,
    NextWs,
    PrevWs,
    Ws(usize),
    MoveWs(usize),
    MoveNextWs,
    MovePrevWs,
    Run,
    Launcher,
    Terminal,
    Files,
    Lock,
    Exit,
    /// all monitors, the focused window, or what the user picks
    Shot,
    ShotWindow,
    ShotPick,
    /// Lucyna Shot, our Spectacle: a picture or, if true, a film
    Lucyna(bool),
    ClipMenu,
    NoteMenu,
    Saver,
    /// what, and by how many percent; 0 mutes
    Level(Kind, i32),
    Media(Player),
}

pub const MAX_H: u8 = 1;
pub const MAX_V: u8 = 2;
pub const MAX_L: u8 = 4;
pub const MAX_R: u8 = 8;
pub const MAX_T: u8 = 16;
pub const MAX_B: u8 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub logo: bool,
}

impl From<&ModifiersState> for Mods {
    fn from(m: &ModifiersState) -> Mods {
        Mods { shift: m.shift, ctrl: m.ctrl, alt: m.alt, logo: m.logo }
    }
}

pub fn parse_key(s: &str) -> Option<(Mods, Keysym)> {
    let mut m = Mods::default();
    let parts: Vec<&str> = s.split('+').map(str::trim).collect();
    let (key, mods) = parts.split_last()?;
    for p in mods {
        match p.to_ascii_lowercase().as_str() {
            "shift" => m.shift = true,
            "control" | "ctrl" => m.ctrl = true,
            "mod1" | "alt" | "meta" => m.alt = true,
            "mod4" | "super" | "logo" | "hyper" => m.logo = true,
            _ => return None,
        }
    }
    let k = xkb::keysym_from_name(key, xkb::KEYSYM_CASE_INSENSITIVE);
    (k.raw() != 0).then_some((m, k))
}

pub struct Config {
    pub pl: Pl,
    path: PathBuf,
    stamp: Option<SystemTime>,
    pub title_font: Font,
    /// menus and panels
    pub look: Look,
    pub icon_font: Font,
    pub clip_font: Font,
    pub big_font: Font,
    /// focused, unfocused
    pub title_back: [Texture; 2],
    pub title_color: [u32; 2],
    pub resizebar: Texture,
    pub icon_back: Texture,
    pub icon_title: [u32; 2],
    pub clip_color: u32,
    pub clip_collapsed: u32,
    pub border: [u32; 2],
    pub drag_mod: Mods,
    pub dbl_ms: u32,
    pub keys: Vec<(Mods, Keysym, KeyAct)>,
}

impl Config {
    pub fn load() -> Config {
        let path = Prefs::path();
        let user = read_user(&path).unwrap_or(Pl::Dict(vec![]));
        Config::build(path, user)
    }

    fn build(path: PathBuf, user: Pl) -> Config {
        let p = Prefs::new(&user);
        let st = |k: &str| p.st(k);
        let (col, tex, font) = (|k: &str| p.color(k), |k: &str| p.texture(k), |k: &str| p.font(k));
        let mut keys = vec![];
        let mut add = |k: &str, a: KeyAct| {
            let s = st(k);
            if !s.is_empty() && !s.eq_ignore_ascii_case("none") {
                match parse_key(s) {
                    Some((m, sym)) => keys.push((m, sym, a)),
                    None => eprintln!("wmaker: {k}: unknown key \"{s}\""),
                }
            }
        };
        use KeyAct::*;
        for (k, a) in [
            ("RootMenuKey", RootMenu),
            ("WindowListKey", WindowList),
            ("WindowMenuKey", WindowMenu),
            ("MiniaturizeKey", Mini),
            ("HideKey", Hide),
            ("HideOthersKey", HideOthers),
            ("CloseKey", Close),
            ("MaximizeKey", Max(MAX_H | MAX_V)),
            ("VMaximizeKey", Max(MAX_V)),
            ("HMaximizeKey", Max(MAX_H)),
            ("LHMaximizeKey", Max(MAX_V | MAX_L)),
            ("RHMaximizeKey", Max(MAX_V | MAX_R)),
            ("THMaximizeKey", Max(MAX_H | MAX_T)),
            ("BHMaximizeKey", Max(MAX_H | MAX_B)),
            ("TLCMaximizeKey", Max(MAX_L | MAX_T)),
            ("TRCMaximizeKey", Max(MAX_R | MAX_T)),
            ("BLCMaximizeKey", Max(MAX_L | MAX_B)),
            ("BRCMaximizeKey", Max(MAX_R | MAX_B)),
            ("FullscreenKey", Full),
            ("ShadeKey", Shade),
            ("OmnipresentKey", Omni),
            ("RaiseKey", Raise),
            ("LowerKey", Lower),
            ("FocusNextKey", FocusNext),
            ("FocusPrevKey", FocusPrev),
            ("NextWorkspaceKey", NextWs),
            ("PrevWorkspaceKey", PrevWs),
            ("MoveToNextWorkspaceKey", MoveNextWs),
            ("MoveToPrevWorkspaceKey", MovePrevWs),
            ("RunKey", Run),
            ("LauncherKey", Launcher),
            ("LockKey", Lock),
            ("TerminalKey", Terminal),
            ("FileManagerKey", Files),
            ("ExitKey", Exit),
            ("ScreenCaptureKey", Shot),
            ("WindowCaptureKey", ShotWindow),
            ("PartialCaptureKey", ShotPick),
            ("PartialCaptureKey2", ShotPick),
            ("LucynaShotKey", Lucyna(false)),
            ("LucynaRecordKey", Lucyna(true)),
            ("ClipboardKey", ClipMenu),
            ("NotificationsKey", NoteMenu),
            ("SaverKey", Saver),
            ("VolumeUpKey", Level(Kind::Volume, 5)),
            ("VolumeDownKey", Level(Kind::Volume, -5)),
            ("MuteKey", Level(Kind::Volume, 0)),
            ("MicMuteKey", Level(Kind::Mic, 0)),
            ("BrightnessUpKey", Level(Kind::Light, 5)),
            ("BrightnessDownKey", Level(Kind::Light, -5)),
            ("MediaPlayKey", Media(Player::Play)),
            ("MediaStopKey", Media(Player::Stop)),
            ("MediaNextKey", Media(Player::Next)),
            ("MediaPrevKey", Media(Player::Prev)),
        ] {
            // Switched off, its key belongs to the programs.
            if a != Launcher || p.flag("Launcher") {
                add(k, a);
            }
        }
        for i in 1..=10 {
            add(&format!("Workspace{i}Key"), Ws(i - 1));
            add(&format!("MoveToWorkspace{i}Key"), MoveWs(i - 1));
        }
        // Headsets have a key of its own for pausing.
        if !st("MediaPlayKey").is_empty() && !st("MediaPlayKey").eq_ignore_ascii_case("none") {
            keys.push((Mods::default(), Keysym::XF86_AudioPause, Media(Player::Pause)));
        }
        let drag_mod = parse_key(&format!("{}+a", st("ModifierKey"))).map(|k| k.0).unwrap_or(Mods { alt: true, ..Default::default() });
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        // Panels take the colours of the theme, as wmshot and WPrefs do.
        wmcommon::palette::follow(&p);
        // The login screen shows the looks of others and has nobody to tell.
        if let Some(d) = crate::apptheme::config().filter(|_| !cfg!(test) && !std::env::args().any(|a| a.starts_with("--greeter"))) {
            crate::apptheme::write(&d.join("wmaker-alya/theme.ini"), &wmcommon::palette::export(&p));
        }
        Config {
            title_font: font("WindowTitleFont"),
            icon_font: font("IconTitleFont"),
            clip_font: font("ClipTitleFont"),
            big_font: font("LargeDisplayFont"),
            title_back: [tex("FTitleBack"), tex("UTitleBack")],
            title_color: [col("FTitleColor"), col("UTitleColor")],
            resizebar: tex("ResizebarBack"),
            look: Look::new(&p),
            icon_back: tex("IconBack"),
            icon_title: [col("IconTitleColor"), col("IconTitleBack")],
            clip_color: col("ClipTitleColor"),
            clip_collapsed: col("CClipTitleColor"),
            border: [col("FrameFocusedBorderColor"), col("FrameBorderColor")],
            drag_mod,
            dbl_ms: st("DoubleClickTime").parse().unwrap_or(250),
            keys,
            pl: p.pl,
            path,
            stamp,
        }
    }

    /// Rereads the file if someone changed it. Returns true when the settings are new.
    pub fn refresh(&mut self) -> bool {
        let now = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if now == self.stamp {
            return false;
        }
        self.stamp = now;
        match read_user(&self.path) {
            Some(u) => {
                *self = Config::build(self.path.clone(), u);
                true
            }
            // A broken file keeps the settings that already work.
            None => false,
        }
    }

    /// Changes the user's settings and writes them back, keeping every other key.
    pub fn update(&mut self, changes: &Pl) -> Result<(), String> {
        let mut user = read_user(&self.path).ok_or_else(|| format!("{} is damaged and was left alone", self.path.display()))?;
        user.merge(changes);
        write_atomic(&self.path, &user.write())?;
        *self = Config::build(self.path.clone(), user);
        Ok(())
    }

    pub fn st(&self, k: &str) -> &str {
        self.pl.get(k).and_then(Pl::str).unwrap_or("")
    }
    pub fn flag(&self, k: &str) -> bool {
        prefs::yes(self.st(k))
    }
    pub fn num(&self, k: &str, default: i32) -> i32 {
        self.st(k).trim().parse().unwrap_or(default)
    }

    /// Texture of the background for a workspace.
    pub fn background(&self, ws: usize) -> Pl {
        let special = self.pl.get("WorkspaceSpecificBack").and_then(Pl::arr).and_then(|a| a.get(ws)).filter(|p| Texture::parse(p).is_some());
        special
            .or_else(|| self.pl.get("WorkspaceBack").filter(|p| Texture::parse(p).is_some()))
            .cloned()
            .unwrap_or_else(|| Pl::Arr(vec![Pl::s("solid"), Pl::s("rgb:50/50/75")]))
    }

    /// The property list change that gives one workspace (or all of them) a new background.
    pub fn background_change(&self, back: Pl, ws: Option<usize>) -> Pl {
        Pl::Dict(match ws {
            None => vec![("WorkspaceBack".into(), back), ("WorkspaceSpecificBack".into(), Pl::Arr(vec![]))],
            Some(n) => {
                let mut a = self.pl.get("WorkspaceSpecificBack").and_then(Pl::arr).map(<[Pl]>::to_vec).unwrap_or_default();
                while a.len() <= n {
                    a.push(Pl::Arr(vec![]));
                }
                a[n] = back;
                vec![("WorkspaceSpecificBack".into(), Pl::Arr(a))]
            }
        })
    }

    pub fn title_height(&self) -> i32 {
        self.title_font.height + 8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_and_backgrounds() {
        let (m, k) = parse_key("Mod1+Shift+Tab").unwrap();
        assert!(m.alt && m.shift && !m.ctrl);
        assert_eq!(k, Keysym::Tab);
        assert!(parse_key("Foo+x").is_none());
        let mut c = Config::build("/nonexistent/x".into(), Pl::Dict(vec![]));
        assert!(c.keys.iter().any(|k| k.2 == KeyAct::Ws(9)));
        let b = Pl::Arr(vec![Pl::s("solid"), Pl::s("red")]);
        let ch = c.background_change(b.clone(), Some(2));
        c.pl.merge(&ch);
        assert_eq!(c.background(2), b);
        assert_ne!(c.background(1), b);
        let ch = c.background_change(b.clone(), None);
        c.pl.merge(&ch);
        assert_eq!((c.background(1), c.background(2)), (b.clone(), b));
    }
}
