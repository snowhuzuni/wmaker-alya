//! The calendar that a click on the clock unfolds: one month, in the look of the menus.
use dockapp::date::{arrow_title, date, day_name, days, month_name, sunday_first, week, weekday, Date};
use dockapp::wmcommon::look::{menu_title_height, Look};
use dockapp::wmcommon::prefs::{load_pixmap, Prefs};
use dockapp::wmcommon::texture::{bevel, Relief};
use dockapp::wmcommon::tr;
use dockapp::{Image, Keysym};

const BLACK: u32 = 0xff000000;
const PAD: i32 = 8;

pub struct Calendar {
    look: Look,
    year: i32,
    month: i32,
    sunday: bool,
}

impl Calendar {
    pub fn new((year, month, _): Date) -> Calendar {
        Calendar { look: Look::new(&Prefs::load()), year, month, sunday: sunday_first() }
    }
    fn cell(&self) -> (i32, i32) {
        (self.look.font.width("00") + 14, self.look.font.height + 6)
    }
    /// Width of the column with the week numbers
    fn weeks(&self) -> i32 {
        if self.sunday {
            0
        } else {
            self.cell().0 + 4
        }
    }
    pub fn size(&self) -> (i32, i32) {
        let (cw, ch) = self.cell();
        (self.weeks() + 7 * cw + 2 * PAD + 2, menu_title_height(&self.look) + 8 * ch + 2 * PAD + 8)
    }
    fn go(&mut self, months: i32) {
        let n = (self.year * 12 + self.month - 1 + months).clamp(12, 9999 * 12 + 11);
        (self.year, self.month) = (n.div_euclid(12), n.rem_euclid(12) + 1);
    }
    /// The arrows change the month, its name and the line with the date lead back to today.
    pub fn press(&mut self, x: i32, y: i32, today: Date) {
        let (th, (w, h)) = (menu_title_height(&self.look), self.size());
        if y <= th {
            match x {
                x if x <= th => self.go(-1),
                x if x >= w - th - 1 => self.go(1),
                _ => (self.year, self.month) = (today.0, today.1),
            }
        } else if y >= h - PAD - self.cell().1 - 2 {
            (self.year, self.month) = (today.0, today.1);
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
            Keysym::Home => (self.year, self.month) = (today.0, today.1),
            _ => {}
        }
        true
    }

    pub fn draw(&self, o: &mut Image, today: Date) {
        let (l, (w, h), (cw, ch)) = (&self.look, self.size(), self.cell());
        let th = menu_title_height(l);
        o.fill(0, 0, w, h, BLACK);
        let text = format!("{} {}", month_name(self.month), self.year);
        arrow_title(o, l, w, &text);
        let mut b = l.back.render(w - 2, h - th - 2, Relief::Flat, &load_pixmap);
        bevel(&mut b, Relief::Raised);
        o.draw(&b, 1, 1 + th);

        let (x0, y0) = (1 + PAD + self.weeks(), 1 + th + PAD);
        let put = |o: &mut Image, t: &str, x: i32, y: i32, c: u32| l.font.draw(o, x + (cw - l.font.width(t)) / 2, y + 3, t, c);
        let off = i32::from(self.sunday);
        for i in 0..7 {
            let name: String = day_name((i - off).rem_euclid(7)).chars().take(2).collect();
            put(o, &name, x0 + i * cw, y0, l.color);
        }
        let line = y0 + ch + 1;
        o.add_line(1 + PAD, line, w - 2 - PAD, line, -60);
        o.add_line(1 + PAD, line + 1, w - 2 - PAD, line + 1, 60);
        let first = days((self.year, self.month, 1));
        let start = first - (weekday(first) + off) % 7;
        let top = line + 3;
        if !self.sunday {
            put(o, tr("KW", "Wk"), 1 + PAD, y0, l.disabled);
            o.add_line(x0 - 3, y0 + 2, x0 - 3, top + 6 * ch - 2, -60);
        }
        for r in 0..6 {
            let y = top + r * ch;
            if !self.sunday {
                put(o, &week(start + r * 7).to_string(), 1 + PAD, y, l.disabled);
            }
            for i in 0..7 {
                let d = date(start + r * 7 + i);
                let mut c = if d.1 == self.month { l.color } else { l.disabled };
                if d == today {
                    o.fill(x0 + i * cw + 1, y, cw - 2, ch - 1, l.select_back);
                    o.rect(x0 + i * cw + 1, y, cw - 2, ch - 1, BLACK);
                    c = l.select_color;
                }
                put(o, &d.2.to_string(), x0 + i * cw, y, c);
            }
        }
        let y = top + 6 * ch;
        o.add_line(1 + PAD, y, w - 2 - PAD, y, -60);
        o.add_line(1 + PAD, y + 1, w - 2 - PAD, y + 1, 60);
        let (dn, mn) = (day_name(weekday(days(today))), month_name(today.1));
        let t = if tr("de", "en") == "de" { format!("{dn}, {}. {mn} {}", today.2, today.0) } else { format!("{dn}, {mn} {}, {}", today.2, today.0) };
        let t = l.font.shrink(&t, w - 2 * PAD - 2);
        l.font.draw(o, (w - l.font.width(&t)) / 2, y + 5, &t, l.color);
    }
}
