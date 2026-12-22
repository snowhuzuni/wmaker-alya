//! Built-in wallpaper handling: finds pictures, renders them off the main thread, makes previews.
use crate::config::{data_roots, expand, load_pixmap};
use crate::state::State;
use smithay::reexports::calloop::channel::Sender;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;
use wmcommon::{desktop, image::with_scale, texture::Relief, texture::Texture, Image, Pl};

pub const THUMB: (i32, i32) = (152, 95);

/// Name shown, texture name in the config file
pub const MODES: [(&str, &str, &str); 5] = [
    ("Füllen", "Fill", "fpixmap"),
    ("Einpassen", "Fit", "mpixmap"),
    ("Strecken", "Stretch", "spixmap"),
    ("Zentrieren", "Center", "cpixmap"),
    ("Kacheln", "Tile", "tpixmap"),
];

pub enum Msg {
    /// work another thread has prepared for the main one
    Do(Box<dyn FnOnce(&mut State) + Send>),
    Back(String, Image),
    /// None: the file is not a readable picture
    Thumb(PathBuf, Option<Image>),
    List(Vec<PathBuf>),
    /// contents of a folder, or what a search below it found: number of the request, folders, pictures
    Dir(u32, Vec<PathBuf>, Vec<PathBuf>),
}

pub struct Loader {
    tx: Sender<Msg>,
    thumbs: mpsc::Sender<PathBuf>,
    /// number of the latest request for a folder; older ones give up
    latest: Arc<AtomicU32>,
}

impl Loader {
    pub fn new(tx: Sender<Msg>) -> Loader {
        let (thumbs, rx) = mpsc::channel::<PathBuf>();
        // Large pictures take a while to decode, so several threads share the work.
        let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 6)) {
            let (t, rx) = (tx.clone(), rx.clone());
            std::thread::spawn(move || loop {
                let next = rx.lock().ok().and_then(|r| r.recv().ok());
                let Some(p) = next else { break };
                let i = Image::load(&p, THUMB.0).map(|i| cover(&i, THUMB.0, THUMB.1));
                if t.send(Msg::Thumb(p, i)).is_err() {
                    break;
                }
            });
        }
        Loader { tx, thumbs, latest: Arc::default() }
    }
    pub fn sender(&self) -> Sender<Msg> {
        self.tx.clone()
    }
    pub fn background(&self, key: String, tex: Texture, w: i32, h: i32, scale: f64) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let find = |n: &str| {
                let i = load_pixmap(n);
                if i.is_none() {
                    eprintln!("wmaker: background {n} cannot be loaded");
                }
                i
            };
            let _ = tx.send(Msg::Back(key, with_scale(scale, || tex.render(w, h, Relief::Flat, &find))));
        });
    }
    pub fn thumb(&self, p: PathBuf) {
        let _ = self.thumbs.send(p);
    }
    /// Reads a folder, or looks for a name in it and everything below. Returns the number of the request.
    pub fn folder(&self, d: PathBuf, query: String) -> u32 {
        let n = self.latest.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, latest) = (self.tx.clone(), self.latest.clone());
        std::thread::spawn(move || {
            let (f, p) = folder(&d, &query, &|| latest.load(Ordering::Relaxed) != n);
            let _ = tx.send(Msg::Dir(n, f, p));
        });
        n
    }
    pub fn scan(&self, extra: Vec<PathBuf>) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::List(scan(&dirs(extra))));
        });
    }
}

fn cover(i: &Image, w: i32, h: i32) -> Image {
    let f = (w as f32 / i.w as f32).max(h as f32 / i.h as f32);
    let s = i.scale((i.w as f32 * f).ceil() as i32, (i.h as f32 * f).ceil() as i32);
    s.crop((s.w - w) / 2, (s.h - h) / 2, w, h)
}

/// The XDG pictures folder, which is localised ("Bilder").
pub use wmcommon::desktop::{pictures, user_dir};

fn dirs(extra: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut v = extra;
    let pics = pictures();
    // Wallpaper folders by any spelling, then pictures lying directly in the pictures folder.
    for base in [&pics, &desktop::home()] {
        for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.contains("wallpaper") || n.contains("hintergr") || n.contains("background") {
                v.push(e.path());
            }
        }
    }
    v.extend(data_roots().iter().map(|r| r.join("Backgrounds")));
    for d in desktop::data_dirs() {
        v.push(d.join("wallpapers"));
        v.push(d.join("backgrounds"));
    }
    v.push(pics);
    v
}

fn is_image(p: &Path) -> bool {
    let e = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    ["png", "jpg", "jpeg", "webp", "xpm", "gif"].contains(&e.as_str())
}

/// Does the text contain every word?
pub fn matches(name: &str, query: &str) -> bool {
    let n = name.to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| n.contains(w))
}

/// Folders and pictures in a folder. With a query all hits below it, until `stop` says that nobody waits any more.
fn folder(d: &Path, query: &str, stop: &dyn Fn() -> bool) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut dirs, mut pics, mut todo) = (vec![], vec![], std::collections::VecDeque::from([(d.to_path_buf(), 0)]));
    let all = query.trim().is_empty();
    while let Some((d, depth)) = todo.pop_front() {
        if stop() || pics.len() >= 2000 {
            break;
        }
        let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut e: Vec<PathBuf> = std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| !name(p).starts_with('.')).collect();
        e.sort_by_key(|p| name(p).to_lowercase());
        for p in e {
            let hit = all || matches(&name(&p), query);
            if p.is_dir() {
                if hit {
                    dirs.push(p.clone());
                }
                // Links could lead in circles.
                if !all && depth < 12 && !p.is_symlink() {
                    todo.push_back((p, depth + 1));
                }
            } else if hit && is_image(&p) {
                pics.push(p);
            }
        }
    }
    dirs.truncate(200);
    (dirs, pics)
}

pub fn scan(dirs: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(d: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        if out.len() >= 2000 {
            return;
        }
        // KDE packages carry one picture in many sizes; the largest is enough.
        let pack = d.join("contents/images");
        if pack.is_dir() {
            let width = |p: &PathBuf| p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.split('x').next()?.parse::<u32>().ok()).unwrap_or(0);
            out.extend(std::fs::read_dir(pack).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_image(p)).max_by_key(width));
            return;
        }
        let mut e: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
        e.sort();
        out.extend(e.iter().filter(|p| p.is_file() && is_image(p)).cloned());
        if depth > 0 {
            for s in e.iter().filter(|p| p.is_dir() && !p.is_symlink()) {
                walk(s, depth - 1, out);
            }
        }
    }
    let mut out = vec![];
    let pics = pictures();
    for d in dirs {
        // The whole photo collection does not belong into the list.
        walk(d, if *d == pics { 0 } else { 3 }, &mut out);
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())));
    out
}

pub fn extra_dirs(pl: &Pl) -> Vec<PathBuf> {
    pl.get("WallpaperPath").and_then(Pl::arr).into_iter().flatten().filter_map(Pl::str).map(expand).collect()
}

/// Property list texture for a picture. The colour fills what the picture leaves free.
pub fn texture(file: &Path, mode: usize) -> Pl {
    Pl::Arr(vec![Pl::s(MODES[mode].2), Pl::s(file.to_string_lossy()), Pl::s("black")])
}

/// Mode and file of a background, if it is a picture.
pub fn describe(p: &Pl) -> Option<(usize, String)> {
    let a = p.arr()?;
    let m = MODES.iter().position(|m| Some(m.2) == a.first().and_then(Pl::str))?;
    Some((m, a.get(1)?.str()?.to_string()))
}

/// The picture after this one, or any other one. None if there is no other.
fn follow(all: &[PathBuf], now: &str, random: bool, seed: usize) -> Option<PathBuf> {
    let at = all.iter().position(|p| p.to_str() == Some(now));
    let other: Vec<&PathBuf> = all.iter().filter(|p| p.to_str() != Some(now)).collect();
    if other.is_empty() {
        return None;
    }
    let i = if random { seed % other.len() } else { at.unwrap_or(0) % other.len() };
    Some(other[i].clone())
}

impl State {
    /// Once per second: another wallpaper when its time has come. The chooser sets how often and from which folder.
    pub fn turn_wallpaper(&mut self) {
        let min = self.cfg.st("WallpaperInterval").parse::<f64>().unwrap_or(0.0);
        if min <= 0.0 || self.greeter.is_some() {
            self.wall_turned = Instant::now();
        } else if self.wall_turned.elapsed().as_secs_f64() >= min * 60.0 && !self.playing() {
            self.wall_turned = Instant::now();
            self.next_wallpaper();
        }
    }

    /// Searching the folder happens in a thread, it may lie on a slow disk.
    pub fn next_wallpaper(&self) {
        let dir = self.cfg.st("WallpaperFolder").to_string();
        let (tx, extra, random) = (self.loader.sender(), extra_dirs(&self.cfg.pl), self.cfg.flag("WallpaperRandom"));
        let now = self.cfg.pl.get("WorkspaceBack").and_then(describe).map(|d| d.1).unwrap_or_default();
        std::thread::spawn(move || {
            let all = scan(&if dir.is_empty() { dirs(extra) } else { vec![expand(&dir)] });
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_micros() as usize);
            if let Some(p) = follow(&all, &now, random, seed) {
                let _ = tx.send(Msg::Do(Box::new(move |s| {
                    let mode = s.cfg.pl.get("WorkspaceBack").and_then(describe).map_or(0, |d| d.0);
                    // Workspaces with a picture of their own keep it.
                    s.apply(&Pl::Dict(vec![("WorkspaceBack".into(), texture(&p, mode))]));
                })));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_of_pictures() {
        let v: Vec<PathBuf> = ["a", "b", "c"].iter().map(PathBuf::from).collect();
        let walk: Vec<PathBuf> = ["a", "b", "c", "gone"].iter().map(|n| follow(&v, n, false, 0).unwrap()).collect();
        assert_eq!(walk, ["b", "c", "a", "a"].map(PathBuf::from));
        assert!((0..9).all(|s| follow(&v, "b", true, s).unwrap() != v[1]));
        assert_eq!(follow(&v[..1], "a", true, 3), None);
    }
    #[test]
    fn scan_finds_shipped_and_packages() {
        let d = std::env::temp_dir().join(format!("wm-scan-{}", std::process::id()));
        let pack = d.join("Next/contents/images");
        std::fs::create_dir_all(&pack).unwrap();
        for n in ["1920x1080.png", "3840x2160.png"] {
            std::fs::write(pack.join(n), "").unwrap();
        }
        std::fs::write(d.join("a.jpg"), "").unwrap();
        std::fs::write(d.join("b.txt"), "").unwrap();
        let l = scan(&[d.clone(), d.clone()]);
        assert_eq!(folder(&d, "", &|| false), (vec![d.join("Next")], vec![d.join("a.jpg")]));
        assert_eq!(folder(&d, "3840 PNG", &|| false), (vec![], vec![pack.join("3840x2160.png")]));
        assert_eq!(folder(&d, "3840", &|| true), (vec![], vec![]));
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(l, vec![d.join("a.jpg"), pack.join("3840x2160.png")]);
        assert_eq!(describe(&texture(Path::new("/x y.png"), 1)), Some((1, "/x y.png".into())));
    }
}
