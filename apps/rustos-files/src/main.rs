#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod state;
mod ui;

use app::FilesApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Crate")
            .with_inner_size([1150.0, 740.0])
            .with_min_inner_size([700.0, 450.0])
            .with_icon(rustos_theme::crate_icon_data()),
        ..Default::default()
    };
    eframe::run_native(
        "Crate",
        options,
        Box::new(|cc| Ok(Box::new(FilesApp::new(cc)))),
    )
}
