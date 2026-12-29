//! The dashboard as an Excel workbook: a summary, one sheet per chart with a real Excel chart, and
//! the rows behind them. Every number comes from `query`; nothing is worked out here.

use rust_xlsxwriter::{Chart, ChartSolidFill, ChartType, Color, ExcelDateTime, Format, Workbook, Worksheet, XlsxError};
use sheetdash_core::{dates, export, Assumption, ChartKind, ChartView, Dataset, Lang, Spec, Style, Unit, Values, View, BLANK, NO_DATE};
use std::path::Path;

/// Excel's own limit, less the header row.
const MOST_ROWS: usize = 1_048_575;

/// Names lose the invisible marks that keep the two scripts in order on screen.
fn plain(text: &str) -> String {
    text.replace(['\u{2066}', '\u{2068}', '\u{2069}'], "")
}

/// The format for a set of values: decimals only when one of them has some, else Excel leaves a dot.
fn number_format(unit: &Unit, values: impl IntoIterator<Item = f64>) -> Format {
    let whole = values.into_iter().all(|v| !v.is_finite() || (v * 100.0).round() % 100.0 == 0.0);
    let digits = if whole { "#,##0" } else { "#,##0.00" };
    let pattern = if unit.percent {
        format!(r#"{digits}"%""#)
    } else if unit.currency.is_empty() {
        digits.to_string()
    } else {
        format!(r#""{}" {digits}"#, unit.currency.replace('"', ""))
    };
    Format::new().set_num_format(pattern)
}

/// A sheet name Excel accepts: short, without the characters it reserves, and unused.
fn sheet_name(wanted: &str, used: &mut Vec<String>) -> String {
    let clean: String = plain(wanted).chars().map(|c| if "[]:*?/\\'".contains(c) { ' ' } else { c }).take(31).collect();
    let clean = clean.trim().to_string();
    let base = if clean.is_empty() { "Sheet".to_string() } else { clean };
    let name = std::iter::once(base.clone()).chain((2..).map(|n| format!("{} {n}", base.chars().take(27).collect::<String>()))).find(|n| !used.iter().any(|u| u.eq_ignore_ascii_case(n))).unwrap_or(base);
    used.push(name.clone());
    name
}

fn colour(hex: &str) -> Color {
    Color::RGB(u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x3D66B0))
}

fn put(sheet: &mut Worksheet, row: u32, col: u16, value: Option<f64>, format: &Format) -> Result<(), XlsxError> {
    if let Some(v) = value.filter(|v| v.is_finite()) {
        sheet.write_number_with_format(row, col, v, format)?;
    }
    Ok(())
}

fn summary(sheet: &mut Worksheet, spec: &Spec, view: &View, assumptions: &[Assumption]) -> Result<(), XlsxError> {
    let lang = spec.lang;
    let bold = Format::new().set_bold();
    let title = Format::new().set_bold().set_font_size(16);
    sheet.write_string_with_format(0, 0, &spec.title, &title)?;
    let mut row = 2;
    for k in &view.kpis {
        sheet.write_string(row, 0, plain(&k.label))?;
        put(sheet, row, 1, k.value, &number_format(&k.unit, k.value))?;
        row += 1;
    }
    let lists = [
        (lang.pick("What stands out", "أبرز الملاحظات"), view.insights.iter().map(|s| plain(s)).collect::<Vec<_>>()),
        (lang.pick("What I assumed", "ما افترضته"), assumptions.iter().map(|a| plain(&a.text)).collect()),
    ];
    for (heading, lines) in lists {
        if lines.is_empty() {
            continue;
        }
        row += 1;
        sheet.write_string_with_format(row, 0, heading, &bold)?;
        for line in lines {
            row += 1;
            sheet.write_string(row, 0, line)?;
        }
        row += 1;
    }
    sheet.set_column_width(0, 46)?;
    sheet.set_column_width(1, 20)?;
    Ok(())
}

fn chart_type(view: &ChartView) -> ChartType {
    let stacked = view.kind == ChartKind::Stacked;
    match view.style {
        Style::Columns if stacked => ChartType::ColumnStacked,
        Style::Columns => ChartType::Column,
        Style::Bars => ChartType::Bar,
        Style::Line => ChartType::Line,
        Style::Area if stacked => ChartType::AreaStacked,
        Style::Area => ChartType::Area,
        Style::Donut => ChartType::Doughnut,
        Style::Pie => ChartType::Pie,
        Style::Dots => ChartType::Scatter,
    }
}

fn chart_sheet(sheet: &mut Worksheet, name: &str, view: &ChartView, lang: Lang, colours: &[String]) -> Result<(), XlsxError> {
    let bold = Format::new().set_bold();
    let format = number_format(&view.unit, view.series.iter().flat_map(|s| s.values.iter().flatten().copied()).chain(view.points.iter().map(|p| p[1])));
    let scatter = view.kind == ChartKind::Scatter;
    let (rows, columns);
    if scatter {
        sheet.write_string_with_format(0, 0, &view.x_name, &bold)?;
        sheet.write_string_with_format(0, 1, &view.y_name, &bold)?;
        let x_format = number_format(&view.x_unit, view.points.iter().map(|p| p[0]));
        for (i, [x, y]) in view.points.iter().enumerate() {
            put(sheet, i as u32 + 1, 0, Some(*x), &x_format)?;
            put(sheet, i as u32 + 1, 1, Some(*y), &format)?;
        }
        (rows, columns) = (view.points.len() as u32, 1);
    } else {
        let first = if view.x_name.is_empty() { lang.pick("Period", "الفترة") } else { &view.x_name };
        sheet.write_string_with_format(0, 0, first, &bold)?;
        for (j, series) in view.series.iter().enumerate() {
            let col = j as u16 + 1;
            sheet.write_string_with_format(0, col, plain(&series.name), &bold)?;
            for (i, value) in series.values.iter().enumerate() {
                put(sheet, i as u32 + 1, col, *value, &format)?;
            }
        }
        for (i, item) in view.items.iter().enumerate() {
            sheet.write_string(i as u32 + 1, 0, plain(&item.label))?;
        }
        (rows, columns) = (view.items.len() as u32, view.series.len() as u16);
    }
    sheet.set_column_width(0, 24)?;
    for col in 1..=columns {
        sheet.set_column_width(col, 18)?;
    }
    if rows == 0 || columns == 0 {
        return Ok(());
    }

    let mut chart = Chart::new(chart_type(view));
    for j in 0..columns {
        let col = if scatter { 1 } else { j + 1 };
        let slot = if view.kind == ChartKind::Stacked { view.series[j as usize].color } else { view.color.unwrap_or(0) };
        let fill = colour(colours.get(slot).map_or("#596970", String::as_str));
        let series = chart.add_series();
        series.set_categories((name, 1, 0, rows, 0)).set_values((name, 1, col, rows, col)).set_name((name, 0, col));
        // A round chart colours its slices itself.
        if !matches!(view.style, Style::Donut | Style::Pie) {
            series.set_format(rust_xlsxwriter::ChartFormat::new().set_solid_fill(ChartSolidFill::new().set_color(fill)));
        }
    }
    chart.title().set_name(&plain(&view.title));
    if columns == 1 && !matches!(view.style, Style::Donut | Style::Pie) {
        chart.legend().set_hidden();
    }
    chart.set_width(640).set_height(360);
    sheet.insert_chart(1, columns + 2, &chart)?;
    Ok(())
}

fn data_sheet(sheet: &mut Worksheet, data: &Dataset, lang: Lang) -> Result<(), XlsxError> {
    let bold = Format::new().set_bold();
    let date = Format::new().set_num_format("yyyy-mm-dd");
    let rows = data.rows.min(MOST_ROWS);
    let mut col = 0u16;
    for column in &data.columns {
        // Free text is not part of the dashboard, so it isn't carried over.
        if matches!(column.data, Values::Text) {
            continue;
        }
        // A customer's own number is on every one of their rows, so adding this column up would be wrong.
        let name = match lang {
            _ if column.owner.is_empty() => column.name.clone(),
            Lang::En => format!("{} (repeated, don't add up)", column.name),
            Lang::Ar => format!("{} (مكرر، لا تجمعه)", column.name),
        };
        sheet.write_string_with_format(0, col, name, &bold)?;
        match &column.data {
            Values::Num(values) => {
                let format = number_format(&column.unit(), values.iter().copied());
                for (i, v) in values.iter().take(rows).enumerate() {
                    put(sheet, i as u32 + 1, col, Some(*v), &format)?;
                }
            }
            Values::Date(days) => {
                for (i, &d) in days.iter().take(rows).enumerate().filter(|(_, &d)| d != NO_DATE) {
                    let (y, m, d) = dates::civil(d);
                    if (1900..=9999).contains(&y) {
                        sheet.write_datetime_with_format(i as u32 + 1, col, &ExcelDateTime::from_ymd(y as u16, m as u8, d as u8)?, &date)?;
                    }
                }
            }
            Values::Cat { words, codes } => {
                for (i, &code) in codes.iter().take(rows).enumerate() {
                    if let Some(word) = words.get(code as usize).filter(|w| *w != BLANK && !w.is_empty()) {
                        sheet.write_string(i as u32 + 1, col, word)?;
                    }
                }
            }
            Values::Text => {}
        }
        sheet.set_column_width(col, 18)?;
        col += 1;
    }
    sheet.set_freeze_panes(1, 0)?;
    Ok(())
}

pub fn write(target: &Path, data: &Dataset, spec: &Spec, view: &View, assumptions: &[Assumption], colours: &[String]) -> Result<(), String> {
    let lang = spec.lang;
    let build = || -> Result<(), XlsxError> {
        let mut book = Workbook::new();
        let mut used = Vec::new();
        let sheet = book.add_worksheet().set_right_to_left(spec.rtl);
        sheet.set_name(sheet_name(lang.pick("Summary", "الملخص"), &mut used))?;
        summary(sheet, spec, view, assumptions)?;
        for chart in &view.charts {
            let name = sheet_name(&chart.title, &mut used);
            let sheet = book.add_worksheet().set_right_to_left(spec.rtl);
            sheet.set_name(&name)?;
            chart_sheet(sheet, &name, chart, lang, colours)?;
        }
        let (rows, _) = export::used_only(data, spec);
        let sheet = book.add_worksheet().set_right_to_left(spec.rtl);
        sheet.set_name(sheet_name(lang.pick("Data", "البيانات"), &mut used))?;
        data_sheet(sheet, &rows, lang)?;
        book.save(target)
    };
    build().map_err(|e| format!("{} {e}", lang.pick("Couldn't save the file:", "تعذّر حفظ الملف:")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheetdash_core::{analyze, open, query, Filters, Options};

    #[test]
    fn a_looked_up_number_is_marked_as_repeated() {
        let path = |what: &str| std::env::temp_dir().join(format!("sheetdash-excel-{what}-{}.xlsx", std::process::id()));
        let (source, saved) = (path("in"), path("out"));
        let mut book = Workbook::new();
        let orders = book.add_worksheet().set_name("Orders").unwrap();
        orders.write_row(0, 0, ["Customer ID", "Amount"]).unwrap();
        for i in 0..40u32 {
            orders.write_string(i + 1, 0, format!("C{}", i % 4)).unwrap();
            orders.write_number(i + 1, 1, 10 + i).unwrap();
        }
        let customers = book.add_worksheet().set_name("Customers").unwrap();
        customers.write_row(0, 0, ["Customer ID", "City", "Credit limit"]).unwrap();
        for i in 0..4u32 {
            customers.write_row(i + 1, 0, [format!("C{i}"), format!("City {}", i % 2)]).unwrap();
            customers.write_number(i + 1, 2, 100 * (i + 1)).unwrap();
        }
        book.save(&source).unwrap();

        let a = analyze(&open(&source).unwrap(), &Options::default()).unwrap();
        let view = query(&a.dataset, &a.spec, &Filters::default());
        write(&saved, &a.dataset, &a.spec, &view, &a.assumptions, &[]).unwrap();
        let read = open(&saved).unwrap();
        [&source, &saved].into_iter().for_each(|p| std::fs::remove_file(p).unwrap());

        let data = read.sheets.iter().find(|s| s.name == "Data").unwrap();
        assert_eq!(data.rows.len(), 41);
        let header = format!("{:?}", data.rows[0]);
        assert!(header.contains("Credit limit (repeated, don't add up)") && header.contains("\"Amount\""), "{header}");
    }
}
