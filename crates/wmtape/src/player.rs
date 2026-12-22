//! Music players offer title, position and buttons as MPRIS on the session bus.
use dockapp::Waker;
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::blocking::{connection::Builder, fdo::DBusProxy, Connection, MessageIterator, Proxy};
use zbus::zvariant::OwnedValue;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub name: String,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    /// seconds; 0 if unknown, as with radio
    pub length: f64,
    pos: f64,
    at: Instant,
    /// how fast it plays, videos also at 1.5 or 2
    rate: f64,
}

/// How often the position is asked for while something plays: browsers do not report every jump.
const AGAIN: Duration = Duration::from_secs(2);

/// Browsers always claim normal speed. Two positions of the same title show the real one.
fn speed(said: f64, old: Option<&Song>, new: &Song) -> f64 {
    let said = if said > 0.0 { said } else { 1.0 };
    let Some(o) = old.filter(|o| o.playing && new.playing && o.name == new.name && o.title == new.title && o.length == new.length) else { return said };
    let t = (new.at - o.at).as_secs_f64();
    // Too close together says nothing: then what was found before goes on.
    if t < 1.0 {
        return o.rate;
    }
    let v = (new.pos - o.pos) / t;
    // Anything else was a jump, or the normal inaccuracy.
    if (0.2..4.1).contains(&v) && (v - said).abs() > 0.04 { v } else { said }
}

impl Song {
    /// Seconds since its beginning
    pub fn now(&self) -> f64 {
        let t = self.pos + if self.playing { self.at.elapsed().as_secs_f64() * self.rate } else { 0.0 };
        if self.length > 0.0 { t.min(self.length) } else { t }
    }
    /// How much of it is over, 0 to 1
    pub fn part(&self) -> f64 {
        if self.length > 0.0 { (self.now() / self.length).clamp(0.0, 1.0) } else { 0.0 }
    }
}

pub enum Msg {
    /// something about the players is different
    Changed,
    /// a method of the player
    Key(&'static str),
    Gone,
}

#[derive(Clone)]
pub struct Player {
    pub song: Arc<Mutex<Option<Song>>>,
    tx: mpsc::Sender<Msg>,
}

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

fn proxy(c: &Connection, n: &str) -> zbus::Result<Proxy<'static>> {
    // Without a cache: asking for one value must not fetch and follow all of them.
    zbus::blocking::proxy::Builder::new(c)
        .destination(n.to_string())?
        .path(PATH)?
        .interface("org.mpris.MediaPlayer2.Player")?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
}

fn number(v: &OwnedValue) -> Option<f64> {
    // Microseconds; some players use another kind of integer than agreed.
    let n = i64::try_from(v).ok().or_else(|| u64::try_from(v).ok().map(|n| n as i64)).or_else(|| f64::try_from(v).ok().map(|n| n as i64))?;
    Some(n as f64 / 1e6)
}

fn look(c: &Connection, old: Option<&Song>) -> zbus::Result<Option<Song>> {
    let last = old.map_or("", |s| s.name.as_str());
    let names = DBusProxy::new(c)?.list_names()?;
    let status = |n: &str| proxy(c, n)?.get_property::<String>("PlaybackStatus");
    // playerctld only repeats what the others say.
    let own = |n: &&zbus::names::OwnedBusName| n.starts_with(PREFIX) && !n.ends_with(".playerctld");
    let all: Vec<(String, String)> = names.iter().filter(own).filter_map(|n| Some((n.to_string(), status(n).ok()?))).collect();
    let Some(n) = choose(&all, last) else { return Ok(None) };
    let playing = all.iter().any(|p| p.0 == n && p.1 == "Playing");
    let p = proxy(c, n)?;
    let m: HashMap<String, OwnedValue> = p.get_property("Metadata").unwrap_or_default();
    let text = |k: &str| m.get(k).and_then(|v| <&str>::try_from(v).ok()).unwrap_or_default().trim().to_string();
    let artist = m.get("xesam:artist").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default().join(", ");
    let pos = p.get_property::<OwnedValue>("Position").ok().and_then(|v| number(&v)).unwrap_or(0.0);
    // Live broadcasts have no end; browsers then give an absurdly large one.
    let length = m.get("mpris:length").and_then(number).filter(|l| (0.0..1e7).contains(l)).unwrap_or(0.0);
    let mut s = Song { name: n.into(), playing, title: text("xesam:title"), artist, length, pos, at: Instant::now(), rate: 1.0 };
    s.rate = speed(p.get_property("Rate").unwrap_or(1.0), old, &s);
    Ok(Some(s))
}

/// Passes on that a signal came in. Ends with the connection.
fn listen(c: &Connection, rule: &str, tx: mpsc::Sender<Msg>) -> zbus::Result<()> {
    let it = MessageIterator::for_match_rule(rule, c, Some(64))?;
    std::thread::spawn(move || {
        for m in it {
            if m.is_err() || tx.send(Msg::Changed).is_err() {
                break;
            }
        }
        let _ = tx.send(Msg::Gone);
    });
    Ok(())
}

fn serve(rx: &mpsc::Receiver<Msg>, tx: &mpsc::Sender<Msg>, song: &Mutex<Option<Song>>, w: &Waker) -> zbus::Result<()> {
    let c = Builder::session()?.method_timeout(Duration::from_secs(2)).build()?;
    listen(&c, &format!("type='signal',path='{PATH}'"), tx.clone())?;
    listen(&c, "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'", tx.clone())?;
    loop {
        let old = song.lock().unwrap().clone();
        let s = look(&c, old.as_ref())?;
        let playing = s.as_ref().is_some_and(|s| s.playing);
        *song.lock().unwrap() = s;
        w.wake();
        let mut m = match rx.recv_timeout(if playing { AGAIN } else { Duration::from_secs(86_400) }) {
            Ok(m) => m,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => Msg::Gone,
        };
        let end = Instant::now() + Duration::from_millis(400);
        loop {
            match m {
                Msg::Gone => return Ok(()),
                Msg::Key(k) => {
                    let n = song.lock().unwrap().as_ref().map(|s| s.name.clone());
                    if let Some(Err(e)) = n.map(|n| proxy(&c, &n)?.call_method(k, &())) {
                        eprintln!("wmtape: {k}: {e}");
                    }
                }
                Msg::Changed => {}
            }
            // A new title comes as several signals in a row.
            match rx.recv_timeout(Duration::from_millis(80)) {
                Ok(n) => m = n,
                Err(_) => break,
            }
            if Instant::now() > end && matches!(m, Msg::Changed) {
                break;
            }
        }
    }
}

impl Player {
    pub fn new() -> (Player, mpsc::Receiver<Msg>) {
        let (tx, rx) = mpsc::channel();
        (Player { song: Arc::default(), tx }, rx)
    }
    /// Talks to the players away from the main thread: one that hangs must not stop the picture.
    pub fn start(&self, rx: mpsc::Receiver<Msg>, w: Waker) {
        let p = self.clone();
        std::thread::spawn(move || loop {
            if let Err(e) = serve(&rx, &p.tx, &p.song, &w) {
                eprintln!("wmtape: {e}");
            }
            *p.song.lock().unwrap() = None;
            w.wake();
            std::thread::sleep(Duration::from_secs(5));
            while rx.try_recv().is_ok() {}
        });
    }
    pub fn key(&self, k: &'static str) {
        let _ = self.tx.send(Msg::Key(k));
    }
}

#[test]
fn player() {
    let v: Vec<(String, String)> = [("a", "Stopped"), ("b", "Paused"), ("c", "Playing")].map(|(a, b)| (a.into(), b.into())).into();
    assert_eq!(choose(&[], "a"), None);
    assert_eq!(choose(&v, "a"), Some("c"));
    assert_eq!(choose(&v[..2], "a"), Some("a"));
    assert_eq!(choose(&v[..2], ""), Some("b"));
    let s = Song { name: "a".into(), playing: false, title: "".into(), artist: "".into(), length: 200.0, pos: 50.0, at: Instant::now(), rate: 1.0 };
    assert_eq!(s.part(), 0.25);
    let at = |sec: u64, pos: f64| Song { playing: true, pos, at: s.at + Duration::from_secs(sec), ..s.clone() };
    let a = at(0, 50.0);
    // twice as fast, as it should be, a jump ahead, a jump back, another title
    assert_eq!([speed(1.0, Some(&a), &at(2, 54.0)), speed(1.0, Some(&a), &at(2, 52.03)), speed(1.0, Some(&a), &at(2, 90.0))], [2.0, 1.0, 1.0]);
    assert_eq!([speed(1.0, Some(&a), &at(2, 10.0)), speed(0.0, None, &a), speed(1.5, None, &a)], [1.0, 1.0, 1.5]);
    assert_eq!(speed(1.0, Some(&a), &Song { title: "b".into(), ..at(2, 54.0) }), 1.0);
    assert_eq!(Song { length: 0.0, ..s }.part(), 0.0);
}
