//! wmweather: the weather of a town as a small moving picture. A click unfolds the next days, the right button opens the menu.
use dockapp::paint::paint;
use dockapp::wmcommon::{text::Font, tr};
use dockapp::{App, Event, Image, Item, PaneEvent, Settings, Waker, Window};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use wings::Keysym;
mod days;
mod net;
mod scene;
mod town;
use days::{degrees, Days};
use net::{Place, Weather};
use scene::{Scene, Size, ALL, SIZES};

const TOWN: i32 = 1;
const NOW: i32 = 2;
const UNIT: i32 = 3;
const REAL: i32 = 4;
const TOUR: i32 = 5;
const NIGHT: i32 = 6;
const REAL_SIZE: i32 = 7;
/// and on, one for each size
const SIZE: i32 = 50;
/// and on, one for each scene
const TEST: i32 = 100;

const GREEN: u32 = 0xff00df00;
const FRAME: Duration = Duration::from_millis(80);
const FRESH: Duration = Duration::from_secs(15 * 60);
/// Older weather is not shown any more.
const STALE: Duration = Duration::from_secs(3 * 3600);
/// Seconds for each scene when all of them pass by
const TURN: f64 = 6.0;

#[derive(Clone, Copy, PartialEq)]
enum Test {
    One(usize),
    /// all of them, since this second
    Tour(f64),
}

type Answer = (Place, Result<Weather, String>);

struct Tile {
    led: Image,
    font: Font,
    set: Settings,
    place: Option<Place>,
    /// with the time it was fetched; the wall clock goes on while the computer sleeps
    weather: Option<(Weather, SystemTime)>,
    /// when to ask again, None: as soon as possible
    due: Option<SystemTime>,
    fails: u32,
    busy: bool,
    jobs: Option<mpsc::Sender<Place>>,
    answer: Arc<Mutex<Option<Answer>>>,
    test: Option<Test>,
    night: bool,
    /// another size than that of the place, for tests
    size: Option<Size>,
    began: Instant,
    ask: bool,
    unfold: bool,
    pane: Option<Days>,
    town: Window,
    /// the window for the place was opened and may have changed it
    choosing: bool,
}

impl Tile {
    fn clock(&self) -> f64 {
        // A picture that stands still shows the sun, the bolt and the flakes as well.
        if self.set.motion {
            self.began.elapsed().as_secs_f64()
        } else {
            0.12
        }
    }
    fn fahrenheit(&self) -> bool {
        self.set.text("Fahrenheit") == "YES"
    }
    fn size(&self) -> Size {
        self.size.unwrap_or(Size::of(self.place.as_ref().map_or(0, |p| p.people)))
    }
    fn choose(&mut self) {
        self.town.open(&["--place"]);
        self.choosing = true;
    }
    /// The number of the scene that is being tested
    fn testing(&self) -> Option<usize> {
        self.test.map(|t| match t {
            Test::One(i) => i,
            Test::Tour(from) => ((self.began.elapsed().as_secs_f64() - from) / TURN) as usize % ALL.len(),
        })
    }
    /// The settings may have been changed by the other window.
    fn reload(&mut self) {
        self.set = Settings::load("wmweather");
        let p = Place::read(&self.set.text("Place"));
        if p != self.place {
            (self.place, self.weather, self.due, self.fails) = (p, None, None, 0);
        }
    }
    /// Takes an answer and asks for the next one.
    fn fetch(&mut self) {
        let now = SystemTime::now();
        if let Some((p, r)) = self.answer.lock().unwrap().take() {
            self.busy = false;
            // Else it is about the town before.
            if Some(&p) == self.place.as_ref() {
                let wait = match r {
                    Ok(w) => {
                        (self.weather, self.fails) = (Some((w, now)), 0);
                        FRESH
                    }
                    Err(e) => {
                        if self.fails == 0 {
                            eprintln!("wmweather: {e}");
                        }
                        self.fails += 1;
                        // Soon at first: after logging in the network is often not there yet.
                        FRESH.min(Duration::from_secs(10 << self.fails.min(7)))
                    }
                };
                self.due = Some(now + wait);
            }
        }
        if self.weather.as_ref().is_some_and(|(_, t)| now.duration_since(*t).is_ok_and(|d| d > STALE)) {
            self.weather = None;
        }
        // A clock that was set back must not stop it for long.
        let due = self.due.is_none_or(|d| now >= d || d.duration_since(now).is_ok_and(|w| w > FRESH));
        if let (true, false, Some(p), Some(j)) = (due, self.busy, &self.place, &self.jobs) {
            self.busy = j.send(p.clone()).is_ok();
        }
    }
    /// Temperature in glowing digits
    fn number(&self, o: &mut Image, v: i32) {
        let digits = v.unsigned_abs().min(999).to_string();
        let w = digits.len() as i32 * 9 + 13 + if v < 0 { 7 } else { 0 };
        let mut x = 4 + (56 - w) / 2;
        if v < 0 {
            o.fill(x, 53, 5, 1, GREEN);
            x += 7;
        }
        for d in digits.bytes() {
            o.copy(&self.led, 9 * (d - b'0') as i32, 0, 9, 11, x, 48);
            x += 9;
        }
        for (a, b, w, h) in [(1, 0, 1, 1), (0, 1, 1, 1), (2, 1, 1, 1), (1, 2, 1, 1)] {
            o.fill(x + 1 + a, 48 + b, w, h, GREEN);
        }
        let bars: &[(i32, i32, i32, i32)] = if self.fahrenheit() { &[(1, 0, 5, 1), (0, 1, 1, 10), (1, 5, 4, 1)] } else { &[(1, 0, 5, 1), (0, 1, 1, 9), (1, 10, 5, 1)] };
        for &(a, b, w, h) in bars {
            o.fill(x + 6 + a, 48 + b, w, h, GREEN);
        }
    }
    fn words(&self, o: &mut Image, s: &str) {
        let s = self.font.shrink(s, 54);
        self.font.draw(o, 4 + (56 - self.font.width(&s)) / 2, 47 + (13 - self.font.height) / 2, &s, GREEN);
    }
}

impl App for Tile {
    fn start(&mut self, w: Waker) {
        let (tx, rx) = mpsc::channel::<Place>();
        self.jobs = Some(tx);
        let answer = self.answer.clone();
        std::thread::spawn(move || {
            for p in rx {
                let r = net::weather(&p);
                *answer.lock().unwrap() = Some((p, r));
                w.wake();
            }
        });
    }
    fn tick(&mut self, o: &mut Image) -> Duration {
        if self.choosing {
            self.choosing = self.town.is_open();
            self.reload();
        }
        self.fetch();
        *o = Image::new(64, 64, 0);
        for (y, h) in [(4, 42), (47, 13)] {
            o.fill(4, y, 56, h, 0xff000000);
            o.fill(3, y - 1, 58, 1, 0xff303030);
            o.fill(3, y - 1, 1, h + 2, 0xff303030);
            o.fill(4, y + h, 57, 1, 0xffc0c0c0);
            o.fill(60, y, 1, h + 1, 0xffc0c0c0);
        }
        let t = self.clock();
        let test = self.testing().map(|i| Scene::test(i, !self.night));
        let real = self.weather.as_ref().map(|w| w.0.scene);
        paint(o, |p| {
            p.inside((4.0, 4.0, scene::W, scene::H), 0.0, || {
                p.at(4.0, 4.0, || match test.or(real) {
                    Some(s) => scene::draw(p, &s, self.size(), t),
                    None if self.place.is_none() => scene::pin(p, t),
                    None => scene::nothing(p),
                })
            })
        });
        match &self.weather {
            // Never a temperature under weather that is not real
            _ if test.is_some() => self.words(o, "TEST"),
            Some((w, _)) => self.number(o, degrees(w.temp, self.fahrenheit())),
            None if self.place.is_none() => self.words(o, tr("Ort?", "Place?")),
            None if self.fails > 0 => self.words(o, "offline"),
            None => self.words(o, "…"),
        }
        let moves = test.is_some() || real.is_some() || self.place.is_none();
        let mut wait = match self.test {
            _ if self.set.motion && moves => FRAME,
            Some(Test::Tour(_)) => Duration::from_millis(500),
            _ => Duration::from_secs(60),
        };
        if self.choosing {
            wait = wait.min(Duration::from_millis(400));
        }
        // An answer wakes it, a failed try is repeated in time.
        match self.due.and_then(|d| d.duration_since(SystemTime::now()).ok()) {
            Some(d) if self.place.is_some() && !self.busy => wait.min(d.max(Duration::from_millis(50))),
            _ => wait,
        }
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(1, ..) if self.place.is_none() => self.choose(),
            Event::Press(1, ..) if self.weather.is_some() => self.unfold = true,
            Event::Press(1, ..) => self.due = None,
            // The middle one, too: older versions of the window manager keep the right one for themselves.
            Event::Release(2 | 3, ..) => self.ask = true,
            Event::Wheel(d, ..) => {
                let Some(i) = self.testing() else { return false };
                self.test = Some(Test::One((i as i32 + d.signum()).rem_euclid(ALL.len() as i32) as usize));
            }
            _ => return false,
        }
        true
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        if !std::mem::take(&mut self.ask) {
            return None;
        }
        let row = |id, text: &str, mark| Item { id, text: text.into(), enabled: true, mark, sub: vec![] };
        let off = |text: &str| Item { text: text.into(), ..Default::default() };
        let tick = |on| Some(if on { 'x' } else { ' ' });
        let dot = |on| Some(if on { 'o' } else { ' ' });
        let one = if let Some(Test::One(i)) = self.test { Some(i) } else { None };
        let mut sub = vec![
            row(REAL, tr("Echtes Wetter", "Real weather"), dot(self.test.is_none())),
            row(TOUR, tr("Alle nacheinander", "One after another"), dot(matches!(self.test, Some(Test::Tour(_))))),
        ];
        for i in 0..ALL.len() {
            sub.push(row(TEST + i as i32, Scene::test(i, !self.night).name(), dot(one == Some(i))));
        }
        sub.push(row(NIGHT, tr("Bei Nacht", "At night"), tick(self.night)));
        sub.push(off(tr("Mausrad: blättern", "Wheel: next one")));
        let mut sizes = vec![row(REAL_SIZE, tr("Wie der Ort", "As the place is"), dot(self.size.is_none()))];
        for (i, (_, s)) in SIZES.into_iter().enumerate() {
            sizes.push(row(SIZE + i as i32, s.name(), dot(self.size == Some(s))));
        }
        let v = vec![
            row(TOWN, tr("Stadt oder Ort eingeben…", "Enter a town or place…"), None),
            Item { enabled: self.place.is_some(), ..row(NOW, tr("Jetzt aktualisieren", "Update now"), None) },
            Item { sub: sizes, ..row(0, tr("Ortsgröße testen", "Test the size of the place"), None) },
            Item { sub, ..row(0, tr("Animationen testen", "Test the animations"), None) },
            row(UNIT, "Fahrenheit", tick(self.fahrenheit())),
            self.set.item(),
            off(tr("Daten: Open-Meteo.com", "Data: Open-Meteo.com")),
        ];
        Some((self.place.as_ref().map_or(tr("Wetter", "Weather"), |p| p.short()).into(), v))
    }
    fn chosen(&mut self, id: Option<i32>) {
        self.reload();
        if self.set.chosen(id) {
            return;
        }
        match id {
            Some(TOWN) => self.choose(),
            Some(NOW) => self.due = None,
            Some(UNIT) => {
                let v = if self.fahrenheit() { "NO" } else { "YES" };
                self.set.set("Fahrenheit", v);
            }
            Some(REAL) => self.test = None,
            Some(TOUR) => self.test = Some(Test::Tour(self.began.elapsed().as_secs_f64())),
            Some(NIGHT) => {
                self.night = !self.night;
                // Only there it can be seen.
                self.test = self.test.or(Some(Test::One(0)));
            }
            Some(REAL_SIZE) => self.size = None,
            Some(i) if (SIZE..TEST).contains(&i) => {
                self.size = SIZES.get((i - SIZE) as usize).map(|s| s.1);
                // There is no picture yet without weather.
                if self.weather.is_none() {
                    self.test = self.test.or(Some(Test::One(0)));
                }
            }
            Some(i) if i >= TEST => self.test = Some(Test::One((i - TEST) as usize)),
            _ => {}
        }
    }
    fn pane(&mut self) -> Option<(i32, i32)> {
        std::mem::take(&mut self.unfold).then(|| self.pane.insert(Days::new()).size())
    }
    fn pane_draw(&mut self, o: &mut Image) {
        if let (Some(d), Some(p), Some((w, _))) = (&self.pane, &self.place, &self.weather) {
            d.draw(o, p, w, self.size(), self.fahrenheit(), self.clock());
        }
    }
    fn pane_event(&mut self, e: PaneEvent) -> bool {
        !matches!(e, PaneEvent::Key(Keysym::Escape | Keysym::Return | Keysym::KP_Enter))
    }
}

fn main() {
    let words: Vec<&str> = ALL.iter().map(|a| a.0).collect();
    let usage = format!(
        "wmweather [--scene <name>|all] [--night] [--size <name>]\n  a click shows the next days, the right button opens the menu\n  --place   only the window for the place\n  --scene   test an animation: {}\n  --night   the same at night\n  --size    test the size of the place: {}",
        words.join(", "),
        SIZES.map(|s| s.0).join(", ")
    );
    let (mut test, mut night, mut size) = (None, false, None);
    for (k, v) in dockapp::args(&usage, &["--place", "--night"], &["--scene", "--size"]) {
        match k.as_str() {
            "--place" => return town::run(),
            "--night" => night = true,
            "--size" => match SIZES.iter().find(|s| s.0 == v) {
                Some(s) => size = Some(s.1),
                None => {
                    eprintln!("wmweather: no such size: {v}\n{usage}");
                    std::process::exit(2);
                }
            },
            _ if v == "all" => test = Some(Test::Tour(0.0)),
            _ => match words.iter().position(|w| *w == v) {
                Some(i) => test = Some(Test::One(i)),
                None => {
                    eprintln!("wmweather: no such scene: {v}\n{usage}");
                    std::process::exit(2);
                }
            },
        }
    }
    let set = Settings::load("wmweather");
    let place = Place::read(&set.text("Place"));
    dockapp::main(
        "wmweather",
        Tile {
            led: Image::from_xpm(include_str!("../../wmclock/data/led.xpm")).expect("built-in pixmap"),
            font: Font::parse("Sans:pixelsize=9"),
            set,
            place,
            weather: None,
            due: None,
            fails: 0,
            busy: false,
            jobs: None,
            answer: Arc::default(),
            test: test.or(night.then_some(Test::One(0))),
            night,
            size,
            began: Instant::now(),
            ask: false,
            unfold: false,
            pane: None,
            town: Window::default(),
            choosing: false,
        },
    );
}
