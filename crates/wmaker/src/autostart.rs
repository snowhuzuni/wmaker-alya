//! Programs that want to start with every desktop: the folders `autostart` of the XDG specification.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use wmcommon::desktop::{command, home, installed};

/// What the session starts itself, or what would fight with it.
const OWN: [&str; 4] = ["pam_kwallet_init", "gnome-keyring", "polkit", "policykit"];

/// The user's folder comes first: a file there replaces the one of the same name from the system.
fn folders() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let mut v = vec![var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"))];
    v.extend(var("XDG_CONFIG_DIRS").unwrap_or_else(|| "/etc/xdg".into()).split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    v.iter().map(|d| d.join("autostart")).collect()
}

/// The command of one file, if it is meant for this desktop.
fn wanted(src: &str, desktop: &str) -> Option<String> {
    let (mut main, mut exec, mut dir) = (false, None, None);
    for l in src.lines().map(str::trim) {
        if l.starts_with('[') {
            main = l == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = l.split_once('=').filter(|_| main) else { continue };
        let v = v.trim();
        let named = || v.split(';').any(|d| d.eq_ignore_ascii_case(desktop));
        match k.trim() {
            "Type" if v != "Application" => return None,
            "Hidden" if v == "true" => return None,
            "X-GNOME-Autostart-enabled" if v == "false" => return None,
            "OnlyShowIn" if !named() => return None,
            "NotShowIn" if named() => return None,
            "TryExec" if !installed(v) => return None,
            "Exec" if !v.is_empty() => exec = Some(command(v)),
            "Path" if !v.is_empty() => dir = Some(v),
            _ => {}
        }
    }
    let c = exec?;
    Some(match dir {
        Some(d) => format!("cd {} && {c}", crate::state::shell_quote(d)),
        None => c,
    })
}

fn collect(folders: &[PathBuf], desktop: &str) -> Vec<String> {
    let (mut seen, mut out) = (HashSet::new(), vec![]);
    for d in folders {
        let mut files: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()).collect();
        files.sort();
        for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "desktop")) {
            let name = f.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            if seen.insert(name.clone()) && !OWN.iter().any(|o| name.contains(o)) {
                out.extend(read(f).and_then(|s| wanted(&s, desktop)));
            }
        }
    }
    out
}
fn read(f: &Path) -> Option<String> {
    std::fs::read(f).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Commands to run at login. `have`: what starts from the dock anyway.
pub fn commands(have: &[String]) -> Vec<String> {
    let mut v = collect(&folders(), "WindowMaker");
    v.retain(|c| !have.contains(c));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choice() {
        let w = |s: &str| wanted(&format!("[Desktop Entry]\nType=Application\n{s}"), "WindowMaker");
        assert_eq!(w("Exec=/bin/sh -c \"sleep 3 && arch-update --tray\"\nNoDisplay=true").as_deref(), Some("/bin/sh -c \"sleep 3 && arch-update --tray\""));
        assert_eq!(w("Exec=a %U").as_deref(), Some("a"));
        assert_eq!(w("Exec=a\nNotShowIn=KDE;GNOME;").as_deref(), Some("a"));
        assert_eq!(w("Exec=a\nOnlyShowIn=KDE;WindowMaker;").as_deref(), Some("a"));
        for no in ["OnlyShowIn=KDE", "NotShowIn=WindowMaker;", "Hidden=true", "X-GNOME-Autostart-enabled=false", "TryExec=/gibt/es/nicht"] {
            assert_eq!(w(&format!("Exec=a\n{no}")), None, "{no}");
        }
        assert_eq!(w("Name=x\n[Desktop Action b]\nExec=b"), None);
    }
    #[test]
    fn the_user_decides() {
        let t = std::env::temp_dir().join(format!("wm-autostart-{}", std::process::id()));
        let (a, b) = (t.join("a"), t.join("b"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d).unwrap();
        }
        let put = |d: &PathBuf, n: &str, s: &str| std::fs::write(d.join(n), format!("[Desktop Entry]\nType=Application\n{s}\n")).unwrap();
        put(&a, "x.desktop", "Exec=x\nHidden=true");
        put(&b, "x.desktop", "Exec=x");
        put(&b, "y.desktop", "Exec=y");
        put(&b, "z.txt", "Exec=z");
        put(&b, "polkit-gnome-authentication-agent-1.desktop", "Exec=p");
        assert_eq!(collect(&[a, b, t.join("fehlt")], "WindowMaker"), ["y"]);
        std::fs::remove_dir_all(t).unwrap();
    }
}
