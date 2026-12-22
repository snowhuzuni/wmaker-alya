//! What PipeWire knows, read with pw-dump and changed with wpctl and pw-metadata. These come with PipeWire and
//! WirePlumber and do not care which init system is running.
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use wings::Waker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sink,
    Source,
    /// a program that plays, or one that records
    Play,
    Rec,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: u32,
    pub serial: i64,
    pub kind: Kind,
    name: String,
    pub text: String,
    /// percent, as wpctl counts
    pub vol: i32,
    pub muted: bool,
    /// used by everything that does not ask for another one
    pub default: bool,
    /// the device a program uses now
    pub at: Option<u32>,
    /// the user has chosen that device
    pub pinned: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sound {
    /// None: not asked yet
    pub on: Option<bool>,
    pub nodes: Vec<Node>,
}

impl Sound {
    pub fn all(&self, k: Kind) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(move |n| n.kind == k)
    }
    pub fn default(&self, k: Kind) -> Option<&Node> {
        self.all(k).find(|n| n.default)
    }
    pub fn get(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Vol(u32, i32),
    Mute(u32, bool),
    Default(u32),
    /// program, and the serial of the device; None is the default device
    Move(u32, Option<i64>),
}

fn parse(map: &BTreeMap<u32, Value>) -> Vec<Node> {
    let (mut sink, mut source) = (String::new(), String::new());
    let (mut pinned, mut links) = (vec![], vec![]);
    for o in map.values() {
        if o["props"]["metadata.name"] == "default" {
            for m in o["metadata"].as_array().into_iter().flatten() {
                let name = || m["value"]["name"].as_str().unwrap_or("").to_string();
                match m["key"].as_str() {
                    Some("default.audio.sink") => sink = name(),
                    Some("default.audio.source") => source = name(),
                    // -1 means: no wish
                    Some("target.object" | "target.node") if m["value"].as_i64() != Some(-1) && m["value"] != "-1" => pinned.extend(m["subject"].as_u64()),
                    _ => {}
                }
            }
        }
        if o["type"].as_str().is_some_and(|t| t.ends_with(":Link")) {
            let id = |k: &str| o["info"][k].as_u64();
            links.extend(id("output-node-id").zip(id("input-node-id")));
        }
    }
    let mut v: Vec<Node> = map
        .iter()
        .filter_map(|(id, o)| {
            let p = &o["info"]["props"];
            let s = |k: &str| p[k].as_str().filter(|s| !s.is_empty());
            let kind = match s("media.class")? {
                "Audio/Sink" | "Audio/Duplex" => Kind::Sink,
                "Audio/Source" | "Audio/Source/Virtual" => Kind::Source,
                "Stream/Output/Audio" => Kind::Play,
                // wmamp only looks at what the speakers play; that is no recording.
                "Stream/Input/Audio" if s("node.name") != Some("wmamp") => Kind::Rec,
                _ => return None,
            };
            let name = s("node.name").unwrap_or("").to_string();
            let props = o["info"]["params"]["Props"].as_array().into_iter().flatten().find(|p| p["channelVolumes"].is_array());
            let loud = props.and_then(|p| p["channelVolumes"].as_array()?.iter().filter_map(Value::as_f64).reduce(f64::max)).unwrap_or(1.0);
            let device = matches!(kind, Kind::Sink | Kind::Source);
            let text = if device { s("node.description").or(s("node.nick")) } else { s("application.name").or(s("node.description")).or(s("media.name")) };
            let me = u64::from(*id);
            let at = match kind {
                Kind::Play => links.iter().find(|l| l.0 == me).map(|l| l.1),
                Kind::Rec => links.iter().find(|l| l.1 == me).map(|l| l.0),
                _ => None,
            };
            Some(Node {
                id: *id,
                serial: p["object.serial"].as_i64().or_else(|| s("object.serial")?.parse().ok()).unwrap_or(-1),
                kind,
                text: text.unwrap_or(&name).to_string(),
                // Loudness grows with the cube root of the factor.
                vol: (loud.max(0.0).cbrt() * 100.0).round() as i32,
                muted: props.is_some_and(|p| p["mute"] == true),
                default: device && name == if kind == Kind::Sink { sink.as_str() } else { source.as_str() },
                at: at.map(|a| a as u32),
                pinned: !device && pinned.contains(&me),
                name,
            })
        })
        .collect();
    // Two of the same program are told apart by what they play.
    let mut seen: HashMap<String, usize> = HashMap::new();
    v.iter().filter(|n| matches!(n.kind, Kind::Play | Kind::Rec)).for_each(|n| *seen.entry(n.text.clone()).or_default() += 1);
    for n in v.iter_mut().filter(|n| matches!(n.kind, Kind::Play | Kind::Rec) && seen[&n.text] > 1) {
        if let Some(m) = map[&n.id]["info"]["props"]["media.name"].as_str() {
            n.text = format!("{}: {m}", n.text);
        }
    }
    v
}

fn key(o: Value) -> Option<(u32, Value)> {
    Some((o["id"].as_u64()? as u32, o))
}

fn dump(id: Option<u32>) -> Option<BTreeMap<u32, Value>> {
    let o = Command::new("pw-dump")
        .arg("--no-colors")
        .args(id.map(|i| i.to_string()))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let v: Vec<Value> = serde_json::from_slice(&o.stdout).ok()?;
    Some(v.into_iter().filter_map(key).collect())
}

/// Asks a single time.
pub fn once() -> Option<Sound> {
    Some(Sound { on: Some(true), nodes: parse(&dump(None)?) })
}

/// Follows PipeWire for as long as the program runs, also when it is restarted.
pub fn watch(s: Arc<Mutex<Sound>>, waker: Waker) {
    std::thread::spawn(move || loop {
        let mut c = Command::new("pw-dump");
        c.args(["--monitor", "--no-colors"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        // SAFETY: prctl is async-signal-safe. Otherwise pw-dump would go on until the next change of something.
        unsafe {
            c.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        if let Ok(mut ch) = c.spawn() {
            let mut map: BTreeMap<u32, Value> = BTreeMap::new();
            let out = std::io::BufReader::new(ch.stdout.take().expect("piped"));
            for list in serde_json::Deserializer::from_reader(out).into_iter::<Vec<Value>>() {
                let Ok(list) = list else { break };
                for o in list {
                    let Some((id, o)) = key(o) else { continue };
                    if o.get("info").is_some_and(Value::is_null) {
                        map.remove(&id);
                    } else if o["props"]["metadata.name"] == "default" && map.contains_key(&id) {
                        // Only what changed is listed here, and nothing at all for what was deleted.
                        map.extend(dump(Some(id)).unwrap_or_default().remove_entry(&id));
                    } else {
                        map.insert(id, o);
                    }
                }
                let new = Sound { on: Some(true), nodes: parse(&map) };
                let mut s = s.lock().unwrap();
                if *s != new {
                    *s = new;
                    waker.wake();
                }
            }
            let _ = ch.kill();
            let _ = ch.wait();
        }
        *s.lock().unwrap() = Sound { on: Some(false), nodes: vec![] };
        waker.wake();
        std::thread::sleep(Duration::from_secs(2));
    });
}

fn run(prog: &str, args: &[&str]) {
    match Command::new(prog).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output() {
        Ok(o) if o.status.success() => {}
        Ok(o) => eprintln!("wmsound: {prog} {}: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim()),
        Err(e) => eprintln!("wmsound: {prog}: {e}"),
    }
}

/// Carries out changes one after the other. A slider that is dragged may be faster than that.
pub fn commands() -> mpsc::Sender<Cmd> {
    let (tx, rx) = mpsc::channel::<Cmd>();
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let all: Vec<Cmd> = std::iter::once(first).chain(rx.try_iter()).collect();
            for (i, c) in all.iter().enumerate() {
                match c {
                    Cmd::Vol(id, _) if all[i + 1..].iter().any(|d| matches!(d, Cmd::Vol(j, _) if j == id)) => {}
                    Cmd::Vol(id, v) => run("wpctl", &["set-volume", &id.to_string(), &format!("{v}%")]),
                    Cmd::Mute(id, on) => run("wpctl", &["set-mute", &id.to_string(), if *on { "1" } else { "0" }]),
                    Cmd::Default(id) => run("wpctl", &["set-default", &id.to_string()]),
                    Cmd::Move(id, Some(s)) => run("pw-metadata", &["-n", "default", &id.to_string(), "target.object", &s.to_string(), "Spa:Id"]),
                    Cmd::Move(id, None) => run("pw-metadata", &["-n", "default", "-d", &id.to_string(), "target.object"]),
                }
            }
        }
    });
    tx
}

#[test]
fn reads_the_dump() {
    let v: Vec<Value> = serde_json::from_str(include_str!("../tests/dump.json")).unwrap();
    let s = Sound { on: Some(true), nodes: parse(&v.into_iter().filter_map(key).collect()) };
    let d = s.default(Kind::Sink).unwrap();
    assert_eq!((d.id, d.text.as_str(), d.vol, d.muted), (50, "Lautsprecher", 40, false));
    assert_eq!(s.default(Kind::Source).map(|n| (n.id, n.vol, n.muted)), Some((52, 100, true)));
    let p: Vec<_> = s.all(Kind::Play).map(|n| (n.text.as_str(), n.at, n.pinned)).collect();
    assert_eq!(p, [("Brave: Musik", Some(50), false), ("Brave: Film", Some(51), true)]);
}
