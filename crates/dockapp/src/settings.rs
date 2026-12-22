//! What the menu of a dockapp changes is kept in GNUstep/Defaults, next to the settings of Window Maker.
use crate::Item;
use std::path::PathBuf;
use wmcommon::prefs::{read_user, write_atomic, yes, Prefs};
use wmcommon::{tr, Pl};

pub struct Settings {
    path: PathBuf,
    pl: Pl,
    /// may pictures move? On unless switched off.
    pub motion: bool,
}

/// Menu entry that switches the motion
pub const MOTION: i32 = 9000;

impl Settings {
    pub fn load(name: &str) -> Settings {
        let path = Prefs::path().with_file_name(name);
        let pl = read_user(&path).unwrap_or(Pl::Dict(vec![]));
        let motion = pl.get("Animation").and_then(Pl::str).is_none_or(yes);
        Settings { path, pl, motion }
    }
    pub fn text(&self, key: &str) -> String {
        self.pl.get(key).and_then(Pl::str).unwrap_or_default().into()
    }
    pub fn set(&mut self, key: &str, v: &str) {
        self.pl.set(key, Pl::s(v));
        if let Err(e) = write_atomic(&self.path, &self.pl.write()) {
            eprintln!("{e}");
        }
    }
    pub fn item(&self) -> Item {
        Item { id: MOTION, text: "Animation".into(), enabled: true, mark: Some(if self.motion { 'x' } else { ' ' }), sub: vec![] }
    }
    /// Handles the entry; false if another one was chosen.
    pub fn chosen(&mut self, id: Option<i32>) -> bool {
        let hit = id == Some(MOTION);
        if hit {
            self.motion = !self.motion;
            self.set("Animation", if self.motion { "YES" } else { "NO" });
        }
        hit
    }
}

/// 7.3 GB from bytes
pub fn gigabytes(b: u64) -> String {
    let g = b as f64 / 1073741824.0;
    let s = if g < 99.95 { format!("{g:.1}") } else { format!("{g:.0}") };
    match g {
        g if g >= 1000.0 => format!("{:.1} TB", g / 1024.0),
        _ => format!("{s} GB"),
    }
    .replace('.', tr(",", "."))
}
