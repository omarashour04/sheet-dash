//! Everything the Export button can make. The place is chosen in a dialog opened here, so the page
//! never names a file to write.

use crate::{capture, excel, pdf, pptx, share, Current, Open, TEMPLATE};
use serde::{Deserialize, Serialize};
use sheetdash_core::{export, library, query, Filters, Lang};
use std::path::Path;
use tauri::{State, WebviewWindow};

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Html,
    Pdf,
    Png,
    Jpg,
    Pptx,
    Xlsx,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Format::Html => "html",
            Format::Pdf => "pdf",
            Format::Png => "png",
            Format::Jpg => "jpg",
            Format::Pptx => "pptx",
            Format::Xlsx => "xlsx",
        }
    }

    fn name(self, lang: Lang) -> &'static str {
        match self {
            Format::Html => lang.pick("Web page", "صفحة ويب"),
            Format::Pdf => "PDF",
            Format::Png | Format::Jpg => lang.pick("Picture", "صورة"),
            Format::Pptx => "PowerPoint",
            Format::Xlsx => "Excel",
        }
    }

    /// What a phone is told it is getting; nothing for the kinds only a PC is offered.
    fn mime(self) -> Option<&'static str> {
        match self {
            Format::Html => Some("text/html; charset=utf-8"),
            Format::Pdf => Some("application/pdf"),
            Format::Png => Some("image/png"),
            Format::Jpg => Some("image/jpeg"),
            Format::Pptx | Format::Xlsx => None,
        }
    }
}

/// What the page tells about the export it prepared.
#[derive(Deserialize)]
pub struct Job {
    /// The parts of the page to take pictures of, as x, y, width and height.
    #[serde(default)]
    parts: Vec<[f64; 4]>,
    /// "a4", "a3" or "long", for a PDF.
    #[serde(default)]
    paper: String,
    /// The page colour of the theme on screen.
    #[serde(default)]
    background: [u8; 3],
    /// The filters on screen.
    #[serde(default)]
    filters: Filters,
    /// The chart colours of the theme on screen.
    #[serde(default)]
    colours: Vec<String>,
}

fn failed(lang: Lang, e: impl std::fmt::Display) -> String {
    format!("{} {e}", lang.pick("Couldn't save the file:", "تعذّر حفظ الملف:"))
}

fn file_name(open: &Open, format: Format) -> String {
    let spec = &open.analysis.spec;
    format!("{} {}.{}", spec.title, spec.lang.pick("dashboard", "لوحة المعلومات"), format.extension())
}

/// Asks where to save. Null when the user cancels.
#[tauri::command]
pub async fn choose_export(window: WebviewWindow, current: State<'_, Current>, format: Format) -> Result<Option<String>, String> {
    let open = current.get()?;
    let lang = open.analysis.spec.lang;
    let chosen = crate::worker(move || {
        let name = file_name(&open, format);
        let mut dialog = rfd::FileDialog::new()
            .set_parent(&window)
            .set_title(lang.pick("Save the dashboard", "حفظ لوحة المعلومات"))
            .add_filter(format.name(lang), &[format.extension()])
            .set_file_name(name);
        if let Some(folder) = open.path.parent() {
            dialog = dialog.set_directory(folder);
        }
        let Some(target) = dialog.save_file() else { return Ok(None) };
        crate::never_the_source(&open.path, &target, lang)?;
        Ok(Some(target))
    })
    .await?;
    let shown = chosen.as_ref().map(|p| p.to_string_lossy().into_owned());
    if let Ok(mut slot) = current.target.lock() {
        *slot = chosen.map(|path| (format, path));
    }
    Ok(shown)
}

/// Lays the page out for pictures, or with nothing puts it back.
#[tauri::command]
pub async fn emulate(window: WebviewWindow, size: Option<(u32, u32, f64)>) -> Result<(), String> {
    crate::worker(move || capture::emulate(&window, size)).await
}

fn pictures(window: &WebviewWindow, parts: &[[f64; 4]], jpeg: bool) -> Result<Vec<Vec<u8>>, String> {
    if parts.is_empty() || parts.len() > 40 {
        return Err("nothing to draw".into());
    }
    parts.iter().map(|&part| capture::picture(window, part, jpeg)).collect()
}

/// The kinds that are one file, made in memory: to be saved, or sent to a phone.
fn make(window: &WebviewWindow, open: &Open, format: Format, job: &Job) -> Result<Vec<u8>, String> {
    let a = &open.analysis;
    let lang = a.spec.lang;
    let taken = |parts: &[[f64; 4]], jpeg: bool| pictures(window, parts, jpeg).map_err(|e| failed(lang, e));
    match format {
        Format::Html => {
            let colours = library::current(&library::home());
            Ok(export::page(TEMPLATE, &a.dataset, &a.spec, &a.assumptions, Some(&colours)).into_bytes())
        }
        Format::Png | Format::Jpg => Ok(taken(&job.parts[..job.parts.len().min(1)], format == Format::Jpg)?.remove(0)),
        Format::Pdf => {
            let paper = match job.paper.as_str() {
                "a3" => pdf::Paper::A3,
                "long" => pdf::Paper::Long,
                _ => pdf::Paper::A4,
            };
            pdf::build(&taken(&job.parts, true)?, paper, job.background).ok_or_else(|| failed(lang, "the pictures couldn't be read"))
        }
        Format::Pptx | Format::Xlsx => Err(failed(lang, "this kind is written straight to a file")),
    }
}

/// Writes the file chosen by `choose_export` and says where it went.
#[tauri::command]
pub async fn write_export(window: WebviewWindow, current: State<'_, Current>, job: Job) -> Result<String, String> {
    let open = current.get()?;
    let lang = open.analysis.spec.lang;
    // Taken once: a second write needs a second choice.
    let target = current.target.lock().ok().and_then(|mut t| t.take());
    let Some((format, target)) = target else { return Err(failed(lang, "no file was chosen")) };
    crate::worker(move || {
        let a = &open.analysis;
        crate::never_the_source(&open.path, &target, lang)?;
        match format {
            Format::Xlsx => {
                let view = query(&a.dataset, &a.spec, &job.filters);
                excel::write(&target, &a.dataset, &a.spec, &view, &a.assumptions, &job.colours)?;
            }
            Format::Pptx => {
                let taken = pictures(&window, &job.parts, false).map_err(|e| failed(lang, e))?;
                let slides = taken
                    .into_iter()
                    .map(|png| capture::png_size(&png).map(|(width, height)| pptx::Picture { png, width, height }))
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| failed(lang, "the pictures couldn't be read"))?;
                pptx::write(&target, &a.spec.title, a.spec.rtl, job.background, &slides).map_err(|e| failed(lang, e))?;
            }
            _ => std::fs::write(&target, make(&window, &open, format, &job)?).map_err(|e| failed(lang, e))?,
        }
        Ok(display(&target))
    })
    .await
}

/// A link a phone on the same Wi-Fi can open, and its QR code.
#[derive(Serialize)]
pub struct Link {
    url: String,
    qr: Vec<String>,
    minutes: u64,
}

/// Makes the export in memory and answers for it on the local network until `stop_share`.
#[tauri::command]
pub async fn share(window: WebviewWindow, current: State<'_, Current>, format: Format, job: Job) -> Result<Link, String> {
    let open = current.get()?;
    let lang = open.analysis.spec.lang;
    // One link at a time.
    stop_share(current.clone());
    let (sharing, url, qr) = crate::worker(move || {
        let mime = format.mime().ok_or_else(|| failed(lang, "this kind can't be sent to a phone"))?;
        let bytes = make(&window, &open, format, &job)?;
        share::start(share::File { bytes, name: file_name(&open, format), mime }, lang)
    })
    .await?;
    if let Ok(mut slot) = current.sharing.lock() {
        *slot = Some(sharing);
    }
    Ok(Link { url, qr, minutes: share::MINUTES })
}

/// Closes the link.
#[tauri::command]
pub fn stop_share(current: State<'_, Current>) {
    if let Ok(mut slot) = current.sharing.lock() {
        *slot = None;
    }
}

fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
