//! `wmlock --watch`: locks before the computer sleeps and when logind asks for it.
use std::io::BufRead;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use wmcommon::prefs::Prefs;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{OwnedFd, OwnedObjectPath};

const DEST: &str = "org.freedesktop.login1";

/// Keeps the computer awake until the returned file is closed, for a few seconds at most.
fn delay(m: &Proxy) -> Option<OwnedFd> {
    m.call("Inhibit", &("sleep", "Window Maker Alya", "lock the screen", "delay")).ok()
}

/// Starts the locker and waits until the screen is locked.
fn lock(running: &mut Option<Child>) {
    if running.as_mut().is_some_and(|c| c.try_wait().is_ok_and(|s| s.is_none())) {
        return;
    }
    let Ok(me) = std::env::current_exe() else { return };
    match Command::new(me).arg("--notify").stdout(Stdio::piped()).spawn() {
        Ok(mut c) => {
            let out = c.stdout.take();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = out.map(|o| std::io::BufReader::new(o).read_line(&mut String::new()));
                let _ = tx.send(());
            });
            let _ = rx.recv_timeout(Duration::from_secs(4));
            *running = Some(c);
        }
        Err(e) => eprintln!("wmlock: {e}"),
    }
}

pub fn run() -> zbus::Result<()> {
    let c = Connection::system()?;
    let m = Proxy::new(&c, DEST, "/org/freedesktop/login1", "org.freedesktop.login1.Manager")?;
    let path: OwnedObjectPath = match std::env::var("XDG_SESSION_ID") {
        Ok(id) => m.call("GetSession", &(id,))?,
        Err(_) => m.call("GetSessionByPID", &(std::process::id(),))?,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    for rule in [
        format!("type='signal',sender='{DEST}',interface='org.freedesktop.login1.Manager',member='PrepareForSleep'"),
        format!("type='signal',sender='{DEST}',interface='org.freedesktop.login1.Session',member='Lock',path='{}'", path.as_str()),
    ] {
        let (it, tx) = (MessageIterator::for_match_rule(rule.as_str(), &c, Some(16))?, tx.clone());
        std::thread::spawn(move || {
            for m in it.flatten() {
                // PrepareForSleep says whether the computer goes to sleep or comes back.
                let sleep = m.body().deserialize::<bool>().ok();
                if tx.send(sleep).is_err() {
                    break;
                }
            }
        });
    }
    let (mut held, mut child) = (delay(&m), None);
    // Ends with the session: the compositor takes its socket along.
    let sock = std::env::var_os("WAYLAND_DISPLAY").zip(std::env::var_os("XDG_RUNTIME_DIR")).map(|(d, r)| std::path::PathBuf::from(r).join(d));
    loop {
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(None) => lock(&mut child),
            Ok(Some(true)) => {
                if Prefs::load().flag("LockOnSleep") {
                    lock(&mut child);
                }
                held = None;
            }
            Ok(Some(false)) => held = delay(&m),
            Err(_) => {}
        }
        let _ = &held;
        if let Some(c) = &mut child {
            let _ = c.try_wait();
        }
        if sock.as_ref().is_some_and(|s| std::os::unix::net::UnixStream::connect(s).is_err()) {
            return Ok(());
        }
    }
}
