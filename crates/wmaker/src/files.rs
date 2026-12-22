//! The file manager. Folders are opened through the file associations, "show in folder" goes through a D-Bus
//! service that several file managers may offer. Both are set for Window Maker only: other desktops keep theirs.
use crate::apptheme::{config, ini, ini_set, read, run, write};
use crate::state::State;
use std::path::PathBuf;
use std::sync::Mutex;
use wmcommon::desktop::{self, Entry};

const GROUP: &str = "[Default Applications]";
const KEY: &str = "inode/directory";
const NAME: &str = "org.freedesktop.FileManager1";

/// Name of the program a command line starts
fn prog(cmd: &str) -> &str {
    cmd.split_whitespace().next().unwrap_or("").trim_matches('"').rsplit('/').next().unwrap_or("")
}

/// The service with which this program shows files in their folder, if it has one
fn service(e: &Entry) -> Option<String> {
    let dirs = desktop::data_dirs().into_iter().map(|d| d.join("dbus-1/services"));
    let files = dirs.flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten());
    files.filter_map(|f| std::fs::read_to_string(f.path()).ok()).find_map(|t| {
        let get = |k| ini(&t, "[D-BUS Service]", k);
        let exec = get("Exec").filter(|x| get("Name") == Some(NAME) && prog(x) == prog(&e.exec))?;
        Some(format!("[D-BUS Service]\nName={NAME}\nExec={exec}\n"))
    })
}

/// The associations without our line
fn without(text: &str) -> String {
    let mut here = false;
    let keep = text.lines().filter(|l| {
        if l.trim().starts_with('[') {
            here = l.trim() == GROUP;
        }
        !(here && l.split_once('=').is_some_and(|(k, _)| k.trim() == KEY))
    });
    keep.map(|l| format!("{l}\n")).collect()
}

fn apply(id: &str) {
    let all = desktop::entries();
    // A program that is gone leaves the choice to the system.
    let e = all.iter().find(|e| !id.is_empty() && e.id == id);
    if let Some(p) = config().map(|c| c.join("windowmaker-mimeapps.list")) {
        if let Some(old) = read(&p) {
            let new = e.map_or_else(|| without(&old), |e| ini_set(&old, GROUP, KEY, &format!("{}.desktop", e.id)));
            if new.trim().is_empty() || new.trim() == GROUP {
                let _ = std::fs::remove_file(&p);
            } else {
                write(&p, &new);
            }
        }
    }
    // Services in this folder go before all others and end with the login.
    let Some(run_dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()) else { return };
    let p = run_dir.join(format!("dbus-1/services/{NAME}.service"));
    match e.and_then(service) {
        Some(t) => write(&p, &t),
        None => {
            if std::fs::remove_file(&p).is_err() {
                return;
            }
        }
    }
    run(&["dbus-send", "--session", "--print-reply", "--dest=org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus.ReloadConfig"]);
}

impl State {
    /// Like `app_theme`: when the setting changes, and when a session of our own starts.
    pub fn file_manager(&mut self) {
        let now = self.cfg.st("FileManager").trim().to_string();
        if self.greeter.is_some() || self.files.as_ref() == Some(&now) {
            return;
        }
        let first = self.files.replace(now.clone()).is_none();
        if first && (now.is_empty() || !self.is_drm()) {
            return;
        }
        static ONE: Mutex<()> = Mutex::new(());
        std::thread::spawn(move || {
            let _one = ONE.lock();
            apply(&now);
        });
    }
}

#[test]
fn associations() {
    let t = "[Added Associations]\ninode/directory=a.desktop\n[Default Applications]\ninode/directory=b.desktop\ntext/plain=c.desktop\n";
    assert_eq!(without(t), "[Added Associations]\ninode/directory=a.desktop\n[Default Applications]\ntext/plain=c.desktop\n");
    assert_eq!((prog("/usr/bin/dolphin --daemon"), prog("dolphin"), prog("")), ("dolphin", "dolphin", ""));
}
