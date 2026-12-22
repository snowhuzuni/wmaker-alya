//! Remembers which programs run and where their windows are, and brings them back at the next start.
//! As in the original the switch is SaveSessionOnExit, with a check box in the exit panel.
use crate::config::{self, MAX_B, MAX_H, MAX_L, MAX_R, MAX_T, MAX_V};
use crate::state::{Rect, State, Win};
use std::time::Duration;
use wmcommon::{desktop, Pl};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Saved {
    app: String,
    title: String,
    /// empty if an earlier window of the same program brings this one along
    cmd: String,
    ws: usize,
    omni: bool,
    shaded: bool,
    mini: bool,
    hidden: bool,
    max: u8,
    /// contents of the window, relative to its monitor
    at: Rect,
    screen: String,
}

const FLAGS: [(&str, u8); 6] = [("Horizontal", MAX_H), ("Vertical", MAX_V), ("Left", MAX_L), ("Right", MAX_R), ("Top", MAX_T), ("Bottom", MAX_B)];
/// Programs need a while to come up. Until then they count as part of the session although they have no window.
const PATIENCE: Duration = Duration::from_secs(120);

/// "800x600+10-20" like the original
fn geometry(s: &str) -> Option<Rect> {
    let (w, r) = s.split_once('x')?;
    let i = r.find(['+', '-'])?;
    let j = i + 1 + r[i + 1..].find(['+', '-'])?;
    Some(Rect::new(r[i..j].parse().ok()?, r[j..].parse().ok()?, w.parse().ok()?, r[..i].parse().ok()?)).filter(|r| r.w > 0 && r.h > 0)
}

impl Saved {
    fn write(&self) -> Pl {
        let yes = |b: bool| if b { "Yes" } else { "No" }.to_string();
        let max: Vec<&str> = FLAGS.iter().filter(|f| self.max & f.1 != 0).map(|f| f.0).collect();
        let v = [
            ("Name", self.app.clone()),
            ("Title", self.title.clone()),
            ("Command", self.cmd.clone()),
            ("Workspace", (self.ws + 1).to_string()),
            ("Omnipresent", yes(self.omni)),
            ("Shaded", yes(self.shaded)),
            ("Miniaturized", yes(self.mini)),
            ("Hidden", yes(self.hidden)),
            ("Maximized", if max.is_empty() { "No".into() } else { max.join(",") }),
            ("Geometry", format!("{}x{}{:+}{:+}", self.at.w, self.at.h, self.at.x, self.at.y)),
            ("Screen", self.screen.clone()),
        ];
        Pl::Dict(v.into_iter().map(|(k, v)| (k.to_string(), Pl::Str(v))).collect())
    }
    fn read(p: &Pl) -> Option<Saved> {
        let g = |k: &str| p.get(k).and_then(Pl::str).unwrap_or("");
        let yes = |k: &str| g(k).eq_ignore_ascii_case("yes");
        Some(Saved {
            app: Some(g("Name")).filter(|n| !n.is_empty())?.into(),
            title: g("Title").into(),
            cmd: g("Command").into(),
            ws: g("Workspace").parse::<usize>().unwrap_or(1).saturating_sub(1),
            omni: yes("Omnipresent"),
            shaded: yes("Shaded"),
            mini: yes("Miniaturized"),
            hidden: yes("Hidden"),
            max: g("Maximized").split(',').filter_map(|m| FLAGS.iter().find(|f| f.0 == m)).fold(0, |a, f| a | f.1),
            at: geometry(g("Geometry"))?,
            screen: g("Screen").into(),
        })
    }
}

/// The program of a command line, without its folder
fn program(cmd: &str) -> &str {
    let w = cmd.split_whitespace().next().unwrap_or("").trim_matches(['"', '\'']);
    w.rsplit('/').next().unwrap_or(w)
}

impl State {
    /// How to start the program of a window again.
    fn restart_command(&self, w: &Win) -> String {
        let entry = desktop::find_entry(&self.apps, &w.app_id).map(|e| e.exec.as_str());
        match entry {
            // The command line of the running program knows more, such as the files it was opened with. But many run
            // in an interpreter or a sandbox, or were started as a service.
            Some(e) if program(e) != program(&w.cmd) || w.cmd.contains("--gapplication-service") => e.into(),
            _ => w.cmd.clone(),
        }
    }

    fn session_now(&self) -> Pl {
        let mut v: Vec<Saved> = vec![];
        let mut pids: Vec<i32> = vec![];
        // Bottom to top, so that the stacking comes back as well.
        for w in self.wins.iter().filter(|w| w.mapped && !w.dockapp && !w.app_id.is_empty() && self.parent_of(w).is_none() && !crate::games::is_game(w)) {
            let s = &self.screens[self.screen_of(w.id)];
            let r = w.saved.unwrap_or(Rect::new(w.x, w.y, w.size().0, w.size().1));
            // One process with several windows is started once.
            let pid = crate::state::pid_of(&self.dh, w).unwrap_or(0);
            let again = pid != 0 && pids.contains(&pid);
            pids.push(pid);
            v.push(Saved {
                app: w.app_id.clone(),
                title: w.title.clone(),
                cmd: if again { String::new() } else { self.restart_command(w) },
                ws: w.ws,
                omni: w.omni,
                shaded: w.shaded,
                mini: w.mini,
                hidden: w.hidden,
                max: w.max,
                at: Rect::new(r.x - s.r.x, r.y - s.r.y, r.w, r.h),
                screen: s.output.name(),
            });
        }
        if self.start.elapsed() < PATIENCE {
            v.extend(self.session.iter().cloned());
        }
        Pl::Dict(vec![("Workspace".into(), Pl::s((self.ws + 1).to_string())), ("Applications".into(), Pl::Arr(v.iter().map(Saved::write).collect()))])
    }

    /// Writes the session, or removes an old one.
    pub fn save_session(&mut self) {
        let on = self.cfg.flag("SaveSessionOnExit");
        if on && self.screens.is_empty() {
            // The monitor is switched off: places cannot be told now, what was saved before stays.
            return;
        }
        let s = on.then(|| self.session_now());
        let path = State::state_path();
        let old = match std::fs::read_to_string(&path).map(|s| Pl::parse(&s)) {
            Ok(Ok(p @ Pl::Dict(_))) => p,
            Ok(_) => return eprintln!("wmaker: {} is damaged, not saving", path.display()),
            Err(_) => Pl::Dict(vec![]),
        };
        if old.get("Session") == s.as_ref() {
            return;
        }
        let mut new = old;
        if let Pl::Dict(d) = &mut new {
            d.retain(|e| e.0 != "Session");
            d.extend(s.map(|s| ("Session".to_string(), s)));
        }
        if let Err(e) = config::write_atomic(&path, &new.write()) {
            eprintln!("wmaker: {e}");
        }
    }

    /// Once per second: a computer that is switched off ends the session without asking.
    pub fn session_tick(&mut self) {
        if self.session_saved.elapsed() > Duration::from_secs(30) && self.cfg.flag("SaveSessionOnExit") && self.greeter.is_none() {
            self.session_saved = std::time::Instant::now();
            self.save_session();
        }
    }

    /// The user ends the session.
    pub fn leave(&mut self) {
        self.save_session();
        self.signal.stop();
    }

    /// Starts the programs of the last session. Their windows find their places in `restore_place`.
    pub fn restore_session(&mut self) {
        if !self.cfg.flag("SaveSessionOnExit") {
            return;
        }
        let Some(pl) = std::fs::read_to_string(State::state_path()).ok().and_then(|s| Pl::parse(&s).ok()) else { return };
        let Some(s) = pl.get("Session") else { return };
        self.session = s.get("Applications").and_then(Pl::arr).into_iter().flatten().filter_map(Saved::read).collect();
        if let Some(n) = s.get("Workspace").and_then(Pl::str).and_then(|n| n.parse::<usize>().ok()) {
            self.goto(n.saturating_sub(1));
            self.osd = None;
        }
        // What the dock starts by itself would otherwise run twice.
        let auto: Vec<String> = self.dock.iter().filter(|d| d.auto).map(|d| d.app_id.clone()).collect();
        for s in self.session.iter().filter(|s| !s.cmd.is_empty() && !auto.contains(&s.app)) {
            self.spawn(&s.cmd);
        }
    }

    fn saved_for(&self, app: &str, title: &str) -> Option<usize> {
        let hit = |s: &Saved| s.app == app;
        self.session.iter().position(|s| hit(s) && s.title == title).or_else(|| self.session.iter().position(hit))
    }

    /// The size a new window will get, so that it can draw itself right from the start.
    pub fn saved_size(&self, app: &str, title: &str) -> Option<(i32, i32)> {
        self.saved_for(app, title).map(|i| (self.session[i].at.w, self.session[i].at.h))
    }

    /// Puts a window that just opened back where it was. Does nothing if it was not part of the session.
    pub fn restore_place(&mut self, id: u32) {
        let Some(w) = self.win(id).filter(|w| !w.full && !w.dockapp && self.parent_of(w).is_none()) else { return };
        let Some(i) = self.saved_for(&w.app_id, &w.title) else { return };
        let (x, y, th) = (w.x, w.y, self.th(w));
        let s = self.session.remove(i);
        let mut r = Rect::new(x, y, s.at.w, s.at.h);
        if let Some(m) = self.screens.iter().find(|m| m.output.name() == s.screen).map(|m| m.r) {
            // The monitor may be smaller than it was.
            (r.x, r.y) = (m.x + s.at.x.clamp(40 - r.w, (m.w - 40).max(0)), m.y + s.at.y.clamp(th + 1, (m.h - 8).max(th + 1)));
        }
        let last = self.ws_names.len() - 1;
        if let Some(w) = self.win_mut(id) {
            (w.ws, w.omni, w.mini, w.hidden) = (s.ws.min(last), s.omni, s.mini, s.hidden);
            (w.max, w.saved) = (0, None);
        }
        self.set_geometry(id, r);
        if s.max != 0 {
            // The size above reaches the program later, so the old place is passed on by hand.
            if let Some(w) = self.win_mut(id) {
                w.saved = Some(r);
            }
            self.maximize(id, s.max);
        }
        if let Some(w) = self.win_mut(id).filter(|w| w.framed) {
            w.shaded = s.shaded;
        }
    }
}

#[test]
fn saved_windows() {
    assert_eq!(geometry("800x600+10-20"), Some(Rect::new(10, -20, 800, 600)));
    assert_eq!(geometry("800x600"), None);
    assert_eq!(geometry("0x5+1+1"), None);
    let s = Saved {
        app: "a.b".into(),
        title: "x \"y\"".into(),
        cmd: "a 'b c'".into(),
        ws: 2,
        omni: true,
        max: MAX_V | MAX_L,
        at: Rect::new(-3, 25, 640, 480),
        screen: "DP-1".into(),
        ..Default::default()
    };
    assert_eq!(Saved::read(&Pl::parse(&s.write().write()).unwrap()), Some(s));
    assert_eq!(program("/usr/bin/kate --x"), "kate");
}
