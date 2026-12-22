//! Keys for volume and brightness, and the display that shows the new value.
use crate::config::KeyAct;
use crate::state::{tr, State};
use crate::wallpaper::{Loader, Msg};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Volume,
    Mic,
    Light,
}

pub struct Level {
    pub kind: Kind,
    /// None: muted
    pub value: Option<i32>,
    until: Instant,
}

impl Level {
    pub fn name(&self) -> &'static str {
        match (self.kind, self.value) {
            (Kind::Volume, Some(_)) => tr("LAUTSTÄRKE", "VOLUME"),
            (Kind::Volume, None) => tr("TON AUS", "MUTED"),
            (Kind::Mic, Some(_)) => tr("MIKROFON", "MICROPHONE"),
            (Kind::Mic, None) => tr("MIKROFON AUS", "MICROPHONE OFF"),
            (Kind::Light, _) => tr("HELLIGKEIT", "BRIGHTNESS"),
        }
    }
}

/// How far, in percent; 0 switches off and on again.
type Step = (Kind, i32);

/// Does the changes one after the other away from the main thread: the programs behind them take a moment.
pub fn start(l: &Loader) -> mpsc::Sender<Step> {
    let (tx, rx) = mpsc::channel::<Step>();
    let out = l.sender();
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            // A key held down may be faster than the sound system.
            let mut sum: HashMap<Kind, i32> = HashMap::new();
            let mut flips = vec![];
            for (k, d) in std::iter::once(first).chain(rx.try_iter()) {
                if d == 0 {
                    flips.push(k)
                } else {
                    *sum.entry(k).or_default() += d
                }
            }
            for (k, d) in flips.into_iter().map(|k| (k, 0)).chain(sum) {
                let r = if k == Kind::Light { light(Path::new("/sys/class/backlight"), d) } else { sound(k, d) };
                if out.send(Msg::Do(Box::new(move |s| s.show_level(k, r)))).is_err() {
                    return;
                }
            }
        }
    });
    tx
}

fn run(prog: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(prog).args(args).env("LC_ALL", "C").output().map_err(|e| format!("{prog}: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!("{prog}: {}", String::from_utf8_lossy(&o.stderr).trim()))
    }
}

/// "Volume: 0.45 [MUTED]"
fn parse_wpctl(s: &str) -> Option<(i32, bool)> {
    let v: f64 = s.split_whitespace().nth(1)?.parse().ok()?;
    Some(((v * 100.0).round() as i32, s.contains("MUTED")))
}

fn sound(k: Kind, d: i32) -> Result<Option<i32>, String> {
    let dev = if k == Kind::Mic { "@DEFAULT_AUDIO_SOURCE@" } else { "@DEFAULT_AUDIO_SINK@" };
    let get = || run("wpctl", &["get-volume", dev]).and_then(|s| parse_wpctl(&s).ok_or(s));
    if d == 0 {
        run("wpctl", &["set-mute", dev, "toggle"])?;
    } else {
        // Whoever makes it louder wants to hear it. What is above 100 % stays, but the keys do not go there.
        let (now, muted) = get()?;
        if muted && d > 0 {
            run("wpctl", &["set-mute", dev, "0"])?;
        }
        if d < 0 || now < 100 {
            let v = ((now + d) as f64 / 5.0).round() as i32 * 5;
            let v = if d > 0 { v.clamp(0, 100) } else { v.max(0) };
            run("wpctl", &["set-volume", dev, &format!("{v}%")])?;
        }
    }
    let (v, muted) = get()?;
    Ok((!muted).then_some(v.min(999)))
}

fn light(dir: &Path, d: i32) -> Result<Option<i32>, String> {
    let num = |p: PathBuf| std::fs::read_to_string(p).ok().and_then(|s| s.trim().parse::<f64>().ok());
    // With two graphics cards there may be two; the one of the firmware is the last choice.
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort_by_key(|p| std::fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim() == "firmware"));
    let b = all.first().ok_or(tr("Dieser Bildschirm hat keine Helligkeitsregelung", "This monitor has no brightness control"))?;
    let (max, now) = (num(b.join("max_brightness")).unwrap_or(0.0).max(1.0), num(b.join("brightness")).unwrap_or(0.0));
    // Never completely dark: the way back could not be seen.
    let p = (now * 100.0 / max + d as f64).clamp(1.0, 100.0);
    let v = (p * max / 100.0).round().max(1.0) as u32;
    if std::fs::write(b.join("brightness"), v.to_string()).is_err() {
        // Only root may write there. logind does it for the session in front.
        let set = || -> zbus::Result<()> {
            let c = zbus::blocking::Connection::system()?;
            let p = zbus::blocking::Proxy::new(&c, "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session")?;
            p.call("SetBrightness", &("backlight", b.file_name().unwrap_or_default().to_string_lossy().as_ref(), v))
        };
        set().map_err(|e| format!("{}: {e}", b.display()))?;
    }
    Ok(Some(p.round() as i32))
}

impl State {
    /// Does this belong to the keys that also work while the screen is locked, and repeat?
    pub fn level_key(&mut self, a: KeyAct) -> bool {
        match a {
            KeyAct::Level(k, d) => {
                let _ = self.levels.send((k, d));
            }
            KeyAct::Media(m) => {
                let _ = self.media.send(m);
            }
            _ => return false,
        }
        true
    }

    fn show_level(&mut self, kind: Kind, r: Result<Option<i32>, String>) {
        match r {
            Ok(value) if self.cfg.flag("LevelDisplay") => self.level = Some(Level { kind, value, until: Instant::now() + Duration::from_millis(1300) }),
            Ok(_) => return,
            Err(e) => {
                eprintln!("wmaker: {e}");
                let t = if kind == Kind::Light { e } else { tr("Die Lautstärke lässt sich nicht ändern", "The volume cannot be changed").into() };
                self.osd = Some((t, Instant::now() + Duration::from_secs(2)));
            }
        }
        self.dirty = true;
    }

    /// Called about 60 times a second.
    pub fn level_tick(&mut self, now: Instant) {
        if self.level.as_ref().is_some_and(|l| l.until <= now) {
            self.level = None;
            self.dirty = true;
        }
        // A key that is held goes on, as in text.
        if let Some((raw, a, next)) = self.held.filter(|h| h.2 <= now) {
            self.held = Some((raw, a, next.max(now - Duration::from_millis(80)) + Duration::from_millis(80)));
            self.level_key(a);
        }
    }
}

#[test]
fn values() {
    assert_eq!(parse_wpctl("Volume: 0.45\n"), Some((45, false)));
    assert_eq!(parse_wpctl("Volume: 1.20 [MUTED]\n"), Some((120, true)));
    let d = std::env::temp_dir().join(format!("wm-light-{}", std::process::id()));
    for (b, t, v) in [("acpi", "firmware", "3"), ("amd", "raw", "128")] {
        std::fs::create_dir_all(d.join(b)).unwrap();
        for (f, v) in [("type", t), ("max_brightness", "255"), ("brightness", v)] {
            std::fs::write(d.join(b).join(f), v).unwrap();
        }
    }
    let now = || std::fs::read_to_string(d.join("amd/brightness")).unwrap();
    assert_eq!((light(&d, 5), now().as_str()), (Ok(Some(55)), "141"));
    assert_eq!((light(&d, -90), now().as_str()), (Ok(Some(1)), "3"));
    std::fs::remove_dir_all(&d).unwrap();
    assert!(light(&d, 5).is_err());
}
