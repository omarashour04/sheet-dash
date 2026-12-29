//! The window. Reading and calculating happen in `sheetdash-core`, off the main thread.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mcp;
mod themes;

use serde::Serialize;
use sheetdash_core::{analyze, export, library, memory, open, query as run_query, Analysis, Book, Filters, Options, Spec, View};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// Built by `ui/build-export.mjs`: the UI and calculations, waiting for data.
const TEMPLATE: &str = include_str!("../../ui/dist-export/template.html");

/// The open file. The rows stay in memory, so a correction doesn't reread them.
struct Open {
    path: PathBuf,
    book: Book,
    analysis: Analysis,
    /// What the corrections for files like this one are saved under.
    key: Vec<String>,
}

#[derive(Default)]
struct Current {
    open: Mutex<Option<Arc<Open>>>,
}

impl Current {
    fn get(&self) -> Result<Arc<Open>, String> {
        self.open.lock().map_err(|_| "sheet-dash needs restarting.".to_string())?.clone().ok_or_else(|| "No file is open.".to_string())
    }
    fn set(&self, open: Open) {
        if let Ok(mut slot) = self.open.lock() {
            *slot = Some(Arc::new(open));
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Dashboard {
    spec: Spec,
    view: View,
    assumptions: Vec<sheetdash_core::Assumption>,
    columns: Vec<sheetdash_core::ColumnInfo>,
    table: sheetdash_core::TableInfo,
    file_name: String,
    export_columns: Vec<String>,
    questions: Vec<sheetdash_core::Question>,
    measures: Vec<String>,
    options: Options,
    /// Whether the corrections are saved for the next file like this.
    remembered: bool,
}

fn dashboard(book: &Book, a: &Analysis, options: Options, remembered: bool) -> Dashboard {
    Dashboard {
        view: run_query(&a.dataset, &a.spec, &Filters::default()),
        spec: a.spec.clone(),
        assumptions: a.assumptions.clone(),
        columns: a.columns.clone(),
        table: a.table.clone(),
        file_name: book.name.clone(),
        export_columns: export::used_only(&a.dataset, &a.spec).0.columns.into_iter().map(|c| c.name).collect(),
        questions: a.questions.clone(),
        measures: a.measures.clone(),
        options,
        remembered,
    }
}

/// Runs heavy work away from the window. Anything that goes badly wrong becomes a message, not a crash.
async fn worker<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err("Something in this file couldn't be handled. Try saving a fresh copy of it in Excel.".into()))
}

/// Analyses a file with the corrections made earlier to one with the same columns, if any still work.
pub(crate) fn analyze_remembered(book: &Book) -> Result<(Analysis, Vec<String>, Option<Options>), String> {
    let first = analyze(book, &Options::default()).map_err(|e| e.to_string())?;
    let key = memory::key(&first);
    if let Some(options) = memory::recall(&library::home(), &key, book) {
        if let Ok(corrected) = analyze(book, &options) {
            return Ok((corrected, key, Some(options)));
        }
    }
    Ok((first, key, None))
}

#[tauri::command]
async fn load(app: AppHandle, path: String) -> Result<Dashboard, String> {
    let (open, dash) = worker(move || {
        let path = PathBuf::from(path);
        let book = open(&path).map_err(|e| e.to_string())?;
        let (analysis, key, recalled) = analyze_remembered(&book)?;
        let remembered = recalled.is_some();
        let dash = dashboard(&book, &analysis, recalled.unwrap_or_default(), remembered);
        Ok((Open { path, book, analysis, key }, dash))
    })
    .await?;
    app.state::<Current>().set(open);
    Ok(dash)
}

#[tauri::command]
async fn refix(app: AppHandle, options: Options) -> Result<Dashboard, String> {
    let before = app.state::<Current>().get()?;
    let (open, dash) = worker(move || {
        let analysis = analyze(&before.book, &options).map_err(|e| e.to_string())?;
        // The dashboard is right either way; not being able to save only means asking again next time.
        let saved = memory::remember(&library::home(), &before.key, &before.book, &options).is_ok();
        let remembered = saved && options != Options::default();
        let dash = dashboard(&before.book, &analysis, options, remembered);
        Ok((Open { path: before.path.clone(), book: before.book.clone(), analysis, key: before.key.clone() }, dash))
    })
    .await?;
    app.state::<Current>().set(open);
    Ok(dash)
}

#[tauri::command]
async fn query(current: State<'_, Current>, filters: Filters) -> Result<View, String> {
    let open = current.get()?;
    worker(move || Ok(run_query(&open.analysis.dataset, &open.analysis.spec, &filters))).await
}

#[tauri::command]
// Both file dialogs are tied to the window, so they can't open out of sight behind it.
async fn pick(window: WebviewWindow) -> Option<String> {
    worker(move || {
        Ok(rfd::FileDialog::new()
            .set_parent(&window)
            .set_title("Open a spreadsheet")
            .add_filter("Spreadsheets", &["xlsx", "xlsm", "xlsb", "xls", "ods", "csv", "tsv", "txt"])
            .add_filter("All files", &["*"])
            .pick_file()
            .map(|p| p.to_string_lossy().into_owned()))
    })
    .await
    .ok()
    .flatten()
}

/// Whether writing to `target` would overwrite the file that was read.
fn same_file(source: &Path, target: &Path) -> bool {
    matches!((std::fs::canonicalize(source), std::fs::canonicalize(target)), (Ok(a), Ok(b)) if a == b)
}

fn write_export(open: &Open, target: &Path) -> Result<(), String> {
    if same_file(&open.path, target) {
        return Err("That is the file you opened. sheet-dash never changes it, so choose another name.".into());
    }
    let a = &open.analysis;
    let colours = library::current(&library::home());
    let html = export::page(TEMPLATE, &a.dataset, &a.spec, &a.assumptions, Some(&colours));
    std::fs::write(target, html).map_err(|e| format!("Couldn't save the file: {e}"))
}

#[tauri::command]
async fn export_html(window: WebviewWindow, current: State<'_, Current>) -> Result<Option<String>, String> {
    let open = current.get()?;
    worker(move || {
        let name = format!("{} dashboard.html", open.analysis.spec.title);
        let mut dialog = rfd::FileDialog::new().set_parent(&window).set_title("Save the dashboard").add_filter("Web page", &["html"]).set_file_name(name);
        if let Some(folder) = open.path.parent() {
            dialog = dialog.set_directory(folder);
        }
        let Some(target) = dialog.save_file() else { return Ok(None) };
        write_export(&open, &target)?;
        Ok(Some(target.to_string_lossy().into_owned()))
    })
    .await
}

/// A file given on the command line, such as one dragged onto the program's icon.
#[tauri::command]
fn initial_file() -> Option<String> {
    std::env::args_os().nth(1).map(|a| a.to_string_lossy().into_owned()).filter(|a| !a.starts_with("--"))
}

fn main() {
    if std::env::args_os().nth(1).is_some_and(|a| a == "--mcp") {
        return mcp::serve();
    }
    tauri::Builder::default()
        .manage(Current::default())
        .invoke_handler(tauri::generate_handler![
            load,
            refix,
            query,
            pick,
            export_html,
            initial_file,
            themes::themes,
            themes::use_theme,
            themes::preview_theme,
            themes::save_theme,
            themes::import_theme,
            themes::share_theme,
            themes::delete_theme,
            themes::connect_info
        ])
        .setup(|app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("sheet-dash")
                // Opens filling the screen. The size below is what "restore" goes back to,
                // cut down on screens too small for it.
                .inner_size(1100.0, 700.0)
                .min_inner_size(640.0, 520.0)
                .center()
                .prevent_overflow()
                .maximized(true)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("sheet-dash could not start");
}
