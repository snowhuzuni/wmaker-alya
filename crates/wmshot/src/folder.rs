//! "Save as": the name, and the folder it goes to.
use crate::free;
use crate::places::{leftover, mounts, places, Place};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wings::widgets::ROW;
use wmcommon::desktop::{default_shots, home, shots};
use wmcommon::tr;

/// Rows that can be seen in both lists
pub const ROWS: usize = 14;
pub const LIST_H: i32 = ROWS as i32 * ROW + 2;
pub const SIZE: (i32, i32) = (580, 442);

pub struct Saver {
    pub name: String,
    /// what the name was before anybody typed, and the name of the picture it came from
    offered: String,
    file: PathBuf,
    pub dir: PathBuf,
    pub folders: Vec<String>,
    pub sel: Option<usize>,
    pub off: usize,
    pub places: Vec<Place>,
    pub places_off: usize,
    /// name of a folder that is being made
    pub new: Option<String>,
    /// New pictures go here from now on; None: not touched
    always: Option<bool>,
    pub note: String,
    opened: Option<Instant>,
}

impl Saver {
    pub fn new(file: &Path) -> Saver {
        let mut s = Saver {
            name: String::new(),
            offered: String::new(),
            file: file.file_name().map(|f| Path::new(f).with_extension("png")).unwrap_or_default(),
            dir: PathBuf::new(),
            folders: vec![],
            sel: None,
            off: 0,
            places: places(&mounts()),
            places_off: 0,
            new: None,
            always: None,
            note: String::new(),
            opened: None,
        };
        if !s.open(file.parent().unwrap_or(Path::new("/")).to_path_buf()) {
            s.open(home());
        }
        s.opened = None;
        s
    }

    /// Shows this folder. One that cannot be read is not entered.
    pub fn open(&mut self, dir: PathBuf) -> bool {
        let list = match std::fs::read_dir(&dir) {
            Ok(l) => l,
            Err(e) => {
                self.note = format!("{}: {e}", dir.display());
                return false;
            }
        };
        let there = mounts();
        let mut v: Vec<String> = list.flatten().filter(|e| !leftover(&e.path(), &there) && e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with('.')).collect();
        v.sort_by_key(|n| n.to_lowercase());
        (self.folders, self.sel, self.off, self.new) = (v, None, 0, None);
        self.note.clear();
        self.dir = dir;
        self.opened = Some(Instant::now());
        // As long as nobody has typed a name, it is one that is free here.
        if self.name == self.offered {
            self.name = free(&self.dir.join(&self.file)).file_name().unwrap_or_default().to_string_lossy().into_owned();
            self.offered = self.name.clone();
        }
        true
    }
    /// The row of the place this folder belongs to
    pub fn here(&self) -> Option<usize> {
        let depth = |p: &Place| p.dir.as_ref().filter(|d| self.dir.starts_with(d)).map(|d| d.components().count());
        self.places.iter().enumerate().filter_map(|(i, p)| Some((depth(p)?, i))).max().map(|m| m.1)
    }
    /// The second half of a double click must not enter a folder of the new list.
    pub fn just_opened(&self) -> bool {
        self.opened.is_some_and(|t| t.elapsed() < Duration::from_millis(350))
    }
    pub fn enter(&mut self, i: usize) {
        if let Some(d) = self.folders.get(i).map(|f| self.dir.join(f)) {
            self.open(d);
        }
    }
    /// One folder up; the one it came from is marked.
    pub fn up(&mut self) {
        let Some(p) = self.dir.parent().map(Path::to_path_buf) else { return };
        let from = self.dir.file_name().map(|f| f.to_string_lossy().into_owned());
        if self.open(p) {
            if let Some(i) = self.folders.iter().position(|f| Some(f) == from.as_ref()) {
                self.select(i);
            }
        }
    }
    fn select(&mut self, i: usize) {
        self.sel = Some(i);
        self.off = self.off.clamp((i + 1).saturating_sub(ROWS), i);
    }
    pub fn step(&mut self, d: i32) {
        if !self.folders.is_empty() {
            let i = self.sel.map_or(if d > 0 { 0 } else { self.folders.len() as i32 - 1 }, |i| i as i32 + d);
            self.select(i.clamp(0, self.folders.len() as i32 - 1) as usize);
        }
    }
    pub fn scroll(&mut self, places: bool, d: i32) {
        let (off, n) = if places { (&mut self.places_off, self.places.len()) } else { (&mut self.off, self.folders.len()) };
        *off = (*off as i32 + d).clamp(0, n.saturating_sub(ROWS) as i32) as usize;
    }
    /// Makes the folder that was typed and enters it.
    pub fn make(&mut self) {
        let Some(n) = self.new.as_ref().map(|n| n.trim().to_string()) else { return };
        if n.is_empty() || n.contains('/') || n == "." || n == ".." {
            self.note = tr("Dieser Name geht nicht.", "This name is not possible.").into();
            return;
        }
        let d = self.dir.join(n);
        match std::fs::create_dir(&d) {
            Ok(()) => {
                self.open(d);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => self.note = format!("{}: {}", tr("Gibt es schon", "Already exists"), d.display()),
            Err(e) => self.note = format!("{}: {e}", d.display()),
        }
    }

    pub fn always(&self) -> bool {
        self.always.unwrap_or_else(|| shots() == self.dir)
    }
    pub fn toggle(&mut self) {
        self.always = Some(!self.always());
    }
    /// Where new pictures go after saving into `dir`; None: as before. The inner None is the usual folder.
    pub fn change(&self, dir: &Path) -> Option<Option<PathBuf>> {
        let now = shots();
        match self.always? {
            true if now != dir => Some((dir != default_shots()).then(|| dir.to_path_buf())),
            false if now == dir && now != default_shots() => Some(None),
            _ => None,
        }
    }
}
