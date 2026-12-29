//! One function answers everything on screen: `query(dataset, spec, filters) -> view`.

use crate::custom;
use crate::dates;
use crate::fmt::{already_says, isolate};
use crate::insights::insights;
use crate::lang::{ltr, Lang};
use crate::model::*;
use std::collections::HashSet;

/// Most bars a category chart draws before the rest become "Other".
const TOP: usize = 10;
/// Most slices of a round chart, one per palette colour, before the rest become "Other".
const SLICES: usize = 5;
/// Most points a scatter draws.
const POINTS: usize = 1500;

/// Which filters each row fails, one bit per filtered column.
pub(crate) struct Mask {
    bits: Vec<u32>,
    cols: Vec<usize>,
}

impl Mask {
    fn new(data: &Dataset, spec: &Spec, filters: &Filters) -> Mask {
        let mut mask = Mask { bits: vec![0; data.rows], cols: Vec::new() };
        if let (Some(col), Some([from, to])) = (spec.date, filters.dates) {
            if let Some(column) = data.columns.get(col) {
                let bit = mask.push(col);
                for (row, &day) in column.dates().iter().enumerate() {
                    if day == NO_DATE || day < from || day > to {
                        mask.bits[row] |= bit;
                    }
                }
            }
        }
        for f in &filters.cats {
            let Some(column) = data.columns.get(f.col) else { continue };
            let (words, codes) = column.cats();
            if f.codes.is_empty() || codes.is_empty() || mask.cols.len() >= 31 {
                continue;
            }
            let mut wanted = vec![false; words.len()];
            for &c in &f.codes {
                if let Some(w) = wanted.get_mut(c as usize) {
                    *w = true;
                }
            }
            let bit = mask.push(f.col);
            for (row, &code) in codes.iter().enumerate() {
                if !wanted.get(code as usize).copied().unwrap_or(false) {
                    mask.bits[row] |= bit;
                }
            }
        }
        mask
    }

    fn push(&mut self, col: usize) -> u32 {
        self.cols.push(col);
        1 << (self.cols.len() - 1)
    }

    /// The bits belonging to these columns, for a chart that ignores its own filter.
    fn of(&self, cols: &[Option<usize>]) -> u32 {
        self.cols
            .iter()
            .enumerate()
            .filter(|(_, c)| cols.contains(&Some(**c)))
            .fold(0, |bits, (i, _)| bits | 1 << i)
    }

    pub(crate) fn passes(&self, row: usize, ignore: u32) -> bool {
        self.bits[row] & !ignore == 0
    }

    pub(crate) fn rows(&self, ignore: u32) -> impl Iterator<Item = usize> + '_ {
        (0..self.bits.len()).filter(move |&r| self.passes(r, ignore))
    }
}

/// A running total.
#[derive(Clone, Copy, Default)]
pub(crate) struct Acc {
    pub sum: f64,
    /// Rows with a value.
    pub n: usize,
    /// All rows.
    pub rows: usize,
}

impl Acc {
    fn add(&mut self, y: Option<&[f64]>, row: usize) {
        self.rows += 1;
        if let Some(v) = y.and_then(|y| y.get(row)) {
            if v.is_finite() {
                self.sum += v;
                self.n += 1;
            }
        }
    }

    /// The count, sum or average. An average of nothing is nothing.
    pub(crate) fn value(&self, counting: bool, agg: Agg) -> Option<f64> {
        if counting {
            Some(self.rows as f64)
        } else if agg == Agg::Sum {
            Some(self.sum)
        } else {
            (self.n > 0).then(|| self.sum / self.n as f64)
        }
    }
}

/// The numbers being added up, and what each belongs to when several rows share one.
#[derive(Clone, Copy)]
pub(crate) struct Numbers<'a> {
    pub nums: &'a [f64],
    pub owner: &'a [u32],
}

impl<'a> Numbers<'a> {
    pub(crate) fn of(column: &'a Column) -> Numbers<'a> {
        Numbers { nums: column.nums(), owner: &column.owner }
    }
}

/// Adds rows to running totals, counting a shared number once in each group.
pub(crate) struct Tally<'a> {
    y: Option<Numbers<'a>>,
    seen: HashSet<(usize, u32)>,
}

impl<'a> Tally<'a> {
    pub(crate) fn new(y: Option<Numbers<'a>>) -> Tally<'a> {
        Tally { y, seen: HashSet::new() }
    }

    pub(crate) fn add(&mut self, acc: &mut Acc, group: usize, row: usize) {
        let again = self.y.is_some_and(|y| y.owner.get(row).is_some_and(|&o| o != NO_OWNER && y.nums[row].is_finite() && !self.seen.insert((group, o))));
        acc.add(self.y.filter(|_| !again).map(|y| y.nums), row);
    }
}

/// One total over these rows.
pub(crate) fn total(y: Option<Numbers>, rows: impl Iterator<Item = usize>) -> Acc {
    let (mut acc, mut tally) = (Acc::default(), Tally::new(y));
    rows.for_each(|r| tally.add(&mut acc, 0, r));
    acc
}

pub(crate) fn measure(data: &Dataset, col: Option<usize>) -> Option<Numbers<'_>> {
    col.and_then(|c| data.columns.get(c)).map(Numbers::of)
}

/// First and last day present in a date column.
pub(crate) fn span(days: impl Iterator<Item = i32>) -> Option<(i32, i32)> {
    days.filter(|&d| d != NO_DATE).fold(None, |s, d| Some(s.map_or((d, d), |(a, b): (i32, i32)| (a.min(d), b.max(d)))))
}

/// Totals per period from `first` to `last`, for the rows that pass.
pub(crate) fn by_period(days: &[i32], step: Step, first: i32, last: i32, y: Option<Numbers>, rows: impl Iterator<Item = usize>) -> Vec<Acc> {
    let base = dates::period(first, step);
    let count = (dates::period(last, step) - base + 1).clamp(0, 5000) as usize;
    let mut out = vec![Acc::default(); count];
    let mut tally = Tally::new(y);
    for row in rows {
        let day = days[row];
        if day == NO_DATE || day < first || day > last {
            continue;
        }
        let at = (dates::period(day, step) - base) as usize;
        if let Some(a) = out.get_mut(at) {
            tally.add(a, at, row);
        }
    }
    out
}

/// Totals per category code, for the rows that pass.
pub(crate) fn by_code(words: usize, codes: &[u32], y: Option<Numbers>, rows: impl Iterator<Item = usize>) -> Vec<Acc> {
    let mut out = vec![Acc::default(); words];
    let mut tally = Tally::new(y);
    for row in rows {
        let at = codes[row] as usize;
        if let Some(a) = out.get_mut(at) {
            tally.add(a, at, row);
        }
    }
    out
}

/// Palette slot of each code: its rank by size over the whole file, so filtering never recolours.
fn color_ranks(all: &[Acc], counting: bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..all.len()).filter(|&i| all[i].rows > 0).collect();
    let key = |i: usize| all[i].value(counting, Agg::Sum).unwrap_or(0.0);
    order.sort_by(|&a, &b| key(b).total_cmp(&key(a)).then(a.cmp(&b)));
    let mut rank = vec![0; all.len()];
    for (slot, i) in order.into_iter().enumerate() {
        rank[i] = slot;
    }
    rank
}

/// The column sheet-dash works out when a sheet lists scores side by side.
pub(crate) const OVERALL: [&str; 2] = ["Overall average", "المتوسط العام"];

fn prefixed(agg: Agg, name: &str, lang: Lang) -> String {
    let word = if agg == Agg::Sum { lang.pick("Total", "إجمالي") } else { lang.pick("Average", "متوسط") };
    if already_says(name, agg) {
        name.to_string()
    } else {
        format!("{word} {}", isolate(name))
    }
}

/// "Amount" or "Average Price", or the rows themselves.
fn what(data: &Dataset, measure: Option<usize>, agg: Agg, lang: Lang) -> String {
    let Some(c) = measure.and_then(|m| data.columns.get(m)) else { return lang.pick("Rows", "عدد الصفوف").into() };
    if agg == Agg::Average && !OVERALL.contains(&c.name.as_str()) && !already_says(&c.name, agg) {
        prefixed(agg, &c.name, lang)
    } else {
        isolate(&c.name)
    }
}

/// The user's title, or one written from what the chart shows.
fn title(data: &Dataset, c: &Chart, lang: Lang) -> String {
    if !c.title.is_empty() {
        return c.title.clone();
    }
    let name = |i: Option<usize>| i.and_then(|i| data.columns.get(i)).map(|c| isolate(&c.name)).unwrap_or_else(|| lang.pick("Rows", "الصفوف").to_string());
    let what = what(data, c.y, c.agg, lang);
    match c.kind {
        ChartKind::Trend => format!("{what} {}", lang.pick("over time", "عبر الزمن")),
        ChartKind::Bars | ChartKind::Donut => format!("{what} {} {}", lang.pick("by", "حسب"), name(c.x)),
        ChartKind::Stacked => match lang {
            Lang::En => format!("{what} over time by {}", name(c.split)),
            Lang::Ar => format!("{what} عبر الزمن حسب {}", name(c.split)),
        },
        ChartKind::Weekday => format!("{what} {}", lang.pick("by weekday", "حسب أيام الأسبوع")),
        ChartKind::Histogram => match lang {
            Lang::En => format!("How {} is spread", name(c.y)),
            Lang::Ar => format!("توزيع {}", name(c.y)),
        },
        ChartKind::Scatter => format!("{} {} {}", name(c.y), lang.pick("against", "مقابل"), name(c.x)),
        ChartKind::Compare => {
            let columns: Vec<&Column> = c.cols.iter().filter_map(|&i| data.columns.get(i)).collect();
            let subjects = c.agg == Agg::Average && columns.iter().all(|c| c.nums().iter().all(|v| !(*v > 100.0)));
            match (c.agg, subjects) {
                (_, true) => lang.pick("Average by subject", "المتوسط حسب المادة"),
                (Agg::Average, _) => lang.pick("Average by column", "المتوسط حسب العمود"),
                (Agg::Sum, _) => lang.pick("Total by column", "الإجمالي حسب العمود"),
            }
            .into()
        }
    }
}

/// A category word as shown: the empty ones are named in the chosen language.
fn shown(word: &str, lang: Lang) -> String {
    if word == BLANK {
        lang.pick(BLANK, "(فارغ)").into()
    } else {
        word.into()
    }
}

fn kpi(data: &Dataset, spec: &Spec, mask: &Mask, k: &Kpi) -> Option<KpiView> {
    let lang = spec.lang;
    let (label, col, counting, agg, unit) = match *k {
        Kpi::Measure { col } => {
            let c = data.columns.get(col)?;
            (prefixed(c.agg, &c.name, lang), Some(col), false, c.agg, c.unit())
        }
        Kpi::Rows => (lang.pick("Rows", "الصفوف").to_string(), None, true, Agg::Sum, Unit::default()),
        Kpi::PerRow { col } => {
            let c = data.columns.get(col)?;
            let average = prefixed(Agg::Average, &c.name, lang);
            (format!("{average} {}", lang.pick("per row", "لكل صف")), Some(col), false, Agg::Average, c.unit())
        }
        Kpi::Distinct { col } => {
            let c = data.columns.get(col)?;
            let (words, codes) = c.cats();
            let mut seen = vec![false; words.len()];
            for row in mask.rows(0) {
                seen[codes[row] as usize] = true;
            }
            // The blank word is empty once an export has dropped an ID column's text.
            let n = seen.iter().zip(words).filter(|(s, w)| **s && w.as_str() != BLANK).count();
            let label = match lang {
                Lang::En => format!("Unique {}", isolate(&c.name)),
                Lang::Ar => format!("عدد القيم المختلفة في {}", isolate(&c.name)),
            };
            return Some(KpiView { label, value: Some(n as f64), unit: Unit::default(), spark: Vec::new() });
        }
    };
    let y = measure(data, col);
    let all = total(y, mask.rows(0));
    let mut spark = Vec::new();
    if let (Some(date), Some(step)) = (spec.date, spec.step) {
        let days = data.columns[date].dates();
        if let Some((first, last)) = span(mask.rows(0).map(|r| days[r])) {
            spark = by_period(days, step, first, last, y, mask.rows(0)).iter().map(|a| a.value(counting, agg)).collect();
        }
    }
    if spark.len() < 3 || matches!(k, Kpi::PerRow { .. }) {
        spark.clear();
    }
    let value = if all.rows == 0 { None } else { all.value(counting, agg) };
    Some(KpiView { label, value, unit, spark })
}

fn chart(data: &Dataset, spec: &Spec, filters: &Filters, mask: &Mask, c: &Chart) -> ChartView {
    let lang = spec.lang;
    let counting = c.y.is_none();
    let y = measure(data, c.y);
    let y_column = c.y.and_then(|i| data.columns.get(i));
    let mut view = ChartView {
        kind: c.kind,
        title: title(data, c, lang),
        unit: y_column.map(|c| c.unit()).unwrap_or_default(),
        col: None,
        split_col: None,
        items: Vec::new(),
        series: Vec::new(),
        points: Vec::new(),
        x_name: c.x.and_then(|i| data.columns.get(i)).map(|c| c.name.clone()).unwrap_or_default(),
        y_name: y_column.map(|c| c.name.clone()).unwrap_or_else(|| lang.pick("Rows", "الصفوف").into()),
        x_unit: Unit::default(),
        note: String::new(),
        color: c.color,
        labels: c.labels,
        wide: c.wide,
        style: Style::Columns,
        styles: Vec::new(),
    };
    let selected_codes = |col: usize| filters.cats.iter().find(|f| f.col == col && !f.codes.is_empty()).map(|f| f.codes.as_slice());
    let series = |values: Vec<Option<f64>>, name: &str| Series { name: name.to_string(), values, color: 0, code: None, dimmed: false };

    match c.kind {
        ChartKind::Trend | ChartKind::Stacked => {
            let (Some(x), Some(step)) = (c.x, spec.step) else { return dress(data, c, view) };
            let days = data.columns[x].dates();
            let Some((first, last)) = span(days.iter().copied()) else { return dress(data, c, view) };
            let ignore = mask.of(&[Some(x), c.split]);
            let base = dates::period(first, step);
            let periods = (dates::period(last, step) - base + 1).clamp(0, 5000);
            view.col = Some(x);
            for p in base..base + periods {
                let range = [dates::start(p, step), dates::start(p + 1, step) - 1];
                let selected = spec.date == Some(x) && filters.dates.is_some_and(|[a, b]| range[0] <= b && range[1] >= a);
                view.items.push(Item { label: dates::label(p, step, lang), range: Some(range), selected, ..Item::default() });
            }
            if c.kind == ChartKind::Trend {
                let totals = by_period(days, step, first, last, y, mask.rows(ignore));
                view.series.push(series(totals.iter().map(|a| a.value(counting, c.agg)).collect(), &view.y_name));
            } else {
                let Some(split) = c.split else { return dress(data, c, view) };
                let (words, codes) = data.columns[split].cats();
                view.split_col = Some(split);
                let all = by_code(words.len(), codes, y, 0..data.rows);
                let ranks = color_ranks(&all, counting);
                let mut order: Vec<usize> = (0..words.len()).filter(|&i| all[i].rows > 0).collect();
                order.sort_by_key(|&i| ranks[i]);
                let picked = selected_codes(split);
                for code in order {
                    let rows = mask.rows(ignore).filter(|&r| codes[r] as usize == code);
                    let values = by_period(days, step, first, last, y, rows).iter().map(|a| a.value(counting, c.agg)).collect();
                    let dimmed = picked.is_some_and(|p| !p.contains(&(code as u32)));
                    view.series.push(Series { name: shown(&words[code], lang), values, color: ranks[code], code: Some(code as u32), dimmed });
                }
            }
        }
        ChartKind::Bars | ChartKind::Donut => {
            let Some(x) = c.x else { return dress(data, c, view) };
            let (words, codes) = data.columns[x].cats();
            view.col = Some(x);
            let totals = by_code(words.len(), codes, y, mask.rows(mask.of(&[Some(x)])));
            let ranks = color_ranks(&by_code(words.len(), codes, y, 0..data.rows), counting);
            let picked = selected_codes(x);
            let is_picked = |i: usize| picked.is_some_and(|p| p.contains(&(i as u32)));
            let key = |i: usize| totals[i].value(counting, c.agg).unwrap_or(f64::NEG_INFINITY);
            let mut order: Vec<usize> = (0..words.len()).filter(|&i| totals[i].rows > 0 || is_picked(i)).collect();
            order.sort_by(|&a, &b| key(b).total_cmp(&key(a)).then(a.cmp(&b)));
            let mut rest = Vec::new();
            let round = matches!(c.style, Some(Style::Pie | Style::Donut)) || (c.kind == ChartKind::Donut && c.style.is_none());
            let most = c.limit.map_or(TOP, |n| n.clamp(2, 30));
            let most = if round { most.min(SLICES) } else { most };
            // One leftover is shown as itself unless the user set the number.
            let spare = usize::from(c.limit.is_none());
            if (c.kind == ChartKind::Bars || c.limit.is_some() || round) && order.len() > most + spare {
                // A chosen category stays on the chart even when it is a small one.
                let mut top: Vec<usize> = order.iter().copied().filter(|&i| is_picked(i)).take(most).collect();
                for &i in &order {
                    if top.len() < most && !top.contains(&i) {
                        top.push(i);
                    }
                }
                rest = order.iter().copied().filter(|i| !top.contains(i)).collect();
                order.retain(|i| top.contains(i));
            }
            // Which are kept goes by size; how they are lined up is the user's choice.
            match c.sort {
                Sort::Largest => {}
                Sort::Smallest => order.reverse(),
                Sort::Name => order.sort_by(|&a, &b| words[a].to_lowercase().cmp(&words[b].to_lowercase())),
            }
            let mut values = Vec::new();
            for &i in &order {
                values.push(totals[i].value(counting, c.agg));
                view.items.push(Item { label: shown(&words[i], lang), codes: vec![i as u32], selected: is_picked(i), color: ranks[i], ..Item::default() });
            }
            if !rest.is_empty() {
                let mut inside = vec![false; words.len()];
                rest.iter().for_each(|&i| inside[i] = true);
                let other = total(y, mask.rows(mask.of(&[Some(x)])).filter(|&r| inside[codes[r] as usize]));
                values.push(other.value(counting, c.agg));
                view.items.push(Item {
                    label: format!("{} ({})", lang.pick("Other", "أخرى"), rest.len()),
                    selected: rest.iter().all(|&i| is_picked(i)),
                    codes: rest.iter().map(|&i| i as u32).collect(),
                    color: TOP,
                    ..Item::default()
                });
            }
            if custom::additive(data, c.y, c.agg) {
                let whole: f64 = values.iter().flatten().sum();
                for (item, value) in view.items.iter_mut().zip(&values) {
                    item.share = value.filter(|_| whole > 0.0).map(|v| v / whole);
                }
            }
            view.series.push(series(values, &view.y_name));
        }
        ChartKind::Weekday => {
            let Some(x) = c.x else { return dress(data, c, view) };
            let days = data.columns[x].dates();
            let mut totals = [Acc::default(); 7];
            let mut tally = Tally::new(y);
            for row in mask.rows(0) {
                if days[row] != NO_DATE {
                    let day = dates::weekday(days[row]);
                    tally.add(&mut totals[day], day, row);
                }
            }
            // Arabic sheets start the week on Saturday.
            let first = if spec.saturday { 5 } else { 0 };
            let order: Vec<usize> = (0..7).map(|i| (first + i) % 7).collect();
            view.items = order.iter().map(|&d| Item { label: dates::weekday_name(d, lang).into(), ..Item::default() }).collect();
            view.series.push(series(order.iter().map(|&d| totals[d].value(counting, c.agg)).collect(), &view.y_name));
        }
        ChartKind::Histogram => {
            let Some(Numbers { nums: values, owner }) = y else { return dress(data, c, view) };
            let mut seen = HashSet::new();
            let Some(bins) = Bins::of(values) else { return dress(data, c, view) };
            let mut counts = vec![0usize; bins.count];
            for row in mask.rows(0) {
                if values[row].is_finite() && owner.get(row).is_none_or(|&o| o == NO_OWNER || seen.insert(o)) {
                    counts[bins.index(values[row])] += 1;
                }
            }
            let unit = view.unit.clone();
            view.items = (0..bins.count).map(|i| Item { label: bins.label(i), ..Item::default() }).collect();
            if !unit.currency.is_empty() {
                view.note = format!("{} {}", lang.pick("Values in", "القيم بعملة"), ltr(&unit.currency));
            } else if unit.percent {
                view.note = lang.pick("Values in %", "القيم نسب مئوية").into();
            }
            view.x_name = view.y_name.clone();
            view.x_unit = unit;
            view.unit = Unit::default();
            view.y_name = if owner.is_empty() { lang.pick("Rows", "الصفوف") } else { lang.pick("Count", "العدد") }.into();
            view.series.push(series(counts.into_iter().map(|n| Some(n as f64)).collect(), &view.y_name));
        }
        ChartKind::Scatter => {
            let (Some(x), Some(xs), Some(ys)) = (c.x, measure(data, c.x).map(|x| x.nums), y.map(|y| y.nums)) else { return dress(data, c, view) };
            view.x_unit = data.columns[x].unit();
            let both: Vec<usize> = mask.rows(0).filter(|&r| xs[r].is_finite() && ys[r].is_finite()).collect();
            let stride = both.len().div_ceil(POINTS).max(1);
            view.points = both.iter().step_by(stride).map(|&r| [xs[r], ys[r]]).collect();
            if stride > 1 {
                let (drawn, all) = (view.points.len(), both.len());
                view.note = match lang {
                    Lang::En => format!("{drawn} of {all} rows drawn"),
                    Lang::Ar => format!("رُسم {} من أصل {} من الصفوف", ltr(drawn), ltr(all)),
                };
            }
        }
        ChartKind::Compare => {
            let mut values = Vec::new();
            for &i in &c.cols {
                let Some(column) = data.columns.get(i) else { continue };
                let acc = total(Some(Numbers::of(column)), mask.rows(0));
                values.push(acc.value(false, c.agg));
                view.items.push(Item { label: column.name.clone(), ..Item::default() });
                view.unit = column.unit();
            }
            view.y_name = if c.agg == Agg::Sum { lang.pick("Total", "الإجمالي") } else { lang.pick("Average", "المتوسط") }.into();
            view.series.push(series(values, &view.y_name));
        }
    }
    dress(data, c, view)
}

/// The way the chart is drawn, chosen from the ways that suit what it shows.
fn dress(data: &Dataset, c: &Chart, mut view: ChartView) -> ChartView {
    view.styles = custom::styles(data, c);
    view.style = c.style.filter(|s| view.styles.contains(s)).unwrap_or(view.styles[0]);
    view
}

/// Histogram bins with round edges, fixed by the whole column so filtering keeps the axis still.
struct Bins {
    start: f64,
    width: f64,
    count: usize,
    whole: bool,
}

impl Bins {
    fn of(values: &[f64]) -> Option<Bins> {
        let (mut min, mut max, mut whole) = (f64::INFINITY, f64::NEG_INFINITY, true);
        for &v in values.iter().filter(|v| v.is_finite()) {
            min = min.min(v);
            max = max.max(v);
            whole &= v.fract() == 0.0;
        }
        if !(max > min) {
            return None;
        }
        if whole && max - min < 20.0 {
            return Some(Bins { start: min, width: 1.0, count: (max - min) as usize + 1, whole: true });
        }
        let raw = (max - min) / 12.0;
        let magnitude = 10f64.powf(raw.log10().floor());
        let width = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|m| m * magnitude).find(|&w| w >= raw)?;
        let start = (min / width).floor() * width;
        let count = (((max - start) / width).floor() as usize + 1).min(40);
        Some(Bins { start, width, count, whole: false })
    }

    fn index(&self, v: f64) -> usize {
        (((v - self.start) / self.width).floor().max(0.0) as usize).min(self.count - 1)
    }

    fn label(&self, i: usize) -> String {
        let low = self.start + self.width * i as f64;
        if self.whole {
            return crate::fmt::compact(low);
        }
        format!("{}–{}", crate::fmt::compact(low), crate::fmt::compact(low + self.width))
    }
}

pub fn query(data: &Dataset, spec: &Spec, filters: &Filters) -> View {
    let mask = Mask::new(data, spec, filters);
    let filter_views = spec
        .filters
        .iter()
        .filter_map(|&col| {
            let column = data.columns.get(col)?;
            let (words, codes) = column.cats();
            let passing = by_code(words.len(), codes, None, mask.rows(mask.of(&[Some(col)])));
            let all = by_code(words.len(), codes, None, 0..data.rows);
            let picked = filters.cats.iter().find(|f| f.col == col);
            let mut order: Vec<usize> = (0..words.len()).filter(|&i| all[i].rows > 0).collect();
            order.sort_by(|&a, &b| all[b].rows.cmp(&all[a].rows).then_with(|| words[a].cmp(&words[b])));
            let options = order
                .into_iter()
                .map(|i| FilterOption {
                    code: i as u32,
                    label: shown(&words[i], spec.lang),
                    count: passing[i].rows,
                    selected: picked.is_some_and(|f| f.codes.contains(&(i as u32))),
                })
                .collect();
            Some(FilterView { col, name: column.name.clone(), options })
        })
        .collect();
    let date = spec.date.and_then(|col| {
        let column = data.columns.get(col)?;
        let (min, max) = span(column.dates().iter().copied())?;
        Some(DateView { name: column.name.clone(), min, max })
    });
    View {
        rows: mask.rows(0).count(),
        total: data.rows,
        kpis: spec.kpis.iter().filter_map(|k| kpi(data, spec, &mask, k)).collect(),
        charts: spec.charts.iter().map(|c| chart(data, spec, filters, &mask, c)).collect(),
        insights: insights(data, spec, &mask),
        filters: filter_views,
        date,
    }
}
