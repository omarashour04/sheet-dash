//! What to ask the user. Only real doubts about something the dashboard shows, and each question
//! already has a guess in place, so ignoring them all is fine.

use crate::analyze::Options;
use crate::dates;
use crate::fmt::{self, isolate};
use crate::lang::{self, ltr, Lang};
use crate::model::*;
use crate::parse::DateOrder;
use crate::profile::{fold_arabic, Adding, UnclearDate};
use crate::query::OVERALL;
use serde::Serialize;

/// More than this at once is a form, not a quick question.
const MOST: usize = 4;

#[derive(Serialize, Clone, Debug)]
pub struct Question {
    pub id: String,
    pub text: String,
    pub why: String,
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

/// "Jan" or "March 2025", but not "Maria" or "Mark".
fn is_month(name: &str) -> bool {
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
        let (sum, n) = first.nums().iter().filter(|v| v.is_finite()).fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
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
    Question { id: format!("agg:{}", first.name), text, why, choices }
}

pub(crate) fn questions(data: &Dataset, spec: &Spec, doubts: &[Doubt], measures: &[(usize, f64)], sheets: &[(usize, String)], options: &Options, lang: Lang) -> Vec<Question> {
    let mut out = Vec::new();

    if options.sheet.is_none() && sheets.len() > 1 {
        out.push(Question {
            id: "sheet".into(),
            text: lang.pick("Which sheet do you want to see?", "أي ورقة تريد عرضها؟").into(),
            why: lang.pick("Several sheets hold about the same amount of data.", "عدة أوراق تحتوي على كمية متقاربة من البيانات.").into(),
            choices: sheets.iter().take(6).enumerate().map(|(at, (i, name))| choice(isolate(name), at == 0, |o| o.sheet = Some(*i))).collect(),
        });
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
            choices: vec![reading(unclear.day_first, DateOrder::DayFirst), reading(unclear.month_first, DateOrder::MonthFirst)],
        });
    }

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

    // Two measures as good as each other: only the user knows what the sheet is for.
    if options.main.is_none() {
        let top = measures.first().map_or(0.0, |m| m.1);
        let rivals: Vec<&str> = measures.iter().filter(|(i, s)| top - s < 5.0 && !compared.contains(i)).map(|(i, _)| data.columns[*i].name.as_str()).take(4).collect();
        let first_is_shown = measures.first().is_some_and(|(i, _)| !compared.contains(i) && !OVERALL.contains(&data.columns[*i].name.as_str()));
        if rivals.len() > 1 && first_is_shown {
            out.push(Question {
                id: "main".into(),
                text: lang.pick("What should this dashboard be about?", "ما الذي تدور حوله لوحة المعلومات؟").into(),
                why: lang.pick("These columns look equally important.", "هذه الأعمدة تبدو متساوية في الأهمية.").into(),
                choices: rivals.iter().enumerate().map(|(at, name)| choice(isolate(name), at == 0, |o| o.main = Some(name.to_string()))).collect(),
            });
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
            choices: vec![
                choice(lang.pick("Yes, group by it", "نعم، جمّع حسبه"), true, kind(Kind::Category)),
                choice(lang.pick("No, leave it out", "لا، اتركه"), false, kind(Kind::Text)),
            ],
        });
    }
    out.truncate(MOST);
    out
}
