//! Writes the test files and their known answers into `testdata/`, from a fixed seed.
//!
//! `cargo run -p sheetdash-core --example make_testdata` for the small files,
//! add `-- --big` for the two 100,000-row ones.
//!
//! The answers are added up here while the rows are made, never by the code under test.

use rust_xlsxwriter::{ExcelDateTime, Format, Workbook, XlsxError};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

/// xorshift64*: the same numbers on every machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, low: u64, high: u64) -> u64 {
        low + (self.next() >> 16) % (high - low + 1)
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.range(0, items.len() as u64 - 1) as usize]
    }
}

const CITIES: [&str; 5] = ["Cairo", "Alexandria", "Giza", "Mansoura", "Aswan"];
const PRODUCTS: [(&str, u64); 8] = [("Desk", 2400), ("Chair", 850), ("Lamp", 320), ("Shelf", 610), ("Monitor", 4200), ("Keyboard", 450), ("Mouse", 210), ("Cabinet", 1750)];
const MONTH_DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("testdata")
}

fn answers(name: &str, value: Value) {
    fs::write(folder().join(format!("{name}.json")), serde_json::to_string_pretty(&value).unwrap()).unwrap();
}

/// A date in 2025, spread evenly and in order over the year.
fn day_of(i: usize, rows: usize) -> (u32, u32) {
    let mut day = (i * 365 / rows) as u32;
    for (m, &len) in MONTH_DAYS.iter().enumerate() {
        if day < len {
            return (m as u32 + 1, day + 1);
        }
        day -= len;
    }
    (12, 31)
}

struct Sale {
    month: u32,
    day: u32,
    order: String,
    city: &'static str,
    product: &'static str,
    units: u64,
    price: u64,
}

impl Sale {
    fn amount(&self) -> u64 {
        self.units * self.price
    }
}

fn sales(rng: &mut Rng, rows: usize) -> Vec<Sale> {
    (0..rows)
        .map(|i| {
            let (month, day) = day_of(i, rows);
            // Cairo sells most, so there is something to find.
            let city = if rng.range(0, 9) < 4 { CITIES[0] } else { *rng.pick(&CITIES) };
            let &(product, price) = rng.pick(&PRODUCTS);
            Sale { month, day, order: format!("SO-{:06}", 1000 + i), city, product, units: rng.range(1, 9), price }
        })
        .collect()
}

const SALES_HEADER: [&str; 7] = ["Date", "Order ID", "City", "Product", "Units", "Unit Price", "Amount"];

fn sales_answers(rows: &[Sale]) -> Value {
    let amount: u64 = rows.iter().map(Sale::amount).sum();
    let units: u64 = rows.iter().map(|s| s.units).sum();
    let cairo: u64 = rows.iter().filter(|s| s.city == "Cairo").map(Sale::amount).sum();
    let january: u64 = rows.iter().filter(|s| s.month == 1).map(Sale::amount).sum();
    json!({
        "rows": rows.len(),
        "columns": SALES_HEADER,
        "kinds": {"Date": "date", "Order ID": "id", "City": "place", "Product": "category", "Units": "number", "Unit Price": "money", "Amount": "money"},
        "sums": {"Amount": amount, "Units": units},
        "groups": {"column": "City", "value": "Cairo", "sum": cairo},
        "january": january,
        "currency": "EGP"
    })
}

fn sales_xlsx(path: &str, rows: &[Sale]) -> Result<(), XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("Sales")?;
    let bold = Format::new().set_bold();
    let date = Format::new().set_num_format("yyyy-mm-dd");
    let money = Format::new().set_num_format("#,##0.00 \"EGP\"");
    for (c, name) in SALES_HEADER.iter().enumerate() {
        sheet.write_with_format(0, c as u16, *name, &bold)?;
    }
    for (i, s) in rows.iter().enumerate() {
        let r = i as u32 + 1;
        sheet.write_with_format(r, 0, &ExcelDateTime::from_ymd(2025, s.month as u8, s.day as u8)?, &date)?;
        sheet.write(r, 1, &s.order)?;
        sheet.write(r, 2, s.city)?;
        sheet.write(r, 3, s.product)?;
        sheet.write(r, 4, s.units as f64)?;
        sheet.write_with_format(r, 5, s.price as f64, &money)?;
        sheet.write_with_format(r, 6, s.amount() as f64, &money)?;
    }
    book.save(folder().join(path))?;
    Ok(())
}

fn sales_csv(rows: &[Sale]) -> String {
    let mut out = SALES_HEADER.join(",") + "\n";
    for s in rows {
        writeln!(out, "2025-{:02}-{:02},{},{},{},{},{},{}", s.month, s.day, s.order, s.city, s.product, s.units, s.price, s.amount()).unwrap();
    }
    out
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Titles, blank rows, subtotals, notes, a repeated header, mixed spellings and numbers written as text.
fn messy(rng: &mut Rng) -> Result<(), XlsxError> {
    let rows = sales(rng, 240);
    let mut book = Workbook::new();
    let notes = book.add_worksheet();
    notes.set_name("Read me")?;
    notes.write(0, 0, "Export from the old system")?;

    let sheet = book.add_worksheet();
    sheet.set_name("Sales 2025")?;
    let title = Format::new().set_bold().set_font_size(16);
    let header = ["Order Date", "Customer", "City", "Product", "Units", "Amount"];
    sheet.merge_range(0, 0, 0, 5, "Quarterly sales report - 2025", &title)?;
    let write_header = |sheet: &mut rust_xlsxwriter::Worksheet, r: u32| -> Result<(), XlsxError> {
        for (c, name) in header.iter().enumerate() {
            sheet.write_with_format(r, c as u16, *name, &Format::new().set_bold())?;
        }
        Ok(())
    };
    write_header(sheet, 2)?;

    let customers = ["Nile Traders", "Total Energies", "Delta Supplies", "Horus Ltd", "Pyramid Co"];
    let (mut r, mut total, mut units, mut month, mut month_total, mut month_units) = (3u32, 0u64, 0u64, 1u32, 0u64, 0u64);
    let (mut set_aside, mut energies) = (0, 0u64);
    let subtotal = |sheet: &mut rust_xlsxwriter::Worksheet, r: u32, label: &str, units: u64, amount: u64| -> Result<(), XlsxError> {
        sheet.write(r, 0, label)?;
        sheet.write(r, 4, units as f64)?;
        sheet.write(r, 5, amount as f64)?;
        Ok(())
    };
    for (i, s) in rows.iter().enumerate() {
        if s.month != month {
            subtotal(sheet, r, "Subtotal", month_units, month_total)?;
            set_aside += 1;
            r += 2; // and a blank row
            (month, month_total, month_units) = (s.month, 0, 0);
        }
        if i == 100 {
            sheet.write(r, 0, "Prices include delivery")?;
            r += 1;
        }
        if i == 150 {
            write_header(sheet, r)?;
            r += 1;
        }
        let customer = *rng.pick(&customers);
        // The same city typed three ways.
        let city = match i % 11 {
            0 => format!("{} ", s.city.to_lowercase()),
            1 => s.city.to_uppercase(),
            _ => s.city.to_string(),
        };
        sheet.write(r, 0, format!("{:02}/{:02}/2025", s.day, s.month))?;
        sheet.write(r, 1, customer)?;
        sheet.write(r, 2, city)?;
        sheet.write(r, 3, s.product)?;
        sheet.write(r, 4, s.units as f64)?;
        if i % 7 == 3 {
            sheet.write(r, 5, format!("{}.00", thousands(s.amount())))?;
        } else {
            sheet.write(r, 5, s.amount() as f64)?;
        }
        r += 1;
        total += s.amount();
        units += s.units;
        month_total += s.amount();
        month_units += s.units;
        if customer == "Total Energies" {
            energies += 1;
        }
    }
    subtotal(sheet, r, "Subtotal", month_units, month_total)?;
    subtotal(sheet, r + 2, "Grand Total", units, total)?;
    set_aside += 2;
    book.save(folder().join("messy_sales.xlsx"))?;
    answers(
        "messy_sales",
        json!({
            "sheet": "Sales 2025",
            "header_row": 3,
            "rows": rows.len(),
            "columns": header,
            "kinds": {"Order Date": "date", "Customer": "category", "City": "place", "Product": "category", "Units": "number", "Amount": "money"},
            "sums": {"Amount": total, "Units": units},
            "totals_removed": set_aside,
            "energies_rows": energies,
            "cities": CITIES.len()
        }),
    );
    Ok(())
}

fn arabic_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32(0x0660 + c as u32 - '0' as u32).unwrap(),
            ',' => '٬',
            '.' => '٫',
            c => c,
        })
        .collect()
}

/// Arabic headers and words, Arabic-Indic digits, a currency word and a total row.
fn arabic(rng: &mut Rng) {
    let cities = ["القاهرة", "الإسكندرية", "الجيزة", "المنصورة"];
    let products = [("مكتب", 2400u64), ("كرسي", 850), ("مصباح", 320), ("رف", 610), ("شاشة", 4200)];
    let header = ["التاريخ", "المدينة", "المنتج", "الكمية", "سعر الوحدة", "المبلغ"];
    let mut out = String::from("\u{FEFF}") + &header.join(",") + "\n";
    let rows = 180;
    let (mut total, mut units, mut cairo) = (0u64, 0u64, 0u64);
    for i in 0..rows {
        let (month, day) = day_of(i, rows);
        let city = if rng.range(0, 9) < 4 { cities[0] } else { *rng.pick(&cities) };
        let &(product, price) = rng.pick(&products);
        let n = rng.range(1, 9);
        let amount = n * price;
        total += amount;
        units += n;
        if city == cities[0] {
            cairo += amount;
        }
        let date = arabic_digits(&format!("{day:02}/{month:02}/2025"));
        writeln!(out, "{date},{city},{product},{},{},\"{} ج.م\"", arabic_digits(&n.to_string()), arabic_digits(&price.to_string()), arabic_digits(&thousands(amount))).unwrap();
    }
    writeln!(out, "المجموع,,,{},,\"{} ج.م\"", arabic_digits(&units.to_string()), arabic_digits(&thousands(total))).unwrap();
    fs::write(folder().join("arabic_sales.csv"), out).unwrap();
    answers(
        "arabic_sales",
        json!({
            "rows": rows,
            "columns": header,
            "kinds": {"التاريخ": "date", "المدينة": "place", "المنتج": "category", "الكمية": "number", "سعر الوحدة": "money", "المبلغ": "money"},
            "sums": {"المبلغ": total, "الكمية": units},
            "groups": {"column": "المدينة", "value": cities[0], "sum": cairo},
            "currency": "EGP",
            "rtl": true,
            "totals_removed": 1
        }),
    );
}

fn grades(rng: &mut Rng) -> Result<(), XlsxError> {
    let first = ["Omar", "Sara", "Youssef", "Mariam", "Ahmed", "Nour", "Hana", "Karim", "Laila", "Tarek"];
    let last = ["Hassan", "Ibrahim", "Fathy", "Mostafa", "Salah", "Adel", "Zaki", "Naguib", "Farid", "Sabry", "Mansour", "Ezz"];
    let header = ["Student ID", "Student Name", "Class", "Math", "Science", "English", "Attendance %"];
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let percent = Format::new().set_num_format("0%");
    for (c, name) in header.iter().enumerate() {
        sheet.write(0, c as u16, *name)?;
    }
    let rows = 120;
    let (mut math, mut science, mut english, mut attendance) = (0u64, 0u64, 0u64, 0u64);
    for i in 0..rows {
        let r = i as u32 + 1;
        let class = *rng.pick(&["10A", "10B", "10C"]);
        let m = rng.range(45, 99) + if class == "10B" { 1 } else { 0 };
        let s = rng.range(50, 100);
        let e = rng.range(40, 100);
        let a = rng.range(70, 100);
        (math, science, english, attendance) = (math + m, science + s, english + e, attendance + a);
        sheet.write(r, 0, (2025000 + i) as f64)?;
        sheet.write(r, 1, format!("{} {}", first[i % first.len()], last[i / first.len() % last.len()]))?;
        sheet.write(r, 2, class)?;
        sheet.write(r, 3, m as f64)?;
        sheet.write(r, 4, s as f64)?;
        sheet.write(r, 5, e as f64)?;
        sheet.write_with_format(r, 6, a as f64 / 100.0, &percent)?;
    }
    book.save(folder().join("grades.xlsx"))?;
    let mean = |n: u64| n as f64 / rows as f64;
    answers(
        "grades",
        json!({
            "rows": rows,
            "columns": header,
            "kinds": {"Student ID": "id", "Student Name": "text", "Class": "category", "Math": "number", "Science": "number", "English": "number", "Attendance %": "percent"},
            "averages": {"Math": mean(math), "Science": mean(science), "English": mean(english), "Attendance %": mean(attendance), "Overall average": mean(math + science + english) / 3.0}
        }),
    );
    Ok(())
}

/// Personal spending, mostly in pounds with a few dollar rows that must not be added in.
fn expenses(rng: &mut Rng) {
    let categories = [("Food", 40, 600), ("Transport", 15, 200), ("Rent", 6000, 6000), ("Bills", 150, 900), ("Fun", 80, 1200), ("Health", 100, 1500)];
    let header = ["Date", "Category", "Description", "Amount", "Currency", "Payment Method"];
    let mut out = header.join(",") + "\n";
    let rows = 200;
    let (mut total, mut dollars, mut food) = (0.0f64, 0, 0.0f64);
    for i in 0..rows {
        let (month, day) = day_of(i, rows);
        let &(category, low, high) = rng.pick(&categories);
        let piastres = rng.range(low * 100, high * 100);
        let amount = piastres as f64 / 100.0;
        let currency = if i % 23 == 7 { "USD" } else { "EGP" };
        let method = *rng.pick(&["Cash", "Card", "Instapay"]);
        if currency == "EGP" {
            total += amount;
            if category == "Food" {
                food += amount;
            }
        } else {
            dollars += 1;
        }
        writeln!(out, "2025-{month:02}-{day:02},{category},\"{category}, paid at shop {}\",{amount:.2},{currency},{method}", rng.range(1, 40)).unwrap();
    }
    fs::write(folder().join("expenses.csv"), out).unwrap();
    answers(
        "expenses",
        json!({
            "rows": rows,
            "columns": header,
            "kinds": {"Date": "date", "Category": "category", "Amount": "money", "Currency": "text", "Payment Method": "category"},
            "sums": {"Amount": (total * 100.0).round() / 100.0},
            "groups": {"column": "Category", "value": "Food", "sum": (food * 100.0).round() / 100.0},
            "currency": "EGP",
            "left_out": dollars
        }),
    );
}

/// A product list with no dates at all.
fn catalog(rng: &mut Rng) -> Result<(), XlsxError> {
    let header = ["SKU", "Product Name", "Category", "Supplier", "Price", "Stock", "Rating"];
    let adjectives = ["Classic", "Compact", "Deluxe", "Eco", "Folding", "Heavy", "Light", "Smart"];
    let nouns = ["Desk", "Chair", "Lamp", "Shelf", "Bin", "Stand", "Tray", "Rack", "Board", "Box"];
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let money = Format::new().set_num_format("$#,##0.00");
    for (c, name) in header.iter().enumerate() {
        sheet.write(0, c as u16, *name)?;
    }
    let rows = 80;
    let (mut price, mut stock) = (0u64, 0u64);
    for i in 0..rows {
        let r = i as u32 + 1;
        let cents = rng.range(500, 40_000);
        let n = rng.range(0, 120);
        price += cents;
        stock += n;
        sheet.write(r, 0, format!("SKU-{:04}", i + 1))?;
        sheet.write(r, 1, format!("{} {}", adjectives[i % 8], nouns[i / 8]))?;
        sheet.write(r, 2, *rng.pick(&["Furniture", "Lighting", "Storage", "Office"]))?;
        sheet.write(r, 3, *rng.pick(&["Acme", "Globex", "Initech", "Umbra", "Vandelay", "Hooli", "Stark"]))?;
        sheet.write_with_format(r, 4, cents as f64 / 100.0, &money)?;
        sheet.write(r, 5, n as f64)?;
        sheet.write(r, 6, rng.range(20, 50) as f64 / 10.0)?;
    }
    book.save(folder().join("catalog.xlsx"))?;
    answers(
        "catalog",
        json!({
            "rows": rows,
            "columns": header,
            "kinds": {"SKU": "id", "Product Name": "text", "Category": "category", "Supplier": "category", "Price": "money", "Stock": "number", "Rating": "number"},
            "sums": {"Stock": stock},
            "averages": {"Price": price as f64 / 100.0 / rows as f64},
            "currency": "$"
        }),
    );
    Ok(())
}

fn main() -> Result<(), XlsxError> {
    let dir = folder();
    fs::create_dir_all(&dir).unwrap();
    let mut rng = Rng(0x5EED_2026);

    if std::env::args().any(|a| a == "--big") {
        let rows = sales(&mut rng, 100_000);
        fs::write(dir.join("big_100k.csv"), sales_csv(&rows)).unwrap();
        sales_xlsx("big_100k.xlsx", &rows)?;
        answers("big_100k", sales_answers(&rows));
        println!("wrote big_100k.csv and big_100k.xlsx");
        return Ok(());
    }

    let clean = sales(&mut rng, 600);
    sales_xlsx("clean_sales.xlsx", &clean)?;
    answers("clean_sales", sales_answers(&clean));
    messy(&mut rng)?;
    arabic(&mut rng);
    grades(&mut rng)?;
    expenses(&mut rng);
    catalog(&mut rng)?;

    // Doubtful on purpose, so the app has something to ask: an unclear date order, rival totals.
    let doubtful: Vec<String> = (0..60).map(|i| format!("{}/{}/2025,B{},{},{},{}", (i * 7) % 12 + 1, (i * 5) % 12 + 1, i % 3, 100 + (i * 37) % 800, 90 + (i * 53) % 800, 5 + i % 40)).collect();
    fs::write(dir.join("questions.csv"), format!("Date,Branch,Revenue,Total Sales,Net\n{}", doubtful.join("\n"))).unwrap();

    // Files that must be refused politely.
    let mut empty = Workbook::new();
    empty.add_worksheet();
    empty.save(dir.join("empty.xlsx"))?;
    fs::write(dir.join("empty.csv"), "").unwrap();
    let mut junk = b"PK\x03\x04".to_vec();
    junk.extend((0..4096).map(|_| rng.next() as u8));
    fs::write(dir.join("broken.xlsx"), &junk).unwrap();
    println!("wrote the test files to {}", dir.display());
    Ok(())
}
