//! Three to five plain sentences, each one calculated from the rows that pass the filters.

use crate::dates::{self, step_word};
use crate::fmt::{already_says, isolate, number, value};
use crate::model::*;
use crate::query::{by_code, by_period, measure, span, Acc, Mask};

/// What the sentences are about: the main measure, or the rows themselves.
struct Subject<'a> {
    y: Option<&'a [f64]>,
    agg: Agg,
    unit: Unit,
    name: String,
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
            count(v as usize, "row")
        } else {
            value(v, &self.unit)
        }
    }
    /// "average Math", or just the name when it already says average.
    fn averaged(&self) -> String {
        if already_says(&self.name, Agg::Average) {
            self.name.clone()
        } else {
            format!("average {}", self.name)
        }
    }
    /// "Amount", "Average Price" or "The number of rows".
    fn title(&self) -> String {
        match (self.counting(), self.agg) {
            (true, _) => "The number of rows".into(),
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

fn count(n: usize, word: &str) -> String {
    let n_text = number(n as f64);
    format!("{n_text} {word}{}", if n == 1 { "" } else { "s" })
}

fn percent(share: f64) -> String {
    let p = share * 100.0;
    if p >= 10.0 {
        format!("{p:.0}%")
    } else {
        format!("{}%", number((p * 10.0).round() / 10.0))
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
    let word = step_word(step);
    let when = |i: usize| {
        let label = dates::label(base + i as i32, step);
        if step == Step::Week {
            format!("the week of {label}")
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
        format!(
            "{} {} {} from {} to {}, the biggest change from one {word} to the next.",
            s.title(),
            if c > 0.0 { "rose" } else { "fell" },
            percent(c.abs()),
            when(i - 1),
            when(i),
        )
    });

    let present: Vec<(usize, f64)> = points.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect();
    let best = present
        .iter()
        .copied()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|_| present.len() >= 3)
        .map(|(i, v)| {
            let label = dates::label(base + i as i32, step);
            let when = if step == Step::Week { format!("the one starting {label}") } else { label };
            match (s.counting(), s.agg) {
                (true, _) => format!("The busiest {word} was {when}, with {}.", s.show(v)),
                (false, Agg::Sum) => format!("The best {word} for {} was {when}: {}.", s.name, s.show(v)),
                (false, Agg::Average) => format!("The highest {word} for {} was {when}: {}.", s.title().to_lowercase(), s.show(v)),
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
        let mut all = Acc::default();
        totals.iter().for_each(|&t| all.merge(t));
        let text = s.of(&all).map(|overall| {
            format!("{top_name} has the highest {} by {name}: {}, against {} overall.", s.averaged(), s.show(best), s.show(overall))
        });
        return (text, None);
    }
    // A share of a total that has negative parts would mislead.
    let whole: f64 = totals.iter().filter_map(|t| s.of(t)).sum();
    if totals.iter().filter_map(|t| s.of(t)).any(|v| v < 0.0) || whole <= 0.0 {
        return (None, None);
    }
    let tied = groups[1].1 == best;
    let leader = (!tied).then(|| {
        if s.counting() {
            format!("{top_name} appears most in {name}: {} ({} of all).", s.show(best), percent(best / whole))
        } else {
            format!("{top_name} leads {name} with {} of {}: {}.", percent(best / whole), s.name, s.show(best))
        }
    });
    let three = (groups.len() > 4).then(|| {
        let sum: f64 = groups.iter().take(3).map(|g| g.1).sum();
        let what = if s.counting() { "rows".to_string() } else { s.name.clone() };
        format!("The 3 biggest of {} in {name} hold {} of {what}.", groups.len(), percent(sum / whole))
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
    let y = s.y?;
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
    let verb = |n: usize| if n == 1 { "has an" } else { "have" };
    if above > 0 {
        Some(format!(
            "{} {} unusually high {}, above {}. The largest is {}.",
            count(above, "row"),
            verb(above),
            s.name,
            s.show(high),
            s.show(v[v.len() - 1])
        ))
    } else if below > 0 {
        Some(format!(
            "{} {} unusually low {}, below {}. The smallest is {}.",
            count(below, "row"),
            verb(below),
            s.name,
            s.show(low),
            s.show(v[0])
        ))
    } else {
        None
    }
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
    let (xs, ys) = (measure(data, Some(a))?, measure(data, Some(b))?);
    let (r, n) = correlation(mask.rows(0).map(|i| (xs[i], ys[i])))?;
    if n < 10 || r.abs() < 0.5 {
        return None;
    }
    let (a, b) = (isolate(&data.columns[a].name), isolate(&data.columns[b].name));
    Some(if r > 0.0 {
        format!("{a} and {b} rise together (correlation {r:.2}).")
    } else {
        format!("{b} tends to fall as {a} rises (correlation {r:.2}).")
    })
}

/// The best and worst of the columns a comparison chart puts side by side.
fn compared(data: &Dataset, spec: &Spec, mask: &Mask) -> Option<String> {
    let chart = spec.charts.iter().find(|c| c.kind == ChartKind::Compare)?;
    let mut scores: Vec<(usize, f64)> = chart
        .cols
        .iter()
        .filter_map(|&i| {
            let mut acc = Acc::default();
            mask.rows(0).for_each(|r| acc.add(Some(data.columns[i].nums()), r));
            (acc.n > 0).then(|| acc.value(false, chart.agg)).flatten().map(|v| (i, v))
        })
        .collect();
    if scores.len() < 2 {
        return None;
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    let show = |(i, v): (usize, f64)| format!("{} at {}", isolate(&data.columns[i].name), value(v, &data.columns[i].unit()));
    let kind = if chart.agg == Agg::Sum { "total" } else { "average" };
    Some(format!("The highest {kind} is {}, and the lowest is {}.", show(scores[0]), show(scores[scores.len() - 1])))
}

pub(crate) fn insights(data: &Dataset, spec: &Spec, mask: &Mask) -> Vec<String> {
    let rows = mask.rows(0).count();
    if rows == 0 {
        return vec!["No rows match these filters.".into()];
    }
    let column = spec.measure.map(|m| &data.columns[m]);
    let s = Subject {
        y: measure(data, spec.measure),
        agg: column.map(|c| c.agg).unwrap_or_default(),
        unit: column.map(|c| c.unit()).unwrap_or_default(),
        name: column.map(|c| isolate(&c.name)).unwrap_or_else(|| "rows".into()),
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
        if let Some(y) = s.y {
            let values: Vec<f64> = mask.rows(0).map(|r| y[r]).filter(|v| v.is_finite()).collect();
            if !values.is_empty() {
                let mean = values.iter().sum::<f64>() / values.len() as f64;
                let what = if already_says(&s.name, Agg::Average) { s.name.clone() } else { format!("average {}", s.name) };
                out.push(format!("The {what} per row is {}, across {}.", s.show(mean), count(values.len(), "row")));
            }
            let (min, max) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
            if max > min {
                out.push(format!("{} runs from {} to {}.", s.name, s.show(min), s.show(max)));
            }
        }
    }
    if out.len() < 3 {
        if let Some((col, days)) = spec.date.map(|d| (&data.columns[d], data.columns[d].dates())) {
            if let Some((a, b)) = span(mask.rows(0).map(|r| days[r])) {
                out.push(format!("{} runs from {} to {}.", isolate(&col.name), dates::label(a, Step::Day), dates::label(b, Step::Day)));
            }
        }
    }
    if out.len() < 3 {
        out.push(format!("The dashboard covers {}.", count(rows, "row")));
    }
    out
}
