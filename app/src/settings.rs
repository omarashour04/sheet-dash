//! What the Settings page reads and changes.

use crate::Current;
use serde::Serialize;
use sheetdash_core::{library, memory, Lang, LangChoice};
use tauri::State;

#[derive(Serialize)]
pub struct Settings {
    language: LangChoice,
    /// The language to show before any file is open.
    lang: Lang,
    /// How many kinds of file have corrections or charts remembered.
    remembered: usize,
    /// Where the settings are kept.
    folder: String,
    program: String,
}

fn read(current: &Current) -> Settings {
    let home = library::home();
    let speak = current.speak();
    Settings {
        language: speak.choice,
        lang: speak.resolve(&[]),
        remembered: memory::count(&home),
        folder: home.display().to_string(),
        program: std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default(),
    }
}

/// `system` is the language Windows shows the app in, which only the window knows.
#[tauri::command]
pub fn settings(current: State<'_, Current>, system: Lang) -> Settings {
    if let Ok(mut speak) = current.speak.lock() {
        speak.system = system;
    }
    read(&current)
}

#[tauri::command]
pub fn set_language(current: State<'_, Current>, choice: LangChoice) -> Result<Settings, String> {
    library::set_language(&library::home(), choice)?;
    if let Ok(mut speak) = current.speak.lock() {
        speak.choice = choice;
    }
    Ok(read(&current))
}

/// Forgets every saved correction and chart arrangement. It is kept in memory until the window
/// closes, so it can be undone.
#[tauri::command]
pub fn forget(current: State<'_, Current>) -> Result<Settings, String> {
    let taken = memory::forget_all(&library::home())?;
    if let Ok(mut kept) = current.forgotten.lock() {
        kept.push(taken);
    }
    Ok(read(&current))
}

/// Takes back the last `forget`.
#[tauri::command]
pub fn unforget(current: State<'_, Current>) -> Result<Settings, String> {
    let taken = current.forgotten.lock().ok().and_then(|mut kept| kept.pop());
    if let Some(taken) = taken {
        memory::restore(&library::home(), &taken)?;
    }
    Ok(read(&current))
}
