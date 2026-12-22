//! Menus in Window Maker's look, as popups next to the dockapp.
use wings::{Event, Id, Image, Keysym, Ui};
use wmcommon::look::{menu, menu_row_height, menu_title_height, menu_width, Look, MenuRow};
use wmcommon::prefs::Prefs;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub id: i32,
    pub text: String,
    pub enabled: bool,
    /// 'x' ticked, 'o' chosen of several, ' ' neither but could be
    pub mark: Option<char>,
    pub sub: Vec<Item>,
}

struct Level {
    surface: Id,
    title: String,
    items: Vec<Item>,
    sel: Option<usize>,
}

impl Level {
    fn rows(&self) -> Vec<MenuRow<'_>> {
        self.items.iter().map(|i| MenuRow { text: &i.text, right: "", sub: !i.sub.is_empty(), mark: i.mark, enabled: i.enabled }).collect()
    }
}

#[derive(Default)]
pub struct Menus {
    look: Option<Look>,
    levels: Vec<Level>,
    /// the button that opened the menu is still down
    moved: bool,
}

impl Menus {
    pub fn open(&mut self, ui: &mut Ui, parent: Id, at: (i32, i32), title: String, items: Vec<Item>) -> bool {
        self.close(ui, 0);
        // Read again each time: the style may have changed.
        self.look = Some(Look::new(&Prefs::load()));
        self.moved = false;
        self.push(ui, parent, (at.0, at.1, 1, 1), false, title, items)
    }

    fn push(&mut self, ui: &mut Ui, parent: Id, at: (i32, i32, i32, i32), side: bool, title: String, items: Vec<Item>) -> bool {
        let Some(l) = &self.look else { return false };
        if items.is_empty() {
            return false;
        }
        let mut lv = Level { surface: 0, title, items, sel: None };
        let w = menu_width(l, &lv.title, &lv.rows()) + 2;
        let h = menu_title_height(l) + menu_row_height(l) * lv.items.len() as i32 + 2;
        match ui.popup(parent, at, side, w, h, !side) {
            Ok(s) => {
                lv.surface = s;
                self.levels.push(lv);
                true
            }
            Err(e) => {
                eprintln!("menu: {e}");
                false
            }
        }
    }

    pub(crate) fn close(&mut self, ui: &mut Ui, keep: usize) {
        // Innermost first, as the protocol demands.
        while self.levels.len() > keep {
            if let Some(l) = self.levels.pop() {
                ui.close(l.surface);
            }
        }
    }

    pub fn draw(&self, id: Id, o: &mut Image) {
        if let (Some(l), Some(v)) = (&self.look, self.levels.iter().find(|l| l.surface == id)) {
            o.draw(&menu(l, &v.title, &v.rows(), v.sel), 0, 0);
        }
    }

    fn select(&mut self, ui: &mut Ui, n: usize, row: Option<usize>) {
        if self.levels[n].sel == row {
            return;
        }
        self.levels[n].sel = row;
        self.close(ui, n + 1);
        ui.redraw(self.levels[n].surface);
        let (Some(l), Some(r)) = (&self.look, row) else { return };
        let (rh, th) = (menu_row_height(l), menu_title_height(l));
        let v = &self.levels[n];
        let it = &v.items[r];
        if it.enabled && !it.sub.is_empty() {
            let (w, s) = (ui.size(v.surface).0, v.surface);
            let (t, sub) = (it.text.clone(), it.sub.clone());
            self.push(ui, s, (1, th + r as i32 * rh, w - 2, rh), true, t, sub);
        }
    }

    /// Some means the menu is done: with the chosen entry, or None.
    #[allow(clippy::option_option)]
    pub fn event(&mut self, ui: &mut Ui, e: &Event) -> Option<Option<i32>> {
        if self.levels.is_empty() {
            return None;
        }
        let find = |s: &Self, i: Id| s.levels.iter().position(|l| l.surface == i);
        let row = |s: &Self, n: usize, y: i32| {
            let l = s.look.as_ref()?;
            let r = y - 1 - menu_title_height(l);
            (r >= 0).then(|| (r / menu_row_height(l)) as usize).filter(|r| *r < s.levels[n].items.len())
        };
        let mut pick = None;
        match e {
            Event::Motion(i, _, y) => {
                if let Some(n) = find(self, *i) {
                    self.moved = true;
                    let r = row(self, n, *y);
                    self.select(ui, n, r);
                }
            }
            Event::Press(i, ..) if find(self, *i).is_some() => self.moved = true,
            Event::Release(i, _, _, y) => {
                if let Some(n) = find(self, *i).filter(|_| self.moved) {
                    pick = row(self, n, *y).map(|r| (n, r));
                }
            }
            Event::Closed(i) if find(self, *i).is_some() => {
                self.close(ui, 0);
                return Some(None);
            }
            Event::Key { sym, .. } => {
                // The keyboard works on the deepest menu that has a selection.
                let n = (0..self.levels.len()).rev().find(|n| self.levels[*n].sel.is_some()).unwrap_or(0);
                let (len, sel) = (self.levels[n].items.len(), self.levels[n].sel);
                match *sym {
                    Keysym::Escape => {
                        self.close(ui, 0);
                        return Some(None);
                    }
                    Keysym::Down => self.select(ui, n, Some(sel.map_or(0, |s| (s + 1) % len))),
                    Keysym::Up => self.select(ui, n, Some(sel.map_or(len - 1, |s| (s + len - 1) % len))),
                    Keysym::Right if self.levels.len() > n + 1 => self.select(ui, n + 1, Some(0)),
                    Keysym::Left if n > 0 => {
                        self.levels[n].sel = None;
                        ui.redraw(self.levels[n].surface);
                    }
                    Keysym::Return | Keysym::KP_Enter => pick = sel.map(|s| (n, s)),
                    _ => {}
                }
            }
            _ => {}
        }
        let it = pick.map(|(n, r)| &self.levels[n].items[r]).filter(|i| i.enabled && i.sub.is_empty())?;
        let id = it.id;
        self.close(ui, 0);
        Some(Some(id))
    }
}
