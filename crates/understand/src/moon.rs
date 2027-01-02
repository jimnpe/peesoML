//! Calendars that follow the moon, worked out: Easter, the Jewish and Islamic calendars, the
//! Chinese New Year and Diwali. New moons and the sun's place come from Jean Meeus,
//! "Astronomical Algorithms" (chapters 25 and 49), to within a few minutes.

use crate::calendar::Date;

/// Easter Sunday (the anonymous Gregorian algorithm).
pub fn easter(y: i32) -> Option<Date> {
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let n = h + l - 7 * ((a + 11 * h + 22 * l) / 451) + 114;
    Date::new(y, (n / 31) as u32, (n % 31 + 1) as u32)
}

/// Easter Sunday of the Orthodox churches: the Julian rule, on our calendar.
pub fn orthodox_easter(y: i32) -> Option<Date> {
    let d = (19 * (y % 19) + 15) % 30;
    let n = d + (2 * (y % 4) + 4 * (y % 7) - d + 34) % 7 + 114;
    Some(Date::new(y, (n / 31) as u32, (n % 31 + 1) as u32)?.plus(i64::from(y / 100 - y / 400 - 2)))
}

/// 1 Tishri of a Jewish year, as days since 1970-01-01.
fn hebrew_new_year(year: i64) -> i64 {
    let elapsed = |y: i64| {
        let months = (235 * y - 234).div_euclid(19);
        let parts = 12_084 + 13_753 * months;
        let day = 29 * months + parts.div_euclid(25_920);
        if (3 * (day + 1)).rem_euclid(7) < 3 { day + 1 } else { day }
    };
    let (before, this, after) = (elapsed(year - 1), elapsed(year), elapsed(year + 1));
    let shift = if after - this == 356 { 2 } else { i64::from(this - before == 382) };
    // 1 Tishri 1 was 7 September 3761 BC (day -1,373,427 on the count of fixed days).
    this + shift - 1_373_427 - 719_163
}

/// The day `days` after the Jewish New Year that begins in `y`.
pub fn after_rosh_hashanah(y: i32, days: i64) -> Date {
    Date::from_days(hebrew_new_year(i64::from(y) + 3761) + days)
}

/// 25 Kislev: two months after Tishri, one of which can be a day longer.
pub fn hanukkah(y: i32) -> Date {
    let (start, next) = (hebrew_new_year(i64::from(y) + 3761), hebrew_new_year(i64::from(y) + 3762));
    let long = i64::from((next - start) % 10 == 5);
    Date::from_days(start + 30 + 29 + long + 24)
}

/// Passover is always 163 days before the next Jewish New Year; Purim is 30 days before it.
pub fn passover(y: i32) -> Date {
    after_rosh_hashanah(y, -163)
}

/// The days in `y` that are this month and day in the Islamic calendar. A month starts on the
/// evening after the new moon if the moon sets after the sun in Mecca. Where people wait to see
/// it, it can be a day later.
pub fn islamic(y: i32, month: i64, day: i64) -> Vec<Date> {
    // The arithmetic calendar is within a day or two, which says which new moon it is.
    let about = |h: i64| (59 * (month - 1) + 1).div_euclid(2) + (h - 1) * 354 + (3 + 11 * h).div_euclid(30) + 227_015 - 719_163;
    // One in the afternoon (Universal Time) is the latest that leaves a moon to set after the sun.
    let start = |h: i64| (new_moon(moon_before(about(h) + 2, 0.0)) + 11.0 / 24.0).floor() as i64 + 1;
    let year = (i64::from(y) - 622) * 33 / 32;
    (year - 1..=year + 2).map(|h| Date::from_days(start(h) + day - 1)).filter(|d| d.y == y).collect()
}

/// Days since 1970-01-01 (Universal Time) of new moon number `k`, counted from January 2000.
fn new_moon(k: i64) -> f64 {
    let k = k as f64;
    let t = k / 1236.85;
    let r = |a: f64| a.to_radians();
    let jde = 2_451_550.097_66 + 29.530_588_861 * k + 0.000_154_37 * t * t;
    let e = 1.0 - 0.002_516 * t;
    let sun = r(2.5534 + 29.105_356_7 * k);
    let moon = r(201.5643 + 385.816_935_28 * k + 0.010_758_2 * t * t);
    let lat = r(160.7108 + 390.670_502_84 * k - 0.001_611_8 * t * t);
    let node = r(124.7746 - 1.563_755_88 * k);
    let c = -0.4072 * moon.sin() + 0.172_41 * e * sun.sin() + 0.016_08 * (2.0 * moon).sin() + 0.010_39 * (2.0 * lat).sin() + 0.007_39 * e * (moon - sun).sin()
        - 0.005_14 * e * (moon + sun).sin() + 0.002_08 * e * e * (2.0 * sun).sin() - 0.001_11 * (moon - 2.0 * lat).sin() - 0.000_57 * (moon + 2.0 * lat).sin()
        + 0.000_56 * e * (2.0 * moon + sun).sin() - 0.000_42 * (3.0 * moon).sin() + 0.000_42 * e * (sun + 2.0 * lat).sin() + 0.000_38 * e * (sun - 2.0 * lat).sin()
        - 0.000_24 * e * (2.0 * moon - sun).sin() - 0.000_17 * node.sin();
    // Dynamical time runs about 70 seconds ahead of the clock in this century.
    jde + c - 0.0008 - 2_440_587.5
}

/// The sun's apparent longitude in degrees at a time in days since 1970-01-01.
fn sun(at: f64) -> f64 {
    let t = (at + 2_440_587.5 - 2_451_545.0) / 36_525.0;
    let m = (357.529_11 + 35_999.050_29 * t).to_radians();
    let c = (1.914_602 - 0.004_817 * t) * m.sin() + 0.019_993 * (2.0 * m).sin() + 0.000_289 * (3.0 * m).sin();
    let node = (125.04 - 1934.136 * t).to_radians();
    (280.466_46 + 36_000.769_83 * t + c - 0.005_69 - 0.004_78 * node.sin()).rem_euclid(360.0)
}

/// Number of the last new moon at or before this day where clocks are `east` days ahead.
fn moon_before(day: i64, east: f64) -> i64 {
    let mut k = ((day - 10_962) as f64 / 29.530_588).floor() as i64 + 2;
    while (new_moon(k) + east).floor() as i64 > day {
        k -= 1;
    }
    k
}

/// The first day of the Chinese year that begins in `y`.
pub fn chinese_new_year(y: i32) -> Option<Date> {
    const EAST: f64 = 8.0 / 24.0;
    let day = |k: i64| (new_moon(k) + EAST).floor() as i64;
    // The eleventh month holds the winter solstice (the sun at 270 degrees).
    let eleventh = |year: i32| {
        let from = Date::new(year, 12, 18)?.days();
        let solstice = (from..from + 8).find(|d| sun((d + 1) as f64 - EAST) >= 270.0)?;
        Some(moon_before(solstice, EAST))
    };
    let (first, next) = (eleventh(y - 1)?, eleventh(y)?);
    // In a year of thirteen months the first one in which the sun enters no new sign is the extra.
    let sign = |k: i64| (sun(day(k) as f64 - EAST) / 30.0).floor() as i64;
    let extra = (next - first == 13).then(|| (first + 1..next).find(|k| sign(*k) == sign(k + 1))).flatten();
    let skip = i64::from(extra.is_some_and(|k| k <= first + 2));
    Some(Date::from_days(day(first + 2 + skip)))
}

/// Diwali: the evening, in India, of the new moon that comes while the sun is in the sidereal
/// sign of Libra.
pub fn diwali(y: i32) -> Option<Date> {
    const EAST: f64 = 5.5 / 24.0;
    // How far the sidereal zodiac lags behind the seasons (Lahiri).
    let lag = 23.85 + f64::from(y - 2000) * 0.013_97;
    let k = moon_before(Date::new(y, 11, 20)?.days(), EAST);
    let at = (k - 1..=k).map(new_moon).find(|t| (180.0..210.0).contains(&(sun(*t) - lag).rem_euclid(360.0)))? + EAST;
    // The moon must be dark through the lighting hours after sunset, not only at dusk.
    let evening = at.floor() + 18.5 / 24.0;
    Some(Date::from_days(at.floor() as i64 - i64::from(at < evening)))
}
