//! The theme commands behind the Theme panel. Colours are checked and worked out in the core.

use serde::Serialize;
use sheetdash_core::{library, theme, theme::Resolved, theme::Theme};
use tauri::WebviewWindow;

#[derive(Serialize)]
pub struct Themes {
    all: Vec<Resolved>,
    current: String,
}

#[tauri::command]
pub fn themes() -> Themes {
    let home = library::home();
    Themes { all: library::list(&home), current: library::current(&home).id }
}

#[tauri::command]
pub fn use_theme(id: String) -> Result<(), String> {
    library::set_current(&library::home(), &id)
}

/// The colours as they would look, without saving anything.
#[tauri::command]
pub fn preview_theme(theme: Theme) -> Result<Resolved, String> {
    theme::resolve(&theme, false)
}

fn keep(theme: &Theme) -> Result<Resolved, String> {
    let home = library::home();
    // Reading it back through `parse` applies the same rules as to an uploaded file.
    let checked = theme::parse(&serde_json::to_string(theme).map_err(|e| e.to_string())?)?;
    let saved = library::save(&home, &checked)?;
    library::set_current(&home, &saved.id)?;
    Ok(saved)
}

#[tauri::command]
pub fn save_theme(theme: Theme) -> Result<Resolved, String> {
    keep(&theme)
}

/// Asks for a theme file, saves a copy and chooses it. `None` when cancelled.
#[tauri::command]
pub async fn import_theme(window: WebviewWindow) -> Result<Option<Resolved>, String> {
    crate::worker(move || {
        let dialog = rfd::FileDialog::new().set_parent(&window).set_title("Import a theme").add_filter("Theme", &["json"]);
        let Some(path) = dialog.pick_file() else { return Ok(None) };
        keep(&library::read(&path)?).map(Some)
    })
    .await
}

/// Writes a theme to a file that can be given to someone else.
#[tauri::command]
pub async fn share_theme(window: WebviewWindow, theme: Theme) -> Result<Option<String>, String> {
    crate::worker(move || {
        let name = format!("{}.json", theme::slug(&theme.name));
        let dialog = rfd::FileDialog::new().set_parent(&window).set_title("Save the theme").add_filter("Theme", &["json"]).set_file_name(name);
        let Some(path) = dialog.save_file() else { return Ok(None) };
        let json = serde_json::to_string_pretty(&theme).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| format!("Couldn't save the theme: {e}"))?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
}

#[tauri::command]
pub fn delete_theme(id: String) -> Result<(), String> {
    library::delete(&library::home(), &id)
}

/// Where this program is, for the settings an AI assistant needs.
#[tauri::command]
pub fn connect_info() -> Result<String, String> {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).map_err(|e| e.to_string())
}
