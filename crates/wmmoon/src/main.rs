//! wmmoon: the moon as it stands tonight. A click unfolds the month.
use dockapp::date::{date, Date};
use dockapp::wmcommon::tr;
use dockapp::{App, Event, Image, Item, PaneEvent, Settings, MOTION};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
mod disc;
mod month;
mod sky;
use month::Month;

const SOUTH: i32 = 1;
const BRIGHT: u32 = 0xff00df00;
/// Place and how bright; they stay clear of the disc.
const STARS: [(i32, i32, u32); 11] =
    [(8, 9, 200), (14, 16, 110), (7, 24, 150), (9, 38, 220), (16, 42, 120), (50, 8, 230), (56, 14, 130), (54, 22, 100), (57, 31, 190), (52, 41, 140), (46, 43, 90)];

/// Day here and seconds since its midnight
fn local(t: f64) -> (Date, i32) {
    let s = t.floor() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers refer to live locals.
    if unsafe { libc::localtime_r(&s, &mut tm) }.is_null() {
        return (date(s.div_euclid(86400) as i32), s.rem_euclid(86400) as i32);
    }
    ((tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday), tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec)
}

struct Moon {
    led: Image,
    /// another time than now, for tests
    fixed: Option<f64>,
    began: Instant,
    set: Settings,
    ask: bool,
    unfold: bool,
    /// shown as long as it is unfolded
    month: Option<Month>,
}

impl Moon {
    fn now(&self) -> f64 {
        self.fixed.unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64())
    }
    fn south(&self) -> bool {
        self.set.text("South") == "YES"
    }
}

impl App for Moon {
    fn tick(&mut self, o: &mut Image) -> Duration {
        let phase = sky::phase(self.now());
        *o = Image::new(64, 64, 0);
        for (y, h) in [(4, 42), (47, 13)] {
            o.fill(4, y, 56, h, 0xff000000);
            o.fill(3, y - 1, 58, 1, 0xff303030);
            o.fill(3, y - 1, 1, h + 2, 0xff303030);
            o.fill(4, y + h, 57, 1, 0xffc0c0c0);
            o.fill(60, y, 1, h + 1, 0xffc0c0c0);
        }
        let beat = if self.set.motion { self.began.elapsed().as_secs() } else { 0 };
        for (i, (x, y, v)) in STARS.into_iter().enumerate() {
            // Every second another one is dim.
            let v = if self.set.motion && beat * 7 % STARS.len() as u64 == i as u64 { v / 3 } else { v };
            o.put(x, y, 0xff000000 | v << 16 | v << 8 | v);
        }
        disc::draw(o, (13, 6), 38, phase, self.south());
        let n = (sky::lit(phase) * 100.0).round() as i32;
        for (i, d) in [100, 10, 1].into_iter().enumerate() {
            if n >= d || d == 1 {
                o.copy(&self.led, 9 * (n / d % 10), 0, 9, 11, 7 + 9 * i as i32, 48);
            }
        }
        // percent sign
        for (x, y, w, h) in [(37, 50, 2, 2), (42, 55, 2, 2), (42, 50, 1, 1), (41, 51, 1, 2), (40, 53, 1, 1), (39, 54, 1, 2), (38, 56, 1, 1)] {
            o.fill(x, y, w, h, BRIGHT);
        }
        // more or less from day to day
        o.fill(49, 53, 7, 1, BRIGHT);
        if phase < 180.0 {
            o.fill(52, 50, 1, 7, BRIGHT);
        }
        if self.set.motion {
            Duration::from_millis(1000 - self.began.elapsed().subsec_millis() as u64)
        } else {
            Duration::from_secs(600)
        }
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(1, ..) => self.unfold = true,
            Event::Release(3, ..) => self.ask = true,
            _ => return false,
        }
        true
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        if !std::mem::take(&mut self.ask) {
            return None;
        }
        let row = |id, text: &str, on| Item { id, text: text.into(), enabled: true, mark: Some(if on { 'x' } else { ' ' }), sub: vec![] };
        let v = vec![row(SOUTH, tr("Südhalbkugel", "Southern hemisphere"), self.south()), row(MOTION, tr("Sterne funkeln", "Twinkling stars"), self.set.motion)];
        Some((tr("Mond", "Moon").into(), v))
    }
    fn chosen(&mut self, id: Option<i32>) {
        if !self.set.chosen(id) && id == Some(SOUTH) {
            let v = if self.south() { "NO" } else { "YES" };
            self.set.set("South", v);
        }
    }
    fn pane(&mut self) -> Option<(i32, i32)> {
        let t = self.now();
        std::mem::take(&mut self.unfold).then(|| self.month.insert(Month::new(local(t).0)).size())
    }
    fn pane_draw(&mut self, o: &mut Image) {
        if let Some(m) = &self.month {
            m.draw(o, self.now(), self.south());
        }
    }
    fn pane_event(&mut self, e: PaneEvent) -> bool {
        let today = local(self.now()).0;
        let Some(m) = &mut self.month else { return false };
        match e {
            PaneEvent::Press(1, x, y) => m.press(x, y, today),
            PaneEvent::Press(..) => {}
            PaneEvent::Wheel(d) => m.wheel(d),
            PaneEvent::Key(k) => return m.key(k, today),
        }
        true
    }
}

fn main() {
    let usage = "wmmoon [--time <seconds since 1970>]\n  a click shows the month, the right button opens the menu";
    let mut fixed = None;
    for (_, v) in dockapp::args(usage, &[], &["--time"]) {
        fixed = v.parse().ok();
        if fixed.is_none() {
            eprintln!("wmmoon: not a time: {v}");
            std::process::exit(2);
        }
    }
    let led = Image::from_xpm(include_str!("../../wmclock/data/led.xpm")).expect("built-in pixmap");
    dockapp::main("wmmoon", Moon { led, fixed, began: Instant::now(), set: Settings::load("wmmoon"), ask: false, unfold: false, month: None });
}
