//! Checks the user's password with PAM, as the login screen does.
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::Path;

#[repr(C)]
struct Message {
    style: c_int,
    msg: *const c_char,
}
#[repr(C)]
struct Response {
    resp: *mut c_char,
    code: c_int,
}
#[repr(C)]
struct Conv {
    conv: extern "C" fn(c_int, *mut *const Message, *mut *mut Response, *mut c_void) -> c_int,
    data: *mut c_void,
}

#[link(name = "pam")]
extern "C" {
    fn pam_start(service: *const c_char, user: *const c_char, conv: *const Conv, h: *mut *mut c_void) -> c_int;
    fn pam_authenticate(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(h: *mut c_void, status: c_int) -> c_int;
}

const PROMPT_ECHO_OFF: c_int = 1;
const REFRESH_CRED: c_int = 0x10;
const CONV_ERR: c_int = 19;
const BUF_ERR: c_int = 5;

extern "C" fn answer(n: c_int, msgs: *mut *const Message, out: *mut *mut Response, data: *mut c_void) -> c_int {
    if n <= 0 || n > 32 || msgs.is_null() || out.is_null() || data.is_null() {
        return CONV_ERR;
    }
    // SAFETY: PAM passes n valid messages and takes ownership of the calloc'ed answers;
    // data is the CString that outlives the call of pam_authenticate.
    unsafe {
        let r = libc::calloc(n as usize, size_of::<Response>()) as *mut Response;
        if r.is_null() {
            return BUF_ERR;
        }
        for i in 0..n as usize {
            if (**msgs.add(i)).style == PROMPT_ECHO_OFF {
                (*r.add(i)).resp = libc::strdup((*(data as *const CString)).as_ptr());
            }
        }
        *out = r;
    }
    0
}

/// The PAM service to use. None means nobody could ever unlock the screen.
pub fn service() -> Option<&'static str> {
    ["wmaker-alya", "system-auth", "common-auth", "login"].into_iter().find(|s| ["/etc/pam.d", "/usr/lib/pam.d"].iter().any(|d| Path::new(d).join(s).is_file()))
}

pub fn check(service: &str, user: &str, password: Vec<u8>) -> bool {
    let (Ok(s), Ok(u)) = (CString::new(service), CString::new(user)) else { return false };
    let Ok(p) = CString::new(password) else { return false };
    let c = Conv { conv: answer, data: &p as *const CString as *mut c_void };
    let mut h = std::ptr::null_mut();
    // SAFETY: all pointers stay valid until pam_end.
    let ok = unsafe {
        if pam_start(s.as_ptr(), u.as_ptr(), &c, &mut h) != 0 {
            return false;
        }
        let r = pam_authenticate(h, 0);
        if r == 0 {
            // Renews for example Kerberos tickets; failing here does not matter.
            pam_setcred(h, REFRESH_CRED);
        }
        pam_end(h, r);
        r == 0
    };
    wings::cover::wipe(&mut p.into_bytes());
    ok
}

/// Login name and full name of the user running this.
pub fn user() -> Option<(String, String)> {
    // SAFETY: getpwuid returns a pointer to static memory, copied right away on the only thread.
    unsafe {
        let p = libc::getpwuid(libc::getuid());
        if p.is_null() {
            return None;
        }
        let s = |p: *const c_char| if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() };
        let (name, full) = (s((*p).pw_name), s((*p).pw_gecos));
        let full = full.split(',').next().unwrap_or("").to_string();
        Some((name.clone(), if full.is_empty() { name } else { full }))
    }
}
