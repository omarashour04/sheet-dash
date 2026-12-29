//! Gives each column a type, a confidence score and the reasons, and converts its cells.

use crate::analyze::{Assumption, Fix, Options};
use crate::dates;
use crate::fmt;
use crate::lang::{self, count_ar, ltr, Lang, CELL, ROW};
use crate::model::*;
use crate::parse::{self, DateOrder, Decimal};
use crate::read::{Cell, Sheet, Unit as CellUnit};
use crate::table::Table;
use std::collections::{HashMap, HashSet};

pub(crate) struct Profile {
    pub column: Column,
    pub confidence: f64,
    pub reasons: Vec<String>,
    /// Whether it is added up or averaged, and how sure that is.
    pub adding: Adding,
    /// A date to ask about, when nothing in the column settles its order.
    pub unclear_date: Option<UnclearDate>,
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
const TOTAL: &[&str] = &["total", "subtotal", "اجمالي", "مجموع"];
/// Words that mean money only when nothing else in the name says otherwise.
const WEAK_MONEY: &[&str] = &["value", "net", "gross", "قيمه", "صافي"];
const MEAN: &[&str] = &["average", "avg", "mean", "متوسط", "معدل"];
const PERIOD: &[&str] = &["day", "week", "month", "quarter", "year"];
/// How much there is at one moment. Adding January's stock to February's means nothing.
const LEVEL: &[&str] = &["stock", "inventory", "headcount", "closing", "opening", "onhand", "hand", "remaining", "outstanding", "balance", "مخزون", "متبقي", "رصيد"];
/// Words that turn a level into a movement, which does add up.
const MOVED: &[&str] = &["sold", "sale", "received", "added", "removed", "purchased", "ordered", "used", "مباع", "وارد", "صادر"];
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

    /// An amount for one thing or one hour, such as "Unit cost", "Hourly wage" or "Fee per visit".
    fn for_one(&self) -> bool {
        let word = |w: &str| self.words.iter().any(|x| x == w);
        // "Unit sales" counts units, and "Units" is a count, so only these pairs mean one unit.
        let one_unit = word("unit") && self.has(&["cost", "price", "fee", "charge", "tax", "vat", "discount", "profit", "margin", "amount", "revenue", "value", "weight"]);
        let one_day = word("daily") && self.has(&["wage", "salary", "rate", "pay", "fee"]);
        let arabic = (word("وحده") && (self.has(MONEY) || self.has(PRICE) || self.has(WEAK_MONEY))) || ["للوحده", "لكل", "بالساعه", "للساعه"].iter().any(|w| word(w));
        let slash = ["/unit", "/hour", "/hr", "/day", "/kg", "/item", "/piece"].iter().any(|s| self.lower.replace(' ', "").contains(s));
        word("per") || word("each") || word("hourly") || one_unit || one_day || arabic || slash
    }

    fn counts_things(&self) -> bool {
        ["number of", "no of", "no. of", "num of", "# of", "count of", "عدد"].iter().any(|p| self.lower.contains(p))
    }

    pub(crate) fn is_phone(&self) -> bool {
        self.has(PHONE)
    }

    pub(crate) fn is_year(&self) -> bool {
        self.has(YEAR)
    }

    /// Whether it uses a word that headers use.
    pub(crate) fn is_familiar(&self) -> bool {
        [PHONE, ID, COUNT, PRICE, MONEY, TOTAL, WEAK_MONEY, MEAN, AVERAGED, PERCENT, YEAR, DATE, PLACE].iter().any(|hints| self.has(hints))
    }

    /// A price for one, not a balance or a cost.
    pub(crate) fn is_price(&self) -> bool {
        self.has(&["price", "سعر"])
    }

    /// Something bought or sold by the piece, not how much is left of it.
    pub(crate) fn is_quantity(&self) -> bool {
        self.has(&["qty", "quantity", "unit", "piece", "sold", "كميه", "قطع"]) && !self.has(LEVEL) && !self.for_one()
    }

    pub(crate) fn is_identifier(&self) -> bool {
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
        Cell::Date(d) => dates::label(*d, Step::Day, Lang::En),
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
    confidence: f64,
    reasons: Vec<String>,
}

/// A date that reads two ways.
#[derive(Clone)]
pub(crate) struct UnclearDate {
    pub example: String,
    pub day_first: i32,
    pub month_first: i32,
    pub guess: DateOrder,
}

/// Whether a column is added up or averaged. Judged apart from its type: a column can surely be
/// money and still be unsafe to add up.
#[derive(Clone, Copy)]
pub(crate) struct Adding {
    pub agg: Agg,
    /// Finishes the sentence "it is added up because …".
    pub why: &'static str,
    /// When false, the user is told and asked.
    pub sure: bool,
}

/// Decides from the header alone. `settle` then looks at the rest of the sheet.
fn adding(name: &Name, money_marks: bool) -> Adding {
    let sum = |why, sure| Adding { agg: Agg::Sum, why, sure };
    let average = |why, sure| Adding { agg: Agg::Average, why, sure };
    if name.has(MEAN) {
        return average("the header says it is already an average", true);
    }
    if name.counts_things() {
        return sum("it counts things", true);
    }
    if name.for_one() {
        // "Revenue per month" can be one row per month, which does add up.
        let period = name.has(PERIOD) && name.words.iter().any(|w| w == "per");
        return average("it is an amount for one unit", !period);
    }
    if name.has(&["price", "سعر"]) && name.has(TOTAL) {
        return sum("it is each row's total price", true);
    }
    if name.has(PRICE) {
        return average("prices, rates and balances don't add up", true);
    }
    if name.has(AVERAGED) {
        return average("scores, ages and ratings don't add up", true);
    }
    if name.has(COUNT) {
        return sum("it counts things", true);
    }
    if name.has(MONEY) {
        return sum("it is an amount of money", true);
    }
    if name.has(TOTAL) {
        return sum("the header says it is a total", true);
    }
    if name.has(WEAK_MONEY) {
        return sum("the header sounds like an amount of money", false);
    }
    if money_marks {
        return sum("its values are money, though the header doesn't say what kind", false);
    }
    average("its header doesn't say what it measures", false)
}

fn guess(name: &Name, s: &Stats, lang: Lang) -> Guess {
    let n = s.n.max(1) as f64;
    let done = |kind, share: f64, header: bool, reason: String| Guess {
        kind,
        confidence: (share * if header { 1.0 } else { 0.8 }).clamp(0.0, 1.0),
        reasons: vec![reason],
    };
    let of = |count: usize, dates: bool| match lang {
        Lang::En => format!("{count} of {} values are {}", s.n, if dates { "dates" } else { "numbers" }),
        Lang::Ar => format!("{} من {} من القيم {}", ltr(count), ltr(s.n), if dates { "تواريخ" } else { "أرقام" }),
    };
    let say = |en: &str, ar: &str| lang.pick(en, ar).to_string();
    if s.n == 0 {
        return done(Kind::Text, 0.0, false, say("it has no values", "لا يحتوي على أي قيم"));
    }
    let (date_share, number_share) = (s.dates as f64 / n, s.numbers as f64 / n);
    let whole = s.numbers > 0 && s.integers == s.numbers;
    let distinct = s.distinct.len();

    if date_share >= 0.8 {
        return done(Kind::Date, date_share, name.has(DATE), of(s.dates, true));
    }
    if number_share >= 0.9 && whole && s.min >= 1900.0 && s.max <= 2100.0 && name.has(YEAR) {
        return done(Kind::Date, number_share, true, say("it holds years", "يحتوي على سنوات"));
    }
    // Serial numbers that lost their date format.
    if number_share >= 0.9 && s.min >= 20_000.0 && s.max <= 70_000.0 && name.has(DATE) && !name.counts_things() {
        return done(Kind::Date, number_share, true, say("its numbers are Excel dates", "أرقامه تواريخ محفوظة بصيغة Excel"));
    }
    if s.bools as f64 / n >= 0.8 {
        return done(Kind::Category, s.bools as f64 / n, false, say("it holds yes or no", "يحتوي على نعم أو لا"));
    }

    if number_share >= 0.8 {
        let numbers = of(s.numbers, false);
        let money_marks = s.currencies.values().sum::<usize>() * 2 > s.numbers;
        let percent = s.percent_marks * 2 > s.numbers || name.lower.contains('%') || name.has(PERCENT);
        let price = name.has(PRICE);
        if percent {
            return done(Kind::Percent, number_share, true, say("it holds percentages, which are never added up", "يحتوي على نسب مئوية، وهي لا تُجمع أبدًا"));
        }
        if !money_marks {
            if name.has(PHONE) && whole {
                return done(Kind::Id, number_share, true, say("the header says phone number", "العنوان يقول إنه رقم هاتف"));
            }
            if name.is_identifier() && whole && !price && !name.for_one() && !name.has(MONEY) {
                return done(Kind::Id, number_share, true, say("the header says it is an ID", "العنوان يقول إنه رقم تعريف"));
            }
            if s.code_like * 10 > s.numbers * 3 {
                return done(Kind::Id, number_share, false, say("it has leading zeros or very long numbers", "فيه أصفار في البداية أو أرقام طويلة جدًا"));
            }
            if name.has(GROUP_NUMBER) && whole && distinct <= 12 && s.max <= 20.0 {
                return done(Kind::Category, number_share, true, say("a few small numbers that name groups", "أرقام صغيرة قليلة تسمّي مجموعات"));
            }
            // 1, 2, 3 … under no header is a row number.
            let row_number = whole && s.numbers >= 10 && distinct == s.numbers && s.max - s.min == (s.numbers - 1) as f64 && s.min <= 1.0;
            if row_number && !name.has(MONEY) && !name.has(COUNT) && !name.has(AVERAGED) {
                return done(Kind::Id, number_share, false, say("it counts 1, 2, 3 …", "يَعُدّ 1، 2، 3 …"));
            }
        }
        if money_marks {
            return done(Kind::Money, number_share, true, say("its values carry a currency", "قيمه مكتوبة مع عملة"));
        }
        if price || name.has(MONEY) {
            return done(Kind::Money, number_share, true, say("the header says it is money", "العنوان يقول إنه مبلغ مالي"));
        }
        if name.counts_things() || name.has(COUNT) || name.has(AVERAGED) {
            return done(Kind::Number, number_share, true, say("the header says what it measures", "العنوان يوضح ما يقيسه"));
        }
        if name.has(TOTAL) || name.has(WEAK_MONEY) {
            return done(Kind::Money, number_share, false, say("the header suggests money", "العنوان يوحي بأنه مبلغ مالي"));
        }
        return done(Kind::Number, number_share, false, numbers);
    }

    let share = |k: usize| k as f64 / n;
    let unique = distinct as f64 / n;
    let length = s.text_chars as f64 / n;
    if name.has(PHONE) {
        return done(Kind::Id, 1.0, true, say("the header says phone number", "العنوان يقول إنه رقم هاتف"));
    }
    if name.is_identifier() && unique > 0.5 {
        return done(Kind::Id, unique, true, say("the header says it is an ID", "العنوان يقول إنه رقم تعريف"));
    }
    if length > 60.0 {
        return done(Kind::Text, 0.9, false, say("long free text", "نص حر طويل"));
    }
    if unique > 0.9 && s.n >= 20 {
        let code = share(s.with_digits) > 0.8 && share(s.spaced) < 0.2;
        return if code {
            done(Kind::Id, unique, false, say("nearly every value is a different code", "كل قيمة تقريبًا رمز مختلف"))
        } else {
            done(Kind::Text, unique, false, say("nearly every value is different", "كل قيمة تقريبًا مختلفة"))
        };
    }
    if name.has(PLACE) {
        return done(Kind::Place, 0.95, true, say("the header says it is a place", "العنوان يقول إنه مكان"));
    }
    if distinct <= 50 || distinct * 2 <= s.n {
        return done(Kind::Category, 1.0 - unique * 0.5, false, lang.pick(format!("{distinct} different values that repeat"), format!("قيم مختلفة تتكرر، عددها {}", ltr(distinct))));
    }
    done(Kind::Text, unique, false, say("too many different values to group", "القيم المختلفة أكثر من أن تُجمَّع"))
}

/// Picks day-first or month-first for the two-number dates of a column, and says whether it was a guess.
/// The last part is a date to ask about, when even the order of the rows doesn't settle it.
fn date_order(reads: &[Option<Read>]) -> (DateOrder, bool, bool, Option<UnclearDate>) {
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
        return (DateOrder::DayFirst, false, false, None);
    }
    if day_only + month_only > 0 {
        let order = if month_only > day_only { DateOrder::MonthFirst } else { DateOrder::DayFirst };
        return (order, day_only > 0 && month_only > 0, true, None);
    }
    // Both readings work, so take the one that leaves the dates better sorted, else day first.
    let sorted = |order| {
        let days: Vec<i32> = numeric().filter_map(|d| d.day(order)).collect();
        let up = days.windows(2).filter(|w| w[1] >= w[0]).count();
        let down = days.windows(2).filter(|w| w[1] <= w[0]).count();
        up.max(down)
    };
    let (by_day, by_month) = (sorted(DateOrder::DayFirst), sorted(DateOrder::MonthFirst));
    let order = if by_month > by_day { DateOrder::MonthFirst } else { DateOrder::DayFirst };
    // Rows in perfect order one way and not the other are proof enough.
    let settled = by_day != by_month && by_day.max(by_month) + 1 == numeric().count() && numeric().count() >= 5;
    let example = numeric().find_map(|d| match d {
        parse::Date::Numeric { a, b, year } if a != b => {
            Some(UnclearDate { example: format!("{a}/{b}/{year}"), day_first: d.day(DateOrder::DayFirst)?, month_first: d.day(DateOrder::MonthFirst)?, guess: order })
        }
        _ => None,
    });
    (order, true, true, example.filter(|_| !settled))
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

pub(crate) fn profile(sheet: &Sheet, table: &Table, options: &Options, lang: Lang, out: &mut Vec<Assumption>) -> Vec<Profile> {
    let mut profiles: Vec<Profile> = table
        .cols
        .iter()
        .zip(&table.names)
        .map(|(&col, name)| {
            let cells: Vec<&Cell> = table.rows.iter().map(|&r| sheet.cell(r, col)).collect();
            let mut p = column(name, &cells, options, lang, out);
            if let (Values::Num(_), Some((_, owners))) = (&p.column.data, sheet.owners.iter().find(|o| o.0 == col)) {
                p.column.owner = table.rows.iter().map(|&r| owners.get(r).copied().unwrap_or(NO_OWNER)).collect();
            }
            p
        })
        .collect();
    separate_currency(&mut profiles, options, lang, out);
    settle(&mut profiles, lang, out);
    profiles
}

const CHOSEN: &str = "you chose this";

/// Second thoughts on adding up, now that the whole sheet is known, and the list of doubtful ones.
fn settle(profiles: &mut [Profile], lang: Lang, out: &mut Vec<Assumption>) {
    let dated = profiles.iter().any(|p| {
        let mut days = p.column.dates().iter().filter(|&&d| d != NO_DATE);
        days.next().is_some_and(|first| days.any(|d| d != first))
    });
    let headers: Vec<Name> = profiles.iter().map(|p| Name::new(&p.column.name)).collect();
    let counted = profiles.iter().zip(&headers).any(|(p, h)| p.column.kind == Kind::Number && p.column.agg == Agg::Sum && !h.has(LEVEL));
    let money = profiles.iter().zip(&headers).any(|(p, h)| p.column.kind == Kind::Money && (!p.column.currency.is_empty() || h.has(MONEY) || h.has(PRICE)));
    for (p, header) in profiles.iter_mut().zip(&headers) {
        if !matches!(p.column.kind, Kind::Money | Kind::Number) {
            continue;
        }
        if p.adding.why != CHOSEN {
            let a = &mut p.adding;
            // A looked-up level is one per customer or product, whatever the dates of the rows.
            let dated = dated && p.column.owner.is_empty();
            if header.has(LEVEL) && !header.has(MOVED) && !header.for_one() {
                if a.agg == Agg::Sum && dated {
                    *a = Adding { agg: Agg::Average, why: "it looks like how much there was at one moment, and the sheet covers several dates", sure: false };
                } else if a.agg == Agg::Average && header.has(&["balance", "رصيد"]) && !dated {
                    *a = Adding { why: "balances usually don't add up, though one row per customer or account would", sure: false, ..*a };
                }
            } else if a.agg == Agg::Average && header.words.len() == 1 && header.has(&["price", "سعر"]) && dated && !counted {
                *a = Adding { why: "it is a price, though with no quantity column it may be what each row paid", sure: false, ..*a };
            } else if header.words.len() == 1 && header.has(TOTAL) && !money && !counted {
                *a = Adding { why: "the header says it is a total, but nothing in the sheet says of what", sure: false, ..*a };
            }
            p.column.agg = a.agg;
        }
        let added = p.column.agg == Agg::Sum;
        if !p.adding.sure {
            let (name, why) = (fmt::isolate(&p.column.name), lang::why(lang, p.adding.why));
            let text = match lang {
                Lang::En => {
                    let (did, not) = if added { ("added up", "averaged") } else { ("averaged", "added up") };
                    format!("{name} is {did}, not {not}, because {why}.")
                }
                Lang::Ar => {
                    let did = if added { "تُجمع قيمه ولا يُحسب متوسطها" } else { "يُحسب متوسط قيمه ولا تُجمع" };
                    format!("{name}: {did}، لأن {why}.")
                }
            };
            out.push(Assumption::new(
                format!("agg:{}", p.column.name),
                text,
                Some(Fix::Agg { column: p.column.name.clone(), current: p.column.agg }),
            ));
        }
    }
}

fn column(name: &str, cells: &[&Cell], options: &Options, lang: Lang, out: &mut Vec<Assumption>) -> Profile {
    let decimal = parse::decimal_style(cells.iter().filter_map(|c| match c {
        Cell::Text(s) => Some(s.as_str()),
        _ => None,
    }));
    let reads: Vec<Option<Read>> = cells.iter().map(|c| read_cell(c, decimal)).collect();
    let header = Name::new(name);
    let s = stats(cells, &reads);
    let mut g = guess(&header, &s, lang);
    if let Some(&kind) = options.kinds.get(name) {
        g.kind = kind;
        g.confidence = 1.0;
        g.reasons = vec![lang.pick("you chose this type", "أنت اخترت هذا النوع").into()];
    }
    let how = match g.kind {
        Kind::Percent => Adding { agg: Agg::Average, why: "percentages don't add up", sure: true },
        Kind::Money | Kind::Number => match options.aggs.get(name) {
            Some(&agg) => Adding { agg, why: CHOSEN, sure: true },
            None => adding(&header, s.currencies.values().sum::<usize>() * 2 > s.numbers),
        },
        _ => Adding { agg: Agg::Sum, why: "", sure: true },
    };

    let mut p = Profile {
        column: Column { name: name.to_string(), kind: g.kind, agg: how.agg, currency: String::new(), owner: Vec::new(), data: Values::Text },
        confidence: g.confidence,
        reasons: g.reasons,
        adding: how,
        unclear_date: None,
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
            let (mut order, ambiguous, numeric, example) = date_order(&reads);
            if let Some(&chosen) = options.date_orders.get(name) {
                order = chosen;
            } else {
                p.unclear_date = example;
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
                let day_first = order == DateOrder::DayFirst;
                let text = match lang {
                    Lang::En => format!("Dates in {shown} were read as {}.", if day_first { "day/month/year" } else { "month/day/year" }),
                    Lang::Ar => format!("قُرئت تواريخ {shown} بصيغة {}.", if day_first { "يوم/شهر/سنة" } else { "شهر/يوم/سنة" }),
                };
                out.push(Assumption::new(
                    id("date"),
                    text,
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
                let (main, others) = (currency.unwrap_or(""), others.join(", "));
                let text = match lang {
                    Lang::En => format!("{shown} mixes currencies. Only {main} is counted; {} in {others} {} left out.", plural(left_out, "row", "rows"), if left_out == 1 { "is" } else { "are" }),
                    Lang::Ar => format!("{shown} يخلط بين العملات. يُحتسب {} فقط، واستُبعد {} بعملة {}.", ltr(main), count_ar(left_out, &ROW), ltr(&others)),
                };
                out.push(Assumption::new(id("currency"), text, None));
            }
            if unmarked_fractions {
                let text = match lang {
                    Lang::En => format!("{shown} holds fractions such as 0.25, shown as 25%."),
                    Lang::Ar => format!("{shown} يحتوي على كسور مثل {}، وتظهر كنسبة {}.", ltr("0.25"), ltr("25%")),
                };
                out.push(Assumption::new(id("fraction"), text, kind_fix(g.kind)));
            }
        }
        Kind::Category | Kind::Place | Kind::Id => {
            let (words, codes, merged) = category(cells);
            p.column.data = Values::Cat { words, codes };
            if merged > 0 && g.kind != Kind::Id {
                let text = match lang {
                    Lang::En => format!("In {shown}, spellings that differ only in capitals or spaces count as one ({merged} merged)."),
                    Lang::Ar => format!("في {shown}، الكتابات التي تختلف في حالة الأحرف أو المسافات فقط تُعدّ قيمة واحدة (دُمج منها {}).", ltr(merged)),
                };
                out.push(Assumption::new(id("spelling"), text, None));
            }
        }
        Kind::Text => {}
    }

    if junk_count > 0 {
        let examples = junk.iter().filter(|j| !j.is_empty()).map(|j| format!("\"{}\"", j.chars().take(30).collect::<String>())).collect::<Vec<_>>().join(", ");
        let dates = g.kind == Kind::Date;
        let text = match lang {
            Lang::En => {
                let what = if dates { "a date" } else { "a number" };
                let left = if junk_count == 1 { "was" } else { "were" };
                format!("{} in {shown} couldn't be read as {what} and {left} left out: {examples}.", plural(junk_count, "cell", "cells"))
            }
            Lang::Ar => {
                let what = if dates { "تاريخ" } else { "رقم" };
                format!("في {shown}: تعذّرت قراءة {} على أنها {what}، فاستُبعدت: {examples}.", count_ar(junk_count, &CELL))
            }
        };
        out.push(Assumption::new(id("junk"), text, kind_fix(g.kind)));
    }
    if g.confidence < 0.6 && g.kind != Kind::Text && junk_count == 0 {
        let text = match lang {
            Lang::En => format!("{shown} was taken to be {}.", kind_words(g.kind, lang)),
            Lang::Ar => format!("اعتُبر العمود {shown} من نوع «{}».", kind_words(g.kind, lang)),
        };
        out.push(Assumption::new(id("kind"), text, kind_fix(g.kind)));
    }
    p
}

fn kind_words(kind: Kind, lang: Lang) -> &'static str {
    let (en, ar) = match kind {
        Kind::Date => ("a date", "تاريخ"),
        Kind::Money => ("money", "مبلغ مالي"),
        Kind::Number => ("a number", "رقم"),
        Kind::Percent => ("a percentage", "نسبة مئوية"),
        Kind::Category => ("a category", "فئة"),
        Kind::Place => ("a place", "مكان"),
        Kind::Id => ("an ID", "رقم تعريف"),
        Kind::Text => ("free text", "نص حر"),
    };
    lang.pick(en, ar)
}

/// The quantity and the price of a sheet that has one of each and no column for what they come to.
pub(crate) fn product(profiles: &[Profile]) -> Option<(usize, usize)> {
    let only = |good: &dyn Fn(&Profile, &Name) -> bool| {
        let mut found = profiles.iter().enumerate().filter(|(_, p)| good(p, &Name::new(&p.column.name))).map(|(i, _)| i);
        found.next().filter(|_| found.next().is_none())
    };
    if profiles.iter().any(|p| p.column.kind == Kind::Money && p.column.agg == Agg::Sum && p.column.owner.is_empty()) {
        return None;
    }
    let units = only(&|p, name| p.column.kind == Kind::Number && p.column.agg == Agg::Sum && p.column.owner.is_empty() && name.is_quantity())?;
    let price = only(&|p, name| p.column.kind == Kind::Money && p.column.agg == Agg::Average && name.is_price() && !name.has(MEAN))?;
    Some((units, price))
}

/// What each row is worth.
pub(crate) fn multiply(units: &Profile, price: &Profile, lang: Lang) -> Profile {
    let values = units.column.nums().iter().zip(price.column.nums()).map(|(a, b)| a * b).collect();
    Profile {
        column: Column {
            name: format!("{} × {}", units.column.name, price.column.name),
            kind: Kind::Money,
            agg: Agg::Sum,
            currency: price.column.currency.clone(),
            owner: Vec::new(),
            data: Values::Num(values),
        },
        confidence: 1.0,
        reasons: vec![lang.pick("you asked for it", "أنت طلبته").into()],
        adding: Adding { agg: Agg::Sum, why: CHOSEN, sure: true },
        unclear_date: None,
        year_only: false,
    }
}

/// A "Currency" column says what each row's money is in.
fn separate_currency(profiles: &mut [Profile], options: &Options, lang: Lang, out: &mut Vec<Assumption>) {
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
        profiles[source].reasons = vec![lang.pick("it names each row's currency", "يحدد عملة كل صف").into()];
    }
    if left_out > 0 && !touched.is_empty() {
        let text = match lang {
            Lang::En => format!(
                "{source_name} mixes currencies. {} only {main}; {} in other currencies {} left out.",
                format!("{} {}", touched.join(" and "), if touched.len() == 1 { "counts" } else { "count" }),
                plural(left_out, "row", "rows"),
                if left_out == 1 { "is" } else { "are" }
            ),
            Lang::Ar => format!("{source_name} يخلط بين العملات. تُحتسب في {} عملة {} فقط، واستُبعد {} بعملات أخرى.", touched.join(" و"), ltr(&main), count_ar(left_out, &ROW)),
        };
        out.push(Assumption::new("currency-column".into(), text, None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(name: &str, values: &[&str]) -> (Kind, Agg) {
        let cells: Vec<Cell> = values.iter().map(|v| if v.is_empty() { Cell::Empty } else { Cell::Text(v.to_string()) }).collect();
        let refs: Vec<&Cell> = cells.iter().collect();
        let p = column(name, &refs, &Options::default(), Lang::En, &mut Vec::new());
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
        assert_eq!(kind_of("Unit Cost", &n), (Money, Average));
        assert_eq!(kind_of("Hourly Wage", &n), (Money, Average));
        assert_eq!(kind_of("Cost per unit", &n), (Money, Average));
        assert_eq!(kind_of("Units per box", &n), (Number, Average));
        assert_eq!(kind_of("تكلفة الوحدة", &n), (Money, Average));
        assert_eq!(kind_of("Unit sales", &n), (Money, Sum));
        assert_eq!(kind_of("Monthly salary", &n), (Money, Sum));
        assert_eq!(kind_of("Total Price", &n), (Money, Sum));
        assert_eq!(kind_of("Total unit price", &n), (Money, Average));
        assert_eq!(kind_of("Average units", &n), (Number, Average));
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
