//! AlsaMixer.app: three volume sliders. Rust/Wayland port of AlsaMixer.app 0.1.
use alsa::mixer::{Mixer, Selem, SelemChannelId, SelemId};
use dockapp::wmcommon::{desktop::home, text::Font, Pl};
use dockapp::{App, Event, Image};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const BX: [i32; 3] = [6, 24, 42];
const LOW: i32 = 45;
const HIGH: i32 = 6;

struct Mix {
    /// none while there is no sound card
    mixer: Option<Mixer>,
    dev: String,
    names: [String; 3],
    tried: Instant,
    load_first: bool,
    src: [Option<SelemId>; 3],
    bg: Image,
    button: Image,
    muted: Image,
    led: Image,
    wheel: usize,
    /// slider index and pointer offset inside the button
    drag: Option<(usize, i32)>,

    cmd: Option<String>,
    file: PathBuf,
    save: bool,
}

fn to_pos(p: i32) -> i32 {
    (LOW as f64 - p as f64 * (LOW - HIGH) as f64 / 100.0).round() as i32
}
fn to_percent(y: i32) -> i32 {
    ((LOW - y) as f64 * 100.0 / (LOW - HIGH) as f64).round() as i32
}

/// Opens the mixer and finds the wanted sources. Without any of them it takes what the card offers:
/// USB headsets for example have neither "Master" nor "PCM".
fn open(dev: &str, names: &[String; 3]) -> Result<(Mixer, [Option<SelemId>; 3]), alsa::Error> {
    let first = Mixer::new(dev, false);
    let m = match first {
        Err(e) if dev == "default" => {
            (0..8).find_map(|i| Mixer::new(&format!("hw:{i}"), false).ok().filter(|m| m.iter().filter_map(Selem::new).any(|s| s.has_playback_volume()))).ok_or(e)?
        }
        r => r?,
    };
    let mut src = names.clone().map(|n| Some(SelemId::new(&n, 0)).filter(|id| m.find_selem(id).is_some_and(|s| s.has_playback_volume())));
    if src.iter().all(Option::is_none) {
        let have = m.iter().filter_map(Selem::new).filter(|s| s.has_playback_volume()).map(|s| s.get_id());
        for (s, id) in src.iter_mut().zip(have) {
            *s = Some(id);
        }
    }
    Ok((m, src))
}

impl Mix {
    fn elem(&self, i: usize) -> Option<Selem<'_>> {
        self.mixer.as_ref()?.find_selem(self.src[i].as_ref()?)
    }
    fn connect(&mut self) {
        self.tried = Instant::now();
        if let Ok((m, s)) = open(&self.dev, &self.names) {
            (self.mixer, self.src) = (Some(m), s);
            if std::mem::take(&mut self.load_first) {
                self.load();
            }
        }
    }
    fn get(&self, i: usize) -> Option<(i32, bool)> {
        let e = self.mixer.as_ref()?.find_selem(self.src[i].as_ref()?)?;
        let (lo, hi) = e.get_playback_volume_range();
        let mut v = lo;
        let mut on = !e.has_playback_switch();
        for c in SelemChannelId::all() {
            if e.has_playback_channel(*c) {
                v = v.max(e.get_playback_volume(*c).unwrap_or(lo));
                on |= e.get_playback_switch(*c).unwrap_or(1) != 0;
            }
        }
        Some((if hi > lo { ((v - lo) as f64 * 100.0 / (hi - lo) as f64).round() as i32 } else { 0 }, !on))
    }
    fn set(&self, i: usize, p: i32) {
        if let Some(e) = self.elem(i) {
            let (lo, hi) = e.get_playback_volume_range();
            let _ = e.set_playback_volume_all(lo + ((hi - lo) as f64 * p.clamp(0, 100) as f64 / 100.0).round() as i64);
        }
    }
    fn mute(&self, i: usize) {
        if let (Some(e), Some((_, m))) = (self.elem(i), self.get(i)) {
            if e.has_playback_switch() {
                let _ = e.set_playback_switch_all(i32::from(m));
            }
        }
    }
    fn hit(&self, x: i32, y: i32) -> Option<(usize, i32)> {
        (0..3).find_map(|i| {
            let top = to_pos(self.get(i)?.0);
            (x >= BX[i] && x < BX[i] + 16 && y >= top && y < top + 9).then_some((i, y - top))
        })
    }
    fn load(&self) {
        let Some(p) = std::fs::read_to_string(&self.file).ok().and_then(|s| Pl::parse(&s).ok()) else { return };
        for i in 0..3 {
            if let Some(v) = p.get(&format!("Volume{}", i + 1)).and_then(|v| v.str()?.parse().ok()) {
                self.set(i, v);
            }
        }
    }
}

impl Drop for Mix {
    fn drop(&mut self) {
        if self.save && self.mixer.is_some() {
            let d = (0..3).filter_map(|i| Some((format!("Volume{}", i + 1), Pl::s(self.get(i)?.0.to_string())))).collect();
            let _ = self.file.parent().map(std::fs::create_dir_all);
            if let Err(e) = std::fs::write(&self.file, Pl::Dict(d).write()) {
                eprintln!("wmalsamixer: {}: {e}", self.file.display());
            }
        }
    }
}

impl App for Mix {
    fn tick(&mut self, o: &mut Image) -> Duration {
        if self.mixer.as_ref().is_some_and(|m| m.handle_events().is_err()) {
            // The sound card was unplugged.
            (self.mixer, self.src) = (None, [None, None, None]);
        }
        if self.mixer.is_none() && self.tried.elapsed() > Duration::from_secs(5) {
            self.connect();
        }
        *o = self.bg.clone();
        for i in 0..3 {
            match self.get(i) {
                Some((v, m)) => o.draw(if m { &self.muted } else { &self.button }, BX[i], to_pos(v)),
                None => o.draw(&self.button, BX[i], LOW),
            }
        }
        if self.src.iter().all(Option::is_none) {
            o.draw(&self.led, 57, 59);
        }
        Duration::from_millis(100)
    }
    fn grip(&self, x: i32, y: i32) -> bool {
        self.hit(x, y).is_some()
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(1, x, y) => self.drag = self.hit(x, y),
            Event::Press(2, ..) => match &self.cmd {
                Some(c) => {
                    dockapp::spawn(c);
                }
                None => self.load(),
            },
            Event::Press(3, x, y) => {
                if let Some((i, _)) = self.hit(x, y) {
                    self.mute(i);
                }
            }
            Event::Release(1, ..) => self.drag = None,
            Event::Motion(_, y) => {
                if let Some((i, off)) = self.drag {
                    self.set(i, to_percent((y - off).clamp(HIGH, LOW)));
                }
            }
            Event::Wheel(d, ..) => {
                // The wheel must not turn an empty slider.
                let i = if self.src[self.wheel].is_some() { self.wheel } else { self.src.iter().position(Option::is_some).unwrap_or(0) };
                if let Some((v, _)) = self.get(i) {
                    self.set(i, v - d * 5);
                }
            }
            _ => return false,
        }
        true
    }
}

fn main() {
    let usage = "wmalsamixer [-1 source] [-2 source] [-3 source] [-w 1|2|3] [-l label] [-S] [-L] [-f file] [--device dev] [-e command]
  -w  slider moved by the mouse wheel     -S/-L  save on exit / load on start
  -e  command for the middle button (default: load saved volumes)";
    let mut names = ["Master", "PCM", "CD"].map(String::from);
    let (mut wheel, mut label, mut save, mut load, mut dev, mut cmd) = (0, None, false, false, "default".to_string(), None);
    let mut file = home().join("GNUstep/Defaults/AlsaMixer");
    for (k, v) in dockapp::args(usage, &["-S", "-L"], &["-1", "-2", "-3", "-w", "-l", "-f", "--device", "-e"]) {
        match k.as_str() {
            "-1" | "-2" | "-3" => names[(k.as_bytes()[1] - b'1') as usize] = v,
            "-w" => wheel = v.parse::<usize>().unwrap_or(1).clamp(1, 3) - 1,
            "-l" => label = Some(v),
            "-S" => save = true,
            "-L" => load = true,
            "-f" => file = v.into(),
            "--device" => dev = v,
            _ => cmd = Some(v),
        }
    }
    match open(&dev, &names) {
        Err(e) => eprintln!("wmalsamixer: cannot open mixer '{dev}', waiting for a sound card: {e}"),
        Ok((m, src)) => {
            for (n, s) in names.iter().zip(&src) {
                if s.is_none() {
                    eprintln!("wmalsamixer: mixer source '{n}' not found");
                }
            }
            drop(m);
        }
    }
    let x = |s| Image::from_xpm(s).expect("built-in pixmap");
    let mut bg = x(include_str!("../data/main.xpm"));
    if let Some(l) = label {
        Font::parse("Sans:pixelsize=8").draw(&mut bg, 4, 52, &l, 0xff000000);
    }
    let mut m = Mix {
        mixer: None,
        dev,
        names,
        tried: Instant::now(),
        load_first: load,
        src: [None, None, None],
        bg,
        button: x(include_str!("../data/button.xpm")),
        muted: x(include_str!("../data/mutebutton.xpm")),
        led: x(include_str!("../data/redlight.xpm")),
        wheel,
        drag: None,
        cmd,
        file,
        save,
    };
    m.connect();
    dockapp::main("wmalsamixer", m);
}

#[test]
fn slider_mapping() {
    assert_eq!((to_pos(0), to_pos(100)), (45, 6));
    for y in 6..=45 {
        assert_eq!(to_pos(to_percent(y)), y);
    }
}
