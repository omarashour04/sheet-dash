//! Finds the table on a sheet: its header row, its data rows, and the rows to leave out.

use crate::parse;
use crate::read::{Cell, Sheet};
use std::collections::{HashMap, HashSet};

pub(crate) struct Table {
    pub names: Vec<String>,
    /// Sheet column of each name.
    pub cols: Vec<usize>,
    /// Sheet rows holding data.
    pub rows: Vec<usize>,
    /// First and last header row, when there is one.
    pub header: Option<(usize, usize)>,
    pub totals: usize,
    /// How many of the totals have no word such as "Total" and were told by their sums alone.
    pub unnamed_totals: usize,
    /// Headers with nothing under them.
    pub empty: Vec<String>,
    pub notes: usize,
    pub repeated: usize,
}

const TOTAL_WORDS: &[&str] = &["grand total", "sub total", "subtotal", "sub-total", "totals", "total", "sum", "الإجمالي", "الاجمالي", "إجمالي", "اجمالي", "المجموع", "مجموع"];

pub(crate) fn filled(sheet: &Sheet, row: usize) -> usize {
    sheet.rows.get(row).map_or(0, |r| r.iter().filter(|c| !c.is_empty()).count())
}

/// Text that reads as words, not as a number or a date.
pub(crate) fn is_label(cell: &Cell) -> bool {
    match cell {
        Cell::Text(s) => parse::number(s, parse::Decimal::Dot).is_none() && parse::date(s).is_none(),
        // Years head the columns of many summaries.
        Cell::Num(v, _) => v.fract() == 0.0 && (1900.0..=2100.0).contains(v),
        _ => false,
    }
}

pub(crate) fn text_of(cell: &Cell) -> String {
    match cell {
        Cell::Text(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
        Cell::Num(v, _) => v.to_string(),
        Cell::Date(d) => {
            let (y, m, day) = crate::dates::civil(*d);
            if day == 1 {
                format!("{} {y}", crate::dates::MONTHS[m as usize - 1])
            } else {
                format!("{day} {} {y}", crate::dates::MONTHS[m as usize - 1])
            }
        }
        Cell::Bool(b) => b.to_string(),
        Cell::Empty => String::new(),
    }
}

/// How much a row looks like a header, or `None` when it cannot be one.
fn header_score(sheet: &Sheet, rows: &[usize], i: usize, width: usize) -> Option<f64> {
    let row = &sheet.rows[rows[i]];
    let cells: Vec<(usize, &Cell)> = row.iter().enumerate().filter(|(_, c)| !c.is_empty()).collect();
    let n = cells.len();
    if n == 0 || (n < 2 && width >= 2) {
        return None;
    }
    let fill = (n as f64 / width as f64).min(1.0);
    let textual = cells.iter().filter(|(_, c)| is_label(c)).count() as f64 / n as f64;
    if textual < 0.6 || fill < 0.5 {
        return None;
    }
    let distinct: HashSet<String> = cells.iter().map(|(_, c)| text_of(c).to_lowercase()).collect();
    let unique = distinct.len() as f64 / n as f64;
    let short = cells.iter().filter(|(_, c)| text_of(c).chars().count() <= 40).count() as f64 / n as f64;

    let below: Vec<usize> = rows[i + 1..].iter().copied().take(20).filter(|&r| &sheet.rows[r] != row).collect();
    let (mut contrast, mut repeats) = (0usize, 0usize);
    for &(col, cell) in &cells {
        let under: Vec<&Cell> = below.iter().map(|&r| sheet.cell(r, col)).filter(|c| !c.is_empty()).collect();
        let values = under.iter().filter(|c| !is_label(c)).count();
        if is_label(cell) && !under.is_empty() && values * 2 > under.len() {
            contrast += 1;
        }
        if under.contains(&cell) {
            repeats += 1;
        }
    }
    // A "header" whose words turn up again underneath is a data row.
    if contrast == 0 && repeats * 2 > n {
        return None;
    }
    Some(fill * 3.0 + textual * 3.0 + unique + short + contrast as f64 / n as f64 * 2.0 - i as f64 * 0.05)
}

/// A merge across some, not all, of the table's columns, starting on this row.
fn has_group_merge(sheet: &Sheet, row: usize, width: usize) -> bool {
    sheet.merges.iter().any(|m| m.top == row && m.right > m.left && m.right - m.left + 1 < width)
}

/// The group label above a column, for two-row headers such as "Q1" over "Jan".
fn group_label(sheet: &Sheet, row: usize, col: usize) -> String {
    if let Some(m) = sheet.merges.iter().find(|m| m.top <= row && m.bottom >= row && m.left <= col && m.right >= col) {
        return text_of(sheet.cell(m.top, m.left));
    }
    let direct = text_of(sheet.cell(row, col));
    if !direct.is_empty() || sheet.merges.iter().any(|m| m.top == row) {
        return direct;
    }
    // Without merges, a label carries right until the next one.
    (0..col).rev().map(|c| text_of(sheet.cell(row, c))).find(|s| !s.is_empty()).unwrap_or_default()
}

fn find_header(sheet: &Sheet, rows: &[usize]) -> Option<(usize, usize)> {
    let mut counts: Vec<usize> = rows.iter().take(200).map(|&r| filled(sheet, r)).collect();
    counts.sort_unstable();
    let width = counts.get(counts.len() * 3 / 4).copied().unwrap_or(1).max(1);
    let mut best: Option<(f64, usize)> = None;
    for i in 0..rows.len().min(50) {
        if let Some(score) = header_score(sheet, rows, i, width) {
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, i));
            }
        }
    }
    let row = rows[best?.1];

    let duplicated = {
        let names: Vec<String> = sheet.rows[row].iter().filter(|c| !c.is_empty()).map(|c| text_of(c).to_lowercase()).collect();
        names.iter().collect::<HashSet<_>>().len() < names.len()
    };
    let words = |r: usize| sheet.rows.get(r).is_some_and(|cells| cells.iter().any(|c| !c.is_empty()) && cells.iter().all(|c| c.is_empty() || is_label(c)));
    if row > 0 && words(row - 1) && (has_group_merge(sheet, row - 1, width) || (duplicated && filled(sheet, row - 1) >= 2)) {
        return Some((row - 1, row));
    }
    if has_group_merge(sheet, row, width) && words(row + 1) && filled(sheet, row + 1) >= 2 && !words(row + 2) {
        return Some((row, row + 1));
    }
    Some((row, row))
}

fn is_total_label(cell: &Cell) -> bool {
    let Cell::Text(s) = cell else { return false };
    let t = s.trim().trim_end_matches([':', '：']).to_lowercase();
    TOTAL_WORDS.iter().any(|w| {
        t == *w
            || t.strip_prefix(w).is_some_and(|rest| rest.starts_with([' ', ':', '-', '(']))
            || t.strip_suffix(w).is_some_and(|rest| rest.ends_with(' '))
    })
}

#[derive(Clone, Copy, Default)]
struct Sum {
    total: f64,
    n: usize,
}

impl Sum {
    fn matches(self, v: f64) -> bool {
        self.n >= 2 && v != 0.0 && (self.total - v).abs() <= 0.05 + v.abs() * 1e-9
    }
}

/// Subtotals with no word saying so. One row equal to the sum of those above it can be chance, so
/// they only count when they divide the whole table into groups that each add up exactly.
fn unnamed_totals(rows: &[usize], labelled: impl Fn(usize) -> bool, numbers: impl Fn(usize) -> Vec<(usize, f64)>, width: usize) -> HashSet<usize> {
    let mut since = vec![Sum::default(); width];
    let mut all = vec![Sum::default(); width];
    let (mut found, mut groups, mut open, mut strong) = (HashSet::new(), 0, 0, true);
    for &r in rows.iter().filter(|&&r| !labelled(r)) {
        let values = numbers(r);
        if values.is_empty() {
            continue;
        }
        if values.iter().all(|&(i, v)| since[i].matches(v)) {
            found.insert(r);
            groups += 1;
            strong &= values.len() >= 2 || values[0].1.abs() >= 100.0;
            open = 0;
            since.iter_mut().for_each(|s| *s = Sum::default());
        } else if open == 0 && groups >= 2 && values.iter().all(|&(i, v)| all[i].matches(v)) {
            found.insert(r);
        } else {
            open += 1;
            // No group is this long; most sheets are told apart from grouped ones here.
            if open > 5000 {
                return HashSet::new();
            }
            for (i, v) in values {
                for s in [&mut since[i], &mut all[i]] {
                    s.total += v;
                    s.n += 1;
                }
            }
        }
    }
    if open == 0 && groups >= 2 && (strong || groups >= 3) {
        found
    } else {
        HashSet::new()
    }
}

/// Removes total and subtotal rows, so nothing is counted twice. Returns how many, and how many had no label.
fn drop_totals(sheet: &Sheet, rows: &mut Vec<usize>, cols: &[usize]) -> (usize, usize) {
    let styles: Vec<parse::Decimal> = cols
        .iter()
        .map(|&c| {
            parse::decimal_style(rows.iter().take(2000).filter_map(|&r| match sheet.cell(r, c) {
                Cell::Text(s) => Some(s.as_str()),
                _ => None,
            }))
        })
        .collect();
    let numbers = |r: usize| -> Vec<(usize, f64)> {
        cols.iter()
            .enumerate()
            .filter_map(|(i, &c)| match sheet.cell(r, c) {
                Cell::Num(v, _) => Some((i, *v)),
                Cell::Text(s) => parse::number(s, styles[i]).filter(|n| !n.code_like).map(|n| (i, n.value)),
                _ => None,
            })
            .collect()
    };
    let filled_in = |r: usize| cols.iter().filter(|&&c| !sheet.cell(r, c).is_empty()).count();
    let mut counts: Vec<usize> = rows.iter().map(|&r| filled_in(r)).collect();
    counts.sort_unstable();
    let median = counts.get(counts.len() / 2).copied().unwrap_or(0);

    let labelled = |r: usize| cols.iter().any(|&c| is_total_label(sheet.cell(r, c)));
    let unnamed = unnamed_totals(rows, labelled, numbers, cols.len());

    let mut since = vec![Sum::default(); cols.len()];
    let mut all = vec![Sum::default(); cols.len()];
    let mut drop = HashSet::new();
    let last = rows.last().copied();
    for &r in rows.iter() {
        let values = numbers(r);
        let labelled = labelled(r);
        let adds_up = values.iter().any(|&(i, v)| since[i].matches(v) || all[i].matches(v));
        let sparse = filled_in(r) * 3 <= median * 2;
        let unlabelled_total = Some(r) == last
            && !values.is_empty()
            && values.iter().all(|&(i, v)| all[i].n >= 3 && all[i].matches(v));
        if (labelled && (sparse || adds_up)) || unlabelled_total || unnamed.contains(&r) {
            drop.insert(r);
            since.iter_mut().for_each(|s| *s = Sum::default());
            continue;
        }
        for (i, v) in values {
            for s in [&mut since[i], &mut all[i]] {
                s.total += v;
                s.n += 1;
            }
        }
    }
    rows.retain(|r| !drop.contains(r));
    (drop.len(), unnamed.len())
}

fn unique_names(names: Vec<String>) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut used = HashSet::new();
    names
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            let name = if name.is_empty() { format!("Column {}", i + 1) } else { name };
            let n = seen.entry(name.to_lowercase()).or_default();
            loop {
                *n += 1;
                let candidate = if *n == 1 { name.clone() } else { format!("{name} {n}") };
                if used.insert(candidate.to_lowercase()) {
                    return candidate;
                }
            }
        })
        .collect()
}

/// `header` is the user's correction: a sheet row counted from 1, or 0 for no header.
pub(crate) fn find(sheet: &Sheet, header: Option<usize>, keep_totals: bool) -> Option<Table> {
    let filled_rows: Vec<usize> = (0..sheet.rows.len()).filter(|&r| filled(sheet, r) > 0).collect();
    if filled_rows.is_empty() {
        return None;
    }
    let header = match header {
        Some(0) => None,
        Some(n) if n <= sheet.rows.len() => {
            let row = n - 1;
            let above = row > 0 && has_group_merge(sheet, row - 1, filled(sheet, row));
            Some((if above { row - 1 } else { row }, row))
        }
        _ => find_header(sheet, &filled_rows),
    };

    // Without a header, the table starts at the first row that is reasonably full, skipping titles.
    let start = match header {
        Some((_, last)) => last + 1,
        None => {
            let widest = filled_rows.iter().take(50).map(|&r| filled(sheet, r)).max().unwrap_or(1);
            filled_rows.iter().copied().find(|&r| filled(sheet, r) * 2 >= widest).unwrap_or(0)
        }
    };
    let head: Option<&Vec<Cell>> = header.and_then(|(_, last)| sheet.rows.get(last));
    let width = head.map_or_else(
        || filled_rows.iter().take(50).map(|&r| filled(sheet, r)).max().unwrap_or(1),
        |h| h.iter().filter(|c| !c.is_empty()).count(),
    );

    let (mut notes, mut repeated) = (0, 0);
    let mut rows = Vec::new();
    for &r in filled_rows.iter().filter(|&&r| r >= start) {
        let cells = &sheet.rows[r];
        if let Some(h) = head {
            let mut same = cells.iter().enumerate().filter(|(_, c)| !c.is_empty()).peekable();
            if same.peek().is_some() && filled(sheet, r) >= 2.min(width) && same.all(|(i, c)| h.get(i) == Some(c)) {
                repeated += 1;
                continue;
            }
        }
        if width >= 3 && filled(sheet, r) == 1 && cells.iter().any(is_label) {
            notes += 1;
            continue;
        }
        rows.push(r);
    }

    let most = rows.iter().map(|&r| sheet.rows[r].len()).chain(head.map(Vec::len)).max().unwrap_or(0);
    let mut used = vec![false; most];
    for &r in &rows {
        for (c, cell) in sheet.rows[r].iter().enumerate() {
            used[c] |= !cell.is_empty();
        }
    }
    // A header with no data at all still names its columns, so the message can say what was found.
    if rows.is_empty() {
        for (c, cell) in head.into_iter().flatten().enumerate() {
            used[c] |= !cell.is_empty();
        }
    }
    let cols: Vec<usize> = (0..most).filter(|&c| used[c]).collect();
    let (totals, unnamed_totals) = if keep_totals { (0, 0) } else { drop_totals(sheet, &mut rows, &cols) };

    let empty = match header {
        Some((_, last)) if !rows.is_empty() => (0..sheet.rows[last].len()).filter(|c| !cols.contains(c)).map(|c| text_of(sheet.cell(last, c))).filter(|n| !n.is_empty()).collect(),
        _ => Vec::new(),
    };

    let names = cols
        .iter()
        .map(|&c| match header {
            None => String::new(),
            Some((top, last)) => {
                let bottom = text_of(sheet.cell(last, c));
                if top == last {
                    return bottom;
                }
                let group = group_label(sheet, top, c);
                if group.is_empty() || group == bottom {
                    bottom
                } else if bottom.is_empty() {
                    group
                } else {
                    format!("{group} {bottom}")
                }
            }
        })
        .collect();
    Some(Table { names: unique_names(names), cols, rows, header, totals, unnamed_totals, empty, notes, repeated })
}
