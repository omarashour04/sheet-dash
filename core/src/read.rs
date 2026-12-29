//! Turns an Excel or CSV file into rows of cells. The file is read whole and closed, never written.

use crate::lang::{ltr, Lang};
use crate::link::Clash;
use crate::parse;
use crate::shape::{self, Origin};
use calamine::{Data, DataRef, Ods, Reader, SheetType, SheetVisible, Xls, XlsError, Xlsb, Xlsx, XlsxError};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

/// Beyond this a file would not fit comfortably in memory.
const MAX_BYTES: u64 = 300 * 1024 * 1024;
/// Columns past this are ignored, so a stray cell far to the right costs nothing.
const MAX_COLUMNS: usize = 1000;

/// What the cell's number format says about a number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Plain,
    Percent,
    Money(&'static str),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Cell {
    Empty,
    Text(String),
    Num(f64, Unit),
    /// Days since 1970-01-01.
    Date(i32),
    Bool(bool),
}

impl Cell {
    pub fn is_empty(&self) -> bool {
        matches!(self, Cell::Empty)
    }
}

/// A merged block, in sheet rows and columns, both ends included.
#[derive(Clone, Copy, Debug)]
pub struct Merge {
    pub top: usize,
    pub left: usize,
    pub bottom: usize,
    pub right: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: String,
    /// Indexed by sheet row, then column. Rows are only as long as their last filled cell.
    pub rows: Vec<Vec<Cell>>,
    pub merges: Vec<Merge>,
    /// Whether the file has this sheet or sheet-dash made it out of others.
    pub origin: Origin,
    /// For a column looked up in another sheet: which line of it each row uses. See `Column::owner`.
    pub owners: Vec<(usize, Vec<u32>)>,
    pub clashes: Vec<Clash>,
}

impl Sheet {
    pub fn cell(&self, row: usize, col: usize) -> &Cell {
        self.rows.get(row).and_then(|r| r.get(col)).unwrap_or(&Cell::Empty)
    }

    fn set(&mut self, row: usize, col: usize, cell: Cell) {
        if col >= MAX_COLUMNS || cell.is_empty() {
            return;
        }
        if self.rows.len() <= row {
            self.rows.resize_with(row + 1, Vec::new);
        }
        let r = &mut self.rows[row];
        if r.len() <= col {
            r.resize(col + 1, Cell::Empty);
        }
        r[col] = cell;
    }

    /// Repeats a vertically merged label down its rows. Numbers stay once, so nothing is counted twice.
    fn fill_merges(&mut self) {
        for i in 0..self.merges.len() {
            let m = self.merges[i];
            let value = self.cell(m.top, m.left).clone();
            if matches!(value, Cell::Text(_) | Cell::Date(_) | Cell::Bool(_)) {
                for row in m.top + 1..=m.bottom.min(self.rows.len().saturating_sub(1)) {
                    if self.cell(row, m.left).is_empty() {
                        self.set(row, m.left, value.clone());
                    }
                }
            }
        }
    }
}

/// A whole workbook kept in memory, so correcting a guess doesn't reread the file.
#[derive(Clone, Debug)]
pub struct Book {
    pub name: String,
    pub sheets: Vec<Sheet>,
}

/// What was given in place of a spreadsheet.
#[derive(Debug)]
pub enum Given {
    Folder,
    Bare,
    Extension(String),
}

#[derive(Debug)]
pub enum Error {
    Missing,
    Empty,
    Password,
    Broken,
    Unsupported(Given),
    Busy,
    TooBig,
    Io(String),
}

impl Error {
    /// What to tell the user, in their language.
    pub fn message(&self, lang: Lang) -> String {
        let text = match self {
            Error::Missing => lang.pick("That file isn't there any more. It may have been moved or renamed.", "الملف لم يعد موجودًا. ربما نُقل أو أُعيدت تسميته."),
            Error::Empty => lang.pick("This file has no data in it.", "لا توجد بيانات في هذا الملف."),
            Error::Password => lang.pick(
                "This file is password protected. Save a copy without the password in Excel, then open that copy here.",
                "هذا الملف محمي بكلمة مرور. احفظ نسخة بدون كلمة المرور في Excel ثم افتح تلك النسخة هنا.",
            ),
            Error::Broken => lang.pick(
                "This file seems to be damaged, or isn't really a spreadsheet. Try opening it in Excel and saving a new copy.",
                "يبدو أن الملف تالف، أو ليس جدول بيانات فعلًا. جرّب فتحه في Excel وحفظ نسخة جديدة.",
            ),
            Error::Unsupported(what) => {
                let what = match (what, lang) {
                    (Given::Folder, Lang::En) => "a folder".to_string(),
                    (Given::Folder, Lang::Ar) => "مجلد".to_string(),
                    (Given::Bare, Lang::En) => "a file with no extension".to_string(),
                    (Given::Bare, Lang::Ar) => "ملف بلا امتداد".to_string(),
                    (Given::Extension(x), Lang::En) => format!("a .{x} file"),
                    (Given::Extension(x), Lang::Ar) => format!("ملف من نوع {}", ltr(format!(".{x}"))),
                };
                return match lang {
                    Lang::En => format!("sheet-dash reads Excel files (.xlsx, .xlsm, .xlsb, .xls, .ods) and CSV files (.csv, .tsv, .txt). This is {what}."),
                    Lang::Ar => format!("يقرأ sheet-dash ملفات Excel {} وملفات CSV {}. هذا {what}.", ltr("(.xlsx, .xlsm, .xlsb, .xls, .ods)"), ltr("(.csv, .tsv, .txt)")),
                };
            }
            Error::Busy => lang.pick("Another program is holding this file open. Close it there, then try again.", "برنامج آخر يفتح هذا الملف. أغلقه هناك ثم حاول مرة أخرى."),
            Error::TooBig => lang.pick("This file is over 300 MB, which is more than sheet-dash can open.", "حجم الملف أكبر من 300 ميجابايت، وهو أكثر مما يستطيع sheet-dash فتحه."),
            Error::Io(why) => return format!("{} {why}", lang.pick("Windows couldn't read this file:", "تعذّر على Windows قراءة هذا الملف:")),
        };
        text.to_string()
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message(Lang::En))
    }
}

impl std::error::Error for Error {}

fn io_error(e: std::io::Error) -> Error {
    match e.raw_os_error() {
        // Windows sharing and lock violations.
        Some(32 | 33) => Error::Busy,
        _ if e.kind() == std::io::ErrorKind::NotFound => Error::Missing,
        _ => Error::Io(e.to_string()),
    }
}

/// Reads a file. A damaged file gives a friendly error, never a crash.
pub fn open(path: &Path) -> Result<Book, Error> {
    let meta = std::fs::metadata(path).map_err(io_error)?;
    if meta.is_dir() {
        return Err(Error::Unsupported(Given::Folder));
    }
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if !matches!(extension.as_str(), "xlsx" | "xlsm" | "xltx" | "xlsb" | "xls" | "ods" | "csv" | "tsv" | "txt") {
        let what = if extension.is_empty() { Given::Bare } else { Given::Extension(extension) };
        return Err(Error::Unsupported(what));
    }
    if meta.len() == 0 {
        return Err(Error::Empty);
    }
    if meta.len() > MAX_BYTES {
        return Err(Error::TooBig);
    }
    let bytes = std::fs::read(path).map_err(io_error)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut sheets = std::panic::catch_unwind(|| parse_bytes(bytes, &extension)).unwrap_or(Err(Error::Broken))?;
    sheets.iter_mut().for_each(Sheet::fill_merges);
    if sheets.iter().all(|s| s.rows.iter().all(|r| r.iter().all(Cell::is_empty))) {
        return Err(Error::Empty);
    }
    Ok(Book { name, sheets: shape::expand(sheets) })
}

fn parse_bytes(bytes: Vec<u8>, extension: &str) -> Result<Vec<Sheet>, Error> {
    let zip = bytes.starts_with(b"PK");
    // The container of old .xls files, and of password-protected .xlsx files.
    let compound = bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    match extension {
        "xlsb" if zip => xlsb(bytes),
        "ods" if zip => ods(bytes),
        _ if zip => xlsx(bytes),
        _ if compound && extension == "xls" => xls(bytes),
        // An encrypted .xlsx is told apart from a renamed .xls by the reader itself.
        _ if compound => match xlsx(bytes.clone()) {
            Err(Error::Password) => Err(Error::Password),
            _ => xls(bytes),
        },
        // Many programs export CSV text under an .xls name.
        "csv" | "tsv" | "txt" | "xls" => csv(bytes),
        _ => Err(Error::Broken),
    }
}

/// The unit a number format code puts on a value: `0.0%`, `[$EGP-409] #,##0`, `$#,##0.00`.
fn format_unit(code: &str) -> Unit {
    let mut rest = String::new();
    let mut quoted = Vec::new();
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted.push(chars.by_ref().take_while(|&c| c != '"').collect::<String>()),
            '[' => {
                let section: String = chars.by_ref().take_while(|&c| c != ']').collect();
                // [$SYMBOL-409]; an empty symbol only names a language.
                if let Some(symbol) = section.strip_prefix('$').map(|s| s.split('-').next().unwrap_or("")) {
                    if let Some(c) = parse::currency_code(symbol) {
                        return Unit::Money(c);
                    }
                }
            }
            // `_x` pads and `*x` fills with the next character.
            '_' | '*' => {
                chars.next();
            }
            '\\' => rest.extend(chars.next()),
            c => rest.push(c),
        }
    }
    if rest.contains('%') {
        return Unit::Percent;
    }
    if let Some(c) = quoted.iter().find_map(|q| parse::currency_code(q)) {
        return Unit::Money(c);
    }
    rest.chars().find_map(|c| parse::currency_code(c.encode_utf8(&mut [0; 4]))).map_or(Unit::Plain, Unit::Money)
}

fn date_time(serial: f64, ymd: (u16, u8, u8, u8, u8, u8, u16)) -> Cell {
    let (y, m, d, hour, minute, ..) = ymd;
    // A serial below one is a clock time with no date.
    if (0.0..1.0).contains(&serial) {
        return Cell::Text(format!("{hour:02}:{minute:02}"));
    }
    match parse::valid(y as i32, m as u32, d as u32) {
        Some(day) => Cell::Date(day),
        None => Cell::Num(serial, Unit::Plain),
    }
}

fn iso_cell(s: &str) -> Cell {
    match parse::date(s) {
        Some(parse::Date::Exact(day)) => Cell::Date(day),
        _ => Cell::Text(s.to_string()),
    }
}

fn text_cell(s: &str) -> Cell {
    if s.trim().is_empty() {
        Cell::Empty
    } else {
        Cell::Text(s.to_string())
    }
}

fn data_cell(d: &Data) -> Cell {
    match d {
        Data::Int(i) => Cell::Num(*i as f64, Unit::Plain),
        Data::Float(f) => Cell::Num(*f, Unit::Plain),
        Data::String(s) => text_cell(s),
        Data::Bool(b) => Cell::Bool(*b),
        Data::DateTime(dt) if dt.is_duration() => Cell::Num(dt.as_f64() * 24.0, Unit::Plain),
        Data::DateTime(dt) => date_time(dt.as_f64(), dt.to_ymd_hms_milli()),
        Data::DateTimeIso(s) => iso_cell(s),
        Data::DurationIso(s) => text_cell(s),
        Data::Error(_) | Data::Empty => Cell::Empty,
    }
}

fn ref_cell(d: &DataRef, unit: Unit) -> Cell {
    match d {
        DataRef::Int(i) => Cell::Num(*i as f64, unit),
        DataRef::Float(f) => Cell::Num(*f, unit),
        DataRef::String(s) => text_cell(s),
        DataRef::SharedString(s) => text_cell(s),
        DataRef::Bool(b) => Cell::Bool(*b),
        DataRef::DateTime(dt) if dt.is_duration() => Cell::Num(dt.as_f64() * 24.0, Unit::Plain),
        DataRef::DateTime(dt) => date_time(dt.as_f64(), dt.to_ymd_hms_milli()),
        DataRef::DateTimeIso(s) => iso_cell(s),
        DataRef::DurationIso(s) => text_cell(s),
        DataRef::Error(_) | DataRef::Empty => Cell::Empty,
    }
}

fn xlsx_error(e: XlsxError) -> Error {
    match e {
        XlsxError::Password => Error::Password,
        _ => Error::Broken,
    }
}

fn xlsx(bytes: Vec<u8>) -> Result<Vec<Sheet>, Error> {
    let mut book = Xlsx::new(Cursor::new(bytes)).map_err(xlsx_error)?;
    let meta = book.sheets_metadata().to_vec();
    let worksheets = || meta.iter().filter(|s| s.typ == SheetType::WorkSheet);
    let visible = worksheets().any(|s| s.visible == SheetVisible::Visible);
    let names: Vec<String> = worksheets().filter(|s| !visible || s.visible == SheetVisible::Visible).map(|s| s.name.clone()).collect();

    let mut sheets = Vec::new();
    for name in names {
        let mut sheet = Sheet { name: name.clone(), ..Sheet::default() };
        sheet.merges = book
            .merge_cells_by_sheet_name(&name)
            .unwrap_or_default()
            .iter()
            .map(|d| Merge { top: d.start.0 as usize, left: d.start.1 as usize, bottom: d.end.0 as usize, right: d.end.1 as usize })
            .collect();
        let mut units: HashMap<usize, Unit> = HashMap::new();
        let mut reader = book.worksheet_cells_reader(&name).map_err(xlsx_error)?;
        while let Some((cell, style)) = reader.next_cell_with_style_id().map_err(xlsx_error)? {
            let unit = *units.entry(style).or_insert_with(|| {
                let format = reader.styles().get(style).and_then(|s| s.number_format.as_ref());
                format.map_or(Unit::Plain, |f| format_unit(&f.format_code))
            });
            let (row, col) = cell.get_position();
            sheet.set(row as usize, col as usize, ref_cell(cell.get_value(), unit));
        }
        sheets.push(sheet);
    }
    Ok(sheets)
}

/// The older formats come as one dense block per sheet, without number formats.
fn ranges<R>(book: &mut R, mut merges: impl FnMut(&mut R, &str) -> Vec<calamine::Dimensions>) -> Result<Vec<Sheet>, Error>
where
    R: Reader<Cursor<Vec<u8>>>,
{
    let mut sheets = Vec::new();
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        let mut sheet = Sheet { name: name.clone(), ..Sheet::default() };
        if let Some((top, left)) = range.start() {
            for (row, col, value) in range.used_cells() {
                sheet.set(top as usize + row, left as usize + col, data_cell(value));
            }
        }
        sheet.merges = merges(book, &name)
            .iter()
            .map(|d| Merge { top: d.start.0 as usize, left: d.start.1 as usize, bottom: d.end.0 as usize, right: d.end.1 as usize })
            .collect();
        sheets.push(sheet);
    }
    if sheets.is_empty() {
        return Err(Error::Broken);
    }
    Ok(sheets)
}

fn xls(bytes: Vec<u8>) -> Result<Vec<Sheet>, Error> {
    let mut book = Xls::new(Cursor::new(bytes)).map_err(|e| match e {
        XlsError::Password => Error::Password,
        _ => Error::Broken,
    })?;
    ranges(&mut book, |b, name| b.merge_cells_by_sheet_name(name).unwrap_or_default())
}

fn xlsb(bytes: Vec<u8>) -> Result<Vec<Sheet>, Error> {
    let mut book = Xlsb::new(Cursor::new(bytes)).map_err(|_| Error::Broken)?;
    ranges(&mut book, |_, _| Vec::new())
}

fn ods(bytes: Vec<u8>) -> Result<Vec<Sheet>, Error> {
    let mut book = Ods::new(Cursor::new(bytes)).map_err(|e| {
        if e.to_string().to_lowercase().contains("password") {
            Error::Password
        } else {
            Error::Broken
        }
    })?;
    ranges(&mut book, |_, _| Vec::new())
}

/// UTF-8 or UTF-16 by their marks, plain UTF-8, then Windows Arabic or Western.
fn decode(bytes: &[u8]) -> Result<String, Error> {
    if let Some((encoding, mark)) = encoding_rs::Encoding::for_bom(bytes) {
        return Ok(encoding.decode_without_bom_handling(&bytes[mark..]).0.into_owned());
    }
    if bytes.contains(&0) {
        return Err(Error::Broken);
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_string());
    }
    // Arabic words are runs of high bytes; accented Western letters stand alone among ASCII.
    let sample = &bytes[..bytes.len().min(200_000)];
    let (mut high, mut paired) = (0usize, 0usize);
    for (i, &b) in sample.iter().enumerate() {
        if b >= 0xC0 {
            high += 1;
            if (i > 0 && sample[i - 1] >= 0xC0) || sample.get(i + 1).is_some_and(|&n| n >= 0xC0) {
                paired += 1;
            }
        }
    }
    let encoding = if paired * 2 > high { encoding_rs::WINDOWS_1256 } else { encoding_rs::WINDOWS_1252 };
    Ok(encoding.decode_without_bom_handling(bytes).0.into_owned())
}

fn records(text: &str, delimiter: u8) -> csv::Reader<&[u8]> {
    csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(delimiter).from_reader(text.as_bytes())
}

/// The separator that cuts the first lines into the most even columns.
fn separator(text: &str) -> u8 {
    let mut best = (0.0, b',');
    for d in [b',', b';', b'\t', b'|'] {
        let counts: Vec<usize> = records(text, d).records().take(200).map_while(Result::ok).map(|r| r.len()).collect();
        let mut tally: HashMap<usize, usize> = HashMap::new();
        counts.iter().for_each(|&c| *tally.entry(c).or_default() += 1);
        let Some((&width, &times)) = tally.iter().filter(|(&w, _)| w > 1).max_by_key(|(&w, &n)| (n, w)) else { continue };
        let even = times as f64 / counts.len() as f64;
        // A separator the first line doesn't use is probably a decimal comma.
        let first = if counts.first() == Some(&1) { 0.5 } else { 1.0 };
        let score = even * even * first * (1.0 + (width.min(50) as f64).ln());
        if score > best.0 {
            best = (score, d);
        }
    }
    best.1
}

fn csv(bytes: Vec<u8>) -> Result<Vec<Sheet>, Error> {
    let text = decode(&bytes)?;
    if text.trim_start().starts_with("<?xml") || text.trim_start().starts_with('<') && text.contains("</") {
        return Err(Error::Broken);
    }
    // Excel's hint line, "sep=;".
    let (hint, body) = match text.split_once('\n') {
        Some((first, rest)) if first.trim_end().len() == 5 && first.to_lowercase().starts_with("sep=") => (Some(first.as_bytes()[4]), rest),
        _ => (None, text.as_str()),
    };
    let delimiter = hint.unwrap_or_else(|| {
        let head = &body[..body.char_indices().nth(64 * 1024).map_or(body.len(), |(i, _)| i)];
        separator(head)
    });
    let mut sheet = Sheet { name: String::new(), ..Sheet::default() };
    for (row, record) in records(body, delimiter).records().enumerate() {
        let record = record.map_err(|_| Error::Broken)?;
        let cells: Vec<Cell> = record.iter().take(MAX_COLUMNS).map(text_cell).collect();
        if cells.iter().any(|c| !c.is_empty()) {
            sheet.rows.resize_with(row, Vec::new);
            sheet.rows.push(cells);
        }
    }
    Ok(vec![sheet])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formats_name_their_unit() {
        assert_eq!(format_unit("0.0%"), Unit::Percent);
        assert_eq!(format_unit("$#,##0.00"), Unit::Money("$"));
        assert_eq!(format_unit("[$EGP-409] #,##0"), Unit::Money("EGP"));
        assert_eq!(format_unit("#,##0.00 \"ج.م\""), Unit::Money("EGP"));
        assert_eq!(format_unit("_([$€-2]* #,##0.00_)"), Unit::Money("€"));
        assert_eq!(format_unit("[$-409]d-mmm-yy"), Unit::Plain);
        assert_eq!(format_unit("#,##0;[Red]-#,##0"), Unit::Plain);
    }

    #[test]
    fn picks_encoding_and_separator() {
        let arabic = encoding_rs::WINDOWS_1256.encode("المدينة,المبلغ\nالقاهرة,5\n").0;
        assert!(decode(&arabic).unwrap().contains("القاهرة"));
        let french = encoding_rs::WINDOWS_1252.encode("nom;café\nRené;5\n").0;
        assert!(decode(&french).unwrap().contains("René"));
        assert_eq!(separator("a;b;c\n1,5;2;3\n4,5;5;6\n"), b';');
        assert_eq!(separator("a,b\n\"x;y\",2\n"), b',');
        assert_eq!(separator("a\tb\n1\t2\n"), b'\t');
    }
}
