//! What to ask the user before the dashboard is made: always what it is about and what to compare,
//! then any real doubts about what it will show. Every question comes with a guess already chosen.

use crate::analyze::Options;
use crate::dates;
use crate::fmt::{self, isolate};
use crate::lang::{self, ltr, Lang};
use crate::model::*;
use crate::parse::DateOrder;
use crate::shape::Origin;
use crate::read::Sheet;
use crate::profile::{fold_arabic, Adding, UnclearDate};
use serde::Serialize;

/// Few enough to answer at a glance.
const MOST: usize = 5;
/// Room for a sheet per month, and all of them together.
const MOST_SHEETS: usize = 16;

#[derive(Serialize, Clone, Debug)]
pub struct Question {
    pub id: String,
    pub text: String,
    pub why: String,
    /// The chosen answer is the user's own, from before, not a guess.
    pub answered: bool,
    pub choices: Vec<Choice>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Choice {
    pub label: String,
    /// What the dashboard shows now.
    pub guess: bool,
    /// The corrections this answer makes. Whatever it leaves empty stays as it was.
    pub set: Options,
}

/// What profiling was unsure of, per column.
pub(crate) struct Doubt {
    pub adding: Adding,
    pub date: Option<UnclearDate>,
    pub group: bool,
}

fn choice(label: impl Into<String>, guess: bool, change: impl FnOnce(&mut Options)) -> Choice {
    let mut set = Options::default();
    change(&mut set);
    Choice { label: label.into(), guess, set }
}

/// What a sheet is called in the question. The ones sheet-dash made say what they are.
fn sheet_label(sheet: &Sheet, lang: Lang) -> String {
    match &sheet.origin {
        Origin::Together { members, .. } => match lang {
            Lang::En => format!("{} sheets together: {}", members.len(), isolate(&sheet.name)),
            Lang::Ar => format!("الأوراق معًا (عددها {}): {}", ltr(members.len()), isolate(&sheet.name)),
        },
        Origin::Whole { .. } => match lang {
            Lang::En => format!("{} as one table", isolate(&sheet.name)),
            Lang::Ar => format!("{} كجدول واحد", isolate(&sheet.name)),
        },
        Origin::Linked { base, links, sure, .. } => {
            let from: Vec<String> = links.iter().map(|l| isolate(&l.sheet)).collect();
            // The weakest link says how much would be missing.
            let few = links.iter().min_by_key(|l| l.matched).filter(|_| !sure);
            match lang {
                Lang::En if few.is_some() => format!("{} with details from {} (only {} of {} rows match)", isolate(base), from.join(", "), few.map_or(0, |l| l.matched), few.map_or(0, |l| l.rows)),
                Lang::Ar if few.is_some() => format!("{} مع التفاصيل من {} (يطابق {} فقط من {} من الصفوف)", isolate(base), from.join("، "), ltr(few.map_or(0, |l| l.matched)), ltr(few.map_or(0, |l| l.rows))),
                Lang::En => format!("{} with details from {}", isolate(base), from.join(", ")),
                Lang::Ar => format!("{} مع التفاصيل من {}", isolate(base), from.join("، ")),
            }
        }
        _ => isolate(&sheet.name),
    }
}

/// "Jan" or "March 2025", but not "Maria" or "Mark".
pub(crate) fn is_month(name: &str) -> bool {
    const FULL: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    const ARABIC: [&str; 12] = ["يناير", "فبراير", "مارس", "ابريل", "مايو", "يونيو", "يوليو", "اغسطس", "سبتمبر", "اكتوبر", "نوفمبر", "ديسمبر"];
    let name = fold_arabic(&name.to_lowercase());
    name.split(|c: char| !c.is_alphabetic()).any(|w| FULL.iter().any(|m| *m == w || (w.len() == 3 && m.starts_with(w))) || w == "sept" || ARABIC.contains(&w))
}

fn add_or_average(data: &Dataset, cols: &[usize], doubt: &Adding, lang: Lang) -> Question {
    let names: Vec<&str> = cols.iter().map(|&i| data.columns[i].name.as_str()).collect();
    let shown = match names.as_slice() {
        [one] => isolate(one),
        [first, .., last] => format!("{} {} {}", isolate(first), lang.pick("to", "إلى"), isolate(last)),
        [] => String::new(),
    };
    let first = &data.columns[cols[0]];
    // Seeing both results usually settles it. They only fit on the buttons for a single column.
    let result = |agg: Agg| {
        let (sum, n) = first.counted().fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
        let value = if agg == Agg::Sum { sum } else { sum / n.max(1) as f64 };
        if cols.len() == 1 { format!(": {}", ltr(fmt::value(value, &first.unit()))) } else { String::new() }
    };
    let set = |agg| move |o: &mut Options| o.aggs.extend(names.iter().map(|n| (n.to_string(), agg)));
    let mut choices = vec![
        choice(format!("{}{}", lang.pick("Add up", "اجمع"), result(Agg::Sum)), first.agg == Agg::Sum, set.clone()(Agg::Sum)),
        choice(format!("{}{}", lang.pick("Average", "المتوسط"), result(Agg::Average)), first.agg == Agg::Average, set.clone()(Agg::Average)),
    ];
    if cols.len() == 1 && first.kind == Kind::Number {
        choices.push(choice(lang.pick("Neither, it’s a code", "لا هذا ولا ذاك، إنه رمز"), false, |o| {
            o.kinds.insert(first.name.clone(), Kind::Id);
        }));
    }
    let added = first.agg == Agg::Sum;
    let why = match lang {
        Lang::En => {
            let did = if added { "added up" } else { "averaged" };
            let (they, why) = if cols.len() == 1 {
                ("it is", doubt.why.to_string())
            } else {
                ("they are", doubt.why.replace("its header doesn't", "their headers don't"))
            };
            format!("For now {they} {did}, because {why}.")
        }
        Lang::Ar => {
            let did = if added { "تُجمع القيم" } else { "يُحسب متوسط القيم" };
            format!("حاليًا {did}، لأن {}.", lang::why(lang, doubt.why))
        }
    };
    let text = match lang {
        Lang::En => format!("Should {shown} be added up or averaged?"),
        Lang::Ar => format!("هل نجمع {shown} أم نحسب المتوسط؟"),
    };
    Question { id: format!("agg:{}", first.name), text, why, answered: false, choices }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn questions(data: &Dataset, spec: &Spec, doubts: &[Doubt], measures: &[(usize, f64)], groups: &[usize], sheets: &[(usize, &Sheet)], product: Option<(usize, usize)>, unnamed_totals: usize, options: &Options, lang: Lang) -> Vec<Question> {
    let mut out = Vec::new();

    // Asked alone: every other question depends on the sheet.
    if options.sheet.is_none() && sheets.len() > 1 {
        return vec![Question {
            id: "sheet".into(),
            text: lang.pick("Which sheet do you want to see?", "أي ورقة تريد عرضها؟").into(),
            why: match &sheets[0].1.origin {
                Origin::Together { .. } => lang.pick("Some sheets have the same columns, so they can be read as one.", "بعض الأوراق لها الأعمدة نفسها، فيمكن قراءتها معًا."),
                Origin::Linked { .. } => lang.pick("Some sheets share an ID, so one can fill in details from another.", "بعض الأوراق تشترك في رقم تعريف، فيمكن لورقة أن تأخذ التفاصيل من أخرى."),
                _ if sheets.iter().any(|s| matches!(s.1.origin, Origin::Linked { sure: false, .. })) => lang.pick("Some sheets share an ID, but many rows found no match.", "بعض الأوراق تشترك في رقم تعريف، لكن صفوفًا كثيرة لم تجد ما يطابقها."),
                _ if sheets.iter().any(|s| s.1.origin == Origin::Part) => lang.pick("One sheet holds more than one table.", "إحدى الأوراق تحتوي على أكثر من جدول."),
                _ => lang.pick("Several sheets hold about the same amount of data.", "عدة أوراق تحتوي على كمية متقاربة من البيانات."),
            }
            .into(),
            answered: false,
            choices: sheets.iter().take(MOST_SHEETS).enumerate().map(|(at, (i, sheet))| choice(sheet_label(sheet, lang), at == 0, |o| o.sheet = Some(*i))).collect(),
        }];
    }

    // Also asked alone, as the answer adds a column the other questions could be about.
    if let Some((q, p)) = product {
        let (units, price) = (&data.columns[q], &data.columns[p]);
        let worth: f64 = units.nums().iter().zip(price.nums()).map(|(a, b)| a * b).filter(|v| v.is_finite()).sum();
        let worth = ltr(fmt::value(worth, &price.unit()));
        return vec![Question {
            id: "multiply".into(),
            text: match lang {
                Lang::En => format!("Multiply {} by {} to get sales?", isolate(&units.name), isolate(&price.name)),
                Lang::Ar => format!("هل نضرب {} في {} لحساب المبيعات؟", isolate(&units.name), isolate(&price.name)),
            },
            why: lang.pick("No column says what each row is worth. This is only right if the price is what was paid at the time.", "لا يوجد عمود يذكر قيمة كل صف. وهذا صحيح فقط إذا كان السعر هو المدفوع وقتها.").into(),
            answered: false,
            choices: vec![
                choice(lang.pick("No, leave them as they are", "لا، اتركهما كما هما"), true, |o| o.multiply = Some(false)),
                choice(lang.pick(format!("Yes: {worth}"), format!("نعم: {worth}")), false, |o| o.multiply = Some(true)),
            ],
        }];
    }

    if let Some((d, unclear)) = spec.date.and_then(|d| Some((d, doubts.get(d)?.date.as_ref()?))) {
        let name = &data.columns[d].name;
        let reading = |day: i32, order: DateOrder| {
            choice(dates::label(day, Step::Day, lang), order == unclear.guess, |o| {
                o.date_orders.insert(name.clone(), order);
            })
        };
        out.push(Question {
            id: format!("date:{name}"),
            text: match lang {
                Lang::En => format!("In {}, which day is {}?", isolate(name), unclear.example),
                Lang::Ar => format!("في {}، أي يوم هو {}؟", isolate(name), ltr(&unclear.example)),
            },
            why: lang.pick("Every date in the column works with the day first or the month first.", "كل تاريخ في العمود يصح قراءته باليوم أولًا أو بالشهر أولًا.").into(),
            answered: false,
            choices: vec![reading(unclear.day_first, DateOrder::DayFirst), reading(unclear.month_first, DateOrder::MonthFirst)],
        });
    }

    if unnamed_totals > 0 {
        out.push(Question {
            id: "totals".into(),
            text: match lang {
                Lang::En if unnamed_totals == 1 => "Is 1 row a subtotal?".into(),
                Lang::En => format!("Are {unnamed_totals} rows subtotals?"),
                Lang::Ar => format!("هل هذه مجاميع فرعية؟ عدد الصفوف: {}", ltr(unnamed_totals)),
            },
            why: lang.pick("Nothing calls them totals, but each equals the sum of the rows above it.", "لا يوجد ما يسمّيها مجاميع، لكن كلًا منها يساوي مجموع الصفوف التي فوقه.").into(),
            answered: false,
            choices: vec![
                choice(lang.pick("Yes, leave them out", "نعم، استبعدها"), true, |_| {}),
                choice(lang.pick("No, count them", "لا، احتسبها"), false, |o| o.keep_totals = true),
            ],
        });
    }

    // What the dashboard shows now comes first in both lists.
    let mut pick = |id: &str, text: &str, why: &str, cols: Vec<usize>, chosen: &Option<String>, set: fn(&mut Options, String)| {
        if cols.len() > 1 {
            let names = cols.iter().take(6).map(|&i| &data.columns[i].name);
            out.push(Question {
                id: id.into(),
                text: text.into(),
                why: why.into(),
                answered: chosen.as_ref().is_some_and(|c| *c == data.columns[cols[0]].name),
                choices: names.enumerate().map(|(at, name)| choice(isolate(name), at == 0, |o| set(o, name.clone()))).collect(),
            });
        }
    };
    pick("main", lang.pick("What should this dashboard be about?", "ما الذي تدور حوله لوحة المعلومات؟"), lang.pick("This is the number most of the charts will show.", "هذا هو الرقم الذي ستعرضه معظم المخططات."), measures.iter().map(|m| m.0).collect(), &options.main, |o, n| o.main = Some(n));
    pick("by", lang.pick("What do you want to compare?", "ما الذي تريد مقارنته؟"), lang.pick("The main number is split by this first.", "يُقسَّم الرقم الرئيسي حسبه أولًا."), groups.to_vec(), &options.by, |o, n| o.by = Some(n));

    let compared: Vec<usize> = spec.charts.iter().filter(|c| c.kind == ChartKind::Compare).flat_map(|c| c.cols.iter().copied()).collect();
    let mut used: Vec<usize> = Vec::new();
    let mut add = |i: Option<usize>| {
        if let Some(i) = i.filter(|i| !used.contains(i)) {
            used.push(i);
        }
    };
    add(spec.measure);
    for k in &spec.kpis {
        if let Kpi::Measure { col } = k {
            add(Some(*col));
        }
    }
    for c in &spec.charts {
        add(c.y);
        if c.kind == ChartKind::Scatter {
            add(c.x);
        }
    }
    let doubtful = |i: usize| doubts.get(i).filter(|d| !d.adding.sure).map(|d| &d.adding);
    let ask_adding = |i: usize| doubtful(i).filter(|_| !compared.contains(&i)).map(|d| add_or_average(data, &[i], d, lang));

    out.extend(spec.measure.and_then(ask_adding));

    // Columns side by side get one question between them. Marks out of 100 need none; months might.
    let unsure: Vec<usize> = compared.iter().copied().filter(|&i| doubtful(i).is_some()).collect();
    if let Some(&first) = unsure.first() {
        let marks = unsure.iter().all(|&i| !is_month(&data.columns[i].name) && data.columns[i].nums().iter().all(|v| !(*v < 0.0 || *v > 100.0)));
        if !marks {
            out.extend(doubtful(first).map(|d| add_or_average(data, &unsure, d, lang)));
        }
    }

    out.extend(used.iter().copied().filter(|&i| Some(i) != spec.measure).filter_map(ask_adding));

    let grouped = |i: usize| spec.filters.contains(&i) || spec.charts.iter().any(|c| c.x == Some(i) || c.split == Some(i));
    for (i, _) in doubts.iter().enumerate().filter(|(i, d)| d.group && grouped(*i)) {
        let name = &data.columns[i].name;
        let kind = |k| move |o: &mut Options| o.kinds.extend([(name.clone(), k)]);
        out.push(Question {
            id: format!("kind:{name}"),
            text: match lang {
                Lang::En => format!("Is {} a useful way to group the rows?", isolate(name)),
                Lang::Ar => format!("هل {} طريقة مفيدة لتجميع الصفوف؟", isolate(name)),
            },
            why: lang.pick("Most of its values differ, so the groups are very small.", "معظم قيمه مختلفة، فتكون المجموعات صغيرة جدًا.").into(),
            answered: false,
            choices: vec![
                choice(lang.pick("Yes, group by it", "نعم، جمّع حسبه"), true, kind(Kind::Category)),
                choice(lang.pick("No, leave it out", "لا، اتركه"), false, kind(Kind::Text)),
            ],
        });
    }
    // Nothing to choose between, but how the one number is worked out always matters.
    if out.is_empty() {
        if let Some((m, d)) = spec.measure.filter(|&m| data.columns[m].kind != Kind::Percent).and_then(|m| Some((m, doubts.get(m)?))) {
            out.push(Question { answered: options.aggs.contains_key(&data.columns[m].name), ..add_or_average(data, &[m], &d.adding, lang) });
        }
    }
    out.truncate(MOST);
    out
}
