//! greetd's protocol: JSON messages behind their length, see greetd-ipc(7).
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender};
use wings::{cover::wipe, Waker};

pub enum Ask {
    Login(String),
    Answer(Vec<u8>),
    Cancel,
    Start(Vec<String>, Vec<String>),
}

#[derive(Debug, PartialEq)]
pub enum Reply {
    /// something to type; secret or not
    Prompt(bool, String),
    Info(String),
    /// refused: wrong password (true) or another reason
    Failed(bool, String),
    /// the user may log in
    Ready,
    /// the session starts when this program ends
    Started,
}

fn send(s: &mut UnixStream, v: &Value) -> std::io::Result<()> {
    let mut b = serde_json::to_vec(v)?;
    let r = s.write_all(&(b.len() as u32).to_ne_bytes()).and_then(|_| s.write_all(&b));
    // It may hold a password.
    wipe(&mut b);
    r
}

fn receive(s: &mut UnixStream) -> std::io::Result<Value> {
    let mut n = [0; 4];
    s.read_exact(&mut n)?;
    let n = u32::from_ne_bytes(n) as usize;
    if n > 1 << 20 {
        return Err(std::io::Error::other("message too long"));
    }
    let mut b = vec![0; n];
    s.read_exact(&mut b)?;
    Ok(serde_json::from_slice(&b)?)
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("").trim()
}

/// One request and everything up to the answer that needs the user.
fn exchange(s: &mut UnixStream, mut req: Value, tell: &dyn Fn(Reply)) -> std::io::Result<Reply> {
    loop {
        send(s, &req)?;
        if let Some(Value::String(p)) = req.get_mut("response") {
            // SAFETY: zeros are valid UTF-8.
            wipe(unsafe { p.as_bytes_mut() });
        }
        let r = receive(s)?;
        match (text(&r, "type"), text(&r, "auth_message_type")) {
            ("success", _) => return Ok(Reply::Ready),
            ("auth_message", t @ ("secret" | "visible")) => return Ok(Reply::Prompt(t == "secret", text(&r, "auth_message").into())),
            ("auth_message", _) => {
                tell(Reply::Info(text(&r, "auth_message").into()));
                req = json!({"type": "post_auth_message_response"});
            }
            (_, _) => {
                let wrong = text(&r, "error_type") == "auth_error";
                let why = text(&r, "description").to_string();
                // A failed login has to be put away before the next one.
                send(s, &json!({"type": "cancel_session"}))?;
                receive(s)?;
                return Ok(Reply::Failed(wrong, why));
            }
        }
    }
}

/// Serves requests until the sender is gone. PAM takes its time, so this has a thread of its own.
pub fn run(path: &str, asks: Receiver<Ask>, replies: Sender<Reply>, w: Waker) {
    let tell = |r: Reply| {
        let _ = replies.send(r);
        w.wake();
    };
    let mut sock: Option<UnixStream> = None;
    for a in asks {
        let start = matches!(a, Ask::Start(..));
        let cancel = matches!(a, Ask::Cancel);
        let req = match a {
            Ask::Login(u) => json!({"type": "create_session", "username": u}),
            Ask::Answer(p) => {
                let v = json!({"type": "post_auth_message_response", "response": String::from_utf8_lossy(&p)});
                let mut p = p;
                wipe(&mut p);
                v
            }
            Ask::Cancel => json!({"type": "cancel_session"}),
            Ask::Start(cmd, env) => json!({"type": "start_session", "cmd": cmd, "env": env}),
        };
        let r = (|| {
            if sock.is_none() {
                sock = Some(UnixStream::connect(path)?);
            }
            exchange(sock.as_mut().expect("just connected"), req, &tell)
        })();
        match r {
            Ok(_) if cancel => {}
            Ok(Reply::Ready) if start => tell(Reply::Started),
            Ok(r) => tell(r),
            Err(e) => {
                sock = None;
                tell(Reply::Failed(false, format!("greetd: {e}")));
            }
        }
    }
}
