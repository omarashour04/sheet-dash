//! Fixed scoring rules that pick the key numbers, charts and filters. No model, no randomness.

use crate::analyze::{Assumption, Options};
use crate::dates;
use crate::fmt::isolate;
use crate::insights::correlation;
use crate::model::*;
use crate::profile::fold_arabic;
use crate::query::{query, span};

/// The column sheet-dash works out when a sheet lists scores side by side.
pub(crate) const OVERALL: &str = "Overall average";
const MAX_CHARTS: usize = 6;

/// How many different values a column holds, blanks aside.
fn distinct(column: &Column) -> usize {
    match &column.data {
        Values::Cat { words, .. } => words.iter().filter(|w| *w != BLANK).count(),
        Values::Num(v) => {
            let mut seen: Vec<u64> = v.iter().filter(|v| v.is_finite()).map(|v| v.to_bits()).collect();
            seen.sort_unstable();
            seen.dedup();
            seen.len()
        }
        Values::Date(v) => {
            let mut seen: Vec<i32> = v.iter().copied().filter(|&d| d != NO_DATE).collect();
            seen.sort_unstable();
            seen.dedup();
            seen.len()
        }
        Values::Text => 0,
    }
}

fn present(column: &Column) -> usize {
    match &column.data {
        Values::Num(v) => v.iter().filter(|v| v.is_finite()).count(),
        Values::Date(v) => v.iter().filter(|&&d| d != NO_DATE).count(),
        Values::Cat { words, codes } => codes.iter().filter(|&&c| words[c as usize] != BLANK).count(),
        Values::Text => 0,
    }
}

fn mentions(name: &str, words: &[&str]) -> bool {
    let name = fold_arabic(&name.to_lowercase());
    words.iter().any(|w| name.contains(w))
}

/// Which measure the dashboard should be about.
fn measure_score(column: &Column, rows: usize) -> f64 {
    let base = match (column.kind, column.agg) {
        (Kind::Money, Agg::Sum) => 100.0,
        (Kind::Number, Agg::Sum) => 70.0,
        (Kind::Money, Agg::Average) => 50.0,
        (Kind::Number, Agg::Average) => 40.0,
        _ => 30.0,
    };
    let headline = mentions(&column.name, &["amount", "total", "revenue", "sales", "grand", "المبلغ", "اجمالي", "مبيعات", "ايراد"]);
    let mostly = present(column) as f64 / rows.max(1) as f64;
    let flat = if distinct(column) < 2 { 60.0 } else { 0.0 };
    let worked_out = if column.name == OVERALL { 45.0 } else { 0.0 };
    base + if headline { 20.0 } else { 0.0 } + mostly * 10.0 + worked_out - flat
}

/// How well a column splits the rows into groups.
fn group_score(column: &Column, rows: usize) -> Option<f64> {
    if !column.kind.is_group() {
        return None;
    }
    let (words, codes) = column.cats();
    let n = distinct(column);
    if n < 2 || (n > 20 && n * 5 > rows * 4) {
        return None;
    }
    let mut counts = vec![0usize; words.len()];
    codes.iter().for_each(|&c| counts[c as usize] += 1);
    let total: usize = counts.iter().zip(words).filter(|(_, w)| *w != BLANK).map(|(c, _)| *c).sum();
    // 1 when the groups are even, near 0 when one group holds nearly everything.
    let evenness = counts
        .iter()
        .zip(words)
        .filter(|(c, w)| **c > 0 && *w != BLANK)
        .map(|(&c, _)| {
            let p = c as f64 / total as f64;
            -p * p.ln()
        })
        .sum::<f64>()
        / (n as f64).ln();
    let size = match n {
        2..=12 => 5.0,
        13..=50 => 3.0,
        _ => 1.0,
    };
    let filled = total as f64 / rows.max(1) as f64;
    // What a thing is, or where, says more than how it was paid for.
    let headline = mentions(&column.name, &["category", "product", "type", "department", "city", "region", "branch", "class", "فئة", "فئه", "منتج", "نوع", "قسم", "مدينه", "فرع", "فصل"]);
    let aside = mentions(&column.name, &["payment", "method", "status", "currency", "دفع", "حاله"]);
    let name = if headline { 2.0 } else if aside { -1.0 } else { 0.0 };
    let place = if column.kind == Kind::Place { 1.0 } else { 0.0 };
    Some(size + evenness * 3.0 + filled * 3.0 + place + name)
}

/// Three or more columns of the same sort of number, such as subject scores or month columns.
fn similar_columns(data: &Dataset) -> Vec<usize> {
    let summary = ["total", "average", "avg", "mean", "overall", "sum", "متوسط", "مجموع", "اجمالي", "معدل"];
    let mut best: Vec<usize> = Vec::new();
    let mut currencies: Vec<&str> = data.columns.iter().map(|c| c.currency.as_str()).collect();
    currencies.sort_unstable();
    currencies.dedup();
    let sorts = [Agg::Average, Agg::Sum].into_iter().flat_map(|a| [Kind::Number, Kind::Money].into_iter().map(move |k| (a, k)));
    for (agg, kind) in sorts {
        for currency in &currencies {
            let group: Vec<(usize, f64, f64)> = data
                .columns
                .iter()
                .enumerate()
                .filter(|(_, c)| c.kind == kind && c.agg == agg && c.currency == *currency && !mentions(&c.name, &summary) && distinct(c) > 1)
                .filter_map(|(i, c)| {
                    let (min, max) = c.nums().iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
                    (max > 0.0).then_some((i, min, max))
                })
                .collect();
            // The largest set whose ranges are within three times of each other.
            for &(_, _, top) in &group {
                let near: Vec<usize> = group.iter().filter(|&&(_, min, max)| max <= top && max * 3.0 >= top && min >= -top).map(|g| g.0).collect();
                if near.len() >= 3 && near.len() > best.len() {
                    best = near;
                }
            }
        }
    }
    best
}

fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

/// Adds each row's mean across the score columns, unless the sheet already has a total or average.
fn add_overall(data: &mut Dataset, group: &[usize], out: &mut Vec<Assumption>) {
    let first = &data.columns[group[0]];
    let already = data.columns.iter().any(|c| c.kind.is_measure() && mentions(&c.name, &["total", "average", "avg", "overall", "متوسط", "مجموع", "معدل"]));
    if group.len() < 3 || first.agg != Agg::Average || already {
        return;
    }
    let values: Vec<f64> = (0..data.rows)
        .map(|r| {
            let (sum, n) = group.iter().map(|&i| data.columns[i].nums()[r]).filter(|v| v.is_finite()).fold((0.0, 0), |(s, n), v| (s + v, n + 1));
            if n == 0 {
                f64::NAN
            } else {
                sum / n as f64
            }
        })
        .collect();
    let names: Vec<String> = group.iter().map(|&i| isolate(&data.columns[i].name)).collect();
    let column = Column { name: OVERALL.into(), kind: first.kind, agg: Agg::Average, currency: first.currency.clone(), data: Values::Num(values) };
    data.columns.push(column);
    out.push(Assumption::new("overall".into(), format!("\"{OVERALL}\" is each row's average of {}.", list(&names)), None));
}

fn trend_step(days: &[i32], year_only: bool) -> Option<Step> {
    let (first, last) = span(days.iter().copied())?;
    if first == last {
        return None;
    }
    let count = |s| dates::period(last, s) - dates::period(first, s) + 1;
    if year_only {
        return Some(Step::Year);
    }
    // Sheets with one row per month date everything on the 1st.
    let monthly = days.iter().filter(|&&d| d != NO_DATE).all(|&d| dates::civil(d).2 == 1);
    Some(if !monthly && last - first < 45 {
        Step::Day
    } else if !monthly && count(Step::Month) < 6 {
        Step::Week
    } else if count(Step::Month) <= 60 {
        Step::Month
    } else if count(Step::Quarter) <= 60 {
        Step::Quarter
    } else {
        Step::Year
    })
}

/// Whether a candidate chart has anything to show.
fn says_something(data: &Dataset, spec: &Spec, chart: &Chart) -> bool {
    let probe = Spec { charts: vec![chart.clone()], kpis: Vec::new(), filters: Vec::new(), ..spec.clone() };
    let view = query(data, &probe, &Filters::default());
    let Some(view) = view.charts.first() else { return false };
    if chart.kind == ChartKind::Scatter {
        return view.points.len() > 2;
    }
    if chart.kind == ChartKind::Stacked {
        return view.series.len() > 1 && view.items.len() > 1;
    }
    let values: Vec<f64> = view.series.first().map(|s| s.values.iter().flatten().copied().collect()).unwrap_or_default();
    let shown = values.iter().filter(|v| **v != 0.0).count();
    if shown < 2 {
        return false;
    }
    if matches!(chart.kind, ChartKind::Compare | ChartKind::Histogram | ChartKind::Trend) {
        return true;
    }
    // Bars that are all the same height tell the reader nothing.
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let spread = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64).sqrt();
    mean == 0.0 || spread / mean.abs() >= 0.02
}

fn titled(data: &Dataset, measure: Option<usize>) -> String {
    match measure.map(|m| &data.columns[m]) {
        None => "Rows".into(),
        Some(c) if c.agg == Agg::Average && c.name != OVERALL && !mentions(&c.name, &["average", "avg", "متوسط"]) => format!("Average {}", isolate(&c.name)),
        Some(c) => isolate(&c.name),
    }
}

fn chart(kind: ChartKind, title: String, x: Option<usize>, y: Option<usize>, data: &Dataset) -> Chart {
    let agg = y.map(|y| data.columns[y].agg).unwrap_or_default();
    Chart { kind, title, x, y, agg, split: None, cols: Vec::new() }
}

/// Columns that can be summed or stacked into shares: counts and sums with nothing negative.
fn additive(data: &Dataset, measure: Option<usize>) -> bool {
    measure.is_none_or(|m| data.columns[m].agg == Agg::Sum && data.columns[m].nums().iter().all(|v| !(*v < 0.0)))
}

pub(crate) struct Chosen {
    pub spec: Spec,
    /// Every measure with its score, the main one first.
    pub measures: Vec<(usize, f64)>,
    /// Every category worth splitting by, the main one first.
    pub groups: Vec<usize>,
}

pub(crate) fn choose(data: &mut Dataset, title: String, year_only: &[usize], options: &Options, out: &mut Vec<Assumption>) -> Chosen {
    let rows = data.rows;
    let similar = similar_columns(data);
    if !similar.is_empty() {
        add_overall(data, &similar, out);
    }

    let arabic = data.columns.iter().filter(|c| c.name.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))).count();
    let rtl = arabic * 2 > data.columns.len();

    // Every measure, best first; ties go to the one further left.
    let mut measures: Vec<(usize, f64)> = data
        .columns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind.is_measure() && present(c) > 0)
        .map(|(i, c)| (i, measure_score(c, rows)))
        .collect();
    measures.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    if let Some(at) = options.main.as_ref().and_then(|m| measures.iter().position(|&(i, _)| data.columns[i].name == *m)) {
        let chosen = measures.remove(at);
        measures.insert(0, chosen);
    }
    let scored = measures.clone();
    let measures: Vec<usize> = measures.into_iter().map(|m| m.0).collect();
    let primary = measures.first().copied();

    let date = data
        .columns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind == Kind::Date && distinct(c) > 1)
        // The first column wins when several are just as full.
        .max_by_key(|(i, c)| (present(c), usize::MAX - i))
        .map(|(i, _)| i);
    let step = date.and_then(|d| trend_step(data.columns[d].dates(), year_only.contains(&d)));

    let mut groups: Vec<(usize, f64)> = data.columns.iter().enumerate().filter_map(|(i, c)| group_score(c, rows).map(|s| (i, s))).collect();
    groups.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut groups: Vec<usize> = groups.into_iter().map(|g| g.0).collect();
    if let Some(at) = options.by.as_ref().and_then(|b| groups.iter().position(|&i| data.columns[i].name == *b)) {
        let chosen = groups.remove(at);
        groups.insert(0, chosen);
    }

    // Key numbers.
    let mut kpis = Vec::new();
    if let Some(m) = primary {
        kpis.push(Kpi::Measure { col: m });
    }
    for &m in measures.iter().skip(1).take(2) {
        kpis.push(Kpi::Measure { col: m });
    }
    kpis.push(Kpi::Rows);
    if let Some(m) = primary.filter(|&m| data.columns[m].agg == Agg::Sum) {
        kpis.push(Kpi::PerRow { col: m });
    }
    // An ID that repeats counts something real, such as orders spread over several lines.
    if let Some(i) = data.columns.iter().position(|c| c.kind == Kind::Id && distinct(c) > 1 && distinct(c) * 10 < present(c) * 9) {
        kpis.insert(kpis.len().min(3), Kpi::Distinct { col: i });
    }
    for &g in &groups {
        if kpis.len() >= 3 {
            break;
        }
        kpis.push(Kpi::Distinct { col: g });
    }
    kpis.truncate(5);

    let mut spec = Spec {
        title,
        rtl,
        date,
        step,
        measure: primary,
        category: groups.first().copied(),
        kpis,
        charts: Vec::new(),
        filters: Vec::new(),
    };

    // Charts, each with a score.
    let name = |i: usize| isolate(&data.columns[i].name);
    let what = titled(data, primary);
    let mut candidates: Vec<(f64, Chart)> = Vec::new();
    if let (Some(d), Some(_)) = (date, step) {
        candidates.push((100.0, chart(ChartKind::Trend, format!("{what} over time"), Some(d), primary, data)));
    }
    if !similar.is_empty() {
        let first = &data.columns[similar[0]];
        let subjects = first.agg == Agg::Average && similar.iter().all(|&i| data.columns[i].nums().iter().all(|v| !(*v > 100.0)));
        let heading = match (first.agg, subjects) {
            (_, true) => "Average by subject",
            (Agg::Average, _) => "Average by column",
            (Agg::Sum, _) => "Total by column",
        };
        let mut c = chart(ChartKind::Compare, heading.into(), None, None, data);
        c.agg = first.agg;
        c.cols = similar.clone();
        candidates.push((95.0, c));
    }
    let mut donut_taken = false;
    for (rank, &g) in groups.iter().enumerate().take(4) {
        let heading = format!("{what} by {}", name(g));
        let slices = distinct(&data.columns[g]) + usize::from(data.columns[g].cats().0.iter().any(|w| w == BLANK));
        // One donut at most; the next small category gets bars.
        let (kind, score) = if slices <= 5 && additive(data, primary) && !donut_taken { (ChartKind::Donut, 72.0) } else { (ChartKind::Bars, 80.0) };
        donut_taken |= kind == ChartKind::Donut;
        candidates.push((score - rank as f64 * 9.0, chart(kind, heading, Some(g), primary, data)));
    }
    if let (Some(d), Some(_)) = (date, step) {
        if let Some(&g) = groups.iter().find(|&&g| (2..=5).contains(&distinct(&data.columns[g]))) {
            if additive(data, primary) {
                let mut c = chart(ChartKind::Stacked, format!("{what} over time by {}", name(g)), Some(d), primary, data);
                c.split = Some(g);
                candidates.push((62.0, c));
            }
        }
        let column = &data.columns[d];
        let weekdays = column.dates().iter().filter(|&&d| d != NO_DATE).fold(0u8, |seen, &d| seen | 1 << dates::weekday(d)).count_ones();
        if matches!(step, Some(Step::Day | Step::Week | Step::Month)) && distinct(column) >= 14 && weekdays >= 4 {
            candidates.push((48.0, chart(ChartKind::Weekday, format!("{what} by weekday"), Some(d), primary, data)));
        }
    }
    if let Some(m) = primary {
        if distinct(&data.columns[m]) >= 10 && rows >= 20 {
            candidates.push((52.0, chart(ChartKind::Histogram, format!("How {} is spread", name(m)), None, Some(m), data)));
        }
    }
    // The most strongly linked pair of measures.
    let mut pair: Option<(f64, usize, usize)> = None;
    let plain: Vec<usize> = measures.iter().copied().filter(|&m| data.columns[m].name != OVERALL && distinct(&data.columns[m]) > 10).take(6).collect();
    for (i, &a) in plain.iter().enumerate() {
        for &b in &plain[i + 1..] {
            let (xs, ys) = (data.columns[a].nums(), data.columns[b].nums());
            if let Some((r, n)) = correlation(xs.iter().copied().zip(ys.iter().copied())) {
                if n >= 10 && r.abs() >= 0.5 && r.abs() < 0.999 && pair.is_none_or(|p| r.abs() > p.0) {
                    // The better measure goes up the side.
                    pair = Some((r.abs(), b, a));
                }
            }
        }
    }
    if let Some((_, x, y)) = pair {
        candidates.push((58.0, chart(ChartKind::Scatter, format!("{} against {}", name(y), name(x)), Some(x), Some(y), data)));
    }
    // A second measure, so a sheet with little else still fills the page.
    if let Some(&m) = measures.iter().skip(1).find(|&&m| !similar.contains(&m)) {
        let second = titled(data, Some(m));
        if let Some(&g) = groups.first() {
            candidates.push((40.0, chart(ChartKind::Bars, format!("{second} by {}", name(g)), Some(g), Some(m), data)));
        }
        if let (Some(d), Some(_)) = (date, step) {
            candidates.push((38.0, chart(ChartKind::Trend, format!("{second} over time"), Some(d), Some(m), data)));
        }
    }
    // With something to count but no measure, counting rows is the measure.
    if primary.is_some() {
        if let Some(&g) = groups.first() {
            candidates.push((30.0, chart(ChartKind::Bars, format!("Rows by {}", name(g)), Some(g), None, data)));
        }
    }

    // Spreads of the other numbers, for sheets that would otherwise look bare.
    for (rank, &m) in measures.iter().skip(1).filter(|&&m| distinct(&data.columns[m]) >= 8 && rows >= 20).take(3).enumerate() {
        candidates.push((20.0 - rank as f64, chart(ChartKind::Histogram, format!("How {} is spread", name(m)), None, Some(m), data)));
    }

    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut used = vec![0u8; data.columns.len()];
    let mut donut = false;
    for (score, c) in candidates {
        // The spares only bring a thin dashboard up to four charts.
        if spec.charts.len() >= MAX_CHARTS || (score <= 20.0 && spec.charts.len() >= 4) {
            break;
        }
        let dimensions = [c.x.filter(|_| c.kind != ChartKind::Scatter), c.split];
        if dimensions.iter().flatten().any(|&d| used[d] >= 2) || (c.kind == ChartKind::Donut && donut) {
            continue;
        }
        if !says_something(data, &spec, &c) {
            continue;
        }
        dimensions.iter().flatten().for_each(|&d| used[d] += 1);
        donut |= c.kind == ChartKind::Donut;
        spec.charts.push(c);
    }

    // Filters: the date range, then the best categories.
    let room = 4 - usize::from(spec.date.is_some());
    spec.filters = groups.iter().copied().filter(|&g| distinct(&data.columns[g]) <= 50).take(room).collect();
    Chosen { spec, measures: scored, groups }
}
