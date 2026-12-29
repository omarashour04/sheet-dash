//! Where saved themes and the chosen one are kept, so the app and the MCP server see the same ones.

use crate::lang::LangChoice;
use crate::theme::{self, Resolved, Theme};
use std::fs;
use std::path::{Path, PathBuf};

/// `%APPDATA%\sheet-dash`, or `SHEETDASH_HOME` when a test sets it.
pub fn home() -> PathBuf {
    std::env::var_os("SHEETDASH_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("sheet-dash")))
        .unwrap_or_else(|| PathBuf::from("sheet-dash-data"))
}

fn folder(home: &Path) -> PathBuf {
    home.join("themes")
}

fn is_built_in(id: &str) -> bool {
    theme::built_in().iter().any(|t| theme::slug(&t.name) == id)
}

/// The built-in themes, then saved ones by name. A damaged file is skipped, not fatal.
pub fn list(home: &Path) -> Vec<Resolved> {
    let mut all: Vec<Resolved> = theme::built_in().iter().filter_map(|t| theme::resolve(t, true).ok()).collect();
    let mut saved: Vec<Resolved> = fs::read_dir(folder(home))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
        .filter_map(|p| read(&p).ok())
        .filter_map(|t| theme::resolve(&t, false).ok())
        .filter(|r| !is_built_in(&r.id))
        .collect();
    saved.sort_by(|a, b| a.theme.name.to_lowercase().cmp(&b.theme.name.to_lowercase()));
    all.extend(saved);
    all
}

/// Reads and checks a theme file.
pub fn read(path: &Path) -> Result<Theme, String> {
    let size = fs::metadata(path).map_err(|e| format!("Couldn't read the theme: {e}"))?.len();
    if size > 20_000 {
        return Err("That file is too large to be a theme.".into());
    }
    theme::parse(&fs::read_to_string(path).map_err(|e| format!("Couldn't read the theme: {e}"))?)
}

/// Saves a theme under its name, replacing a saved theme of the same name.
pub fn save(home: &Path, theme: &Theme) -> Result<Resolved, String> {
    let resolved = theme::resolve(theme, false)?;
    if is_built_in(&resolved.id) {
        return Err(format!("\"{}\" is a built-in theme. Give yours another name.", theme.name));
    }
    let dir = folder(home);
    let json = serde_json::to_string_pretty(theme).map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(format!("{}.json", resolved.id)), json)).map_err(|e| format!("Couldn't save the theme: {e}"))?;
    Ok(resolved)
}

pub fn delete(home: &Path, id: &str) -> Result<(), String> {
    // Going through `slug` means an id can only name a file inside the themes folder.
    if is_built_in(id) || theme::slug(id) != id {
        return Err("That theme can't be deleted.".into());
    }
    fs::remove_file(folder(home).join(format!("{id}.json"))).map_err(|e| format!("Couldn't delete the theme: {e}"))?;
    if current_id(home) == id {
        set_current(home, theme::DEFAULT_ID)?;
    }
    Ok(())
}

/// `settings.json`. A missing or damaged file is the same as no settings.
fn settings(home: &Path) -> serde_json::Map<String, serde_json::Value> {
    fs::read_to_string(home.join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Changes one setting and keeps the others.
fn set(home: &Path, key: &str, value: serde_json::Value) -> Result<(), String> {
    let mut all = settings(home);
    all.insert(key.into(), value);
    let json = serde_json::Value::Object(all).to_string();
    fs::create_dir_all(home).and_then(|()| fs::write(home.join("settings.json"), json)).map_err(|e| format!("Couldn't save the setting: {e}"))
}

pub fn language(home: &Path) -> LangChoice {
    settings(home).remove("language").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

pub fn set_language(home: &Path, choice: LangChoice) -> Result<(), String> {
    set(home, "language", serde_json::json!(choice))
}

fn current_id(home: &Path) -> String {
    settings(home).get("theme").and_then(|v| v.as_str()).map(str::to_string).unwrap_or_else(|| theme::DEFAULT_ID.to_string())
}

pub fn set_current(home: &Path, id: &str) -> Result<(), String> {
    if !list(home).iter().any(|t| t.id == id) {
        return Err(format!("There is no theme called \"{id}\"."));
    }
    set(home, "theme", serde_json::json!(id))
}

/// The chosen theme, or the default when the chosen one has gone.
pub fn current(home: &Path) -> Resolved {
    let id = current_id(home);
    let mut all = list(home);
    let at = all.iter().position(|t| t.id == id).unwrap_or(0);
    all.swap_remove(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_themes_are_listed_chosen_and_deleted() {
        let home = std::env::temp_dir().join(format!("sheetdash-themes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert_eq!(list(&home).len(), theme::built_in().len());
        assert_eq!(current(&home).id, "petrol");

        let mine = theme::parse(r##"{"name":"Mine","light":{"header":"#101010"}}"##).unwrap();
        save(&home, &mine).unwrap();
        set_current(&home, "mine").unwrap();
        assert_eq!(current(&home).theme.light.header, "#101010");
        fs::write(folder(&home).join("broken.json"), "{").unwrap();
        assert_eq!(list(&home).len(), theme::built_in().len() + 1);

        assert!(save(&home, &theme::built_in()[0]).is_err(), "built-in names are kept");
        assert!(delete(&home, "petrol").is_err());
        assert!(delete(&home, "../settings").is_err());
        assert!(set_current(&home, "nope").is_err());
        set_language(&home, LangChoice::Ar).unwrap();
        delete(&home, "mine").unwrap();
        assert_eq!(current(&home).id, "petrol");
        assert_eq!(language(&home), LangChoice::Ar, "changing the theme keeps the language");
        fs::remove_dir_all(&home).unwrap();
    }
}
