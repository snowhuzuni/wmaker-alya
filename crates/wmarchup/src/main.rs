//! wmArchUp: shows whether package updates are waiting. Rust/Wayland port of wmArchUp 1.2.
//! Besides Arch it knows Fedora and Gentoo, and both commands can be replaced.
use dockapp::{App, Event, Image};
use std::{
    process::Command,
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
enum St {
    Busy,
    Updates,
    Clean,
}

struct Up {
    img: [Image; 3],
    st: St,
    rx: Option<mpsc::Receiver<bool>>,
    next: Instant,
    every: Duration,
    check: String,
    update: String,
}

fn have(p: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|v| std::env::split_paths(&v).any(|d| d.join(p).is_file()))
}

/// (command printing pending updates, command installing them)
fn defaults() -> (&'static str, &'static str) {
    if have("checkupdates") {
        ("checkupdates", "sudo pacman -Syu")
    } else if have("dnf") {
        ("dnf -q check-update", "sudo dnf upgrade")
    } else if have("emerge") {
        ("emerge -puDNq @world", "doas emerge -auDN @world || sudo emerge -auDN @world")
    } else {
        ("", "")
    }
}

impl Up {
    fn start(&mut self) {
        let (tx, rx) = mpsc::channel();
        let cmd = self.check.clone();
        std::thread::spawn(move || {
            let out = Command::new("sh").arg("-c").arg(&cmd).output();
            let _ = tx.send(out.is_ok_and(|o| o.stdout.iter().any(|b| !b.is_ascii_whitespace())));
        });
        self.rx = Some(rx);
        self.st = St::Busy;
    }
    fn install(&mut self) {
        let term = ["foot", "alacritty", "kitty", "konsole", "xterm"].into_iter().find(|t| have(t));
        let Some(t) = term else {
            eprintln!("wmarchup: no terminal found");
            return;
        };
        let cmd = format!("{}; echo; echo '[Enter]'; read _", self.update);
        let mut c = Command::new(t);
        if !matches!(t, "foot" | "kitty") {
            c.arg("-e");
        }
        let (tx, rx) = mpsc::channel();
        let check = self.check.clone();
        if let Ok(mut ch) = c.args(["sh", "-c", &cmd]).spawn() {
            // Look again once the terminal is closed.
            std::thread::spawn(move || {
                let _ = ch.wait();
                let out = Command::new("sh").arg("-c").arg(&check).output();
                let _ = tx.send(out.is_ok_and(|o| o.stdout.iter().any(|b| !b.is_ascii_whitespace())));
            });
            self.rx = Some(rx);
            self.st = St::Busy;
        }
    }
}

impl App for Up {
    fn tick(&mut self, o: &mut Image) -> Duration {
        if let Some(r) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.rx = None;
            self.st = if r { St::Updates } else { St::Clean };
            self.next = Instant::now() + self.every;
        }
        if self.rx.is_none() && Instant::now() >= self.next && !self.check.is_empty() {
            self.start();
        }
        *o = Image::new(64, 64, 0);
        o.draw(&self.img[self.st as usize], 4, 4);
        Duration::from_millis(500)
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Release(1, ..) if self.st == St::Updates => self.install(),
            Event::Release(3, ..) if self.rx.is_none() => self.next = Instant::now(),
            _ => return false,
        }
        true
    }
}

fn main() {
    let usage = "wmarchup [-c minutes] [--check command] [--update command]\n  left click installs waiting updates, right click checks again";
    let (mut mins, (check, update)) = (10u64, defaults());
    let (mut check, mut update) = (check.to_string(), update.to_string());
    for (k, v) in dockapp::args(usage, &[], &["-c", "--check-interval", "--check", "--update"]) {
        match k.as_str() {
            "--check" => check = v,
            "--update" => update = v,
            _ => mins = v.parse().unwrap_or(10).max(1),
        }
    }
    if check.is_empty() {
        eprintln!("wmarchup: no supported package manager found, use --check and --update");
    }
    let x = |s| Image::from_xpm(s).expect("built-in pixmap");
    let img = [x(include_str!("../data/loading.xpm")), x(include_str!("../data/archlinux.xpm")), x(include_str!("../data/archlinux_bw.xpm"))];
    dockapp::main("wmarchup", Up { img, st: St::Clean, rx: None, next: Instant::now(), every: Duration::from_secs(mins * 60), check, update });
}
