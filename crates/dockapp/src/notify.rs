//! Messages to the user through the desktop's notification service.
use std::collections::HashMap;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

fn service(c: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(c, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications")
}

/// Shows a message and returns its number. `old` is replaced if it is still there. Waits for the answer, so not for
/// the main thread.
pub fn notify(app: &str, old: u32, icon: &str, title: &str, text: &str, urgent: bool) -> Option<u32> {
    let show = || -> zbus::Result<u32> {
        let hints = HashMap::from([("urgency", Value::U8(if urgent { 2 } else { 1 }))]);
        service(&Connection::session()?)?.call("Notify", &(app, old, icon, title, text, Vec::<&str>::new(), hints, -1i32))
    };
    show().map_err(|e| eprintln!("{app}: {title}: {text} ({e})")).ok()
}

pub fn close(id: u32) {
    let _ = Connection::session().and_then(|c| service(&c)?.call::<_, _, ()>("CloseNotification", &(id,)));
}
