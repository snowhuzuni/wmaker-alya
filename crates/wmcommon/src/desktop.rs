//! Desktop entries and icon theme lookup.
use crate::Image;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub wm_class: String,
    pub categories: Vec<String>,
    /// what kind of program it is and other words for it, also in the user's language
    pub keywords: String,
    pub terminal: bool,
    pub hidden: bool,
    /// asks for the faster one of two graphics chips
    pub fast_gpu: bool,
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

pub fn pictures() -> PathBuf {
    user_dir("PICTURES").unwrap_or_else(|| home().join("Pictures"))
}

pub fn user_dir(which: &str) -> Option<PathBuf> {
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"));
    std::fs::read_to_string(cfg.join("user-dirs.dirs")).ok().and_then(|s| {
        let v = s.lines().find_map(|l| l.trim().strip_prefix("XDG_")?.strip_prefix(which)?.strip_prefix("_DIR="))?.trim_matches('"').to_string();
        Some(PathBuf::from(v.replace("$HOME", &home().to_string_lossy())))
    })
}

/// Where pictures of the screen go unless another folder was chosen
pub fn default_shots() -> PathBuf {
    pictures().join(crate::tr("Bildschirmfotos", "Screenshots"))
}
/// The folder chosen in `wmshot`. While it is missing, such as on a drive that is not there, the usual one is taken.
pub fn shots() -> PathBuf {
    let f = crate::prefs::user_root().join("Defaults/WMShot");
    let p = if f.exists() { crate::prefs::read_user(&f) } else { None };
    p.as_ref().and_then(|p| p.get("Folder")?.str()).map(PathBuf::from).filter(|d| d.is_absolute() && d.is_dir()).unwrap_or_else(default_shots)
}

pub fn data_dirs() -> Vec<PathBuf> {
    let mut v = vec![std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| home().join(".local/share"))];
    let d = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    v.extend(d.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    // Flatpak programs, also where no login shell has set them up.
    for f in [home().join(".local/share/flatpak/exports/share"), "/var/lib/flatpak/exports/share".into()] {
        if f.is_dir() && !v.contains(&f) {
            v.push(f);
        }
    }
    v
}

/// Language code such as "de", from the usual locale variables.
pub fn lang() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.is_empty())
        .map(|v| v.chars().take_while(|c| c.is_ascii_alphabetic()).collect())
        .unwrap_or_default()
}

/// `Exec` without the field codes: they stand for files we never pass.
pub fn command(v: &str) -> String {
    v.split(' ').filter(|w| !(w.len() == 2 && w.starts_with('%') && *w != "%%")).collect::<Vec<_>>().join(" ").replace("%%", "%")
}

fn parse(id: String, src: &str, lang: &str) -> Option<Entry> {
    let mut e = Entry { id, ..Default::default() };
    let (mut main, mut app, mut local) = (false, false, None);
    let key = format!("Name[{lang}]");
    let more = ["GenericName".to_string(), "Keywords".into(), format!("GenericName[{lang}]"), format!("Keywords[{lang}]")];
    let mut dir = None;
    for l in src.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            main = l == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = l.split_once('=').filter(|_| main) else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "Type" => app = v == "Application",
            "Name" => e.name = v.into(),
            "Exec" => e.exec = command(v),
            "Icon" => e.icon = v.into(),
            "StartupWMClass" => e.wm_class = v.into(),
            "Categories" => e.categories = v.split(';').filter(|s| !s.is_empty()).map(Into::into).collect(),
            "Terminal" => e.terminal = v == "true",
            "PrefersNonDefaultGPU" | "X-KDE-RunOnDiscreteGpu" if v == "true" => e.fast_gpu = true,
            "NoDisplay" | "Hidden" if v == "true" => e.hidden = true,
            "TryExec" if !installed(v) => e.hidden = true,
            "Path" if !v.is_empty() => dir = Some(v.to_string()),
            k if more.iter().any(|m| m == k) => e.keywords += &format!("{} ", v.replace(';', " ")),
            k if k == key => local = Some(v.to_string()),
            _ => {}
        }
    }
    if let Some(n) = local {
        e.name = n;
    }
    if let Some(d) = dir.filter(|_| !e.exec.is_empty()) {
        e.exec = format!("cd '{}' && {}", d.replace('\'', "'\\''"), e.exec);
    }
    (app && !e.exec.is_empty()).then_some(e)
}

pub fn entries() -> Vec<Entry> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<Entry>, lang: &str) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for f in rd.flatten() {
            let (p, n) = (f.path(), f.file_name().to_string_lossy().into_owned());
            if p.is_dir() {
                walk(&p, &format!("{prefix}{n}-"), out, lang);
            } else if let Some(id) = n.strip_suffix(".desktop") {
                let id = format!("{prefix}{id}");
                if out.iter().all(|e| e.id != id) {
                    if let Some(e) = std::fs::read_to_string(&p).ok().and_then(|s| parse(id, &s, lang)) {
                        out.push(e);
                    }
                }
            }
        }
    }
    let (mut out, lang) = (vec![], lang());
    for d in data_dirs() {
        walk(&d.join("applications"), "", &mut out, &lang);
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

pub fn find_entry<'a>(list: &'a [Entry], app_id: &str) -> Option<&'a Entry> {
    let a = app_id.to_lowercase();
    if a.is_empty() {
        return None;
    }
    list.iter()
        .find(|e| e.id.to_lowercase() == a)
        .or_else(|| list.iter().find(|e| e.wm_class.to_lowercase() == a))
        .or_else(|| list.iter().find(|e| e.id.to_lowercase().rsplit('.').next() == Some(&a)))
}

/// Finds an icon by absolute path or theme name, preferring the size asked for.
pub fn find_icon(name: &str, size: i32, extra: Option<&Path>) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.exists());
    }
    let mut best: Option<(i32, PathBuf)> = None;
    let mut roots: Vec<PathBuf> = extra.map(Path::to_path_buf).into_iter().collect();
    roots.extend(data_dirs().iter().map(|d| d.join("icons")));
    for root in &roots {
        for theme in ["hicolor", "breeze", "Papirus", "Adwaita", "AdwaitaLegacy", "gnome"] {
            // Themes use <size>/<context> or <context>/<size>.
            for a in std::fs::read_dir(root.join(theme)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
                for b in std::fs::read_dir(&a).into_iter().flatten().flatten().map(|e| e.path()) {
                    for ext in ["png", "svg"] {
                        let f = b.join(format!("{name}.{ext}"));
                        if !f.is_file() {
                            continue;
                        }
                        let num = |p: &Path| p.file_name().and_then(|n| n.to_str()).and_then(|n| n.split(['x', '@']).next()?.parse::<i32>().ok());
                        let s = num(&a).or_else(|| num(&b)).unwrap_or(0);
                        let mut cost = if ext == "svg" {
                            2
                        } else if s >= size {
                            1 + s - size
                        } else {
                            1000 + size - s
                        };
                        if theme != "hicolor" {
                            cost += 5;
                        }
                        if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                            best = Some((cost, f));
                        }
                    }
                }
            }
        }
        for ext in ["png", "svg", "xpm"] {
            let f = root.join(format!("{name}.{ext}"));
            if best.is_none() && f.is_file() {
                best = Some((5000, f));
            }
        }
    }
    best.map(|b| b.1).or_else(|| data_dirs().iter().flat_map(|d| ["png", "svg", "xpm"].map(|e| d.join(format!("pixmaps/{name}.{e}")))).find(|p| p.is_file()))
}

pub fn load_icon(name: &str, size: i32, extra: Option<&Path>) -> Option<Image> {
    let want = (size as f32 * crate::image::scale_now()).ceil() as i32;
    Image::load(&find_icon(name, want, extra)?, size).map(|i| i.fit(size))
}

/// Is this program, a name or a path, installed?
pub fn installed(prog: &str) -> bool {
    if prog.contains('/') {
        return Path::new(prog).is_file();
    }
    !prog.is_empty() && std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

/// Installed terminals: name and command.
pub fn terminals(list: &[Entry]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![];
    for e in list.iter().filter(|e| e.categories.iter().any(|c| c == "TerminalEmulator")) {
        // Options in the menu entry are for starting without a command.
        let w = e.exec.split_whitespace().next().unwrap_or("").trim_matches('"');
        let dir = w.rsplit_once('/').map_or("", |d| d.0);
        let c = if matches!(dir, "/usr/bin" | "/usr/local/bin" | "/bin") { w.rsplit('/').next().unwrap_or(w) } else { w };
        if installed(c) && v.iter().all(|t| t.1 != c) {
            v.push((e.name.clone(), c.to_string()));
        }
    }
    v
}

/// Installed file managers: name and id.
pub fn file_managers(list: &[Entry]) -> Vec<(String, String)> {
    let of = |e: &&Entry| !e.hidden && e.categories.iter().any(|c| c == "FileManager");
    list.iter().filter(of).map(|e| (e.name.clone(), e.id.clone())).collect()
}

/// Command that shows the home folder: the chosen file manager, the one of the system, or one that is there.
pub fn file_manager(chosen: &str, list: &[Entry]) -> Option<String> {
    let run = |e: &Entry| {
        let c = format!("{} \"$HOME\"", e.exec);
        if e.terminal { terminal("", list).map(|t| in_terminal(&t, &c)) } else { Some(c) }
    };
    if let Some(e) = list.iter().find(|e| !chosen.trim().is_empty() && e.id == chosen.trim()) {
        return run(e);
    }
    let all: Vec<&Entry> = list.iter().filter(|e| !e.hidden && e.categories.iter().any(|c| c == "FileManager")).collect();
    // One with a window goes before those that run in a terminal.
    let mut good: Vec<&Entry> = all.iter().copied().filter(|e| !e.terminal).collect();
    if good.is_empty() {
        good = all;
    }
    let open = installed("xdg-open").then(|| "xdg-open \"$HOME\"".to_string());
    let Some(first) = good.first().and_then(|e| run(e)) else { return open };
    if open.is_none() || !installed("xdg-mime") {
        return Some(first);
    }
    // Other programs claim folders too, kitty or an editor. The choice of the system counts only if it is a file manager.
    let ids: Vec<String> = good.iter().map(|e| format!("'{}.desktop'", e.id.replace('\'', "'\\''"))).collect();
    Some(format!("case \"$(xdg-mime query default inode/directory)\" in {}) xdg-open \"$HOME\" ;; *) {first} ;; esac", ids.join("|")))
}

/// The chosen terminal, or one that is there.
pub fn terminal(chosen: &str, list: &[Entry]) -> Option<String> {
    let c = chosen.trim();
    if installed(c.split_whitespace().next().unwrap_or("")) {
        return Some(c.to_string());
    }
    let known = ["ghostty", "foot", "alacritty", "kitty", "konsole", "weston-terminal"];
    known.into_iter().find(|t| installed(t)).map(String::from).or_else(|| Some(terminals(list).into_iter().next()?.1))
}

/// Command line that runs a program in a terminal.
pub fn in_terminal(term: &str, cmd: &str) -> String {
    let p = term.split_whitespace().next().unwrap_or("").rsplit('/').next().unwrap_or("");
    let sep = if matches!(p, "gnome-terminal" | "ptyxis" | "kgx" | "gnome-console") { "--" } else { "-e" };
    format!("{term} {sep} {cmd}")
}

#[test]
fn terminal_commands() {
    assert_eq!(in_terminal("ghostty", "htop -d 5"), "ghostty -e htop -d 5");
    assert_eq!(in_terminal("/usr/bin/ptyxis -s", "htop"), "/usr/bin/ptyxis -s -- htop");
    assert_eq!(terminal("sh -x", &[]).as_deref(), Some("sh -x"));
}
