//! Numbers and dates written as text, in English or Arabic.

use crate::dates;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// ASCII digits and separators in place of Arabic-Indic and Persian ones, without direction marks.
pub fn normalize(s: &str) -> Cow<'_, str> {
    let s = s.trim();
    if s.is_ascii() {
        return Cow::Borrowed(s);
    }
    let out: String = s
        .chars()
        .filter_map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from_digit(c as u32 - 0x0660, 10),
            '\u{06F0}'..='\u{06F9}' => char::from_digit(c as u32 - 0x06F0, 10),
            '\u{066B}' => Some('.'),
            '\u{066C}' => Some(','),
            '\u{066A}' => Some('%'),
            '\u{00A0}' | '\u{202F}' | '\u{2009}' => Some(' '),
            '\u{2212}' => Some('-'),
            '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{2066}'..='\u{2069}' => None,
            _ => Some(c),
        })
        .collect();
    Cow::Owned(out.trim().to_string())
}

/// Currency spellings and the one name each is shown as. Longer spellings come first.
const CURRENCIES: &[(&str, &str)] = &[
    ("EGP", "EGP"),
    ("USD", "$"),
    ("US$", "$"),
    ("EUR", "€"),
    ("GBP", "£"),
    ("SAR", "SAR"),
    ("AED", "AED"),
    ("KWD", "KWD"),
    ("QAR", "QAR"),
    ("L.E.", "EGP"),
    ("L.E", "EGP"),
    ("LE", "EGP"),
    ("E£", "EGP"),
    ("SR", "SAR"),
    ("ج.م.", "EGP"),
    ("ج.م", "EGP"),
    ("جنيه", "EGP"),
    ("جم", "EGP"),
    ("ر.س.", "SAR"),
    ("ر.س", "SAR"),
    ("ريال", "SAR"),
    ("د.إ.", "AED"),
    ("د.إ", "AED"),
    ("درهم", "AED"),
    ("د.ك", "KWD"),
    ("$", "$"),
    ("€", "€"),
    ("£", "£"),
    ("¥", "¥"),
];

/// The shown name of a currency written on its own, as in a "Currency" column.
pub fn currency_code(s: &str) -> Option<&'static str> {
    let s = normalize(s);
    CURRENCIES.iter().find(|(spelt, _)| s.eq_ignore_ascii_case(spelt)).map(|c| c.1)
}

fn strip_currency(s: &str) -> (&str, Option<&'static str>) {
    for &(spelt, name) in CURRENCIES {
        let n = spelt.len();
        let letters = spelt.chars().all(|c| c.is_ascii_alphabetic() || c == '.');
        // Letters must not be the end of a longer word: "APPLE" is not money.
        let clean = |next: Option<char>| !letters || !next.is_some_and(|c| c.is_alphabetic());
        if s.len() >= n && s.is_char_boundary(n) && s[..n].eq_ignore_ascii_case(spelt) && clean(s[n..].chars().next()) {
            return (s[n..].trim_start(), Some(name));
        }
        let at = s.len().wrapping_sub(n);
        if s.len() >= n && s.is_char_boundary(at) && s[at..].eq_ignore_ascii_case(spelt) && clean(s[..at].chars().next_back()) {
            return (s[..at].trim_end(), Some(name));
        }
    }
    (s, None)
}

/// Which mark separates the decimals.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Decimal {
    #[default]
    Dot,
    Comma,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Number {
    pub value: f64,
    pub currency: Option<&'static str>,
    pub percent: bool,
    /// "00123" or a very long run of digits: a code, not a quantity.
    pub code_like: bool,
}

/// The digits and separators left once sign, currency and percent are taken off.
struct Bare<'a> {
    body: &'a str,
    negative: bool,
    currency: Option<&'static str>,
    percent: bool,
}

fn bare(s: &str) -> Option<Bare<'_>> {
    let mut s = s;
    let mut negative = false;
    let mut currency = None;
    let mut percent = false;
    // Sign, brackets, currency and percent can be written in any order.
    for _ in 0..4 {
        let before = s;
        if s.len() >= 2 && s.starts_with('(') && s.ends_with(')') {
            negative = true;
            s = s[1..s.len() - 1].trim();
        }
        if let Some(rest) = s.strip_prefix('-') {
            negative = true;
            s = rest.trim_start();
        } else if let Some(rest) = s.strip_suffix('-') {
            negative = true;
            s = rest.trim_end();
        } else if let Some(rest) = s.strip_prefix('+') {
            s = rest.trim_start();
        }
        if let Some(rest) = s.strip_suffix('%').or_else(|| s.strip_prefix('%')) {
            percent = true;
            s = rest.trim();
        }
        if currency.is_none() {
            (s, currency) = strip_currency(s);
        }
        if s == before {
            break;
        }
    }
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    let allowed = s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b',' | b' ' | b'\''));
    (digits > 0 && allowed && s.starts_with(|c: char| c.is_ascii_digit() || c == '.')).then_some(Bare { body: s, negative, currency, percent })
}

/// A number written as text, or `None` when it is something else.
pub fn number(s: &str, decimal: Decimal) -> Option<Number> {
    let s = normalize(s);
    let Some(b) = bare(&s) else {
        // Exports sometimes write large numbers as 1.5E+07.
        let v: f64 = s.parse().ok().filter(|v: &f64| v.is_finite() && s.contains(['e', 'E']))?;
        return Some(Number { value: v, currency: None, percent: false, code_like: false });
    };
    let (mark, group) = match decimal {
        Decimal::Dot => ('.', ','),
        Decimal::Comma => (',', '.'),
    };
    let (int, frac) = match b.body.split_once(mark) {
        Some((i, f)) => (i, Some(f)),
        None => (b.body, None),
    };
    if frac.is_some_and(|f| !f.bytes().all(|c| c.is_ascii_digit())) {
        return None;
    }
    // Thousands groups must be three long, so "1,2,3" and dates stay text.
    let groups: Vec<&str> = int.split([group, ' ', '\'']).collect();
    if groups.len() > 1 {
        let last = groups.len() - 1;
        let ok = (1..=3).contains(&groups[0].len())
            && groups[last].len() == 3
            && groups[1..last].iter().all(|g| g.len() == 3 || g.len() == 2);
        if !ok {
            return None;
        }
    }
    let joined: String = groups.concat();
    if joined.is_empty() && frac.is_none_or(str::is_empty) {
        return None;
    }
    let code_like = frac.is_none() && groups.len() == 1 && ((joined.len() > 1 && joined.starts_with('0')) || joined.len() > 15);
    let value: f64 = format!("{}.{}", if joined.is_empty() { "0" } else { &joined }, frac.unwrap_or("")).parse().ok()?;
    Some(Number { value: if b.negative { -value } else { value }, currency: b.currency, percent: b.percent, code_like })
}

/// Decides once per column whether "1.234" means a thousand or just over one.
pub fn decimal_style<'a>(values: impl Iterator<Item = &'a str>) -> Decimal {
    let (mut dot, mut comma) = (0usize, 0usize);
    for v in values {
        let s = normalize(v);
        let Some(b) = bare(&s) else { continue };
        let dots = b.body.matches('.').count();
        let commas = b.body.matches(',').count();
        let after = |mark: char| b.body.rsplit_once(mark).map_or(0, |(_, t)| t.len());
        match (dots, commas) {
            (0, 0) => {}
            (d, 0) if d > 1 => comma += 1,
            (0, c) if c > 1 => dot += 1,
            (1, 0) if after('.') != 3 => dot += 1,
            (0, 1) if after(',') != 3 => comma += 1,
            (1.., 1..) => {
                if b.body.rfind('.') > b.body.rfind(',') {
                    dot += 1;
                } else {
                    comma += 1;
                }
            }
            _ => {}
        }
    }
    if comma > dot {
        Decimal::Comma
    } else {
        Decimal::Dot
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum DateOrder {
    DayFirst,
    MonthFirst,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Date {
    Exact(i32),
    /// Two numbers and a year, such as 3/4/2025.
    Numeric { a: u32, b: u32, year: i32 },
}

impl Date {
    /// The day this means in the given order, if that order allows it.
    pub fn day(self, order: DateOrder) -> Option<i32> {
        match self {
            Date::Exact(d) => Some(d),
            Date::Numeric { a, b, year } => {
                let (d, m) = match order {
                    DateOrder::DayFirst => (a, b),
                    DateOrder::MonthFirst => (b, a),
                };
                valid(year, m, d)
            }
        }
    }
}

pub fn valid(y: i32, m: u32, d: u32) -> Option<i32> {
    ((1900..=2100).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= dates::month_len(y, m)).then(|| dates::days(y, m, d))
}

const MONTH_NAMES: &[(&str, u32)] = &[
    ("january", 1), ("february", 2), ("march", 3), ("april", 4), ("may", 5), ("june", 6), ("july", 7), ("august", 8),
    ("september", 9), ("october", 10), ("november", 11), ("december", 12),
    ("jan", 1), ("feb", 2), ("mar", 3), ("apr", 4), ("jun", 6), ("jul", 7), ("aug", 8), ("sept", 9), ("sep", 9), ("oct", 10), ("nov", 11), ("dec", 12),
    ("يناير", 1), ("فبراير", 2), ("مارس", 3), ("أبريل", 4), ("ابريل", 4), ("إبريل", 4), ("مايو", 5), ("يونيو", 6), ("يونية", 6),
    ("يوليو", 7), ("يولية", 7), ("أغسطس", 8), ("اغسطس", 8), ("سبتمبر", 9), ("أكتوبر", 10), ("اكتوبر", 10), ("نوفمبر", 11), ("ديسمبر", 12),
    ("كانون الثاني", 1), ("شباط", 2), ("آذار", 3), ("نيسان", 4), ("أيار", 5), ("حزيران", 6), ("تموز", 7), ("آب", 8), ("أيلول", 9),
    ("تشرين الأول", 10), ("تشرين الثاني", 11), ("كانون الأول", 12),
];

/// The month a word names, in English or Arabic.
pub fn month_name(s: &str) -> Option<u32> {
    let s = s.trim().trim_end_matches('.').to_lowercase();
    MONTH_NAMES.iter().find(|(n, _)| *n == s).map(|m| m.1)
}

/// Drops a trailing clock time, which the dashboard doesn't use.
fn without_time(s: &str) -> &str {
    let Some(colon) = s.find(':') else { return s };
    let before = &s[..colon];
    let cut = before.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i);
    if before.len() - cut > 3 {
        return s;
    }
    before[..cut].trim_end_matches([' ', 'T', ',', '-'])
}

fn year_of(s: &str) -> Option<i32> {
    let n: i32 = s.parse().ok()?;
    match s.len() {
        4 => Some(n),
        2 => Some(if n < 70 { 2000 + n } else { 1900 + n }),
        _ => None,
    }
}

/// A date written as text.
pub fn date(s: &str) -> Option<Date> {
    let s = normalize(s);
    if s.len() < 6 || s.len() > 40 || !s.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let s = without_time(&s);
    let parts: Vec<&str> = s.split(['-', '/', '.', ' ', ',', '،']).filter(|p| !p.is_empty()).collect();
    let digits = |p: &str| (!p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse::<u32>().ok()).flatten();
    let month = |p: &str| month_name(p);
    let ordinal = |p: &str| {
        let n = p.strip_suffix("st").or_else(|| p.strip_suffix("nd")).or_else(|| p.strip_suffix("rd")).or_else(|| p.strip_suffix("th"));
        digits(n.unwrap_or(p))
    };
    match parts.as_slice() {
        [a, b, c] => {
            if let (Some(x), Some(y), Some(z)) = (digits(a), digits(b), digits(c)) {
                // Separators must agree: "1.5 - 2" is not a date.
                let marks: Vec<char> = s.chars().filter(|c| matches!(c, '-' | '/' | '.')).collect();
                if marks.len() != 2 || marks[0] != marks[1] {
                    return None;
                }
                if a.len() == 4 {
                    return valid(x as i32, y, z).map(Date::Exact);
                }
                let year = year_of(c)?;
                if a.len() > 2 || b.len() > 2 || (valid(year, y, x).is_none() && valid(year, x, y).is_none()) {
                    return None;
                }
                return Some(Date::Numeric { a: x, b: y, year });
            }
            // 4 March 2025, 4-Mar-25, March 4, 2025
            if let (Some(d), Some(m)) = (ordinal(a), month(b)) {
                return valid(year_of(c)?, m, d).map(Date::Exact);
            }
            if let (Some(m), Some(d)) = (month(a), ordinal(b)) {
                return valid(year_of(c)?, m, d).map(Date::Exact);
            }
            None
        }
        [a, b] => {
            if let Some(m) = month(a) {
                return valid(year_of(b)?, m, 1).map(Date::Exact);
            }
            if let Some(m) = month(b) {
                return valid(year_of(a).filter(|_| a.len() == 4)?, m, 1).map(Date::Exact);
            }
            let (x, y) = (digits(a)?, digits(b)?);
            (a.len() == 4 && s.contains(['-', '/']) && (1..=12).contains(&y)).then(|| valid(x as i32, y, 1).map(Date::Exact)).flatten()
        }
        // Arabic month names can be two words, such as "تشرين الأول".
        [d, m1, m2, y] => valid(year_of(y)?, month(&format!("{m1} {m2}"))?, ordinal(d)?).map(Date::Exact),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(s: &str) -> Option<f64> {
        number(s, Decimal::Dot).map(|n| n.value)
    }

    #[test]
    fn reads_numbers_in_many_dresses() {
        assert_eq!(value("1,234.50"), Some(1234.5));
        assert_eq!(value("$1,200"), Some(1200.0));
        assert_eq!(value("-$5"), Some(-5.0));
        assert_eq!(value("(250)"), Some(-250.0));
        assert_eq!(value("١٬٢٣٤٫٥"), Some(1234.5));
        assert_eq!(value("٤٥ ج.م"), Some(45.0));
        assert_eq!(value("EGP 1 234"), Some(1234.0));
        assert_eq!(value("1.5E+3"), Some(1500.0));
        assert_eq!(number("12%", Decimal::Dot).map(|n| (n.value, n.percent)), Some((12.0, true)));
        assert_eq!(number("1.234,56 €", Decimal::Comma).map(|n| (n.value, n.currency)), Some((1234.56, Some("€"))));
        for not in ["1,2,3", "12/03/2025", "APPLE", "A-12", "12 apples", "", "-", "..", "1.2.3"] {
            assert_eq!(value(not), None, "{not:?}");
        }
        assert!(number("00123", Decimal::Dot).unwrap().code_like);
    }

    #[test]
    fn decides_the_decimal_mark_per_column() {
        let style = |v: &[&str]| decimal_style(v.iter().copied());
        assert_eq!(style(&["1.234,56", "12,5"]), Decimal::Comma);
        assert_eq!(style(&["1,234", "5,000"]), Decimal::Dot);
        assert_eq!(style(&["1.234.567"]), Decimal::Comma);
        assert_eq!(style(&["3.5", "1,234"]), Decimal::Dot);
    }

    #[test]
    fn reads_dates() {
        let day = |y, m, d| Some(Date::Exact(dates::days(y, m, d)));
        assert_eq!(date("2025-03-04"), day(2025, 3, 4));
        assert_eq!(date("2025/3/4 13:45:00"), day(2025, 3, 4));
        assert_eq!(date("2025-03-04T09:00:00Z"), day(2025, 3, 4));
        assert_eq!(date("4 March 2025"), day(2025, 3, 4));
        assert_eq!(date("4-Mar-25"), day(2025, 3, 4));
        assert_eq!(date("March 4th, 2025"), day(2025, 3, 4));
        assert_eq!(date("٤ مارس ٢٠٢٥"), day(2025, 3, 4));
        assert_eq!(date("Mar 2025"), day(2025, 3, 1));
        assert_eq!(date("٠٤/٠٣/٢٠٢٥"), Some(Date::Numeric { a: 4, b: 3, year: 2025 }));
        assert_eq!(date("25/12/2025").unwrap().day(DateOrder::MonthFirst), None);
        for not in ["1.234.567", "version 2", "12/2025x", "99/99/2025", "1-2-3"] {
            assert_eq!(date(not), None, "{not:?}");
        }
    }
}
