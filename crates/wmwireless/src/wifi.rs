//! Wi-Fi through NetworkManager.
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zbus::blocking::{fdo::DBusProxy, Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const NM: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
type Settings = HashMap<String, HashMap<String, OwnedValue>>;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Lock {
    #[default]
    Open,
    /// encrypted without a password
    Owe,
    /// password, with the name NetworkManager has for the method
    Key(&'static str),
    /// user name and certificate, or too old
    Other,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Net {
    pub name: String,
    pub percent: u8,
    pub lock: Lock,
    pub active: bool,
    /// saved connection
    pub known: Option<OwnedObjectPath>,
    ap: OwnedObjectPath,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wifi {
    /// None: NetworkManager does not run. Some(None): there is no adapter.
    pub on: Option<Option<bool>>,
    /// a connection is being made
    pub busy: bool,
    /// NetworkManager leaves the adapter alone
    pub unmanaged: bool,
    pub nets: Vec<Net>,
}

impl Wifi {
    pub fn active(&self) -> Option<&Net> {
        self.nets.iter().find(|n| n.active)
    }
}

pub fn proxy(c: &Connection, path: &str, iface: &str) -> zbus::Result<Proxy<'static>> {
    Proxy::new(c, NM, path.to_string(), format!("{NM}{iface}"))
}

/// Is the service there? Asking must not start it.
pub fn runs(c: &Connection, name: &str) -> bool {
    let n = zbus::names::BusName::try_from(name.to_string());
    n.ok().zip(DBusProxy::new(c).ok()).is_some_and(|(n, p)| p.name_has_owner(n).unwrap_or(false))
}

fn device(c: &Connection) -> zbus::Result<Option<OwnedObjectPath>> {
    let all: Vec<OwnedObjectPath> = proxy(c, ROOT, "")?.call("GetDevices", &())?;
    Ok(all.into_iter().find(|d| proxy(c, d, ".Device").and_then(|p| p.get_property::<u32>("DeviceType")).is_ok_and(|t| t == 2)))
}

/// How a network is protected: flags as NetworkManager passes them on from the access point.
fn lock(flags: u32, wpa: u32, rsn: u32) -> Lock {
    let all = wpa | rsn;
    if all & 0x100 != 0 {
        Lock::Key("wpa-psk")
    } else if all & 0x400 != 0 {
        Lock::Key("sae")
    } else if all & 0x200 != 0 {
        Lock::Other
    } else if all & 0x1800 != 0 {
        Lock::Owe
    } else if flags & 1 != 0 || all != 0 {
        Lock::Other
    } else {
        Lock::Open
    }
}

fn saved(c: &Connection) -> zbus::Result<HashMap<Vec<u8>, OwnedObjectPath>> {
    let l: Vec<OwnedObjectPath> = proxy(c, "/org/freedesktop/NetworkManager/Settings", ".Settings")?.call("ListConnections", &())?;
    let mut m = HashMap::new();
    for p in l {
        let s: Settings = match proxy(c, &p, ".Settings.Connection")?.call("GetSettings", &()) {
            Ok(s) => s,
            Err(_) => continue,
        };
        if let Some(n) = s.get("802-11-wireless").and_then(|w| Vec::<u8>::try_from(w.get("ssid")?.try_clone().ok()?).ok()) {
            m.entry(n).or_insert(p);
        }
    }
    Ok(m)
}

pub fn read(c: &Connection) -> zbus::Result<Wifi> {
    if !runs(c, NM) {
        return Ok(Wifi::default());
    }
    let Some(d) = device(c)? else { return Ok(Wifi { on: Some(None), ..Default::default() }) };
    let on: bool = proxy(c, ROOT, "")?.get_property("WirelessEnabled")?;
    let state: u32 = proxy(c, &d, ".Device")?.get_property("State")?;
    let w = proxy(c, &d, ".Device.Wireless")?;
    let cur: OwnedObjectPath = w.get_property("ActiveAccessPoint")?;
    let aps: Vec<OwnedObjectPath> = if on { w.get_property("AccessPoints")? } else { vec![] };
    let known = if aps.is_empty() { HashMap::new() } else { saved(c)? };
    let mut nets: Vec<Net> = vec![];
    for p in aps {
        let a = proxy(c, &p, ".AccessPoint")?;
        // It may have disappeared since the list was made.
        let one = || -> zbus::Result<(Vec<u8>, Net)> {
            let ssid: Vec<u8> = a.get_property("Ssid")?;
            let lock = lock(a.get_property("Flags")?, a.get_property("WpaFlags")?, a.get_property("RsnFlags")?);
            let name: String = String::from_utf8_lossy(&ssid).chars().map(|c| if c.is_control() { '?' } else { c }).collect();
            Ok((ssid, Net { name, percent: a.get_property("Strength")?, lock, active: p == cur && state == 100, known: None, ap: p.clone() }))
        };
        let Ok((ssid, mut n)) = one() else { continue };
        if n.name.is_empty() {
            continue;
        }
        n.known = known.get(&ssid).cloned();
        // One network often has several access points.
        match nets.iter_mut().find(|o| o.name == n.name) {
            Some(o) if n.active || (!o.active && n.percent > o.percent) => *o = n,
            Some(_) => {}
            None => nets.push(n),
        }
    }
    nets.sort_by_key(|n| (!n.active, n.known.is_none(), std::cmp::Reverse(n.percent)));
    Ok(Wifi { on: Some(Some(on)), busy: (40..100).contains(&state), unmanaged: state == 10, nets })
}

pub fn power(c: &Connection, on: bool) -> zbus::Result<()> {
    Ok(proxy(c, ROOT, "")?.set_property("WirelessEnabled", on)?)
}

pub fn scan(c: &Connection) -> zbus::Result<()> {
    let Some(d) = device(c)? else { return Ok(()) };
    proxy(c, &d, ".Device.Wireless")?.call("RequestScan", &(HashMap::<&str, Value>::new(),))
}

pub fn disconnect(c: &Connection) -> zbus::Result<()> {
    let Some(d) = device(c)? else { return Ok(()) };
    proxy(c, &d, ".Device")?.call("Disconnect", &())
}

/// Connects and waits for the result. Ok(false): it did not work, most likely because of the password.
pub fn connect(c: &Connection, n: &Net, key: Option<&str>) -> zbus::Result<bool> {
    let Some(d) = device(c)? else { return Ok(false) };
    let nm = proxy(c, ROOT, "")?;
    let mut fresh = None;
    let active: OwnedObjectPath = match &n.known {
        Some(k) => {
            if let Some(key) = key {
                let s = proxy(c, k, ".Settings.Connection")?;
                let mut all: Settings = s.call("GetSettings", &())?;
                let sec = all.entry("802-11-wireless-security".into()).or_default();
                sec.insert("psk".into(), Value::from(key).try_to_owned()?);
                // KDE keeps passwords in its wallet and says so here. NetworkManager would go on asking there.
                sec.insert("psk-flags".into(), Value::from(0u32).try_to_owned()?);
                s.call::<_, _, ()>("Update", &(all,))?;
            }
            nm.call("ActivateConnection", &(k, &d, &n.ap))?
        }
        None => {
            let sec = match (n.lock, key) {
                (Lock::Key(m), Some(k)) => vec![("key-mgmt", Value::from(m)), ("psk", Value::from(k))],
                (Lock::Owe, _) => vec![("key-mgmt", Value::from("owe"))],
                _ => vec![],
            };
            // NetworkManager fills in the rest from the access point.
            let mut set: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
            if !sec.is_empty() {
                set.insert("802-11-wireless-security", sec.into_iter().collect());
            }
            let (conn, active): (OwnedObjectPath, OwnedObjectPath) = nm.call("AddAndActivateConnection", &(set, &d, &n.ap))?;
            fresh = Some(conn);
            active
        }
    };
    let end = Instant::now() + Duration::from_secs(60);
    let ok = loop {
        // 2 is connected. The object disappears when it fails.
        match proxy(c, &active, ".Connection.Active").and_then(|p| p.get_property::<u32>("State")) {
            Ok(2) => break true,
            Ok(0 | 1) if Instant::now() < end => std::thread::sleep(Duration::from_millis(300)),
            _ => break false,
        }
    };
    // With a wrong password it would only be in the way.
    if let Some(f) = fresh.filter(|_| !ok) {
        let _ = proxy(c, &f, ".Settings.Connection")?.call::<_, _, ()>("Delete", &());
    }
    Ok(ok)
}

#[test]
fn protection() {
    assert_eq!(lock(0, 0, 0), Lock::Open);
    assert_eq!(lock(1, 0, 0), Lock::Other);
    assert_eq!(lock(1, 0, 0x188), Lock::Key("wpa-psk"));
    assert_eq!(lock(1, 0, 0x588), Lock::Key("wpa-psk"));
    assert_eq!(lock(1, 0, 0x488), Lock::Key("sae"));
    assert_eq!(lock(1, 0, 0x288), Lock::Other);
    assert_eq!(lock(0, 0, 0x888), Lock::Owe);
}
