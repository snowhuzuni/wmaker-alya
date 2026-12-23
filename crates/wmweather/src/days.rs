//! What a click unfolds: the weather of now in words and the next days as small moving pictures.
use crate::net::{Place, Weather};
use crate::scene::{self, Scene, Size};
use dockapp::date::{day_name, days, weekday};
use dockapp::paint::paint;
use dockapp::wmcommon::look::{menu_title_height, title, Look, TitleSpec};
use dockapp::wmcommon::prefs::{load_pixmap, Prefs};
use dockapp::wmcommon::texture::{bevel, Relief};
use dockapp::wmcommon::tr;
use dockapp::Image;

const PAD: i32 = 8;
const GAP: i32 = 6;
const N: i32 = 5;
const PW: i32 = scene::W as i32;
const PH: i32 = scene::H as i32;

pub struct Days {
    look: Look,
}

/// Degrees in the unit the user wants
pub fn degrees(c: f64, fahrenheit: bool) -> i32 {
    (if fahrenheit { c * 1.8 + 32.0 } else { c }).round() as i32
}

impl Days {
    pub fn new() -> Days {
        Days { look: Look::new(&Prefs::load()) }
    }
    fn line(&self) -> i32 {
        self.look.font.height + 4
    }
    pub fn size(&self) -> (i32, i32) {
        (N * PW + (N - 1) * GAP + 2 * PAD + 2, menu_title_height(&self.look) + 6 * self.line() + PH + 4 * PAD + 2)
    }
    pub fn draw(&self, o: &mut Image, place: &Place, w: &Weather, size: Size, f: bool, t: f64) {
        let (l, (pw, ph), th, line) = (&self.look, self.size(), menu_title_height(&self.look), self.line());
        o.fill(0, 0, pw, ph, 0xff000000);
        let text = l.title_font.shrink(&place.name, pw - 16);
        o.draw(&title(pw - 2, th, &TitleSpec { tex: &l.title_back, font: &l.title_font, color: l.title_color, text: &text, left: None, right: None }), 1, 1);
        let mut b = l.back.render(pw - 2, ph - th - 2, Relief::Flat, &load_pixmap);
        bevel(&mut b, Relief::Raised);
        o.draw(&b, 1, 1 + th);
        let unit = if f { "°F" } else { "°C" };
        let (x0, y0, inner) = (1 + PAD, 1 + th + PAD, pw - 2 - 2 * PAD);
        let wind = if f { format!("{:.0} mph", w.scene.wind / 1.609344) } else { format!("{:.0} km/h", w.scene.wind) };
        let now = [
            format!("{}, {} {unit}, {} {} {unit}", w.scene.name(), degrees(w.temp, f), tr("gefühlt", "feels like"), degrees(w.felt, f)),
            format!("{} {wind}, {} {:.0} %", tr("Wind", "Wind"), tr("Luftfeuchte", "humidity"), w.humidity),
        ];
        for (i, s) in now.iter().enumerate() {
            l.font.draw(o, x0, y0 + i as i32 * line, &l.font.shrink(s, inner), l.color);
        }
        let top = y0 + 2 * line + PAD;
        let at = |i: usize| x0 + i as i32 * (PW + GAP);
        let mid = |o: &mut Image, i: usize, y: i32, s: &str| {
            let s = l.font.shrink(s, PW + GAP);
            l.font.draw(o, at(i) + (PW - l.font.width(&s)) / 2, y, &s, l.color);
        };
        let v = || w.days.iter().take(N as usize).enumerate();
        paint(o, |p| {
            for (i, d) in v() {
                // The first one is today, the rest shows the day, not the night.
                let s = Scene { kind: d.kind, day: true, wind: 12.0 };
                p.at(at(i) as f64, (top + line) as f64, || p.inside((0.0, 0.0, scene::W, scene::H), 0.0, || scene::draw(p, &s, size, t + 1.7 * i as f64)));
            }
        });
        for (i, d) in v() {
            let (x, y) = (at(i), top + line);
            o.add_line(x - 1, y - 1, x + PW, y - 1, -70);
            o.add_line(x - 1, y, x - 1, y + PH, -70);
            o.add_line(x, y + PH, x + PW, y + PH, 70);
            o.add_line(x + PW, y, x + PW, y + PH - 1, 70);
            let name = if i == 0 { tr("Heute", "Today").to_string() } else { day_name(weekday(days(d.date))).chars().take(tr("2", "3").parse().unwrap_or(2)).collect() };
            mid(o, i, top, &name);
            mid(o, i, y + PH + 4, &format!("{}°/{}°", degrees(d.high, f), degrees(d.low, f)));
            if let Some(r) = d.wet {
                mid(o, i, y + PH + 4 + line, &format!("{r:.0} %"));
            }
        }
        let foot = format!("{} {}, Open-Meteo.com", tr("Stand", "As of"), w.time);
        l.font.draw(o, x0, ph - 2 - PAD - l.font.height, &l.font.shrink(&foot, inner), l.disabled);
    }
}
