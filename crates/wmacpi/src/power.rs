//! Power profiles of power-profiles-daemon, or of tuned, which speaks the same language.
use std::collections::HashMap;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedValue;

/// The new name of the service first
const SERVICES: [(&str, &str); 2] =
    [("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles"), ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles")];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profiles {
    pub all: Vec<String>,
    pub active: String,
}

fn each<T>(f: impl Fn(&Proxy) -> zbus::Result<T>) -> zbus::Result<T> {
    let c = Connection::system()?;
    let mut last = zbus::Error::Unsupported;
    for (n, p) in SERVICES {
        match Proxy::new(&c, n, p, n).and_then(|p| f(&p)) {
            Ok(t) => return Ok(t),
            Err(e) => last = e,
        }
    }
    Err(last)
}

pub fn get() -> Option<Profiles> {
    each(|p| {
        let l: Vec<HashMap<String, OwnedValue>> = p.get_property("Profiles")?;
        let all = l.iter().filter_map(|m| m.get("Profile")?.downcast_ref::<&str>().ok().map(String::from)).collect();
        Ok(Profiles { all, active: p.get_property("ActiveProfile")? })
    })
    .ok()
    .filter(|p| !p.all.is_empty())
}

pub fn set(name: &str) -> zbus::Result<()> {
    each(|p| Ok(p.set_property("ActiveProfile", name)?))
}
