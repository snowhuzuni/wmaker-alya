//! Where the moon stands, from the main terms in Jean Meeus, Astronomical Algorithms. Right to about a quarter of an hour.

pub const NEW: f64 = 0.0;
pub const FULL: f64 = 180.0;
/// Days from one new moon to the next, on average
const MONTH: f64 = 29.530589;

/// How far the moon is ahead of the sun, 0 to 360 degrees: 0 is new, 90 the first quarter, 180 full. `t` in Unix seconds.
pub fn phase(t: f64) -> f64 {
    // centuries since 2000; 70 seconds between our clocks and the even time of the planets
    let c = ((t + 70.0) / 86400.0 - 10957.5) / 36525.0;
    let sun = 357.5291 + 35999.0503 * c;
    let moon = 134.9634 + 477198.8675 * c + 0.0087 * c * c;
    let node = 93.2721 + 483202.0175 * c - 0.0037 * c * c;
    let d = 297.8502 + 445267.1114 * c - 0.0019 * c * c;
    let s = |a: f64| a.to_radians().sin();
    let ahead = 6.2888 * s(moon) + 1.2740 * s(2.0 * d - moon) + 0.6583 * s(2.0 * d) + 0.2136 * s(2.0 * moon) - 0.1851 * s(sun) - 0.1143 * s(2.0 * node)
        + 0.0588 * s(2.0 * d - 2.0 * moon)
        + 0.0571 * s(2.0 * d - sun - moon)
        + 0.0533 * s(2.0 * d + moon)
        + 0.0458 * s(2.0 * d - sun)
        - 0.0409 * s(sun - moon)
        - 0.0347 * s(d)
        - 0.0304 * s(sun + moon);
    let sun_ahead = (1.9146 - 0.0048 * c) * s(sun) + 0.0200 * s(2.0 * sun) - 0.0057;
    (d + ahead - sun_ahead).rem_euclid(360.0)
}

/// The lit part of the disc, 0 to 1
pub fn lit(phase: f64) -> f64 {
    (1.0 - phase.to_radians().cos()) / 2.0
}

/// When the moon next reaches this phase after `t`
pub fn next(t: f64, want: f64) -> f64 {
    let day = 86400.0 * MONTH / 360.0;
    let mut at = t + (want - phase(t)).rem_euclid(360.0) * day;
    for _ in 0..8 {
        at += ((want - phase(at) + 180.0).rem_euclid(360.0) - 180.0) * day;
    }
    at
}

/// The quarter (0 new, 1 first, 2 full, 3 last) that the moon reaches between two times at most a few days apart
pub fn quarter(from: f64, to: f64) -> Option<usize> {
    let (a, b) = (phase(from), phase(to));
    (0..4).find(|q| {
        let q = *q as f64 * 90.0;
        (q - a).rem_euclid(360.0) < (b - a).rem_euclid(360.0)
    })
}

#[test]
fn almanac() {
    use dockapp::date::days;
    let at = |d, h: i32, m: i32| days(d) as f64 * 86400.0 + (h * 3600 + m * 60) as f64;
    // published times, UTC
    for (want, t) in [
        (NEW, at((2000, 1, 6), 18, 14)),
        (FULL, at((2000, 1, 21), 4, 40)),
        (NEW, at((2024, 4, 8), 18, 21)),
        (NEW, at((2026, 12, 9), 0, 52)),
        (FULL, at((2026, 12, 24), 1, 28)),
        (NEW, at((2027, 1, 7), 20, 24)),
    ] {
        for before in [1.0, 10.0, 28.0] {
            let off = (next(t - before * 86400.0, want) - t) / 60.0;
            assert!(off.abs() < 20.0, "{want} {t}: {off} minutes");
        }
    }
    let day = |d| quarter(at(d, 0, 0), at(d, 24, 0));
    assert_eq!([day((2026, 12, 9)), day((2026, 12, 23)), day((2026, 12, 24)), day((2026, 12, 25))], [Some(0), None, Some(2), None]);
    assert!(lit(phase(at((2026, 12, 24), 1, 28))) > 0.999 && lit(phase(at((2026, 12, 9), 0, 52))) < 0.001);
    // Every month has each quarter once, in order.
    let mut seen = vec![];
    for d in 0..355 {
        let t = at((2026, 1, 1), 0, 0) + d as f64 * 86400.0;
        seen.extend(quarter(t, t + 86400.0));
    }
    assert!(seen.len() >= 47 && seen.windows(2).all(|w| w[1] == (w[0] + 1) % 4), "{seen:?}");
}
