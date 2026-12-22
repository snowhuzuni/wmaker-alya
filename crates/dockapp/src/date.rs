//! Dates and the title bar of the calendars that wmclock and wmmoon unfold.
use wmcommon::look::{menu_title_height, title, Look, TitleSpec};
use wmcommon::{tr, Image};

/// year, month (1 to 12), day
pub type Date = (i32, i32, i32);

/// Days since 1 January 1970 in the Gregorian calendar
pub fn days((y, m, d): Date) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let (yoe, doy) = (y - era * 400, (153 * ((m + 9) % 12) + 2) / 5 + d - 1);
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
pub fn date(n: i32) -> Date {
    let z = n + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i32::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}
/// 0 is Monday.
pub fn weekday(n: i32) -> i32 {
    (n + 3).rem_euclid(7)
}
/// Week number of ISO 8601: the one that has the Thursday belongs to its year.
pub fn week(n: i32) -> i32 {
    let thu = n - weekday(n) + 3;
    (thu - days((date(thu).0, 1, 1))) / 7 + 1
}

pub fn month_name(m: i32) -> &'static str {
    match m {
        1 => tr("Januar", "January"),
        2 => tr("Februar", "February"),
        3 => tr("März", "March"),
        4 => tr("April", "April"),
        5 => tr("Mai", "May"),
        6 => tr("Juni", "June"),
        7 => tr("Juli", "July"),
        8 => tr("August", "August"),
        9 => tr("September", "September"),
        10 => tr("Oktober", "October"),
        11 => tr("November", "November"),
        _ => tr("Dezember", "December"),
    }
}
pub fn day_name(d: i32) -> &'static str {
    match d {
        0 => tr("Montag", "Monday"),
        1 => tr("Dienstag", "Tuesday"),
        2 => tr("Mittwoch", "Wednesday"),
        3 => tr("Donnerstag", "Thursday"),
        4 => tr("Freitag", "Friday"),
        5 => tr("Samstag", "Saturday"),
        _ => tr("Sonntag", "Sunday"),
    }
}

/// Does the week begin on Sunday where the user lives?
pub fn sunday_first() -> bool {
    let v = ["LC_ALL", "LC_TIME", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    let land = v.split(['.', '@']).next().unwrap_or("").rsplit_once('_').map_or("", |l| l.1);
    ["US", "CA", "MX", "BR", "JP", "KR", "TW", "HK", "IL", "IN", "PH", "ZA"].contains(&land)
}

/// Title bar with an arrow at each end, for a picture `w` wide
pub fn arrow_title(o: &mut Image, l: &Look, w: i32, text: &str) {
    let th = menu_title_height(l);
    let part = |w: i32, text: &str| title(w, th, &TitleSpec { tex: &l.title_back, font: &l.title_font, color: l.title_color, text, left: None, right: None });
    o.draw(&part(w - 2 - 2 * th, text), 1 + th, 1);
    for (x, d) in [(1, -1), (w - 1 - th, 1)] {
        o.draw(&part(th, ""), x, 1);
        let (mx, my) = (x + th / 2 - 1, 1 + th / 2 - 1);
        // a triangle that points along `d`
        for i in 0..5 {
            o.fill(mx + d * (2 - i), my - i, 1, 2 * i + 1, l.title_color);
        }
    }
}

#[test]
fn dates() {
    assert_eq!((days((1970, 1, 1)), days((2000, 3, 1)), days((2026, 12, 16))), (0, 11017, 20803));
    for n in (-200_000..400_000).step_by(17) {
        assert_eq!(days(date(n)), n);
    }
    // leap years
    let len = |y, m| days(if m == 12 { (y + 1, 1, 1) } else { (y, m + 1, 1) }) - days((y, m, 1));
    assert_eq!([len(2024, 2), len(2026, 2), len(2000, 2), len(1900, 2), len(2026, 12)], [29, 28, 29, 28, 31]);
    assert_eq!((weekday(days((2026, 12, 16))), weekday(days((2024, 2, 29)))), (2, 3));
    // around the turn of the year
    let w = |d| week(days(d));
    assert_eq!([w((2026, 12, 16)), w((2026, 12, 31)), w((2027, 1, 3)), w((2027, 1, 4)), w((2024, 12, 30)), w((2023, 1, 1))], [51, 53, 53, 1, 1, 52]);
}
