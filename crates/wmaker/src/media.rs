//! Keys for play, pause and the next title. Players offer this as MPRIS on the session bus.
use crate::state::{tr, State};
use crate::wallpaper::{Loader, Msg};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Play,
    Pause,
    Stop,
    Next,
    Prev,
}

impl Media {
    fn method(self) -> &'static str {
        match self {
            Media::Play => "PlayPause",
            Media::Pause => "Pause",
            Media::Stop => "Stop",
            Media::Next => "Next",
            Media::Prev => "Previous",
        }
    }
}

const PREFIX: &str = "org.mpris.MediaPlayer2.";

/// Which of the players (name, status) is meant: one that plays, then the one used last, then one that is paused.
fn choose<'a>(all: &'a [(String, String)], last: &str) -> Option<&'a str> {
    let rank = |p: &&(String, String)| {
        let state = match p.1.as_str() {
            "Playing" => 0,
            _ if p.0 == last => 1,
            "Paused" => 2,
            _ => 3,
        };
        (state, p.0 != last)
    };
    all.iter().min_by_key(rank).map(|p| p.0.as_str())
}

/// Passes the key on. Returns false if there is no player.
fn press(c: &zbus::blocking::Connection, m: Media, last: &mut String) -> zbus::Result<bool> {
    let names = zbus::blocking::fdo::DBusProxy::new(c)?.list_names()?;
    let player = |n: &str| zbus::blocking::Proxy::new(c, n.to_string(), "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player");
    let status = |n: &str| player(n)?.get_property::<String>("PlaybackStatus");
    // Whoever does not answer is not a player that could be controlled.
    let all: Vec<(String, String)> = names.iter().filter(|n| n.starts_with(PREFIX)).filter_map(|n| Some((n.to_string(), status(n).ok()?))).collect();
    let Some(n) = choose(&all, last) else { return Ok(false) };
    player(n)?.call_method(m.method(), &())?;
    *last = n.into();
    Ok(true)
}

/// Talks to the players away from the main thread: one that hangs must not stop the desktop.
pub fn start(l: &Loader) -> mpsc::Sender<Media> {
    let (tx, rx) = mpsc::channel::<Media>();
    let out = l.sender();
    std::thread::spawn(move || {
        let (mut bus, mut last) = (None, String::new());
        while let Ok(m) = rx.recv() {
            if bus.is_none() {
                bus = zbus::blocking::connection::Builder::session().and_then(|b| b.method_timeout(Duration::from_secs(2)).build()).ok();
            }
            let Some(c) = &bus else { continue };
            match press(c, m, &mut last) {
                Ok(true) => {}
                Ok(false) => {
                    let _ = out.send(Msg::Do(Box::new(State::no_player)));
                }
                Err(e) => {
                    eprintln!("wmaker: player: {e}");
                    // Perhaps the bus is gone; the next key tries anew.
                    bus = None;
                }
            }
        }
    });
    tx
}

impl State {
    fn no_player(&mut self) {
        if !self.locked() {
            self.osd = Some((tr("Es läuft kein Musik- oder Videoprogramm", "No player is running").into(), Instant::now() + Duration::from_millis(1300)));
            self.dirty = true;
        }
    }
}

#[test]
fn player() {
    let p = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(choose(&[], "a"), None);
    let v = p(&[("a", "Stopped"), ("b", "Paused"), ("c", "Playing")]);
    assert_eq!(choose(&v, "a"), Some("c"));
    assert_eq!(choose(&v[..2], "a"), Some("a"));
    assert_eq!(choose(&v[..2], "x"), Some("b"));
    let v = p(&[("a", "Playing"), ("b", "Playing")]);
    assert_eq!(choose(&v, "b"), Some("b"));
}
