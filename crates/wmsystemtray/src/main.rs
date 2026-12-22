//! wmsystemtray: tray icons in a dock tile. Port of wmsystemtray 1.4.
//!
//! It speaks StatusNotifierItem, the D-Bus protocol of today; if no other program is the watcher, this one becomes it.
//! Programs of the old kind come in through `xembed`.
mod xembed;
use dockapp::wmcommon::{desktop::load_icon, texture};
use dockapp::{App, Event, Image, Item as Entry, Waker};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use zbus::blocking::{connection, fdo::DBusProxy, Connection, MessageIterator, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ICON: i32 = 24;

type Names = Arc<Mutex<Vec<String>>>;

#[derive(Clone, PartialEq)]
struct Item {
    /// "bus name/object path"
    addr: String,
    icon: Image,
    menu_only: bool,
    title: String,
    /// object path of the dbusmenu, if the program has one
    menu: Option<String>,
}

/// What the D-Bus thread should do for a click.
enum Call {
    Item(String, &'static str, i32),
    /// fetch and show the menu
    Menu(Item),
    /// an entry was chosen, or the menu closed without
    Chosen(Item, Option<i32>),
}

type Ready = Arc<Mutex<Option<(Item, Vec<Entry>)>>>;

type Props = HashMap<String, OwnedValue>;

/// One node of a dbusmenu: (id, properties, children)
fn node(v: &Value, depth: u32) -> Option<Entry> {
    let v = match v {
        Value::Value(v) => v,
        v => v,
    };
    let f = <&Structure>::try_from(v).ok()?.fields();
    let (Value::I32(id), Value::Dict(d), Value::Array(kids)) = (f.first()?, f.get(1)?, f.get(2)?) else { return None };
    let p: Props = d.try_clone().ok()?.try_into().ok()?;
    entry(*id, &p, kids.iter().filter(|_| depth < 8).filter_map(|k| node(k, depth + 1)).collect())
}

/// None for separators and hidden entries: Window Maker's menus have no separators.
fn entry(id: i32, p: &Props, sub: Vec<Entry>) -> Option<Entry> {
    let s = |k: &str| p.get(k).and_then(|v| v.downcast_ref::<&str>().ok()).unwrap_or("");
    let b = |k: &str| p.get(k).and_then(|v| v.downcast_ref::<bool>().ok()).unwrap_or(true);
    if !b("visible") || s("type") == "separator" {
        return None;
    }
    let on = p.get("toggle-state").and_then(|v| v.downcast_ref::<i32>().ok()).unwrap_or(0) == 1;
    let mark = match s("toggle-type") {
        "checkmark" => Some(if on { 'x' } else { ' ' }),
        "radio" => Some(if on { 'o' } else { ' ' }),
        _ => None,
    };
    let parent = s("children-display") == "submenu";
    Some(Entry { id, text: label(s("label")), enabled: b("enabled") && !(parent && sub.is_empty()), mark, sub })
}

/// "_" marks the access key, "__" is an underscore.
fn label(s: &str) -> String {
    let mut o = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '_' if it.peek() == Some(&'_') => o.push(it.next().unwrap_or('_')),
            '_' => {}
            '\n' | '\t' => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

const MENU: &str = "com.canonical.dbusmenu";

fn menu_event(c: &Connection, it: &Item, id: i32, what: &str) -> zbus::Result<()> {
    let p = Proxy::new(c, split(&it.addr).0, it.menu.clone().unwrap_or_default(), MENU)?;
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as u32;
    // Nobody waits for the answer: some programs open a dialog first.
    p.call_noreply("Event", &(id, what, Value::from(0i32), t))
}

fn fetch_menu(c: &Connection, it: &Item) -> zbus::Result<Vec<Entry>> {
    let p = Proxy::new(c, split(&it.addr).0, it.menu.clone().unwrap_or_default(), MENU)?;
    // Many programs fill their menus only when asked; not all of them know the call.
    let about = |id: i32| p.call::<_, _, bool>("AboutToShow", &(id,)).unwrap_or(false);
    let get = || -> zbus::Result<Vec<Entry>> {
        let none: Vec<&str> = vec![];
        let (_, (_, _, kids)): (u32, (i32, Props, Vec<OwnedValue>)) = p.call("GetLayout", &(0i32, -1i32, none))?;
        Ok(kids.iter().filter_map(|k| node(k, 0)).collect())
    };
    about(0);
    let _ = menu_event(c, it, 0, "opened");
    let l = get()?;
    fn parents(l: &[Entry], out: &mut Vec<i32>) {
        for e in l.iter().filter(|e| !e.sub.is_empty() || !e.enabled) {
            out.push(e.id);
            parents(&e.sub, out);
        }
    }
    let mut ids = vec![];
    parents(&l, &mut ids);
    // Asked for all of them, even if one already said yes.
    let fresh = ids.into_iter().take(40).filter(|i| about(*i)).count();
    if fresh > 0 {
        return get();
    }
    Ok(l)
}

fn split(addr: &str) -> (String, String) {
    match addr.find('/') {
        Some(i) => (addr[..i].into(), addr[i..].into()),
        None => (addr.into(), "/StatusNotifierItem".into()),
    }
}

struct Watcher {
    items: Names,
    wake: mpsc::Sender<()>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &self,
        service: &str,
        #[zbus(header)] hdr: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] em: zbus::object_server::SignalEmitter<'_>,
    ) {
        let sender = hdr.sender().map(|s| s.to_string()).unwrap_or_default();
        let addr = if service.starts_with('/') { format!("{sender}{service}") } else { format!("{service}/StatusNotifierItem") };
        {
            let mut l = self.items.lock().unwrap();
            if l.contains(&addr) {
                return;
            }
            l.push(addr.clone());
        }
        let _ = Self::status_notifier_item_registered(&em, &addr).await;
        let _ = self.wake.send(());
    }
    fn register_status_notifier_host(&self, _service: &str) {}
    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.lock().unwrap().clone()
    }
    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }
    #[zbus(signal)]
    async fn status_notifier_item_registered(em: &zbus::object_server::SignalEmitter<'_>, service: &str) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn status_notifier_item_unregistered(em: &zbus::object_server::SignalEmitter<'_>, service: &str) -> zbus::Result<()>;
}

fn pixmap(v: &OwnedValue) -> Option<Image> {
    let l: Vec<(i32, i32, Vec<u8>)> = v.try_clone().ok()?.try_into().ok()?;
    let ok = |(w, h, d): &&(i32, i32, Vec<u8>)| *w > 0 && *h > 0 && *w <= 1024 && *h <= 1024 && d.len() == (*w * *h * 4) as usize;
    // The smallest image that is large enough, otherwise the largest one.
    let best = l.iter().filter(ok).min_by_key(|(w, ..)| if *w >= ICON { *w } else { 10000 - *w })?;
    let rgba: Vec<u8> = best.2.chunks_exact(4).flat_map(|c| [c[1], c[2], c[3], c[0]]).collect();
    Some(Image::from_rgba(best.0 as u32, best.1 as u32, &rgba).fit(ICON))
}

fn fetch(c: &Connection, addr: &str, cache: &mut HashMap<(String, String), Option<Image>>) -> Option<Item> {
    let (name, path) = split(addr);
    let p = Proxy::new(c, name, path, "org.freedesktop.DBus.Properties").ok()?;
    let m: HashMap<String, OwnedValue> = p.call("GetAll", &(ITEM,)).ok()?;
    let s = |k: &str| m.get(k).and_then(|v| v.downcast_ref::<&str>().ok().map(String::from)).unwrap_or_default();
    if s("Status") == "Passive" {
        return None;
    }
    let kind = if s("Status") == "NeedsAttention" && (!s("AttentionIconName").is_empty()) { "Attention" } else { "" };
    let (theme, icon) = (s("IconThemePath"), s(&format!("{kind}IconName")));
    let named = cache
        .entry((theme.clone(), icon.clone()))
        .or_insert_with(|| load_icon(&icon, ICON, Some(PathBuf::from(&theme)).filter(|_| !theme.is_empty()).as_deref()))
        .clone();
    let icon = named.or_else(|| m.get("IconPixmap").and_then(pixmap)).unwrap_or_else(|| {
        let mut i = Image::new(ICON, ICON, 0);
        i.fill(6, 6, 12, 12, 0xffaaaaaa);
        i
    });
    let menu_only = m.get("ItemIsMenu").and_then(|v| v.downcast_ref::<bool>().ok()).unwrap_or(false);
    let menu = m.get("Menu").and_then(|v| v.try_clone().ok()).and_then(|v| OwnedObjectPath::try_from(v).ok()).map(|p| p.to_string());
    // Some programs announce such a path when they have none.
    let menu = menu.filter(|p| !matches!(p.as_str(), "/" | "/NO_DBUSMENU"));
    let title = [s("Title"), s("Id")].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
    Some(Item { addr: addr.into(), icon, menu_only, title, menu })
}

fn serve(out: Arc<Mutex<Vec<Item>>>, calls: mpsc::Receiver<Call>, ready: Ready, waker: Waker) -> zbus::Result<()> {
    let names: Names = Default::default();
    let (wake, woken) = mpsc::channel();
    let c = connection::Builder::session()?.serve_at(WATCHER_PATH, Watcher { items: names.clone(), wake: wake.clone() })?.build()?;
    let own = match c.request_name_with_flags(WATCHER, zbus::fdo::RequestNameFlags::DoNotQueue.into()) {
        Ok(_) => true,
        Err(zbus::Error::NameTaken) => false,
        Err(e) => return Err(e),
    };
    let host = format!("org.kde.StatusNotifierHost-{}-1", std::process::id());
    c.request_name(host.as_str())?;
    let remote = Proxy::new(&c, WATCHER, WATCHER_PATH, WATCHER)?;
    if !own {
        let _: zbus::Result<()> = remote.call("RegisterStatusNotifierHost", &(host.as_str(),));
    }
    for rule in ["type='signal',interface='org.kde.StatusNotifierItem'", "type='signal',interface='org.kde.StatusNotifierWatcher'"] {
        let it = MessageIterator::for_match_rule(rule, &c, Some(64))?;
        let w = wake.clone();
        std::thread::spawn(move || {
            for _ in it {
                if w.send(()).is_err() {
                    break;
                }
            }
        });
    }
    let c2 = c.clone();
    std::thread::spawn(move || {
        let item = |addr: &str, method: &str, arg: i32| -> zbus::Result<()> {
            let (name, path) = split(addr);
            let p = Proxy::new(&c2, name, path, ITEM)?;
            if method == "Scroll" {
                p.call(method, &(arg, "vertical"))
            } else {
                p.call(method, &(0i32, 0i32))
            }
        };
        for call in calls {
            let (what, r) = match call {
                Call::Item(addr, method, arg) => (format!("{addr} {method}"), item(&addr, method, arg)),
                Call::Menu(it) => match fetch_menu(&c2, &it) {
                    Ok(l) if !l.is_empty() => {
                        *ready.lock().unwrap() = Some((it, l));
                        waker.wake();
                        continue;
                    }
                    // Programs that draw their menu themselves.
                    _ => (format!("{} ContextMenu", it.addr), item(&it.addr, "ContextMenu", 0)),
                },
                Call::Chosen(it, id) => {
                    let r = id.map_or(Ok(()), |i| menu_event(&c2, &it, i, "clicked"));
                    (format!("{} menu", it.addr), r.and(menu_event(&c2, &it, 0, "closed")))
                }
            };
            if let Err(e) = r {
                eprintln!("wmsystemtray: {what}: {e}");
            }
        }
    });
    let dbus = DBusProxy::new(&c)?;
    let mut cache = HashMap::new();
    loop {
        let list: Vec<String> = if own {
            let mut l = names.lock().unwrap().clone();
            l.retain(|a| split(a).0.as_str().try_into().ok().and_then(|n| dbus.name_has_owner(n).ok()).unwrap_or(false));
            names.lock().unwrap().retain(|a| l.contains(a));
            l
        } else {
            // Read fresh: proxies cache properties and this one has no change signal.
            Proxy::new(&c, WATCHER, WATCHER_PATH, "org.freedesktop.DBus.Properties")?
                .call::<_, _, OwnedValue>("Get", &(WATCHER, "RegisteredStatusNotifierItems"))
                .ok()
                .and_then(|v| v.try_into().ok())
                .unwrap_or_default()
        };
        *out.lock().unwrap() = list.iter().filter_map(|a| fetch(&c, a, &mut cache)).collect();
        let _ = woken.recv_timeout(Duration::from_secs(5));
        // Collapse bursts of change signals into one refresh.
        std::thread::sleep(Duration::from_millis(50));
        while woken.try_recv().is_ok() {}
    }
}

/// Where the pointer is; only Window Maker knows.
fn pointer() -> zbus::Result<(i32, i32)> {
    let p = "org.windowmaker.Alya";
    Connection::session()?.call_method(Some(p), "/org/windowmaker/Alya/Pointer", Some("org.windowmaker.Alya.Pointer"), "Get", &())?.body().deserialize()
}

struct Tray {
    items: Arc<Mutex<Vec<Item>>>,
    /// those of X11 programs, once asked for
    old: Option<Arc<xembed::Tray>>,
    calls: mpsc::Sender<Call>,
    /// the other end, until the D-Bus thread starts
    rx: Option<mpsc::Receiver<Call>>,
    ready: Ready,
    shown: Option<Item>,
    arrows: Image,
    page: usize,
    pressed: i32,
}

impl Tray {
    fn all(&self) -> Vec<Item> {
        let mut v = self.items.lock().unwrap().clone();
        if let Some(o) = &self.old {
            v.extend(o.items.lock().unwrap().iter().cloned());
        }
        v
    }
    /// For an X11 program: true if this was one.
    fn press(&self, i: &Item, button: u8) -> bool {
        let (Some(w), Some(o)) = (xembed::owns(&i.addr), self.old.clone()) else { return false };
        std::thread::spawn(move || {
            let at = pointer().unwrap_or_default();
            if let Err(e) = o.click(w, button, at) {
                eprintln!("wmsystemtray: X11: {e}");
            }
        });
        true
    }
    fn pages(&self) -> usize {
        self.all().len().div_ceil(4).max(1)
    }
    fn at(&self, x: i32, y: i32) -> Option<Item> {
        let (cx, cy) = ((x - 7) / 25, (y - 4) / 25);
        if x < 7 || y < 4 || cx > 1 || cy > 1 {
            return None;
        }
        self.all().get(self.page * 4 + (cy * 2 + cx) as usize).cloned()
    }
}

impl App for Tray {
    fn start(&mut self, w: Waker) {
        let (out, ready) = (self.items.clone(), self.ready.clone());
        let Some(rx) = self.rx.take() else { return };
        self.old = xembed::start(Arc::default());
        std::thread::spawn(move || {
            if let Err(e) = serve(out, rx, ready, w) {
                eprintln!("wmsystemtray: D-Bus: {e}");
            }
        });
    }
    fn menu(&mut self) -> Option<(String, Vec<Entry>)> {
        let (it, l) = self.ready.lock().unwrap().take()?;
        let t = it.title.clone();
        self.shown = Some(it);
        Some((t, l))
    }
    fn chosen(&mut self, id: Option<i32>) {
        if let Some(it) = self.shown.take() {
            let _ = self.calls.send(Call::Chosen(it, id));
        }
    }
    fn tick(&mut self, o: &mut Image) -> Duration {
        let pages = self.pages();
        self.page = self.page.min(pages - 1);
        let mut bg = Image::new(56, 58, 0xff202020);
        texture::bevel(&mut bg, texture::Relief::Sunken);
        *o = Image::new(64, 64, 0);
        o.draw(&bg, 4, 3);
        for (i, it) in self.all().iter().skip(self.page * 4).take(4).enumerate() {
            let (x, y) = (7 + (i as i32 % 2) * 25, 4 + (i as i32 / 2) * 25);
            o.draw(&it.icon, x + (ICON - it.icon.w) / 2, y + (ICON - it.icon.h) / 2);
        }
        if pages > 1 {
            // Rows of the pixmap: unavailable, normal, pressed.
            let row = |on: bool, p: i32| {
                if !on {
                    0
                } else if self.pressed == p {
                    20
                } else {
                    10
                }
            };
            o.copy(&self.arrows, 0, row(self.page > 0, 1), 15, 10, 16, 51);
            o.copy(&self.arrows, 15, row(self.page + 1 < pages, 2), 15, 10, 33, 51);
        }
        Duration::from_millis(250)
    }
    fn grip(&self, _: i32, y: i32) -> bool {
        y >= 51
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(b, x, y) if y >= 51 && b == 1 => {
                self.pressed = if x < 32 { 1 } else { 2 };
                if self.pressed == 1 {
                    self.page = self.page.saturating_sub(1);
                } else if self.page + 1 < self.pages() {
                    self.page += 1;
                }
            }
            Event::Press(b, x, y) => {
                if let Some(i) = self.at(x, y).filter(|i| !self.press(i, b as u8)) {
                    let _ = self.calls.send(match b {
                        1 if !i.menu_only => Call::Item(i.addr, "Activate", 0),
                        2 => Call::Item(i.addr, "SecondaryActivate", 0),
                        _ if i.menu.is_some() => Call::Menu(i),
                        _ => Call::Item(i.addr, "ContextMenu", 0),
                    });
                }
            }
            Event::Release(..) => self.pressed = 0,
            Event::Wheel(d, x, y) => {
                if let Some(i) = self.at(x, y).filter(|i| !self.press(i, if d < 0 { 4 } else { 5 })) {
                    let _ = self.calls.send(Call::Item(i.addr, "Scroll", d * 120));
                }
            }
            _ => return false,
        }
        true
    }
}

fn main() {
    dockapp::args("wmsystemtray", &[], &[]);
    let items: Arc<Mutex<Vec<Item>>> = Default::default();
    let (calls, rx) = mpsc::channel();
    let arrows = Image::from_xpm(include_str!("../data/wmsystemtray.xpm")).expect("built-in pixmap");
    dockapp::main("wmsystemtray", Tray { items, old: None, calls, rx: Some(rx), ready: Ready::default(), shown: None, arrows, page: 0, pressed: 0 });
}

#[test]
fn addresses() {
    assert_eq!(split(":1.5/a/b"), (":1.5".into(), "/a/b".into()));
    assert_eq!(split("org.x"), ("org.x".into(), "/StatusNotifierItem".into()));
}

#[test]
fn menus() {
    let p = |l: &[(&str, Value)]| l.iter().map(|(k, v)| (k.to_string(), v.try_to_owned().unwrap())).collect::<Props>();
    assert_eq!(label("_Datei__x"), "Datei_x");
    assert!(entry(1, &p(&[("type", "separator".into())]), vec![]).is_none());
    assert!(entry(1, &p(&[("visible", false.into())]), vec![]).is_none());
    let e = entry(7, &p(&[("label", "Ton".into()), ("toggle-type", "checkmark".into()), ("toggle-state", 1i32.into())]), vec![]).unwrap();
    assert_eq!((e.id, e.text.as_str(), e.mark, e.enabled), (7, "Ton", Some('x'), true));
}
