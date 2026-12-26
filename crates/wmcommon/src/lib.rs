//! Shared pieces of Window Maker Alya: property lists, software drawing and icon lookup.
pub mod desktop;
pub mod image;
pub mod led;
pub mod look;
pub mod palette;
pub mod prefs;
pub mod proplist;
pub mod text;
pub mod texture;
pub use image::Image;
pub use prefs::tr;
pub use proplist::Pl;
pub mod saver;

/// Date and time for the log of the session.
pub fn stamp() -> String {
    // SAFETY: both pointers refer to live locals.
    let tm = unsafe {
        let (t, mut tm) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
        libc::localtime_r(&t, &mut tm);
        tm
    };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// A line of Window Maker in the log. Written in one piece, as many programs share that file.
#[macro_export]
macro_rules! log {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = std::io::stderr().write_all(format!("{} wmaker: {}\n", $crate::stamp(), format_args!($($t)*)).as_bytes());
    }};
}

#[test]
fn stamps() {
    let s = stamp();
    assert!(s.len() == 19 && s.as_bytes()[4] == b'-' && s.as_bytes()[13] == b':', "{s}");
}
