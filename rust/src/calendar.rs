//! calendar.rs: civil dates (proleptic Gregorian, years 1..=9999), no time zones; only calendar_today reads a clock.
//! The Custom layout's dated pages and planners (#493) count days, weeks and months with these: integer math only,
//! the same on every target, and every function total (a date out of range is clamped into it, never a panic).

use crate::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CivilDate {
    pub y: i32,
    pub m: u8,
    pub d: u8,
}

/// week starts, as weekday numbers (Monday 0 .. Sunday 6)
pub const CAL_MONDAY: u8 = 0;
pub const CAL_SUNDAY: u8 = 6;
/// the years a civil date may have
pub const CAL_YEAR_MIN: i32 = 1;
pub const CAL_YEAR_MAX: i32 = 9999;

pub fn civil_valid(y: i32, m: u32, d: u32) -> bool {
    (CAL_YEAR_MIN..=CAL_YEAR_MAX).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= civil_days_in_month(y, m as u8) as u32
}

pub fn civil_is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

/// 28 to 31; 0 for a month outside 1..=12
pub fn civil_days_in_month(y: i32, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if civil_is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

// The days from 1970-01-01 of year y, month m, day d, for any i32 year and any month and day (out of range ones
// counted on as the arithmetic gives): the era form of days-from-civil, in i64, where no input can overflow.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400; // 0..=399
    let mp = (m + 9).rem_euclid(12); // March 0 .. February 11
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// days since 1970-01-01 (negative before)
pub fn civil_days(d: CivilDate) -> i64 {
    days_from_civil(d.y as i64, d.m as i64, d.d as i64)
}

fn day_min() -> i64 {
    days_from_civil(CAL_YEAR_MIN as i64, 1, 1)
}
fn day_max() -> i64 {
    days_from_civil(CAL_YEAR_MAX as i64, 12, 31)
}

/// The date n days after 1970-01-01, clamped to 0001-01-01 ..= 9999-12-31.
pub fn civil_from_days(n: i64) -> CivilDate {
    let z = n.clamp(day_min(), day_max()) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // 0..=146096
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // 0..=399
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // 0..=365
    let mp = (5 * doy + 2) / 153; // 0..=11
    let d = doy - (153 * mp + 2) / 5 + 1; // 1..=31
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // 1..=12
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    CivilDate { y: y as i32, m: m as u8, d: d as u8 }
}

pub fn civil_add_days(d: CivilDate, n: i64) -> CivilDate {
    civil_from_days(civil_days(d).saturating_add(n))
}

/// (year, month) n months on (n may be negative), clamped to January 1 ..= December 9999; a month outside 1..=12 is
/// taken as the arithmetic gives it (month 13 of a year is January of the next)
pub fn civil_add_months(y: i32, m: u8, n: i32) -> (i32, u8) {
    let t = (y as i64) * 12 + (m as i64 - 1) + n as i64;
    let lo = CAL_YEAR_MIN as i64 * 12;
    let hi = CAL_YEAR_MAX as i64 * 12 + 11;
    let t = t.clamp(lo, hi);
    ((t.div_euclid(12)) as i32, (t.rem_euclid(12) + 1) as u8)
}

/// 0 Monday .. 6 Sunday
pub fn civil_weekday(d: CivilDate) -> u8 {
    // (1970-01-01 was a Thursday, 3)
    (civil_days(d) + 3).rem_euclid(7) as u8
}

/// the first day of d's week, for weeks starting on `week_start` (a weekday number; 7 and up taken mod 7)
pub fn civil_week_start(d: CivilDate, week_start: u8) -> CivilDate {
    let back = (civil_weekday(d) as i64 + 7 - (week_start % 7) as i64) % 7;
    civil_add_days(d, -back)
}

/// (ISO year, ISO week 1..=53)
pub fn civil_iso_week(d: CivilDate) -> (i32, u8) {
    // The week's Thursday names its year; its day of that year its week.
    let thu = civil_add_days(d, 3 - civil_weekday(d) as i64);
    let doy = civil_days(thu) - days_from_civil(thu.y as i64, 1, 1);
    (thu.y, (doy / 7 + 1) as u8)
}

/// ISO week for a Monday start; for a Sunday start, week 1 is the week holding 1 January (any other start counts
/// the same way as Sunday's): the week from 28 December to 3 January is week 1 of the new year
pub fn civil_week_number(d: CivilDate, week_start: u8) -> u8 {
    if week_start % 7 == CAL_MONDAY {
        return civil_iso_week(d).1;
    }
    let first = civil_week_start(d, week_start);
    // The year of the week's last day: the week that holds its 1 January is its week 1.
    let last = civil_add_days(first, 6);
    let y1 = civil_week_start(CivilDate { y: last.y, m: 1, d: 1 }, week_start);
    ((civil_days(first) - civil_days(y1)) / 7 + 1).clamp(1, 53) as u8
}

/// the year a week of civil_week_number belongs to: the ISO year for a Monday start; for a Sunday start the year of
/// the week's last day (the week holding 1 January is week 1 of the new year). "Week 1, 2027" for the Sunday week
/// from 2026-12-27, "Week 1, 2030" for the Monday week from 2029-12-31
pub fn civil_week_year(d: CivilDate, week_start: u8) -> i32 {
    if week_start % 7 == CAL_MONDAY {
        return civil_iso_week(d).0;
    }
    civil_add_days(civil_week_start(d, week_start), 6).y
}

// n ASCII digits at s[at..], as a number
fn digits(s: &[u8], at: usize, n: usize) -> Option<u32> {
    let mut v = 0u32;
    for &c in s.get(at..at + n)? {
        if !c.is_ascii_digit() {
            return None;
        }
        v = v * 10 + (c - b'0') as u32;
    }
    Some(v)
}

/// "YYYY-MM-DD" exactly (no other form)
pub fn civil_parse(s: &str) -> Option<CivilDate> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let (y, m, d) = (digits(b, 0, 4)?, digits(b, 5, 2)?, digits(b, 8, 2)?);
    if !civil_valid(y as i32, m, d) {
        return None;
    }
    Some(CivilDate { y: y as i32, m: m as u8, d: d as u8 })
}

pub fn civil_text(d: CivilDate) -> String {
    format!("{:04}-{:02}-{:02}", d.y, d.m, d.d)
}

/// "YYYY-MM" exactly
pub fn civil_parse_month(s: &str) -> Option<(i32, u8)> {
    let b = s.as_bytes();
    if b.len() != 7 || b[4] != b'-' {
        return None;
    }
    let (y, m) = (digits(b, 0, 4)?, digits(b, 5, 2)?);
    if !(CAL_YEAR_MIN as u32..=CAL_YEAR_MAX as u32).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    Some((y as i32, m as u8))
}

pub fn civil_month_text(y: i32, m: u8) -> String {
    format!("{:04}-{:02}", y, m)
}

/// today, from local_tm(wall_time()); in sim builds (`#[cfg(feature = "sim")]`) GRIMOIRE_SIM_TODAY=YYYY-MM-DD, when set and
/// valid, wins, so scenarios do not depend on the real date (INT documents it in docs/SIM.md)
pub fn calendar_today() -> CivilDate {
    #[cfg(feature = "sim")]
    if let Some(d) = std::env::var("GRIMOIRE_SIM_TODAY").ok().and_then(|s| civil_parse(&s)) {
        return d;
    }
    let t = wall_time();
    let tm = local_tm(t);
    let (y, m, d) = (tm.tm_year as i64 + 1900, tm.tm_mon as i64 + 1, tm.tm_mday as i64);
    if (CAL_YEAR_MIN as i64..=CAL_YEAR_MAX as i64).contains(&y) && civil_valid(y as i32, m as u32, d as u32) {
        return CivilDate { y: y as i32, m: m as u8, d: d as u8 };
    }
    // (a clock localtime_r could not read: the UTC day)
    civil_from_days(t.div_euclid(86_400))
}
