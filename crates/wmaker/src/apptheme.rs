//! Dark or light programs. There is no single switch for that, so every toolkit gets told in its own way:
//! GTK 4, browsers, Electron and Flatpak read `color-scheme` (directly or through the portal), GTK 3 its
//! settings.ini, KDE and Qt programs the colours in kdeglobals.
use crate::state::State;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub fn config() -> Option<PathBuf> {
    let x = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    x.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))
}

/// Defaults for this session only, below what the user has set for KDE programs. Plasma does the same with its
/// global themes, therefore those colours are missing outside of Plasma.
fn own_dir() -> Option<PathBuf> {
    Some(config()?.join("wmaker-alya/defaults"))
}

/// Call before any thread starts.
pub fn set_env() {
    let Some(d) = own_dir().and_then(|d| d.into_os_string().into_string().ok()).filter(|d| !d.contains(':')) else { return };
    let old = std::env::var("XDG_CONFIG_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or("/etc/xdg".into());
    if !old.split(':').any(|o| o == d) {
        std::env::set_var("XDG_CONFIG_DIRS", format!("{d}:{old}"));
    }
}

/// Value of a key in an ini file
pub fn ini<'a>(text: &'a str, group: &str, key: &str) -> Option<&'a str> {
    let mut here = false;
    text.lines().map(str::trim).find_map(|l| {
        if l.starts_with('[') {
            here = l == group;
            return None;
        }
        let (k, v) = l.split_once('=')?;
        (here && k.trim() == key).then(|| v.trim())
    })
}

/// Sets a key and leaves everything else as it is.
pub fn ini_set(text: &str, group: &str, key: &str, value: &str) -> String {
    let (mut out, mut here, mut done) = (vec![], false, false);
    for l in text.lines() {
        if l.trim().starts_with('[') {
            here = l.trim() == group;
            out.push(l.to_string());
            if here && !done {
                out.push(format!("{key}={value}"));
                done = true;
            }
        } else if !(here && l.split_once('=').is_some_and(|(k, _)| k.trim() == key)) {
            out.push(l.to_string());
        }
    }
    if !done {
        out.extend([group.to_string(), format!("{key}={value}")]);
    }
    out.join("\n") + "\n"
}

/// Are the windows of this colour scheme dark?
fn is_dark(text: &str) -> Option<bool> {
    let c = ini(text, "[Colors:Window]", "BackgroundNormal")?;
    let v: Vec<u32> = if let Some(h) = c.strip_prefix('#') {
        let n = u32::from_str_radix(h, 16).ok()?;
        vec![n >> 16 & 255, n >> 8 & 255, n & 255]
    } else {
        c.split(',').filter_map(|p| p.trim().parse().ok()).collect()
    };
    Some(v.get(..3)?.iter().sum::<u32>() < 3 * 128)
}

/// Puts the colours of a scheme into a kdeglobals file.
fn with_scheme(text: &str, scheme: &str, name: &str) -> String {
    let color = |l: &str| ["[Colors:", "[ColorEffects:", "[WM]"].iter().any(|p| l.starts_with(p));
    let pick = |text: &str, want: bool| {
        let mut on = !want;
        let keep: Vec<&str> = text
            .lines()
            .filter(|l| {
                if l.trim().starts_with('[') {
                    on = color(l.trim()) == want
                }
                on
            })
            .collect();
        keep.join("\n")
    };
    ini_set(&format!("{}\n\n{}", pick(text, false).trim_end(), pick(scheme, true)), "[General]", "ColorScheme", name)
}

/// The dark or light sibling of the scheme in use, else Breeze.
fn scheme(now: &str, dark: bool) -> Option<(String, String)> {
    let want = if dark { "Dark" } else { "Light" };
    let base = now.trim_end_matches("Dark").trim_end_matches("Light");
    let mut names = vec![format!("Breeze{want}")];
    if !base.is_empty() {
        names.insert(0, format!("{base}{want}"));
    }
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"));
    let dirs: Vec<PathBuf> = home.into_iter().chain(["/usr/local/share".into(), "/usr/share".into()]).collect();
    names.into_iter().find_map(|n| {
        let t = dirs.iter().find_map(|d| std::fs::read_to_string(d.join(format!("color-schemes/{n}.colors"))).ok())?;
        (is_dark(&t) == Some(dark)).then_some((n, t))
    })
}

/// Writes through links, as in collections of dotfiles, and never leaves half a file.
pub fn write(p: &Path, text: &str) {
    if std::fs::read_to_string(p).is_ok_and(|o| o == text) {
        return;
    }
    let p = std::fs::canonicalize(p).unwrap_or(p.to_path_buf());
    let tmp = p.with_extension("wmaker-neu");
    let r = p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&tmp, text)).and_then(|_| std::fs::rename(&tmp, &p));
    if let Err(e) = r {
        let _ = std::fs::remove_file(&tmp);
        eprintln!("wmaker: {}: {e}", p.display());
    }
}

/// The text of a file; None if it is there but cannot be read, so that nobody overwrites it.
pub fn read(p: &Path) -> Option<String> {
    match std::fs::read_to_string(p) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        Err(_) => None,
    }
}

pub fn run(a: &[&str]) -> String {
    let o = Command::new(a[0]).args(&a[1..]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    o.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn apply(dark: Option<bool>) {
    let (Some(conf), Some(own)) = (config(), own_dir()) else { return };
    let own = own.join("kdeglobals");
    let Some(dark) = dark else {
        let _ = std::fs::remove_file(own);
        return;
    };
    let gnome = "org.gnome.desktop.interface";
    run(&["gsettings", "set", gnome, "color-scheme", if dark { "prefer-dark" } else { "prefer-light" }]);
    // A theme that only exists in dark would win over the wish for light.
    let theme = run(&["gsettings", "get", gnome, "gtk-theme"]);
    let theme = theme.trim_matches('\'');
    if let Some(t) = theme.strip_suffix("-dark").or(theme.strip_suffix("-Dark")).filter(|_| !dark) {
        run(&["gsettings", "set", gnome, "gtk-theme", t]);
    }
    for v in ["gtk-3.0", "gtk-4.0"] {
        let p = conf.join(v).join("settings.ini");
        let Some(mut t) = read(&p) else { continue };
        let key = "gtk-application-prefer-dark-theme";
        // libadwaita complains about this key, so it is only corrected there, not added.
        if v == "gtk-4.0" && ini(&t, "[Settings]", key).is_none() {
            continue;
        }
        if let Some(n) = ini(&t, "[Settings]", "gtk-theme-name").and_then(|n| n.strip_suffix("-dark").or(n.strip_suffix("-Dark"))).filter(|_| !dark).map(str::to_string) {
            t = ini_set(&t, "[Settings]", "gtk-theme-name", &n);
        }
        if ini(&t, "[Settings]", key).map(|v| v == "true" || v == "1") != Some(dark) {
            t = ini_set(&t, "[Settings]", key, if dark { "true" } else { "false" });
        }
        write(&p, &t);
    }
    let user = conf.join("kdeglobals");
    let Some(text) = read(&user) else { return };
    if let Some((name, s)) = scheme(ini(&text, "[General]", "ColorScheme").unwrap_or(""), dark) {
        write(&own, &with_scheme("", &s, &name));
        // Colours the user's own file names win over ours.
        if is_dark(&text).is_some_and(|d| d != dark) {
            write(&user, &with_scheme(&text, &s, &name));
        }
        run(&["dbus-send", "--session", "--type=signal", "/KGlobalSettings", "org.kde.KGlobalSettings.notifyChange", "int32:0", "int32:0"]);
    }
}

impl State {
    /// Passes the wish on when it changes, and when a session of our own starts. An instance inside another
    /// desktop leaves that desktop alone until somebody really changes the setting.
    pub fn app_theme(&mut self) {
        let now = self.cfg.st("AppTheme").to_ascii_lowercase();
        if self.greeter.is_some() || self.app_theme.as_ref() == Some(&now) {
            return;
        }
        let first = self.app_theme.replace(now.clone()).is_none();
        if first && (now.is_empty() || !self.is_drm()) {
            return;
        }
        static ONE: Mutex<()> = Mutex::new(());
        std::thread::spawn(move || {
            let _one = ONE.lock();
            apply(match now.as_str() {
                "dark" => Some(true),
                "light" => Some(false),
                _ => None,
            });
        });
    }
}

#[test]
fn files() {
    let t = "[A]\nx=1\n\n[Settings]\ngtk-x=true\nfont=Sans\n";
    assert_eq!(ini_set(t, "[Settings]", "gtk-x", "false"), "[A]\nx=1\n\n[Settings]\ngtk-x=false\nfont=Sans\n");
    assert_eq!(ini_set("", "[B]", "k", "v"), "[B]\nk=v\n");
    let s = "[Colors:Window]\nBackgroundNormal=32,35,38\n\n[General]\nName=N\n\n[WM]\na=b\n";
    let u = "[General]\nfont=F\n\n[Colors:Window]\nBackgroundNormal=#ffffff\nq=1\n\n[Icons]\nTheme=t\n";
    let r = with_scheme(u, s, "BreezeDark");
    assert_eq!((is_dark(u), is_dark(&r), is_dark("")), (Some(false), Some(true), None));
    assert_eq!(
        (ini(&r, "[General]", "font"), ini(&r, "[General]", "ColorScheme"), ini(&r, "[Icons]", "Theme"), ini(&r, "[WM]", "a")),
        (Some("F"), Some("BreezeDark"), Some("t"), Some("b"))
    );
    assert!(!r.contains("q=1") && !r.contains("Name=N"));
}
