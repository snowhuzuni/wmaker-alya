//! wmclock: the NEXTSTEP clock. Rust/Wayland port of wmclock 1.0.16.
use dockapp::{App, Event, Image, PaneEvent};
use std::time::Duration;
mod calendar;
mod langs;
use calendar::Calendar;

struct Clock {
    led: Image,
    date: Image,
    mask: Image,
    week: Image,
    month: Image,
    h12: bool,
    blink: bool,
    year: bool,
    exec: Option<String>,
    /// shown as long as it is unfolded
    cal: Option<Calendar>,
    unfold: bool,
}

fn today() -> dockapp::date::Date {
    let t = now().0;
    (t.tm_year + 1900, t.tm_mon + 1, t.tm_mday)
}

fn now() -> (libc::tm, u32) {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let t = d.as_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers refer to live locals.
    unsafe { libc::localtime_r(&t, &mut tm) };
    (tm, d.subsec_millis())
}

/// Replaces the two LED colours (bright '+' and dim '@', which is half as bright).
fn recolor(xpm: &str, c: &str) -> Option<String> {
    let v = dockapp::wmcommon::image::color(c)?;
    let dim = (v >> 1) & 0x7f7f7f;
    Some(xpm.replace("#00DF00", &format!("#{:06X}", v & 0xffffff)).replace("#004300", &format!("#{dim:06X}")))
}

impl App for Clock {
    fn tick(&mut self, o: &mut Image) -> Duration {
        let (t, ms) = now();
        *o = Image::new(64, 64, 0);
        o.copy(&self.mask, 0, 0, 54, 57, 5, 4);
        // Positions are xPosUnshaped/yPosUnshaped; the time positions depend on the mode.
        let p = if self.h12 && !self.year { [5, 14, 24, 28, 37] } else { [4, 8, 17, 22, 31] };
        let (ox, y) = (5, 7);
        let mut digit = |n: i32, x: i32| o.copy(&self.led, 9 * n, 0, 9, 11, ox + x, y);
        if self.year {
            let yr = t.tm_year + 1900;
            for (i, d) in [1000, 100, 10, 1].iter().enumerate() {
                digit(yr / d % 10, [4, 13, 24, 33][i]);
            }
        } else if self.h12 {
            let h = if t.tm_hour % 12 == 0 { 12 } else { t.tm_hour % 12 };
            digit(h % 10, p[0] + 5);
            digit(t.tm_min / 10, p[2]);
            digit(t.tm_min % 10, p[2] + 9);
            if h > 9 {
                o.copy(&self.led, 13, 0, 5, 11, ox + p[0], y);
            }
            let (sx, w) = if t.tm_hour < 12 { (94, 12) } else { (107, 11) };
            o.copy(&self.led, sx, 5, w, 6, 45, y + 5);
        } else {
            digit(t.tm_hour / 10, p[0]);
            digit(t.tm_hour % 10, p[0] + 9);
            digit(t.tm_min / 10, p[3] + 3);
            digit(t.tm_min % 10, p[3] + 12);
        }
        if !self.year && (!self.blink || ms < 500) {
            o.copy(&self.led, 90, 0, 3, 11, ox + if self.h12 { p[2] - 4 } else { p[3] }, y);
        }
        o.copy(&self.week, 0, 6 * ((t.tm_wday + 6) % 7), 21, 6, 21, 25);
        let d = t.tm_mday;
        if d > 9 {
            o.copy(&self.date, 9 * ((d / 10 + 9) % 10), 0, 9, 13, 21, 34);
            o.copy(&self.date, 9 * ((d % 10 + 9) % 10), 0, 9, 13, 31, 34);
        } else {
            o.copy(&self.date, 9 * (d - 1), 0, 9, 13, 26, 34);
        }
        o.copy(&self.month, 0, 6 * t.tm_mon, 22, 6, 19, 49);
        Duration::from_millis(if self.blink { 500 - ms as u64 % 500 } else { 1000 * (60 - t.tm_sec.min(59)) as u64 - ms as u64 + 5 })
    }
    fn event(&mut self, e: Event) -> bool {
        match (e, &self.exec) {
            (Event::Press(..), Some(c)) => {
                dockapp::spawn(c);
            }
            (Event::Press(1, ..), None) => {
                self.unfold = true;
                return true;
            }
            _ => {}
        }
        false
    }
    fn pane(&mut self) -> Option<(i32, i32)> {
        std::mem::take(&mut self.unfold).then(|| self.cal.insert(Calendar::new(today())).size())
    }
    fn pane_draw(&mut self, o: &mut Image) {
        if let Some(c) = &self.cal {
            c.draw(o, today());
        }
    }
    fn pane_event(&mut self, e: PaneEvent) -> bool {
        let Some(c) = &mut self.cal else { return false };
        match e {
            PaneEvent::Press(1, x, y) => c.press(x, y, today()),
            PaneEvent::Press(..) => {}
            PaneEvent::Wheel(d) => c.wheel(d),
            PaneEvent::Key(k) => return c.key(k, today()),
        }
        true
    }
}

fn main() {
    let usage = "wmclock [-12|-24] [-year] [-noblink] [-led <colour>] [-exe <command>] [-lang <language>]";
    let code = match dockapp::wmcommon::desktop::lang().as_str() {
        "de" => "german",
        "fr" => "french",
        "es" => "spanish",
        "it" => "italian",
        "nl" => "dutch",
        "pl" => "polish",
        "pt" => "portuguese",
        "ru" => "russian",
        "sv" => "swedish",
        "da" => "danish",
        "cs" => "czech",
        "hr" => "croatian",
        "hu" => "hungarian",
        "nb" | "nn" | "no" => "norwegian",
        "sl" => "slovene",
        "uk" => "ukrainian",
        "br" => "breton",
        "id" => "indonesian",
        _ => "english",
    };
    let (mut lang, mut led) = (code.to_string(), include_str!("../data/led.xpm").to_string());
    let (mut h12, mut blink, mut year, mut exec) = (false, true, false, None);
    for (k, v) in dockapp::args(usage, &["-12", "-24", "-year", "-noblink"], &["-led", "-exe", "-lang"]) {
        match k.as_str() {
            "-12" => h12 = true,
            "-24" => h12 = false,
            "-year" => year = true,
            "-noblink" => blink = false,
            "-led" => match recolor(include_str!("../data/led.xpm"), &v) {
                Some(l) => led = l,
                None => eprintln!("wmclock: unknown colour {v}"),
            },
            "-exe" => exec = Some(v),
            _ => lang = v,
        }
    }
    let Some(l) = langs::LANGS.iter().find(|l| l.0 == lang) else {
        eprintln!("wmclock: unknown language {lang}; known: {}", langs::LANGS.iter().map(|l| l.0).collect::<Vec<_>>().join(", "));
        std::process::exit(2);
    };
    let x = |s: &str| Image::from_xpm(s).expect("built-in pixmap");
    let app =
        Clock { led: x(&led), date: x(include_str!("../data/date.xpm")), mask: x(include_str!("../data/mask.xpm")), week: x(l.1), month: x(l.2), h12, blink, year, exec, cal: None, unfold: false };
    dockapp::main("wmclock", app);
}
