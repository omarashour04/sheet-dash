//! How numbers read inside insight sentences. `ui/src/format.ts` follows the same rules.

use crate::model::{Agg, Unit};

/// Thousands separators, at most two decimals, and millions or billions shortened.
pub fn number(v: f64) -> String {
    let a = v.abs();
    if a >= 1e9 {
        return format!("{}B", trim(v / 1e9, 2));
    }
    if a >= 1e6 {
        return format!("{}M", trim(v / 1e6, 2));
    }
    let decimals = if a >= 1000.0 {
        0
    } else if a >= 100.0 {
        1
    } else {
        2
    };
    group(&trim(v, decimals))
}

fn trim(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.to_string() }
}

fn group(s: &str) -> String {
    let (sign, s) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let (int, frac) = s.split_once('.').map_or((s, None), |(i, f)| (i, Some(f)));
    let mut out = String::from(sign);
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    out
}

/// Short enough for a histogram's axis: 500, 2.5K, 1.2M.
pub fn compact(v: f64) -> String {
    let a = v.abs();
    if a >= 1e9 {
        format!("{}B", trim(v / 1e9, 2))
    } else if a >= 1e6 {
        format!("{}M", trim(v / 1e6, 2))
    } else if a >= 1e3 {
        format!("{}K", trim(v / 1e3, 2))
    } else {
        trim(v, 2)
    }
}

pub fn value(v: f64, unit: &Unit) -> String {
    let n = number(v);
    if unit.percent {
        return format!("{n}%");
    }
    match unit.currency.as_str() {
        "" => n,
        s @ ("$" | "€" | "£" | "¥") => match n.strip_prefix('-') {
            Some(rest) => format!("-{s}{rest}"),
            None => format!("{s}{n}"),
        },
        code => format!("{code} {n}"),
    }
}

/// Whether a header already says "total" or "average", so it isn't said twice.
pub fn already_says(name: &str, agg: Agg) -> bool {
    let name = name.to_lowercase();
    let words: &[&str] = match agg {
        Agg::Sum => &["total", "إجمالي", "اجمالي", "مجموع"],
        Agg::Average => &["average", "avg", "متوسط"],
    };
    words.iter().any(|w| name.contains(w))
}

/// Wraps a name so that Arabic and English mix in the right order inside one sentence.
pub fn isolate(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_a_person_would() {
        assert_eq!(number(0.0), "0");
        assert_eq!(number(1234567.0), "1.23M");
        assert_eq!(number(12345.6), "12,346");
        assert_eq!(number(-1500.0), "-1,500");
        assert_eq!(number(3.5), "3.5");
        assert_eq!(value(-20.0, &Unit { percent: false, currency: "$".into() }), "-$20");
        assert_eq!(value(20.0, &Unit { percent: false, currency: "EGP".into() }), "EGP 20");
        assert_eq!(value(42.5, &Unit { percent: true, currency: String::new() }), "42.5%");
    }
}
