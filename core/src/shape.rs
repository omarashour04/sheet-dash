//! Works out how a workbook fits together: several tables on one sheet are taken apart, sheets with
//! the same columns are put together, and sheets that share an ID are linked. The results are extra
//! sheets beside the file's own, so everything after this step treats them alike.

use crate::ask::is_month;
use crate::lang::mostly_arabic;
use crate::parse;
use crate::link::{self, Link};
use crate::profile::{fold_arabic, Name};
use crate::read::{Cell, Sheet};
use crate::table::{self, filled, is_label, text_of, Table};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Where a sheet came from.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Origin {
    #[default]
    File,
    /// One of several tables that shared a sheet.
    Part,
    /// Sheets with the same columns, one after the other.
    Together { members: Vec<String>, left_out: Vec<String>, totals: usize },
    /// The whole of a sheet that was taken apart, in case it is one table after all.
    Whole { parts: Vec<String> },
    /// A sheet with columns looked up in others. Not `sure` when many of its rows found nothing.
    Linked { base: String, links: Vec<Link>, inner: Box<Origin>, sure: bool },
}

impl Origin {
    pub(crate) fn made(&self) -> bool {
        matches!(self, Origin::Together { .. } | Origin::Linked { .. } | Origin::Whole { .. })
    }

    /// Offered, but never shown before the user picks it.
    pub(crate) fn unsure(&self) -> bool {
        matches!(self, Origin::Whole { .. } | Origin::Linked { sure: false, .. })
    }

    /// The file's sheets this one is made of.
    pub(crate) fn members(&self) -> Vec<&str> {
        match self {
            Origin::File | Origin::Part => Vec::new(),
            Origin::Together { members, left_out, .. } => members.iter().chain(left_out).map(String::as_str).collect(),
            Origin::Whole { parts } => parts.iter().map(String::as_str).collect(),
            Origin::Linked { base, links, inner, .. } => {
                let mut all = inner.members();
                all.push(base);
                all.extend(links.iter().map(|l| l.sheet.as_str()));
                all
            }
        }
    }
}

pub(crate) fn normal(name: &str) -> String {
    let words: String = fold_arabic(&name.to_lowercase()).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn expand(sheets: Vec<Sheet>) -> Vec<Sheet> {
    let mut taken = HashSet::new();
    let mut out: Vec<Sheet> = Vec::new();
    for sheet in sheets {
        let (parts, touching) = split(&sheet);
        if parts.is_empty() {
            taken.insert(sheet.name.clone());
            out.push(sheet);
        } else {
            let mut names = Vec::new();
            for mut part in parts {
                part.name = free(&mut taken, part.name);
                names.push(part.name.clone());
                out.push(part);
            }
            // Nothing but the look of the cells says where touching tables end, so both are offered.
            if touching {
                let name = free(&mut taken, sheet.name.clone());
                out.push(Sheet { name, origin: Origin::Whole { parts: names }, ..sheet });
            }
        }
    }
    if out.len() < 2 {
        return out;
    }
    let mut found: Vec<Found> = out.iter().enumerate().filter(|(_, s)| !s.origin.made()).filter_map(|(i, s)| Found::new(i, s)).collect();
    let mut made = together(&out, &mut found);
    for sheet in &mut made {
        sheet.name = free(&mut taken, std::mem::take(&mut sheet.name));
    }
    let first_made = out.len();
    out.extend(made);
    found.extend((first_made..out.len()).filter_map(|i| Found::new(i, &out[i])));
    let (mut linked, clashes) = link::link(&out, &found);
    for (i, clash) in clashes {
        out[i].clashes.push(clash);
    }
    for sheet in &mut linked {
        sheet.name = free(&mut taken, std::mem::take(&mut sheet.name));
    }
    // What could not be linked still matters where the rest was.
    for sheet in &mut linked {
        if let Origin::Linked { base, .. } = &sheet.origin {
            sheet.clashes = out.iter().find(|s| s.name == *base).map(|s| s.clashes.clone()).unwrap_or_default();
        }
    }
    out.extend(linked);
    out
}

fn free(taken: &mut HashSet<String>, name: String) -> String {
    let mut n = 1;
    let mut candidate = name.clone();
    while !taken.insert(candidate.clone()) {
        n += 1;
        candidate = format!("{name} ({n})");
    }
    candidate
}

// ---------- several tables on one sheet ----------

/// Whether most of a column is the same sort of value, numbers or dates.
pub(crate) fn is_measured<'a>(cells: impl Iterator<Item = &'a Cell>) -> bool {
    let (mut n, mut numbers, mut dates) = (0, 0, 0);
    for cell in cells.filter(|c| !c.is_empty()).take(50) {
        n += 1;
        match cell {
            Cell::Num(..) => numbers += 1,
            Cell::Date(_) => dates += 1,
            Cell::Text(s) if parse::number(s, parse::Decimal::Dot).is_some() => numbers += 1,
            Cell::Text(s) if parse::date(s).is_some() => dates += 1,
            _ => {}
        }
    }
    n >= 3 && numbers.max(dates) * 5 >= n * 4
}

/// The header row of a block of rows, if the block could stand as a table of its own.
fn heading(sheet: &Sheet, rows: &[usize], cols: std::ops::Range<usize>) -> Option<usize> {
    let cells = |r: usize| cols.clone().map(move |c| sheet.cell(r, c)).filter(|c| !c.is_empty());
    let at = rows.iter().position(|&r| cells(r).count() >= 2)?;
    let body = &rows[at + 1..];
    let good = body.len() >= 3 && cells(rows[at]).all(is_label) && cols.clone().any(|c| !sheet.cell(rows[at], c).is_empty() && is_measured(body.iter().map(|&r| sheet.cell(r, c))));
    good.then_some(rows[at])
}

/// The tables of a sheet when there are several, and whether any had no gap before the next.
fn split(sheet: &Sheet) -> (Vec<Sheet>, bool) {
    let width = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut blocks: Vec<Vec<usize>> = Vec::new();
    let mut open = false;
    for r in 0..sheet.rows.len() {
        let any = filled(sheet, r) > 0;
        if any && !open {
            blocks.push(Vec::new());
        }
        if let Some(b) = blocks.last_mut().filter(|_| any) {
            b.push(r);
        }
        open = any;
    }
    // A block with a new header starts a table. Anything else continues the one before it.
    let names = |r: usize| -> Vec<String> { sheet.rows[r].iter().map(|c| normal(&text_of(c))).filter(|s| !s.is_empty()).collect() };
    let mut tables: Vec<(Option<usize>, Vec<usize>)> = Vec::new();
    let mut touching = false;
    let mut pieces = Vec::new();
    for block in blocks {
        let cuts = cuts_below(sheet, &block, width);
        touching |= !cuts.is_empty();
        let mut from = 0;
        for at in cuts.into_iter().chain([block.len()]) {
            pieces.push(block[from..at].to_vec());
            from = at;
        }
    }
    for block in pieces {
        let head = heading(sheet, &block, 0..width);
        match tables.last_mut() {
            Some((before, rows)) => match (*before, head) {
                (None, _) => {
                    *before = head;
                    rows.extend(block);
                }
                (Some(a), Some(b)) if names(a) != names(b) => tables.push((head, block)),
                _ => rows.extend(block),
            },
            None => tables.push((head, block)),
        }
    }

    let stacked = tables.len() > 1;
    let mut parts = Vec::new();
    for (head, rows) in &tables {
        let mut sides = head.map(|h| side_by_side(sheet, rows, h, width)).unwrap_or_default();
        if let Some(h) = *head {
            let body: Vec<usize> = rows.iter().copied().filter(|&r| r >= h).collect();
            let whole = if sides.is_empty() { vec![0..width] } else { sides.clone() };
            let cut: Vec<_> = whole.iter().flat_map(|s| cuts_beside(sheet, &body, s.clone())).collect();
            if cut.len() > whole.len() {
                touching = true;
                sides = cut;
            }
        }
        if sides.is_empty() && stacked {
            parts.push(part(sheet, rows, *head, 0..width));
        }
        parts.extend(sides.into_iter().map(|cols| part(sheet, rows, *head, cols)));
    }
    (parts, touching)
}

/// Where a new table starts right under the last one: a row of words across columns of numbers,
/// with different numbers or a familiar header under it.
fn cuts_below(sheet: &Sheet, block: &[usize], width: usize) -> Vec<usize> {
    // Only the first rows are looked at, as the ones further down may be another table's.
    let Some(mut head) = block.iter().position(|&r| filled(sheet, r) >= 2).filter(|&at| heading(sheet, &block[..block.len().min(at + 4)], 0..width).is_some()) else { return Vec::new() };
    let measured = |rows: &[usize]| -> Vec<bool> { (0..width).map(|c| is_measured(rows.iter().map(|&r| sheet.cell(r, c)))).collect() };
    let words = |r: usize| -> Vec<String> { (0..width).map(|c| normal(&text_of(sheet.cell(r, c)))).collect() };
    // A quick test that rules out almost every row, before the columns above are looked at properly.
    let values = |head: usize| -> Vec<bool> { (0..width).map(|c| block[head + 1..].iter().take(3).any(|&r| !sheet.cell(r, c).is_empty() && !is_label(sheet.cell(r, c)))).collect() };
    let mut maybe = values(head);
    let (mut cuts, mut tried) = (Vec::new(), 0);
    let mut i = head + 4;
    while i + 3 < block.len() && tried < 20 {
        let r = block[i];
        let cell = |c: usize| sheet.cell(r, c);
        // The first number met settles it, so `all` goes first.
        let over = (0..width).all(|c| !maybe[c] || cell(c).is_empty() || is_label(cell(c))) && (0..width).any(|c| maybe[c] && !cell(c).is_empty());
        if !over || !(0..width).all(|c| cell(c).is_empty() || matches!(cell(c), Cell::Text(_)) && is_label(cell(c))) || filled(sheet, r) < 2 {
            i += 1;
            continue;
        }
        tried += 1;
        let (body, new) = (&block[i + 1..], words(r));
        // The next table may be short, with another under it.
        let near = &body[..body.len().min(3)];
        let (above, below) = (measured(&block[head + 1..i]), measured(near));
        let over = (0..width).any(|c| above[c] && !cell(c).is_empty());
        let covers = (0..width).all(|c| !cell(c).is_empty() || near.iter().all(|&b| sheet.cell(b, c).is_empty()));
        let once = (0..width).filter(|&c| !new[c].is_empty()).all(|c| block[head..].iter().filter(|&&b| b != r).all(|&b| !matches!(sheet.cell(b, c), Cell::Text(_)) || normal(&text_of(sheet.cell(b, c))) != new[c]));
        let changed = (0..width).any(|c| above[c] != below[c]);
        let familiar = (0..width).any(|c| Name::new(&text_of(cell(c))).is_familiar());
        if over && below.contains(&true) && covers && once && (changed || familiar) {
            // A title right above goes with the new table.
            let title = filled(sheet, block[i - 1]) == 1 && sheet.rows[block[i - 1]].iter().any(|c| matches!(c, Cell::Text(_)) && is_label(c));
            cuts.push(i - title as usize);
            head = i;
            maybe = values(head);
            i += 4;
        } else {
            i += 1;
        }
    }
    cuts
}

/// Takes apart tables that stand next to each other with no empty column between them.
fn cuts_beside(sheet: &Sheet, body: &[usize], cols: std::ops::Range<usize>) -> Vec<std::ops::Range<usize>> {
    let head = body[0];
    let used: Vec<usize> = cols.clone().filter(|&c| body.iter().any(|&r| !sheet.cell(r, c).is_empty())).collect();
    let (Some(&first), Some(&last)) = (used.first(), used.last()) else { return vec![cols] };
    if used.len() < 4 || last + 1 - first != used.len() {
        return vec![cols];
    }
    let name = |c: usize| normal(&text_of(sheet.cell(head, c)));
    let end = |c: usize| body.iter().rposition(|&r| !sheet.cell(r, c).is_empty()).unwrap_or(0);
    let ends: Vec<usize> = used.iter().map(|&c| end(c)).collect();
    // A table's first column has no gaps and holds names or dates.
    let leads = |c: usize| {
        let cells = || body[1..=end(c).max(1)].iter().map(|&r| sheet.cell(r, c));
        cells().all(|x| !x.is_empty()) && (cells().all(|x| matches!(x, Cell::Date(_))) || cells().all(|x| matches!(x, Cell::Text(s) if parse::number(s, parse::Decimal::Dot).is_none())))
    };
    let stands = |s: std::ops::Range<usize>| heading(sheet, body, s) == Some(head);
    let again = |k: usize| !name(used[0]).is_empty() && name(used[k]) == name(used[0]) && name(used[k + 1]) == name(used[1]);
    let apart = |k: usize| {
        let (left, right) = (ends[..k].iter().max().copied().unwrap_or(0), ends[k..].iter().max().copied().unwrap_or(0));
        let gap = left.abs_diff(right);
        if ends[0] != left || ends[k] != right || gap < 3 || gap * 5 < left.max(right) {
            return false;
        }
        // "Checked by" filled in only so far down is still part of its rows, but its names repeat.
        let lead: Vec<String> = body[1..=right].iter().map(|&r| text_of(sheet.cell(r, used[k])).to_lowercase()).collect();
        let distinct = lead.iter().collect::<HashSet<_>>().len() == lead.len();
        let cut = if left < right { ends.iter().position(|&e| e > left) } else { ends.iter().rposition(|&e| e > right).map(|p| p + 1) };
        cut == Some(k) && (left < right || distinct)
    };
    let cut = (2..used.len() - 1).find(|&k| (again(k) || apart(k)) && leads(used[0]) && leads(used[k]) && stands(cols.start..used[k]) && stands(used[k]..cols.end));
    match cut {
        Some(k) => cuts_beside(sheet, body, cols.start..used[k]).into_iter().chain(cuts_beside(sheet, body, used[k]..cols.end)).collect(),
        None => vec![cols],
    }
}

/// The column ranges of tables that sit next to each other, or none when it is one table.
fn side_by_side(sheet: &Sheet, rows: &[usize], head: usize, width: usize) -> Vec<std::ops::Range<usize>> {
    let body: Vec<usize> = rows.iter().copied().filter(|&r| r >= head).collect();
    let mut used = vec![false; width];
    for &r in &body {
        for (c, cell) in sheet.rows[r].iter().enumerate() {
            used[c] |= !cell.is_empty();
        }
    }
    let mut sides: Vec<std::ops::Range<usize>> = Vec::new();
    for c in (0..width).filter(|&c| used[c]) {
        match sides.last_mut() {
            Some(s) if s.end == c => s.end = c + 1,
            _ => sides.push(c..c + 1),
        }
    }
    if sides.len() < 2 || sides.iter().any(|s| s.len() < 2 || heading(sheet, &body, s.clone()) != Some(head)) {
        return Vec::new();
    }
    // An empty column inside one table is only a spacer. Tables of their own end at different rows,
    // or say the same headers again.
    let lengths: Vec<usize> = sides.iter().map(|s| body.iter().rposition(|&r| s.clone().any(|c| !sheet.cell(r, c).is_empty())).map_or(0, |at| at + 1)).collect();
    let (short, long) = (lengths.iter().min().copied().unwrap_or(0), lengths.iter().max().copied().unwrap_or(0));
    let names = |s: &std::ops::Range<usize>| s.clone().map(|c| normal(&text_of(sheet.cell(head, c)))).filter(|n| !n.is_empty()).collect::<HashSet<_>>();
    let repeated = sides.iter().enumerate().any(|(i, a)| sides[i + 1..].iter().any(|b| !names(a).is_disjoint(&names(b))));
    if repeated || (long - short >= 2 && (long - short) * 10 >= long) {
        sides
    } else {
        Vec::new()
    }
}

/// The same sheet with everything outside the table emptied, so row numbers stay true.
fn part(sheet: &Sheet, rows: &[usize], head: Option<usize>, cols: std::ops::Range<usize>) -> Sheet {
    let (first, last) = (rows[0], rows[rows.len() - 1]);
    let mut out = vec![Vec::new(); last + 1];
    for &r in rows {
        out[r] = sheet.rows[r].iter().enumerate().map(|(c, cell)| if cols.contains(&c) { cell.clone() } else { Cell::Empty }).collect();
    }
    let title = head.and_then(|h| rows.iter().rev().filter(|&&r| r < h).find_map(|&r| cols.clone().map(|c| sheet.cell(r, c)).find(|c| is_label(c)).map(text_of)));
    let label = title.unwrap_or_else(|| {
        let r = head.unwrap_or(first);
        cols.clone().map(|c| text_of(sheet.cell(r, c))).filter(|s| !s.is_empty()).take(3).collect::<Vec<_>>().join(", ")
    });
    let merges = sheet.merges.iter().filter(|m| m.top >= first && m.bottom <= last && cols.contains(&m.left) && cols.contains(&m.right)).copied().collect();
    Sheet { name: format!("{}: {label}", sheet.name), rows: out, merges, origin: Origin::Part, ..Sheet::default() }
}

// ---------- sheets with the same columns ----------

/// A sheet whose table has a header, ready to compare with others.
pub(crate) struct Found {
    pub index: usize,
    pub table: Table,
    /// The headers, evened out for comparing.
    pub names: Vec<String>,
    /// Already inside a combined sheet, or left out of one.
    pub spent: bool,
}

impl Found {
    fn new(index: usize, sheet: &Sheet) -> Option<Found> {
        let table = table::find(sheet, None, false)?;
        let names = table.names.iter().map(|n| normal(n)).collect();
        (table.header.is_some() && !table.rows.is_empty() && table.cols.len() >= 2).then_some(Found { index, table, names, spent: false })
    }

    pub(crate) fn column<'a>(&'a self, sheet: &'a Sheet, i: usize) -> impl Iterator<Item = &'a Cell> + 'a {
        self.table.rows.iter().map(move |&r| sheet.cell(r, self.table.cols[i]))
    }
}

fn is_year(name: &str) -> bool {
    name.trim().parse::<u32>().is_ok_and(|y| (1900..=2100).contains(&y))
}

/// "Summary" and "All 2025" repeat what the other sheets hold.
fn is_summary(name: &str) -> bool {
    const WORDS: &[&str] = &["total", "totals", "summary", "all", "overview", "ytd", "annual", "master", "combined", "consolidated", "ملخص", "اجمالي", "الاجمالي", "الملخص", "كل", "الكل", "مجمع", "المجموع", "مجموع"];
    normal(name).split(' ').any(|w| WORDS.contains(&w))
}

fn row_hash(sheet: &Sheet, found: &Found, order: &[Option<usize>], row: usize) -> u64 {
    let mut h = DefaultHasher::new();
    for i in order.iter().flatten() {
        text_of(sheet.cell(row, found.table.cols[*i])).hash(&mut h);
    }
    h.finish()
}

fn together(sheets: &[Sheet], found: &mut [Found]) -> Vec<Sheet> {
    // Sheets that share at least four of every five headers.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..found.len() {
        let mine: HashSet<&String> = found[i].names.iter().collect();
        let home = groups.iter_mut().find(|g| {
            let first: HashSet<&String> = found[g[0]].names.iter().collect();
            first.intersection(&mine).count() * 5 >= first.union(&mine).count() * 4
        });
        match home {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }

    let mut out = Vec::new();
    for group in groups.into_iter().filter(|g| g.len() > 1) {
        let name = |i: usize| sheets[found[i].index].name.as_str();
        let timed = |i: usize| is_month(name(i)) || is_year(name(i));
        let (mut members, mut left_out): (Vec<usize>, Vec<usize>) = group.iter().partition(|&&i| timed(i) || !is_summary(name(i)));

        // Every header of the group, in the order first seen.
        let mut titles: Vec<(String, String)> = Vec::new();
        for &i in &group {
            for (shown, normal) in found[i].table.names.iter().zip(&found[i].names) {
                if !titles.iter().any(|t| t.1 == *normal) {
                    titles.push((shown.clone(), normal.clone()));
                }
            }
        }
        let order = |i: usize| -> Vec<Option<usize>> { titles.iter().map(|t| found[i].names.iter().position(|n| *n == t.1)).collect() };

        // A sheet that already holds the rows of all the others is a copy or a master list.
        if !members.iter().all(|&i| timed(i)) {
            let hashes: HashMap<usize, Vec<u64>> = members.iter().map(|&i| (i, found[i].table.rows.iter().map(|&r| row_hash(&sheets[found[i].index], &found[i], &order(i), r)).collect())).collect();
            let master = members.iter().copied().filter(|&i| !timed(i)).find(|&i| {
                let mine: HashSet<u64> = hashes[&i].iter().copied().collect();
                let others = || members.iter().filter(|&&j| j != i).flat_map(|j| &hashes[j]);
                let (held, all) = (others().filter(|h| mine.contains(h)).count(), others().count());
                all > 0 && held * 20 >= all * 19
            });
            if let Some(m) = master {
                members.retain(|&i| i != m);
                left_out.push(m);
            }
        }
        if members.len() < 2 {
            continue;
        }

        let arabic = mostly_arabic(&found[members[0]].table.names);
        let dated = members.iter().any(|&i| (0..found[i].names.len()).any(|c| found[i].column(&sheets[found[i].index], c).take(20).any(|cell| matches!(cell, Cell::Date(_)) || matches!(cell, Cell::Text(s) if parse::date(s).is_some()))));
        let days: Option<Vec<i32>> = members.iter().map(|&i| match parse::date(name(i)) { Some(parse::Date::Exact(d)) => Some(d), _ => None }).collect();
        let label = |i: usize, at: usize| match &days {
            Some(days) if !dated => Cell::Date(days[at]),
            _ if members.iter().all(|&i| is_year(name(i))) => Cell::Num(name(i).trim().parse().unwrap_or(0.0), crate::read::Unit::Plain),
            _ => Cell::Text(name(i).to_string()),
        };
        let mut heading = if members.iter().all(|&i| is_year(name(i))) {
            if arabic { "السنة" } else { "Year" }
        } else if members.iter().all(|&i| timed(i)) {
            if arabic { "الشهر" } else { "Month" }
        } else if arabic {
            "الورقة"
        } else {
            "Sheet"
        };
        if titles.iter().any(|t| t.1 == normal(heading)) {
            heading = if arabic { "اسم الورقة" } else { "Sheet name" };
        }

        let mut rows = vec![std::iter::once(Cell::Text(heading.into())).chain(titles.iter().map(|t| Cell::Text(t.0.clone()))).collect::<Vec<_>>()];
        for (at, &i) in members.iter().enumerate() {
            let (sheet, order) = (&sheets[found[i].index], order(i));
            for &r in &found[i].table.rows {
                rows.push(std::iter::once(label(i, at)).chain(order.iter().map(|c| c.map_or(Cell::Empty, |c| sheet.cell(r, found[i].table.cols[c]).clone()))).collect());
            }
        }
        let names: Vec<String> = members.iter().map(|&i| name(i).to_string()).collect();
        let title = match names.as_slice() {
            [first, second, .., last] if names.len() > 3 => format!("{first} + {second} + … + {last}"),
            _ => names.join(" + "),
        };
        let origin = Origin::Together { members: names, left_out: left_out.iter().map(|&i| name(i).to_string()).collect(), totals: members.iter().map(|&i| found[i].table.totals).sum() };
        out.push(Sheet { name: title, rows, origin, ..Sheet::default() });
        for i in group {
            found[i].spent = true;
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Rows are separated by `/`, cells by `,`.
    pub(crate) fn sheet(name: &str, text: &str) -> Sheet {
        let cell = |s: &str| match s.trim() {
            "" => Cell::Empty,
            s => s.parse().map_or_else(|_| Cell::Text(s.into()), |v| Cell::Num(v, crate::read::Unit::Plain)),
        };
        let rows = text.split('/').map(|r| if r.trim().is_empty() { Vec::new() } else { r.split(',').map(cell).collect() }).collect();
        Sheet { name: name.into(), rows, ..Sheet::default() }
    }

    pub(crate) fn names(sheets: &[Sheet]) -> Vec<&str> {
        sheets.iter().map(|s| s.name.as_str()).collect()
    }

    const A: &str = "Branch,Amount/Cairo,10/Giza,20/Luxor,35";
    const B: &str = "Branch,Amount/Cairo,11/Giza,21/Luxor,36";

    #[test]
    fn sheets_with_the_same_columns_go_together() {
        let out = expand(vec![sheet("Jan", A), sheet("Feb", B), sheet("Notes", "Hello")]);
        assert_eq!(names(&out), ["Jan", "Feb", "Notes", "Jan + Feb"]);
        assert_eq!(out[3].rows.len(), 7);
        assert_eq!(out[3].rows[4], [Cell::Text("Feb".into()), Cell::Text("Cairo".into()), Cell::Num(11.0, crate::read::Unit::Plain)]);
    }

    #[test]
    fn a_master_list_or_summary_is_not_added_again() {
        let all = format!("{A}/Cairo,11/Giza,21/Luxor,36");
        for name in ["Everything", "Summary 2025"] {
            let out = expand(vec![sheet("Jan", A), sheet("Feb", B), sheet(name, &all)]);
            let Origin::Together { members, left_out, .. } = &out[3].origin else { panic!("not together") };
            assert_eq!((members.len(), left_out.as_slice()), (2, [name.to_string()].as_slice()));
            assert_eq!(out[3].rows.len(), 7);
        }
        assert_eq!(expand(vec![sheet("Data", A), sheet("Data copy", A)]).len(), 2, "a copy is nothing to combine");
        assert_eq!(expand(vec![sheet("Jan", A), sheet("Feb", A)]).len(), 3, "two months can be alike");
    }

    #[test]
    fn tables_sharing_a_sheet_are_taken_apart() {
        let below = format!("{A}///Staff/Employee,Hours,Team/Ali,30,IT/Mona,35,HR/Omar,40,IT");
        let out = expand(vec![sheet("S", &below)]);
        assert_eq!(names(&out), ["S: Branch, Amount", "S: Staff"]);
        assert_eq!(text_of(out[1].cell(8, 0)), "Ali", "row numbers stay those of the sheet");

        let beside = "Month,Sales,,Employee,Hours/x,1,,Ali,30/y,2,,Mona,35/z,3,,Omar,40/x,4/y,5/z,6";
        assert_eq!(names(&expand(vec![sheet("S", beside)])), ["S: Month, Sales", "S: Employee, Hours"]);
    }

    #[test]
    fn tables_that_touch_are_taken_apart_and_offered_whole() {
        let staff = "Employee,Hours,Team/Ali,30,IT/Mona,35,HR/Omar,40,IT";
        for (text, parts) in [
            (format!("{A}/{staff}"), ["S: Branch, Amount", "S: Employee, Hours, Team"]),
            (format!("{A}/Staff/{staff}"), ["S: Branch, Amount", "S: Staff"]),
            (format!("{A}/{staff}/Sara,30,IT/Adam,35,HR/Nour,40,IT/Laila,41,HR"), ["S: Branch, Amount", "S: Employee, Hours, Team"]),
            // The same kinds of column, told by a header that names a measure.
            (format!("{A}/Employee,Salary/Ali,30/Mona,35/Omar,40"), ["S: Branch, Amount", "S: Employee, Salary"]),
            ("Item,Sales,Employee,Hours/a,1,Ali,30/b,2,Mona,35/c,3,Omar,40/d,4/e,5/f,6/g,7".into(), ["S: Item, Sales", "S: Employee, Hours"]),
            ("Item,Sales,Item,Sales/a,1,x,30/b,2,y,35/c,3,z,40".into(), ["S: Item, Sales", "S: Item, Sales (2)"]),
        ] {
            let out = expand(vec![sheet("S", &text)]);
            assert_eq!(names(&out[..2]), parts, "{text}");
            let whole = out.iter().find(|s| s.name == "S").expect("the whole sheet is offered");
            assert_eq!(whole.origin, Origin::Whole { parts: parts.map(str::to_string).to_vec() });
        }
    }

    #[test]
    fn one_table_without_gaps_stays_whole() {
        for text in [
            // Words in a column of numbers, a repeated header, and columns filled in only so far.
            "Name,Units,Price/a,1,10/b,2,20/c,3,30/d,none,missing/e,5,50/f,6,60/g,7,70",
            "Branch,Amount/Cairo,10/Giza,20/Luxor,35/Branch,Amount/Cairo,11/Giza,21/Luxor,36",
            "Task,Hours,Checked by,Score/a,1,Ali,5/b,2,Ali,6/c,3,Mona,7/d,4/e,5/f,6/g,7",
            "Branch,Units,Amount,Units,Amount/Cairo,1,10,2,20/Giza,2,20,3,30/Luxor,3,35,4,40",
        ] {
            assert_eq!(names(&expand(vec![sheet("S", text)])), ["S"], "{text}");
        }
    }

    #[test]
    fn one_table_with_gaps_stays_whole() {
        for text in [
            // A spacer column, a gap between rows, and the header said again after a gap.
            "Date,Branch,,Units,Amount/a,Cairo,,1,10/b,Giza,,2,20/c,Luxor,,3,35",
            "Branch,Amount/Cairo,10/Giza,20/Luxor,35//Cairo,11/Giza,21/Luxor,36",
            "Branch,Amount/Cairo,10/Giza,20/Luxor,35//Branch,Amount/Cairo,11/Giza,21/Luxor,36",
        ] {
            assert_eq!(names(&expand(vec![sheet("S", text)])), ["S"], "{text}");
        }
    }
}
