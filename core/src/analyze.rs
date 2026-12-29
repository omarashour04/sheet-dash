//! The whole pipeline: pick a sheet, find its table, type the columns, choose the dashboard.

use crate::choose;
use crate::fmt::isolate;
use crate::lang::{self, count_ar, ltr, Lang, Speak, ROW};
use crate::model::*;
use crate::parse::DateOrder;
use crate::profile::{self, Profile};
use crate::query::OVERALL;
use crate::ask::{self, Doubt, Question};
use crate::shape::Origin;
use crate::read::{Book, Error, Sheet};
use crate::table::{self, Table};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The user's corrections. Everything left empty is guessed.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    /// Sheet number, from 0.
    pub sheet: Option<usize>,
    /// Header row counted from 1, or 0 for none.
    pub header_row: Option<usize>,
    pub kinds: BTreeMap<String, Kind>,
    pub aggs: BTreeMap<String, Agg>,
    pub date_orders: BTreeMap<String, DateOrder>,
    pub keep_totals: bool,
    /// The column the dashboard is about.
    pub main: Option<String>,
    /// The category it is split by first.
    pub by: Option<String>,
    /// Whether to work out what each row is worth from its quantity and price.
    pub multiply: Option<bool>,
}

/// One control the "What I assumed" drawer can offer.
#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Fix {
    Sheet { options: Vec<String>, current: usize },
    Header { current: usize },
    Kind { column: String, current: Kind },
    Agg { column: String, current: Agg },
    DateOrder { column: String, current: DateOrder },
    Totals { keep: bool },
    Multiply { on: bool },
}

#[derive(Serialize, Clone, Debug)]
pub struct Assumption {
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

impl Assumption {
    pub(crate) fn new(id: String, text: String, fix: Option<Fix>) -> Assumption {
        Assumption { id, text, fix }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ColumnInfo {
    pub name: String,
    pub kind: Kind,
    pub agg: Agg,
    pub currency: String,
    pub confidence: f64,
    pub reasons: Vec<String>,
    /// Why a number is added up or averaged; empty for other columns.
    pub agg_reason: String,
    pub agg_sure: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TableInfo {
    pub sheet: String,
    pub sheets: Vec<String>,
    /// Counted from 1; 0 when the sheet has no header.
    pub header_row: usize,
    pub rows: usize,
    pub columns: usize,
}

#[derive(Clone, Debug)]
pub struct Analysis {
    pub dataset: Dataset,
    pub spec: Spec,
    pub assumptions: Vec<Assumption>,
    pub columns: Vec<ColumnInfo>,
    pub table: TableInfo,
    /// What the user should be asked, the most important first.
    pub questions: Vec<Question>,
    /// The columns the dashboard could be about, the best first.
    pub measures: Vec<String>,
}

/// How much real table a sheet holds, for picking the main one.
fn weight(table: &Table, sheet: &Sheet) -> f64 {
    let sample = table.rows.iter().take(200);
    let cells = sample.len().max(1) * table.cols.len().max(1);
    let mut full = 0;
    let mut numbers = false;
    for &r in sample {
        for &c in &table.cols {
            let cell = sheet.cell(r, c);
            full += !cell.is_empty() as usize;
            numbers |= matches!(cell, crate::read::Cell::Num(..) | crate::read::Cell::Date(_));
        }
    }
    let density = full as f64 / cells as f64;
    table.rows.len() as f64 * (table.cols.len() as f64).min(12.0) * density * if numbers { 1.5 } else { 1.0 } * if table.header.is_some() { 1.2 } else { 1.0 }
        // Putting sheets together never loses anything, so it wins a tie with its own parts.
        * if sheet.origin.made() { 1.05 } else { 1.0 }
}

/// Says how a sheet was put together, with enough numbers to check it by.
fn explain(origin: &Origin, lang: Lang, out: &mut Vec<Assumption>) {
    let list = |names: &[String]| names.iter().map(|n| isolate(n)).collect::<Vec<_>>().join(lang.pick(", ", "، "));
    match origin {
        Origin::File | Origin::Part => {}
        Origin::Whole { .. } => out.push(Assumption::new("whole".into(), lang.pick("This sheet looks like several tables, but is read as one.", "تبدو هذه الورقة كأنها عدة جداول، لكنها تُقرأ كجدول واحد.").into(), None)),
        Origin::Together { members, left_out, totals } => {
            let mut text = match lang {
                Lang::En => format!("{} sheets with the same columns are shown together: {}.", members.len(), list(members)),
                Lang::Ar => format!("تُعرض معًا الأوراق ذات الأعمدة نفسها (عددها {}): {}.", ltr(members.len()), list(members)),
            };
            if !left_out.is_empty() {
                text += &match lang {
                    Lang::En => format!(" Left out as a summary or a copy of the others: {}.", list(left_out)),
                    Lang::Ar => format!(" استُبعد لأنه ملخص أو نسخة من غيره: {}.", list(left_out)),
                };
            }
            if *totals > 0 {
                text += &match lang {
                    Lang::En => format!(" Total rows set aside: {totals}."),
                    Lang::Ar => format!(" صفوف الإجماليات المستبعدة: {}.", ltr(totals)),
                };
            }
            out.push(Assumption::new("together".into(), text, None));
        }
        Origin::Linked { links, inner, .. } => {
            explain(inner, lang, out);
            for l in links {
                let (sheet, key) = (isolate(&l.sheet), isolate(&l.key));
                let brought: Vec<String> = l.words.iter().chain(&l.numbers).cloned().collect();
                let mut text = match lang {
                    Lang::En if brought.is_empty() => format!("{sheet} was used to reach another sheet, matched by {key}. Found for {} of {} rows.", l.matched, l.rows),
                    Lang::Ar if brought.is_empty() => format!("استُخدمت {sheet} للوصول إلى ورقة أخرى بمطابقة {key}. وُجد لـ {} من {} من الصفوف.", ltr(l.matched), ltr(l.rows)),
                    Lang::En => format!("{} came from {sheet}, matched by {key}. Found for {} of {} rows.", list(&brought), l.matched, l.rows),
                    Lang::Ar => format!("أُخذ {} من {sheet} بمطابقة {key}. وُجد لـ {} من {} من الصفوف.", list(&brought), ltr(l.matched), ltr(l.rows)),
                };
                if l.shared && !l.numbers.is_empty() {
                    text += &match lang {
                        Lang::En => format!(" {} counted once for each {key}, not once for each row.", if l.numbers.len() == 1 { format!("{} is", list(&l.numbers)) } else { format!("{} are", list(&l.numbers)) }),
                        Lang::Ar => format!(" يُحتسب {} مرة واحدة لكل {key}، وليس مرة لكل صف.", list(&l.numbers)),
                    };
                }
                if l.loose > 0 {
                    text += &match lang {
                        Lang::En => format!(" In {} of them the ID is written differently, as in C-001 and c001.", l.loose),
                        Lang::Ar => format!(" في {} منها كُتب رقم التعريف بشكل مختلف، مثل {} و{}.", ltr(l.loose), ltr("C-001"), ltr("c001")),
                    };
                }
                if l.repeats > 0 {
                    text += &match lang {
                        Lang::En => format!(" Repeated rows there that say the same thing: {}.", l.repeats),
                        Lang::Ar => format!(" صفوف مكررة فيها تقول الشيء نفسه: {}.", ltr(l.repeats)),
                    };
                }
                if !l.dates_left.is_empty() {
                    text += &match lang {
                        Lang::En => format!(" Left behind, because the charts follow this sheet's own dates: {}.", list(&l.dates_left)),
                        Lang::Ar => format!(" لم يُؤخذ، لأن المخططات تتبع تواريخ هذه الورقة: {}.", list(&l.dates_left)),
                    };
                }
                out.push(Assumption::new(format!("link:{}", l.sheet), text, None));
            }
        }
    }
}

pub fn analyze(book: &Book, options: &Options) -> Result<Analysis, Error> {
    analyze_in(book, options, Speak::default())
}

/// The same, writing every word in the language chosen.
pub fn analyze_in(book: &Book, options: &Options, speak: Speak) -> Result<Analysis, Error> {
    let chosen = options.sheet.filter(|&i| i < book.sheets.len());
    let tables: Vec<(usize, Table)> = book
        .sheets
        .iter()
        .enumerate()
        .filter(|(i, _)| chosen.is_none_or(|c| c == *i))
        .filter_map(|(i, s)| table::find(s, options.header_row, options.keep_totals).map(|t| (i, t)))
        .collect();
    let mut tables: Vec<(f64, usize, Table)> = tables.into_iter().map(|(i, t)| (weight(&t, &book.sheets[i]), i, t)).collect();
    // The sort is stable, so the first of equally good sheets wins.
    tables.sort_by(|a, b| b.0.total_cmp(&a.0));
    // The ones to be wary of come right after the best of the others.
    let (sure, wary): (Vec<_>, Vec<_>) = tables.into_iter().partition(|t| !book.sheets[t.1].origin.unsure());
    let mut sure = sure.into_iter();
    let mut tables: Vec<(f64, usize, Table)> = sure.next().into_iter().collect();
    tables.extend(wary);
    tables.extend(sure);
    let best = tables.first().map_or(0.0, |t| t.0);
    // Once there is a choice to make, every sheet with a real table is offered.
    let special = book.sheets.iter().any(|s| s.origin != Origin::File);
    let real = |t: &Table| t.header.is_some() && t.cols.len() >= 2 && t.rows.len() >= 2;
    let rival_sheets: Vec<usize> = tables.iter().filter(|t| t.0 > 0.0 && (t.0 >= best * 0.8 || (special && real(&t.2)))).map(|t| t.1).collect();
    let (_, index, table) = tables.into_iter().next().ok_or(Error::Empty)?;
    if table.rows.is_empty() || table.cols.is_empty() {
        return Err(Error::Empty);
    }
    let sheet = &book.sheets[index];
    let lang = speak.resolve(&table.names);

    let mut assumptions = Vec::new();
    let sheets: Vec<String> = book.sheets.iter().map(|s| s.name.clone()).collect();
    if sheets.len() > 1 {
        let others: Vec<String> = sheets.iter().enumerate().filter(|(i, n)| *i != index && !book.sheets[*i].origin.made() && !sheet.origin.members().contains(&n.as_str())).map(|(_, n)| isolate(n)).collect();
        assumptions.push(Assumption::new(
            "sheet".into(),
            match lang {
                Lang::En if others.is_empty() => format!("Showing {}.", isolate(&sheet.name)),
                Lang::Ar if others.is_empty() => format!("المعروض: {}.", isolate(&sheet.name)),
                Lang::En => format!("Showing the sheet {}. Not shown: {}.", isolate(&sheet.name), others.join(", ")),
                Lang::Ar => format!("تُعرض ورقة {}. الأوراق غير المعروضة: {}.", isolate(&sheet.name), others.join("، ")),
            },
            Some(Fix::Sheet { options: sheets.clone(), current: index }),
        ));
    }
    explain(&sheet.origin, lang, &mut assumptions);
    for c in &sheet.clashes {
        let (from, key, example) = (isolate(&c.sheet), isolate(&c.key), isolate(&c.example));
        let text = match lang {
            Lang::En => format!("Nothing was looked up in {from}, because it lists the same {key} more than once with different details, such as {example}."),
            Lang::Ar => format!("لم يُؤخذ شيء من {from}، لأن فيها {key} نفسه أكثر من مرة بتفاصيل مختلفة، مثل {example}."),
        };
        assumptions.push(Assumption::new(format!("clash:{}", c.sheet), text, None));
    }
    if !table.empty.is_empty() {
        let names: Vec<String> = table.empty.iter().map(|n| isolate(n)).collect();
        let text = match lang {
            Lang::En => format!("Nothing is saved under {}, so it was left out. If Excel shows values there, open the file in Excel, save it, then open it here again.", names.join(", ")),
            Lang::Ar => format!("لا توجد قيم محفوظة تحت {}، فلم يُعرض. إذا كان Excel يعرض قيمًا هناك، فافتح الملف في Excel واحفظه ثم افتحه هنا مرة أخرى.", names.join("، ")),
        };
        assumptions.push(Assumption::new("empty".into(), text, None));
    }
    let header_row = table.header.map_or(0, |h| h.1 + 1);
    let header_text = match (table.header, lang) {
        (None, _) => lang.pick("No header row was found, so the columns are numbered.", "لم يُعثر على صف عناوين، فرُقّمت الأعمدة.").to_string(),
        (Some((top, last)), Lang::En) if top != last => format!("Rows {} and {} are the header, joined.", top + 1, last + 1),
        (Some((top, last)), Lang::Ar) if top != last => format!("الصفان {} و{} هما العناوين، وقد دُمجا.", ltr(top + 1), ltr(last + 1)),
        (Some(_), Lang::En) => format!("Row {header_row} is the header."),
        (Some(_), Lang::Ar) => format!("الصف {} هو صف العناوين.", ltr(header_row)),
    };
    // Only worth saying when it could have been something else.
    let first_filled = sheet.rows.iter().position(|r| r.iter().any(|c| !c.is_empty()));
    let plain = table.header.is_some_and(|(top, last)| top == last && Some(top) == first_filled);
    if !plain || options.header_row.is_some() {
        assumptions.push(Assumption::new("header".into(), header_text, Some(Fix::Header { current: header_row })));
    }
    if table.totals > 0 {
        let n = table.totals;
        let text = match lang {
            Lang::En if n == 1 => "1 total row was set aside so nothing is counted twice.".into(),
            Lang::En => format!("{n} total rows were set aside so nothing is counted twice."),
            Lang::Ar => format!("استُبعدت صفوف الإجماليات (عددها {}) حتى لا يُحسب شيء مرتين.", ltr(n)),
        };
        assumptions.push(Assumption::new("totals".into(), text, Some(Fix::Totals { keep: false })));
    } else if options.keep_totals {
        let text = lang.pick("Total rows are counted as ordinary rows.", "صفوف الإجماليات تُحتسب كصفوف عادية.");
        assumptions.push(Assumption::new("totals".into(), text.into(), Some(Fix::Totals { keep: true })));
    }
    if table.notes > 0 || table.repeated > 0 {
        let mut parts = Vec::new();
        if table.notes > 0 {
            parts.push(match lang {
                Lang::En => format!("{} note or title row{}", table.notes, if table.notes == 1 { "" } else { "s" }),
                Lang::Ar => format!("{} من الملاحظات أو العناوين", count_ar(table.notes, &ROW)),
            });
        }
        if table.repeated > 0 {
            parts.push(match lang {
                Lang::En => format!("{} repeated header row{}", table.repeated, if table.repeated == 1 { "" } else { "s" }),
                Lang::Ar => format!("{} من صفوف العناوين المكررة", count_ar(table.repeated, &ROW)),
            });
        }
        let text = match lang {
            Lang::En => format!("Skipped {}.", parts.join(" and ")),
            Lang::Ar => format!("تم تخطّي {}.", parts.join(" و")),
        };
        assumptions.push(Assumption::new("skipped".into(), text, None));
    }

    let mut profiles: Vec<Profile> = profile::profile(sheet, &table, options, lang, &mut assumptions);
    // The name sheet-dash uses for its own column must stay free.
    profiles.iter_mut().filter(|p| OVERALL.contains(&p.column.name.as_str())).for_each(|p| p.column.name.push_str(" (sheet)"));
    let product = profile::product(&profiles);
    let mut wanted = options.clone();
    if let (Some((q, p)), Some(on)) = (product, options.multiply) {
        let (units, price) = (isolate(&profiles[q].column.name), isolate(&profiles[p].column.name));
        let text = match (lang, on) {
            (Lang::En, true) => format!("{units} times {price} gives what each row is worth. This is only right if that price is what was paid at the time."),
            (Lang::En, false) => format!("{units} and {price} were not multiplied."),
            (Lang::Ar, true) => format!("قيمة كل صف هي {units} في {price}. هذا صحيح فقط إذا كان هذا السعر هو المدفوع وقتها."),
            (Lang::Ar, false) => format!("لم يُضرب {units} في {price}."),
        };
        assumptions.push(Assumption::new("multiply".into(), text, Some(Fix::Multiply { on })));
        if on {
            let made = profile::multiply(&profiles[q], &profiles[p], lang);
            wanted.main.get_or_insert(made.column.name.clone());
            profiles.push(made);
        }
    }
    let columns: Vec<ColumnInfo> = profiles
        .iter()
        .map(|p| ColumnInfo {
            name: p.column.name.clone(),
            kind: p.column.kind,
            agg: p.column.agg,
            currency: p.column.currency.clone(),
            confidence: p.confidence,
            reasons: p.reasons.clone(),
            agg_reason: lang::why(lang, p.adding.why).to_string(),
            agg_sure: p.adding.sure,
        })
        .collect();
    let year_only: Vec<usize> = profiles.iter().enumerate().filter(|(_, p)| p.year_only).map(|(i, _)| i).collect();
    let doubts: Vec<Doubt> = profiles
        .iter()
        .map(|p| Doubt { adding: p.adding, date: p.unclear_date.clone(), group: p.column.kind == Kind::Category && p.confidence < 0.6 })
        .collect();
    let mut dataset = Dataset { rows: table.rows.len(), columns: profiles.into_iter().map(|p| p.column).collect() };
    let title = book.name.rsplit_once('.').map_or(book.name.as_str(), |(stem, _)| stem).to_string();
    let arabic = lang::mostly_arabic(&table.names);
    let choose::Chosen { mut spec, measures, groups } = choose::choose(&mut dataset, title, &year_only, &wanted, lang, &mut assumptions);
    spec.rtl = lang == Lang::Ar;
    // Arabic sheets and Arabic readers start the week on Saturday.
    spec.saturday = arabic || spec.rtl;
    let rival_sheets: Vec<(usize, &Sheet)> = rival_sheets.into_iter().map(|i| (i, &book.sheets[i])).collect();
    let questions = ask::questions(&dataset, &spec, &doubts, &measures, &groups, &rival_sheets, product.filter(|_| options.multiply.is_none()), table.unnamed_totals, options, lang);
    let measures = measures.into_iter().map(|(i, _)| dataset.columns[i].name.clone()).collect();
    let info = TableInfo { sheet: sheet.name.clone(), sheets, header_row, rows: dataset.rows, columns: table.cols.len() };
    Ok(Analysis { dataset, spec, assumptions, columns, table: info, questions, measures })
}
