//! Remembers corrections on this PC, so next month's file with the same columns needs none.
//! Only headers, sheet names and the choices are kept, never the data.

use crate::analyze::{Analysis, Options};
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
    // Written beside the old one first, so a crash can't leave half a file.
    let new = home.join(format!("corrections.{}.tmp", std::process::id()));
    fs::create_dir_all(home)
        .and_then(|()| fs::write(&new, json))
        .and_then(|()| fs::rename(&new, file(home)))
        .map_err(|e| format!("Your corrections couldn't be saved for next time: {e}"))
}
