//! Logging out, sleeping, restarting and switching off.
use crate::panel::Panel;
use crate::state::State;
use smithay::reexports::calloop::channel;
use std::process::{Command, Stdio};
use wmcommon::tr;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Power {
    Logout,
    Sleep,
    Restart,
    Off,
}

impl Power {
    /// Title, question and button
    pub fn words(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Power::Logout => (tr("Abmelden", "Log out"), tr("Window Maker beenden?", "Exit Window Maker?"), tr("Abmelden", "Log out")),
            Power::Sleep => (tr("Bereitschaft", "Sleep"), "", ""),
            Power::Restart => (tr("Neu starten", "Restart"), tr("Den Rechner neu starten?", "Restart the computer?"), tr("Neu starten", "Restart")),
            Power::Off => (tr("Ausschalten", "Switch off"), tr("Den Rechner ausschalten?", "Switch off the computer?"), tr("Ausschalten", "Switch off")),
        }
    }
}

impl State {
    /// In a window of another desktop the computer is none of our business. Tests name a stand-in for the tool.
    pub fn has_power(&self) -> bool {
        self.greeter.is_none() && (self.is_drm() || std::env::var_os("WMAKER_POWER_TOOL").is_some())
    }

    pub fn power(&mut self, p: Power) {
        let verb = match p {
            Power::Logout => return self.leave(),
            Power::Sleep => "suspend",
            Power::Restart => "reboot",
            Power::Off => "poweroff",
        };
        if !self.has_power() {
            return;
        }
        if p != Power::Sleep {
            self.save_session();
        }
        // systemd has the one, elogind the other. Programs end with the session, which this also ends.
        let tool =
            std::env::var("WMAKER_POWER_TOOL").unwrap_or_else(|_| if std::path::Path::new("/run/systemd/system").exists() { "systemctl" } else { "loginctl" }.into());
        let (tx, rx) = channel::channel::<String>();
        let title = p.words().0;
        let r = self.handle.insert_source(rx, move |e, _, s: &mut State| {
            if let channel::Event::Msg(m) = e {
                s.panel = Some(Panel::Message(title.into(), m));
                s.dirty = true;
            }
        });
        if let Err(e) = r {
            return eprintln!("wmaker: {e}");
        }
        // Before sleeping the locker needs us, so nobody waits here.
        std::thread::spawn(move || {
            let m = match Command::new(&tool).args([verb, "--no-ask-password"]).stdin(Stdio::null()).output() {
                Ok(o) if o.status.success() => return,
                Ok(o) => String::from_utf8_lossy(&o.stderr).split_whitespace().collect::<Vec<_>>().join(" "),
                Err(e) => format!("{tool}: {e}"),
            };
            let _ = tx.send(if m.is_empty() { tr("Das hat nicht geklappt.", "That did not work.").into() } else { m });
        });
    }
}
