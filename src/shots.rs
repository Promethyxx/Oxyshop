use std::io::BufWriter;
use std::path::PathBuf;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

use crate::{AppWindow, RefreshFn, Tab, i18n, language};

const SETTLE_TICKS: u32 = 6;

const TABS: [Tab; 5] = [Tab::Menu, Tab::Stock, Tab::Courses, Tab::Wishlist, Tab::Config];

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
            w.set_language_index(language::index(code));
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
