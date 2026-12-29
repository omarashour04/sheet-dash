//! The window. Reading and calculating happen in `sheetdash-core`, off the main thread.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mcp;
mod settings;
mod themes;

use serde::Serialize;
use sheetdash_core::{analyze_in, custom, export, library, memory, open, query as run_query, Analysis, Book, Chart, Filters, Lang, Options, Spec, Speak, View};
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
pub(crate) struct Current {
    open: Mutex<Option<Arc<Open>>>,
    /// The language chosen in Settings, and the one Windows is in.
    pub(crate) speak: Mutex<Speak>,
}

impl Current {
    pub(crate) fn speak(&self) -> Speak {
        self.speak.lock().map(|s| *s).unwrap_or_default()
    }
    fn get(&self) -> Result<Arc<Open>, String> {
        let lang = self.speak().resolve(&[]);
        let open = self.open.lock().map_err(|_| lang.pick("sheet-dash needs restarting.", "يحتاج sheet-dash إلى إعادة التشغيل.").to_string())?.clone();
        open.ok_or_else(|| lang.pick("No file is open.", "لا يوجد ملف مفتوح.").to_string())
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
    /// The columns a chart can be built from.
    menu: custom::Menu,
    /// The charts were arranged by the user.
    shaped: bool,
}

fn dashboard(book: &Book, a: &Analysis, options: Options, remembered: bool, shaped: bool) -> Dashboard {
    Dashboard {
        menu: custom::menu(&a.dataset, &a.spec),
        shaped,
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
    tauri::async_runtime::spawn_blocking(work).await.unwrap_or_else(|_| {
        Err("Something in this file couldn't be handled. Try saving a fresh copy of it in Excel.\nتعذّر التعامل مع شيء في هذا الملف. جرّب حفظ نسخة جديدة منه في Excel.".into())
    })
}

/// Analyses a file with the corrections made earlier to one with the same columns, if any still work.
pub(crate) fn analyze_remembered(book: &Book, speak: Speak) -> Result<(Analysis, Vec<String>, Option<Options>), String> {
    let run = |options: &Options| analyze_in(book, options, speak).map_err(|e| e.message(speak.resolve(&[])));
    let first = run(&Options::default())?;
    let key = memory::key(&first);
    if let Some(options) = memory::recall(&library::home(), &key, book) {
        if let Ok(corrected) = run(&options) {
            return Ok((corrected, key, Some(options)));
        }
    }
    Ok((first, key, None))
}

/// Puts back the charts the user arranged for files like this. Says whether there were any.
pub(crate) fn reshape(a: &mut Analysis, key: &[String]) -> bool {
    let saved = memory::recall_charts(&library::home(), key, &a.dataset, &a.spec);
    let found = saved.is_some();
    if let Some(charts) = saved {
        a.spec.charts = charts;
    }
    found
}

#[tauri::command]
async fn load(app: AppHandle, path: String) -> Result<Dashboard, String> {
    let speak = app.state::<Current>().speak();
    let (open, dash) = worker(move || {
        let path = PathBuf::from(path);
        let book = open(&path).map_err(|e| e.message(speak.resolve(&[])))?;
        let (mut analysis, key, recalled) = analyze_remembered(&book, speak)?;
        let remembered = recalled.is_some();
        let shaped = reshape(&mut analysis, &key);
        let dash = dashboard(&book, &analysis, recalled.unwrap_or_default(), remembered, shaped);
        Ok((Open { path, book, analysis, key }, dash))
    })
    .await?;
    app.state::<Current>().set(open);
    Ok(dash)
}

#[tauri::command]
async fn refix(app: AppHandle, options: Options) -> Result<Dashboard, String> {
    let before = app.state::<Current>().get()?;
    let speak = app.state::<Current>().speak();
    let (open, dash) = worker(move || {
        let mut analysis = analyze_in(&before.book, &options, speak).map_err(|e| e.message(speak.resolve(&[])))?;
        // The dashboard is right either way; not being able to save only means asking again next time.
        let saved = memory::remember(&library::home(), &before.key, &before.book, &options).is_ok();
        let remembered = saved && options != Options::default();
        let shaped = reshape(&mut analysis, &before.key);
        let dash = dashboard(&before.book, &analysis, options, remembered, shaped);
        Ok((Open { path: before.path.clone(), book: before.book.clone(), analysis, key: before.key.clone() }, dash))
    })
    .await?;
    app.state::<Current>().set(open);
    Ok(dash)
}

/// Replaces the charts with the user's arrangement, or with none goes back to the automatic ones.
#[tauri::command]
async fn set_charts(app: AppHandle, charts: Option<Vec<Chart>>, options: Options) -> Result<Dashboard, String> {
    let before = app.state::<Current>().get()?;
    let speak = app.state::<Current>().speak();
    let (open, dash) = worker(move || {
        let home = library::home();
        let mut analysis = before.analysis.clone();
        let lang = analysis.spec.lang;
        let shaped = charts.is_some();
        match charts {
            Some(charts) => {
                analysis.spec.charts = charts
                    .iter()
                    .take(24)
                    .map(|c| custom::check(&analysis.dataset, &analysis.spec, c))
                    .collect::<Result<_, _>>()
                    .map_err(|e| lang.pick(e, "لا يمكن رسم هذا المخطط من هذه الأعمدة.").to_string())?;
            }
            None => analysis = analyze_in(&before.book, &options, speak).map_err(|e| e.message(lang))?,
        }
        memory::remember_charts(&home, &before.key, &analysis.dataset, shaped.then_some(analysis.spec.charts.as_slice()))?;
        let remembered = options != Options::default();
        let dash = dashboard(&before.book, &analysis, options, remembered, shaped);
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

pub(crate) fn never_the_source(source: &Path, target: &Path, lang: Lang) -> Result<(), String> {
    if same_file(source, target) {
        return Err(lang
            .pick("That is the file you opened. sheet-dash never changes it, so choose another name.", "هذا هو الملف الذي فتحته. لا يغيّره sheet-dash أبدًا، فاختر اسمًا آخر.")
            .into());
    }
    Ok(())
}

fn save_failed(lang: Lang, e: impl std::fmt::Display) -> String {
    format!("{} {e}", lang.pick("Couldn't save the file:", "تعذّر حفظ الملف:"))
}

fn write_export(open: &Open, target: &Path) -> Result<(), String> {
    let a = &open.analysis;
    never_the_source(&open.path, target, a.spec.lang)?;
    let colours = library::current(&library::home());
    let html = export::page(TEMPLATE, &a.dataset, &a.spec, &a.assumptions, Some(&colours));
    std::fs::write(target, html).map_err(|e| save_failed(a.spec.lang, e))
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
    let current = Current::default();
    if let Ok(mut speak) = current.speak.lock() {
        speak.choice = library::language(&library::home());
    }
    tauri::Builder::default()
        .manage(current)
        .invoke_handler(tauri::generate_handler![
            load,
            refix,
            set_charts,
            query,
            settings::settings,
            settings::set_language,
            settings::forget,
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
