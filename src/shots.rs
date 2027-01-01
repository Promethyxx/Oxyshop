use std::io::BufWriter;
use std::path::PathBuf;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

use serde_json::json;

use crate::app::state::{App, lock_app};
use crate::domain::data::AppState;
use crate::{AppWindow, RefreshFn, Tab, i18n, language};
use std::sync::{Arc, Mutex};

const SETTLE_TICKS: u32 = 6;

const TABS: [Tab; 3] = [Tab::Stock, Tab::Courses, Tab::Menu];

fn day(offset: i64) -> String {
    jiff::ZonedDateTime::now()
        .date()
        .saturating_add(jiff::Span::new().days(offset))
        .to_string()
}

fn demo_state() -> AppState {
    let mut state = AppState::with_defaults();
    let stock = [
        ("Boissons", "Water", 12, 12),
        ("Boissons", "Orange juice", 1, 3),
        ("Boissons", "Coffee beans", 0, 2),
        ("Boissons", "Tea", 4, 4),
        ("Condiments", "Olive oil", 1, 2),
        ("Condiments", "Salt", 1, 1),
        ("Condiments", "Soy sauce", 0, 1),
        ("Condiments", "Ketchup", 2, 2),
        ("Nourriture", "Pasta", 6, 8),
        ("Nourriture", "Rice", 2, 4),
        ("Nourriture", "Eggs", 4, 12),
        ("Nourriture", "Canned tomatoes", 3, 6),
        ("Nourriture", "Flour", 0, 2),
        ("Nourriture", "Oatmeal", 1, 2),
        ("Snack", "Crackers", 2, 4),
        ("Snack", "Dark chocolate", 0, 3),
        ("Snack", "Nuts", 3, 3),
        ("Menage", "Dish soap", 1, 2),
        ("Menage", "Sponges", 2, 4),
        ("Menage", "Trash bags", 0, 2),
        ("SDB", "Toothpaste", 1, 2),
        ("SDB", "Shampoo", 2, 2),
        ("SDB", "Soap", 0, 3),
        ("Stock", "Batteries AA", 4, 8),
        ("Stock", "Light bulbs", 2, 3),
    ];
    state.stock = serde_json::from_value(json!(
        stock
            .iter()
            .map(|(cat, name, qty, obj)| json!({"name": name, "cat": cat, "qty": qty, "obj": obj}))
            .collect::<Vec<_>>()
    ))
    .unwrap_or_default();
    state.checked = [("Nourriture:Eggs", true), ("Boissons:Orange juice", true)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    state.meals = serde_json::from_value(json!([
        {"time": "08:00", "label": "Breakfast", "accent": "#E8A87C", "content": "Oatmeal with fruit\nToast and eggs"},
        {"time": "12:30", "label": "Lunch", "accent": "#85CDCA", "content": "Pasta with tomato sauce\nRice and vegetables"},
        {"time": "16:00", "label": "Snack", "accent": "#F2D388", "content": "Nuts and dark chocolate"},
        {"time": "19:30", "label": "Dinner", "accent": "#B794D6", "content": "Omelette and salad\nSoup and bread"},
    ]))
    .unwrap_or_default();
    state.expiry = serde_json::from_value(json!([
        {"name": "Eggs", "cat": "Nourriture", "lots": [{"qty": 4, "date": day(6)}]},
        {"name": "Orange juice", "cat": "Boissons", "lots": [{"qty": 1, "date": day(2)}]},
        {"name": "Canned tomatoes", "cat": "Nourriture", "lots": [{"qty": 3, "date": day(240)}]},
        {"name": "Crackers", "cat": "Snack", "lots": [{"qty": 2, "date": day(45)}]},
    ]))
    .unwrap_or_default();
    state.wishlist = ["Espresso machine", "Backpack", "Headphones"]
        .into_iter()
        .map(String::from)
        .collect();
    state.wish_details = serde_json::from_value(json!({
        "Espresso machine": {"price_cents": 24900, "qty": 1, "shop": "Kitchen store", "urgency": 2},
        "Backpack": {"price_cents": 8900, "qty": 1, "shop": "Outdoor shop", "urgency": 1},
        "Headphones": {"price_cents": 12900, "qty": 1, "shop": "Electronics", "urgency": 3},
    }))
    .unwrap_or_default();
    state
}

pub fn seed(app: &Arc<Mutex<App>>) {
    lock_app(app).state = demo_state();
}

fn save(dir: &std::path::Path, name: &str, width: u32, height: u32, bytes: &[u8]) {
    let result = std::fs::File::create(dir.join(name))
        .map_err(|e| e.to_string())
        .and_then(|file| {
            let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(bytes).map_err(|e| e.to_string())
        });
    match result {
        Ok(()) => println!("{name}"),
        Err(e) => eprintln!("{name}: {e}"),
    }
}

pub fn start(window: &AppWindow, refreshes: Vec<RefreshFn>) -> Timer {
    let dir = std::env::var_os("OXYSHOP_SHOTS_DIR")
        .map_or_else(|| PathBuf::from("screenshots"), PathBuf::from);
    let _ = std::fs::create_dir_all(&dir);
    window
        .window()
        .set_size(slint::LogicalSize::new(1000.0, 800.0));

    let languages = i18n::languages();
    let weak = window.as_weak();
    let mut step = 0usize;
    let mut ticks = 0u32;

    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(150), move || {
        let Some(w) = weak.upgrade() else {
            return;
        };
        if step >= languages.len() * TABS.len() {
            let _ = slint::quit_event_loop();
            return;
        }
        let code = languages[step / TABS.len()].0;
        let index = step % TABS.len();
        let light = index % 2 == 1;

        if ticks == 0 {
            language::apply(&w, code);
            w.global::<crate::ConfigStore>()
                .set_language_index(language::index(code));
            for refresh in &refreshes {
                refresh();
            }
            w.set_dark_mode(!light);
            w.set_current_tab(TABS[index]);
        }
        ticks += 1;

        if ticks == SETTLE_TICKS {
            match w.window().take_snapshot() {
                Ok(buffer) => {
                    let name = format!("Oxyshop_{code}_{}.png", index + 1);
                    save(
                        &dir,
                        &name,
                        buffer.width(),
                        buffer.height(),
                        buffer.as_bytes(),
                    );
                }
                Err(e) => eprintln!("{code}: {e}"),
            }
            step += 1;
            ticks = 0;
        }
    });
    timer
}
