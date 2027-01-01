//! Tells the user about failures from places that have no access to the window.

use crate::AppWindow;
use crate::storage::{Config, save_config};
use slint::ComponentHandle;
use std::sync::{Mutex, OnceLock};

static WINDOW: OnceLock<slint::Weak<AppWindow>> = OnceLock::new();
/// Data is read before the window exists.
static PENDING: Mutex<Option<String>> = Mutex::new(None);

pub fn data_lost(message: String) {
    if WINDOW.get().is_some() {
        user(message);
    } else {
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
    }
}

pub fn tell_pending() {
    let pending = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(message) = pending {
        user(message);
    }
}

pub fn watch(ui: &AppWindow) {
    let _ = WINDOW.set(ui.as_weak());
}

/// Shown from the event loop, so that it replaces the message announcing a success.
pub fn user(message: String) {
    let Some(window) = WINDOW.get() else { return };
    // Fails only once the window is gone
    let _ = window.upgrade_in_event_loop(move |ui| {
        ui.set_toast_msg(message.into());
        ui.set_toast_show(true);
        let ui = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_secs(4), move || {
            if let Some(ui) = ui.upgrade() {
                ui.set_toast_show(false);
            }
        });
    });
}

pub fn save_settings(config: &Config) {
    if let Err(e) = save_config(config) {
        report!("config: {e}");
        user(format!("⚠️ {}", t!("save_failed", error = e.to_string())));
    }
}
