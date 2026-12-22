//! Sticks, cards and external disks through UDisks2.
use std::collections::HashMap;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const UDISKS: &str = "org.freedesktop.UDisks2";
type Props = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Kind {
    #[default]
    Stick,
    Card,
    Disk,
    Disc,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Volume {
    pub name: String,
    pub size: u64,
    /// where it can be read, if it can
    pub at: Option<String>,
    path: OwnedObjectPath,
    /// the encrypted part this one was opened from
    crypt: Option<OwnedObjectPath>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drive {
    pub name: String,
    pub kind: Kind,
    pub volumes: Vec<Volume>,
    /// has a part nobody has unlocked
    pub locked: bool,
    pub path: OwnedObjectPath,
    /// can be switched off; otherwise only the medium is given free
    off: bool,
    eject: bool,
}

pub fn size(n: u64) -> String {
    let (mut v, mut u) = (n as f64, "B");
    for x in ["kB", "MB", "GB", "TB"] {
        if v < 999.5 {
            break;
        }
        (v, u) = (v / 1000.0, x);
    }
    if v < 9.95 && u != "B" {
        format!("{v:.1} {u}")
    } else {
        format!("{v:.0} {u}")
    }
}

fn proxy(c: &Connection, path: &str, iface: &str) -> zbus::Result<Proxy<'static>> {
    Proxy::new(c, UDISKS, path.to_string(), format!("{UDISKS}.{iface}"))
}

fn text(p: &Props, k: &str) -> String {
    p.get(k).and_then(|v| v.downcast_ref::<&str>().ok().map(|s| s.trim().to_string())).unwrap_or_default()
}
fn yes(p: &Props, k: &str) -> bool {
    p.get(k).and_then(|v| v.downcast_ref::<bool>().ok()).unwrap_or(false)
}
fn object(p: &Props, k: &str) -> Option<OwnedObjectPath> {
    p.get(k).and_then(|v| OwnedObjectPath::try_from(v.try_clone().ok()?).ok()).filter(|o| o.as_str() != "/")
}

pub fn read(c: &Connection) -> zbus::Result<Vec<Drive>> {
    let all: Objects = Proxy::new(c, UDISKS, "/org/freedesktop/UDisks2", "org.freedesktop.DBus.ObjectManager")?.call("GetManagedObjects", &())?;
    Ok(sort(&all))
}

fn sort(all: &Objects) -> Vec<Drive> {
    let part = |o: &OwnedObjectPath, i: &str| all.get(o).and_then(|x| x.get(&format!("{UDISKS}.{i}")));
    let mut out: Vec<Drive> = vec![];
    let mut blocks: Vec<&OwnedObjectPath> = all.keys().filter(|o| part(o, "Block").is_some()).collect();
    blocks.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    for o in blocks {
        let Some(b) = part(o, "Block") else { continue };
        // What lies on an encrypted part belongs to the drive below it.
        let crypt = object(b, "CryptoBackingDevice");
        let base = crypt.as_ref().and_then(|c| part(c, "Block")).unwrap_or(b);
        // UDisks calls everything built in "system".
        if yes(b, "HintIgnore") || yes(base, "HintIgnore") || yes(base, "HintSystem") {
            continue;
        }
        let Some((path, d)) = object(base, "Drive").and_then(|d| Some((d.clone(), part(&d, "Drive")?))) else { continue };
        let fs = part(o, "Filesystem").filter(|_| text(b, "IdUsage") == "filesystem");
        let sealed = part(o, "Encrypted").is_some_and(|e| object(e, "CleartextDevice").is_none());
        if fs.is_none() && !sealed {
            continue;
        }
        let at = out.iter().position(|x| x.path == path).unwrap_or_else(|| {
            out.push(drive(&path, d, all));
            out.len() - 1
        });
        let x = &mut out[at];
        x.locked |= sealed;
        if let Some(f) = fs {
            let points: Vec<Vec<u8>> = f.get("MountPoints").and_then(|v| v.try_clone().ok()?.try_into().ok()).unwrap_or_default();
            let size = b.get("Size").and_then(|v| v.downcast_ref::<u64>().ok()).unwrap_or(0);
            let at = points.first().map(|p| String::from_utf8_lossy(p).trim_end_matches('\0').to_string());
            x.volumes.push(Volume { name: text(b, "IdLabel"), size, at, path: o.clone(), crypt });
        }
    }
    for d in &mut out {
        let one = d.volumes.len() == 1;
        for v in &mut d.volumes {
            if v.name.is_empty() {
                v.name = if one { d.name.clone() } else { size(v.size) };
            }
        }
    }
    out
}

fn drive(path: &OwnedObjectPath, d: &Props, all: &Objects) -> Drive {
    let (media, bus) = (text(d, "Media"), text(d, "ConnectionBus"));
    let card = media.starts_with("flash") && media != "flash" || bus == "sdio";
    let kind = match () {
        () if yes(d, "Optical") || media.starts_with("optical") => Kind::Disc,
        () if card => Kind::Card,
        () if yes(d, "Removable") => Kind::Stick,
        () => Kind::Disk,
    };
    // All slots of a card reader would go off together.
    let s = text(d, "SiblingId");
    let alone = s.is_empty() || all.iter().filter(|(o, _)| *o != path).filter_map(|(_, i)| i.get(&format!("{UDISKS}.Drive"))).all(|x| text(x, "SiblingId") != s);
    let name = [text(d, "Vendor"), text(d, "Model")].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    let off = yes(d, "CanPowerOff") && alone && matches!(kind, Kind::Stick | Kind::Disk);
    Drive { name, kind, path: path.clone(), off, eject: yes(d, "Ejectable") || yes(d, "MediaRemovable"), ..Default::default() }
}

fn none() -> HashMap<&'static str, Value<'static>> {
    HashMap::new()
}

/// Makes it readable if necessary and says where.
pub fn mount(c: &Connection, v: &Volume) -> zbus::Result<String> {
    match &v.at {
        Some(p) => Ok(p.clone()),
        None => proxy(c, &v.path, "Filesystem")?.call("Mount", &(none(),)),
    }
}

/// Writes out everything and gives the drive free. It returns once it can be pulled out.
pub fn release(c: &Connection, d: &Drive) -> zbus::Result<()> {
    for v in d.volumes.iter().filter(|v| v.at.is_some()) {
        proxy(c, &v.path, "Filesystem")?.call::<_, _, ()>("Unmount", &(none(),))?;
    }
    for o in d.volumes.iter().filter_map(|v| v.crypt.as_ref()) {
        proxy(c, o, "Encrypted")?.call::<_, _, ()>("Lock", &(none(),))?;
    }
    let p = proxy(c, &d.path, "Drive")?;
    if d.off {
        p.call("PowerOff", &(none(),))
    } else if d.eject {
        p.call("Eject", &(none(),))
    } else {
        Ok(())
    }
}

#[test]
fn sizes() {
    assert_eq!(
        (size(0), size(512), size(4_100_000), size(15_931_539_456), size(999_900_000)),
        ("0 B".into(), "512 B".into(), "4.1 MB".into(), "16 GB".into(), "1.0 GB".into())
    );
}
