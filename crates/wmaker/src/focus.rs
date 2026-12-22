//! Keyboard focus: a Wayland surface or an X11 window, which needs the X11 focus as well.
use crate::state::State;
use smithay::backend::input::{InputTime, KeyState};
use smithay::desktop::PopupKind;
use smithay::input::keyboard::{KeyboardTarget, KeysymHandle, ModifiersState};
use smithay::input::Seat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Serial};
use smithay::wayland::seat::WaylandFocus;
use smithay::xwayland::X11Surface;
use std::borrow::Cow;

#[derive(Debug, Clone, PartialEq)]
pub enum KeyboardFocus {
    Wl(WlSurface),
    X11(X11Surface),
}

impl KeyboardFocus {
    fn inner(&self) -> &dyn KeyboardTarget<State> {
        match self {
            KeyboardFocus::Wl(s) => s,
            KeyboardFocus::X11(x) => x,
        }
    }
}

impl IsAlive for KeyboardFocus {
    fn alive(&self) -> bool {
        match self {
            KeyboardFocus::Wl(s) => s.alive(),
            KeyboardFocus::X11(x) => x.alive(),
        }
    }
}

impl WaylandFocus for KeyboardFocus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        match self {
            KeyboardFocus::Wl(s) => Some(Cow::Borrowed(s)),
            KeyboardFocus::X11(x) => x.wl_surface().map(Cow::Owned),
        }
    }
}

impl From<PopupKind> for KeyboardFocus {
    fn from(p: PopupKind) -> Self {
        KeyboardFocus::Wl(p.wl_surface().clone())
    }
}

impl From<KeyboardFocus> for WlSurface {
    fn from(f: KeyboardFocus) -> Self {
        // Only used for the popup grabs of Wayland clients, which always have a surface.
        f.wl_surface().expect("popup focus has a surface").into_owned()
    }
}

impl KeyboardTarget<State> for KeyboardFocus {
    fn enter(&self, seat: &Seat<State>, d: &mut State, keys: Vec<KeysymHandle<'_>>, serial: Serial) {
        self.inner().enter(seat, d, keys, serial)
    }
    fn leave(&self, seat: &Seat<State>, d: &mut State, serial: Serial) {
        self.inner().leave(seat, d, serial)
    }
    fn key(&self, seat: &Seat<State>, d: &mut State, key: KeysymHandle<'_>, st: KeyState, serial: Serial, time: InputTime) {
        self.inner().key(seat, d, key, st, serial, time)
    }
    fn key_repeat(&self, seat: &Seat<State>, d: &mut State, key: KeysymHandle<'_>, serial: Serial, time: InputTime) {
        self.inner().key_repeat(seat, d, key, serial, time)
    }
    fn modifiers(&self, seat: &Seat<State>, d: &mut State, m: ModifiersState, serial: Serial) {
        self.inner().modifiers(seat, d, m, serial)
    }
}
