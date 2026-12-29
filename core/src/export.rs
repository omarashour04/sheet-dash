//! The exported file: the UI, the calculations as WebAssembly, and only the data the dashboard uses.

use crate::model::*;
use crate::theme::Resolved;
use serde::Serialize;

const PLACEHOLDER: &str = "__SHEETDASH_DATA__";

#[derive(Serialize)]
struct Payload<'a, A: Serialize> {
    dataset: Dataset,
    spec: Spec,
    /// Read-only notes for the "What I assumed" drawer.
    assumptions: &'a [A],
    theme: Option<&'a Resolved>,
}

/// Keeps the columns the dashboard reads and renumbers them.
pub fn used_only(data: &Dataset, spec: &Spec) -> (Dataset, Spec) {
    let mut used: Vec<usize> = Vec::new();
    let mut add = |c: Option<usize>| {
        if let Some(c) = c {
            if !used.contains(&c) {
                used.push(c);
            }
        }
    };
    add(spec.date);
    add(spec.measure);
    add(spec.category);
    spec.filters.iter().for_each(|&c| add(Some(c)));
    for k in &spec.kpis {
        match *k {
            Kpi::Measure { col } | Kpi::PerRow { col } | Kpi::Distinct { col } => add(Some(col)),
            Kpi::Rows => {}
        }
    }
    for c in &spec.charts {
        add(c.x);
        add(c.y);
        add(c.split);
        c.cols.iter().for_each(|&i| add(Some(i)));
    }
    used.sort_unstable();

    let to = |c: usize| used.binary_search(&c).unwrap_or(0);
    let map = |c: Option<usize>| c.map(to);
    let mut spec = spec.clone();
    spec.date = map(spec.date);
    spec.measure = map(spec.measure);
    spec.category = map(spec.category);
    spec.filters.iter_mut().for_each(|c| *c = to(*c));
    for k in &mut spec.kpis {
        match k {
            Kpi::Measure { col } | Kpi::PerRow { col } | Kpi::Distinct { col } => *col = to(*col),
            Kpi::Rows => {}
        }
    }
    for c in &mut spec.charts {
        c.x = map(c.x);
        c.y = map(c.y);
        c.split = map(c.split);
        c.cols.iter_mut().for_each(|i| *i = to(*i));
    }
    let columns = used
        .iter()
        .map(|&i| {
            let mut column = data.columns[i].clone();
            // IDs are only ever counted, so their text stays out of the file.
            if column.kind == Kind::Id {
                if let Values::Cat { words, .. } = &mut column.data {
                    for w in words.iter_mut().filter(|w| w.as_str() != BLANK) {
                        w.clear();
                    }
                }
            }
            column
        })
        .collect();
    (Dataset { rows: data.rows, columns }, spec)
}

/// JSON that is safe inside a `<script>` element.
pub fn script_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("plain data serialises").replace('<', "\\u003c")
}

/// Fills the template built by `ui/build-export.mjs` with the dashboard's data.
pub fn page<A: Serialize>(template: &str, data: &Dataset, spec: &Spec, assumptions: &[A], theme: Option<&Resolved>) -> String {
    let (dataset, spec) = used_only(data, spec);
    template.replacen(PLACEHOLDER, &script_json(&Payload { dataset, spec, assumptions, theme }), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_used_columns_and_escapes_markup() {
        let cat = |name: &str, kind, word: &str| Column {
            name: name.into(),
            kind,
            agg: Agg::Sum,
            currency: String::new(),
            owner: Vec::new(),
            data: Values::Cat { words: vec![word.into()], codes: vec![0] },
        };
        let data = Dataset {
            rows: 1,
            columns: vec![cat("Secret", Kind::Category, "hidden"), cat("City", Kind::Category, "</script><b>"), cat("Order", Kind::Id, "A-1")],
        };
        let spec = Spec { filters: vec![1], kpis: vec![Kpi::Distinct { col: 2 }], ..Spec::default() };
        let html = page::<String>("<script type=\"application/json\">__SHEETDASH_DATA__</script>", &data, &spec, &[], None);
        assert!(!html.contains("hidden"), "unused columns are left out");
        assert!(!html.contains("A-1"), "ID text is left out");
        assert_eq!(html.matches("</script>").count(), 1, "cell text cannot close the script");
        assert!(html.contains("\\u003c/script>"));
    }
}
