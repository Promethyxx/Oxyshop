//! CSV and xlsx exchange files. The import reads exactly what the export writes.

use crate::domain::categories::display_name;
use crate::domain::data::{AppState, ExpiryItem, ExpiryLot, StockItem, Tolerance, ToleranceUnit};
use crate::domain::expiry;
use crate::domain::wishlist::{format_price, parse_details};
use calamine::{Data, Reader, Xlsx, open_workbook};
use rust_xlsxwriter::{Format, Workbook};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SheetFormat {
    Csv,
    Xlsx,
}

impl SheetFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
        }
    }
}

const STOCK: &str = "stock";
const SHOPPING: &str = "shopping";
const WISHLIST: &str = "wishlist";
const EXPIRY: &str = "expiry";

const LISTS: [(&str, &[&str]); 4] = [
    (
        STOCK,
        &[
            "category",
            "name",
            "qty",
            "target",
            "tolerance",
            "tolerance_unit",
        ],
    ),
    (SHOPPING, &["category", "name", "to_buy", "checked"]),
    (
        WISHLIST,
        &["name", "price", "qty", "shop", "style", "urgency"],
    ),
    (EXPIRY, &["category", "name", "qty", "date"]),
];

const CSV_HEADER: [&str; 14] = [
    "list",
    "category",
    "name",
    "qty",
    "target",
    "tolerance",
    "tolerance_unit",
    "to_buy",
    "checked",
    "price",
    "shop",
    "style",
    "urgency",
    "date",
];

const NUMERIC: [&str; 6] = ["qty", "target", "tolerance", "to_buy", "price", "urgency"];

/// One list: rows of cells in the column order of `LISTS`, with their line
/// number in the file they were read from.
struct Table {
    list: &'static str,
    columns: &'static [&'static str],
    rows: Vec<(usize, Vec<String>)>,
}

impl Table {
    fn new(index: usize) -> Self {
        let (list, columns) = LISTS[index];
        Self {
            list,
            columns,
            rows: Vec::new(),
        }
    }

    fn push(&mut self, cells: Vec<String>) {
        self.rows.push((self.rows.len() + 2, cells));
    }
}

fn unit_name(unit: ToleranceUnit) -> &'static str {
    match unit {
        ToleranceUnit::Day => "day",
        ToleranceUnit::Month => "month",
        ToleranceUnit::Year => "year",
    }
}

fn tables(state: &AppState) -> [Table; 4] {
    let mut all = [0, 1, 2, 3].map(Table::new);
    let [stock, shopping, wishlist, lots] = &mut all;

    for item in &state.stock {
        stock.push(vec![
            item.cat.clone(),
            item.name.clone(),
            item.qty.to_string(),
            item.obj.to_string(),
            item.tolerance
                .map(|t| t.value.to_string())
                .unwrap_or_default(),
            item.tolerance
                .map(|t| unit_name(t.unit).to_string())
                .unwrap_or_default(),
        ]);

        let need = item.obj.saturating_sub(item.qty).max(0);
        let checked = state
            .checked
            .get(&AppState::checked_key(&item.cat, &item.name))
            .copied()
            .unwrap_or(false);
        if need > 0 || checked {
            shopping.push(vec![
                item.cat.clone(),
                item.name.clone(),
                need.to_string(),
                checked.to_string(),
            ]);
        }
    }

    for extra in &state.offstock {
        shopping.push(vec![
            String::new(),
            extra.name.clone(),
            String::new(),
            extra.done.to_string(),
        ]);
    }

    for name in &state.wishlist {
        let d = state.wish_details(name);
        wishlist.push(vec![
            name.clone(),
            d.price_cents.map(format_price).unwrap_or_default(),
            d.qty.to_string(),
            d.shop,
            d.style,
            d.urgency.map(|u| u.to_string()).unwrap_or_default(),
        ]);
    }

    for item in &state.expiry {
        for lot in &item.lots {
            if let Some(date) = &lot.date {
                lots.push(vec![
                    item.cat.clone(),
                    item.name.clone(),
                    lot.qty.to_string(),
                    date.clone(),
                ]);
            }
        }
    }
    all
}

pub fn export(path: &Path, state: &AppState, format: SheetFormat) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    match format {
        SheetFormat::Csv => write_csv(path, &tables(state)),
        SheetFormat::Xlsx => write_xlsx(path, &tables(state)),
    }
}

/// Whether a spreadsheet program would run the cell, or did before it was guarded.
fn is_formula(cell: &str) -> bool {
    cell.trim_start_matches('\'')
        .starts_with(['=', '+', '-', '@', '\t', '\r'])
        && cell.parse::<f64>().is_err()
}

fn guard_formula(cell: &str) -> std::borrow::Cow<'_, str> {
    if is_formula(cell) {
        format!("'{cell}").into()
    } else {
        cell.into()
    }
}

fn unguard_formula(cell: &str) -> &str {
    cell.strip_prefix('\'')
        .filter(|rest| is_formula(rest))
        .unwrap_or(cell)
}

fn write_csv(path: &Path, tables: &[Table]) -> Result<(), String> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer("\u{feff}".as_bytes().to_vec());
    writer.write_record(CSV_HEADER).map_err(|e| e.to_string())?;
    for table in tables {
        for (_, cells) in &table.rows {
            let record = CSV_HEADER.iter().map(|column| {
                if *column == "list" {
                    return table.list;
                }
                table
                    .columns
                    .iter()
                    .position(|c| c == column)
                    .and_then(|i| cells.get(i))
                    .map_or("", String::as_str)
            });
            let record = record.map(|cell| guard_formula(cell).into_owned());
            writer.write_record(record).map_err(|e| e.to_string())?;
        }
    }
    let bytes = writer.into_inner().map_err(|e| e.to_string())?;
    save(path, &bytes)
}

fn write_xlsx(path: &Path, tables: &[Table]) -> Result<(), String> {
    let bold = Format::new().set_bold();
    let mut book = Workbook::new();
    for table in tables {
        let sheet = book.add_worksheet();
        sheet.set_name(table.list).map_err(|e| e.to_string())?;
        for (col, title) in (0u16..).zip(table.columns) {
            sheet
                .write_string_with_format(0, col, *title, &bold)
                .map_err(|e| e.to_string())?;
            sheet.set_column_width(col, 16).map_err(|e| e.to_string())?;
        }
        for (row, (_, cells)) in (1u32..).zip(&table.rows) {
            for ((col, title), text) in (0u16..).zip(table.columns).zip(cells) {
                if text.is_empty() {
                    continue;
                }
                let number = NUMERIC
                    .contains(title)
                    .then(|| text.parse::<f64>().ok())
                    .flatten();
                match number {
                    Some(n) => sheet.write_number(row, col, n),
                    None => sheet.write_string(row, col, text),
                }
                .map_err(|e| e.to_string())?;
            }
        }
    }
    let bytes = book.save_to_buffer().map_err(|e| e.to_string())?;
    save(path, &bytes)
}

/// Replaces the file in one step where the folder allows it. A file picked through
/// the Flatpak portal only accepts a direct write.
fn save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = std::path::PathBuf::from(tmp);
    if std::fs::write(&tmp, bytes)
        .and_then(|()| std::fs::rename(&tmp, path))
        .is_ok()
    {
        return Ok(());
    }
    let _ = std::fs::remove_file(&tmp);
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

fn read_csv(path: &Path) -> Result<Vec<Table>, String> {
    let text = crate::limits::read_file(path)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    // Spreadsheet programs may save with semicolons depending on the locale
    let header = text.lines().next().unwrap_or_default();
    let delimiter = if header.contains(';') { b';' } else { b',' };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    if reader.headers().map_err(|e| e.to_string())? != CSV_HEADER.as_slice() {
        return Err(format!("CSV: {}", CSV_HEADER.join(",")));
    }

    let mut all: Vec<Table> = (0..LISTS.len()).map(Table::new).collect();
    for record in reader.records() {
        let record = record.map_err(|e| e.to_string())?;
        let line = record.position().map_or(0, |p| p.line() as usize);
        let list = record.get(0).unwrap_or_default();
        let Some(table) = all.iter_mut().find(|t| t.list == list) else {
            return Err(format!("CSV, {line}: list"));
        };
        let cells = table
            .columns
            .iter()
            .map(|column| {
                CSV_HEADER
                    .iter()
                    .position(|h| h == column)
                    .and_then(|i| record.get(i))
                    .map(unguard_formula)
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        table.rows.push((line, cells));
    }
    Ok(all)
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::DateTime(value) => {
            let (year, month, day, ..) = value.to_ymd_hms_milli();
            format!("{year:04}-{month:02}-{day:02}")
        }
        other => other.to_string(),
    }
}

fn read_xlsx(path: &Path) -> Result<Vec<Table>, String> {
    crate::limits::check_file(path)?;
    let mut book: Xlsx<_> = open_workbook(path).map_err(|e: calamine::XlsxError| e.to_string())?;
    let names = book.sheet_names();
    let mut all = Vec::new();
    for mut table in (0..LISTS.len()).map(Table::new) {
        if !names.iter().any(|n| n == table.list) {
            continue;
        }
        let range = book
            .worksheet_range(table.list)
            .map_err(|e| e.to_string())?;
        let first = range.start().map_or(0, |(row, _)| row as usize);
        let mut rows = range.rows();
        let header: Vec<String> = rows
            .next()
            .map(|r| r.iter().map(cell_text).collect())
            .unwrap_or_default();
        if header != table.columns {
            return Err(format!("{}: {}", table.list, table.columns.join(",")));
        }
        for (index, row) in rows.enumerate() {
            let cells: Vec<String> = row.iter().map(cell_text).collect();
            if cells.iter().any(|c| !c.is_empty()) {
                table.rows.push((first + index + 2, cells));
            }
        }
        all.push(table);
    }
    if all.is_empty() {
        return Err(format!("xlsx: {STOCK}, {SHOPPING}, {WISHLIST}, {EXPIRY}"));
    }
    Ok(all)
}

struct Row<'a> {
    table: &'a Table,
    line: usize,
    cells: &'a [String],
}

impl Row<'_> {
    fn text(&self, column: &str) -> &str {
        self.table
            .columns
            .iter()
            .position(|c| *c == column)
            .and_then(|i| self.cells.get(i))
            .map_or("", |s| s.trim())
    }

    fn error(&self, column: &str) -> String {
        format!("{}, {}: {column}", self.table.list, self.line)
    }

    fn required(&self, column: &str) -> Result<String, String> {
        match self.text(column) {
            "" => Err(self.error(column)),
            text => Ok(text.to_string()),
        }
    }

    fn count(&self, column: &str) -> Result<i32, String> {
        self.text(column)
            .parse::<i32>()
            .ok()
            .filter(|n| *n >= 0)
            .ok_or_else(|| self.error(column))
    }

    /// The stored name of a category, also when the file has the translated one.
    fn category(&self, state: &AppState) -> Result<String, String> {
        let text = self.required("category")?;
        if state.categories.iter().any(|c| c.name == text) {
            return Ok(text);
        }
        Ok(state
            .categories
            .iter()
            .find(|c| display_name(&c.name) == text)
            .map_or(text, |c| c.name.clone()))
    }
}

fn rows(table: &Table) -> impl Iterator<Item = Row<'_>> {
    table.rows.iter().map(move |(line, cells)| Row {
        table,
        line: *line,
        cells,
    })
}

fn tolerance(row: &Row) -> Result<Option<Tolerance>, String> {
    if row.text("tolerance").is_empty() {
        return Ok(None);
    }
    let unit = match row.text("tolerance_unit") {
        "day" => ToleranceUnit::Day,
        "month" => ToleranceUnit::Month,
        "year" => ToleranceUnit::Year,
        _ => return Err(row.error("tolerance_unit")),
    };
    Ok(Some(Tolerance {
        value: row.count("tolerance")?,
        unit,
    }))
}

/// Replaces every list that has at least one row in the file. Nothing changes
/// when a row is wrong. Returns the number of rows imported.
pub fn import(path: &Path, state: &mut AppState, format: SheetFormat) -> Result<usize, String> {
    let tables = match format {
        SheetFormat::Csv => read_csv(path)?,
        SheetFormat::Xlsx => read_xlsx(path)?,
    };
    let mut next = state.clone();
    let mut count = 0;

    // In the order of `LISTS`: the stock comes before the lists that refer to it
    for table in tables.iter().filter(|t| !t.rows.is_empty()) {
        match table.list {
            STOCK => {
                next.stock = rows(table)
                    .map(|row| {
                        Ok(StockItem {
                            cat: row.category(state)?,
                            name: row.required("name")?,
                            qty: row.count("qty")?,
                            obj: row.count("target")?,
                            tolerance: tolerance(&row)?,
                        })
                    })
                    .collect::<Result<_, String>>()?;
                let stock = &next.stock;
                let kept =
                    |cat: &str, name: &str| stock.iter().any(|s| s.cat == cat && s.name == name);
                next.expiry.retain(|e| kept(&e.cat, &e.name));
                next.checked.retain(|key, _| {
                    stock
                        .iter()
                        .any(|s| AppState::checked_key(&s.cat, &s.name) == *key)
                });
            }
            SHOPPING => {
                next.checked.clear();
                next.offstock.clear();
                for row in rows(table) {
                    let name = row.required("name")?;
                    let checked = match row.text("checked").to_lowercase().as_str() {
                        "true" => true,
                        "false" => false,
                        _ => return Err(row.error("checked")),
                    };
                    // No category: an item that is not in the stock
                    if row.text("category").is_empty() {
                        if !next.offstock_add(&name) {
                            return Err(row.error("name"));
                        }
                        next.offstock_toggle(&name, checked);
                    } else {
                        let key = AppState::checked_key(&row.category(state)?, &name);
                        next.checked.insert(key, checked);
                    }
                }
            }
            WISHLIST => {
                next.wishlist.clear();
                next.wish_details.clear();
                for row in rows(table) {
                    let name = row.required("name")?;
                    let details = parse_details(
                        row.text("price"),
                        row.text("qty"),
                        row.text("shop"),
                        row.text("style"),
                        row.text("urgency"),
                    )
                    .ok_or_else(|| row.error("price, qty, urgency"))?;
                    if !next.wish_add(&name) || next.wish_update(&name, &name, details).is_err() {
                        return Err(row.error("name"));
                    }
                }
            }
            EXPIRY => {
                let mut items: Vec<ExpiryItem> = Vec::new();
                for row in rows(table) {
                    let cat = row.category(state)?;
                    let name = row.required("name")?;
                    let date =
                        expiry::from_iso(row.text("date")).ok_or_else(|| row.error("date"))?;
                    let lot = ExpiryLot {
                        qty: row.count("qty")?,
                        date: Some(expiry::to_iso(date)),
                    };
                    match items.iter_mut().find(|e| e.cat == cat && e.name == name) {
                        Some(item) => item.lots.push(lot),
                        None => items.push(ExpiryItem {
                            name,
                            cat,
                            lots: vec![lot],
                        }),
                    }
                }
                next.expiry = items;
            }
            _ => continue,
        }
        count += table.rows.len();
    }

    next.migrate();
    let dated: Vec<(String, String)> = next
        .expiry
        .iter()
        .map(|e| (e.cat.clone(), e.name.clone()))
        .collect();
    for (cat, name) in dated {
        next.expiry_cover(&cat, &name);
    }
    *state = next;
    Ok(count)
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    fn sample() -> AppState {
        let mut state = AppState::with_defaults();
        state.stock = vec![
            StockItem {
                name: "Lait, \"entier\"; 1L".into(),
                cat: "Boissons".into(),
                qty: 1,
                obj: 4,
                tolerance: Some(Tolerance {
                    value: 2,
                    unit: ToleranceUnit::Month,
                }),
            },
            StockItem {
                name: "=Riz".into(),
                cat: "Nourriture".into(),
                qty: 3,
                obj: 1,
                tolerance: None,
            },
        ];
        state
            .checked
            .insert("Boissons:Lait, \"entier\"; 1L".into(), true);
        state.expiry_add_lot("Nourriture", "=Riz", 2, expiry::from_iso("2027-01-31"));
        state.offstock_add("Piles");
        state.offstock_add("Ampoule");
        state.offstock_toggle("Ampoule", true);
        state.wish_add("Vélo");
        let _ = state.wish_update(
            "Vélo",
            "Vélo",
            parse_details("249.50", "2", "Shop", "Sport", "1").unwrap_or_default(),
        );
        state
    }

    fn snapshot(state: &AppState) -> Vec<(&'static str, Vec<Vec<String>>)> {
        tables(state)
            .into_iter()
            .map(|t| (t.list, t.rows.into_iter().map(|r| r.1).collect()))
            .collect()
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("oxyshop_sheets_{}_{name}", std::process::id()))
    }

    #[test]
    fn what_is_exported_is_imported_unchanged() -> Outcome {
        for format in [SheetFormat::Csv, SheetFormat::Xlsx] {
            let path = scratch(&format!("round.{}", format.extension()));
            let source = sample();
            export(&path, &source, format)?;
            let mut target = AppState::with_defaults();
            assert_eq!(import(&path, &mut target, format)?, 7);
            assert_eq!(snapshot(&target), snapshot(&source));
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    #[test]
    fn a_wrong_row_changes_nothing() -> Outcome {
        let path = scratch("wrong.csv");
        export(&path, &sample(), SheetFormat::Csv)?;
        let text = std::fs::read_to_string(&path)?.replace("2027-01-31", "31.01.2027");
        std::fs::write(&path, text)?;
        let mut target = AppState::with_defaults();
        let result = import(&path, &mut target, SheetFormat::Csv);
        assert!(result.is_err_and(|e| e.starts_with("expiry, ") && e.ends_with(": date")));
        assert!(target.stock.is_empty());
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn lists_missing_from_the_file_are_kept() -> Outcome {
        let path = scratch("partial.csv");
        let mut wishes = AppState::default();
        wishes.wish_add("Lampe");
        export(&path, &wishes, SheetFormat::Csv)?;
        let mut target = sample();
        import(&path, &mut target, SheetFormat::Csv)?;
        assert_eq!(target.wishlist, ["Lampe"]);
        assert_eq!(target.stock.len(), 2);
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn formulas_are_neutralised_and_read_back() {
        for cell in [
            "=1+1", "+x", "-x", "@cmd", "'=kept", "Milk", "-5", "'quoted'",
        ] {
            assert_eq!(unguard_formula(&guard_formula(cell)), cell);
        }
        assert_eq!(guard_formula("=1+1"), "'=1+1");
        assert_eq!(guard_formula("-5"), "-5");
    }
}
