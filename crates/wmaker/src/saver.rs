//! The screen saver. It lies over everything, also over the lock, until the user does something.
use crate::draw::{buffer, Buf};
use crate::render::Piece;
use crate::state::State;
use smithay::output::Output;
use smithay::utils::{Logical, Point, Rectangle};
use std::time::{Duration, Instant};
use wmcommon::saver::{Saver, PACE};
use wmcommon::{image::with_scale, Image};

pub struct Running {
    screens: Vec<(Output, (i32, i32), Saver, Buf)>,
    began: Instant,
    next: Instant,
    /// way of the pointer since then
    moved: f64,
    /// when the locker was last started because of SaverLockAfter
    locking: Option<Instant>,
}

/// Larger monitors get a coarser picture, which nobody sees in motion and which spares the processor.
fn size(w: i32, h: i32) -> (i32, i32) {
    let k = ((w as f64 * h as f64) / 2_600_000.0).sqrt().max(1.0);
    ((w as f64 / k) as i32, (h as f64 / k) as i32)
}

impl State {
    fn saver_screens(&self) -> Vec<(Output, (i32, i32), Saver, Buf)> {
        let p = wmcommon::prefs::Prefs::new(&self.cfg.pl);
        let font = p.heading_font(10);
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let one = |(i, s): (usize, &crate::screen::Screen)| {
            let (w, h) = size(s.r.w, s.r.h);
            let art = Saver::new(self.cfg.st("Saver"), w, h, t.wrapping_mul(2 * i as u64 + 1), &font);
            (s.output.clone(), (s.r.w, s.r.h), art, with_scale(1.0, || buffer(&Image::new(w, h, 0xff000000))))
        };
        self.screens.iter().enumerate().map(one).collect()
    }

    pub fn start_saver(&mut self) {
        if self.greeter.is_some() || self.screens.is_empty() {
            return;
        }
        self.menus.clear();
        (self.switcher, self.drag, self.shot) = (None, None, None);
        let now = Instant::now();
        self.saver = Some(Running { screens: self.saver_screens(), began: now, next: now, moved: 0.0, locking: None });
        self.dirty = true;
    }

    /// Ends it. Returns true if it was running: then this click or key has done its work.
    pub fn wake(&mut self) -> bool {
        let was = self.saver.take().is_some() | self.asleep.take().is_some();
        if was {
            self.activity();
            self.dirty = true;
        }
        was
    }

    /// The pointer moved. Returns true while the saver goes on, as a desk that shakes does not end it.
    pub fn saver_motion(&mut self, d: Point<f64, Logical>) -> bool {
        if let Some(m) = &mut self.asleep {
            *m += d.x.hypot(d.y);
            if *m > 12.0 {
                self.wake();
            }
            return self.asleep.is_some();
        }
        let Some(s) = &mut self.saver else { return false };
        // Letting go of the button that started it also moves the mouse.
        if s.began.elapsed() > Duration::from_secs(1) {
            s.moved += d.x.hypot(d.y);
        }
        if s.moved > 12.0 {
            self.wake();
        }
        self.saver.is_some()
    }

    /// Called about 60 times a second.
    pub fn saver_tick(&mut self, now: Instant) {
        if self.asleep.is_some() {
            return;
        }
        let Some(mut s) = self.saver.take() else { return };
        let same = s.screens.len() == self.screens.len() && s.screens.iter().zip(&self.screens).all(|(a, b)| a.0 == b.output && a.1 == (b.r.w, b.r.h));
        if !same {
            s.screens = self.saver_screens();
        }
        if s.next <= now {
            s.next = now + Duration::from_millis(PACE);
            for (.., art, b) in &mut s.screens {
                let changed = art.step();
                let w = art.w;
                let _ = b.mem.render().draw(|mem| {
                    for (x, y, aw, ah) in &changed {
                        for r in *y..*y + *ah {
                            let i = (r * w + x) as usize;
                            for (d, p) in mem[i * 4..(i + *aw as usize) * 4].chunks_exact_mut(4).zip(&art.px[i..]) {
                                d.copy_from_slice(&p.to_le_bytes());
                            }
                        }
                    }
                    Ok::<_, ()>(changed.iter().map(|a| Rectangle::new((a.0, a.1).into(), (a.2, a.3).into())).collect())
                });
            }
            self.dirty = true;
        }
        self.saver = Some(s);
    }

    pub fn saver_scene(&self, i: usize) -> Option<Vec<Piece>> {
        let (s, r) = (self.saver.as_ref()?, self.screens[i].r);
        let b = s.screens.iter().find(|x| x.0 == self.screens[i].output)?.3.clone();
        Some(vec![Piece::Buf { buf: b, at: (r.x, r.y), off: (0, 0), size: (r.w, r.h) }])
    }

    /// Once per second, after `last_input` took films and games into account.
    pub fn saver_check(&mut self) {
        if self.saver.is_some() || self.asleep.is_some() {
            return;
        }
        let over = |k: &str, since: Instant| self.cfg.st(k).parse::<f64>().is_ok_and(|min| min > 0.0 && since.elapsed().as_secs_f64() >= min * 60.0);
        // A locked screen has a time of its own. It counts from the lock, also if that came by itself after a long wait.
        if over("SaverAfter", self.quiet_since) || self.lock.as_ref().is_some_and(|l| over("SaverWhenLocked", l.since.max(self.quiet_since))) {
            self.start_saver();
        }
    }

    /// Once per second: lock when the saver has run for SaverLockAfter minutes ("now": at once, 0: never). It goes on over the lock,
    /// and it counts as running while the monitors are off. Music or a film puts that off.
    pub fn saver_lock_check(&mut self) {
        let v = self.cfg.st("SaverLockAfter");
        let min = if v.eq_ignore_ascii_case("now") { 0.0 } else { v.parse::<f64>().ok().filter(|m| *m > 0.0).unwrap_or(f64::INFINITY) };
        if self.locked() {
            return;
        }
        let Some(s) = &mut self.saver else { return };
        // Not again every second if the locker does not start.
        if s.began.max(self.awake.last).elapsed().as_secs_f64() >= min * 60.0 && s.locking.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            s.locking = Some(Instant::now());
            self.start_lock();
        }
    }

    /// With ScreenOff, switches the monitors off after ScreenOffAfter minutes; `wake` switches them on again.
    pub fn sleep_check(&mut self) {
        let min = self.cfg.st("ScreenOffAfter").parse::<f64>().unwrap_or(0.0);
        if min > 0.0 && self.cfg.flag("ScreenOff") && self.asleep.is_none() && self.quiet_since.elapsed().as_secs_f64() >= min * 60.0 {
            self.asleep = Some(0.0);
            self.menus.clear();
            self.dirty = true;
        }
    }
}
