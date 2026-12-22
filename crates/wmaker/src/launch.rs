//! Starting programs so that they end up here and behave as they should.
use crate::panel::Panel;
use crate::state::{tr, State};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use wmcommon::desktop;

/// A program started from a menu or the dock, watched for a moment.
pub struct Launch {
    cmd: String,
    at: Instant,
    /// windows opened so far
    wins: u32,
    done: Arc<AtomicBool>,
}

/// Removes what a desktop around us left in the environment. Programs would take this session for that
/// desktop: Chromium browsers for example load KDE's toolkit then and crash. Call before any thread starts.
pub fn clean_env() {
    for k in [
        "KDE_FULL_SESSION",
        "KDE_SESSION_VERSION",
        "KDE_SESSION_UID",
        "KDE_APPLICATIONS_AS_SCOPE",
        "GNOME_DESKTOP_SESSION_ID",
        "GNOME_SHELL_SESSION_MODE",
        "MATE_DESKTOP_SESSION_ID",
        "SESSION_MANAGER",
        "DESKTOP_AUTOSTART_ID",
        "DESKTOP_STARTUP_ID",
        "XDG_ACTIVATION_TOKEN",
        "WAYLAND_SOCKET",
    ] {
        std::env::remove_var(k);
    }
    for (k, v) in [("XDG_CURRENT_DESKTOP", "WindowMaker"), ("XDG_SESSION_DESKTOP", "WindowMaker"), ("DESKTOP_SESSION", "WindowMaker"), ("XDG_SESSION_TYPE", "wayland")] {
        std::env::set_var(k, v);
    }
    crate::apptheme::set_env();
    let unset = |k: &str| std::env::var_os(k).is_none_or(|v| v.is_empty());
    // KDE programs take their icons and the "open with" lists from here, also outside of Plasma.
    let menus = Path::new("/etc/xdg/menus");
    if !menus.join("applications.menu").exists() && menus.join("plasma-applications.menu").exists() {
        std::env::set_var("XDG_MENU_PREFIX", "plasma-");
    }
    let theme = ["/usr/lib/qt6", "/usr/lib64/qt6", "/usr/lib/x86_64-linux-gnu/qt6"]
        .iter()
        .any(|d| Path::new(d).join("plugins/platformthemes/KDEPlasmaPlatformTheme6.so").exists());
    if unset("QT_QPA_PLATFORMTHEME") && theme {
        std::env::set_var("QT_QPA_PLATFORMTHEME", "kde");
    }
}

/// The program a shell command starts.
fn program(cmd: &str) -> Option<String> {
    let mut it = cmd.split_whitespace().map(|w| w.trim_matches(|c| c == '"' || c == '\''));
    let p = it.find(|w| !(matches!(*w, "exec" | "env") || w.contains('=') || w.starts_with('-')))?;
    Some(p.rsplit('/').next()?.to_string())
}

/// Does a program of this name run on another display of this user?
fn elsewhere(name: &str, socket: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: no arguments, cannot fail.
    let uid = unsafe { libc::getuid() };
    std::fs::read_dir("/proc").into_iter().flatten().flatten().any(|d| {
        let p = d.path();
        if d.file_name().to_string_lossy().parse::<u32>().is_err() || d.metadata().map_or(true, |m| m.uid() != uid) {
            return false;
        }
        let arg = std::fs::read(p.join("cmdline")).unwrap_or_default();
        let arg = String::from_utf8_lossy(arg.split(|b| *b == 0).next().unwrap_or_default()).into_owned();
        // Electron programs run as "electron /path/to/app.asar".
        if arg.rsplit('/').next() != Some(name) {
            return false;
        }
        let env = std::fs::read(p.join("environ")).unwrap_or_default();
        let mut v = env.split(|b| *b == 0).filter_map(|e| e.strip_prefix(b"WAYLAND_DISPLAY="));
        v.next().is_some_and(|w| w != socket.as_bytes())
    })
}

fn stamp() -> Vec<Option<SystemTime>> {
    desktop::data_dirs().iter().map(|d| std::fs::metadata(d.join("applications")).and_then(|m| m.modified()).ok()).collect()
}

impl State {
    /// Starts a shell command as a client of this compositor.
    pub fn spawn(&self, cmd: &str) {
        self.start(cmd, None);
    }

    fn start(&self, cmd: &str, done: Option<Arc<AtomicBool>>) {
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd).env("WAYLAND_DISPLAY", &self.socket).envs(self.env.iter().cloned());
        match self.xdisplay {
            Some(n) => c.env("DISPLAY", format!(":{n}")),
            // Otherwise X programs would open on the desktop this one is nested in.
            None => c.env_remove("DISPLAY"),
        };
        if let Some(t) = self.env_terminal() {
            c.env("TERMINAL", t);
        }
        c.stdin(std::process::Stdio::null()).current_dir(desktop::home());
        match c.spawn() {
            Ok(mut ch) => {
                std::thread::spawn(move || {
                    let _ = ch.wait();
                    if let Some(d) = done {
                        d.store(true, Ordering::Relaxed);
                    }
                });
            }
            Err(e) => eprintln!("wmaker: {cmd}: {e}"),
        }
    }

    /// What programs find in $TERMINAL: file managers such as Luciole open it, and guess without it.
    /// Without a choice in our settings one made in the environment stays.
    pub fn env_terminal(&self) -> Option<String> {
        let own = std::env::var("TERMINAL").unwrap_or_default();
        let chosen = self.cfg.st("Terminal").trim();
        desktop::terminal(if chosen.is_empty() { &own } else { chosen }, &self.apps)
    }

    /// Tells D-Bus when the choice changes: programs started by it take their environment from there.
    pub fn export_terminal(&mut self) {
        let now = self.env_terminal();
        if self.greeter.is_some() || self.term == now {
            return;
        }
        // At the start `export_env` does it together with the rest.
        let first = std::mem::replace(&mut self.term, now).is_none();
        if self.is_drm() && !first {
            self.spawn("[ -d /run/systemd/system ] && s=--systemd; dbus-update-activation-environment $s TERMINAL");
        }
    }

    /// Starts what the user picked, and explains if it opens on the surrounding desktop instead.
    pub fn spawn_watched(&mut self, cmd: &str) {
        let done = Arc::new(AtomicBool::new(false));
        self.start(cmd, Some(done.clone()));
        if !self.is_drm() {
            self.launches.push(Launch { cmd: cmd.into(), at: Instant::now(), wins: self.window_count(), done });
        }
    }

    /// Once per second.
    pub fn check_launches(&mut self) {
        let now = self.window_count();
        let old = std::mem::take(&mut self.launches);
        for l in old {
            if l.wins != now || l.at.elapsed() > Duration::from_secs(8) {
                continue;
            }
            if !l.done.load(Ordering::Relaxed) {
                self.launches.push(l);
                continue;
            }
            // It ended right away without a window. Browsers and many others hand over to a running instance.
            let Some(p) = program(&l.cmd).filter(|p| elsewhere(p, &self.socket)) else { continue };
            if self.panel.is_none() && !self.locked() {
                let m = tr(
                    "läuft schon auf dem Desktop außerhalb. Dort beenden, dann öffnet es sich hier.",
                    "already runs on the desktop outside. Quit it there, then it opens here.",
                );
                self.panel = Some(Panel::Message(p.clone(), format!("{p} {m}")));
                self.dirty = true;
            }
        }
    }

    /// Programs installed or removed since the last look.
    pub fn refresh_apps(&mut self) {
        let s = stamp();
        if s != self.apps_stamp {
            self.apps_stamp = s;
            self.apps = desktop::entries();
            self.icons.clear();
            self.look_changed();
        }
    }
}

#[test]
fn programs() {
    assert_eq!(program("brave"), Some("brave".into()));
    assert_eq!(program("env A=1 '/usr/bin/vesktop' --x"), Some("vesktop".into()));
    assert_eq!(program("exec /opt/a/b c"), Some("b".into()));
}
