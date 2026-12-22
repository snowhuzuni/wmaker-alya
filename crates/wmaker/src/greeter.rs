//! Keeps the login screen (alya-wmaker-greetd) in this user's look.
//!
//! Its setup creates one directory per user, owned by that user. Window Maker copies the few settings and
//! pictures the login screen needs there whenever they change, so neither root nor a password is involved.
use crate::state::State;
use std::collections::BTreeSet;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use wmcommon::prefs::{find_pixmap, greeter_dir, write_atomic};
use wmcommon::Pl;

/// Switch in the preferences and the settings behind it
const PARTS: [(&str, &[&str]); 4] = [
    ("GreeterScreens", &["Screens"]),
    (
        "GreeterColors",
        &[
            "IconBack",
            "FTitleBack",
            "FTitleColor",
            "UTitleBack",
            "UTitleColor",
            "MenuTitleBack",
            "MenuTitleColor",
            "MenuTextBack",
            "MenuTextColor",
            "MenuDisabledColor",
            "HighlightColor",
            "HighlightTextColor",
        ],
    ),
    ("GreeterFonts", &FONTS),
    (
        "GreeterInput",
        &["KeyboardVariant", "KeyboardOptions", "KeyRepeatDelay", "KeyRepeatRate", "PointerSpeed", "PointerFlat", "NaturalScroll", "TapToClick", "LeftHanded"],
    ),
];
const FONTS: [&str; 4] = ["WindowTitleFont", "MenuTitleFont", "MenuTextFont", "DialogFont"];

struct Look {
    text: String,
    pictures: Vec<PathBuf>,
    /// families; their files are needed when they are installed only for this user
    fonts: Vec<String>,
    cursor: Option<(String, u32)>,
    face: bool,
}

/// Replaces paths of pictures by plain names and collects the files.
fn pictures(p: &mut Pl, files: &mut Vec<PathBuf>) {
    let Pl::Arr(a) = p else { return };
    let kind = a.first().and_then(Pl::str).unwrap_or("").to_ascii_lowercase();
    if !(kind.ends_with("pixmap") || kind.starts_with('t') && kind.ends_with("gradient")) {
        return;
    }
    if let Some(Pl::Str(n)) = a.get_mut(1) {
        if let Some(f) = find_pixmap(n) {
            if let Some(b) = f.file_name().and_then(|b| b.to_str()) {
                *n = b.to_string();
                files.push(f);
            }
        }
    }
}

fn open_to_all(p: &Path, mode: u32) -> std::io::Result<()> {
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
}

/// Copies a file unless the copy is already up to date.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let a = std::fs::metadata(from)?;
    if std::fs::metadata(to).is_ok_and(|b| b.len() == a.len() && b.mtime() >= a.mtime()) {
        return Ok(());
    }
    if a.len() > 100 << 20 {
        return Err(std::io::Error::other("too large"));
    }
    let tmp = to.with_extension("new");
    std::fs::copy(from, &tmp)?;
    open_to_all(&tmp, 0o644)?;
    std::fs::rename(tmp, to)
}

/// Copies files into a directory and removes what is left there from before.
fn fill(dir: &Path, files: &[PathBuf]) -> Result<(), String> {
    let mut keep = BTreeSet::new();
    std::fs::create_dir_all(dir).and_then(|_| open_to_all(dir, 0o755)).map_err(|e| e.to_string())?;
    for f in files {
        let n = f.file_name().unwrap_or_default().to_os_string();
        copy(f, &dir.join(&n)).map_err(|e| format!("{}: {e}", f.display()))?;
        keep.insert(n);
    }
    for old in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().filter(|f| !keep.contains(&f.file_name())) {
        let _ = std::fs::remove_file(old.path());
    }
    Ok(())
}

/// Files below the home directory with the usual weights of these families.
fn font_files(families: &[String]) -> Vec<PathBuf> {
    let home = wmcommon::desktop::home();
    let Ok(o) = std::process::Command::new("fc-list").args(["--format", "%{file}\t%{family}\t%{weight}\t%{width}\n"]).output() else { return vec![] };
    let mut v = vec![];
    for l in String::from_utf8_lossy(&o.stdout).lines() {
        let c: Vec<&str> = l.split('\t').collect();
        let [file, fam, weight, width] = c[..] else { continue };
        let usual = weight.contains('[') || matches!(weight, "80" | "200") && matches!(width, "100" | "");
        if usual && Path::new(file).starts_with(&home) && fam.split(',').any(|f| families.iter().any(|x| x.eq_ignore_ascii_case(f.trim()))) {
            v.push(PathBuf::from(file));
        }
    }
    v.sort();
    v.dedup();
    v.truncate(24);
    v
}

/// The pointer theme and those it builds on, as far as they are installed only for this user.
fn copy_cursors(name: &str, to: &Path) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let home = wmcommon::desktop::home();
    let (mut todo, mut done) = (vec![name.to_string()], BTreeSet::new());
    std::fs::create_dir_all(to).and_then(|_| open_to_all(to, 0o755)).map_err(e)?;
    while let Some(n) = todo.pop().filter(|_| done.len() < 8) {
        if n.is_empty() || n.contains('/') || n.starts_with('.') || done.contains(&n) {
            continue;
        }
        let Some(src) = [".local/share/icons", ".icons"].iter().map(|d| home.join(d).join(&n)).find(|d| d.is_dir()) else { continue };
        let dst = to.join(&n);
        std::fs::create_dir_all(dst.join("cursors")).map_err(e)?;
        open_to_all(&dst, 0o755).and_then(|_| open_to_all(&dst.join("cursors"), 0o755)).map_err(e)?;
        if let Ok(t) = std::fs::read_to_string(src.join("index.theme")) {
            todo.extend(
                t.lines()
                    .filter_map(|l| l.trim().strip_prefix("Inherits")?.trim_start().strip_prefix('='))
                    .flat_map(|l| l.split([',', ';']))
                    .map(|n| n.trim().trim_matches('"').to_string()),
            );
            copy(&src.join("index.theme"), &dst.join("index.theme")).map_err(e)?;
        }
        for f in std::fs::read_dir(src.join("cursors")).into_iter().flatten().flatten() {
            let at = dst.join("cursors").join(f.file_name());
            match std::fs::read_link(f.path()) {
                // Most names are links to a few pictures.
                Ok(l) if l.components().count() == 1 => {
                    let _ = std::fs::remove_file(&at);
                    std::os::unix::fs::symlink(l, &at).map_err(e)?;
                }
                _ if f.path().is_file() => copy(&f.path(), &at).map_err(e)?,
                _ => {}
            }
        }
        done.insert(n);
    }
    for old in std::fs::read_dir(to).map_err(e)?.flatten().filter(|f| !f.file_name().to_str().is_some_and(|n| done.contains(n))) {
        let _ = std::fs::remove_dir_all(old.path());
    }
    Ok(())
}

fn store(d: &Path, l: &Look) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(d.join("Library/WindowMaker")).and_then(|_| std::fs::create_dir_all(d.join("Defaults"))).map_err(e)?;
    for p in [d.to_path_buf(), d.join("Defaults"), d.join("Library"), d.join("Library/WindowMaker")] {
        open_to_all(&p, 0o755).map_err(e)?;
    }
    fill(&d.join("Library/WindowMaker/Pixmaps"), &l.pictures)?;
    fill(&d.join("fonts"), &font_files(&l.fonts))?;
    match &l.cursor {
        Some((n, size)) => {
            copy_cursors(n, &d.join("icons"))?;
            write_atomic(&d.join("cursor"), &format!("{size} {n}\n"))?;
            open_to_all(&d.join("cursor"), 0o644).map_err(e)?;
        }
        None => {
            let _ = std::fs::remove_file(d.join("cursor"));
            let _ = std::fs::remove_dir_all(d.join("icons"));
        }
    }
    let home = wmcommon::desktop::home();
    match [".face", ".face.icon"].iter().map(|n| home.join(n)).find(|p| l.face && p.is_file()) {
        Some(f) => copy(&f, &d.join("face")).map_err(e)?,
        None => drop(std::fs::remove_file(d.join("face"))),
    }
    let conf = d.join("Defaults/WindowMaker");
    write_atomic(&conf, &l.text)?;
    open_to_all(&conf, 0o644).map_err(e)
}

impl State {
    /// Once per second, but it does something only after a change.
    pub fn share_look(&mut self) {
        if !std::mem::take(&mut self.look_stale) || self.greeter.is_some() {
            return;
        }
        let Some(d) = greeter_dir() else { return };
        // Without the automatic way only the button in the preferences starts it, with a new number.
        let press = self.cfg.st("GreeterTransfer").to_string();
        if !self.cfg.flag("GreeterSync") {
            let last = wmcommon::prefs::read_user(&d.join("Defaults/WindowMaker"));
            if press.is_empty() || last.and_then(|l| Some(l.get("GreeterTransfer")?.str()? == press)).unwrap_or(false) {
                return;
            }
        }
        let (mut v, mut files) = (vec![("GreeterTransfer".to_string(), Pl::s(press))], vec![]);
        for k in PARTS.iter().filter(|p| self.cfg.flag(p.0)).flat_map(|p| p.1) {
            if let Some(p) = self.cfg.pl.get(k) {
                let mut p = p.clone();
                pictures(&mut p, &mut files);
                v.push((k.to_string(), p));
            }
        }
        let own = self.cfg.st("GreeterBack").trim();
        let mut back = if !own.is_empty() {
            Some(Pl::Arr(vec![Pl::s("spixmap"), Pl::s(own), Pl::s("black")]))
        } else {
            self.cfg.flag("GreeterWallpaper").then(|| self.cfg.background(0))
        };
        if let Some(mut b) = back.take() {
            pictures(&mut b, &mut files);
            v.push(("WorkspaceBack".into(), b));
        }
        // Without the right layout the password cannot be typed, so it always goes along.
        let l = self.cfg.st("KeyboardLayout");
        v.push(("KeyboardLayout".into(), Pl::s(if l.is_empty() { self.host_layout.as_str() } else { l })));
        let fonts = if self.cfg.flag("GreeterFonts") {
            FONTS.iter().flat_map(|k| wmcommon::text::font_parts(self.cfg.st(k)).0.split(',').map(|f| f.trim().to_string()).collect::<Vec<_>>()).collect()
        } else {
            vec![]
        };
        let cursor = self.cfg.flag("GreeterCursor").then(|| (self.themes.name.clone(), self.themes.size));
        let look = Look { text: Pl::Dict(v).write(), pictures: files, fonts, cursor, face: self.cfg.flag("GreeterFace") };
        let id = format!("{}{:?}{:?}{}", look.text, look.pictures, look.cursor, look.face);
        if id != self.look_shared {
            self.look_shared = id.clone();
            // Pictures can be large. One after the other, and only the latest look counts.
            static LATEST: Mutex<String> = Mutex::new(String::new());
            static STORING: Mutex<()> = Mutex::new(());
            *LATEST.lock().unwrap() = id.clone();
            std::thread::spawn(move || {
                let _one = STORING.lock();
                if *LATEST.lock().unwrap() != id {
                    return;
                }
                if let Err(e) = store(&d, &look) {
                    eprintln!("wmaker: look of the login screen: {}: {e}", d.display());
                }
            });
        }
    }
}
