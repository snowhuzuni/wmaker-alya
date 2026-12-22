//! Bluetooth through BlueZ.
use crate::wifi::runs;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

const BLUEZ: &str = "org.bluez";
const AGENT: &str = "/org/wmaker/wmwireless/agent";
type Props = HashMap<String, OwnedValue>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    /// percentage, if the device tells
    pub battery: Option<u8>,
    pub path: OwnedObjectPath,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Blue {
    /// None: BlueZ does not run. Some(None): there is no adapter.
    pub on: Option<Option<bool>>,
    pub searching: bool,
    pub devices: Vec<Device>,
    adapter: Option<OwnedObjectPath>,
}

fn proxy(c: &Connection, path: &str, iface: &str) -> zbus::Result<Proxy<'static>> {
    Proxy::new(c, BLUEZ, path.to_string(), format!("org.bluez.{iface}"))
}

pub fn read(c: &Connection) -> zbus::Result<Blue> {
    if !runs(c, BLUEZ) {
        return Ok(Blue::default());
    }
    let all: HashMap<OwnedObjectPath, HashMap<String, Props>> = Proxy::new(c, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager")?.call("GetManagedObjects", &())?;
    let yes = |p: &Props, k: &str| p.get(k).and_then(|v| v.downcast_ref::<bool>().ok()).unwrap_or(false);
    let Some((path, a)) = all.iter().filter_map(|(p, i)| Some((p, i.get("org.bluez.Adapter1")?))).min_by_key(|a| a.0.as_str()) else {
        return Ok(Blue { on: Some(None), ..Default::default() });
    };
    let mut devices: Vec<Device> = all
        .iter()
        .filter(|(p, _)| p.as_str().starts_with(path.as_str()))
        .filter_map(|(p, i)| {
            let d = i.get("org.bluez.Device1")?;
            // Without a name it is just one of the many things in the neighbourhood.
            let name = d.get("Name").and_then(|_| d.get("Alias"))?.downcast_ref::<&str>().ok()?.to_string();
            let battery = i.get("org.bluez.Battery1").and_then(|b| b.get("Percentage")?.downcast_ref::<u8>().ok());
            Some(Device { name, paired: yes(d, "Paired"), connected: yes(d, "Connected"), battery, path: p.clone() })
        })
        .collect();
    devices.sort_by_key(|d| (!d.connected, !d.paired, d.name.to_lowercase()));
    Ok(Blue { on: Some(Some(yes(a, "Powered"))), searching: yes(a, "Discovering"), devices, adapter: Some(path.clone()) })
}

pub fn power(c: &Connection, b: &Blue, on: bool) -> zbus::Result<()> {
    let Some(a) = &b.adapter else { return Ok(()) };
    if on {
        // Many systems start with the radio blocked, BlueZ cannot change that.
        let _ = std::process::Command::new("rfkill").args(["unblock", "bluetooth"]).status();
    }
    let p = proxy(c, a, "Adapter1")?;
    let mut r = p.set_property("Powered", on);
    for _ in 0..10 {
        if r.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        r = p.set_property("Powered", on);
    }
    Ok(r?)
}

/// BlueZ ends the search with the connection that asked for it, so this takes the one that stays.
pub fn search(c: &Connection, b: &Blue, on: bool) -> zbus::Result<()> {
    let Some(a) = &b.adapter else { return Ok(()) };
    proxy(c, a, "Adapter1")?.call(if on { "StartDiscovery" } else { "StopDiscovery" }, &())
}

pub fn connect(c: &Connection, d: &Device, on: bool) -> zbus::Result<()> {
    proxy(c, &d.path, "Device1")?.call(if on { "Connect" } else { "Disconnect" }, &())
}

pub fn forget(c: &Connection, b: &Blue, d: &Device) -> zbus::Result<()> {
    let Some(a) = &b.adapter else { return Ok(()) };
    proxy(c, a, "Adapter1")?.call("RemoveDevice", &(&d.path,))
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum Refused {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

/// Answers the questions while pairing, but only those about the device the user chose.
struct Agent {
    device: Arc<Mutex<String>>,
    show: Box<dyn Fn(String) + Send + Sync>,
}

impl Agent {
    fn mine(&self, d: &ObjectPath) -> Result<(), Refused> {
        if self.device.lock().unwrap().as_str() == d.as_str() {
            Ok(())
        } else {
            Err(Refused::Rejected("not asked for".into()))
        }
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}
    fn cancel(&self) {}
    fn request_pin_code(&self, device: ObjectPath<'_>) -> Result<String, Refused> {
        // What headsets and mice without a keyboard use
        self.mine(&device).map(|_| "0000".into())
    }
    fn request_passkey(&self, device: ObjectPath<'_>) -> Result<u32, Refused> {
        self.mine(&device).map(|_| 0)
    }
    fn display_pin_code(&self, device: ObjectPath<'_>, pincode: String) -> Result<(), Refused> {
        self.mine(&device).map(|_| (self.show)(pincode))
    }
    fn display_passkey(&self, device: ObjectPath<'_>, passkey: u32, entered: u16) -> Result<(), Refused> {
        self.mine(&device)?;
        if entered == 0 {
            (self.show)(format!("{passkey:06}"));
        }
        Ok(())
    }
    fn request_confirmation(&self, device: ObjectPath<'_>, _passkey: u32) -> Result<(), Refused> {
        self.mine(&device)
    }
    fn request_authorization(&self, device: ObjectPath<'_>) -> Result<(), Refused> {
        self.mine(&device)
    }
    fn authorize_service(&self, device: ObjectPath<'_>, _uuid: String) -> Result<(), Refused> {
        self.mine(&device)
    }
}

/// Pairs and connects. `show` displays a number that has to be typed on the device.
pub fn pair(d: &Device, show: impl Fn(String) + Send + Sync + 'static) -> zbus::Result<()> {
    let agent = Agent { device: Arc::new(Mutex::new(d.path.to_string())), show: Box::new(show) };
    let c = zbus::blocking::connection::Builder::system()?.serve_at(AGENT, agent)?.build()?;
    let path = ObjectPath::try_from(AGENT)?;
    let m = proxy(&c, "/org/bluez", "AgentManager1")?;
    // With a display, keyboards let us show what is to be typed. Everything else pairs without questions.
    m.call::<_, _, ()>("RegisterAgent", &(&path, "DisplayOnly"))?;
    let p = proxy(&c, &d.path, "Device1")?;
    p.call::<_, _, ()>("Pair", &())?;
    // From now on it may come back by itself.
    p.set_property("Trusted", true)?;
    let r = p.call::<_, _, ()>("Connect", &());
    let _ = m.call::<_, _, ()>("UnregisterAgent", &(&path,));
    r
}
