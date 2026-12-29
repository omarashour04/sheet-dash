//! The compact data, the dashboard's plan (`Spec`) and what one query returns (`View`).

use crate::lang::Lang;
use serde::{Deserialize, Serialize};

/// Shown for empty category cells. Counts in charts, never in insights.
pub const BLANK: &str = "(blank)";
/// A row that belongs to nothing in `Column::owner`.
pub const NO_OWNER: u32 = u32::MAX;
/// A missing date.
pub const NO_DATE: i32 = i32::MIN;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Date,
    Money,
    Number,
    Percent,
    Category,
    Place,
    Id,
    Text,
}

impl Kind {
    pub fn is_measure(self) -> bool {
        matches!(self, Kind::Money | Kind::Number | Kind::Percent)
    }
    pub fn is_group(self) -> bool {
        matches!(self, Kind::Category | Kind::Place)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Agg {
    #[default]
    Sum,
    Average,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Values {
    /// NaN is a missing value.
    Num(#[serde(with = "nan_as_null")] Vec<f64>),
    /// Days since 1970-01-01, `NO_DATE` when missing.
    Date(Vec<i32>),
    /// A word list plus one code per row.
    Cat { words: Vec<String>, codes: Vec<u32> },
    /// Free text: no chart or filter uses it.
    Text,
}

mod nan_as_null {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[f64], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().map(|x| x.is_finite().then_some(*x)))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f64>, D::Error> {
        Ok(Vec::<Option<f64>>::deserialize(d)?.into_iter().map(|x| x.unwrap_or(f64::NAN)).collect())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    #[serde(default)]
    pub agg: Agg,
    /// Currency of a money column, such as "EGP" or "$". Empty when unknown.
    #[serde(default)]
    pub currency: String,
    /// For a number that belongs to something the rows share, such as a customer's credit limit:
    /// which one each row is about, `NO_OWNER` when none. It counts once for each, not once a row.
    /// Empty for ordinary columns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owner: Vec<u32>,
    pub data: Values,
}

impl Column {
    pub fn unit(&self) -> Unit {
        Unit { percent: self.kind == Kind::Percent, currency: self.currency.clone() }
    }
    pub fn nums(&self) -> &[f64] {
        match &self.data {
            Values::Num(v) => v,
            _ => &[],
        }
    }
    /// The values that count: all of them, or one for each owner.
    pub fn counted(&self) -> impl Iterator<Item = f64> + '_ {
        let mut seen = std::collections::HashSet::new();
        self.nums().iter().enumerate().filter(move |(r, v)| v.is_finite() && self.owner.get(*r).is_none_or(|&o| o == NO_OWNER || seen.insert(o))).map(|(_, v)| *v)
    }
    pub fn dates(&self) -> &[i32] {
        match &self.data {
            Values::Date(v) => v,
            _ => &[],
        }
    }
    pub fn cats(&self) -> (&[String], &[u32]) {
        match &self.data {
            Values::Cat { words, codes } => (words, codes),
            _ => (&[], &[]),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Dataset {
    pub rows: usize,
    pub columns: Vec<Column>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Unit {
    pub percent: bool,
    pub currency: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Trend,
    Bars,
    Donut,
    Stacked,
    Weekday,
    Histogram,
    Scatter,
    Compare,
}

/// How bars and slices are ordered.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Largest,
    Smallest,
    Name,
}

/// The ways a chart can be drawn. Which of them make sense depends on what it shows.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    Columns,
    Bars,
    Line,
    Area,
    Donut,
    Pie,
    Dots,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Chart {
    pub kind: ChartKind,
    /// The user's own title. Empty means one is written from what the chart shows.
    #[serde(default)]
    pub title: String,
    /// The dimension: a date or category column, or the first measure of a scatter.
    pub x: Option<usize>,
    /// The measure. `None` counts rows.
    pub y: Option<usize>,
    pub agg: Agg,
    /// The category that splits a stacked chart.
    pub split: Option<usize>,
    /// The columns a comparison chart puts side by side.
    #[serde(default)]
    pub cols: Vec<usize>,
    /// The order of bars and slices.
    #[serde(default)]
    pub sort: Sort,
    /// The most bars or slices drawn before the rest become "Other".
    #[serde(default)]
    pub limit: Option<usize>,
    /// The palette slot of a one-colour chart.
    #[serde(default)]
    pub color: Option<usize>,
    /// Write the value on each bar, point or slice.
    #[serde(default)]
    pub labels: Option<bool>,
    /// Take a whole row, or half of one. Left out, the dashboard decides.
    #[serde(default)]
    pub wide: Option<bool>,
    /// How it is drawn. Left out, the usual way for its kind.
    #[serde(default)]
    pub style: Option<Style>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kpi {
    /// The sum or average of one column.
    Measure { col: usize },
    /// How many rows pass the filters.
    Rows,
    /// The main total divided by the row count.
    PerRow { col: usize },
    /// How many different values a column holds.
    Distinct { col: usize },
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Spec {
    pub title: String,
    /// The language of every word sheet-dash writes.
    #[serde(default)]
    pub lang: Lang,
    /// Lay the dashboard out right to left.
    pub rtl: bool,
    /// Weeks start on Saturday.
    #[serde(default)]
    pub saturday: bool,
    /// The main date column.
    pub date: Option<usize>,
    /// The step the trend and sparklines use.
    pub step: Option<Step>,
    /// The main measure.
    pub measure: Option<usize>,
    /// The main category, for insights.
    pub category: Option<usize>,
    pub kpis: Vec<Kpi>,
    pub charts: Vec<Chart>,
    /// Category columns in the filter row. The date filter comes from `date`.
    pub filters: Vec<usize>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Filters {
    /// Inclusive range on the main date column.
    #[serde(default)]
    pub dates: Option<[i32; 2]>,
    #[serde(default)]
    pub cats: Vec<CatFilter>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CatFilter {
    pub col: usize,
    pub codes: Vec<u32>,
}

#[derive(Serialize, Clone, Debug)]
pub struct KpiView {
    pub label: String,
    pub value: Option<f64>,
    pub unit: Unit,
    pub spark: Vec<Option<f64>>,
}

/// One bar, slice or period: its label and what clicking it filters.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Item {
    pub label: String,
    /// Category codes this item stands for.
    pub codes: Vec<u32>,
    /// Date range this item stands for.
    pub range: Option<[i32; 2]>,
    pub selected: bool,
    /// Palette slot, stable across filtering.
    pub color: usize,
    /// A donut slice's part of the whole, from 0 to 1.
    pub share: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Series {
    pub name: String,
    pub values: Vec<Option<f64>>,
    pub color: usize,
    /// The split category's code, for stacked charts.
    pub code: Option<u32>,
    /// Another series is the chosen one.
    pub dimmed: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct ChartView {
    pub kind: ChartKind,
    pub title: String,
    pub unit: Unit,
    /// The column a click filters on.
    pub col: Option<usize>,
    /// The column a click on a stacked segment filters on.
    pub split_col: Option<usize>,
    pub items: Vec<Item>,
    pub series: Vec<Series>,
    /// Scatter points.
    pub points: Vec<[f64; 2]>,
    pub x_name: String,
    pub y_name: String,
    pub x_unit: Unit,
    /// Something the reader should know, such as that only a sample is drawn.
    pub note: String,
    /// The look the user chose for this chart.
    pub color: Option<usize>,
    pub labels: Option<bool>,
    pub wide: Option<bool>,
    /// How to draw it, and the other ways it could be drawn.
    pub style: Style,
    pub styles: Vec<Style>,
}

#[derive(Serialize, Clone, Debug)]
pub struct FilterOption {
    pub code: u32,
    pub label: String,
    pub count: usize,
    pub selected: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct FilterView {
    pub col: usize,
    pub name: String,
    pub options: Vec<FilterOption>,
}

#[derive(Serialize, Clone, Debug)]
pub struct DateView {
    pub name: String,
    pub min: i32,
    pub max: i32,
}

#[derive(Serialize, Clone, Debug)]
pub struct View {
    pub rows: usize,
    pub total: usize,
    pub kpis: Vec<KpiView>,
    pub charts: Vec<ChartView>,
    pub insights: Vec<String>,
    pub filters: Vec<FilterView>,
    pub date: Option<DateView>,
}
