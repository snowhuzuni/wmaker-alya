//! What a click unfolds: the moons of a month, the phase of today and the next full and new moon.
use crate::{disc, local, sky};
use dockapp::date::{arrow_title, date, day_name, days, month_name, sunday_first, weekday, Date};
use dockapp::wmcommon::look::{menu_title_height, Look};
use dockapp::wmcommon::prefs::{load_pixmap, Prefs};
use dockapp::wmcommon::texture::{bevel, Relief};
use dockapp::wmcommon::tr;
use dockapp::{Image, Keysym};

const PAD: i32 = 8;
const MOON: i32 = 20;
const NIGHT: u32 = 0xff05070d;

pub struct Month {
    look: Look,
    year: i32,
    month: i32,
    sunday: bool,
}

/// The four moments have their day; between them the moon waxes or wanes. `t` in Unix seconds.
pub fn name(t: f64) -> &'static str {
    let from = t - local(t).1 as f64;
    match sky::quarter(from, from + 86400.0) {
        Some(0) => tr("Neumond", "New moon"),
        Some(1) => tr("Erstes Viertel", "First quarter"),
        Some(2) => tr("Vollmond", "Full moon"),
        Some(_) => tr("Letztes Viertel", "Last quarter"),
        None => match sky::phase(t) {
            p if p < 90.0 => tr("Zunehmende Sichel", "Waxing crescent"),
            p if p < 180.0 => tr("Zunehmender Mond", "Waxing gibbous"),
            p if p < 270.0 => tr("Abnehmender Mond", "Waning gibbous"),
            _ => tr("Abnehmende Sichel", "Waning crescent"),
        },
    }
}

/// "Do, 24. Dezember, 02:28"
fn moment(t: f64) -> String {
    let (d, s) = local(t);
    let wd: String = day_name(weekday(days(d))).chars().take(tr("2", "3").parse().unwrap_or(2)).collect();
    let (h, m) = (s / 3600, s / 60 % 60);
    if tr("de", "en") == "de" {
        format!("{wd}, {}. {}, {h:02}:{m:02}", d.2, month_name(d.1))
    } else {
        format!("{wd}, {} {}, {h:02}:{m:02}", month_name(d.1), d.2)
    }
}

impl Month {
    pub fn new((year, month, _): Date) -> Month {
        Month { look: Look::new(&Prefs::load()), year, month, sunday: sunday_first() }
    }
    fn cell(&self) -> (i32, i32) {
        ((MOON + 14).max(self.look.font.width("00") + 8), MOON + self.look.font.height + 7)
    }
    fn line(&self) -> i32 {
        self.look.font.height + 5
    }
    pub fn size(&self) -> (i32, i32) {
        let (cw, ch) = self.cell();
        (7 * cw + 2 * PAD + 2, menu_title_height(&self.look) + self.line() + 6 * ch + 3 * self.line() + 3 * PAD + 2)
    }
    fn go(&mut self, months: i32) {
        let n = (self.year * 12 + self.month - 1 + months).clamp(1900 * 12, 2199 * 12 + 11);
        (self.year, self.month) = (n.div_euclid(12), n.rem_euclid(12) + 1);
    }
    fn home(&mut self, today: Date) {
        (self.year, self.month) = (today.0, today.1);
    }
    /// The arrows change the month, its name leads back to today.
    pub fn press(&mut self, x: i32, y: i32, today: Date) {
        let (th, w) = (menu_title_height(&self.look), self.size().0);
        match x {
            _ if y > th => {}
            x if x <= th => self.go(-1),
            x if x >= w - th - 1 => self.go(1),
            _ => self.home(today),
        }
    }
    pub fn wheel(&mut self, d: i32) {
        self.go(d);
    }
    /// Returns false for the keys that close it.
    pub fn key(&mut self, k: Keysym, today: Date) -> bool {
        match k {
            Keysym::Escape | Keysym::Return | Keysym::KP_Enter => return false,
            Keysym::Left | Keysym::Page_Up => self.go(-1),
            Keysym::Right | Keysym::Page_Down => self.go(1),
            Keysym::Up => self.go(-12),
            Keysym::Down => self.go(12),
            Keysym::Home => self.home(today),
            _ => {}
        }
        true
    }

    pub fn draw(&self, o: &mut Image, t: f64, south: bool) {
        let (l, (w, h), (cw, ch)) = (&self.look, self.size(), self.cell());
        let th = menu_title_height(l);
        let (today, secs) = local(t);
        o.fill(0, 0, w, h, 0xff000000);
        arrow_title(o, l, w, &format!("{} {}", month_name(self.month), self.year));
        let mut b = l.back.render(w - 2, h - th - 2, Relief::Flat, &load_pixmap);
        bevel(&mut b, Relief::Raised);
        o.draw(&b, 1, 1 + th);

        let (x0, y0) = (1 + PAD, 1 + th + PAD);
        let off = i32::from(self.sunday);
        for i in 0..7 {
            let name: String = day_name((i - off).rem_euclid(7)).chars().take(2).collect();
            l.font.draw(o, x0 + i * cw + (cw - l.font.width(&name)) / 2, y0, &name, l.color);
        }
        // The night behind the moons, let into the plate
        let top = y0 + self.line();
        o.fill(x0, top, 7 * cw, 6 * ch, NIGHT);
        o.add_line(x0 - 1, top - 1, x0 + 7 * cw, top - 1, -70);
        o.add_line(x0 - 1, top, x0 - 1, top + 6 * ch, -70);
        o.add_line(x0, top + 6 * ch, x0 + 7 * cw, top + 6 * ch, 70);
        o.add_line(x0 + 7 * cw, top, x0 + 7 * cw, top + 6 * ch - 1, 70);
        let first = days((self.year, self.month, 1));
        let start = first - (weekday(first) + off) % 7;
        for i in 0..42 {
            let d = date(start + i);
            if d.1 != self.month {
                continue;
            }
            let (x, y) = (x0 + i % 7 * cw, top + i / 7 * ch);
            // midnight of that day here; an hour of summer time does not show
            let from = t - secs as f64 + (start + i - days(today)) as f64 * 86400.0;
            disc::draw(o, (x + (cw - MOON) / 2, y + 4), MOON, sky::phase(from + 43200.0), south);
            let c = if sky::quarter(from, from + 86400.0).is_some() { 0xffffd75f } else { 0xff9aa0ac };
            let n = d.2.to_string();
            l.font.draw(o, x + (cw - l.font.width(&n)) / 2, y + MOON + 5, &n, c);
            if d == today {
                o.rect(x + 1, y + 1, cw - 2, ch - 2, 0xff00df00);
            }
        }
        let mut next = [(sky::next(t, sky::FULL), tr("Vollmond", "Full moon")), (sky::next(t, sky::NEW), tr("Neumond", "New moon"))];
        next.sort_by(|a, b| a.0.total_cmp(&b.0));
        let now = format!("{}, {:.0} %", name(t), sky::lit(sky::phase(t)) * 100.0);
        let y = top + 6 * ch + PAD;
        for (i, s) in std::iter::once(now).chain(next.map(|(t, n)| format!("{n}: {}", moment(t)))).enumerate() {
            l.font.draw(o, x0, y + i as i32 * self.line(), &l.font.shrink(&s, 7 * cw), l.color);
        }
    }
}
