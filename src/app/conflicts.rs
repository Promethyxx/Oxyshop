//! The list of what changed both here and on a server, and the choice between them.

use crate::app::state::{App, lock_app};
use crate::app::views::Views;
use crate::domain::categories::display_name;
use crate::storage::SyncConflict;
use crate::{AppWindow, ConflictRow, I18n, RefreshFn};
use serde_json::Value;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::{Arc, Mutex};

fn label(strings: &I18n, conflict: &SyncConflict) -> String {
    let (collection, entry, field) = conflict.change.parts();
    let mut words: Vec<String> = match collection {
        "stock" | "expiry" => entry.iter().skip(1).map(ToString::to_string).collect(),
        "categories" => entry.iter().map(|name| display_name(name)).collect(),
        "default_tolerance" => vec![strings.get_general_tolerance_after_the_date().into()],
        "meals" => entry.iter().map(ToString::to_string).collect(),
        _ => entry.first().map(ToString::to_string).into_iter().collect(),
    };
    let field = match field {
        Some("qty") => Some(strings.get_qty()),
        Some("obj") => Some(strings.get_target()),
        Some("lots") => Some(strings.get_expiry_date()),
        Some("content") => Some(strings.get_content()),
        Some("icon") => Some(strings.get_icon()),
        Some("color") => Some(strings.get_color()),
        _ => None,
    };
    words.extend(field.map(String::from));
    words.join(" · ")
}

/// A value in a few characters, a whole entry being summed up by its quantity.
fn shown(strings: &I18n, value: Option<&Value>) -> String {
    let text = match value {
        None => return strings.get_conflict_removed().into(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(on)) => if *on { "✓" } else { "✗" }.to_string(),
        // Lots of a product
        Some(Value::Array(lots)) => lots
            .iter()
            .map(|lot| {
                let date = lot["date"]
                    .as_str()
                    .and_then(crate::domain::expiry::from_iso)
                    .map(crate::domain::expiry::to_display)
                    .unwrap_or_else(|| "?".into());
                format!("{} × {date}", lot["qty"])
            })
            .collect::<Vec<_>>()
            .join(", "),
        Some(Value::Object(entry)) => ["qty", "content"]
            .iter()
            .find_map(|key| entry.get(*key))
            .map(|v| shown(strings, Some(v)))
            .unwrap_or_else(|| "✓".into()),
        Some(Value::Null) => String::new(),
    };
    if text.is_empty() { "—".into() } else { text }
}

pub fn show(ui: &AppWindow, app: &App) {
    let strings = ui.global::<I18n>();
    let rows: Vec<ConflictRow> = app
        .pending_conflicts()
        .iter()
        .map(|c| ConflictRow {
            label: label(&strings, c).into(),
            local: shown(&strings, c.change.local.as_ref()).into(),
            server: shown(&strings, c.change.remote.as_ref()).into(),
        })
        .collect();
    let count = rows.len() as i32;
    // Opens by itself when there is something new to choose
    if count > ui.get_conflict_count() {
        ui.set_conflicts_open(true);
    }
    ui.set_conflict_count(count);
    ui.set_conflicts(ModelRc::new(VecModel::from(rows)));
}

fn refresh(refreshers: &[RefreshFn]) {
    for f in refreshers {
        f();
    }
}

pub fn setup(ui: &AppWindow, app_state: &Arc<Mutex<App>>, views: &Views) {
    let refreshers = views.all();
    ui.on_conflict_settle({
        let app = app_state.clone();
        let refreshers = refreshers.to_vec();
        move |index, from_server| {
            if let Ok(index) = usize::try_from(index) {
                lock_app(&app).settle(index, from_server);
                refresh(&refreshers);
            }
        }
    });
    ui.on_conflict_settle_all({
        let app = app_state.clone();
        let refreshers = refreshers.to_vec();
        move |from_server| {
            {
                let mut st = lock_app(&app);
                while !st.pending_conflicts().is_empty() {
                    st.settle(0, from_server);
                }
            }
            refresh(&refreshers);
        }
    });
}
