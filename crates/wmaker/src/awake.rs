//! Keeps the screen saver and the lock away while music or a film is playing. Players show that as MPRIS; browsers
//! and others also ask for it at org.freedesktop.ScreenSaver, which is offered here. Players that do neither
//! (mpv in a terminal, cmus) are found by their sound in PipeWire.
use crate::state::State;
use crate::wallpaper::{Loader, Msg};
use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::blocking::{connection::Builder, fdo::DBusProxy, Connection, Proxy};

const NAME: &str = "org.freedesktop.ScreenSaver";
const PLAYERS: &str = "org.mpris.MediaPlayer2.";
/// seconds between two looks at the players
const PACE: u64 = 5;

/// number and bus name of the programs that asked
type Wishes = Arc<Mutex<(u32, Vec<(u32, String)>)>>;

struct Server(Wishes);

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl Server {
    fn inhibit(&self, #[zbus(header)] h: zbus::message::Header<'_>, _application_name: &str, _reason_for_inhibit: &str) -> u32 {
        let mut w = self.0.lock().unwrap();
        w.0 = w.0.wrapping_add(1).max(1);
        let id = w.0;
        w.1.push((id, h.sender().map(|s| s.to_string()).unwrap_or_default()));
        id
    }

    fn un_inhibit(&self, #[zbus(header)] h: zbus::message::Header<'_>, cookie: u32) {
        let from = h.sender().map(|s| s.to_string()).unwrap_or_default();
        self.0.lock().unwrap().1.retain(|x| x.0 != cookie || x.1 != from);
    }
}

fn connect(w: &Wishes) -> zbus::Result<Connection> {
    let b = Builder::session()?.method_timeout(Duration::from_secs(2));
    let c = b.serve_at("/org/freedesktop/ScreenSaver", Server(w.clone()))?.serve_at("/ScreenSaver", Server(w.clone()))?.build()?;
    match c.request_name_with_flags(NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into()) {
        // Nested in another desktop that is the normal case.
        Ok(_) | Err(zbus::Error::NameTaken) => Ok(c),
        Err(e) => Err(e),
    }
}

/// Is anything playing, or does a program want the screen to stay on?
fn look(c: &Connection, w: &Wishes) -> zbus::Result<bool> {
    let names: HashSet<String> = DBusProxy::new(c)?.list_names()?.iter().map(|n| n.to_string()).collect();
    {
        // Whoever crashed does not take its wish back.
        let mut w = w.lock().unwrap();
        w.1.retain(|x| names.contains(&x.1));
        if !w.1.is_empty() {
            return Ok(true);
        }
    }
    let plays = |n: &String| {
        let p = Proxy::new(c, n.as_str(), "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player");
        p.and_then(|p| p.get_property::<String>("PlaybackStatus")).is_ok_and(|s| s == "Playing")
    };
    // KDE Connect shows what is playing on the phone.
    Ok(names.iter().filter(|n| n.strip_prefix(PLAYERS).is_some_and(|r| !r.starts_with("kdeconnect"))).any(plays))
}

/// Is a program playing sound? Paused ones are not "running".
fn sounds(dump: &[u8]) -> bool {
    let all: Vec<serde_json::Value> = serde_json::from_slice(dump).unwrap_or_default();
    all.iter().any(|o| {
        let (i, p) = (&o["info"], &o["info"]["props"]);
        // Effects and loopbacks belong to a link group; they are no players.
        i["state"] == "running" && p["media.class"] == "Stream/Output/Audio" && p["pulse.corked"] != true && p["node.link-group"].is_null()
    })
}

fn heard() -> bool {
    Command::new("pw-dump").stdin(Stdio::null()).stderr(Stdio::null()).output().is_ok_and(|o| sounds(&o.stdout))
}

pub struct Awake {
    ask: mpsc::Sender<()>,
    asked: Instant,
    media: bool,
    /// when something last kept the screen awake
    pub last: Instant,
}

/// Talks to the players away from the main thread: one that hangs must not stop the desktop.
pub fn start(l: &Loader) -> Awake {
    let (ask, rx) = mpsc::channel();
    let out = l.sender();
    std::thread::spawn(move || {
        let wishes = Wishes::default();
        let mut bus = connect(&wishes).map_err(|e| eprintln!("wmaker: screen saver service: {e}")).ok();
        while rx.recv().is_ok() {
            if bus.is_none() {
                bus = connect(&wishes).ok();
            }
            let on = match bus.as_ref().map(|c| look(c, &wishes)) {
                Some(Ok(on)) => on,
                // Perhaps the bus is gone; the next time tries anew.
                _ => {
                    bus = None;
                    false
                }
            };
            let on = on || heard();
            if out.send(Msg::Do(Box::new(move |s| s.awake.media = on))).is_err() {
                return;
            }
        }
    });
    Awake { ask, asked: Instant::now(), media: false, last: Instant::now() }
}

impl State {
    /// Once per second. Looks only while nobody uses the computer, as otherwise it makes no difference.
    pub fn media_plays(&mut self) -> bool {
        let a = &mut self.awake;
        if (a.media || self.quiet_since.elapsed() >= Duration::from_secs(1)) && a.asked.elapsed() >= Duration::from_secs(PACE) {
            a.asked = Instant::now();
            let _ = a.ask.send(());
        }
        a.media
    }
}

#[test]
fn sound() {
    let o = |state: &str, class: &str, more: &str| format!(r#"[{{"id": 1, "info": null}}, {{"id": 2, "info": {{"state": "{state}", "props": {{"media.class": "{class}"{more}}}}}}}]"#);
    let out = "Stream/Output/Audio";
    assert!(sounds(o("running", out, "").as_bytes()));
    assert!(sounds(o("running", out, r#", "pulse.corked": false"#).as_bytes()));
    assert!(!sounds(o("idle", out, "").as_bytes()));
    assert!(!sounds(o("running", out, r#", "pulse.corked": true"#).as_bytes()));
    assert!(!sounds(o("running", out, r#", "node.link-group": "x""#).as_bytes()));
    assert!(!sounds(o("running", "Stream/Input/Audio", "").as_bytes()));
    assert!(!sounds(b""));
}
