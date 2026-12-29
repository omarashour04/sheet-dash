//! What a chart may be changed into. Every choice offered here keeps the rules: an ID or a year is
//! never a number to add up, percentages are only averaged, and only groups split a chart.

use crate::model::*;
use serde::Serialize;

/// The most series a stacked chart can colour apart.
const SPLITS: usize = 5;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MeasureChoice {
    pub col: usize,
    pub name: String,
    /// How it is added up unless the chart says otherwise.
    pub agg: Agg,
    /// False for percentages.
    pub can_sum: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct GroupChoice {
    pub col: usize,
    pub name: String,
    /// Few enough values to split a stacked chart by.
    pub splits: bool,
}

/// The columns a chart can be built from.
#[derive(Serialize, Clone, Debug)]
pub struct Menu {
    pub measures: Vec<MeasureChoice>,
    pub groups: Vec<GroupChoice>,
    /// The date column charts over time use.
    pub date: Option<usize>,
}

fn distinct(column: &Column) -> usize {
    column.cats().0.iter().filter(|w| *w != BLANK).count()
}

pub fn menu(data: &Dataset, spec: &Spec) -> Menu {
    let measures = data
        .columns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind.is_measure())
        .map(|(col, c)| MeasureChoice { col, name: c.name.clone(), agg: c.agg, can_sum: c.kind != Kind::Percent })
        .collect();
    let groups = data
        .columns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind.is_group() && distinct(c) > 1)
        .map(|(col, c)| GroupChoice { col, name: c.name.clone(), splits: distinct(c) <= SPLITS })
        .collect();
    Menu { measures, groups, date: spec.date.filter(|_| spec.step.is_some()) }
}

/// Whether the values can be shown as parts of a whole: counts, or sums with nothing negative and
/// nothing shared, as one customer can be in several parts.
pub(crate) fn additive(data: &Dataset, y: Option<usize>, agg: Agg) -> bool {
    y.and_then(|y| data.columns.get(y)).is_none_or(|c| agg == Agg::Sum && c.owner.is_empty() && c.nums().iter().all(|v| !(*v < 0.0)))
}

/// The ways a chart can be drawn, the usual one first.
pub(crate) fn styles(data: &Dataset, c: &Chart) -> Vec<Style> {
    use Style::*;
    let parts = additive(data, c.y, c.agg);
    match c.kind {
        ChartKind::Trend => vec![Area, Line, Columns],
        ChartKind::Weekday => vec![Columns, Line, Bars],
        ChartKind::Histogram => vec![Columns, Line],
        ChartKind::Scatter => vec![Dots],
        ChartKind::Compare => vec![Columns, Bars],
        ChartKind::Stacked if parts => vec![Columns, Area, Line],
        // Averages stacked on each other would mean nothing.
        ChartKind::Stacked => vec![Line],
        ChartKind::Bars | ChartKind::Donut => {
            let mut out = if c.kind == ChartKind::Donut { vec![Donut, Pie, Bars, Columns] } else { vec![Bars, Columns, Donut, Pie] };
            // A round chart needs parts of a whole. Its slices are kept few by the query.
            if !parts {
                out.retain(|s| !matches!(s, Donut | Pie));
            }
            out
        }
    }
}

/// The chart with its choices made safe, or why it can't be drawn from these columns.
pub fn check(data: &Dataset, spec: &Spec, chart: &Chart) -> Result<Chart, &'static str> {
    const NO: &str = "That chart can't be made from those columns.";
    let mut c = chart.clone();
    let column = |i: Option<usize>| i.and_then(|i| data.columns.get(i));
    let measure = |i: Option<usize>| column(i).is_some_and(|c| c.kind.is_measure());
    let group = |i: Option<usize>| column(i).is_some_and(|c| c.kind.is_group());
    if c.y.is_some() && !measure(c.y) {
        return Err(NO);
    }
    if column(c.y).is_some_and(|c| c.kind == Kind::Percent) {
        c.agg = Agg::Average;
    }
    match c.kind {
        ChartKind::Trend | ChartKind::Weekday | ChartKind::Stacked => {
            if spec.step.is_none() || spec.date.is_none() {
                return Err(NO);
            }
            c.x = spec.date;
        }
        ChartKind::Bars | ChartKind::Donut => {
            if !group(c.x) {
                return Err(NO);
            }
        }
        ChartKind::Histogram => {
            c.x = None;
            if c.y.is_none() {
                return Err(NO);
            }
        }
        ChartKind::Scatter => {
            if !measure(c.x) || c.y.is_none() || c.x == c.y {
                return Err(NO);
            }
        }
        ChartKind::Compare => {
            if c.cols.len() < 2 || !c.cols.iter().all(|&i| measure(Some(i))) {
                return Err(NO);
            }
            let unit = data.columns[c.cols[0]].unit();
            if c.cols.iter().any(|&i| data.columns[i].unit() != unit) {
                return Err(NO);
            }
        }
    }
    if c.kind == ChartKind::Stacked {
        if !group(c.split) || column(c.split).is_some_and(|c| distinct(c) > SPLITS) {
            return Err(NO);
        }
    } else {
        c.split = None;
    }
    // A round chart of averages is turned into bars rather than refused.
    if c.kind == ChartKind::Donut && !additive(data, c.y, c.agg) {
        c.kind = ChartKind::Bars;
    }
    c.title = c.title.trim().chars().take(120).collect();
    c.limit = c.limit.map(|n| n.clamp(2, 30));
    c.color = c.color.filter(|&n| n < 5);
    c.style = c.style.filter(|s| styles(data, &c).contains(s));
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> (Dataset, Spec) {
        let num = |name: &str, kind, agg| Column { name: name.into(), kind, agg, currency: String::new(), owner: Vec::new(), data: Values::Num(vec![1.0, 2.0, 3.0]) };
        let cat = Column { name: "City".into(), kind: Kind::Place, agg: Agg::Sum, currency: String::new(), owner: Vec::new(), data: Values::Cat { words: vec!["a".into(), "b".into()], codes: vec![0, 1, 0] } };
        let id = num("Order ID", Kind::Id, Agg::Sum);
        let columns = vec![num("Sales", Kind::Money, Agg::Sum), num("Rate", Kind::Percent, Agg::Average), cat, id];
        (Dataset { rows: 3, columns }, Spec::default())
    }

    fn chart(kind: ChartKind, x: Option<usize>, y: Option<usize>) -> Chart {
        Chart { kind, title: String::new(), x, y, agg: Agg::Sum, split: None, cols: Vec::new(), sort: Sort::Largest, limit: None, color: None, labels: None, wide: None, style: None }
    }

    #[test]
    fn choices_keep_the_rules() {
        let (data, spec) = data();
        assert_eq!(menu(&data, &spec).measures.len(), 2, "an ID is not a measure");
        assert!(check(&data, &spec, &chart(ChartKind::Bars, Some(2), Some(3))).is_err(), "IDs are never summed");
        assert!(check(&data, &spec, &chart(ChartKind::Trend, None, Some(0))).is_err(), "no date column");
        let rate = check(&data, &spec, &chart(ChartKind::Donut, Some(2), Some(1))).unwrap();
        assert_eq!((rate.agg, rate.kind), (Agg::Average, ChartKind::Bars), "percentages are averaged, so no donut");
        assert!(!styles(&data, &rate).contains(&Style::Pie));
        assert!(styles(&data, &chart(ChartKind::Donut, Some(2), Some(0))).contains(&Style::Bars), "a donut can become bars");
    }
}
