//! Who can log in, into what, and what the login screen remembers.
use std::collections::HashSet;
use std::ffi::{c_char, CStr};
use std::path::{Path, PathBuf};
use wmcommon::{prefs, Pl};

/// Directory with the state of the login screen and the look of each user.
pub fn base() -> PathBuf {
    std::env::var_os("ALYA_GREETD_DIR").map_or_else(|| "/var/lib/alya-wmaker-greetd".into(), PathBuf::from)
}
pub fn look(user: &str) -> Option<PathBuf> {
    // A typed name must not lead anywhere else.
    let ok = !user.is_empty() && !user.starts_with('.') && !user.contains('/');
    Some(base().join("looks").join(user)).filter(|p| ok && p.join("Defaults/WindowMaker").is_file())
}

#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub name: String,
    pub full: String,
}

/// People with an account, without those of services.
pub fn users() -> Vec<User> {
    let defs = std::fs::read_to_string("/etc/login.defs").unwrap_or_default();
    let limit = |k: &str, d: u32| defs.lines().find_map(|l| l.trim().strip_prefix(k)?.trim().parse().ok()).unwrap_or(d);
    let (lo, hi) = (limit("UID_MIN ", 1000), limit("UID_MAX ", 60000));
    let mut v: Vec<User> = vec![];
    // SAFETY: called from the main thread only; every entry is copied before the next call.
    unsafe {
        let s = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
        libc::setpwent();
        while let Some(p) = libc::getpwent().as_ref() {
            let (name, shell) = (s(p.pw_name), s(p.pw_shell));
            let no_login = ["nologin", "false", "sync", "shutdown", "halt"].iter().any(|n| shell.rsplit('/').next() == Some(n));
            if (lo..=hi).contains(&p.pw_uid) && !no_login && v.iter().all(|u| u.name != name) {
                let full = s(p.pw_gecos).split(',').next().unwrap_or("").trim().to_string();
                v.push(User { full: if full.is_empty() { name.clone() } else { full }, name });
            }
        }
        libc::endpwent();
    }
    v.sort_by_key(|u| u.full.to_lowercase());
    v
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub cmd: Vec<String>,
    pub env: Vec<String>,
}

fn session(path: &Path, text: &str, x11: bool, lang: &str) -> Option<Session> {
    let sec = text.split("\n[").find(|s| s.trim_start_matches('[').starts_with("Desktop Entry]"))?;
    let get = |k: &str| sec.lines().find_map(|l| l.strip_prefix(k)?.trim_start().strip_prefix('=')).map(str::trim).filter(|v| !v.is_empty());
    let yes = |k: &str| get(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    if yes("Hidden") || yes("NoDisplay") {
        return None;
    }
    if let Some(t) = get("TryExec") {
        let p = std::env::var_os("PATH").unwrap_or_default();
        if !Path::new(t).is_file() && !std::env::split_paths(&p).any(|d| d.join(t).is_file()) {
            return None;
        }
    }
    // greetd puts the words together again and gives them to a shell, so quotes stay as they are.
    let mut cmd: Vec<String> = get("Exec")?.split_whitespace().filter(|w| !(w.len() == 2 && w.starts_with('%'))).map(String::from).collect();
    if x11 {
        // startx knows its program only by the full path, which env finds; the server needs our console.
        cmd.splice(0..0, ["startx", "/usr/bin/env"].map(String::from));
        cmd.extend(["--", "-keeptty", "vt${XDG_VTNR:-1}"].map(String::from));
    }
    let names: Vec<&str> = get("DesktopNames").unwrap_or("").split(';').map(str::trim).filter(|n| !n.is_empty()).collect();
    let id = path.file_stem()?.to_str()?.to_string();
    let mut env = vec![format!("XDG_SESSION_TYPE={}", if x11 { "x11" } else { "wayland" }), format!("DESKTOP_SESSION={id}")];
    if let Some(n) = names.first() {
        env.push(format!("XDG_CURRENT_DESKTOP={}", names.join(":")));
        env.push(format!("XDG_SESSION_DESKTOP={n}"));
    }
    let name = get(&format!("Name[{lang}]")).or_else(|| get("Name"))?;
    Some(Session { id, name: if x11 && !name.contains("X11") { format!("{name} (X11)") } else { name.into() }, cmd, env })
}

pub fn sessions() -> Vec<Session> {
    let mut dirs: Vec<PathBuf> = std::env::var("ALYA_SESSION_DIRS").map(|d| d.split(':').map(PathBuf::from).collect()).unwrap_or_default();
    if dirs.is_empty() {
        dirs = ["/usr/local/share", "/usr/share", "/run/current-system/sw/share"].map(PathBuf::from).into();
        dirs.extend(std::env::var("XDG_DATA_DIRS").unwrap_or_default().split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    }
    let (mut v, mut seen) = (vec![], HashSet::new());
    let lang = wmcommon::desktop::lang();
    for (sub, x11) in [("wayland-sessions", false), ("xsessions", true)] {
        for d in &dirs {
            for f in std::fs::read_dir(d.join(sub)).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "desktop")) {
                if !seen.insert((x11, f.file_name().map(|n| n.to_os_string()))) {
                    continue;
                }
                v.extend(std::fs::read_to_string(&f).ok().and_then(|t| session(&f, &t, x11, &lang)));
            }
        }
    }
    v.sort_by_key(|s| s.name.to_lowercase());
    v
}

/// The last user, and the last session of everyone.
pub struct Memory(Pl);

impl Memory {
    fn file() -> PathBuf {
        base().join("state/last")
    }
    pub fn load() -> Memory {
        Memory(prefs::read_user(&Memory::file()).unwrap_or(Pl::Dict(vec![])))
    }
    pub fn user(&self) -> Option<&str> {
        self.0.get("User").and_then(Pl::str)
    }
    pub fn session(&self, user: &str) -> Option<&str> {
        self.0.get("Sessions")?.get(user)?.str()
    }
    pub fn save(&mut self, user: &str, session: &str) {
        let mut s = self.0.get("Sessions").cloned().filter(|s| matches!(s, Pl::Dict(_))).unwrap_or(Pl::Dict(vec![]));
        s.set(user, Pl::s(session));
        self.0.set("User", Pl::s(user));
        self.0.set("Sessions", s);
        // The start script reads the plain file: it picks the settings before this program runs.
        let r = prefs::write_atomic(&Memory::file(), &self.0.write()).and_then(|_| prefs::write_atomic(&base().join("state/user"), user));
        if let Err(e) = r {
            eprintln!("alya-wmaker-greetd: {e}");
        }
    }
}

#[test]
fn desktop_files() {
    let t =
        "# x\n[Desktop Entry]\nName=Plasma\nName[de]=Plasma de\nExec=/usr/lib/dbus-run /usr/bin/startplasma %U\nDesktopNames=KDE;X-Foo;\n[Desktop Action a]\nExec=bad\n";
    let s = session(Path::new("/x/plasma.desktop"), t, false, "de").unwrap();
    assert_eq!((s.id.as_str(), s.name.as_str(), s.cmd.join(" ").as_str()), ("plasma", "Plasma de", "/usr/lib/dbus-run /usr/bin/startplasma"));
    assert!(s.env.contains(&"XDG_CURRENT_DESKTOP=KDE:X-Foo".into()) && s.env.contains(&"XDG_SESSION_DESKTOP=KDE".into()));
    let s = session(Path::new("/x/i3.desktop"), "[Desktop Entry]\nName=i3\nExec=i3\n", true, "de").unwrap();
    assert_eq!((s.name.as_str(), s.cmd.join(" ").as_str()), ("i3 (X11)", "startx /usr/bin/env i3 -- -keeptty vt${XDG_VTNR:-1}"));
    assert_eq!(session(Path::new("/x/a.desktop"), "[Desktop Entry]\nName=a\nExec=a\nHidden=true\n", false, "de"), None);
}

#[test]
fn looks() {
    assert_eq!((look("../../etc"), look(""), look("..")), (None, None, None));
}
