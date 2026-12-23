//! Root menu, window menus and everything they can do.
use crate::backend::Backend;
use crate::config::{self, data_roots, user_root, Config, MAX_B, MAX_H, MAX_L, MAX_R, MAX_T, MAX_V};
use crate::dock::Home;
use crate::draw::{self, MenuRow};
use crate::panel::{Panel, Wall};
use crate::power::Power;
use crate::state::{tr, State, Tile};
use std::path::PathBuf;
use wmcommon::{desktop, Image, Pl};

#[derive(Debug, Clone)]
pub enum Act {
    None,
    Exec(String),
    /// Command containing %a(title,prompt)
    Ask(String),
    Activate(u32),
    Mini(u32),
    Max(u32, u8),
    Shade(u32),
    Omni(u32),
    Full(u32),
    Hide(String),
    Unhide(String),
    HideOthers(String),
    ShowAll,
    Close(u32),
    Kill(u32),
    Lower(u32),
    Ws(usize),
    MoveWs(u32, usize),
    MoveScreen(u32, usize),
    AddWs,
    DelWs,
    Theme(PathBuf),
    Wallpaper,
    Info,
    Run,
    Lock,
    Saver,
    Terminal,
    StopShare,
    /// opens WPrefs with these options
    Prefs(&'static str),
    /// asks first, except for sleeping
    Exit(Power),
    Quit,
    Launch(usize),
    Auto(usize),
    Undock(usize),
    /// puts an icon next to the Clip, on all workspaces or on another one
    ToClip(Tile),
    ClipOmni(usize),
    ClipWs(usize, usize),
    FoldClip,
    AutoClip,
    /// nothing in the dock and at the Clip can be dragged any more, or again
    LockDock,
    LockClip,
    /// windows leave room for the Clip, or not
    KeepClip,
    RaiseClip,
    /// close a dockapp and take it out of the dock
    DropApp(String),
    Dock(Tile),
    AddDrawer,
    RemoveDrawer(i32),
    AutoDrawer(i32),
    ToggleDrawer(i32),
    /// something from the history goes back into the clipboard
    Clip(std::sync::Arc<crate::clip::Clip>),
    ClipClear,
    /// switches a dockapp on or off and leaves the menu open: command, app id
    Dockapp(String, String),
    /// do not disturb
    Quiet,
    /// shows an old message
    Past(usize),
    PastClear,
    CloseNote(u32),
    CloseNotes,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub text: String,
    pub right: String,
    pub act: Act,
    pub sub: Vec<Item>,
    pub mark: Option<char>,
    pub enabled: bool,
}

pub fn item(text: impl Into<String>, act: Act) -> Item {
    Item { text: text.into(), right: String::new(), act, sub: vec![], mark: None, enabled: true }
}

fn sub(text: impl Into<String>, sub: Vec<Item>) -> Item {
    Item { enabled: !sub.is_empty(), sub, ..item(text, Act::None) }
}

impl Item {
    pub fn mark(mut self, m: Option<char>) -> Item {
        self.mark = m;
        self
    }
    pub fn on(mut self, e: bool) -> Item {
        self.enabled = e;
        self
    }
    fn key(mut self, c: &Config, k: &str) -> Item {
        let s = c.pl.get(k).and_then(Pl::str).unwrap_or("None");
        if s != "None" {
            self.right = s.replace("Mod1", "Alt").replace("Mod4", "Super").replace("Control", "Ctrl");
        }
        self
    }
}

pub struct Menu {
    pub title: String,
    pub items: Vec<Item>,
    pub x: i32,
    pub y: i32,
    pub sel: Option<usize>,
    /// entry of the parent menu this one belongs to
    pub from: Option<usize>,
}

impl Menu {
    fn rows(&self) -> Vec<MenuRow<'_>> {
        self.items.iter().map(|i| MenuRow { text: &i.text, right: &i.right, sub: !i.sub.is_empty(), mark: i.mark, enabled: i.enabled }).collect()
    }
    pub fn size(&self, c: &Config) -> (i32, i32) {
        (draw::menu_width(&c.look, &self.title, &self.rows()) + 2, draw::menu_title_height(&c.look) + draw::menu_row_height(&c.look) * self.items.len() as i32 + 2)
    }
    /// Entry under a point; Some(None) is the title.
    pub fn hit(&self, c: &Config, x: i32, y: i32) -> Option<Option<usize>> {
        let (w, h) = self.size(c);
        if x < self.x || y < self.y || x >= self.x + w || y >= self.y + h {
            return None;
        }
        let r = y - self.y - 1 - draw::menu_title_height(&c.look);
        Some((r >= 0).then(|| ((r / draw::menu_row_height(&c.look)) as usize).min(self.items.len() - 1)))
    }
    pub fn image(&self, c: &Config) -> Image {
        draw::menu(&c.look, &self.title, &self.rows(), self.sel)
    }
    pub fn key(&self) -> String {
        let t: Vec<_> = self.items.iter().map(|i| (&i.text, &i.right, i.mark, i.enabled)).collect();
        format!("{}{:?}{:?}", self.title, t, self.sel)
    }
}

/// First "%a(title,prompt)" in a command: (start, end, title, prompt)
pub fn find_prompt(cmd: &str) -> Option<(usize, usize, String, String)> {
    let a = cmd.find("%a(").or_else(|| cmd.find("%A("))?;
    let b = a + cmd[a..].find(')')?;
    let (t, p) = cmd[a + 3..b].split_once(',').unwrap_or(("", &cmd[a + 3..b]));
    Some((a, b + 1, t.trim().into(), p.trim().into()))
}

impl State {
    pub fn open_menu(&mut self, title: impl Into<String>, items: Vec<Item>, x: i32, y: i32) {
        self.menus.clear();
        self.menu_from = Some((self.ptr, std::time::Instant::now()));
        self.push_menu(title.into(), items, x, y, None);
    }

    fn push_menu(&mut self, title: String, items: Vec<Item>, x: i32, y: i32, from: Option<usize>) {
        if items.is_empty() {
            return;
        }
        let mut m = Menu { title, items, x, y, sel: None, from };
        let (w, h) = m.size(&self.cfg);
        let r = self.screen_rect(x, y);
        m.x = m.x.clamp(r.x, r.x + (r.w - w).max(0));
        // A menu taller than the screen starts at the top and scrolls at the edges.
        m.y = m.y.clamp(r.y, r.y + (r.h - h).max(0));
        self.menus.push(m);
        self.dirty = true;
    }

    fn screen_rect(&self, x: i32, y: i32) -> crate::state::Rect {
        self.screens.get(self.screen_at(x, y)).map_or(self.main, |s| s.r)
    }

    /// Pointer moved over a menu entry: select it and unfold its submenu.
    pub fn menu_hover(&mut self, level: usize, row: Option<usize>) {
        let depth = self.menus.len();
        let Some(m) = self.menus.get_mut(level) else { return };
        if m.sel == row && depth <= level + 2 {
            return;
        }
        m.sel = row;
        self.dirty = true;
        if self.menus.get(level + 1).is_some_and(|c| c.from == row) {
            self.menus.truncate(level + 2);
            return;
        }
        self.menus.truncate(level + 1);
        let m = &self.menus[level];
        let Some((r, it)) = row.and_then(|r| Some((r, m.items.get(r)?))).filter(|(_, i)| i.enabled && !i.sub.is_empty()) else { return };
        let (w, _) = m.size(&self.cfg);
        let (t, s, y) = (it.text.clone(), it.sub.clone(), m.y + r as i32 * draw::menu_row_height(&self.cfg.look));
        let mut x = m.x + w - 1;
        let probe = Menu { title: t.clone(), items: s, x: 0, y: 0, sel: None, from: None };
        let pw = probe.size(&self.cfg).0;
        let mon = self.screen_rect(m.x, m.y);
        if x + pw > mon.x + mon.w {
            x = (m.x - pw + 1).max(mon.x);
        }
        self.push_menu(t, probe.items, x, y, Some(r));
    }

    /// Scrolls menus that do not fit while the pointer rests at the edge.
    pub fn menu_scroll(&mut self) {
        let r = self.here();
        let (y, h) = (self.ptr.y as i32 - r.y, r.h);
        let d = if y <= 2 {
            8
        } else if y >= h - 3 {
            -8
        } else {
            return;
        };
        let crate::state::Hit::Menu(l, _) = self.hit(self.ptr) else { return };
        let mh = self.menus[l].size(&self.cfg).1;
        let m = &mut self.menus[l];
        let ny = (m.y + d).clamp(r.y + (h - mh).min(0), r.y.max(m.y));
        if mh > h && ny != m.y {
            m.y = ny;
            self.menus.truncate(l + 1);
            self.dirty = true;
        }
    }

    pub fn menu_click(&mut self, level: usize, row: usize) {
        let Some(i) = self.menus.get(level).and_then(|m| m.items.get(row)).filter(|i| i.enabled && i.sub.is_empty()) else { return };
        let act = i.act.clone();
        // Several are often switched one after the other.
        if let Act::Dockapp(cmd, id) = &act {
            let marked = i.mark == Some('x');
            return self.toggle_dockapp(cmd, id, marked);
        }
        self.menus.clear();
        self.dirty = true;
        self.run(act);
    }

    pub fn run(&mut self, a: Act) {
        match a {
            Act::None => {}
            Act::Exec(c) | Act::Dockapp(c, _) => self.spawn_watched(&c),
            Act::Ask(c) => {
                if let Some((_, _, t, p)) = find_prompt(&c) {
                    self.panel = Some(Panel::Ask { title: t, prompt: p, cmd: c, text: String::new() });
                }
            }
            Act::Activate(id) => self.activate(id),
            Act::Mini(id) => self.miniaturize(id),
            Act::Max(id, f) => self.maximize(id, f),
            Act::Shade(id) => self.shade(id),
            Act::Omni(id) => {
                let ws = self.ws;
                if let Some(w) = self.win_mut(id) {
                    w.omni = !w.omni;
                    w.ws = ws;
                }
            }
            Act::Full(id) => {
                let f = self.win(id).is_some_and(|w| w.full);
                self.set_fullscreen(id, !f);
            }
            Act::Hide(a) => self.hide_app(&a, true),
            Act::Unhide(a) => self.raise_app(&a),
            Act::HideOthers(a) => self.hide_others(&a),
            Act::ShowAll => self.show_all(),
            Act::Close(id) => self.close(id),
            Act::Kill(id) => self.kill(id),
            Act::Lower(id) => self.lower(id),
            Act::Ws(n) => self.goto(n),
            Act::MoveWs(id, n) => self.move_to_ws(id, n),
            Act::MoveScreen(id, i) => self.to_screen(id, i),
            Act::AddWs => self.add_ws(),
            Act::DelWs => self.del_ws(),
            Act::Theme(p) => self.load_theme(&p),
            Act::Wallpaper => {
                self.loader.scan(crate::wallpaper::extra_dirs(&self.cfg.pl));
                self.panel = Some(Panel::Wall(Wall::new(&self.cfg.background(self.ws))));
            }
            Act::Info => self.panel = Some(Panel::Info),
            Act::Run => self.run(Act::Ask(format!("%a({},{})", tr("Ausführen", "Run"), tr("Befehl eingeben:", "Type command to run:")))),
            Act::Terminal => match desktop::terminal(self.cfg.st("Terminal"), &self.apps) {
                Some(t) => self.run(Act::Exec(t)),
                None => eprintln!("wmaker: no terminal is installed"),
            },
            Act::StopShare => self.share.stop(),
            Act::Lock => self.start_lock(),
            Act::Saver => self.start_saver(),
            Act::Prefs(opt) => {
                self.spawn(&format!("exec {}{opt}", own("wprefs")));
            }
            Act::Exit(Power::Sleep) => self.power(Power::Sleep),
            Act::Exit(p) => self.panel = Some(Panel::Exit(self.cfg.flag("SaveSessionOnExit"), p)),
            Act::Quit => self.leave(),
            Act::Clip(c) => self.offer(c),
            Act::ClipClear => self.clips.clear(),
            Act::CloseNote(id) => self.close_note(id, 2),
            Act::CloseNotes => self.close_notes(),
            a @ (Act::Quiet | Act::Past(_) | Act::PastClear) => self.note_act(a),
            Act::Launch(i) => self.launch(i),
            Act::Auto(i) => {
                if let Some(d) = self.dock.get_mut(i) {
                    d.auto = !d.auto;
                    self.save_state();
                }
            }
            Act::Undock(i) => self.undock(i),
            Act::ToClip(t) => self.put_on_clip(&t, None),
            Act::ClipOmni(i) => self.clip_omni(i),
            Act::ClipWs(i, ws) => self.clip_to(i, Some(ws)),
            Act::FoldClip => self.fold_clip(),
            Act::AutoClip => self.auto_clip(),
            Act::LockDock => self.lock_dock(),
            Act::LockClip => self.lock_clip(),
            Act::KeepClip => self.keep_clip(),
            Act::RaiseClip => self.raise_clip(),
            Act::DropApp(a) => {
                if let Some(i) = self.dock.iter().position(|d| d.app_id == a) {
                    self.undock(i);
                }
                for id in self.wins.iter().filter(|w| w.app_id == a && w.dockapp).map(|w| w.id).collect::<Vec<_>>() {
                    self.close(id);
                }
            }
            Act::Dock(t) => {
                if let Some(s) = self.free_slot() {
                    self.dock_tile(&t, s, 0);
                }
            }
            Act::AddDrawer => self.add_drawer(),
            Act::RemoveDrawer(s) => self.remove_drawer(s),
            Act::AutoDrawer(s) => self.with_drawer(s, |d| d.auto = !d.auto),
            Act::ToggleDrawer(s) => self.with_drawer(s, |d| d.open = !d.open),
        }
        self.dirty = true;
    }

    // ---- menu contents -------------------------------------------------------------------

    pub fn root_menu(&mut self) -> (String, Vec<Item>) {
        self.refresh_apps();
        let f = user_root().join("Defaults/WMRootMenu");
        match std::fs::read_to_string(&f).map(|s| Pl::parse(&s)) {
            Ok(Ok(Pl::Arr(a))) => {
                let title = a.first().and_then(Pl::str).unwrap_or("Window Maker").to_string();
                let v: Vec<Item> = a.iter().skip(1).filter_map(|e| self.from_plist(e)).collect();
                if !v.is_empty() {
                    return (title, v);
                }
            }
            Ok(Err(e)) => eprintln!("wmaker: {}: {e}", f.display()),
            _ => {}
        }
        let mut v = vec![
            sub(tr("Programme", "Applications"), self.app_menu()),
            item(tr("Ausführen…", "Run…"), Act::Run),
            sub(tr("Arbeitsflächen", "Workspaces"), self.ws_menu()),
            sub(tr("Fenster", "Windows"), self.window_list()),
            sub(tr("Erscheinungsbild", "Appearance"), self.look_menu()),
            sub("Dockapps", self.dockapp_menu()),
            sub(tr("Meldungen", "Messages"), self.note_menu().unwrap_or_default()),
            item(tr("Alle einblenden", "Show all"), Act::ShowAll),
            item(tr("Einstellungen…", "Preferences…"), Act::Prefs("")),
            item(tr("Info…", "Info Panel…"), Act::Info),
            item(tr("Bildschirm sperren", "Lock screen"), Act::Lock).key(&self.cfg, "LockKey"),
            sub(tr("Beenden", "Exit"), self.power_menu()),
        ];
        if self.share.active() {
            v.insert(0, item(tr("Bildschirmübertragung beenden", "Stop sharing the screen"), Act::StopShare));
        }
        if desktop::terminal(self.cfg.st("Terminal"), &self.apps).is_some() {
            v.insert(1, item("Terminal", Act::Terminal).key(&self.cfg, "TerminalKey"));
        }
        ("Window Maker".into(), v)
    }

    fn power_menu(&self) -> Vec<Item> {
        let mut v = vec![item(tr("Abmelden…", "Log out…"), Act::Exit(Power::Logout)).key(&self.cfg, "ExitKey")];
        if self.has_power() {
            v.push(item(tr("Bereitschaft", "Sleep"), Act::Exit(Power::Sleep)));
            v.push(item(tr("Neu starten…", "Restart…"), Act::Exit(Power::Restart)));
            v.push(item(tr("Ausschalten…", "Switch off…"), Act::Exit(Power::Off)));
        }
        v
    }

    /// Entries in the property list menu format: ("Title", COMMAND, "argument") or a submenu.
    fn from_plist(&self, p: &Pl) -> Option<Item> {
        let a = p.arr()?;
        let t = a.first()?.str()?.to_string();
        let Some(mut cmd) = a.get(1).and_then(Pl::str) else {
            return Some(sub(t, a.iter().skip(1).filter_map(|e| self.from_plist(e)).collect()));
        };
        let mut at = 2;
        if cmd == "SHORTCUT" {
            cmd = a.get(3)?.str()?;
            at = 4;
        }
        let arg = a.get(at).and_then(Pl::str).unwrap_or("").to_string();
        Some(match cmd {
            "EXEC" | "SHEXEC" => item(t, if find_prompt(&arg).is_some() { Act::Ask(arg) } else { Act::Exec(arg) }),
            "WORKSPACE_MENU" => sub(t, self.ws_menu()),
            "WINDOWS_MENU" => sub(t, self.window_list()),
            "APPLICATIONS_MENU" => sub(t, self.app_menu()),
            "APPEARANCE_MENU" => sub(t, self.look_menu()),
            "INFO_PANEL" | "LEGAL_PANEL" => item(t, Act::Info),
            "LOCK" => item(t, Act::Lock),
            "POWER_MENU" => sub(t, self.power_menu()),
            "TERMINAL" => item(t, Act::Terminal),
            "PREFS" => item(t, Act::Prefs("")),
            "EXIT" => item(t, if arg == "QUICK" { Act::Quit } else { Act::Exit(Power::Logout) }),
            "SHOW_ALL" => item(t, Act::ShowAll),
            "HIDE_OTHERS" => item(t, Act::HideOthers(self.focused.and_then(|f| self.win(f)).map(|w| w.app_id.clone()).unwrap_or_default())),
            "MESSAGES_MENU" => sub(t, self.note_menu().unwrap_or_default()),
            "CLIPBOARD_MENU" => sub(t, self.clip_menu()),
            "SCREENSAVER" => item(t, Act::Saver),
            "WALLPAPER" => item(t, Act::Wallpaper),
            _ => item(t, Act::None).on(false),
        })
    }

    fn app_menu(&self) -> Vec<Item> {
        let cats: [(&str, &str, &[&str]); 9] = [
            ("Internet", "Internet", &["Network"]),
            ("Grafik", "Graphics", &["Graphics"]),
            ("Audio & Video", "Audio & Video", &["AudioVideo", "Audio", "Video"]),
            ("Spiele", "Games", &["Game"]),
            ("Büro", "Office", &["Office"]),
            ("Entwicklung", "Development", &["Development"]),
            ("Einstellungen", "Settings", &["Settings"]),
            ("System", "System", &["System"]),
            ("Zubehör", "Accessories", &["Utility", "Education", "Science"]),
        ];
        let mut lists: Vec<Vec<Item>> = vec![vec![]; cats.len() + 1];
        for e in self.apps.iter().filter(|e| !e.hidden) {
            let k = cats.iter().position(|c| c.2.iter().any(|n| e.categories.iter().any(|x| x == n))).unwrap_or(cats.len());
            let cmd = self.start_command(e);
            let t: String = if e.name.chars().count() > 40 { e.name.chars().take(39).chain(['…']).collect() } else { e.name.clone() };
            lists[k].push(item(t, Act::Exec(cmd)));
        }
        let rest = lists.pop().unwrap_or_default();
        let mut v: Vec<Item> = cats.iter().zip(lists).filter(|(_, l)| !l.is_empty()).map(|(c, l)| sub(tr(c.0, c.1), l)).collect();
        if !rest.is_empty() {
            v.push(sub(tr("Sonstiges", "Other"), rest));
        }
        v
    }

    pub fn start_command(&self, e: &desktop::Entry) -> String {
        let ours = match &self.backend {
            Some(Backend::Drm(d)) => d.driver.as_deref(),
            _ => None,
        };
        let exec = if e.fast_gpu && crate::nvidia::second(std::path::Path::new("/proc"), ours) { crate::nvidia::offload(&e.exec) } else { e.exec.clone() };
        if !e.terminal {
            return exec;
        }
        let term = desktop::terminal(self.cfg.st("Terminal"), &self.apps).unwrap_or_else(|| "xterm".into());
        desktop::in_terminal(&term, &exec)
    }

    pub fn ws_menu(&self) -> Vec<Item> {
        let mut v = vec![item(tr("Neu", "New"), Act::AddWs), item(tr("Letzte entfernen", "Destroy last"), Act::DelWs).on(self.ws_names.len() > 1)];
        v.extend(
            self.ws_names
                .iter()
                .enumerate()
                .map(|(i, n)| item(n, Act::Ws(i)).mark(Some(if i == self.ws { 'o' } else { ' ' })).key(&self.cfg, &format!("Workspace{}Key", i + 1))),
        );
        v
    }

    pub fn window_list(&self) -> Vec<Item> {
        let mut l: Vec<_> = self.wins.iter().filter(|w| w.mapped && !w.dockapp).collect();
        l.sort_by_key(|w| (w.ws, w.id));
        l.iter()
            .map(|w| {
                let m = if self.focused == Some(w.id) {
                    'o'
                } else if w.mini {
                    'm'
                } else if w.hidden {
                    'h'
                } else {
                    ' '
                };
                let mut i = item(self.cfg.look.font.shrink(&w.title, 300), Act::Activate(w.id)).mark(Some(m));
                i.right = if w.omni { "[*]".into() } else { format!("[{}]", self.ws_names.get(w.ws).map(String::as_str).unwrap_or("")) };
                i
            })
            .collect()
    }

    fn look_menu(&self) -> Vec<Item> {
        let list = |dir: &str| -> Vec<Item> {
            let mut v: Vec<(String, PathBuf)> = vec![];
            for r in data_roots() {
                for e in std::fs::read_dir(r.join(dir)).into_iter().flatten().flatten() {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if let Some(b) = n.strip_suffix(".style").or_else(|| n.strip_suffix(".themed")) {
                        if v.iter().all(|x| x.0 != b) {
                            v.push((b.to_string(), e.path()));
                        }
                    }
                }
            }
            v.sort_by_key(|x| x.0.to_lowercase());
            v.into_iter().map(|(n, p)| item(n, Act::Theme(p))).collect()
        };
        vec![item(tr("Hintergrundbild…", "Wallpaper…"), Act::Wallpaper), sub("Themes", list("Themes")), sub("Styles", list("Styles"))]
    }

    /// Name of a running dockapp as its window spells it
    fn dockapp_running(&self, id: &str) -> Option<String> {
        self.wins.iter().find(|w| w.mapped && w.app_id.eq_ignore_ascii_case(id)).map(|w| w.app_id.clone())
    }

    /// Sets the check mark of a dockapp, also in submenus that are closed at the moment.
    fn mark_dockapps(&mut self, on: impl Fn(&State, &str) -> Option<bool>) {
        fn walk(v: &mut [Item], f: &dyn Fn(&str) -> Option<bool>) -> bool {
            let mut new = false;
            for i in v {
                new |= walk(&mut i.sub, f);
                if let Act::Dockapp(_, id) = &i.act {
                    let m = f(id).map(|on| if on { 'x' } else { ' ' });
                    if m.is_some() && i.mark != m {
                        (i.mark, new) = (m, true);
                    }
                }
            }
            new
        }
        let mut menus = std::mem::take(&mut self.menus);
        for m in &mut menus {
            self.dirty |= walk(&mut m.items, &|id| on(self, id));
        }
        self.menus = menus;
    }

    /// The mark changes at once; `dockapp_marks` corrects it if the program does not start.
    fn toggle_dockapp(&mut self, cmd: &str, id: &str, marked: bool) {
        match (self.dockapp_running(id), marked) {
            (Some(app), true) => self.run(Act::DropApp(app)),
            (None, false) => self.spawn_watched(cmd),
            // Still starting or ending
            _ => return,
        }
        self.dockapp_click = std::time::Instant::now();
        self.mark_dockapps(|_, i| (i == id).then_some(!marked));
    }

    /// Once per second while a menu is open
    pub fn dockapp_marks(&mut self) {
        if !self.menus.is_empty() && self.dockapp_click.elapsed() > std::time::Duration::from_secs(3) {
            self.mark_dockapps(|s, id| Some(s.dockapp_running(id).is_some()));
        }
    }

    fn dockapp_menu(&self) -> Vec<Item> {
        let names = own_dockapps();
        // Prefer the dockapps installed next to this program: the X11 ones have the same names.
        let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).unwrap_or_default();
        let path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
        let entry = |n: &str| {
            let own = names.iter().find(|(o, _)| *o == n).filter(|_| dir.join(n).is_file());
            let f = own.map(|_| dir.join(n)).or_else(|| path.iter().map(|p| p.join(n)).find(|f| f.is_file()))?;
            let id = own.map_or(n.to_string(), |_| format!("dockapp.{n}"));
            let mark = Some(if self.dockapp_running(&id).is_some() { 'x' } else { ' ' });
            let act = Act::Dockapp(crate::state::shell_quote(&f.to_string_lossy()), id);
            Some(item(own.map_or(n.to_string(), |(_, t)| format!("{t} ({n})")), act).mark(mark))
        };
        include_str!("dockapps.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut l = l.split(' ');
                let c = l.next()?;
                let v: Vec<Item> = l.filter_map(entry).collect();
                (!v.is_empty()).then(|| sub(category(c), v))
            })
            .collect()
    }

    pub fn win_menu(&self, id: u32) -> Vec<Item> {
        let Some(w) = self.win(id) else { return vec![] };
        let c = &self.cfg;
        let full = MAX_H | MAX_V;
        let max = |t: &str, f: u8, k: &str| item(t, Act::Max(id, f)).mark(Some(if w.max == f { 'x' } else { ' ' })).key(c, k);
        let here = self.screen_of(id);
        let mut v = vec![
            item(if w.max == full { tr("Wiederherstellen", "Unmaximize") } else { tr("Maximieren", "Maximize") }, Act::Max(id, full)).key(c, "MaximizeKey"),
            sub(
                tr("Anordnen", "Other maximization"),
                vec![
                    max(tr("Senkrecht", "Vertically"), MAX_V, "VMaximizeKey"),
                    max(tr("Waagerecht", "Horizontally"), MAX_H, "HMaximizeKey"),
                    max(tr("Linke Hälfte", "Left half"), MAX_V | MAX_L, "LHMaximizeKey"),
                    max(tr("Rechte Hälfte", "Right half"), MAX_V | MAX_R, "RHMaximizeKey"),
                    max(tr("Obere Hälfte", "Top half"), MAX_H | MAX_T, "THMaximizeKey"),
                    max(tr("Untere Hälfte", "Bottom half"), MAX_H | MAX_B, "BHMaximizeKey"),
                ],
            ),
            item(tr("Miniaturisieren", "Miniaturize"), Act::Mini(id)).key(c, "MiniaturizeKey"),
            item(if w.shaded { tr("Ausrollen", "Unshade") } else { tr("Einrollen", "Shade") }, Act::Shade(id)).on(w.framed).key(c, "ShadeKey"),
            item(tr("Vollbild", "Fullscreen"), Act::Full(id)).mark(Some(if w.full { 'x' } else { ' ' })).key(c, "FullscreenKey"),
            item(tr("Ausblenden", "Hide"), Act::Hide(w.app_id.clone())).key(c, "HideKey"),
            item(tr("Andere ausblenden", "Hide others"), Act::HideOthers(w.app_id.clone())),
            item(tr("Nach hinten", "Lower"), Act::Lower(id)).key(c, "LowerKey"),
            item(tr("Auf allen Arbeitsflächen", "Omnipresent"), Act::Omni(id)).mark(Some(if w.omni { 'x' } else { ' ' })),
            sub(tr("Verschieben nach", "Move to"), self.ws_names.iter().enumerate().map(|(i, n)| item(n, Act::MoveWs(id, i)).on(i != w.ws)).collect()),
            item(tr("Schließen", "Close"), Act::Close(id)).key(c, "CloseKey"),
            item(tr("Abschießen", "Kill"), Act::Kill(id)),
        ];
        if self.screens.len() > 1 {
            let to = self.screens.iter().enumerate().map(|(i, s)| item(s.output.name(), Act::MoveScreen(id, i)).on(i != here)).collect();
            v.insert(v.len() - 2, sub(tr("Auf Bildschirm", "To monitor"), to));
        }
        v
    }

    pub fn tile_menu(&self, t: &Tile) -> (String, Vec<Item>) {
        let app_items = |a: &str| {
            let hidden = self.wins.iter().any(|w| w.app_id == a && w.hidden);
            let mut v = vec![if hidden { item(tr("Einblenden", "Unhide"), Act::Unhide(a.into())) } else { item(tr("Ausblenden", "Hide"), Act::Hide(a.into())) }];
            if let Some(w) = self.wins.iter().find(|w| w.app_id == a && w.mapped) {
                v.push(item(tr("Schließen", "Close"), Act::Close(w.id)));
                v.push(item(tr("Abschießen", "Kill"), Act::Kill(w.id)));
            }
            v
        };
        match t {
            Tile::Logo => {
                let mut v = vec![];
                if !self.cfg.flag("DisableDrawers") {
                    v.push(item(tr("Schublade hinzufügen", "Add a drawer"), Act::AddDrawer).on(self.free_slot().is_some()));
                }
                v.push(self.lock_item(false));
                v.push(sub(tr("Arbeitsflächen", "Workspaces"), self.ws_menu()));
                v.push(item(tr("Info…", "Info Panel…"), Act::Info));
                (tr("Dock", "Dock").into(), v)
            }
            Tile::Drawer(s) => {
                let d = self.drawer(*s).cloned().unwrap_or_default();
                let empty = self.dock.iter().all(|i| i.slot != *s || i.home != Home::Dock);
                let v = vec![
                    item(if d.open { tr("Schließen", "Close") } else { tr("Öffnen", "Open") }, Act::ToggleDrawer(*s)),
                    item(tr("Von selbst öffnen", "Open by itself"), Act::AutoDrawer(*s)).mark(Some(if d.auto { 'x' } else { ' ' })),
                    item(tr("Schublade entfernen (nur leer)", "Remove drawer (only if empty)"), Act::RemoveDrawer(*s)).on(empty),
                    self.lock_item(false),
                ];
                (tr("Schublade", "Drawer").into(), v)
            }
            Tile::Mini(id) => (
                self.win(*id).map(|w| w.title.clone()).unwrap_or_default(),
                vec![item(tr("Zurückholen", "Deminiaturize"), Act::Activate(*id)), item(tr("Schließen", "Close"), Act::Close(*id))],
            ),
            Tile::App(a) => {
                let mut v = vec![
                    item(tr("Ins Dock", "Keep in dock"), Act::Dock(t.clone())).on(self.dock_on()),
                    item(tr("An den Clip", "Attach to the Clip"), Act::ToClip(t.clone())).on(self.clip_pos().is_some()),
                ];
                v.extend(app_items(a));
                (self.app_name(a), v)
            }
            Tile::Loose(id) => {
                (tr("Dockapp", "Dockapp").into(), vec![item(tr("Ins Dock", "Keep in dock"), Act::Dock(t.clone())), item(tr("Schließen", "Close"), Act::Close(*id))])
            }
            Tile::Dock(i) => {
                let Some(d) = self.dock.get(*i) else { return (String::new(), vec![]) };
                let run = self.running(&d.app_id);
                if d.app_id.starts_with("dockapp.") {
                    let v = vec![
                        item(tr("Starten", "Launch"), Act::Launch(*i)).on(!d.cmd.is_empty() && !run),
                        item(tr("Mit Window Maker starten", "Start with Window Maker"), Act::Auto(*i)).mark(Some(if d.auto { 'x' } else { ' ' })),
                        item(tr("Beenden und entfernen", "Close and remove"), Act::DropApp(d.app_id.clone())),
                    ];
                    let v = v.into_iter().chain(self.home_menu(*i)).chain([self.lock_item(d.home != Home::Dock)]).collect();
                    return (self.app_name(&d.app_id), v);
                }
                let mut v = vec![
                    item(tr("Starten", "Launch"), Act::Launch(*i)).on(!d.cmd.is_empty()),
                    item(tr("Mit Window Maker starten", "Start with Window Maker"), Act::Auto(*i)).mark(Some(if d.auto { 'x' } else { ' ' })),
                    item(
                        if d.home == Home::Dock { tr("Aus dem Dock entfernen", "Remove from dock") } else { tr("Vom Clip entfernen", "Remove from the Clip") },
                        Act::Undock(*i),
                    ),
                ];
                v.extend(self.home_menu(*i));
                v.push(self.lock_item(d.home != Home::Dock));
                if run {
                    v.extend(app_items(&d.app_id));
                }
                (self.app_name(&d.app_id), v)
            }
        }
    }

    pub fn ws_title_menu(&self) -> (String, Vec<Item>) {
        let mut v = self.ws_menu();
        if self.has_clip_icons() {
            v.push(item(tr("Clip einklappen", "Collapse the Clip"), Act::FoldClip).mark(Some(if self.clip_open { ' ' } else { 'x' })));
            v.push(item(tr("Clip von selbst aufklappen", "Unfold the Clip by itself"), Act::AutoClip).mark(Some(if self.clip_auto { 'x' } else { ' ' })));
        }
        v.push(item(tr("Leiste vor den Fenstern", "Bar in front of the windows"), Act::RaiseClip).mark(Some(if self.clip_top { 'x' } else { ' ' })));
        v.push(item(tr("Platz für den Clip freihalten", "Keep room for the Clip"), Act::KeepClip).mark(Some(if self.clip_keep { 'x' } else { ' ' })));
        v.push(self.lock_item(true));
        (tr("Arbeitsflächen", "Workspaces").into(), v)
    }

    /// Dock and Clip are locked separately; each menu offers the lock of the place it belongs to.
    fn lock_item(&self, clip: bool) -> Item {
        let (text, act, on) = if clip { (tr("Clip sperren", "Lock the Clip"), Act::LockClip, self.clip_lock) } else { (tr("Dock sperren", "Lock the dock"), Act::LockDock, self.dock_lock) };
        item(text, act).mark(Some(if on { 'x' } else { ' ' }))
    }

    /// Where an icon lives: in the dock, or at the Clip of one workspace or of all.
    fn home_menu(&self, i: usize) -> Vec<Item> {
        match self.dock[i].home {
            Home::Dock => vec![item(tr("An den Clip", "Attach to the Clip"), Act::ToClip(Tile::Dock(i))).on(self.clip_pos().is_some())],
            Home::Clip(ws) => vec![
                item(tr("Auf allen Arbeitsflächen", "Omnipresent"), Act::ClipOmni(i)).mark(Some(if ws.is_none() { 'x' } else { ' ' })),
                sub(tr("Verschieben nach", "Move to"), self.ws_names.iter().enumerate().map(|(n, t)| item(t, Act::ClipWs(i, n)).on(ws != Some(n))).collect()),
                item(tr("Ins Dock", "Keep in dock"), Act::Dock(Tile::Dock(i))).on(self.dock_on() && self.free_slot().is_some()),
            ],
        }
    }

    fn app_name(&self, a: &str) -> String {
        desktop::find_entry(&self.apps, a).map(|e| e.name.clone()).unwrap_or_else(|| a.trim_start_matches("dockapp.").to_string())
    }
}

/// `wmaker-alya --set-wallpaper`: changes the config file; a running instance notices by itself.
pub fn set_wallpaper(file: &str, mode: &str, ws: Option<usize>) -> Result<(), String> {
    let p = std::fs::canonicalize(file).map_err(|e| format!("{file}: {e}"))?;
    if Image::load(&p, 64).is_none() {
        return Err(format!("{file}: not a readable picture"));
    }
    let m = crate::wallpaper::MODES.iter().position(|m| m.1.eq_ignore_ascii_case(mode)).ok_or_else(|| format!("unknown mode {mode}"))?;
    let mut c = config::Config::load();
    let ch = c.background_change(crate::wallpaper::texture(&p, m), ws);
    c.update(&ch)
}

#[test]
fn prompts() {
    let c = "xterm -e man %a(Manual,Page:) x";
    let (a, b, t, p) = find_prompt(c).unwrap();
    assert_eq!((&c[a..b], t.as_str(), p.as_str()), ("%a(Manual,Page:)", "Manual", "Page:"));
    assert!(find_prompt("ls").is_none());
}

/// The dockapps that come with this program; each one also needs its category in dockapps.txt.
fn own_dockapps() -> [(&'static str, &'static str); 20] {
    [
        ("wmclock", tr("Uhr", "Clock")),
        ("wmmoon", tr("Mondphase", "Moon phase")),
        ("wmweather", tr("Wetter", "Weather")),
        ("wmchibi", tr("Pixel-Begleiterin", "Pixel companion")),
        ("wmcpuwatch", tr("Prozessorlast", "CPU load")),
        ("wmram", tr("Arbeitsspeicher", "Memory")),
        ("wmgpu", tr("Grafikkarte", "Graphics card")),
        ("wmdisk", tr("Festplatte", "Drive")),
        ("wmtemp", tr("Temperatur", "Temperature")),
        ("wmtape", tr("Musik (Kassettendeck)", "Music (cassette deck)")),
        ("wmwalk", tr("Musik (Walkman)", "Music (Walkman)")),
        ("wmamp", tr("Musik (90er-Player)", "Music (nineties player)")),
        ("wmifinfo", tr("Netzwerk", "Network")),
        ("wmwireless", tr("WLAN und Bluetooth", "Wi-Fi and Bluetooth")),
        ("wmsound", tr("Lautstärke und Mikrofon", "Volume and microphone")),
        ("wmbright", tr("Bildschirmhelligkeit", "Screen brightness")),
        ("wmalsamixer", tr("ALSA-Regler", "ALSA mixer")),
        ("wmsystemtray", tr("Systemtray", "System tray")),
        ("wmacpi", tr("Akku", "Battery")),
        ("wmarchup", tr("Aktualisierungen", "Updates")),
    ]
}

#[test]
fn dockapps_have_a_category() {
    let listed: Vec<&str> = include_str!("dockapps.txt").lines().filter(|l| !l.starts_with('#')).flat_map(|l| l.split(' ').skip(1)).collect();
    for (n, _) in own_dockapps() {
        assert!(listed.contains(&n), "{n} is missing in dockapps.txt, the menu would not show it");
    }
}

/// The categories of dockapps.net
fn category(c: &str) -> &str {
    match c {
        "astronomy" => tr("Astronomie", "Astronomy"),
        "audio" => "Audio",
        "email" => tr("E-Mail", "Email"),
        "keyboard" => tr("Tastatur", "Keyboard"),
        "launchers" => tr("Starter", "Launchers"),
        "math" => tr("Mathematik", "Math"),
        "misc" => tr("Verschiedenes", "Miscellaneous"),
        "network" => tr("Netzwerk", "Network"),
        "power" => tr("Energie", "Power"),
        "system" => "System",
        "time" => tr("Zeit", "Time"),
        "trays" => "Trays",
        "weather" => tr("Wetter", "Weather"),
        _ => c,
    }
}

/// One of our own programs, quoted for the shell: the one beside this one, or whatever is installed.
pub fn own(name: &str) -> String {
    let p = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(name))).filter(|p| p.is_file());
    p.map_or(name.into(), |p| crate::state::shell_quote(&p.to_string_lossy()))
}
