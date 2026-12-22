//! Listens to what the speakers play, for the bars. pw-record comes with PipeWire, but Gentoo leaves it out unless
//! the USE flag "extra" is set; parec (libpulse) does the same there. Without both the bars stay down.
//! It runs only while bars are wanted, and nothing of the sound is kept.
use std::f32::consts::TAU;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub const BANDS: usize = 18;
const RATE: usize = 24_000;
/// Samples looked at together; a power of two
const N: usize = 1024;
/// New samples per picture: 40 ms
const STEP: usize = 960;

#[derive(Default)]
struct State {
    want: bool,
    /// we ended the recorder ourselves
    cut: bool,
    child: Option<Child>,
    bands: [f32; BANDS],
}

#[derive(Clone, Default)]
pub struct Ear(Arc<(Mutex<State>, Condvar)>);

impl Ear {
    pub fn start(&self) {
        let e = self.clone();
        // The thread lives as long as the program: the recorder ends with the thread that started it.
        std::thread::spawn(move || loop {
            drop(e.0 .1.wait_while(e.0 .0.lock().unwrap(), |s| !s.want).unwrap());
            e.listen();
            let mut s = e.0 .0.lock().unwrap();
            if std::mem::take(&mut s.cut) {
                continue;
            }
            // It ended by itself: PipeWire is missing or starts again.
            drop(e.0 .1.wait_timeout_while(s, Duration::from_secs(5), |s| s.want).unwrap());
        });
    }
    pub fn want(&self, on: bool) {
        let mut s = self.0 .0.lock().unwrap();
        if s.want != on {
            s.want = on;
            if let Some(c) = s.child.as_mut().filter(|_| !on) {
                let _ = c.kill();
                s.cut = true;
            }
            self.0 .1.notify_all();
        }
    }
    /// How loud each band is, 0 to 1
    pub fn bands(&self) -> [f32; BANDS] {
        self.0 .0.lock().unwrap().bands
    }
    fn listen(&self) {
        let rate = RATE.to_string();
        let mut pw = Command::new("pw-record");
        pw.args(["-a", "--channels", "1", "--format", "s16", "--latency", "40ms", "--rate", &rate]);
        pw.args(["-P", "{ stream.capture.sink=true stream.monitor=true node.passive=true node.name=wmamp media.name=wmamp }", "-"]);
        let mut pa = Command::new("parec");
        pa.args(["--raw", "--device=@DEFAULT_MONITOR@", "--channels=1", "--format=s16le", "--latency-msec=40", "--client-name=wmamp", "--stream-name=wmamp"]);
        pa.arg(format!("--rate={rate}"));
        let mut out = {
            let mut s = self.0 .0.lock().unwrap();
            if !s.want {
                return;
            }
            let Some(mut ch) = [pw, pa].iter_mut().find_map(piped) else { return };
            let out = ch.stdout.take().expect("piped");
            s.child = Some(ch);
            out
        };
        let mut ring = [0f32; N];
        let mut raw = [0u8; STEP * 2];
        while out.read_exact(&mut raw).is_ok() {
            ring.copy_within(STEP.., 0);
            for (o, b) in ring[N - STEP..].iter_mut().zip(raw.chunks_exact(2)) {
                *o = i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0;
            }
            let b = bands(&ring);
            self.0 .0.lock().unwrap().bands = b;
        }
        let ch = {
            let mut s = self.0 .0.lock().unwrap();
            s.bands = Default::default();
            s.child.take()
        };
        if let Some(mut ch) = ch {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }
}

/// Starts a recorder that ends with us; None if it is not installed.
fn piped(c: &mut Command) -> Option<Child> {
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    // SAFETY: prctl is async-signal-safe.
    unsafe {
        c.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    c.spawn().ok()
}

/// Fast Fourier transform in place
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        for k in 0..half {
            let (s, c) = (-TAU * k as f32 / (2 * half) as f32).sin_cos();
            for a in (k..n).step_by(2 * half) {
                let b = a + half;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        half *= 2;
    }
}

/// The loudest tone in each band. Each is as much higher than the one before as that was, the way we hear.
fn bands(s: &[f32; N]) -> [f32; BANDS] {
    let mut re = *s;
    let mut im = [0f32; N];
    for (i, v) in re.iter_mut().enumerate() {
        *v *= 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos();
    }
    fft(&mut re, &mut im);
    let mut from = 2;
    std::array::from_fn(|i| {
        let edge = 50.0 * (11_000.0f32 / 50.0).powf((i + 1) as f32 / BANDS as f32);
        let to = ((edge * N as f32 / RATE as f32) as usize).clamp(from + 1, N / 2);
        let top = (from..to).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max) * 4.0 / N as f32;
        from = to.min(N / 2 - 1);
        // Music has less and less power towards the top; lift it so that all bars have something to do.
        ((20.0 * top.max(1e-6).log10() + 1.3 * i as f32 + 56.0) / 50.0).clamp(0.0, 1.0)
    })
}

#[test]
fn tones() {
    let tone = |hz: f32, v: f32| bands(&std::array::from_fn(|i| v * (TAU * hz * i as f32 / RATE as f32).sin()));
    let top = |b: [f32; BANDS]| (0..BANDS).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap();
    assert_eq!(tone(440.0, 0.0), [0.0; BANDS]);
    let (a, b, c) = (top(tone(100.0, 0.1)), top(tone(1000.0, 0.1)), top(tone(8000.0, 0.1)));
    assert!(a < 4 && (8..12).contains(&b) && c > 14, "{a} {b} {c}");
    assert!(tone(1000.0, 0.1)[b] > tone(1000.0, 0.01)[b]);
}
