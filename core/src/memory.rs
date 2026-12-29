//! Remembers corrections on this PC, so next month's file with the same columns needs none.
//! Only headers, sheet names and the choices are kept, never the data.

use crate::analyze::{Analysis, Options};
use crate::custom;
use crate::model::{Chart, Dataset, Spec};
use crate::query::OVERALL;
use crate::read::Book;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// The oldest are dropped beyond this.
const MOST: usize = 200;

#[derive(Serialize, Deserialize)]
struct Record {
    /// The headers as first read, before any correction.
    columns: Vec<String>,
    /// A chosen sheet goes by name, as its place can change.
    sheet: Option<String>,
    options: Options,
}

fn file(home: &Path) -> PathBuf {
    home.join("corrections.json")
}

/// A missing or damaged file is the same as remembering nothing.
fn all(home: &Path) -> Vec<Record> {
    fs::read_to_string(file(home)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// What identifies files of the same sort. Takes an analysis made without corrections.
pub fn key(first: &Analysis) -> Vec<String> {
    first.columns.iter().map(|c| c.name.clone()).collect()
}

pub fn recall(home: &Path, key: &[String], book: &Book) -> Option<Options> {
    let record = all(home).into_iter().find(|r| r.columns == key)?;
    let mut options = record.options;
    if options.sheet.is_some() {
        // Without that sheet, the other corrections are about columns this file doesn't have.
        let name = record.sheet?;
        options.sheet = Some(book.sheets.iter().position(|s| s.name == name)?);
    }
    Some(options)
}

/// Saves the corrections, or forgets them when there are none left.
pub fn remember(home: &Path, key: &[String], book: &Book, options: &Options) -> Result<(), String> {
    let mut records = all(home);
    let known = records.len();
    records.retain(|r| r.columns != key);
    if *options != Options::default() {
        let sheet = options.sheet.and_then(|i| book.sheets.get(i)).map(|s| s.name.clone());
        records.push(Record { columns: key.to_vec(), sheet, options: options.clone() });
    } else if records.len() == known {
        return Ok(());
    }
    let extra = records.len().saturating_sub(MOST);
    records.drain(..extra);
    let json = serde_json::to_string(&records).map_err(|e| e.to_string())?;
    write(home, &file(home), json).map_err(|e| format!("Your corrections couldn't be saved for next time: {e}"))
}

/// Written beside the old one first, so a crash can't leave half a file.
fn write(home: &Path, to: &Path, json: String) -> std::io::Result<()> {
    let new = to.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir_all(home).and_then(|()| fs::write(&new, json)).and_then(|()| fs::rename(&new, to))
}

/// A chart the user shaped. Columns are kept by name, as their places can change.
#[derive(Serialize, Deserialize)]
struct Shaped {
    chart: Chart,
    x: Option<String>,
    y: Option<String>,
    split: Option<String>,
    cols: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Layout {
    columns: Vec<String>,
    charts: Vec<Shaped>,
}

fn layouts(home: &Path) -> Vec<Layout> {
    fs::read_to_string(home.join("charts.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Saves how the charts were arranged for files with these columns; `None` goes back to automatic.
pub fn remember_charts(home: &Path, key: &[String], data: &Dataset, charts: Option<&[Chart]>) -> Result<(), String> {
    let mut all = layouts(home);
    let known = all.len();
    all.retain(|l| l.columns != key);
    let name = |i: usize| data.columns.get(i).map(|c| c.name.clone());
    if let Some(charts) = charts {
        let charts = charts
            .iter()
            .map(|c| Shaped { chart: c.clone(), x: c.x.and_then(name), y: c.y.and_then(name), split: c.split.and_then(name), cols: c.cols.iter().filter_map(|&i| name(i)).collect() })
            .collect();
        all.push(Layout { columns: key.to_vec(), charts });
    } else if all.len() == known {
        return Ok(());
    }
    let extra = all.len().saturating_sub(MOST);
    all.drain(..extra);
    let json = serde_json::to_string(&all).map_err(|e| e.to_string())?;
    write(home, &home.join("charts.json"), json).map_err(|e| format!("Your charts couldn't be saved for next time: {e}"))
}

/// The saved arrangement, without any chart whose columns this file no longer has.
pub fn recall_charts(home: &Path, key: &[String], data: &Dataset, spec: &Spec) -> Option<Vec<Chart>> {
    let layout = layouts(home).into_iter().find(|l| l.columns == key)?;
    let find = |wanted: &str| {
        // The column sheet-dash works out is named in the dashboard's language.
        data.columns.iter().position(|c| c.name == wanted || (OVERALL.contains(&wanted) && OVERALL.contains(&c.name.as_str())))
    };
    let charts = layout.charts.into_iter().filter_map(|s| {
        let at = |name: &Option<String>| match name {
            Some(n) => find(n).map(Some),
            None => Some(None),
        };
        let mut chart = s.chart;
        (chart.x, chart.y, chart.split) = (at(&s.x)?, at(&s.y)?, at(&s.split)?);
        chart.cols = s.cols.iter().map(|n| find(n)).collect::<Option<_>>()?;
        custom::check(data, spec, &chart).ok()
    });
    Some(charts.collect())
}

/// What `forget_all` removed, so that it can be put back.
pub struct Forgotten(Vec<(&'static str, String)>);

/// Forgets every saved correction and chart arrangement.
pub fn forget_all(home: &Path) -> Result<Forgotten, String> {
    let mut taken = Forgotten(Vec::new());
    for name in ["corrections.json", "charts.json"] {
        let path = home.join(name);
        if let Ok(text) = fs::read_to_string(&path) {
            taken.0.push((name, text));
        }
        match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("Couldn't forget: {e}")),
            _ => {}
        }
    }
    Ok(taken)
}

/// Puts back what was forgotten.
pub fn restore(home: &Path, forgotten: &Forgotten) -> Result<(), String> {
    for (name, text) in &forgotten.0 {
        write(home, &home.join(name), text.clone()).map_err(|e| format!("Couldn't put it back: {e}"))?;
    }
    Ok(())
}

/// How many kinds of file something is remembered for.
pub fn count(home: &Path) -> usize {
    let mut keys: Vec<Vec<String>> = all(home).into_iter().map(|r| r.columns).chain(layouts(home).into_iter().map(|l| l.columns)).collect();
    keys.sort();
    keys.dedup();
    keys.len()
}
