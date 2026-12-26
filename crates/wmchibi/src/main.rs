//! wmchibi: a pixel companion at her desk. A left click makes her cheer, the menu chooses who sits where.
use dockapp::wmcommon::tr;
use dockapp::{App, Event, Image, Item, Settings};
use std::time::{Duration, Instant};
#[allow(dead_code)]
mod scene;
use scene::{Face, Frame, Mood, Place, Style, Who};

/// Pictures per second while she moves
const RATE: u64 = 12;
/// Seconds she cheers after a click
const CHEER: f32 = 4.0;
/// Number, name in the settings, German, English
type Row<T> = (T, &'static str, &'static str, &'static str);
/// Who, how she is dressed, whether Elfin has the darker skin
const FIGURES: [Row<(Who, Style, bool)>; 13] = [
    ((Who::Alya, Style::Normal, false), "Alya", "Alya", "Alya"),
    ((Who::Elfin, Style::Normal, false), "Elfin", "Elfin", "Elfin"),
    ((Who::Elfin, Style::DeusEx, false), "ElfinDeusEx", "Elfin (Deus Ex)", "Elfin (Deus Ex)"),
    ((Who::Elfin, Style::Xmas, false), "ElfinXmas", "Elfin (Weihnachten)", "Elfin (Christmas)"),
    ((Who::Elfin, Style::Xmas2, false), "ElfinXmas2", "Elfin (Weihnachten 2)", "Elfin (Christmas 2)"),
    ((Who::Elfin, Style::Tanker, false), "ElfinTanker", "Elfin (Panzerhaube)", "Elfin (tanker cap)"),
    ((Who::Elfin, Style::Goggles, false), "ElfinGoggles", "Elfin (Panzerhaube, Brille)", "Elfin (tanker cap, goggles)"),
    ((Who::Elfin, Style::Normal, true), "ElfinTan", "Elfin (dunkel)", "Elfin (dark)"),
    ((Who::Elfin, Style::DeusEx, true), "ElfinTanDeusEx", "Elfin (dunkel, Deus Ex)", "Elfin (dark, Deus Ex)"),
    ((Who::Elfin, Style::Xmas, true), "ElfinTanXmas", "Elfin (dunkel, Weihnachten)", "Elfin (dark, Christmas)"),
    ((Who::Elfin, Style::Xmas2, true), "ElfinTanXmas2", "Elfin (dunkel, Weihnachten 2)", "Elfin (dark, Christmas 2)"),
    ((Who::Elfin, Style::Tanker, true), "ElfinTanTanker", "Elfin (dunkel, Panzerhaube)", "Elfin (dark, tanker cap)"),
    ((Who::Elfin, Style::Goggles, true), "ElfinTanGoggles", "Elfin (dunkel, Panzerhaube, Brille)", "Elfin (dark, tanker cap, goggles)"),
];
const PLACES: [Row<Place>; 7] = [
    (Place::Auto, "Auto", "Passend zur Figur", "To suit her"),
    (Place::Office, "Office", "Büro", "Office"),
    (Place::Bunker, "Bunker", "Bunker", "Bunker"),
    (Place::Winter, "Winter", "Winter", "Winter"),
    (Place::BladeRunner, "BladeRunner", "Blade Runner", "Blade Runner"),
    (Place::NightCity, "NightCity", "Night City", "Night City"),
    (Place::Kv1, "KV1", "KV-1", "KV-1"),
];
/// None: she makes the face that suits what she does
const FACES: [Row<Option<Face>>; 13] = [
    (None, "Auto", "Von selbst", "By herself"),
    (Some(Face::Neutral), "Neutral", "Gelassen", "Calm"),
    (Some(Face::Smile), "Smile", "Fröhlich", "Cheerful"),
    (Some(Face::Happy), "Happy", "Lacht", "Laughing"),
    (Some(Face::Wink), "Wink", "Zwinkert", "Winking"),
    (Some(Face::Proud), "Proud", "Stolz", "Proud"),
    (Some(Face::Focus), "Focus", "Konzentriert", "Focused"),
    (Some(Face::Curious), "Curious", "Neugierig", "Curious"),
    (Some(Face::Tricky), "Tricky", "Knifflig", "Puzzled"),
    (Some(Face::Surprised), "Surprised", "Überrascht", "Surprised"),
    (Some(Face::Annoyed), "Annoyed", "Genervt", "Annoyed"),
    (Some(Face::Sad), "Sad", "Traurig", "Sad"),
    (Some(Face::Shy), "Shy", "Verlegen", "Shy"),
];
const FACE: i32 = 300;
const FIGURE: i32 = 100;
const PLACE: i32 = 200;
const QUIT: i32 = 400;

fn hour() -> u32 {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers refer to live locals.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        libc::localtime_r(&t, &mut tm);
    }
    tm.tm_hour as u32
}

/// What she does at second `t` of her day: a fixed round, so that nothing else has to be watched.
fn round(t: f32, night: bool) -> (Mood, Face, Mood, f32) {
    const DAY: [(Mood, Face, f32); 17] = [
        (Mood::Idle, Face::Smile, 12.0),
        (Mood::Type, Face::Focus, 25.0),
        (Mood::Think, Face::Curious, 6.0),
        (Mood::Think, Face::Tricky, 8.0),
        (Mood::Type, Face::Focus, 14.0),
        (Mood::Type, Face::Annoyed, 5.0),
        (Mood::Think, Face::Tricky, 7.0),
        (Mood::Type, Face::Focus, 16.0),
        (Mood::Idle, Face::Surprised, 2.0),
        (Mood::Done, Face::Happy, 5.0),
        (Mood::Idle, Face::Proud, 9.0),
        (Mood::Idle, Face::Neutral, 25.0),
        (Mood::Read, Face::Curious, 16.0),
        (Mood::Read, Face::Smile, 6.0),
        (Mood::Type, Face::Focus, 22.0),
        (Mood::Idle, Face::Wink, 3.0),
        (Mood::Idle, Face::Neutral, 14.0),
    ];
    const NIGHT: [(Mood, Face, f32); 3] = [(Mood::Idle, Face::Neutral, 25.0), (Mood::Read, Face::Curious, 15.0), (Mood::Sleep, Face::Asleep, 240.0)];
    let list: &[(Mood, Face, f32)] = if night { &NIGHT } else { &DAY };
    let mut left = t % list.iter().map(|m| m.2).sum::<f32>();
    let mut prev = list[list.len() - 1].0;
    for (m, face, d) in list {
        if left < *d {
            return (*m, *face, prev, left);
        }
        left -= d;
        prev = *m;
    }
    (Mood::Idle, Face::Neutral, prev, 60.0)
}

struct Chibi {
    set: Settings,
    began: Instant,
    /// she was clicked
    hello: Option<Instant>,
    hour: Option<u32>,
    ask: bool,
}

impl Chibi {
    fn figure(&self) -> usize {
        let t = self.set.text("Figure");
        // Until 2026-12-23 the figure Elfin has now in every style was a style of its own.
        let t = t.trim_end_matches("Model");
        FIGURES.iter().position(|f| f.1 == t).unwrap_or(0)
    }
    fn place(&self) -> usize {
        let t = self.set.text("Place");
        PLACES.iter().position(|p| p.1 == t).unwrap_or(0)
    }
    fn face(&self) -> usize {
        let t = self.set.text("Face");
        FACES.iter().position(|p| p.1 == t).unwrap_or(0)
    }
    fn frame(&self) -> Frame {
        let hour = self.hour.unwrap_or_else(hour);
        let t = if self.set.motion { self.began.elapsed().as_secs_f32() } else { 3.0 };
        let (mood, face, prev, since) = match self.hello.map(|h| h.elapsed().as_secs_f32()) {
            // Without motion she cheers as a still picture.
            Some(s) if s < CHEER => (Mood::Done, Face::Happy, Mood::Idle, if self.set.motion { s } else { 1.0 }),
            _ if self.set.motion => round(t, !(6..23).contains(&hour)),
            _ => (Mood::Idle, Face::Smile, Mood::Idle, 60.0),
        };
        // Asleep she keeps her eyes shut, and when she is done she always laughs.
        let face = FACES[self.face()].0.filter(|_| !matches!(mood, Mood::Sleep | Mood::Done)).unwrap_or(face);
        let (who, style, tan) = FIGURES[self.figure()].0;
        Frame { who, style, tan, place: PLACES[self.place()].0.resolve(who), mood, face, prev, t, since, hour, look: (0.0, 0.0) }
    }
}

/// Copies `n` x `n` pixels of the room from `x`, `y`.
fn copy(o: &mut Image, r: &scene::Img, (x, y): (i32, i32), n: i32, at: i32) {
    for j in 0..n {
        for i in 0..n {
            let [a, b, c, _] = r.px[((y + j) * r.w + x + i) as usize];
            o.put(at + i, at + j, u32::from_be_bytes([255, a, b, c]));
        }
    }
}

/// Her head and hands at the original size; antlers and horns are cut off at the top.
fn paint(o: &mut Image, f: &Frame) {
    let room = scene::draw(200, f);
    copy(o, &room, (100 + 10 - 28, 48), 56, 4);
}

impl App for Chibi {
    fn tick(&mut self, o: &mut Image) -> Duration {
        *o = Image::new(64, 64, 0);
        o.fill(3, 3, 58, 1, 0xff303030);
        o.fill(3, 3, 1, 58, 0xff303030);
        o.fill(4, 60, 57, 1, 0xffc0c0c0);
        o.fill(60, 4, 1, 57, 0xffc0c0c0);
        paint(o, &self.frame());
        if self.set.motion {
            Duration::from_millis(1000 / RATE)
        } else if let Some(s) = self.hello.map(|h| h.elapsed().as_secs_f32()).filter(|s| *s < CHEER) {
            Duration::from_secs_f32(CHEER - s + 0.05)
        } else {
            // only the light outside changes
            Duration::from_secs(600)
        }
    }
    fn event(&mut self, e: Event) -> bool {
        match e {
            Event::Press(1, ..) => self.hello = Some(Instant::now()),
            // The middle button as well: a Window Maker older than this dockapp keeps right clicks for its own menu.
            Event::Release(3, ..) | Event::Press(2, ..) => self.ask = true,
            _ => return false,
        }
        true
    }
    fn menu(&mut self) -> Option<(String, Vec<Item>)> {
        if !std::mem::take(&mut self.ask) {
            return None;
        }
        let row = |id, text: &str, on| Item { id, text: text.into(), enabled: true, mark: Some(if on { 'o' } else { ' ' }), sub: vec![] };
        let (f, p) = (self.figure(), self.place());
        let figures = FIGURES.iter().enumerate().map(|(i, r)| row(FIGURE + i as i32, tr(r.2, r.3), i == f)).collect();
        let places = PLACES.iter().enumerate().map(|(i, r)| row(PLACE + i as i32, tr(r.2, r.3), i == p)).collect();
        let x = self.face();
        let faces = FACES.iter().enumerate().map(|(i, r)| row(FACE + i as i32, tr(r.2, r.3), i == x)).collect();
        let sub = |text: &str, sub| Item { id: 0, text: text.into(), enabled: true, mark: None, sub };
        Some(("Chibi".into(), vec![sub(tr("Figur", "Figure"), figures), sub(tr("Szene", "Scene"), places), sub(tr("Gesicht", "Face"), faces), self.set.item(), Item { id: QUIT, text: tr("Beenden", "Quit").into(), enabled: true, mark: None, sub: vec![] }]))
    }
    fn chosen(&mut self, id: Option<i32>) {
        if id == Some(QUIT) {
            // Every choice is saved at once, so nothing is lost.
            std::process::exit(0);
        }
        if self.set.chosen(id) {
            return;
        }
        let at = |base: i32| id.and_then(|i| usize::try_from(i - base).ok());
        if let Some(r) = at(FACE).and_then(|i| FACES.get(i)) {
            self.set.set("Face", r.1);
        } else if let Some(r) = at(PLACE).and_then(|i| PLACES.get(i)) {
            self.set.set("Place", r.1);
        } else if let Some(r) = at(FIGURE).and_then(|i| FIGURES.get(i)) {
            self.set.set("Figure", r.1);
        }
    }
}

fn main() {
    let usage = "wmchibi [--hour <0-23>]\n  a click makes her cheer, the right button opens the menu";
    let mut hour = None;
    for (_, v) in dockapp::args(usage, &[], &["--hour"]) {
        hour = v.parse().ok().filter(|h| *h < 24);
        if hour.is_none() {
            eprintln!("wmchibi: not an hour: {v}");
            std::process::exit(2);
        }
    }
    dockapp::main("wmchibi", Chibi { set: Settings::load("wmchibi"), began: Instant::now(), hello: None, hour, ask: false });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_can_be_drawn() {
        for f in &FIGURES {
            for p in &PLACES {
                for (k, face) in FACES.iter().enumerate() {
                    let night = k == 0;
                    let t = if night { 100.0 } else { k as f32 * 15.0 };
                    let (mood, own, prev, since) = round(t, night);
                    let fr = Frame { who: f.0 .0, style: f.0 .1, tan: f.0 .2, place: p.0.resolve(f.0 .0), mood, face: face.0.unwrap_or(own), prev, t, since, hour: 12, look: (0.0, 0.0) };
                    assert!(scene::draw(200, &fr).px.iter().all(|p| p[3] == 255));
                }
            }
        }
    }

    #[test]
    fn the_round_has_no_gaps() {
        for s in 0..4000 {
            for night in [false, true] {
                assert!(round(s as f32 * 0.25, night).3 < 59.0 || night);
            }
        }
    }

    /// Measures and prints a checksum of what the dockapp shows: cargo test --release -p wmchibi pictures -- --ignored --nocapture
    #[test]
    #[ignore]
    fn pictures() {
        let (mut sum, mut n) = (0xcbf2_9ce4_8422_2325u64, 0);
        let mut took = Duration::ZERO;
        for f in &FIGURES {
            for p in &PLACES {
                for k in 0..60 {
                    let (t, hour) = (k as f32 * 3.37, [3, 7, 12, 20][k % 4]);
                    let (mood, face, prev, since) = round(t, hour == 3);
                    let fr = Frame { who: f.0 .0, style: f.0 .1, tan: f.0 .2, place: p.0.resolve(f.0 .0), mood, face, prev, t, since, hour, look: (0.0, 0.0) };
                    let mut o = Image::new(64, 64, 0);
                    let at = Instant::now();
                    paint(&mut o, &fr);
                    took += at.elapsed();
                    n += 1;
                    for y in 0..64 {
                        for x in 0..64 {
                            sum = (sum ^ o.get(x, y) as u64).wrapping_mul(0x100_0000_01b3);
                        }
                    }
                }
            }
        }
        println!("{n} pictures, {:.3} ms each, checksum {sum:016x}", took.as_secs_f64() * 1000.0 / n as f64);
    }
}
