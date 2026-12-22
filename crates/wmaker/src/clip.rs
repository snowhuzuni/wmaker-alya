//! What the window manager itself does with the clipboard: it offers pictures of the screen and remembers what
//! was copied. The history stays in memory only and ends with the session.
use crate::menu::{item, Act, Item};
use crate::state::{tr, State};
use crate::wallpaper::Msg;
use smithay::wayland::selection::data_device::{current_data_device_selection_userdata, request_data_device_client_selection, set_data_device_selection};
use smithay::wayland::selection::SelectionTarget;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::Arc;

/// Text under the names X11 and Wayland programs ask for, the best one first
const TEXT: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT", "STRING"];
const PNG: &str = "image/png";
/// Password managers mark what nobody may keep.
const SECRET: &str = "x-kde-passwordManagerHint";
const ENTRIES: usize = 20;
const MAX_TEXT: usize = 1 << 20;
const MAX_PICTURE: usize = 32 << 20;

/// Who answers when a program pastes something that no Wayland program offers.
#[derive(Clone)]
pub enum Sel {
    X11,
    Own(Arc<Clip>),
}

pub struct Clip {
    mimes: &'static [&'static str],
    data: Vec<u8>,
    label: String,
}

// Copied texts must not end up in a log.
impl std::fmt::Debug for Clip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Clip({} bytes)", self.data.len())
    }
}

impl Clip {
    pub fn png(data: Vec<u8>) -> Clip {
        let n = |at: usize| data.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        let label = format!("{} {} x {}", tr("Bild", "Picture"), n(16), n(20));
        Clip { mimes: &[PNG], data, label }
    }
    fn text(data: Vec<u8>) -> Option<Clip> {
        let s = String::from_utf8_lossy(&data);
        let label: String = s.split_whitespace().take(40).collect::<Vec<_>>().join(" ").chars().take(120).collect();
        (!label.is_empty()).then(|| Clip { mimes: &TEXT, label, data })
    }
}

/// The form in which something copied is remembered, or None for secrets and everything without a common form.
fn wanted(mimes: &[String]) -> Option<&'static str> {
    if mimes.iter().any(|m| m == SECRET) {
        return None;
    }
    TEXT.iter().chain([&PNG]).find(|t| mimes.iter().any(|m| m == *t)).copied()
}

/// Reads everything, unless it is too much or the program stops answering.
fn read_all(mut from: std::io::PipeReader, max: usize) -> Option<Vec<u8>> {
    let (mut v, mut b) = (vec![], [0u8; 65536]);
    loop {
        let mut p = libc::pollfd { fd: from.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid entry.
        if unsafe { libc::poll(&mut p, 1, 5000) } != 1 {
            return None;
        }
        match from.read(&mut b) {
            Ok(0) => return Some(v),
            Ok(n) if v.len() + n <= max => v.extend_from_slice(&b[..n]),
            _ => return None,
        }
    }
}

/// The other side may be slow, so this does not happen on the main thread.
pub fn serve(c: &Arc<Clip>, to: OwnedFd) {
    let c = c.clone();
    std::thread::spawn(move || {
        let _ = std::fs::File::from(to).write_all(&c.data);
    });
}

impl State {
    /// Puts something into the clipboard.
    pub fn offer(&mut self, c: Arc<Clip>) {
        let mimes: Vec<String> = c.mimes.iter().map(|m| m.to_string()).collect();
        set_data_device_selection(&self.dh, &self.seat, mimes.clone(), Sel::Own(c.clone()));
        if let Some(x) = &mut self.xwm {
            if let Err(e) = x.new_selection(SelectionTarget::Clipboard, Some(mimes)) {
                eprintln!("wmaker: clipboard for X11: {e}");
            }
        }
        self.keep(c);
    }

    fn keep(&mut self, c: Arc<Clip>) {
        if self.cfg.flag("ClipboardHistory") {
            self.clips.retain(|o| o.data != c.data);
            self.clips.insert(0, c);
            self.clips.truncate(ENTRIES);
        }
    }

    /// A program copied something.
    pub fn copied(&mut self, mimes: &[String]) {
        if !self.cfg.flag("ClipboardHistory") || self.greeter.is_some() {
            return;
        }
        if let Some(m) = wanted(mimes) {
            // It can only be asked for once it is in place.
            self.handle.insert_idle(move |s| s.fetch_copied(m));
        }
    }

    fn fetch_copied(&mut self, mime: &'static str) {
        let Ok((from, to)) = std::io::pipe() else { return };
        let owner = current_data_device_selection_userdata(&self.seat).map(|u| u.clone());
        let r = match (owner, &mut self.xwm) {
            (Some(Sel::Own(_)), _) | (Some(Sel::X11), None) => return,
            (Some(Sel::X11), Some(x)) => x.send_selection(SelectionTarget::Clipboard, mime.into(), to.into()).map_err(|e| e.to_string()),
            (None, _) => request_data_device_client_selection(&self.seat, mime.into(), to.into()).map_err(|e| e.to_string()),
        };
        if let Err(e) = r {
            return eprintln!("wmaker: clipboard history: {e}");
        }
        let tx = self.loader.sender();
        std::thread::spawn(move || {
            let c = if mime == PNG { read_all(from, MAX_PICTURE).filter(|d| !d.is_empty()).map(Clip::png) } else { read_all(from, MAX_TEXT).and_then(Clip::text) };
            if let Some(c) = c.map(Arc::new) {
                let _ = tx.send(Msg::Do(Box::new(move |s| s.keep(c))));
            }
        });
    }

    pub fn clip_menu(&self) -> Vec<Item> {
        if self.clips.is_empty() {
            return vec![item(tr("Noch nichts kopiert", "Nothing copied yet"), Act::None).on(false)];
        }
        let mut v: Vec<Item> = self.clips.iter().map(|c| item(self.cfg.look.font.shrink(&c.label, 320), Act::Clip(c.clone()))).collect();
        v.push(item(tr("Verlauf leeren", "Clear the history"), Act::ClipClear));
        v
    }
}

#[test]
fn choices() {
    let w = |l: &[&str]| wanted(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(w(&["STRING", "text/html", "UTF8_STRING"]), Some("UTF8_STRING"));
    assert_eq!(w(&["image/png", "text/plain"]), Some("text/plain"));
    assert_eq!(w(&["text/plain", SECRET]), None);
    assert_eq!(w(&["text/uri-list"]), None);
    assert_eq!(Clip::text(b"  a\n b ".to_vec()).unwrap().label, "a b");
    assert!(Clip::text(b" \n".to_vec()).is_none());
}
