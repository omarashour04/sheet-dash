//! The whole pipeline against the files in `testdata/` and the answers written beside them.

use serde_json::Value;
use sheetdash_core::*;
use std::path::PathBuf;

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("testdata").join(name)
}

fn answers(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(data(&format!("{name}.json"))).unwrap()).unwrap()
}

fn run(file: &str) -> Analysis {
    analyze(&open(&data(file)).unwrap_or_else(|e| panic!("{file}: {e}")), &Options::default()).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn column<'a>(a: &'a Analysis, name: &str) -> (usize, &'a Column) {
    a.dataset.columns.iter().enumerate().find(|(_, c)| c.name == name).unwrap_or_else(|| panic!("no column {name}"))
}

fn total(c: &Column) -> f64 {
    c.nums().iter().filter(|v| v.is_finite()).sum()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

/// Headers, types, row count and every expected total.
fn check(file: &str, name: &str) -> (Analysis, Value) {
    let a = run(file);
    let want = answers(name);
    assert_eq!(a.dataset.rows as u64, want["rows"].as_u64().unwrap(), "{file}: rows");
    let names: Vec<&str> = a.columns.iter().map(|c| c.name.as_str()).collect();
    let wanted: Vec<&str> = want["columns"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(names, wanted, "{file}: headers");
    for (column_name, kind) in want["kinds"].as_object().unwrap() {
        let kind: Kind = serde_json::from_value(kind.clone()).unwrap();
        assert_eq!(column(&a, column_name).1.kind, kind, "{file}: type of {column_name}");
    }
    for (column_name, sum) in want["sums"].as_object().into_iter().flatten() {
        let got = total(column(&a, column_name).1);
        assert!(close(got, sum.as_f64().unwrap()), "{file}: total of {column_name} is {got}, want {sum}");
    }
    for (column_name, mean) in want["averages"].as_object().into_iter().flatten() {
        let c = column(&a, column_name).1;
        let got = total(c) / c.nums().iter().filter(|v| v.is_finite()).count() as f64;
        assert!(close(got, mean.as_f64().unwrap()), "{file}: average of {column_name} is {got}, want {mean}");
    }
    if let Some(group) = want.get("groups") {
        let (col, c) = column(&a, group["column"].as_str().unwrap());
        let code = c.cats().0.iter().position(|w| w == group["value"].as_str().unwrap()).unwrap() as u32;
        let filters = Filters { dates: None, cats: vec![CatFilter { col, codes: vec![code] }] };
        let view = query(&a.dataset, &a.spec, &filters);
        let main = view.kpis[0].value.unwrap();
        assert!(close(main, group["sum"].as_f64().unwrap()), "{file}: filtered total is {main}, want {}", group["sum"]);
    }
    if let Some(currency) = want.get("currency") {
        let money = &a.dataset.columns[a.spec.measure.filter(|&m| a.dataset.columns[m].kind == Kind::Money).unwrap_or_else(|| {
            a.dataset.columns.iter().position(|c| c.kind == Kind::Money).unwrap()
        })];
        assert_eq!(money.currency, currency.as_str().unwrap(), "{file}: currency");
    }
    (a, want)
}

#[test]
fn clean_sales() {
    let (a, want) = check("clean_sales.xlsx", "clean_sales");
    assert_eq!(a.spec.measure, Some(column(&a, "Amount").0));
    assert_eq!(a.spec.date, Some(0));
    assert_eq!(a.spec.step, Some(Step::Month));
    let view = query(&a.dataset, &a.spec, &Filters::default());
    assert!((3..=5).contains(&view.kpis.len()), "{} key numbers", view.kpis.len());
    assert!((4..=6).contains(&view.charts.len()), "{} charts", view.charts.len());
    assert!((2..=4).contains(&(view.filters.len() + usize::from(view.date.is_some()))));
    assert!((3..=5).contains(&view.insights.len()));
    let january = Filters { dates: Some([dates::days(2025, 1, 1), dates::days(2025, 1, 31)]), cats: Vec::new() };
    let filtered = query(&a.dataset, &a.spec, &january);
    assert!(close(filtered.kpis[0].value.unwrap(), want["january"].as_f64().unwrap()));
}

/// Filtered parts must add up to the whole, on every category filter and every month.
#[test]
fn parts_add_up_to_the_whole() {
    for file in ["clean_sales.xlsx", "messy_sales.xlsx", "arabic_sales.csv", "expenses.csv", "catalog.xlsx"] {
        let a = run(file);
        let whole = query(&a.dataset, &a.spec, &Filters::default());
        let main = whole.kpis[0].value.unwrap();
        for f in &whole.filters {
            let parts: f64 = f
                .options
                .iter()
                .map(|o| {
                    let filters = Filters { dates: None, cats: vec![CatFilter { col: f.col, codes: vec![o.code] }] };
                    query(&a.dataset, &a.spec, &filters).kpis[0].value.unwrap_or(0.0)
                })
                .sum();
            assert!(close(parts, main), "{file}: {} adds to {parts}, not {main}", f.name);
        }
        for chart in &whole.charts {
            // Every chart that splits the main total must show all of it.
            if matches!(chart.kind, ChartKind::Trend | ChartKind::Bars | ChartKind::Donut | ChartKind::Weekday) && chart.title.replace(['\u{2068}', '\u{2069}'], "").starts_with(&a.dataset.columns[a.spec.measure.unwrap()].name) {
                let shown: f64 = chart.series[0].values.iter().flatten().sum();
                assert!(close(shown, main), "{file}: {} shows {shown}, not {main}", chart.title);
            }
            if chart.kind == ChartKind::Stacked {
                let shown: f64 = chart.series.iter().flat_map(|s| s.values.iter().flatten()).sum();
                assert!(close(shown, main), "{file}: {} stacks to {shown}, not {main}", chart.title);
            }
        }
    }
}

#[test]
fn a_chart_keeps_its_other_bars_when_filtered() {
    let a = run("clean_sales.xlsx");
    let (col, _) = column(&a, "Product");
    let all = query(&a.dataset, &a.spec, &Filters::default());
    let filtered = query(&a.dataset, &a.spec, &Filters { dates: None, cats: vec![CatFilter { col, codes: vec![0] }] });
    let bars = |v: &View| v.charts.iter().find(|c| c.col == Some(col) && c.kind == ChartKind::Bars).map(|c| (c.items.len(), c.items.iter().filter(|i| i.selected).count())).unwrap();
    assert_eq!(bars(&all), (8, 0));
    assert_eq!(bars(&filtered), (8, 1));
    assert!(filtered.rows < all.rows);
}

#[test]
fn messy_sales() {
    let (a, want) = check("messy_sales.xlsx", "messy_sales");
    assert_eq!(a.table.sheet, want["sheet"].as_str().unwrap());
    assert_eq!(a.table.header_row as u64, want["header_row"].as_u64().unwrap());
    let totals = a.assumptions.iter().find(|x| x.id == "totals").unwrap();
    assert!(totals.text.starts_with(&want["totals_removed"].to_string()), "{}", totals.text);
    // Three spellings of each city became one.
    let (_, city) = column(&a, "City");
    assert_eq!(city.cats().0.len() as u64, want["cities"].as_u64().unwrap());
    // A customer called "Total Energies" is not a total row.
    let (_, customer) = column(&a, "Customer");
    let (words, codes) = customer.cats();
    let energies = words.iter().position(|w| w == "Total Energies").expect("Total Energies survived") as u32;
    assert_eq!(codes.iter().filter(|&&c| c == energies).count() as u64, want["energies_rows"].as_u64().unwrap());
}

#[test]
fn totals_can_be_kept() {
    let book = open(&data("messy_sales.xlsx")).unwrap();
    let kept = analyze(&book, &Options { keep_totals: true, ..Options::default() }).unwrap();
    let want = answers("messy_sales");
    assert!(kept.dataset.rows as u64 > want["rows"].as_u64().unwrap());
}

#[test]
fn corrections_rebuild_without_rereading() {
    let book = open(&data("messy_sales.xlsx")).unwrap();
    let mut options = Options::default();
    options.kinds.insert("Units".into(), Kind::Category);
    options.aggs.insert("Amount".into(), Agg::Average);
    let a = analyze(&book, &options).unwrap();
    assert_eq!(column(&a, "Units").1.kind, Kind::Category);
    assert_eq!(column(&a, "Amount").1.agg, Agg::Average);
    let other = analyze(&book, &Options { sheet: Some(0), header_row: Some(0), ..Options::default() }).unwrap();
    assert_eq!(other.table.sheet, "Read me");
    assert_eq!(other.table.header_row, 0);
}

#[test]
fn arabic_sales() {
    let (a, want) = check("arabic_sales.csv", "arabic_sales");
    assert_eq!(a.spec.rtl, want["rtl"].as_bool().unwrap());
    assert!(a.assumptions.iter().any(|x| x.id == "totals"));
}

#[test]
fn grades() {
    let (a, _) = check("grades.xlsx", "grades");
    let view = query(&a.dataset, &a.spec, &Filters::default());
    assert!(view.charts.iter().any(|c| c.kind == ChartKind::Compare));
    assert!(view.kpis.iter().all(|k| !k.label.starts_with("Total")), "scores are never summed");
}

#[test]
fn expenses() {
    let (a, want) = check("expenses.csv", "expenses");
    let note = a.assumptions.iter().find(|x| x.id == "currency-column").unwrap();
    assert!(note.text.contains(&format!("{} rows", want["left_out"])), "{}", note.text);
}

#[test]
fn catalog_without_dates() {
    let (a, _) = check("catalog.xlsx", "catalog");
    assert_eq!(a.spec.date, None);
    let view = query(&a.dataset, &a.spec, &Filters::default());
    assert!(view.date.is_none());
    assert!(view.charts.len() >= 3);
}

#[test]
fn old_xls_reads_like_the_xlsx() {
    let (a, b) = (run("old_format.xls"), run("clean_sales.xlsx"));
    assert_eq!(a.dataset.rows, b.dataset.rows);
    assert!(close(total(column(&a, "Amount").1), total(column(&b, "Amount").1)));
}

#[test]
fn bad_files_give_friendly_errors() {
    let error = |f: &str| open(&data(f)).and_then(|b| analyze(&b, &Options::default())).err().unwrap_or_else(|| panic!("{f} should fail"));
    assert!(matches!(error("empty.xlsx"), Error::Empty));
    assert!(matches!(error("empty.csv"), Error::Empty));
    assert!(matches!(error("broken.xlsx"), Error::Broken));
    assert!(matches!(error("password.xlsx"), Error::Password));
    assert!(matches!(error("nothing-here.xlsx"), Error::Missing));
    assert!(matches!(error("clean_sales.json"), Error::Unsupported(_)));
}

/// Damaged in any way, a file is refused or read, never a crash.
#[test]
fn damaged_files_never_crash() {
    let dir = std::env::temp_dir().join(format!("sheetdash-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["clean_sales.xlsx", "old_format.xls", "expenses.csv"] {
        let bytes = std::fs::read(data(name)).unwrap();
        let ext = name.rsplit('.').next().unwrap();
        for i in 1..24 {
            let mut broken = bytes.clone();
            if i % 2 == 0 {
                broken.truncate(bytes.len() * i / 24);
            } else {
                for k in 0..200 {
                    let at = (bytes.len() * i / 24 + k * 37) % bytes.len();
                    broken[at] = broken[at].wrapping_mul(31).wrapping_add(k as u8);
                }
            }
            let path = dir.join(format!("{i}.{ext}"));
            std::fs::write(&path, &broken).unwrap();
            if let Ok(book) = open(&path) {
                if let Ok(a) = analyze(&book, &Options::default()) {
                    query(&a.dataset, &a.spec, &Filters::default());
                }
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Looking at a file must leave it exactly as it was.
#[test]
fn source_is_never_modified() {
    let path = data("messy_sales.xlsx");
    let before = (std::fs::read(&path).unwrap(), std::fs::metadata(&path).unwrap().modified().unwrap());
    let a = run("messy_sales.xlsx");
    query(&a.dataset, &a.spec, &Filters::default());
    assert_eq!(std::fs::read(&path).unwrap(), before.0);
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before.1);
}

/// A CSV written to a temporary file, opened and removed again.
fn csv(name: &str, text: &str) -> Book {
    let path = std::env::temp_dir().join(format!("sheetdash-{}-{name}.csv", std::process::id()));
    std::fs::write(&path, text).unwrap();
    let book = open(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    book
}

/// Sixty rows; `row` gets the row number.
fn rows(header: &str, row: impl Fn(usize) -> String) -> String {
    std::iter::once(header.to_string()).chain((0..60).map(row)).collect::<Vec<_>>().join("\n")
}

fn ids(a: &Analysis) -> Vec<&str> {
    a.questions.iter().map(|q| q.id.as_str()).collect()
}

#[test]
fn every_file_is_asked_about_and_clear_ones_only_the_basics() {
    for file in ["clean_sales.xlsx", "messy_sales.xlsx", "arabic_sales.csv", "grades.xlsx", "expenses.csv", "catalog.xlsx"] {
        let a = run(file);
        assert!(!a.questions.is_empty(), "{file} asks nothing");
        assert!(ids(&a).iter().all(|q| ["main", "by"].contains(q)), "{file}: {:?}", ids(&a));
    }
}

#[test]
fn amounts_for_one_unit_are_not_added_up() {
    let text = rows("Date,Product,Units,Unit Cost,Closing Stock,Hourly Wage", |i| {
        format!("2025-{:02}-{:02},P{},{},{}.5,{},{}", i % 12 + 1, i % 28 + 1, i % 3, i % 9 + 1, 50 + i % 40, 200 + i * 3, 40 + i % 30)
    });
    let a = analyze(&csv("units", &text), &Options::default()).unwrap();
    assert_eq!(a.measures[0], "Units");
    for name in ["Unit Cost", "Closing Stock", "Hourly Wage"] {
        assert_eq!(column(&a, name).1.agg, Agg::Average, "{name}");
    }
    assert!(a.assumptions.iter().any(|x| x.id == "agg:Closing Stock"));
}

#[test]
fn an_answer_settles_its_question() {
    let text = rows("Date,Branch,Revenue,Total Sales,Net", |i| {
        format!("{}/{}/2025,B{},{},{},{}", i * 7 % 12 + 1, i * 5 % 12 + 1, i % 3, 100 + i * 37 % 800, 90 + i * 53 % 800, 5 + i % 40)
    });
    let book = csv("doubt", &text);
    let mut options = Options::default();
    let first = analyze(&book, &options).unwrap();
    assert_eq!(ids(&first), ["date:Date", "main", "agg:Net"]);
    assert!(first.questions.iter().all(|q| !q.answered));
    assert!(first.questions.iter().all(|q| q.choices.iter().filter(|c| c.guess).count() == 1), "one guess each");

    // The second choice each time, so every answer changes something.
    for q in &first.questions {
        let set = q.choices[1].set.clone();
        options.kinds.extend(set.kinds);
        options.aggs.extend(set.aggs);
        options.date_orders.extend(set.date_orders);
        options.main = set.main.or(options.main);
    }
    let after = analyze(&book, &options).unwrap();
    // The basics are always asked, with the last answer chosen.
    assert_eq!(ids(&after), ["main"]);
    assert!(after.questions[0].answered && after.questions[0].choices[0].guess);
    assert_eq!(after.measures[0], "Total Sales");
    assert_eq!(column(&after, "Net").1.agg, Agg::Average);
    assert_ne!(column(&first, "Date").1.dates(), column(&after, "Date").1.dates());

    // Agreeing with a guess settles it too.
    options.aggs.insert("Net".into(), Agg::Sum);
    assert_eq!(ids(&analyze(&book, &options).unwrap()), ["main"]);
}

#[test]
fn the_chosen_group_comes_first() {
    let book = open(&data("clean_sales.xlsx")).unwrap();
    let first = analyze(&book, &Options::default()).unwrap();
    let by = first.questions.iter().find(|q| q.id == "by").unwrap();
    let set = by.choices[1].set.clone();
    let wanted = set.by.clone().unwrap();
    let after = analyze(&book, &set).unwrap();
    assert_eq!(after.dataset.columns[after.spec.category.unwrap()].name, wanted);
}

#[test]
fn a_file_with_one_number_is_still_asked_about() {
    let a = analyze(&csv("single", &rows("Date,Amount", |i| format!("2025-01-{:02},{}", i % 28 + 1, 100 + i))), &Options::default()).unwrap();
    assert_eq!(ids(&a), ["agg:Amount"]);
}

#[test]
fn months_side_by_side_get_one_question() {
    let text = rows("Shop,Jan,Feb,Mar", |i| format!("S{},{},{},{}", i % 7, 200 + i * 7, 210 + i * 5, 190 + i * 6));
    let a = analyze(&csv("months", &text), &Options::default()).unwrap();
    assert_eq!(ids(&a), ["main", "agg:Jan"]);
    assert_eq!(a.questions[1].choices[0].set.aggs.len(), 3);
}

#[test]
fn corrections_are_remembered_for_the_same_columns() {
    let home = std::env::temp_dir().join(format!("sheetdash-memory-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let book = open(&data("messy_sales.xlsx")).unwrap();
    let key = memory::key(&analyze(&book, &Options::default()).unwrap());
    assert!(memory::recall(&home, &key, &book).is_none());

    let options = Options { sheet: Some(0), main: Some("Units".into()), ..Options::default() };
    memory::remember(&home, &key, &book, &options).unwrap();
    assert_eq!(memory::recall(&home, &key, &book), Some(options.clone()));
    assert!(memory::recall(&home, &["Other".into()], &book).is_none());
    // The chosen sheet isn't in this file.
    assert!(memory::recall(&home, &key, &open(&data("clean_sales.xlsx")).unwrap()).is_none());

    memory::remember(&home, &key, &book, &Options::default()).unwrap();
    assert!(memory::recall(&home, &key, &book).is_none());
    std::fs::write(home.join("corrections.json"), "{").unwrap();
    assert!(memory::recall(&home, &key, &book).is_none(), "a damaged file is ignored");
    memory::remember(&home, &key, &book, &options).unwrap();
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn subtotals_without_a_label_are_found_and_asked_about() {
    let text = "Branch,Sales,Cost\nA,100,60\nB,250,90\nArea 1,350,150\nC,300,80\nD,410,75\nArea 2,710,155\n";
    let book = csv("unnamed", text);
    let a = analyze(&book, &Options::default()).unwrap();
    assert_eq!((a.dataset.rows, total(column(&a, "Sales").1)), (4, 1060.0));
    let q = a.questions.iter().find(|q| q.id == "totals").expect("asks about them");
    let kept = analyze(&book, &q.choices[1].set).unwrap();
    assert_eq!(kept.dataset.rows, 6);
    assert!(!ids(&kept).contains(&"totals"));

    // Small numbers often add up by chance.
    let chance = analyze(&csv("chance", "Item,Units\na,1\nb,2\nc,3\nd,2\ne,2\nf,4\ng,1\nh,5\n"), &Options::default()).unwrap();
    assert_eq!(chance.dataset.rows, 8);
}

#[test]
fn a_header_with_nothing_under_it_is_named() {
    let a = analyze(&csv("hollow", "Item,Qty,Total\na,1,\nb,2,\nc,4,\n"), &Options::default()).unwrap();
    assert!(a.assumptions.iter().any(|x| x.id == "empty" && x.text.contains("Total")));
}

/// A workbook with these sheets. Rows are lines, cells are separated by commas.
fn workbook(name: &str, sheets: &[(&str, String)]) -> Book {
    let mut book = rust_xlsxwriter::Workbook::new();
    for (title, text) in sheets {
        let sheet = book.add_worksheet().set_name(*title).unwrap();
        for (r, line) in text.lines().enumerate() {
            for (c, cell) in line.split(',').enumerate().filter(|(_, c)| !c.is_empty()) {
                match cell.parse::<f64>() {
                    Ok(v) => sheet.write_number(r as u32, c as u16, v).unwrap(),
                    Err(_) => sheet.write_string(r as u32, c as u16, cell).unwrap(),
                };
            }
        }
    }
    let path = std::env::temp_dir().join(format!("sheetdash-{name}-{}.xlsx", std::process::id()));
    book.save(&path).unwrap();
    let read = open(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    read
}

#[test]
fn a_customers_own_number_counts_once_whatever_the_filter() {
    let orders = rows("Customer ID,Branch,Amount", |i| format!("C{},{},{}", i % 4, ["Cairo", "Giza", "Luxor"][i % 3], 10 + i));
    let customers = "Customer ID,Tier,Credit limit\nC0,Gold,1000\nC1,Gold,200\nC2,Silver,30\nC3,Silver,4\nC9,Silver,50000\n";
    let book = workbook("owned", &[("Orders", orders), ("Customers", customers.into())]);
    let options = Options { main: Some("Credit limit".into()), aggs: [("Credit limit".to_string(), Agg::Sum)].into(), ..Options::default() };
    let a = analyze(&book, &options).unwrap();
    assert_eq!(a.table.sheet, "Orders + Customers");
    let shown = |filters: &Filters| query(&a.dataset, &a.spec, filters).kpis[0].value;
    // Every customer who ordered, and nobody who didn't.
    assert_eq!(shown(&Filters::default()), Some(1234.0));
    let (tier, column) = column(&a, "Tier");
    let gold = column.cats().0.iter().position(|w| w == "Gold").unwrap() as u32;
    assert_eq!(shown(&Filters { dates: None, cats: vec![CatFilter { col: tier, codes: vec![gold] }] }), Some(1200.0));
    // The exported page calculates from this same data, so it must carry whose number it is.
    let (kept, _) = sheetdash_core::export::used_only(&a.dataset, &a.spec);
    assert!(kept.columns.iter().any(|c| c.name == "Credit limit" && c.owner.len() == kept.rows));
}

#[test]
fn quantity_and_price_are_only_multiplied_when_asked() {
    let text = rows("Item,Quantity,Unit price", |i| format!("I{},{},{}", i % 5, i % 7 + 1, i % 3 + 10));
    let worth: f64 = (0..text.lines().count() - 1).map(|i| ((i % 7 + 1) * (i % 3 + 10)) as f64).sum();
    let book = csv("worth", &text);
    let first = analyze(&book, &Options::default()).unwrap();
    assert_eq!(ids(&first), ["multiply"]);
    assert!(first.questions[0].choices[0].guess && first.questions[0].choices[0].set.multiply == Some(false));
    assert!(!first.columns.iter().any(|c| c.name.contains('×')));

    let yes = analyze(&book, &first.questions[0].choices[1].set).unwrap();
    assert!(close(total(column(&yes, "Quantity × Unit price").1), worth));
    assert_eq!(yes.spec.measure, Some(column(&yes, "Quantity × Unit price").0));
    assert!(!ids(&yes).contains(&"multiply"));

    // A sheet that already says what each row is worth has nothing to work out.
    let full = rows("Item,Quantity,Unit price,Amount", |i| format!("I{},{},{},{}", i % 5, i % 7 + 1, 10, 20 + i));
    assert!(!ids(&analyze(&csv("full", &full), &Options::default()).unwrap()).contains(&"multiply"));
}
