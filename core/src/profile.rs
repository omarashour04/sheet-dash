//! Gives each column a type, a confidence score and the reasons, and converts its cells.

use crate::analyze::{Assumption, Fix, Options};
use crate::dates;
use crate::fmt;
use crate::model::*;
use crate::parse::{self, DateOrder, Decimal};
use crate::read::{Cell, Sheet, Unit as CellUnit};
use crate::table::Table;
use std::collections::{HashMap, HashSet};

pub(crate) struct Profile {
    pub column: Column,
    pub confidence: f64,
    pub reasons: Vec<String>,
    /// A date column that only says which year.
    pub year_only: bool,
}

// Header words. Arabic ones are spelt the way `Name` normalises them.
const PHONE: &[&str] = &["phone", "mobile", "tel", "telephone", "whatsapp", "fax", "هاتف", "موبايل", "تليفون", "محمول", "جوال"];
const ID: &[&str] = &["id", "code", "sku", "ref", "reference", "serial", "no", "number", "uuid", "barcode", "isbn", "iban", "zip", "postal", "passport", "ssn", "رقم", "كود", "مسلسل"];
const COUNT: &[&str] = &["qty", "quantity", "unit", "count", "item", "hour", "piece", "sold", "stock", "order", "visit", "عدد", "كميه", "ساعات", "قطع"];
const PRICE: &[&str] = &["price", "rate", "balance", "سعر", "رصيد"];
const MONEY: &[&str] = &[
    "amount", "cost", "revenue", "sale", "salary", "wage", "fee", "paid", "payment", "income", "expense", "budget", "profit", "spend", "spent",
    "charge", "tax", "vat", "discount", "bonus", "مبلغ", "تكلفه", "مرتب", "راتب", "ايراد", "مبيعات", "مصروف", "مصاريف", "دفع", "مدفوع", "ربح",
];
/// Words that mean money only when nothing else in the name says otherwise.
const WEAK_MONEY: &[&str] = &["total", "value", "net", "gross", "اجمالي", "قيمه", "صافي", "مجموع"];
const AVERAGED: &[&str] = &["grade", "score", "mark", "age", "rating", "rank", "temperature", "temp", "average", "avg", "mean", "gpa", "درجه", "درجات", "عمر", "تقييم", "متوسط", "معدل"];
const PERCENT: &[&str] = &["percent", "percentage", "pct", "نسبه"];
const GROUP_NUMBER: &[&str] = &["class", "group", "level", "floor", "section", "shift", "grade", "semester", "term", "فصل", "صف", "مجموعه", "دور", "مرحله"];
const YEAR: &[&str] = &["year", "yr", "سنه", "عام"];
const DATE: &[&str] = &["date", "day", "تاريخ", "يوم"];
const PLACE: &[&str] = &["city", "country", "region", "governorate", "state", "area", "district", "location", "branch", "town", "province", "مدينه", "محافظه", "دوله", "بلد", "منطقه", "فرع", "حي"];
const CURRENCY: &[&str] = &["currency", "عمله"];
/// Ways people write "nothing here".
const BLANKS: &[&str] = &["-", "--", "—", "n/a", "na", "#n/a", "none", "null", "nil", "?", "لا يوجد"];

/// A header split into words, with Arabic spelling differences evened out.
pub(crate) struct Name {
    words: Vec<String>,
    lower: String,
}

pub(crate) fn fold_arabic(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\u{064B}'..='\u{0652}' | '\u{0640}' => None,
            'أ' | 'إ' | 'آ' => Some('ا'),
            'ة' => Some('ه'),
            'ى' => Some('ي'),
            _ => Some(c),
        })
        .collect()
}

impl Name {
    pub(crate) fn new(name: &str) -> Name {
        // "OrderID" and "unit_price" both split into words.
        let mut spaced = String::new();
        let mut lower_before = false;
        for c in name.chars() {
            if c.is_uppercase() && lower_before {
                spaced.push(' ');
            }
            lower_before = c.is_lowercase();
            spaced.push(c);
        }
        let folded = fold_arabic(&spaced.to_lowercase());
        let words: Vec<String> = folded
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| w.strip_prefix("ال").filter(|r| r.chars().count() >= 2).unwrap_or(w).to_string())
            .collect();
        Name { lower: folded, words }
    }

    fn has(&self, hints: &[&str]) -> bool {
        self.words.iter().any(|w| hints.iter().any(|h| w == h || w.strip_suffix('s') == Some(h) || w.strip_suffix("es") == Some(h)))
    }

    fn counts_things(&self) -> bool {
        ["number of", "no of", "no. of", "num of", "# of", "count of", "عدد"].iter().any(|p| self.lower.contains(p))
    }

    fn is_identifier(&self) -> bool {
        !self.counts_things() && (self.has(ID) || self.lower.contains('#'))
    }
}

/// What one cell holds once text has been read.
struct Read {
    number: Option<parse::Number>,
    date: Option<parse::Date>,
}

fn read_cell(cell: &Cell, decimal: Decimal) -> Option<Read> {
    let plain = |value, currency, percent| parse::Number { value, currency, percent, code_like: false };
    Some(match cell {
        Cell::Empty => return None,
        Cell::Text(s) => {
            let t = s.trim();
            if t.is_empty() || BLANKS.iter().any(|b| t.eq_ignore_ascii_case(b)) {
                return None;
            }
            let number = parse::number(t, decimal);
            let date = if number.is_none() { parse::date(t) } else { None };
            Read { number, date }
        }
        Cell::Num(v, unit) => {
            let (currency, percent) = match unit {
                CellUnit::Money(c) => (Some(*c), false),
                CellUnit::Percent => (None, true),
                CellUnit::Plain => (None, false),
            };
            // Excel keeps 25% as 0.25.
            let value = if percent { v * 100.0 } else { *v };
            Read { number: Some(plain(value, currency, percent)), date: None }
        }
        Cell::Date(d) => Read { number: None, date: Some(parse::Date::Exact(*d)) },
        Cell::Bool(_) => Read { number: None, date: None },
    })
}

/// A cell as category text: trimmed, with single spaces.
fn word(cell: &Cell) -> Option<String> {
    let s = match cell {
        Cell::Empty => return None,
        Cell::Text(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
        Cell::Num(v, CellUnit::Percent) => format!("{}%", fmt::number(v * 100.0)),
        Cell::Num(v, _) => v.to_string(),
        Cell::Date(d) => dates::label(*d, Step::Day),
        Cell::Bool(b) => if *b { "Yes" } else { "No" }.to_string(),
    };
    (!s.is_empty() && !BLANKS.iter().any(|b| s.eq_ignore_ascii_case(b))).then_some(s)
}

#[derive(Default)]
struct Stats {
    n: usize,
    numbers: usize,
    dates: usize,
    bools: usize,
    percent_marks: usize,
    currencies: HashMap<&'static str, usize>,
    code_like: usize,
    integers: usize,
    min: f64,
    max: f64,
    distinct: HashSet<String>,
    text_chars: usize,
    spaced: usize,
    with_digits: usize,
}

fn stats(cells: &[&Cell], reads: &[Option<Read>]) -> Stats {
    let mut s = Stats { min: f64::INFINITY, max: f64::NEG_INFINITY, ..Stats::default() };
    for (cell, read) in cells.iter().zip(reads) {
        let Some(read) = read else { continue };
        s.n += 1;
        if let Some(n) = read.number {
            s.numbers += 1;
            s.integers += (n.value.fract() == 0.0) as usize;
            s.min = s.min.min(n.value);
            s.max = s.max.max(n.value);
            s.percent_marks += n.percent as usize;
            s.code_like += n.code_like as usize;
            if let Some(c) = n.currency {
                *s.currencies.entry(c).or_default() += 1;
            }
        }
        s.dates += read.date.is_some() as usize;
        s.bools += matches!(cell, Cell::Bool(_)) as usize;
        if let Some(w) = word(cell) {
            s.text_chars += w.chars().count();
            s.spaced += w.contains(' ') as usize;
            s.with_digits += w.chars().any(|c| c.is_ascii_digit()) as usize;
            s.distinct.insert(w.to_lowercase());
        }
    }
    s
}

struct Guess {
    kind: Kind,
    agg: Agg,
    confidence: f64,
    reasons: Vec<String>,
    /// A number whose meaning the header doesn't give away.
    unknown: bool,
}

fn guess(name: &Name, s: &Stats) -> Guess {
    let n = s.n.max(1) as f64;
    let done = |kind, agg, share: f64, header: bool, reason: String| Guess {
        kind,
        agg,
        confidence: (share * if header { 1.0 } else { 0.8 }).clamp(0.0, 1.0),
        reasons: vec![reason],
        unknown: false,
    };
    let of = |count: usize, what: &str| format!("{count} of {} values are {what}", s.n);
    if s.n == 0 {
        return done(Kind::Text, Agg::Sum, 0.0, false, "it has no values".into());
    }
    let (date_share, number_share) = (s.dates as f64 / n, s.numbers as f64 / n);
    let whole = s.numbers > 0 && s.integers == s.numbers;
    let distinct = s.distinct.len();

    if date_share >= 0.8 {
        return done(Kind::Date, Agg::Sum, date_share, name.has(DATE), of(s.dates, "dates"));
    }
    if number_share >= 0.9 && whole && s.min >= 1900.0 && s.max <= 2100.0 && name.has(YEAR) {
        return done(Kind::Date, Agg::Sum, number_share, true, "it holds years".into());
    }
    // Serial numbers that lost their date format.
    if number_share >= 0.9 && s.min >= 20_000.0 && s.max <= 70_000.0 && name.has(DATE) && !name.counts_things() {
        return done(Kind::Date, Agg::Sum, number_share, true, "its numbers are Excel dates".into());
    }
    if s.bools as f64 / n >= 0.8 {
        return done(Kind::Category, Agg::Sum, s.bools as f64 / n, false, "it holds yes or no".into());
    }

    if number_share >= 0.8 {
        let numbers = of(s.numbers, "numbers");
        let money_marks = s.currencies.values().sum::<usize>() * 2 > s.numbers;
        let percent = s.percent_marks * 2 > s.numbers || name.lower.contains('%') || name.has(PERCENT);
        let price = name.has(PRICE) || name.lower.contains(" per ");
        let averaged = name.has(AVERAGED);
        if percent {
            return done(Kind::Percent, Agg::Average, number_share, true, "percentages are averaged, never summed".into());
        }
        if !money_marks {
            if name.has(PHONE) && whole {
                return done(Kind::Id, Agg::Sum, number_share, true, "the header says phone number".into());
            }
            if name.is_identifier() && whole && !price && !name.has(MONEY) {
                return done(Kind::Id, Agg::Sum, number_share, true, "the header says it is an ID".into());
            }
            if s.code_like * 10 > s.numbers * 3 {
                return done(Kind::Id, Agg::Sum, number_share, false, "it has leading zeros or very long numbers".into());
            }
            if name.has(GROUP_NUMBER) && whole && distinct <= 12 && s.max <= 20.0 {
                return done(Kind::Category, Agg::Sum, number_share, true, "a few small numbers that name groups".into());
            }
            // 1, 2, 3 … under no header is a row number.
            let row_number = whole && s.numbers >= 10 && distinct == s.numbers && s.max - s.min == (s.numbers - 1) as f64 && s.min <= 1.0;
            if row_number && !name.has(MONEY) && !name.has(COUNT) && !name.has(AVERAGED) {
                return done(Kind::Id, Agg::Sum, number_share, false, "it counts 1, 2, 3 …".into());
            }
        }
        if money_marks {
            let agg = if price || averaged { Agg::Average } else { Agg::Sum };
            return done(Kind::Money, agg, number_share, true, "its values carry a currency".into());
        }
        if price {
            return done(Kind::Money, Agg::Average, number_share, true, "prices and balances are averaged".into());
        }
        if name.has(MONEY) {
            let agg = if averaged { Agg::Average } else { Agg::Sum };
            return done(Kind::Money, agg, number_share, true, "the header says it is money".into());
        }
        if name.counts_things() || (name.has(COUNT) && !averaged) {
            return done(Kind::Number, Agg::Sum, number_share, true, "the header says it counts things".into());
        }
        if averaged {
            return done(Kind::Number, Agg::Average, number_share, true, "scores, ages and ratings are averaged".into());
        }
        if name.has(WEAK_MONEY) {
            return done(Kind::Money, Agg::Sum, number_share, false, "the header suggests a money total".into());
        }
        let mut g = done(Kind::Number, Agg::Average, number_share, false, numbers);
        g.unknown = true;
        return g;
    }

    let share = |k: usize| k as f64 / n;
    let unique = distinct as f64 / n;
    let length = s.text_chars as f64 / n;
    if name.has(PHONE) {
        return done(Kind::Id, Agg::Sum, 1.0, true, "the header says phone number".into());
    }
    if name.is_identifier() && unique > 0.5 {
        return done(Kind::Id, Agg::Sum, unique, true, "the header says it is an ID".into());
    }
    if length > 60.0 {
        return done(Kind::Text, Agg::Sum, 0.9, false, "long free text".into());
    }
    if unique > 0.9 && s.n >= 20 {
        let code = share(s.with_digits) > 0.8 && share(s.spaced) < 0.2;
        return if code {
            done(Kind::Id, Agg::Sum, unique, false, "nearly every value is a different code".into())
        } else {
            done(Kind::Text, Agg::Sum, unique, false, "nearly every value is different".into())
        };
    }
    if name.has(PLACE) {
        return done(Kind::Place, Agg::Sum, 0.95, true, "the header says it is a place".into());
    }
    if distinct <= 50 || distinct * 2 <= s.n {
        return done(Kind::Category, Agg::Sum, 1.0 - unique * 0.5, false, format!("{distinct} different values that repeat"));
    }
    done(Kind::Text, Agg::Sum, unique, false, "too many different values to group".into())
}

/// Picks day-first or month-first for the two-number dates of a column, and says whether it was a guess.
fn date_order(reads: &[Option<Read>]) -> (DateOrder, bool, bool) {
    let numeric = || reads.iter().flatten().filter_map(|r| r.date).filter(|d| matches!(d, parse::Date::Numeric { .. }));
    let (mut day_only, mut month_only) = (0usize, 0usize);
    for d in numeric() {
        match (d.day(DateOrder::DayFirst), d.day(DateOrder::MonthFirst)) {
            (Some(_), None) => day_only += 1,
            (None, Some(_)) => month_only += 1,
            _ => {}
        }
    }
    if numeric().next().is_none() {
        return (DateOrder::DayFirst, false, false);
    }
    if day_only + month_only > 0 {
        let order = if month_only > day_only { DateOrder::MonthFirst } else { DateOrder::DayFirst };
        return (order, day_only > 0 && month_only > 0, true);
    }
    // Both readings work, so take the one that leaves the dates better sorted, else day first.
    let sorted = |order| {
        let days: Vec<i32> = numeric().filter_map(|d| d.day(order)).collect();
        let up = days.windows(2).filter(|w| w[1] >= w[0]).count();
        let down = days.windows(2).filter(|w| w[1] <= w[0]).count();
        up.max(down)
    };
    let order = if sorted(DateOrder::MonthFirst) > sorted(DateOrder::DayFirst) { DateOrder::MonthFirst } else { DateOrder::DayFirst };
    (order, true, true)
}

fn category(cells: &[&Cell]) -> (Vec<String>, Vec<u32>, usize) {
    // Each spelling's count, grouped by the lowercase form.
    let mut keys: HashMap<String, usize> = HashMap::new();
    let mut spellings: Vec<HashMap<String, usize>> = Vec::new();
    let mut codes = Vec::with_capacity(cells.len());
    let mut blank = None;
    for cell in cells {
        let code = match word(cell) {
            Some(w) => {
                let code = *keys.entry(w.to_lowercase()).or_insert_with(|| {
                    spellings.push(HashMap::new());
                    spellings.len() - 1
                });
                *spellings[code].entry(w).or_default() += 1;
                code
            }
            None => *blank.get_or_insert_with(|| {
                spellings.push(HashMap::new());
                spellings.len() - 1
            }),
        };
        codes.push(code as u32);
    }
    let mut merged = 0;
    let words = spellings
        .into_iter()
        .map(|s| {
            merged += s.len().saturating_sub(1);
            s.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0))).map_or_else(|| BLANK.to_string(), |(w, _)| w)
        })
        .collect();
    (words, codes, merged)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub(crate) fn profile(sheet: &Sheet, table: &Table, options: &Options, out: &mut Vec<Assumption>) -> Vec<Profile> {
    let mut profiles: Vec<Profile> = table
        .cols
        .iter()
        .zip(&table.names)
        .map(|(&col, name)| {
            let cells: Vec<&Cell> = table.rows.iter().map(|&r| sheet.cell(r, col)).collect();
            column(name, &cells, options, out)
        })
        .collect();
    separate_currency(&mut profiles, options, out);
    profiles
}

fn column(name: &str, cells: &[&Cell], options: &Options, out: &mut Vec<Assumption>) -> Profile {
    let decimal = parse::decimal_style(cells.iter().filter_map(|c| match c {
        Cell::Text(s) => Some(s.as_str()),
        _ => None,
    }));
    let reads: Vec<Option<Read>> = cells.iter().map(|c| read_cell(c, decimal)).collect();
    let header = Name::new(name);
    let s = stats(cells, &reads);
    let mut g = guess(&header, &s);
    if let Some(&kind) = options.kinds.get(name) {
        if kind != g.kind {
            g.agg = match kind {
                Kind::Money | Kind::Number => Agg::Sum,
                Kind::Percent => Agg::Average,
                _ => g.agg,
            };
            g.kind = kind;
            g.confidence = 1.0;
            g.reasons = vec!["you chose this type".into()];
            g.unknown = false;
        }
    }
    if let Some(&agg) = options.aggs.get(name) {
        g.agg = agg;
        g.unknown = false;
    }
    if g.kind == Kind::Percent {
        g.agg = Agg::Average;
    }

    let mut p = Profile {
        column: Column { name: name.to_string(), kind: g.kind, agg: g.agg, currency: String::new(), data: Values::Text },
        confidence: g.confidence,
        reasons: g.reasons,
        year_only: false,
    };
    let id = |what: &str| format!("{what}:{name}");
    let shown = fmt::isolate(name);
    let kind_fix = |current| Some(Fix::Kind { column: name.to_string(), current });
    let mut junk: Vec<String> = Vec::new();
    let mut junk_count = 0;
    let mut note_junk = |cell: &Cell| {
        junk_count += 1;
        let w = word(cell).unwrap_or_default();
        if junk.len() < 3 && !junk.contains(&w) {
            junk.push(w);
        }
    };

    match g.kind {
        Kind::Date => {
            let (mut order, ambiguous, numeric) = date_order(&reads);
            if let Some(&chosen) = options.date_orders.get(name) {
                order = chosen;
            }
            let serial = s.numbers as f64 >= s.n as f64 * 0.8 && s.max >= 20_000.0;
            let years = s.numbers as f64 >= s.n as f64 * 0.8 && s.min >= 1900.0 && s.max <= 2100.0;
            p.year_only = years;
            let days: Vec<i32> = cells
                .iter()
                .zip(&reads)
                .map(|(cell, read)| {
                    let Some(read) = read else { return NO_DATE };
                    let day = match (read.date, read.number) {
                        (Some(d), _) => d.day(order),
                        (None, Some(n)) if years => parse::valid(n.value as i32, 1, 1),
                        // Excel day 25569 is 1 January 1970.
                        (None, Some(n)) if serial => Some(n.value.floor() as i32 - 25_569),
                        _ => None,
                    };
                    day.unwrap_or_else(|| {
                        note_junk(cell);
                        NO_DATE
                    })
                })
                .collect();
            p.column.data = Values::Date(days);
            if ambiguous && numeric {
                let how = if order == DateOrder::DayFirst { "day/month/year" } else { "month/day/year" };
                out.push(Assumption::new(
                    id("date"),
                    format!("Dates in {shown} were read as {how}."),
                    Some(Fix::DateOrder { column: name.to_string(), current: order }),
                ));
            }
        }
        Kind::Money | Kind::Number | Kind::Percent => {
            // The most common currency wins; other currencies are never added to it.
            let currency = s.currencies.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0))).map(|(c, _)| *c);
            let unmarked_fractions = g.kind == Kind::Percent && s.percent_marks == 0 && s.numbers > 0 && s.min >= 0.0 && s.max <= 1.0;
            let mut left_out = 0;
            let values: Vec<f64> = cells
                .iter()
                .zip(&reads)
                .map(|(cell, read)| {
                    let Some(read) = read else { return f64::NAN };
                    match read.number {
                        Some(n) if g.kind == Kind::Money && n.currency.is_some() && n.currency != currency => {
                            left_out += 1;
                            f64::NAN
                        }
                        Some(n) if unmarked_fractions => n.value * 100.0,
                        Some(n) => n.value,
                        None => {
                            note_junk(cell);
                            f64::NAN
                        }
                    }
                })
                .collect();
            p.column.data = Values::Num(values);
            if g.kind == Kind::Money {
                p.column.currency = currency.unwrap_or("").to_string();
            }
            if left_out > 0 {
                let others: Vec<&str> = s.currencies.keys().copied().filter(|&c| Some(c) != currency).collect();
                let mut others = others;
                others.sort_unstable();
                out.push(Assumption::new(
                    id("currency"),
                    format!(
                        "{shown} mixes currencies. Only {} is counted; {} in {} {} left out.",
                        currency.unwrap_or(""),
                        plural(left_out, "row", "rows"),
                        others.join(", "),
                        if left_out == 1 { "is" } else { "are" }
                    ),
                    None,
                ));
            }
            if unmarked_fractions {
                out.push(Assumption::new(id("fraction"), format!("{shown} holds fractions such as 0.25, shown as 25%."), kind_fix(g.kind)));
            }
            if g.unknown {
                out.push(Assumption::new(
                    id("agg"),
                    format!("{shown} is averaged, not summed, because its header doesn't say what it measures."),
                    Some(Fix::Agg { column: name.to_string(), current: g.agg }),
                ));
            }
        }
        Kind::Category | Kind::Place | Kind::Id => {
            let (words, codes, merged) = category(cells);
            p.column.data = Values::Cat { words, codes };
            if merged > 0 && g.kind != Kind::Id {
                out.push(Assumption::new(
                    id("spelling"),
                    format!("In {shown}, spellings that differ only in capitals or spaces count as one ({} merged).", merged),
                    None,
                ));
            }
        }
        Kind::Text => {}
    }

    if junk_count > 0 {
        let examples = junk.iter().filter(|j| !j.is_empty()).map(|j| format!("\"{}\"", j.chars().take(30).collect::<String>())).collect::<Vec<_>>().join(", ");
        let what = match g.kind {
            Kind::Date => "a date",
            _ => "a number",
        };
        let left = if junk_count == 1 { "was" } else { "were" };
        out.push(Assumption::new(
            id("junk"),
            format!("{} in {shown} couldn't be read as {what} and {left} left out: {examples}.", plural(junk_count, "cell", "cells")),
            kind_fix(g.kind),
        ));
    }
    if g.confidence < 0.6 && g.kind != Kind::Text && !g.unknown && junk_count == 0 {
        out.push(Assumption::new(id("kind"), format!("{shown} was taken to be {}.", kind_words(g.kind)), kind_fix(g.kind)));
    }
    p
}

fn kind_words(kind: Kind) -> &'static str {
    match kind {
        Kind::Date => "a date",
        Kind::Money => "money",
        Kind::Number => "a number",
        Kind::Percent => "a percentage",
        Kind::Category => "a category",
        Kind::Place => "a place",
        Kind::Id => "an ID",
        Kind::Text => "free text",
    }
}

/// A "Currency" column says what each row's money is in.
fn separate_currency(profiles: &mut [Profile], options: &Options, out: &mut Vec<Assumption>) {
    let found = profiles.iter().enumerate().find_map(|(i, p)| {
        let (words, codes) = p.column.cats();
        let named = Name::new(&p.column.name).has(CURRENCY);
        let all_codes = words.iter().filter(|w| w.as_str() != BLANK).count() > 0
            && words.iter().all(|w| w == BLANK || parse::currency_code(w).is_some());
        if !(named || all_codes) || codes.is_empty() {
            return None;
        }
        let per_row: Vec<Option<String>> = codes
            .iter()
            .map(|&c| words.get(c as usize).filter(|w| *w != BLANK).map(|w| parse::currency_code(w).map_or_else(|| w.to_uppercase(), str::to_string)))
            .collect();
        Some((i, per_row))
    });
    let Some((source, per_row)) = found else { return };
    let mut tally: HashMap<&str, usize> = HashMap::new();
    per_row.iter().flatten().for_each(|c| *tally.entry(c).or_default() += 1);
    let Some(main) = tally.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0))).map(|(c, _)| c.to_string()) else { return };
    let other = |c: &Option<String>| c.as_ref().is_some_and(|c| *c != main);
    let left_out = per_row.iter().filter(|c| other(c)).count();
    let source_name = fmt::isolate(&profiles[source].column.name);
    let mut touched = Vec::new();
    for p in profiles.iter_mut() {
        if p.column.kind != Kind::Money || !p.column.currency.is_empty() {
            continue;
        }
        p.column.currency = main.clone();
        if let Values::Num(v) = &mut p.column.data {
            v.iter_mut().zip(&per_row).filter(|(_, c)| other(c)).for_each(|(v, _)| *v = f64::NAN);
        }
        touched.push(fmt::isolate(&p.column.name));
    }
    // Filtering to a currency that no total counts would show nothing.
    if left_out > 0 && !touched.is_empty() && !options.kinds.contains_key(&profiles[source].column.name) {
        profiles[source].column.kind = Kind::Text;
        profiles[source].reasons = vec!["it names each row's currency".into()];
    }
    if left_out > 0 && !touched.is_empty() {
        out.push(Assumption::new(
            "currency-column".into(),
            format!(
                "{source_name} mixes currencies. {} only {main}; {} in other currencies {} left out.",
                format!("{} {}", touched.join(" and "), if touched.len() == 1 { "counts" } else { "count" }),
                plural(left_out, "row", "rows"),
                if left_out == 1 { "is" } else { "are" }
            ),
            None,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(name: &str, values: &[&str]) -> (Kind, Agg) {
        let cells: Vec<Cell> = values.iter().map(|v| if v.is_empty() { Cell::Empty } else { Cell::Text(v.to_string()) }).collect();
        let refs: Vec<&Cell> = cells.iter().collect();
        let p = column(name, &refs, &Options::default(), &mut Vec::new());
        (p.column.kind, p.column.agg)
    }

    #[test]
    fn types_follow_header_and_values() {
        use Agg::*;
        use Kind::*;
        let n = ["12", "40", "7", "12"];
        assert_eq!(kind_of("Amount", &n), (Money, Sum));
        assert_eq!(kind_of("Unit Price", &n), (Money, Average));
        assert_eq!(kind_of("Units", &n), (Number, Sum));
        assert_eq!(kind_of("Number of units", &n), (Number, Sum));
        assert_eq!(kind_of("Order No.", &n).0, Id);
        assert_eq!(kind_of("Age", &n), (Number, Average));
        assert_eq!(kind_of("Total score", &n), (Number, Average));
        assert_eq!(kind_of("Wibble", &n), (Number, Average));
        assert_eq!(kind_of("Discount %", &n), (Percent, Average));
        assert_eq!(kind_of("Phone", &["01001234567", "01112223334"]).0, Id);
        assert_eq!(kind_of("رقم", &n).0, Id);
        assert_eq!(kind_of("عدد الطلبات", &n), (Number, Sum));
        assert_eq!(kind_of("المبلغ", &n), (Money, Sum));
        assert_eq!(kind_of("Year", &["2023", "2024"]).0, Date);
        assert_eq!(kind_of("When", &["2025-01-02", "2025-02-03"]).0, Date);
        assert_eq!(kind_of("City", &["Cairo", "Giza", "Cairo", "Giza"]).0, Place);
        assert_eq!(kind_of("Payment", &["Cash", "Card", "Cash", "Card"]).0, Category);
    }

    #[test]
    fn spellings_merge_and_blanks_are_named() {
        let cells: Vec<Cell> = ["Cairo", " cairo ", "CAIRO", "Cairo", "", "Giza"].iter().map(|s| Cell::Text(s.to_string())).collect();
        let (words, codes, merged) = category(&cells.iter().collect::<Vec<_>>());
        assert_eq!(words, ["Cairo", BLANK, "Giza"]);
        assert_eq!(codes, [0, 0, 0, 0, 1, 2]);
        assert_eq!(merged, 2);
    }
}
