//! Prints what sheet-dash makes of a file, as JSON, and how long each step took.

use sheetdash_core::{analyze_in, export, open, query, Filters, LangChoice, Options, Speak};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

const USAGE: &str = "sheetdash <file> [options]
  --timings            time each step (to stderr)
  --sheet N            use sheet N, from 0
  --header N           use row N as the header, 0 for none
  --options JSON       corrections, e.g. {\"main\":\"Units\",\"aggs\":{\"Net\":\"average\"}}
  --keep-totals        count total rows as data
  --lang en|ar|auto    the language of the words, auto by default
  --filters JSON       apply filters, e.g. {\"dates\":null,\"cats\":[{\"col\":2,\"codes\":[0]}]}
  --payload            print only the data and plan the exported file holds
  --view               print only the query result
  --export OUT.html    write the exported file (with --template)
  --template FILE      the template built by `npm run build`, default ui/dist-export/template.html";

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut file, mut options, mut filters) = (None::<PathBuf>, Options::default(), Filters::default());
    let (mut timings, mut payload, mut view_only) = (false, false, false);
    let (mut out, mut template) = (None::<PathBuf>, PathBuf::from("ui/dist-export/template.html"));
    let mut speak = Speak::default();
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--timings" => timings = true,
            "--payload" => payload = true,
            "--view" => view_only = true,
            "--keep-totals" => options.keep_totals = true,
            "--options" => options = serde_json::from_str(&value("--options")?).map_err(|e| format!("bad options: {e}"))?,
            "--sheet" => options.sheet = Some(value("--sheet")?.parse().map_err(|_| "--sheet needs a number")?),
            "--header" => options.header_row = Some(value("--header")?.parse().map_err(|_| "--header needs a number")?),
            "--filters" => filters = serde_json::from_str(&value("--filters")?).map_err(|e| format!("bad filters: {e}"))?,
            "--export" => out = Some(value("--export")?.into()),
            "--lang" => speak.choice = serde_json::from_value::<LangChoice>(value("--lang")?.into()).map_err(|_| "--lang needs en, ar or auto")?,
            "--template" => template = value("--template")?.into(),
            "--help" | "-h" => return Err(USAGE.into()),
            _ if file.is_none() && !a.starts_with("--") => file = Some(a.into()),
            _ => return Err(format!("unknown argument {a}\n{USAGE}")),
        }
    }
    let file = file.ok_or(USAGE)?;

    let start = Instant::now();
    let book = open(&file).map_err(|e| e.to_string())?;
    let read = start.elapsed();
    let at = Instant::now();
    let analysis = analyze_in(&book, &options, speak).map_err(|e| e.to_string())?;
    let analysed = at.elapsed();
    let at = Instant::now();
    let view = query(&analysis.dataset, &analysis.spec, &filters);
    let queried = at.elapsed();
    let total = start.elapsed();

    if let Some(out) = out {
        if std::fs::canonicalize(&out).ok().is_some_and(|o| std::fs::canonicalize(&file).ok() == Some(o)) {
            return Err("the export must not overwrite the source file".into());
        }
        let template = std::fs::read_to_string(&template).map_err(|e| format!("{}: {e}", template.display()))?;
        let at = Instant::now();
        let html = export::page(&template, &analysis.dataset, &analysis.spec, &analysis.assumptions, None);
        std::fs::write(&out, &html).map_err(|e| format!("{}: {e}", out.display()))?;
        eprintln!("export  {:>8.0?} ({} KB)", at.elapsed(), html.len() / 1024);
    } else {
        let json = if payload {
            let (dataset, spec) = export::used_only(&analysis.dataset, &analysis.spec);
            serde_json::json!({ "dataset": dataset, "spec": spec })
        } else if view_only {
            serde_json::to_value(&view).unwrap()
        } else {
            serde_json::json!({
                "table": analysis.table,
                "columns": analysis.columns,
                "assumptions": analysis.assumptions,
                "questions": analysis.questions,
                "measures": analysis.measures,
                "spec": analysis.spec,
                "view": view,
            })
        };
        println!("{}", serde_json::to_string(&json).unwrap());
    }
    if timings {
        eprintln!("read    {read:>8.0?}");
        eprintln!("analyse {analysed:>8.0?}");
        eprintln!("query   {queried:>8.0?}");
        eprintln!("total   {total:>8.0?}  ({} rows)", analysis.dataset.rows);
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
