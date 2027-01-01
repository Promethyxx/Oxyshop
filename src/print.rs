//! Printable version of the whole stock, as a PDF built by the app.

#[cfg(target_os = "android")]
mod android;
#[cfg(not(target_os = "android"))]
mod desktop;

use crate::app::state::{App, lock_app};
use crate::domain::categories::display_name;
use crate::domain::data::AppState;
use crate::domain::expiry;
use crate::{AppWindow, ToastFn};
use slint::ComponentHandle;
use std::sync::{Arc, Mutex};

const PAGE_WIDTH: f32 = 595.0;
const PAGE_HEIGHT: f32 = 842.0;
const MARGIN: f32 = 40.0;
/// Left edge and width of the name, quantity, target and date columns.
const COLUMNS: [(f32, f32); 4] = [
    (MARGIN, 250.0),
    (300.0, 75.0),
    (385.0, 75.0),
    (470.0, PAGE_WIDTH - MARGIN - 470.0),
];

struct Sheet {
    title: String,
    headers: [String; 4],
    sections: Vec<Section>,
}

struct Section {
    title: String,
    rows: Vec<[String; 4]>,
}

struct Cell {
    x: f32,
    width: f32,
    text: String,
}

struct Line {
    size: f32,
    bold: bool,
    space: f32,
    cells: Vec<Cell>,
}

fn sheet(state: &AppState, year_first: bool) -> Sheet {
    let sections = state
        .categories
        .iter()
        .filter_map(|cat| {
            let mut items: Vec<_> = state.stock.iter().filter(|i| i.cat == cat.name).collect();
            items.sort_by_key(|i| i.name.to_lowercase());
            let rows: Vec<[String; 4]> = items
                .into_iter()
                .map(|item| {
                    let date = state
                        .expiry_find(&item.cat, &item.name)
                        .and_then(|i| {
                            state.expiry[i]
                                .lots
                                .iter()
                                .filter_map(|l| l.date.as_deref().and_then(expiry::from_iso))
                                .min()
                        })
                        .map(|d| expiry::to_short(d, year_first))
                        .unwrap_or_default();
                    [
                        item.name.clone(),
                        item.qty.to_string(),
                        item.obj.to_string(),
                        date,
                    ]
                })
                .collect();
            (!rows.is_empty()).then(|| Section {
                title: display_name(&cat.name),
                rows,
            })
        })
        .collect();

    Sheet {
        title: format!(
            "{} · {}",
            t!("my_stock"),
            expiry::to_display(expiry::today())
        ),
        headers: [
            t!("name").to_string(),
            t!("qty").to_string(),
            t!("target").to_string(),
            t!("expiry_date").to_string(),
        ],
        sections,
    }
}

fn full_width(text: &str, size: f32, space: f32) -> Line {
    Line {
        size,
        bold: true,
        space,
        cells: vec![Cell {
            x: MARGIN,
            width: PAGE_WIDTH - 2.0 * MARGIN,
            text: text.to_string(),
        }],
    }
}

fn row(cells: &[String; 4], bold: bool) -> Line {
    Line {
        size: 11.0,
        bold,
        space: 4.0,
        cells: COLUMNS
            .iter()
            .zip(cells)
            .map(|(&(x, width), text)| Cell {
                x,
                width,
                text: text.clone(),
            })
            .collect(),
    }
}

/// Lines of each page with their top position. A category continued on the
/// next page gets its title and column headers again.
fn paginate(sheet: &Sheet, mut height: impl FnMut(&Line) -> f32) -> Vec<Vec<(f32, Line)>> {
    let bottom = PAGE_HEIGHT - MARGIN;
    let mut pages = Vec::new();
    let title = full_width(&sheet.title, 16.0, 0.0);
    let mut y = MARGIN + height(&title);
    let mut page = vec![(MARGIN, title)];

    for section in &sheet.sections {
        let head = || {
            [
                full_width(&section.title, 12.0, 16.0),
                row(&sheet.headers, true),
            ]
        };
        for (index, cells) in section.rows.iter().enumerate() {
            let mut block = Vec::new();
            if index == 0 {
                block.extend(head());
            }
            block.push(row(cells, false));
            let needed: f32 = block.iter().map(|l| l.space + height(l)).sum();
            if y + needed > bottom {
                pages.push(std::mem::take(&mut page));
                y = MARGIN;
                if index > 0 {
                    block.splice(0..0, head());
                }
            }
            for line in block {
                y += line.space;
                let line_height = height(&line);
                page.push((y, line));
                y += line_height;
            }
        }
    }
    pages.push(page);
    pages
}

pub fn setup(ui: &AppWindow, app_state: &Arc<Mutex<App>>, toast: &ToastFn) {
    let app = app_state.clone();
    let toast = toast.clone();
    ui.global::<crate::StockStore>().on_stock_print(move || {
        let sheet = {
            let st = lock_app(&app);
            sheet(&st.state, st.config.prefs.date_year_first)
        };
        #[cfg(target_os = "android")]
        let result = android::print(&sheet);
        #[cfg(not(target_os = "android"))]
        let result = desktop::print(&sheet);
        if let Err(e) = result {
            toast(&format!("⚠️ {e}"));
        }
    });
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;
    use crate::domain::data::StockItem;

    fn state(names: impl Iterator<Item = String>) -> AppState {
        let mut state = AppState::with_defaults();
        state.stock = names
            .map(|name| StockItem {
                name,
                cat: "Nourriture".into(),
                qty: 1,
                obj: 2,
                tolerance: None,
            })
            .collect();
        state
    }

    #[test]
    fn every_item_is_listed_in_name_order() {
        let sheet = sheet(
            &state(["Zeste", "ail"].map(String::from).into_iter()),
            false,
        );
        let names: Vec<&str> = sheet.sections[0]
            .rows
            .iter()
            .map(|r| r[0].as_str())
            .collect();
        assert_eq!(names, ["ail", "Zeste"]);
    }

    #[test]
    fn long_lists_span_pages_with_headers_repeated() {
        let sheet = sheet(&state((0..120).map(|i| format!("item {i:03}"))), false);
        let pages = paginate(&sheet, |line| line.size * 1.4);
        assert!(pages.len() > 1);
        let rows = pages.iter().flatten().filter(|(_, l)| !l.bold).count();
        assert_eq!(rows, 120);
        for (top, line) in &pages[1] {
            assert!(*top + line.size * 1.4 <= PAGE_HEIGHT - MARGIN);
        }
        assert_eq!(pages[1][0].1.cells[0].text, sheet.sections[0].title);
    }
}
