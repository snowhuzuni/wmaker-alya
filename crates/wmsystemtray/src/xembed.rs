//! The tray of X11 (XEmbed), which Java programs, Wine and other old ones still use. Such a program hands over a little
//! window. It lives in a container outside of the screen; its picture goes into the tile, clicks go back to it.
use crate::{Image, Item, ICON};
use std::error::Error;
use std::sync::{Arc, Mutex};
use x11rb::connection::Connection;
use x11rb::protocol::composite::{self, ConnectionExt as _};
use x11rb::protocol::damage::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

type Res<T> = Result<T, Box<dyn Error>>;

/// Far from every monitor, until the first click
const AWAY: i16 = -8000;
const PREFIX: &str = "x11:";

x11rb::atom_manager! {
    Atoms: Cookies {
        _NET_SYSTEM_TRAY_OPCODE,
        _NET_SYSTEM_TRAY_ORIENTATION,
        _NET_SYSTEM_TRAY_VISUAL,
        _NET_WM_NAME,
        _XEMBED,
        _XEMBED_INFO,
        MANAGER,
    }
}

struct Icon {
    win: Window,
    /// our window around it
    frame: Window,
    damage: damage::Damage,
    /// the program wants it to be seen
    shown: bool,
    picture: Option<Image>,
    title: String,
}

pub struct Tray {
    c: RustConnection,
    root: Window,
    pub items: Arc<Mutex<Vec<Item>>>,
}

pub fn owns(addr: &str) -> Option<Window> {
    addr.strip_prefix(PREFIX)?.parse().ok()
}

/// Milliseconds as the X server counts them
fn now() -> u32 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: t is valid for writing.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    (t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000) as u32
}

/// Pixels of a window, little endian BGRA; with transparency only in windows of 32 bits, where colours are multiplied with it.
fn pixels(d: &[u8], depth: u8) -> Vec<u8> {
    let one = |c: &[u8]| {
        let a = if depth == 32 { c[3] } else { 255 };
        let f = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a as u32).min(255) as u8 };
        [f(c[2]), f(c[1]), f(c[0]), a]
    };
    d.chunks_exact(4).flat_map(one).collect()
}

/// Starts the tray in threads of its own. None without X11, or if another program is the tray already.
pub fn start(items: Arc<Mutex<Vec<Item>>>) -> Option<Arc<Tray>> {
    std::env::var_os("DISPLAY").filter(|d| !d.is_empty())?;
    let said = |e: Box<dyn Error>| eprintln!("wmsystemtray: X11: {e}");
    let (c, n) = RustConnection::connect(None).map_err(|e| said(e.into())).ok()?;
    let root = c.setup().roots[n].root;
    let t = Arc::new(Tray { c, root, items });
    let (atoms, owner) = t.claim(n).map_err(said).ok()??;
    let t2 = t.clone();
    std::thread::spawn(move || {
        let mut icons = vec![];
        loop {
            match t2.c.wait_for_event() {
                Ok(Event::SelectionClear(e)) if e.owner == owner => break,
                // Programs may vanish in the middle of everything; the next event goes on.
                Ok(e) => {
                    let _ = t2.handle(e, &atoms, owner, &mut icons);
                }
                Err(e) => {
                    said(e.into());
                    break;
                }
            }
            t2.publish(&icons);
        }
        for i in std::mem::take(&mut icons) {
            let _ = t2.release(&i);
        }
        t2.publish(&[]);
    });
    Some(t)
}

impl Tray {
    /// Becomes the tray of this X server.
    fn claim(&self, n: usize) -> Res<Option<(Atoms, Window)>> {
        let c = &self.c;
        let atoms = Atoms::new(c)?.reply()?;
        composite::query_version(c, 0, 4)?.reply()?;
        c.damage_query_version(1, 1)?.reply()?;
        let sel = c.intern_atom(false, format!("_NET_SYSTEM_TRAY_S{n}").as_bytes())?.reply()?.atom;
        if c.get_selection_owner(sel)?.reply()?.owner != x11rb::NONE {
            return Ok(None);
        }
        let s = &c.setup().roots[n];
        let w = c.generate_id()?;
        c.create_window(0, w, self.root, -1, -1, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().override_redirect(1))?;
        let visual = s.allowed_depths.iter().filter(|d| d.depth == 32).flat_map(|d| &d.visuals).find(|v| v.class == VisualClass::TRUE_COLOR).map_or(s.root_visual, |v| v.visual_id);
        c.change_property32(PropMode::REPLACE, w, atoms._NET_SYSTEM_TRAY_ORIENTATION, AtomEnum::CARDINAL, &[0])?;
        c.change_property32(PropMode::REPLACE, w, atoms._NET_SYSTEM_TRAY_VISUAL, AtomEnum::VISUALID, &[visual])?;
        let t = now();
        c.set_selection_owner(w, sel, t)?;
        if c.get_selection_owner(sel)?.reply()?.owner != w {
            return Ok(None);
        }
        // Programs that started earlier wait for this.
        c.send_event(false, self.root, EventMask::STRUCTURE_NOTIFY, ClientMessageEvent::new(32, self.root, atoms.MANAGER, [t, sel, w, 0, 0]))?;
        c.flush()?;
        Ok(Some((atoms, w)))
    }

    fn handle(&self, e: Event, a: &Atoms, owner: Window, icons: &mut Vec<Icon>) -> Res<()> {
        match e {
            Event::ClientMessage(e) if e.window == owner && e.type_ == a._NET_SYSTEM_TRAY_OPCODE && e.format == 32 => {
                let d = e.data.as_data32();
                if d[1] == 0 && icons.len() < 64 && icons.iter().all(|i| i.win != d[2]) {
                    icons.push(self.dock(d[2], a)?);
                }
            }
            Event::DamageNotify(e) => {
                if let Some(i) = icons.iter_mut().find(|i| i.damage == e.damage) {
                    self.c.damage_subtract(e.damage, x11rb::NONE, x11rb::NONE)?;
                    self.take(i)?;
                }
            }
            Event::PropertyNotify(e) => {
                let Some(i) = icons.iter_mut().find(|i| i.win == e.window) else { return Ok(()) };
                if e.atom == a._XEMBED_INFO {
                    self.show(i, a)?;
                } else if e.atom == a._NET_WM_NAME || e.atom == AtomEnum::WM_NAME.into() {
                    i.title = self.title(i.win, a);
                }
            }
            Event::ConfigureNotify(e) => {
                // It has to keep the size of its place.
                if icons.iter().any(|i| i.win == e.window) && (e.width, e.height) != (ICON as u16, ICON as u16) {
                    self.fit(e.window)?;
                }
            }
            Event::DestroyNotify(e) => self.forget(e.window, icons, true)?,
            Event::ReparentNotify(e) if icons.iter().any(|i| i.win == e.window && i.frame != e.parent) => self.forget(e.window, icons, false)?,
            _ => {}
        }
        Ok(())
    }

    fn fit(&self, w: Window) -> Res<()> {
        self.c.configure_window(w, &ConfigureWindowAux::new().x(0).y(0).width(ICON as u32).height(ICON as u32).border_width(0))?;
        Ok(self.c.flush()?)
    }

    /// Takes in the window of a program.
    fn dock(&self, win: Window, a: &Atoms) -> Res<Icon> {
        let c = &self.c;
        let (g, at) = (c.get_geometry(win)?.reply()?, c.get_window_attributes(win)?.reply()?);
        let (frame, s) = (c.generate_id()?, ICON as u16);
        let aux = CreateWindowAux::new().override_redirect(1).colormap(at.colormap).border_pixel(0).background_pixel(if g.depth == 32 { 0 } else { 0x202020 });
        c.create_window(g.depth, frame, self.root, AWAY, AWAY, s, s, 0, WindowClass::INPUT_OUTPUT, at.visual, &aux)?.check()?;
        // Window Maker leaves windows of this class out.
        c.change_property8(PropMode::REPLACE, frame, AtomEnum::WM_CLASS, AtomEnum::STRING, b"wmsystemtray-xembed\0wmsystemtray-xembed\0")?;
        // Keeps its own pixels, whatever is or is not shown of it.
        c.composite_redirect_window(frame, composite::Redirect::AUTOMATIC)?;
        c.change_window_attributes(win, &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE))?;
        // Should this program end first, the window goes back to its owner instead of being destroyed.
        c.change_save_set(SetMode::INSERT, win)?;
        c.reparent_window(win, frame, 0, 0)?.check()?;
        self.fit(win)?;
        let d = c.generate_id()?;
        c.damage_create(d, win, damage::ReportLevel::NON_EMPTY)?;
        c.map_window(frame)?;
        c.send_event(false, win, EventMask::NO_EVENT, ClientMessageEvent::new(32, win, a._XEMBED, [now(), 0, 0, frame, 0]))?;
        let mut i = Icon { win, frame, damage: d, shown: false, picture: None, title: self.title(win, a) };
        self.show(&mut i, a)?;
        Ok(i)
    }

    /// Follows the wish of the program to be visible or not.
    fn show(&self, i: &mut Icon, a: &Atoms) -> Res<()> {
        let p = self.c.get_property(false, i.win, a._XEMBED_INFO, AtomEnum::ANY, 0, 2)?.reply()?;
        i.shown = p.value32().and_then(|mut v| v.nth(1)).is_none_or(|f| f & 1 == 1);
        if i.shown {
            self.c.map_window(i.win)?;
        } else {
            self.c.unmap_window(i.win)?;
        }
        Ok(self.c.flush()?)
    }

    fn take(&self, i: &mut Icon) -> Res<()> {
        let s = ICON as u16;
        let p = self.c.get_image(ImageFormat::Z_PIXMAP, i.win, 0, 0, s, s, !0)?.reply()?;
        if p.data.len() == (ICON * ICON * 4) as usize {
            i.picture = Some(Image::from_rgba(ICON as u32, ICON as u32, &pixels(&p.data, p.depth)));
        }
        Ok(())
    }

    fn title(&self, w: Window, a: &Atoms) -> String {
        let get = |p: Atom| {
            let r = self.c.get_property(false, w, p, AtomEnum::ANY, 0, 256).ok()?.reply().ok()?;
            Some(String::from_utf8_lossy(r.value.split(|b| *b == 0).rfind(|s| !s.is_empty())?).into_owned())
        };
        get(a._NET_WM_NAME).or_else(|| get(AtomEnum::WM_NAME.into())).or_else(|| get(AtomEnum::WM_CLASS.into())).unwrap_or_default()
    }

    fn forget(&self, w: Window, icons: &mut Vec<Icon>, gone: bool) -> Res<()> {
        let Some(n) = icons.iter().position(|i| i.win == w) else { return Ok(()) };
        let i = icons.remove(n);
        if !gone {
            self.c.damage_destroy(i.damage)?;
            self.c.change_save_set(SetMode::DELETE, i.win)?;
        }
        self.c.destroy_window(i.frame)?;
        Ok(self.c.flush()?)
    }
    /// Another program is the tray from now on.
    fn release(&self, i: &Icon) -> Res<()> {
        self.c.unmap_window(i.win)?;
        self.c.reparent_window(i.win, self.root, 0, 0)?;
        self.c.destroy_window(i.frame)?;
        Ok(self.c.flush()?)
    }

    fn publish(&self, icons: &[Icon]) {
        let item = |i: &Icon| Some(Item { addr: format!("{PREFIX}{}", i.win), icon: i.picture.clone()?, menu_only: false, title: i.title.clone(), menu: None });
        *self.items.lock().unwrap_or_else(|e| e.into_inner()) = icons.iter().filter(|i| i.shown).filter_map(item).collect();
    }

    /// A click or a turn of the wheel in the middle of the icon. `at` is where the pointer is on the screen, for menus.
    pub fn click(&self, win: Window, button: u8, at: (i32, i32)) -> Res<()> {
        let c = &self.c;
        // Programs open their menu where their window is, so it goes there first.
        let frame = c.query_tree(win)?.reply()?.parent;
        if frame != self.root {
            c.configure_window(frame, &ConfigureWindowAux::new().x(at.0 - ICON / 2).y(at.1 - ICON / 2))?;
        }
        // Toolkits put windows into windows. The innermost one that wants clicks gets this one.
        let (mut w, mut best, half) = (win, win, (ICON / 2) as i16);
        let (mut x, mut y, mut to) = (half, half, (half, half));
        for _ in 0..8 {
            if c.get_window_attributes(w)?.reply()?.all_event_masks.contains(EventMask::BUTTON_PRESS) {
                (best, to) = (w, (x, y));
            }
            let t = c.translate_coordinates(win, w, half, half)?.reply()?;
            if t.child == x11rb::NONE {
                break;
            }
            let t2 = c.translate_coordinates(win, t.child, half, half)?.reply()?;
            (w, x, y) = (t.child, t2.dst_x, t2.dst_y);
        }
        let held = KeyButMask::from(1u16 << (7 + button.clamp(1, 5) as u16));
        let mut e = ButtonPressEvent {
            response_type: BUTTON_PRESS_EVENT,
            detail: button,
            sequence: 0,
            time: now(),
            root: self.root,
            event: best,
            child: x11rb::NONE,
            root_x: at.0 as i16,
            root_y: at.1 as i16,
            event_x: to.0,
            event_y: to.1,
            state: KeyButMask::default(),
            same_screen: true,
        };
        c.send_event(false, best, EventMask::BUTTON_PRESS, e)?;
        (e.response_type, e.state, e.time) = (BUTTON_RELEASE_EVENT, held, now().wrapping_add(1));
        c.send_event(false, best, EventMask::BUTTON_RELEASE, e)?;
        Ok(c.flush()?)
    }
}

#[test]
fn colours() {
    assert_eq!(pixels(&[1, 2, 3, 0], 24), [3, 2, 1, 255]);
    assert_eq!(pixels(&[0, 64, 128, 128, 9, 9, 9, 0], 32), [255, 127, 0, 128, 0, 0, 0, 0]);
    assert_eq!((owns("x11:42"), owns(":1.5/a")), (Some(42), None));
}
