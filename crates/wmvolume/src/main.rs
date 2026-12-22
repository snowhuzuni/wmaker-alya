//! wmvolume: sticks, memory cards and external disks. The tile is only there while one is plugged in. A click opens it,
//! the button in the corner gives it free.
mod disks;

use disks::{Drive, Kind};
use dockapp::notify::{close, notify};
use dockapp::wmcommon::text::Font;
use dockapp::wmcommon::texture::{bevel, Relief};
use dockapp::wmcommon::tr;
use dockapp::{App, Event, Image, Item, Waker};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use zbus::blocking::{Connection, MessageIterator};

/// The button that gives it free: x, y, size
const OUT: (i32, i32, i32) = (43, 43, 17);
const FILES: &str = "for f in luciole thunar dolphin nautilus nemo pcmanfm-qt pcmanfm caja; do command -v $f >/dev/null && exec $f \"$0\"; done; exit 1";

#[derive(Default)]
struct Shared {
    drives: Vec<Drive>,
    /// being opened or given free: the drive, and whether it leaves
    busy: Vec<(String, bool)>,
    note: u32,
}

#[derive(Clone)]
struct Work {
    s: Arc<Mutex<Shared>>,
    waker: Option<Waker>,
    again: Option<mpsc::Sender<()>>,
}

impl Work {
    fn wake(&self) {
        if let Some(w) = &self.waker {
            w.wake();
        }
    }
    fn say(&self, title: &str, text: &str, urgent: bool) {
        let old = self.s.lock().unwrap().note;
        let n = notify(tr("Laufwerke", "Drives"), old, "drive-removable-media", title, text, urgent).unwrap_or(0);
        self.s.lock().unwrap().note = n;
    }
    /// UDisks may take long, for example to write out a large file.
    fn run(&self, d: &Drive, volume: Option<usize>) {
        let key = (d.path.to_string(), volume.is_none());
        {
            let mut s = self.s.lock().unwrap();
            if s.busy.iter().any(|b| b.0 == key.0) {
                return;
            }
            s.busy.push(key.clone());
        }
        let (me, d) = (self.clone(), d.clone());
        std::thread::spawn(move || {
            match volume {
                Some(i) => me.open(&d, i),
                None => me.release(&d),
            }
            me.s.lock().unwrap().busy.retain(|b| b.0 != key.0);
            if let Some(a) = &me.again {
                let _ = a.send(());
            }
            me.wake();
        });
    }
    fn open(&self, d: &Drive, i: usize) {
        let Some(v) = d.volumes.get(i) else { return };
        let at = match Connection::system().and_then(|c| disks::mount(&c, v)) {
            Ok(p) => p,
            Err(e) => return self.say(&v.name, &format!("{} {}", tr("Lässt sich nicht öffnen:", "Cannot be opened:"), reason(&e)), true),
        };
        let ran = |c: &mut std::process::Command| c.stdin(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
        let mut first = std::process::Command::new("xdg-open");
        if !ran(first.arg(&at)) && !ran(std::process::Command::new("sh").args(["-c", FILES, &at])) {
            self.say(&v.name, &format!("{} {at}", tr("Kein Dateimanager gefunden. Der Inhalt liegt in", "No file manager found. The contents are in")), false);
        }
    }
    fn release(&self, d: &Drive) {
        let name = title(d);
        match Connection::system().and_then(|c| disks::release(&c, d)) {
            Ok(()) => self.say(&name, tr("Kann jetzt abgezogen werden.", "Can be removed now."), false),
            Err(e) => self.say(&name, &format!("{} {}", tr("Bitte noch nicht abziehen.", "Please do not remove it yet."), reason(&e)), true),
        }
    }
}

fn reason(e: &zbus::Error) -> String {
    let zbus::Error::MethodError(n, t, _) = e else { return e.to_string() };
    match n.as_str().rsplit('.').next().unwrap_or("") {
        "DeviceBusy" => tr("Ein Programm benutzt ihn noch.", "A program still uses it.").into(),
        "NotAuthorized" | "NotAuthorizedCanObtain" | "NotAuthorizedDismissed" => tr("Keine Berechtigung.", "Not permitted.").into(),
        _ => t.clone().unwrap_or_else(|| n.to_string()),
    }
}

fn title(d: &Drive) -> String {
    match d.volumes.as_slice() {
        [v] => v.name.clone(),
        _ => d.name.clone(),
    }
}

/// Keeps the list up to date: whenever UDisks says something, all is read again.
fn watch(w: &Work, rx: &mpsc::Receiver<()>, tx: &mpsc::Sender<()>) -> zbus::Result<()> {
    let c = Connection::system()?;
    let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).sender("org.freedesktop.UDisks2")?.build();
    let it = MessageIterator::for_match_rule(rule, &c, Some(64))?;
    let tx = tx.clone();
    std::thread::spawn(move || {
        for _ in it {
            if tx.send(()).is_err() {
                break;
            }
        }
    });
    loop {
        let v = disks::read(&c)?;
        let new = {
            let mut s = w.s.lock().unwrap();
            let new = s.drives != v;
            // "Can be removed now" has done its work once the next one is there.
            let come = v.iter().any(|d| !s.drives.iter().any(|o| o.path == d.path));
            s.drives = v;
            (new, if come { std::mem::take(&mut s.note) } else { 0 })
        };
        if new.1 != 0 {
            close(new.1);
        }
        if new.0 {
            w.wake();
        }
        if rx.recv().is_err() {
            return Ok(());
        }
        // A stick announces itself with a whole series of messages.
        std::thread::sleep(Duration::from_millis(150));
        while rx.try_recv().is_ok() {}
    }
}

struct Volumes {
    w: Work,
    font: Font,
    phase: bool,
    ask: bool,
    /// what the entries of the open menu mean: drive, and the volume or None to give it free
    acts: Vec<(Drive, Option<usize>)>,
}

impl Volumes {
    fn drives(&self) -> Vec<Drive> {
        self.w.s.lock().unwrap().drives.clone()
    }
}

fn picture(o: &mut Image, kind: Kind, open: bool) {
    const EDGE: u32 = 0xff000000;
    const BODY: u32 = 0xff8a8a92;
    const LIGHT: u32 = 0xffd8d8e0;
    const DARK: u32 = 0xff4a4a52;
    let frame = |o: &mut Image, x: i32, y: i32, w: i32, h: i32, c: u32| {
        o.fill(x, y, w, h, EDGE);
        o.fill(x + 1, y + 1, w - 2, h - 2, c);
        o.fill(x + 1, y + 1, w - 2, 1, LIGHT);
        o.fill(x + 1, y + 1, 1, h - 2, LIGHT);
        o.fill(x + 2, y + h - 2, w - 3, 1, DARK);
        o.fill(x + w - 2, y + 2, 1, h - 3, DARK);
    };
    let lamp = if open { 0xff40ff40 } else { 0xff205020 };
    match kind {
        Kind::Stick => {
            frame(o, 10, 16, 30, 16, BODY);
            frame(o, 39, 18, 13, 12, 0xffc0c0c8);
            o.fill(43, 21, 4, 2, EDGE);
            o.fill(43, 25, 4, 2, EDGE);
            o.fill(14, 22, 4, 4, lamp);
        }
        Kind::Card => {
            frame(o, 20, 10, 23, 28, 0xff34445c);
            // the cut corner
            for i in 0..6 {
                o.fill(37 + i, 10, 6 - i, 1 + i, 0xffaaaaaa);
                o.put(37 + i, 10 + i, EDGE);
            }
            for i in 0..4 {
                o.fill(23 + i * 4, 13, 2, 6, 0xffe0c050);
            }
            o.fill(24, 31, 4, 3, lamp);
        }
        Kind::Disk => {
            frame(o, 11, 13, 40, 23, BODY);
            o.fill(15, 28, 26, 1, DARK);
            o.fill(15, 30, 26, 1, DARK);
            o.fill(44, 28, 3, 3, lamp);
        }
        Kind::Disc => {
            for y in -14i32..=14 {
                for x in -14i32..=14 {
                    let r = x * x + y * y;
                    if r <= 200 && r > 8 {
                        let c = if r > 180 || r < 16 {
                            EDGE
                        } else if (x + y).abs() < 5 {
                            0xffffffff
                        } else if x * y > 0 {
                            0xffb8c8e0
                        } else {
                            0xffa0a0b0
                        };
                        o.put(30 + x, 24 + y, c);
                    }
                }
            }
        }
    }
}

impl App for Volumes {
    fn visible(&self) -> bool {
        !self.w.s.lock().unwrap().drives.is_empty()
    }
    fn tick(&mut self, o: &mut Image) -> Duration {
        *o = Image::new(64, 64, 0);
        let (v, busy) = {
            let s = self.w.s.lock().unwrap();
            (s.drives.clone(), !s.busy.is_empty())
        };
        self.phase = !self.phase;
        let Some(d) = v.first() else { return Duration::from_secs(3600) };
        let open = v.iter().any(|d| d.volumes.iter().any(|v| v.at.is_some()));
        picture(o, d.kind, if busy { self.phase } else { open });
        let f = &self.font;
        if v.len() > 1 {
            let t = v.len().to_string();
            let mut n = Image::new(f.width(&t) + 6, 13, 0xff080703);
            f.draw(&mut n, 3, (13 - f.height) / 2, &t, 0xffd8d8e0);
            o.draw(&n, 60 - n.w, 4);
        }
        // The maker's name would not fit.
        let name = d.volumes.first().map_or_else(|| d.name.clone(), |v| if v.name == d.name { disks::size(v.size) } else { v.name.clone() });
        // Dark, so that it can be read in every style
        let mut l = Image::new(OUT.0 - 5, OUT.2, 0xff080703);
        bevel(&mut l, Relief::Sunken);
        f.draw(&mut l, 3, (OUT.2 - f.height) / 2, &f.shrink(&name, OUT.0 - 10), 0xffd8d8e0);
        o.draw(&l, 4, OUT.1);
        let mut b = Image::new(OUT.2, OUT.2, 0xffaaaaaa);
        bevel(&mut b, Relief::Raised);
        let c = if busy { 0xff777777 } else { 0xff000000 };
        for i in 0..5 {
            b.fill(8 - i, 4 + i, 1 + 2 * i, 1, c);
        }
        b.fill(4, 11, 9, 2, c);
        o.draw(&b, OUT.0, OUT.1);
        if busy {
            Duration::from_millis(350)
        } else {
            Duration::from_secs(3600)
        }
    }
    fn grip(&self, _: i32, _: i32) -> bool {
        // It always stays at the bottom of the dock.
        true
    }
    fn event(&mut self, e: Event) -> bool {
        let v = self.drives();
        match e {
            Event::Press(1, x, y) => match v.as_slice() {
                [d] if x >= OUT.0 && y >= OUT.1 => self.w.run(d, None),
                [d] if d.volumes.len() == 1 => self.w.run(d, Some(0)),
                _ => self.ask = true,
            },
            Event::Press(3, ..) => self.ask = true,
            _ => return false,
        }
        true
    }
    fn start(&mut self, w: Waker) {
        let (tx, rx) = mpsc::channel();
        (self.w.waker, self.w.again) = (Some(w), Some(tx.clone()));
        let w = self.w.clone();
        std::thread::spawn(move || {
            let mut told = false;
            loop {
                if let Err(e) = watch(&w, &rx, &tx) {
                    if !std::mem::replace(&mut told, true) {
                        eprintln!("wmvolume: UDisks2: {e}");
                    }
                }
                w.s.lock().unwrap().drives.clear();
                w.wake();
                std::thread::sleep(Duration::from_secs(10));
            }
        });
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        if !std::mem::take(&mut self.ask) {
            return None;
        }
        let v = self.drives();
        self.acts.clear();
        let mut items = vec![];
        for d in &v {
            for (i, x) in d.volumes.iter().enumerate() {
                let big = Some(disks::size(x.size)).filter(|s| *s != x.name).map_or(String::new(), |s| format!(" ({s})"));
                let text = format!("{} {}{big}", x.name, tr("öffnen", "open"));
                items.push(Item { id: self.acts.len() as i32, text, enabled: true, mark: Some(if x.at.is_some() { 'x' } else { ' ' }), sub: vec![] });
                self.acts.push((d.clone(), Some(i)));
            }
            if d.locked {
                let text = tr("Verschlüsselt: im Dateimanager entsperren", "Encrypted: unlock it in the file manager").into();
                items.push(Item { id: -1, text, enabled: false, ..Default::default() });
            }
            items.push(Item { id: self.acts.len() as i32, text: format!("{} {}", title(d), tr("auswerfen", "eject")), enabled: true, ..Default::default() });
            self.acts.push((d.clone(), None));
        }
        Some((tr("Laufwerke", "Drives").into(), items))
    }
    fn chosen(&mut self, id: Option<i32>) {
        let Some((d, v)) = id.and_then(|i| self.acts.get(usize::try_from(i).ok()?)) else { return };
        self.w.run(d, *v);
        self.w.wake();
    }
}

/// The session starts it and the dock may, too. The second one leaves.
fn only_one() -> bool {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let f = format!("{}/wmvolume-{}.lock", var("XDG_RUNTIME_DIR"), var("WAYLAND_DISPLAY").replace('/', "_"));
    let Ok(f) = std::fs::File::create(f) else { return true };
    use std::os::fd::IntoRawFd;
    // SAFETY: the descriptor is valid and stays open until the program ends.
    unsafe { libc::flock(f.into_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

fn main() {
    let usage = "wmvolume [-x]\n  USB sticks, memory cards and external disks. The tile is there while one is plugged in.\n  left: open   button in the corner: give free   right: menu\n  -x: print them and quit";
    if !dockapp::args(usage, &["-x"], &[]).is_empty() {
        match Connection::system().and_then(|c| disks::read(&c)) {
            Ok(v) => v.iter().for_each(|d| {
                println!("{} ({:?}){}", d.name, d.kind, if d.locked { " encrypted" } else { "" });
                d.volumes.iter().for_each(|v| println!("  {} {} {}", v.name, disks::size(v.size), v.at.as_deref().unwrap_or("-")));
            }),
            Err(e) => {
                eprintln!("wmvolume: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if !only_one() {
        return;
    }
    let w = Work { s: Arc::default(), waker: None, again: None };
    dockapp::main("wmvolume", Volumes { w, font: Font::parse("Sans:pixelsize=10"), phase: false, ask: false, acts: vec![] });
}
