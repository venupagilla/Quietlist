#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod platform;
mod ui;

use eframe::egui;

use crate::core::TaskStore;
use crate::platform::{default_top_right_position, ensure_on_screen, SingleInstance};
use crate::ui::TodoWidgetApp;

fn main() -> eframe::Result<()> {
    let Some(_instance_guard) = SingleInstance::acquire() else {
        return Ok(());
    };

    let db_path = TaskStore::default_db_path();
    let store = TaskStore::open(&db_path).expect("failed to open SQLite task store");
    let settings = store.load_settings().unwrap_or_default();
    let dims = settings.size.dimensions();

    let viewport = egui::ViewportBuilder::default()
        .with_title("Desktop To-Do Widget")
        .with_inner_size(dims)
        .with_min_inner_size([260.0, 260.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_taskbar(false)
        .with_resizable(false);

    let (safe_x, safe_y) = match (settings.pos_x, settings.pos_y) {
        (Some(x), Some(y)) => ensure_on_screen((x, y), dims),
        _ => default_top_right_position(dims),
    };
    let viewport = viewport.with_position([safe_x, safe_y]);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Desktop To-Do Widget",
        options,
        Box::new(move |cc| Ok(Box::new(TodoWidgetApp::new(cc, store, settings)))),
    )
}
