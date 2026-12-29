//! Calendar arithmetic on day numbers (days since 1970-01-01).

use crate::lang::Lang;
use crate::model::Step;

pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const ARABIC_MONTHS: [&str; 12] = ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"];
const ARABIC_WEEKDAYS: [&str; 7] = ["الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت", "الأحد"];

/// The name of a weekday, 0 being Monday.
pub fn weekday_name(day: usize, lang: Lang) -> &'static str {
    lang.pick(WEEKDAYS, ARABIC_WEEKDAYS)[day % 7]
}

/// Day number of a calendar date (Howard Hinnant's algorithm).
pub fn days(y: i32, m: u32, d: u32) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i32 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Year, month and day of a day number.
pub fn civil(z: i32) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn month_len(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

/// 0 is Monday.
pub fn weekday(z: i32) -> usize {
    (z + 3).rem_euclid(7) as usize
}

/// The number of the period a day falls in. Consecutive periods have consecutive numbers.
pub fn period(z: i32, step: Step) -> i32 {
    match step {
        Step::Day => z,
        Step::Week => (z + 3).div_euclid(7),
        Step::Month => {
            let (y, m, _) = civil(z);
            y * 12 + m as i32 - 1
        }
        Step::Quarter => {
            let (y, m, _) = civil(z);
            y * 4 + (m as i32 - 1) / 3
        }
        Step::Year => civil(z).0,
    }
}

/// First day of a period.
pub fn start(p: i32, step: Step) -> i32 {
    match step {
        Step::Day => p,
        Step::Week => p * 7 - 3,
        Step::Month => days(p.div_euclid(12), p.rem_euclid(12) as u32 + 1, 1),
        Step::Quarter => days(p.div_euclid(4), p.rem_euclid(4) as u32 * 3 + 1, 1),
        Step::Year => days(p, 1, 1),
    }
}

pub fn label(p: i32, step: Step, lang: Lang) -> String {
    let (y, m, d) = civil(start(p, step));
    let month = lang.pick(MONTHS, ARABIC_MONTHS)[m as usize - 1];
    match step {
        Step::Day => format!("{d} {month} {y}"),
        Step::Week => format!("{d} {month} {y}"),
        Step::Month => format!("{month} {y}"),
        Step::Quarter => match lang {
            Lang::En => format!("Q{} {y}", (m - 1) / 3 + 1),
            Lang::Ar => format!("الربع {} {y}", ["الأول", "الثاني", "الثالث", "الرابع"][(m as usize - 1) / 3]),
        },
        Step::Year => y.to_string(),
    }
}

pub fn step_word(step: Step) -> &'static str {
    match step {
        Step::Day => "day",
        Step::Week => "week",
        Step::Month => "month",
        Step::Quarter => "quarter",
        Step::Year => "year",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_day_of_two_centuries() {
        for z in days(1900, 1, 1)..days(2100, 1, 1) {
            let (y, m, d) = civil(z);
            assert_eq!(days(y, m, d), z);
        }
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(weekday(days(2026, 12, 29)), 1, "a Tuesday");
    }

    #[test]
    fn periods_start_where_they_should() {
        let z = days(2025, 8, 14);
        assert_eq!(start(period(z, Step::Month), Step::Month), days(2025, 8, 1));
        assert_eq!(start(period(z, Step::Quarter), Step::Quarter), days(2025, 7, 1));
        assert_eq!(start(period(z, Step::Year), Step::Year), days(2025, 1, 1));
        assert_eq!(start(period(z, Step::Week), Step::Week), days(2025, 8, 11));
        assert_eq!(label(period(z, Step::Quarter), Step::Quarter, Lang::En), "Q3 2025");
        assert_eq!(label(period(z, Step::Month), Step::Month, Lang::Ar), "أغسطس 2025");
    }
}
