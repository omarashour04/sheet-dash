//! Works out how a workbook fits together: several tables on one sheet are taken apart, sheets with
//! the same columns are put together, and sheets that share an ID are linked. The results are extra
//! sheets beside the file's own, so everything after this step treats them alike.

use crate::ask::is_month;
use crate::lang::mostly_arabic;
use crate::parse;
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
    /// A sheet with words looked up in others.
    Linked { base: String, links: Vec<Link>, inner: Box<Origin> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub sheet: String,
    pub key: String,
    pub brought: Vec<String>,
    /// Rows whose key was found, out of `rows`.
    pub matched: usize,
    pub rows: usize,
    /// Numbers stay behind: repeated on every matching row, they would be counted many times.
    pub numbers_left: bool,
}

impl Origin {
    pub(crate) fn made(&self) -> bool {
        matches!(self, Origin::Together { .. } | Origin::Linked { .. })
    }

    /// The file's sheets this one is made of.
    pub(crate) fn members(&self) -> Vec<&str> {
        match self {
            Origin::File | Origin::Part => Vec::new(),
            Origin::Together { members, left_out, .. } => members.iter().chain(left_out).map(String::as_str).collect(),
            Origin::Linked { base, links, inner } => {
                let mut all = inner.members();
                all.push(base);
                all.extend(links.iter().map(|l| l.sheet.as_str()));
                all
            }
        }
    }
}

fn normal(name: &str) -> String {
    let words: String = fold_arabic(&name.to_lowercase()).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn expand(sheets: Vec<Sheet>) -> Vec<Sheet> {
    let mut taken = HashSet::new();
    let mut out: Vec<Sheet> = Vec::new();
    for sheet in sheets {
        let parts = split(&sheet);
        if parts.is_empty() {
            taken.insert(sheet.name.clone());
            out.push(sheet);
        } else {
            for mut part in parts {
                part.name = free(&mut taken, part.name);
                out.push(part);
            }
        }
    }
    if out.len() < 2 {
        return out;
    }
    let mut found: Vec<Found> = out.iter().enumerate().filter_map(|(i, s)| Found::new(i, s)).collect();
    let mut made = together(&out, &mut found);
    for sheet in &mut made {
        sheet.name = free(&mut taken, std::mem::take(&mut sheet.name));
    }
    let first_made = out.len();
    out.extend(made);
    found.extend((first_made..out.len()).filter_map(|i| Found::new(i, &out[i])));
    let mut linked = link(&out, &found);
    for sheet in &mut linked {
        sheet.name = free(&mut taken, std::mem::take(&mut sheet.name));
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
fn is_measured<'a>(cells: impl Iterator<Item = &'a Cell>) -> bool {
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

fn split(sheet: &Sheet) -> Vec<Sheet> {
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
    for block in blocks {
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
        let sides = head.map(|h| side_by_side(sheet, rows, h, width)).unwrap_or_default();
        if sides.is_empty() && stacked {
            parts.push(part(sheet, rows, *head, 0..width));
        }
        parts.extend(sides.into_iter().map(|cols| part(sheet, rows, *head, cols)));
    }
    parts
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
    Sheet { name: format!("{}: {label}", sheet.name), rows: out, merges, origin: Origin::Part }
}

// ---------- sheets with the same columns ----------

/// A sheet whose table has a header, ready to compare with others.
struct Found {
    index: usize,
    table: Table,
    names: Vec<String>,
    /// Already inside a combined sheet, or left out of one.
    spent: bool,
}

impl Found {
    fn new(index: usize, sheet: &Sheet) -> Option<Found> {
        let table = table::find(sheet, None, false)?;
        let names = table.names.iter().map(|n| normal(n)).collect();
        (table.header.is_some() && !table.rows.is_empty() && table.cols.len() >= 2).then_some(Found { index, table, names, spent: false })
    }

    fn column<'a>(&'a self, sheet: &'a Sheet, i: usize) -> impl Iterator<Item = &'a Cell> + 'a {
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
        out.push(Sheet { name: title, rows, merges: Vec::new(), origin });
        for i in group {
            found[i].spent = true;
        }
    }
    out
}

// ---------- sheets linked by an ID ----------

fn key_of(cell: &Cell) -> Option<String> {
    let s = text_of(cell).to_lowercase();
    (!s.is_empty()).then_some(s)
}

/// Headers that number the rows of any sheet, so they say nothing about another one.
fn is_generic(name: &str) -> bool {
    ["", "no", "id", "code", "serial", "s n", "sn", "sr", "index", "row", "line", "number", "م", "مسلسل", "رقم", "كود"].contains(&name)
}

/// "Customer ID" points at the "ID" column of a sheet called "Customers".
fn points_at(from: &str, to: &str, sheet: &str) -> bool {
    if from == to {
        return true;
    }
    let sheet = normal(sheet);
    let one = sheet.strip_suffix("ies").map(|s| format!("{s}y")).or_else(|| sheet.strip_suffix('s').map(str::to_string)).unwrap_or_else(|| sheet.clone());
    ["id", "code", "no", "number"].contains(&to) && (from == format!("{one} {to}") || from == format!("{sheet} {to}"))
}

/// The columns that tie `base` to `look`, as places in each, and how many rows of `base` match.
fn find_key(sheets: &[Sheet], base: &Found, look: &Found) -> Option<(usize, usize, usize)> {
    let (from, to) = (&sheets[base.index], &sheets[look.index]);
    let mut best: Option<(usize, usize, usize)> = None;
    for (l, look_name) in look.names.iter().enumerate() {
        for (b, base_name) in base.names.iter().enumerate() {
            if !points_at(base_name, look_name, &to.name) {
                continue;
            }
            let cells: Vec<&Cell> = look.column(to, l).filter(|c| !c.is_empty()).collect();
            let keys: HashSet<String> = cells.iter().filter_map(|c| key_of(c)).collect();
            // A key names one row each. Repeats would multiply the rows of the base.
            if keys.len() < 2 || keys.len() != look.table.rows.len() || cells.iter().any(|c| matches!(c, Cell::Date(_))) {
                continue;
            }
            let numeric = cells.iter().all(|c| !is_label(c));
            let counter = (1..=keys.len()).all(|n| keys.contains(&n.to_string()));
            if (numeric && !Name::new(base_name).is_identifier()) || (is_generic(base_name) && counter) {
                continue;
            }
            let (mut filled, mut matched) = (0, 0);
            for key in base.column(from, b).filter_map(key_of) {
                filled += 1;
                matched += keys.contains(&key) as usize;
            }
            if matched * 10 >= filled * 9 && matched * 2 >= base.table.rows.len() && best.is_none_or(|x| matched > x.2) {
                best = Some((b, l, matched));
            }
        }
    }
    best
}

fn link(sheets: &[Sheet], found: &[Found]) -> Vec<Sheet> {
    struct Plan {
        base: usize,
        numbers: usize,
        /// The sheet looked in, the key's place in both, matches, and the places of the words to bring.
        looks: Vec<(usize, usize, usize, usize, Vec<usize>, bool)>,
    }
    let mut plans: Vec<Plan> = Vec::new();
    for (b, base) in found.iter().enumerate().filter(|(_, f)| !f.spent) {
        let mut looks = Vec::new();
        for (l, look) in found.iter().enumerate().filter(|(l, f)| *l != b && !f.spent && !sheets[f.index].origin.made()) {
            let Some((from, to, matched)) = find_key(sheets, base, look) else { continue };
            let sheet = &sheets[look.index];
            let (mut words, mut numbers) = (Vec::new(), false);
            for c in (0..look.names.len()).filter(|&c| c != to) {
                let (mut labels, mut all) = (0, 0);
                for cell in look.column(sheet, c).filter(|c| !c.is_empty()) {
                    all += 1;
                    labels += (is_label(cell) && matches!(cell, Cell::Text(_))) as usize;
                }
                if all > 0 && labels * 2 > all {
                    words.push(c);
                } else {
                    numbers |= all > 0;
                }
            }
            if !words.is_empty() {
                looks.push((l, from, to, matched, words, numbers));
            }
        }
        if !looks.is_empty() {
            let sheet = &sheets[base.index];
            let numbers = (0..base.names.len()).filter(|&c| is_measured(base.column(sheet, c)) && !Name::new(&base.names[c]).is_identifier()).count();
            plans.push(Plan { base: b, numbers, looks });
        }
    }
    plans.sort_by(|a, b| (b.looks.len(), b.numbers, found[b.base].table.rows.len()).cmp(&(a.looks.len(), a.numbers, found[a.base].table.rows.len())));

    let mut used = HashSet::new();
    let mut out = Vec::new();
    for plan in plans {
        // A sheet that was looked in is a list of customers or products, not something to chart.
        if used.contains(&plan.base) || out.len() >= 3 {
            continue;
        }
        used.extend(plan.looks.iter().map(|l| l.0));
        let base = &found[plan.base];
        let from = &sheets[base.index];
        let mut names = base.table.names.clone();
        let mut rows: Vec<Vec<Cell>> = base.table.rows.iter().map(|&r| base.table.cols.iter().map(|&c| from.cell(r, c).clone()).collect()).collect();
        let mut links = Vec::new();
        for (l, from_key, to_key, matched, words, numbers_left) in plan.looks {
            let look = &found[l];
            let sheet = &sheets[look.index];
            let places: HashMap<String, usize> = look.table.rows.iter().filter_map(|&r| Some((key_of(sheet.cell(r, look.table.cols[to_key]))?, r))).collect();
            let mut brought = Vec::new();
            for &c in &words {
                let plain = &look.table.names[c];
                let vague = ["name", "title", "description", "type", "الاسم", "اسم", "النوع"].contains(&look.names[c].as_str());
                let name = if vague || names.iter().any(|n| normal(n) == look.names[c]) { format!("{plain} ({})", sheet.name) } else { plain.clone() };
                brought.push(name.clone());
                names.push(name);
            }
            for row in &mut rows {
                let place = key_of(&row[from_key]).and_then(|k| places.get(&k));
                row.extend(words.iter().map(|&c| place.map_or(Cell::Empty, |&r| sheet.cell(r, look.table.cols[c]).clone())));
            }
            links.push(Link { sheet: sheet.name.clone(), key: base.table.names[from_key].clone(), brought, matched, rows: base.table.rows.len(), numbers_left });
        }
        rows.insert(0, names.into_iter().map(Cell::Text).collect());
        let title = std::iter::once(from.name.as_str()).chain(links.iter().map(|l| l.sheet.as_str())).collect::<Vec<_>>().join(" + ");
        out.push(Sheet { name: title, rows, merges: Vec::new(), origin: Origin::Linked { base: from.name.clone(), links, inner: Box::new(from.origin.clone()) } });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows are separated by `/`, cells by `,`.
    fn sheet(name: &str, text: &str) -> Sheet {
        let cell = |s: &str| match s.trim() {
            "" => Cell::Empty,
            s => s.parse().map_or_else(|_| Cell::Text(s.into()), |v| Cell::Num(v, crate::read::Unit::Plain)),
        };
        let rows = text.split('/').map(|r| if r.trim().is_empty() { Vec::new() } else { r.split(',').map(cell).collect() }).collect();
        Sheet { name: name.into(), rows, ..Sheet::default() }
    }

    fn names(sheets: &[Sheet]) -> Vec<&str> {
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

    const ORDERS: &str = "Order ID,Customer ID,Amount/901,7,10/902,8,20/903,7,30/904,9,45";

    #[test]
    fn an_id_brings_in_names_and_never_adds_rows() {
        let out = expand(vec![sheet("Orders", ORDERS), sheet("Customers", "ID,Name,Limit/7,Ali,500/8,Mona,600/9,Omar,700")]);
        assert_eq!(names(&out), ["Orders", "Customers", "Orders + Customers"]);
        let made = &out[2];
        assert_eq!(made.rows.len(), 5);
        assert_eq!(made.rows[0].iter().map(text_of).collect::<Vec<_>>(), ["Order ID", "Customer ID", "Amount", "Name (Customers)"]);
        assert_eq!(text_of(&made.rows[3][3]), "Ali");
        let Origin::Linked { links, .. } = &made.origin else { panic!("not linked") };
        assert!(links[0].numbers_left && links[0].matched == 4);
    }

    #[test]
    fn sheets_that_only_seem_to_share_an_id_stay_apart() {
        // A repeated ID, IDs that don't match, and plain row numbers.
        for (a, b) in [
            (ORDERS, "Customer ID,Name/7,Ali/7,Mona/8,Omar/9,Sara"),
            (ORDERS, "Customer ID,Name/1,Ali/2,Mona/3,Omar"),
            ("No,Branch,Amount/1,Cairo,10/2,Giza,20/3,Luxor,35", "No,Employee/1,Ali/2,Mona/3,Omar"),
        ] {
            assert_eq!(expand(vec![sheet("Orders", a), sheet("Customers", b)]).len(), 2, "{b}");
        }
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
