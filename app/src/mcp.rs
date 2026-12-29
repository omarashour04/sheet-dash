//! `sheet-dash.exe --mcp`: lets an AI assistant on this PC use sheet-dash, over the Model Context
//! Protocol (one JSON message per line on stdin and stdout). Nothing here opens a network connection.
//!
//! The assistant gets summaries, never raw rows, and can only create new files, never change or
//! replace existing ones.

use serde_json::{json, Value};
use sheetdash_core::{analyze_in, export, fmt, library, open, query, theme, Analysis, Book, Filters, Options, Speak};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const VERSIONS: [&str; 4] = ["2025-06-18", "2025-11-25", "2025-03-26", "2024-11-05"];

pub fn serve() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = answer(&line) {
            if writeln!(stdout, "{reply}").and_then(|()| stdout.flush()).is_err() {
                break;
            }
        }
    }
}

/// The reply to one message; `None` for notifications, which get none.
fn answer(line: &str) -> Option<Value> {
    let failure = |id: Value, code: i32, message: &str| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } });
    let Ok(message) = serde_json::from_str::<Value>(line) else { return Some(failure(Value::Null, -32700, "Not JSON")) };
    let id = message.get("id")?.clone();
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match message.get("method").and_then(Value::as_str) {
        Some("initialize") => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            json!({
                "protocolVersion": asked.filter(|v| VERSIONS.contains(v)).unwrap_or(VERSIONS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "sheet-dash", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Turns Excel and CSV files into dashboards, and manages their colour themes. Give absolute paths. Spreadsheets are never modified."
            })
        }
        Some("ping") => json!({}),
        Some("tools/list") => json!({ "tools": tools() }),
        Some("tools/call") => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (text, is_error) = match std::panic::catch_unwind(|| call(name, &args)) {
                Ok(Ok(value)) => (serde_json::to_string_pretty(&value).unwrap_or_default(), false),
                Ok(Err(text)) => (text, true),
                Err(_) => ("Something in this file couldn't be handled.".to_string(), true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
        }
        _ => return Some(failure(id, -32601, "Unknown method")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn tools() -> Value {
    let path = json!({ "type": "string", "description": "Absolute path of an Excel or CSV file." });
    let sheet = json!({ "type": "string", "description": "Sheet name. Left out, the fullest sheet is used." });
    let header = json!({ "type": "integer", "minimum": 0, "description": "Header row counted from 1, or 0 for none. Left out, it is found automatically." });
    let mode = json!({
        "type": "object",
        "additionalProperties": false,
        "description": "Colours as #rrggbb. Anything left out comes from the default theme.",
        "properties": {
            "page": { "type": "string" }, "card": { "type": "string" }, "text": { "type": "string" },
            "muted": { "type": "string" }, "header": { "type": "string" }, "accent": { "type": "string" },
            "charts": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 5 }
        }
    });
    let object = |properties: Value, required: &[&str]| json!({ "type": "object", "additionalProperties": false, "properties": properties, "required": required });
    json!([
        {
            "name": "summarize_spreadsheet",
            "description": "Reads a spreadsheet and returns its columns, key numbers, chart titles, notable facts and what was assumed. Returns no raw rows. The file is not changed.",
            "inputSchema": object(json!({ "path": path, "sheet": sheet, "header_row": header }), &["path"]),
        },
        {
            "name": "make_dashboard",
            "description": "Builds an interactive dashboard from a spreadsheet and saves it as a new, offline HTML file. The file holds every row of the columns the dashboard uses. Existing files are never replaced.",
            "inputSchema": object(json!({
                "path": path, "sheet": sheet, "header_row": header,
                "output": { "type": "string", "description": "Absolute path ending in .html. Left out, it goes next to the spreadsheet." },
                "theme": { "type": "string", "description": "Theme id from list_themes. Left out, the chosen theme is used." }
            }), &["path"]),
        },
        { "name": "list_themes", "description": "Lists the colour themes and their colours.", "inputSchema": object(json!({}), &[]) },
        {
            "name": "save_theme",
            "description": "Creates a colour theme, with light and dark colours. The app shows it the next time its window is focused.",
            "inputSchema": object(json!({
                "name": { "type": "string", "maxLength": 40 }, "light": mode, "dark": mode,
                "use": { "type": "boolean", "description": "Also make it the chosen theme." },
                "replace": { "type": "boolean", "description": "Allow replacing a saved theme of the same name." }
            }), &["name"]),
        },
        {
            "name": "use_theme",
            "description": "Makes a theme the chosen one for the app and for new dashboards.",
            "inputSchema": object(json!({ "theme": { "type": "string" } }), &["theme"]),
        },
    ])
}

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn absolute(args: &Value, key: &str) -> Result<Option<PathBuf>, String> {
    let Some(value) = text(args, key) else { return Ok(None) };
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(format!("{key} must be an absolute path."));
    }
    Ok(Some(path))
}

fn read(args: &Value) -> Result<(PathBuf, Book, Analysis), String> {
    let path = absolute(args, "path")?.ok_or("Give the path of a spreadsheet.")?;
    let book = open(&path).map_err(|e| e.to_string())?;
    let mut options = Options::default();
    if let Some(name) = text(args, "sheet") {
        let names: Vec<&str> = book.sheets.iter().map(|s| s.name.as_str()).collect();
        options.sheet = Some(names.iter().position(|n| n.eq_ignore_ascii_case(name)).ok_or_else(|| format!("There is no sheet \"{name}\". The sheets are: {}.", names.join(", ")))?);
    }
    options.header_row = args.get("header_row").and_then(Value::as_u64).map(|n| n as usize);
    // The same corrections as in the app, so both give the same numbers. Asking for a certain sheet or header overrules them.
    // The language set in the app, so a dashboard made by an AI reads like one made by hand.
    let speak = Speak { choice: library::language(&library::home()), ..Speak::default() };
    let analysis = if options == Options::default() {
        let (mut analysis, key, _) = crate::analyze_remembered(&book, speak)?;
        crate::reshape(&mut analysis, &key);
        analysis
    } else {
        analyze_in(&book, &options, speak).map_err(|e| e.to_string())?
    };
    Ok((path, book, analysis))
}

/// The wanted name, or the same with a number, so that nothing is ever overwritten.
fn unused(wanted: PathBuf) -> PathBuf {
    let stem = wanted.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    std::iter::once(wanted.clone()).chain((2..).map(|n| wanted.with_file_name(format!("{stem} ({n}).html")))).find(|p| !p.exists()).unwrap_or(wanted)
}

fn create(path: &Path, content: &str) -> Result<(), String> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| f.write_all(content.as_bytes()))
        .map_err(|e| format!("Couldn't save the file: {e}"))
}

fn find_theme(wanted: &str) -> Result<theme::Resolved, String> {
    let all = library::list(&library::home());
    let names: Vec<String> = all.iter().map(|t| t.id.clone()).collect();
    all.into_iter()
        .find(|t| t.id.eq_ignore_ascii_case(wanted) || t.theme.name.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| format!("There is no theme \"{wanted}\". The themes are: {}.", names.join(", ")))
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    let home = library::home();
    match name {
        "summarize_spreadsheet" => {
            let (_, book, a) = read(args)?;
            let view = query(&a.dataset, &a.spec, &Filters::default());
            // The names carry invisible marks that keep Arabic readable on screen; an AI doesn't need them.
            let plain = |s: &str| s.replace(['\u{2066}', '\u{2068}', '\u{2069}'], "");
            Ok(json!({
                "file": book.name,
                "sheet": a.table.sheet,
                "sheets": a.table.sheets,
                "rows": a.table.rows,
                "columns": a.columns.iter().map(|c| json!({ "name": c.name, "type": c.kind, "confidence": c.confidence, "added_up_or_averaged": (!c.agg_reason.is_empty()).then_some(c.agg) })).collect::<Vec<_>>(),
                "key_numbers": view.kpis.iter().map(|k| json!({ "label": plain(&k.label), "value": k.value.map(|v| fmt::value(v, &k.unit)) })).collect::<Vec<_>>(),
                "charts": view.charts.iter().map(|c| plain(&c.title)).collect::<Vec<_>>(),
                "what_stands_out": view.insights.iter().map(|s| plain(s)).collect::<Vec<_>>(),
                "assumed": a.assumptions.iter().map(|s| plain(&s.text)).collect::<Vec<_>>(),
            }))
        }
        "make_dashboard" => {
            let colours = match text(args, "theme") {
                Some(wanted) => find_theme(wanted)?,
                None => library::current(&home),
            };
            let output = absolute(args, "output")?;
            if let Some(out) = &output {
                if !out.extension().is_some_and(|x| x.eq_ignore_ascii_case("html") || x.eq_ignore_ascii_case("htm")) {
                    return Err("output must end in .html".into());
                }
                if out.exists() {
                    return Err(format!("{} already exists. Choose another name.", out.display()));
                }
            }
            let (path, _, a) = read(args)?;
            let output = output.unwrap_or_else(|| unused(path.with_file_name(format!("{} dashboard.html", a.spec.title))));
            let html = export::page(crate::TEMPLATE, &a.dataset, &a.spec, &a.assumptions, Some(&colours));
            create(&output, &html)?;
            Ok(json!({
                "saved": output,
                "theme": colours.theme.name,
                "columns_in_the_file": export::used_only(&a.dataset, &a.spec).0.columns.into_iter().map(|c| c.name).collect::<Vec<_>>(),
            }))
        }
        "list_themes" => {
            let chosen = library::current(&home).id;
            Ok(Value::Array(
                library::list(&home)
                    .into_iter()
                    .map(|t| json!({ "id": t.id, "name": t.theme.name, "built_in": t.built_in, "chosen": t.id == chosen, "light": t.theme.light, "dark": t.theme.dark }))
                    .collect(),
            ))
        }
        "save_theme" => {
            let mut fields = args.as_object().cloned().unwrap_or_default();
            let flag = |v: Option<Value>| v.and_then(|v| v.as_bool()).unwrap_or(false);
            let (switch, replace) = (flag(fields.remove("use")), flag(fields.remove("replace")));
            let theme = theme::parse(&Value::Object(fields).to_string())?;
            if !replace && library::list(&home).iter().any(|t| !t.built_in && t.id == theme::slug(&theme.name)) {
                return Err(format!("A theme called \"{}\" already exists. Use another name, or set replace to true.", theme.name));
            }
            let saved = library::save(&home, &theme)?;
            if switch {
                library::set_current(&home, &saved.id)?;
            }
            Ok(json!({ "id": saved.id, "chosen": switch, "warnings": saved.warnings }))
        }
        "use_theme" => {
            let found = find_theme(text(args, "theme").ok_or("Say which theme.")?)?;
            library::set_current(&home, &found.id)?;
            Ok(json!({ "chosen": found.id }))
        }
        _ => Err(format!("There is no tool called {name}.")),
    }
}
