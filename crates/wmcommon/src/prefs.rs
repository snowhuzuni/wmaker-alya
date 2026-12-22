//! Where Window Maker keeps its settings and data, shared by the compositor, WPrefs and the dockapps.
use crate::{desktop::home, image::color, text::Font, texture::Texture, Image, Pl};
use std::path::{Path, PathBuf};

pub const DEFAULTS: &str = include_str!("../../../assets/WindowMaker.default");

thread_local!(static OTHER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Within `f`, `tr` picks the texts of the language that is not in use. For searching in both.
pub fn in_other_language<T>(f: impl FnOnce() -> T) -> T {
    OTHER.with(|o| o.set(true));
    let r = f();
    OTHER.with(|o| o.set(false));
    r
}

/// Picks the German or the English text.
pub fn tr(de: &'static str, en: &'static str) -> &'static str {
    static DE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *DE.get_or_init(|| crate::desktop::lang() == "de") != OTHER.with(|o| o.get()) {
        de
    } else {
        en
    }
}

static ROOT: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// Uses the settings in another directory from now on. The login screen shows each user's own look.
pub fn set_root(p: PathBuf) {
    *ROOT.write().unwrap() = Some(p);
}

pub fn user_root() -> PathBuf {
    if let Some(p) = &*ROOT.read().unwrap() {
        return p.clone();
    }
    std::env::var_os("WMAKER_USER_ROOT").map(PathBuf::from).unwrap_or_else(|| home().join("GNUstep"))
}

/// Directories that hold Styles, Themes, Backgrounds, Pixmaps and Icons; the user's comes first.
pub fn data_roots() -> Vec<PathBuf> {
    let mut v = vec![user_root().join("Library/WindowMaker")];
    if let Some(d) = std::env::var_os("WMAKER_DATA") {
        v.push(d.into());
    }
    if let Some(p) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("share/wmaker-alya"))) {
        v.push(p);
    }
    v.push(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into());
    v.push("/usr/share/WindowMaker".into());
    v.retain(|p| p.is_dir());
    v.dedup();
    v
}

pub fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(r) => home().join(r),
        None => p.into(),
    }
}

/// Finds an image by name the way PixmapPath does; .tiff names fall back to the .xpm twin.
pub fn find_pixmap(name: &str) -> Option<PathBuf> {
    let p = expand(name);
    if p.is_absolute() && p.is_file() {
        return Some(p);
    }
    let name = p.file_name()?.to_str()?.to_string();
    let alt = name.strip_suffix(".tiff").map(|s| format!("{s}.xpm"));
    for r in data_roots() {
        for d in ["Pixmaps", "Backgrounds", "Icons", "CachedPixmaps"] {
            for n in [Some(&name), alt.as_ref()].into_iter().flatten() {
                let f = r.join(d).join(n);
                if f.is_file() {
                    return Some(f);
                }
            }
        }
        for t in std::fs::read_dir(r.join("Themes")).into_iter().flatten().flatten() {
            let f = t.path().join(&name);
            if f.is_file() {
                return Some(f);
            }
        }
    }
    None
}

pub fn load_pixmap(name: &str) -> Option<Image> {
    Image::load(&find_pixmap(name)?, 64)
}

pub fn read_user(path: &Path) -> Option<Pl> {
    match std::fs::read_to_string(path) {
        Ok(s) => match Pl::parse(&s) {
            Ok(p @ Pl::Dict(_)) => Some(p),
            Ok(_) => {
                eprintln!("wmaker: {}: not a dictionary", path.display());
                None
            }
            Err(e) => {
                eprintln!("wmaker: {}: {e}", path.display());
                None
            }
        },
        Err(_) => Some(Pl::Dict(vec![])),
    }
}

pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let e = |e: std::io::Error| format!("{}: {e}", path.display());
    // Follow a symlinked config instead of replacing the link.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("/"))).map_err(e)?;
    let tmp = path.with_extension("new");
    std::fs::write(&tmp, text).map_err(e)?;
    std::fs::rename(&tmp, &path).map_err(e)
}

/// The user's settings on top of the shipped defaults.
#[derive(Clone)]
pub struct Prefs {
    pub base: Pl,
    pub pl: Pl,
}

impl Prefs {
    pub fn new(user: &Pl) -> Prefs {
        let base = Pl::parse(DEFAULTS).expect("shipped defaults");
        let mut pl = base.clone();
        pl.merge(user);
        Prefs { base, pl }
    }
    pub fn path() -> PathBuf {
        user_root().join("Defaults/WindowMaker")
    }
    pub fn load() -> Prefs {
        Prefs::new(&read_user(&Prefs::path()).unwrap_or(Pl::Dict(vec![])))
    }
    pub fn raw(&self, k: &str) -> Option<&Pl> {
        self.pl.get(k).or_else(|| self.base.get(k))
    }
    pub fn st(&self, k: &str) -> &str {
        self.raw(k).and_then(Pl::str).unwrap_or("")
    }
    pub fn flag(&self, k: &str) -> bool {
        yes(self.st(k))
    }
    pub fn num(&self, k: &str, default: i32) -> i32 {
        self.st(k).trim().parse().unwrap_or(default)
    }
    pub fn color(&self, k: &str) -> u32 {
        color(self.st(k)).or_else(|| self.base.get(k)?.str().and_then(color)).unwrap_or(0xff000000)
    }
    pub fn texture(&self, k: &str) -> Texture {
        self.raw(k).and_then(Texture::parse).or_else(|| Texture::parse(self.base.get(k)?)).unwrap_or(Texture::Solid(0xffaaaaaa))
    }
    pub fn font(&self, k: &str) -> Font {
        Font::parse(self.st(k))
    }
    /// The font of dialogs, the screen lock and the login screen. Their layout is fixed, so the size is limited.
    pub fn dialog_font(&self, bold: bool) -> Font {
        let (fam, px, b, i) = crate::text::font_parts(self.st("DialogFont"));
        Font::parse(&crate::text::font_spec(&fam, px.clamp(9, 15), b || bold, i))
    }
    /// The same family in another size, for headings.
    pub fn heading_font(&self, px: i32) -> Font {
        Font::parse(&crate::text::font_spec(&crate::text::font_parts(self.st("DialogFont")).0, px, true, false))
    }
}

/// Where Window Maker leaves this user's look for the login screen; created by alya-wmaker-greetd-setup.
pub fn greeter_dir() -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let base = std::env::var_os("ALYA_GREETD_DIR").map_or_else(|| PathBuf::from("/var/lib/alya-wmaker-greetd"), PathBuf::from);
    // SAFETY: plain system calls; the name is copied before anything else can use the buffer.
    let (uid, name) = unsafe {
        let uid = libc::getuid();
        let p = libc::getpwuid(uid);
        if p.is_null() {
            return None;
        }
        (uid, std::ffi::CStr::from_ptr((*p).pw_name).to_str().ok()?.to_string())
    };
    let d = base.join("looks").join(name);
    let m = std::fs::symlink_metadata(&d).ok()?;
    (m.is_dir() && m.uid() == uid).then_some(d)
}

pub fn yes(s: &str) -> bool {
    matches!(s.to_ascii_lowercase().as_str(), "yes" | "y" | "t" | "true" | "1")
}
