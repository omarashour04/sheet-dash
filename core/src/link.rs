//! Links sheets that share an ID, such as orders to customers and customers to regions. Rows are
//! never added: each one only looks up its own customer. A looked-up number keeps note of whose it
//! is, so it counts once for each customer and not once for each order.

use crate::model::NO_OWNER;
use crate::parse;
use crate::profile::{fold_arabic, Name};
use crate::read::{Cell, Sheet};
use crate::shape::{is_measured, normal, Found, Origin};
use crate::table::{is_label, text_of};
use std::collections::{HashMap, HashSet};

/// Orders to customers to regions to countries is as far as it goes.
const MOST_STEPS: usize = 3;
/// Linked sheets made for one file.
const MOST_MADE: usize = 3;

/// One sheet looked up from another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub sheet: String,
    /// The column that holds the ID.
    pub key: String,
    pub words: Vec<String>,
    pub numbers: Vec<String>,
    /// Several rows look up the same line, so its numbers count once for each.
    pub shared: bool,
    pub dates_left: Vec<String>,
    /// Rows whose ID was found, out of `rows`.
    pub matched: usize,
    pub rows: usize,
    /// How many of those were found although the ID is written differently.
    pub loose: usize,
    /// Lines that said the same thing twice.
    pub repeats: usize,
}

/// A sheet that could not be looked up, because it says two things about one ID.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    pub sheet: String,
    pub key: String,
    pub example: String,
}

fn key_of(cell: &Cell) -> Option<String> {
    let s = text_of(cell).to_lowercase();
    (!s.is_empty()).then_some(s)
}

/// The same for "C-001", "c001" and "C 001". Marks between two digits stay, as 1-23 is not 12-3.
fn loose_key(key: &str) -> String {
    let chars: Vec<char> = fold_arabic(key)
        .chars()
        .map(|c| match c {
            '\u{0660}'..='\u{0669}' => (b'0' + (c as u32 - 0x0660) as u8) as char,
            c => c,
        })
        .collect();
    let mut out = String::new();
    let mut gap = None;
    for c in chars {
        if " -_/\\.#".contains(c) {
            gap.get_or_insert(if c == '.' { '.' } else { '-' });
            continue;
        }
        if let Some(mark) = gap.take().filter(|_| c.is_ascii_digit() && out.ends_with(|p: char| p.is_ascii_digit())) {
            out.push(mark);
        }
        out.push(c);
    }
    if !out.is_empty() && out.chars().all(|c| c.is_ascii_digit()) {
        let short = out.trim_start_matches('0');
        return if short.is_empty() { "0".into() } else { short.into() };
    }
    out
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
    if !["id", "code", "no", "number"].contains(&to) {
        return false;
    }
    // "Customer Master" and "Customers list" are customers.
    let sheet = normal(sheet).split(' ').filter(|w| !["master", "list", "data", "table", "details", "info"].contains(w)).collect::<Vec<_>>().join(" ");
    let one = sheet.strip_suffix("ies").map(|s| format!("{s}y")).or_else(|| sheet.strip_suffix('s').map(str::to_string)).unwrap_or_else(|| sheet.clone());
    from == format!("{one} {to}") || from == format!("{sheet} {to}")
}

fn number(cell: &Cell) -> Option<f64> {
    match cell {
        Cell::Num(v, _) => Some(*v),
        Cell::Text(s) => parse::number(s, parse::Decimal::Dot).map(|n| n.value),
        _ => None,
    }
}

/// Which line each ID is on.
struct Lookup {
    exact: HashMap<String, usize>,
    /// By the loose key, unless two different IDs share it.
    loose: HashMap<String, Option<usize>>,
    repeats: usize,
    clashes: usize,
    example: String,
    numeric: bool,
    counter: bool,
}

impl Lookup {
    fn new(sheet: &Sheet, look: &Found, col: usize) -> Option<Lookup> {
        let mut exact: HashMap<String, usize> = HashMap::new();
        let mut again = Vec::new();
        let mut numeric = true;
        for &r in &look.table.rows {
            let cell = sheet.cell(r, look.table.cols[col]);
            if matches!(cell, Cell::Date(_)) {
                return None;
            }
            let Some(key) = key_of(cell) else { continue };
            numeric &= !is_label(cell);
            match exact.get(&key) {
                Some(_) => again.push((key, r)),
                None => {
                    exact.insert(key, r);
                }
            }
        }
        // A list of customers names each about once. A list of orders doesn't.
        if exact.len() < 2 || exact.len() * 2 < look.table.rows.len() {
            return None;
        }
        // Whether the first line says everything the second does.
        let holds = |a: usize, b: usize| {
            look.table.cols.iter().all(|&c| sheet.cell(b, c).is_empty() || text_of(sheet.cell(a, c)).to_lowercase() == text_of(sheet.cell(b, c)).to_lowercase())
        };
        let (mut repeats, mut clashes, mut example) = (0, 0, String::new());
        for (key, r) in again {
            let kept = exact[&key];
            if holds(kept, r) {
                repeats += 1;
            } else if holds(r, kept) {
                repeats += 1;
                exact.insert(key, r);
            } else {
                clashes += 1;
                if example.is_empty() {
                    example = text_of(sheet.cell(r, look.table.cols[col]));
                }
            }
        }
        let mut loose: HashMap<String, Option<usize>> = HashMap::new();
        for (loosely, r) in exact.iter().map(|(k, &r)| (loose_key(k), r)) {
            // Nothing but a dash is not an ID.
            if loosely.is_empty() {
                continue;
            }
            loose.entry(loosely).and_modify(|v| *v = None).or_insert(Some(r));
        }
        let counter = (1..=exact.len()).all(|n| exact.contains_key(&n.to_string()));
        Some(Lookup { exact, loose, repeats, clashes, example, numeric, counter })
    }

    /// The line an ID is on, and whether it had to be read loosely.
    fn find(&self, cell: &Cell) -> Option<(usize, bool)> {
        let key = key_of(cell)?;
        match self.exact.get(&key) {
            Some(&r) => Some((r, false)),
            None => self.loose.get(&loose_key(&key)).copied().flatten().map(|r| (r, true)),
        }
    }
}

#[derive(Clone, Copy)]
enum Source {
    Base(usize),
    /// A column of the sheet looked up by this join.
    Join(usize, usize),
}

/// A column of the growing table.
#[derive(Clone)]
struct Wide {
    shown: String,
    /// The header where it came from, for finding the next sheet.
    normal: String,
    source: Source,
    steps: usize,
    /// An ID that is only there to look up the next sheet.
    hidden: bool,
    number: bool,
}

#[derive(Clone)]
struct Join {
    look: usize,
    /// The join that brought the ID, unless the base sheet had it.
    via: Option<usize>,
    /// The line each row of the base looks up, or `NO_OWNER`.
    place: Vec<u32>,
    /// The column of the growing table with the ID, and the one it was looked up in.
    on: (usize, usize),
    link: Link,
}

#[derive(Clone, Copy)]
struct Score {
    filled: usize,
    matched: usize,
    loose: usize,
}

#[derive(Clone)]
struct Grown {
    base: usize,
    cols: Vec<Wide>,
    joins: Vec<Join>,
    seen: HashSet<usize>,
}

struct Linker<'a> {
    sheets: &'a [Sheet],
    found: &'a [Found],
    lookups: HashMap<(usize, usize), Option<Lookup>>,
}

impl<'a> Linker<'a> {
    fn sheet(&self, i: usize) -> &'a Sheet {
        &self.sheets[self.found[i].index]
    }

    fn cell(&self, g: &Grown, source: Source, row: usize) -> &'a Cell {
        match source {
            Source::Base(c) => self.sheet(g.base).cell(self.found[g.base].table.rows[row], c),
            Source::Join(j, c) => match g.joins[j].place[row] {
                NO_OWNER => &Cell::Empty,
                r => self.sheet(g.joins[j].look).cell(r as usize, c),
            },
        }
    }

    fn start(&self, base: usize) -> Grown {
        let f = &self.found[base];
        let cols = (0..f.names.len())
            .map(|i| Wide { shown: f.table.names[i].clone(), normal: f.names[i].clone(), source: Source::Base(f.table.cols[i]), steps: 0, hidden: false, number: false })
            .collect();
        Grown { base, cols, joins: Vec::new(), seen: HashSet::from([base]) }
    }

    /// How well a column of the table finds its IDs in another sheet.
    fn score(&mut self, g: &Grown, w: usize, look: usize, c: usize) -> Option<Score> {
        let (sheets, found) = (self.sheets, self.found);
        self.lookups.entry((look, c)).or_insert_with(|| Lookup::new(&sheets[found[look].index], &found[look], c));
        let lookup = self.lookups[&(look, c)].as_ref()?;
        let name = &g.cols[w].normal;
        if (lookup.numeric && !Name::new(name).is_identifier()) || (is_generic(name) && lookup.counter) {
            return None;
        }
        let mut s = Score { filled: 0, matched: 0, loose: 0 };
        for r in 0..found[g.base].table.rows.len() {
            let cell = self.cell(g, g.cols[w].source, r);
            s.filled += !cell.is_empty() as usize;
            if let Some((_, loose)) = lookup.find(cell) {
                s.matched += 1;
                s.loose += loose as usize;
            }
        }
        Some(s)
    }

    /// Looks up one sheet after another, the nearest and best matching first.
    fn grow(&mut self, g: &mut Grown, partly: bool, scores: &mut HashMap<(usize, usize, usize), Option<Score>>, clashes: &mut Vec<Clash>) {
        let found = self.found;
        let rows = found[g.base].table.rows.len();
        loop {
            let mut best: Option<((bool, usize, usize), (usize, usize, usize))> = None;
            for (l, look) in found.iter().enumerate().filter(|(l, f)| !g.seen.contains(l) && !f.spent && !self.sheets[f.index].origin.made()) {
                let sheet = self.sheet(l);
                for (c, to) in look.names.iter().enumerate() {
                    for w in 0..g.cols.len() {
                        if g.cols[w].steps >= MOST_STEPS || !points_at(&g.cols[w].normal, to, &sheet.name) {
                            continue;
                        }
                        let score = match scores.get(&(w, l, c)) {
                            Some(&s) => s,
                            None => {
                                let s = self.score(g, w, l, c);
                                scores.insert((w, l, c), s);
                                s
                            }
                        };
                        let Some(s) = score else { continue };
                        let sure = s.matched * 10 >= s.filled * 9 && s.matched * 2 >= rows;
                        let some = s.matched >= 3 && s.matched * 10 >= rows * 3 && Name::new(&g.cols[w].normal).is_identifier();
                        let Some(lookup) = self.lookups.get(&(l, c)).and_then(Option::as_ref) else { continue };
                        if lookup.clashes > 0 {
                            // Only worth telling when the sheet is plainly a list of these IDs.
                            let first = (0..c).all(|i| !Name::new(&look.names[i]).is_identifier());
                            let clash = Clash { sheet: sheet.name.clone(), key: look.table.names[c].clone(), example: lookup.example.clone() };
                            if sure && first && lookup.clashes <= (lookup.exact.len() / 10).max(1) && !clashes.contains(&clash) {
                                clashes.push(clash);
                            }
                            continue;
                        }
                        let rank = (sure, usize::MAX - g.cols[w].steps, s.matched);
                        if (sure || (partly && some)) && best.is_none_or(|b| rank > b.0) {
                            best = Some((rank, (w, l, c)));
                        }
                    }
                }
            }
            let Some((_, (w, l, c))) = best else { return };
            let score = scores[&(w, l, c)].unwrap_or(Score { filled: 0, matched: 0, loose: 0 });
            self.join(g, w, l, c, score);
        }
    }

    fn join(&self, g: &mut Grown, w: usize, l: usize, key: usize, score: Score) {
        let Some(lookup) = self.lookups.get(&(l, key)).and_then(Option::as_ref) else { return };
        let (look, sheet, rows) = (&self.found[l], self.sheet(l), self.found[g.base].table.rows.len());
        let place: Vec<u32> = (0..rows).map(|r| lookup.find(self.cell(g, g.cols[w].source, r)).map_or(NO_OWNER, |(r, _)| r as u32)).collect();
        let mut users = HashSet::new();
        let shared = place.iter().any(|&p| p != NO_OWNER && !users.insert(p));
        let at = g.joins.len();
        let mut link = Link { sheet: sheet.name.clone(), key: g.cols[w].shown.clone(), shared, matched: score.matched, loose: score.loose, repeats: lookup.repeats, rows, ..Link::default() };
        let sums = self.sums(g, &place);
        for c in (0..look.names.len()).filter(|&c| c != key) {
            let col = look.table.cols[c];
            let name = Name::new(&look.table.names[c]);
            let (mut labels, mut dates, mut all) = (0, 0, 0);
            for cell in look.column(sheet, c).filter(|c| !c.is_empty()) {
                all += 1;
                labels += (is_label(cell) && matches!(cell, Cell::Text(_))) as usize;
                dates += (matches!(cell, Cell::Date(_)) || matches!(cell, Cell::Text(s) if parse::number(s, parse::Decimal::Dot).is_none() && parse::date(s).is_some())) as usize;
            }
            if all == 0 || name.is_phone() {
                continue;
            }
            let hidden = name.is_identifier();
            let number = !hidden && labels * 2 <= all;
            // A customer's own dates would compete with the dates of the rows.
            if number && (dates * 2 > all || name.is_year()) {
                link.dates_left.push(look.table.names[c].clone());
                continue;
            }
            if number && self.is_sum(&sums, sheet, col) {
                continue;
            }
            let vague = ["name", "title", "description", "type", "الاسم", "اسم", "النوع"].contains(&look.names[c].as_str());
            let plain = &look.table.names[c];
            let shown = if vague || g.cols.iter().any(|w| !w.hidden && normal(&w.shown) == look.names[c]) { format!("{plain} ({})", sheet.name) } else { plain.clone() };
            if !hidden {
                if number { &mut link.numbers } else { &mut link.words }.push(shown.clone());
            }
            g.cols.push(Wide { shown, normal: look.names[c].clone(), source: Source::Join(at, col), steps: g.cols[w].steps + 1, hidden, number });
        }
        let via = match g.cols[w].source {
            Source::Base(_) => None,
            Source::Join(j, _) => Some(j),
        };
        g.joins.push(Join { look: l, via, place, on: (w, look.table.cols[key]), link });
        g.seen.insert(l);
    }

    /// What each number of the base adds up to for each line looked up, and how many rows it has.
    fn sums(&self, g: &Grown, place: &[u32]) -> Vec<HashMap<u32, f64>> {
        let f = &self.found[g.base];
        let sheet = self.sheet(g.base);
        let mut out: Vec<HashMap<u32, f64>> = Vec::new();
        let measured = (0..f.names.len()).filter(|&c| is_measured(f.column(sheet, c)));
        for col in measured.map(|c| Some(f.table.cols[c])).chain([None]) {
            let mut sums = HashMap::new();
            for (&r, &p) in f.table.rows.iter().zip(place).filter(|(_, &p)| p != NO_OWNER) {
                *sums.entry(p).or_insert(0.0) += col.map_or(Some(1.0), |c| number(sheet.cell(r, c))).unwrap_or(0.0);
            }
            out.push(sums);
        }
        out
    }

    /// "Total sales" on a sheet of customers says again what the orders already add up to.
    fn is_sum(&self, sums: &[HashMap<u32, f64>], sheet: &Sheet, col: usize) -> bool {
        sums.iter().any(|s| {
            let same = s.iter().filter(|(&r, &v)| number(sheet.cell(r as usize, col)).is_some_and(|x| (x - v).abs() <= 0.05 + v.abs() * 1e-9)).count();
            same >= 2 && same * 10 >= s.len() * 9
        })
    }

    fn sheet_of(&self, mut g: Grown, sure: bool) -> Option<Sheet> {
        // A sheet that brought nothing is only worth keeping on the way to another.
        let mut kept = vec![false; g.joins.len()];
        for j in (0..g.joins.len()).rev() {
            kept[j] |= !g.joins[j].link.words.is_empty() || !g.joins[j].link.numbers.is_empty();
            if let (true, Some(v)) = (kept[j], g.joins[j].via) {
                kept[v] = true;
            }
        }
        if !kept.contains(&true) {
            return None;
        }
        // An ID written three ways is one customer, so it is shown and counted the way the list has it.
        let spelt: Vec<(usize, Source)> = (0..g.joins.len())
            .filter(|&j| kept[j] && g.joins[j].link.loose > 0 && g.joins[j].via.is_none())
            .map(|j| (g.joins[j].on.0, Source::Join(j, g.joins[j].on.1)))
            .collect();
        g.cols.retain(|c| !c.hidden);
        let rows = self.found[g.base].table.rows.len();
        let mut out = vec![g.cols.iter().map(|c| Cell::Text(c.shown.clone())).collect::<Vec<_>>()];
        out.extend((0..rows).map(|r| g.cols.iter().map(|c| self.cell(&g, c.source, r).clone()).collect()));
        for (c, source) in spelt {
            for r in 0..rows {
                let cell = self.cell(&g, source, r);
                if !cell.is_empty() {
                    out[r + 1][c] = cell.clone();
                }
            }
        }
        let owners = g
            .cols
            .iter()
            .enumerate()
            .filter(|(_, c)| c.number)
            .filter_map(|(i, c)| match c.source {
                Source::Join(j, _) if g.joins[j].link.shared => Some((i, std::iter::once(NO_OWNER).chain(g.joins[j].place.iter().copied()).collect())),
                _ => None,
            })
            .collect();
        let base = self.sheet(g.base);
        let links: Vec<Link> = g.joins.into_iter().zip(kept).filter(|(_, k)| *k).map(|(j, _)| j.link).collect();
        let name = std::iter::once(base.name.as_str()).chain(links.iter().map(|l| l.sheet.as_str())).collect::<Vec<_>>().join(" + ");
        let origin = Origin::Linked { base: base.name.clone(), links, inner: Box::new(base.origin.clone()), sure };
        Some(Sheet { name, rows: out, owners, origin, ..Sheet::default() })
    }
}

/// The linked sheets, and what could not be looked up from which sheet.
pub(crate) fn link(sheets: &[Sheet], found: &[Found]) -> (Vec<Sheet>, Vec<(usize, Clash)>) {
    struct Plan {
        sure: Grown,
        partly: Option<Grown>,
        numbers: usize,
    }
    let mut linker = Linker { sheets, found, lookups: HashMap::new() };
    let mut plans = Vec::new();
    let mut clashes = Vec::new();
    for (b, base) in found.iter().enumerate().filter(|(_, f)| !f.spent) {
        let (mut scores, mut clashed) = (HashMap::new(), Vec::new());
        let mut sure = linker.start(b);
        linker.grow(&mut sure, false, &mut scores, &mut clashed);
        let mut partly = sure.clone();
        linker.grow(&mut partly, true, &mut scores, &mut clashed);
        clashes.extend(clashed.into_iter().map(|c| (base.index, c)));
        let partly = (partly.joins.len() > sure.joins.len()).then_some(partly);
        if !sure.joins.is_empty() || partly.is_some() {
            let sheet = &sheets[base.index];
            let numbers = (0..base.names.len()).filter(|&c| is_measured(base.column(sheet, c)) && !Name::new(&base.names[c]).is_identifier()).count();
            plans.push(Plan { sure, partly, numbers });
        }
    }
    plans.sort_by_key(|p| std::cmp::Reverse((p.sure.joins.len(), p.numbers, found[p.sure.base].table.rows.len())));

    // A sheet that was looked in is a list of customers or products, not something to chart.
    let (mut used, mut touched) = (HashSet::new(), HashSet::new());
    let (mut out, mut made) = (Vec::new(), 0);
    for Plan { sure, partly, .. } in plans {
        if made >= MOST_MADE || used.contains(&sure.base) || (sure.joins.is_empty() && touched.contains(&sure.base)) {
            continue;
        }
        let looks: Vec<usize> = sure.joins.iter().map(|j| j.look).collect();
        let more: Vec<usize> = partly.iter().flat_map(|p| p.joins.iter().map(|j| j.look)).collect();
        let whole = linker.sheet_of(sure, true);
        let links = |s: &Option<Sheet>| s.as_ref().map_or(0, |s| if let Origin::Linked { links, .. } = &s.origin { links.len() } else { 0 });
        let known = links(&whole);
        if known > 0 {
            used.extend(looks);
        }
        let part = partly.and_then(|p| linker.sheet_of(p, false));
        let part = if links(&part) > known { part } else { None };
        if part.is_some() {
            touched.extend(more);
        }
        made += (whole.is_some() || part.is_some()) as usize;
        out.extend(whole.into_iter().chain(part));
    }
    (out, clashes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::expand;
    use crate::shape::tests::{names, sheet};

    const ORDERS: &str = "Order ID,Customer ID,Amount/901,7,10/902,8,20/903,7,30/904,9,45";
    const PEOPLE: &str = "ID,Name,Limit/7,Ali,500/8,Mona,600/9,Omar,700";

    fn links(sheet: &Sheet) -> (&[Link], bool) {
        let Origin::Linked { links, sure, .. } = &sheet.origin else { panic!("not linked") };
        (links, *sure)
    }

    fn heads(sheet: &Sheet) -> Vec<String> {
        sheet.rows[0].iter().map(text_of).collect()
    }

    #[test]
    fn an_id_brings_in_names_and_numbers_and_never_adds_rows() {
        let out = expand(vec![sheet("Orders", ORDERS), sheet("Customers", PEOPLE)]);
        assert_eq!(names(&out), ["Orders", "Customers", "Orders + Customers"]);
        let made = &out[2];
        assert_eq!(made.rows.len(), 5);
        assert_eq!(heads(made), ["Order ID", "Customer ID", "Amount", "Name (Customers)", "Limit"]);
        assert_eq!(text_of(&made.rows[3][3]), "Ali");
        let (links, sure) = links(made);
        assert!(sure && links[0].shared && links[0].matched == 4);
        // Orders 901 and 903 are both Ali's, so the limit has the same owner.
        assert_eq!(made.owners.len(), 1);
        assert_eq!(made.owners[0].0, 4);
        assert_eq!(made.owners[0].1[1], made.owners[0].1[3]);
        assert_ne!(made.owners[0].1[1], made.owners[0].1[2]);
    }

    #[test]
    fn links_go_through_other_sheets_but_never_in_circles() {
        let customers = "Customer ID,Customer,Region ID/7,Ali,R1/8,Mona,R2/9,Omar,R1";
        let regions = "Region ID,Region,Country ID/R1,North,EG/R2,South,SA";
        let countries = "Country ID,Country,Planet ID/EG,Egypt,P1/SA,Saudi Arabia,P2";
        let planets = "Planet ID,Planet/P1,Earth/P2,Mars";
        let out = expand(vec![sheet("Orders", ORDERS), sheet("Customers", customers), sheet("Regions", regions), sheet("Countries", countries), sheet("Planets", planets)]);
        let made = &out[5];
        assert_eq!(made.name, "Orders + Customers + Regions + Countries", "three steps, not four");
        assert_eq!(heads(made), ["Order ID", "Customer ID", "Amount", "Customer", "Region", "Country"]);
        assert_eq!(made.rows[2][3..].iter().map(text_of).collect::<Vec<_>>(), ["Mona", "South", "Saudi Arabia"]);

        let loops = "Region ID,Region,Customer ID/R1,North,7/R2,South,8";
        let out = expand(vec![sheet("Orders", ORDERS), sheet("Customers", customers), sheet("Regions", loops)]);
        assert_eq!(out[3].name, "Orders + Customers + Regions");
    }

    #[test]
    fn ids_written_differently_match_unless_two_would_mix() {
        for (a, b) in [("C-001", "c001"), ("C 001", "C_001"), ("007", "7"), ("C-2024-01", "c 2024/01"), ("٠٠٧", "7")] {
            assert_eq!(loose_key(&a.to_lowercase()), loose_key(&b.to_lowercase()), "{a} {b}");
        }
        for (a, b) in [("1-23", "12-3"), ("1.5", "15"), ("C001", "C01"), ("0", "-")] {
            assert_ne!(loose_key(&a.to_lowercase()), loose_key(&b.to_lowercase()), "{a} {b}");
        }
        let orders = "Customer ID,Amount/C-001,10/c002,20/C 003,30/C-001,40";
        let out = expand(vec![sheet("Orders", orders), sheet("Customers", "Customer ID,City/C001,Cairo/C002,Giza/C003,Luxor")]);
        assert_eq!(links(&out[2]).0[0].loose, 3);
        assert_eq!(text_of(&out[2].rows[3][2]), "Luxor");
        assert_eq!(out[2].rows[1][0], out[2].rows[4][0]);
        assert_eq!(text_of(&out[2].rows[1][0]), "C001", "one spelling, so it counts as one customer");
        // C-001 and C001 are two customers here, so "C 001" could be either.
        let out = expand(vec![sheet("Orders", "Customer ID,Amount/C 001,10/C 001,20/C 001,30/C 001,45"), sheet("Customers", "Customer ID,City/C001,Cairo/C-001,Giza/C003,Luxor")]);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn partial_matches_are_offered_but_not_sure() {
        let customers = "Customer ID,City/7,Cairo/8,Giza/10,Luxor";
        let out = expand(vec![sheet("Orders", ORDERS), sheet("Customers", customers)]);
        let (links, sure) = links(&out[2]);
        assert!(!sure);
        assert_eq!((links[0].matched, links[0].rows), (3, 4));
        assert_eq!(out[2].rows[4][3], Cell::Empty);
    }

    #[test]
    fn a_customer_listed_twice_is_used_only_when_the_lines_agree() {
        let twice = "Customer ID,City,Limit/7,Cairo,/7,Cairo,500/8,Giza,600/9,Luxor,700";
        let out = expand(vec![sheet("Orders", ORDERS), sheet("Customers", twice)]);
        assert_eq!(links(&out[2]).0[0].repeats, 1);
        assert_eq!(text_of(&out[2].rows[1][4]), "500", "the fuller line is used");

        let clash = twice.replace("Cairo,500", "Aswan,500");
        let out = expand(vec![sheet("Orders", ORDERS), sheet("Customers", &clash)]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].clashes, [Clash { sheet: "Customers".into(), key: "Customer ID".into(), example: "7".into() }]);
        assert!(out[1].clashes.is_empty());
    }

    #[test]
    fn a_summary_of_the_same_rows_is_not_brought_back() {
        let sums = "Customer ID,Total sales,Orders/7,40,2/8,20,1/9,45,1";
        assert_eq!(expand(vec![sheet("Orders", ORDERS), sheet("By customer", sums)]).len(), 2);
        // The numbers tell, not the name: this is how companies call their customer list.
        assert_eq!(expand(vec![sheet("Orders", ORDERS), sheet("Customer Master", PEOPLE)]).len(), 2 + 1);
    }

    #[test]
    fn sheets_that_only_seem_to_share_an_id_stay_apart() {
        // IDs that don't match, and plain row numbers.
        for (a, b) in [
            (ORDERS, "Customer ID,Name/1,Ali/2,Mona/3,Omar"),
            ("No,Branch,Amount/1,Cairo,10/2,Giza,20/3,Luxor,35", "No,Employee/1,Ali/2,Mona/3,Omar"),
        ] {
            assert_eq!(expand(vec![sheet("Orders", a), sheet("Customers", b)]).len(), 2, "{b}");
        }
    }
}
