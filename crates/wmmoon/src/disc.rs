//! The picture of the moon, pixel by pixel.
use dockapp::Image;

/// Seas: place, size, how dark. The disc reaches from -1 to 1, north is up.
const SEAS: [(f64, f64, f64, f64); 10] = [
    (-0.28, -0.50, 0.29, 0.34),
    (0.24, -0.42, 0.20, 0.36),
    (0.40, -0.12, 0.23, 0.40),
    (0.75, -0.28, 0.11, 0.38),
    (0.66, 0.13, 0.16, 0.30),
    (0.49, 0.29, 0.10, 0.28),
    (-0.64, -0.15, 0.27, 0.32),
    (-0.45, 0.05, 0.18, 0.24),
    (-0.55, 0.42, 0.13, 0.34),
    (-0.18, 0.36, 0.20, 0.28),
];
/// Craters: a bright rim around a dark floor
const CRATERS: [(f64, f64, f64); 7] = [(-0.10, 0.72, 0.10), (-0.33, -0.17, 0.08), (0.28, 0.62, 0.09), (0.10, 0.10, 0.07), (-0.40, 0.70, 0.07), (0.55, 0.58, 0.06), (0.10, -0.80, 0.07)];

/// Brightness of the ground, 0 to 1
fn ground(x: f64, y: f64) -> f64 {
    let mut v: f64 = 0.92;
    for (sx, sy, r, dark) in SEAS {
        let d = ((x - sx).powi(2) + (y - sy).powi(2)).sqrt() / r;
        v -= dark * (1.6 - 1.4 * d).clamp(0.0, 1.0);
    }
    v = v.max(0.45);
    for (cx, cy, r) in CRATERS {
        match ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / r {
            d if d < 0.55 => v -= 0.22,
            d if d < 1.1 => v = (v + 0.12).min(1.0),
            _ => {}
        }
    }
    // rounder towards the edge
    v * (0.72 + 0.28 * (1.0 - x * x - y * y).max(0.0).sqrt())
}

/// Draws the disc with its upper left corner at `(x0, y0)`, `size` pixels wide. In the south it stands on its head.
pub fn draw(o: &mut Image, (x0, y0): (i32, i32), size: i32, phase: f64, south: bool) {
    let r = size as f64 / 2.0;
    let edge = phase.to_radians().cos();
    for py in 0..size {
        for px in 0..size {
            let (mut x, mut y) = ((px as f64 + 0.5 - r) / r, (py as f64 + 0.5 - r) / r);
            if x * x + y * y > 1.0 {
                continue;
            }
            if south {
                (x, y) = (-x, -y);
            }
            let half = (1.0 - y * y).sqrt();
            let sun = if phase < 180.0 { x - half * edge } else { -x - half * edge };
            // a soft border between day and night, two pixels wide
            let day = (sun * r / 2.0 + 0.5).clamp(0.0, 1.0) * if (1.0 - edge.abs()) < 1e-4 && edge > 0.0 { 0.0 } else { 1.0 };
            let v = ground(x, y) * (0.13 + 0.87 * day);
            // few greys, as in the pictures of that time
            let g = ((v * 20.0).round() / 20.0 * 248.0) as u32;
            o.put(x0 + px, y0 + py, 0xff000000 | g << 16 | g << 8 | (g + 6));
        }
    }
}

#[test]
fn sides() {
    let side = |phase, south| {
        let mut o = Image::new(38, 38, 0xff000000);
        draw(&mut o, (0, 0), 38, phase, south);
        let sum = |x: i32| (x..x + 19).flat_map(|x| (0..38).map(move |y| (x, y))).map(|(x, y)| (o.get(x, y) & 255) as i64).sum::<i64>();
        (sum(0), sum(19))
    };
    let (l, r) = side(90.0, false);
    assert!(r > 3 * l, "a waxing moon is bright on the right in the north: {l} {r}");
    let (l, r) = side(90.0, true);
    assert!(l > 3 * r, "and on the left in the south");
    let (l, r) = side(270.0, false);
    assert!(l > 3 * r, "a waning one the other way round");
    let sum = |p| side(p, false).0 + side(p, false).1;
    assert!(sum(0.0) * 4 < sum(180.0) && sum(0.0) > 0);
}
