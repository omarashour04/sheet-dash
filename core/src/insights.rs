//! Three to five plain sentences, each one calculated from the rows that pass the filters.

use crate::dates::{self, step_word};
use crate::fmt::{already_says, isolate, number, value};
use crate::lang::{count_ar, ltr, Lang, ROW};
use crate::model::*;
use crate::query::{by_code, by_period, measure, span, total, Acc, Mask, Numbers};

/// What the sentences are about: the main measure, or the rows themselves.
struct Subject<'a> {
    y: Option<Numbers<'a>>,
    agg: Agg,
    unit: Unit,
    name: String,
    lang: Lang,
}

impl Subject<'_> {
    fn counting(&self) -> bool {
        self.y.is_none()
    }
    fn of(&self, a: &Acc) -> Option<f64> {
        a.value(self.counting(), self.agg)
    }
    fn show(&self, v: f64) -> String {
        if self.counting() {
            rows_text(v as usize, self.lang)
        } else {
            shown(v, &self.unit, self.lang)
        }
    }
    /// "average Math", or just the name when it already says average.
    fn averaged(&self) -> String {
        if already_says(&self.name, Agg::Average) {
            self.name.clone()
        } else {
            format!("{} {}", self.lang.pick("average", "متوسط"), self.name)
        }
    }
    /// "Amount", "Average Price" or "The number of rows".
    fn title(&self) -> String {
        match (self.counting(), self.agg) {
            (true, _) => self.lang.pick("The number of rows", "عدد الصفوف").into(),
            (false, Agg::Sum) => self.name.clone(),
            (false, Agg::Average) => {
                let mut name = self.averaged();
                if let Some(rest) = name.strip_prefix("average ") {
                    name = format!("Average {rest}");
                }
                name
            }
        }
    }
}

fn rows_text(n: usize, lang: Lang) -> String {
    match lang {
        Lang::En => format!("{} row{}", number(n as f64), if n == 1 { "" } else { "s" }),
        Lang::Ar => count_ar(n, &ROW),
    }
}

/// An amount as written inside a sentence.
fn shown(v: f64, unit: &Unit, lang: Lang) -> String {
    lang.pick(value(v, unit), ltr(value(v, unit)))
}

fn percent(share: f64, lang: Lang) -> String {
    let p = share * 100.0;
    let text = if p >= 10.0 { format!("{p:.0}%") } else { format!("{}%", number((p * 10.0).round() / 10.0)) };
    lang.pick(text.clone(), ltr(text))
}

fn period_word(step: Step) -> &'static str {
    match step {
        Step::Day => "يوم",
        Step::Week => "أسبوع",
        Step::Month => "شهر",
        Step::Quarter => "ربع",
        Step::Year => "سنة",
    }
}

/// The change between neighbouring periods, and the best period. Half-empty first and last periods are left out.
fn over_time(data: &Dataset, spec: &Spec, mask: &Mask, s: &Subject) -> (Option<String>, Option<String>) {
    let (Some(date), Some(step)) = (spec.date, spec.step) else { return (None, None) };
    let days = data.columns[date].dates();
    let Some((first, last)) = span(mask.rows(0).map(|r| days[r])) else { return (None, None) };
    let totals = by_period(days, step, first, last, s.y, mask.rows(0));
    let base = dates::period(first, step);
    let complete = |i: usize| {
        let start = dates::start(base + i as i32, step);
        let end = dates::start(base + i as i32 + 1, step) - 1;
        // A few quiet days at either end still count as a whole period.
        let slack = (end - start + 1) * 15 / 100;
        (i > 0 || first <= start + slack) && (i + 1 < totals.len() || last >= end - slack)
    };
    let lang = s.lang;
    let word = step_word(step);
    let when = |i: usize| {
        let label = dates::label(base + i as i32, step, lang);
        if step == Step::Week {
            format!("{} {label}", lang.pick("the week of", "أسبوع"))
        } else {
            label
        }
    };
    let points: Vec<Option<f64>> = (0..totals.len()).map(|i| if complete(i) && totals[i].rows > 0 { s.of(&totals[i]) } else { None }).collect();

    let mut biggest: Option<(f64, usize)> = None;
    for i in 1..points.len() {
        if let (Some(a), Some(b)) = (points[i - 1], points[i]) {
            if a > 0.0 && b >= 0.0 {
                let change = (b - a) / a;
                if change.abs() >= 0.01 && biggest.is_none_or(|(c, _)| change.abs() > c.abs()) {
                    biggest = Some((change, i));
                }
            }
        }
    }
    let change = biggest.map(|(c, i)| {
        let by = percent(c.abs(), lang);
        match lang {
            Lang::En => format!("{} {} {by} from {} to {}, the biggest change from one {word} to the next.", s.title(), if c > 0.0 { "rose" } else { "fell" }, when(i - 1), when(i)),
            Lang::Ar => {
                // The verb agrees with "the number" (masculine) or "the value" (feminine).
                let subject = match (s.counting(), c > 0.0) {
                    (true, true) => format!("ارتفع {}", s.title()),
                    (true, false) => format!("انخفض {}", s.title()),
                    (false, true) => format!("ارتفعت قيمة {}", s.title()),
                    (false, false) => format!("انخفضت قيمة {}", s.title()),
                };
                format!("{subject} بنسبة {by} من {} إلى {}، وهو أكبر تغيّر بين فترتين متتاليتين.", when(i - 1), when(i))
            }
        }
    });

    let present: Vec<(usize, f64)> = points.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect();
    let best = present
        .iter()
        .copied()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|_| present.len() >= 3)
        .map(|(i, v)| {
            let label = dates::label(base + i as i32, step, lang);
            let when = if step == Step::Week && lang == Lang::En { format!("the one starting {label}") } else { label };
            match (lang, s.counting(), s.agg) {
                (Lang::En, true, _) => format!("The busiest {word} was {when}, with {}.", s.show(v)),
                (Lang::En, false, Agg::Sum) => format!("The best {word} for {} was {when}: {}.", s.name, s.show(v)),
                (Lang::En, false, Agg::Average) => format!("The highest {word} for {} was {when}: {}.", s.title().to_lowercase(), s.show(v)),
                (Lang::Ar, true, _) => format!("أكثر {} ازدحامًا: {when}، بعدد {}.", period_word(step), s.show(v)),
                (Lang::Ar, false, Agg::Sum) => format!("أفضل {} من حيث {}: {when}، بقيمة {}.", period_word(step), s.name, s.show(v)),
                (Lang::Ar, false, Agg::Average) => format!("أعلى قيمة من حيث {}: {when} ({}).", s.title(), s.show(v)),
            }
        });
    (change, best)
}

/// Who contributes most, and how much the top three hold together.
fn by_group(data: &Dataset, spec: &Spec, mask: &Mask, s: &Subject) -> (Option<String>, Option<String>) {
    let Some(col) = spec.category else { return (None, None) };
    let column = &data.columns[col];
    let (words, codes) = column.cats();
    let totals = by_code(words.len(), codes, s.y, mask.rows(0));
    let mut groups: Vec<(usize, f64)> = (0..words.len())
        .filter(|&i| words[i] != BLANK && totals[i].rows > 0)
        .filter_map(|i| s.of(&totals[i]).map(|v| (i, v)))
        .collect();
    if groups.len() < 2 {
        return (None, None);
    }
    let average = !s.counting() && s.agg == Agg::Average;
    if average && groups.iter().filter(|(i, _)| totals[*i].rows >= 3).count() >= 2 {
        groups.retain(|(i, _)| totals[*i].rows >= 3);
    }
    groups.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let (top, best) = groups[0];
    let top_name = isolate(&words[top]);
    let name = isolate(&column.name);
    if average {
        let all = total(s.y, mask.rows(0));
        let text = s.of(&all).map(|overall| match s.lang {
            Lang::En => format!("{top_name} has the highest {} by {name}: {}, against {} overall.", s.averaged(), s.show(best), s.show(overall)),
            Lang::Ar => format!("أعلى {} حسب {name} هو {top_name}: {}، مقابل {} في المجمل.", s.averaged(), s.show(best), s.show(overall)),
        });
        return (text, None);
    }
    // A share of a total that has negative parts would mislead.
    // Groups can share a customer, so a shared number is totalled again rather than group by group.
    let shared = s.y.is_some_and(|y| !y.owner.is_empty());
    let whole: f64 = if shared { s.of(&total(s.y, mask.rows(0))).unwrap_or(0.0) } else { totals.iter().filter_map(|t| s.of(t)).sum() };
    if totals.iter().filter_map(|t| s.of(t)).any(|v| v < 0.0) || whole <= 0.0 {
        return (None, None);
    }
    let tied = groups[1].1 == best;
    let leader = (!tied).then(|| {
        let (share, best) = (percent(best / whole, s.lang), s.show(best));
        match (s.lang, s.counting()) {
            (Lang::En, true) => format!("{top_name} appears most in {name}: {best} ({share} of all)."),
            (Lang::En, false) => format!("{top_name} leads {name} with {share} of {}: {best}.", s.name),
            (Lang::Ar, true) => format!("{top_name} هو الأكثر تكرارًا في {name}: {best} ({share} من الكل)."),
            (Lang::Ar, false) => format!("يتصدّر {top_name} في {name} بنسبة {share} من إجمالي {}: {best}.", s.name),
        }
    });
    let three = (groups.len() > 4 && !shared).then(|| {
        let sum: f64 = groups.iter().take(3).map(|g| g.1).sum();
        let share = percent(sum / whole, s.lang);
        match s.lang {
            Lang::En => format!("The 3 biggest of {} in {name} hold {share} of {}.", groups.len(), if s.counting() { "rows" } else { &s.name }),
            Lang::Ar => {
                let what = if s.counting() { "الصفوف".to_string() } else { format!("إجمالي {}", s.name) };
                format!("أكبر {} من أصل {} في {name} تمثّل {share} من {what}.", ltr(3), ltr(groups.len()))
            }
        }
    });
    (leader, three)
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len() - 1) as f64;
    let low = at.floor() as usize;
    let high = (low + 1).min(sorted.len() - 1);
    sorted[low] + (sorted[high] - sorted[low]) * (at - low as f64)
}

/// Rows far outside the usual range (three times the middle half).
fn outliers(mask: &Mask, s: &Subject) -> Option<String> {
    // A shared number would show up once for each of its rows.
    let y = s.y.filter(|y| y.owner.is_empty())?.nums;
    let mut v: Vec<f64> = mask.rows(0).map(|r| y[r]).filter(|v| v.is_finite()).collect();
    if v.len() < 12 {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let (q1, q3) = (quantile(&v, 0.25), quantile(&v, 0.75));
    let spread = q3 - q1;
    if spread <= 0.0 {
        return None;
    }
    let (high, low) = (q3 + 3.0 * spread, q1 - 3.0 * spread);
    let above = v.iter().rev().take_while(|&&x| x > high).count();
    let below = v.iter().take_while(|&&x| x < low).count();
    let (n, is_high, edge, extreme) = if above > 0 {
        (above, true, high, v[v.len() - 1])
    } else if below > 0 {
        (below, false, low, v[0])
    } else {
        return None;
    };
    let (rows, edge, extreme) = (rows_text(n, s.lang), shown(edge, &s.unit, s.lang), shown(extreme, &s.unit, s.lang));
    Some(match s.lang {
        Lang::En => {
            let verb = if n == 1 { "has an" } else { "have" };
            let (how, side, which) = if is_high { ("high", "above", "largest") } else { ("low", "below", "smallest") };
            format!("{rows} {verb} unusually {how} {}, {side} {edge}. The {which} is {extreme}.", s.name)
        }
        Lang::Ar => {
            let (how, side, which) = if is_high { ("مرتفعة", "أعلى", "أكبرها") } else { ("منخفضة", "أقل", "أصغرها") };
            format!("يوجد {rows} بقيمة {} {how} بشكل غير معتاد ({side} من {edge}). {which} {extreme}.", s.name)
        }
    })
}

/// Pearson's r over the rows that have both values.
pub(crate) fn correlation(pairs: impl Iterator<Item = (f64, f64)>) -> Option<(f64, usize)> {
    let (mut n, mut mx, mut my, mut sxx, mut syy, mut sxy) = (0usize, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (x, y) in pairs.filter(|(x, y)| x.is_finite() && y.is_finite()) {
        n += 1;
        let dx = x - mx;
        let dy = y - my;
        mx += dx / n as f64;
        my += dy / n as f64;
        sxx += dx * (x - mx);
        syy += dy * (y - my);
        sxy += dx * (y - my);
    }
    (n > 2 && sxx > 0.0 && syy > 0.0).then(|| (sxy / (sxx * syy).sqrt(), n))
}

fn related(data: &Dataset, spec: &Spec, mask: &Mask) -> Option<String> {
    let chart = spec.charts.iter().find(|c| c.kind == ChartKind::Scatter)?;
    let (a, b) = (chart.x?, chart.y?);
    let (xs, ys) = (measure(data, Some(a))?.nums, measure(data, Some(b))?.nums);
    let (r, n) = correlation(mask.rows(0).map(|i| (xs[i], ys[i])))?;
    if n < 10 || r.abs() < 0.5 {
        return None;
    }
    let (a, b) = (isolate(&data.columns[a].name), isolate(&data.columns[b].name));
    let how = format!("{r:.2}");
    Some(match (spec.lang, r > 0.0) {
        (Lang::En, true) => format!("{a} and {b} rise together (correlation {how})."),
        (Lang::En, false) => format!("{b} tends to fall as {a} rises (correlation {how})."),
        (Lang::Ar, true) => format!("{a} و{b} يرتفعان معًا (معامل الارتباط {}).", ltr(how)),
        (Lang::Ar, false) => format!("كلما ارتفعت قيمة {a} تميل قيمة {b} إلى الانخفاض (معامل الارتباط {}).", ltr(how)),
    })
}

/// The best and worst of the columns a comparison chart puts side by side.
fn compared(data: &Dataset, spec: &Spec, mask: &Mask) -> Option<String> {
    let chart = spec.charts.iter().find(|c| c.kind == ChartKind::Compare)?;
    let mut scores: Vec<(usize, f64)> = chart
        .cols
        .iter()
        .filter_map(|&i| {
            let acc = total(Some(Numbers::of(&data.columns[i])), mask.rows(0));
            (acc.n > 0).then(|| acc.value(false, chart.agg)).flatten().map(|v| (i, v))
        })
        .collect();
    if scores.len() < 2 {
        return None;
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    let lang = spec.lang;
    let show = |(i, v): (usize, f64)| format!("{} {} {}", isolate(&data.columns[i].name), lang.pick("at", "بقيمة"), shown(v, &data.columns[i].unit(), lang));
    let (first, last) = (show(scores[0]), show(scores[scores.len() - 1]));
    let sum = chart.agg == Agg::Sum;
    Some(match lang {
        Lang::En => format!("The highest {} is {first}, and the lowest is {last}.", if sum { "total" } else { "average" }),
        Lang::Ar => {
            let kind = if sum { "إجمالي" } else { "متوسط" };
            format!("أعلى {kind}: {first}، وأدنى {kind}: {last}.")
        }
    })
}

pub(crate) fn insights(data: &Dataset, spec: &Spec, mask: &Mask) -> Vec<String> {
    let rows = mask.rows(0).count();
    let lang = spec.lang;
    if rows == 0 {
        return vec![lang.pick("No rows match these filters.", "لا توجد صفوف تطابق هذه الفلاتر.").into()];
    }
    let column = spec.measure.map(|m| &data.columns[m]);
    let s = Subject {
        y: measure(data, spec.measure),
        agg: column.map(|c| c.agg).unwrap_or_default(),
        unit: column.map(|c| c.unit()).unwrap_or_default(),
        name: column.map(|c| isolate(&c.name)).unwrap_or_else(|| lang.pick("rows", "الصفوف").into()),
        lang,
    };
    let (change, best) = over_time(data, spec, mask, &s);
    let (leader, three) = by_group(data, spec, mask, &s);
    let mut out: Vec<String> = [compared(data, spec, mask), change, leader, best, outliers(mask, &s), related(data, spec, mask), three]
        .into_iter()
        .flatten()
        .take(5)
        .collect();

    // Plain facts fill the list when the data has little to say.
    if out.len() < 3 {
        // "Per row" means nothing for a number that several rows share.
        if let Some(y) = s.y.filter(|y| y.owner.is_empty()) {
            let values: Vec<f64> = mask.rows(0).map(|r| y.nums[r]).filter(|v| v.is_finite()).collect();
            if !values.is_empty() {
                let mean = values.iter().sum::<f64>() / values.len() as f64;
                let (what, mean, rows) = (s.averaged(), s.show(mean), rows_text(values.len(), lang));
                out.push(match lang {
                    Lang::En => format!("The {what} per row is {mean}, across {rows}."),
                    Lang::Ar => format!("{what} لكل صف هو {mean}، عبر {rows}."),
                });
            }
            let (min, max) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
            if max > min {
                let (name, min, max) = (&s.name, s.show(min), s.show(max));
                out.push(match lang {
                    Lang::En => format!("{name} runs from {min} to {max}."),
                    Lang::Ar => format!("تتراوح قيم {name} من {min} إلى {max}."),
                });
            }
        }
    }
    if out.len() < 3 {
        if let Some((col, days)) = spec.date.map(|d| (&data.columns[d], data.columns[d].dates())) {
            if let Some((a, b)) = span(mask.rows(0).map(|r| days[r])) {
                let (name, a, b) = (isolate(&col.name), dates::label(a, Step::Day, lang), dates::label(b, Step::Day, lang));
                out.push(match lang {
                    Lang::En => format!("{name} runs from {a} to {b}."),
                    Lang::Ar => format!("{name}: من {a} إلى {b}."),
                });
            }
        }
    }
    if out.len() < 3 {
        let rows = rows_text(rows, lang);
        out.push(match lang {
            Lang::En => format!("The dashboard covers {rows}."),
            Lang::Ar => format!("تغطي لوحة المعلومات {rows}."),
        });
    }
    out
}
