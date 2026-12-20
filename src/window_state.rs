use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, PhysicalPosition, PhysicalSize, Window};

#[derive(Default, Serialize, Deserialize)]
struct Geometry {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

fn path() -> Option<PathBuf> {
    Some(crate::storage::app_dir().join("window.json"))
}

fn load() -> Option<Geometry> {
    serde_json::from_str(&std::fs::read_to_string(path()?).ok()?).ok()
}

/// Open maximized the first time, then the way the window was last closed.
/// Wayland compositors ignore the position.
#[cfg_attr(feature = "screenshots", allow(dead_code))]
pub fn restore<T: ComponentHandle + 'static>(app: &T) {
    let Some(g) = load() else {
        maximize(app);
        return;
    };
    if g.width > 0 && g.height > 0 {
        app.window().set_size(PhysicalSize::new(g.width, g.height));
    }
    app.window().set_position(PhysicalPosition::new(g.x, g.y));
    if g.maximized {
        maximize(app);
    }
}

// A request made before the window is mapped gets reset by its first resize event.
#[cfg_attr(feature = "screenshots", allow(dead_code))]
fn maximize<T: ComponentHandle + 'static>(app: &T) {
    let weak = app.as_weak();
    slint::Timer::single_shot(Duration::from_millis(100), move || {
        if let Some(app) = weak.upgrade() {
            app.window().set_maximized(true);
        }
    });
}

pub fn save(window: &Window) {
    if window.is_minimized() {
        return;
    }
    let mut g = load().unwrap_or_default();
    let position = window.position();
    g.x = position.x;
    g.y = position.y;
    g.maximized = window.is_maximized();
    if !g.maximized {
        let size = window.size();
        g.width = size.width;
        g.height = size.height;
    }
    let Some(path) = path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(&g) {
        let _ = std::fs::write(path, json);
    }
}
