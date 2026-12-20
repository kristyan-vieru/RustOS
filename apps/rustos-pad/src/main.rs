#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod editor;
mod state;
mod ui;

use app::PadApp;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Etch")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([700.0, 500.0])
            .with_icon(rustos_theme::etch_icon_data()),
        ..Default::default()
    };
    eframe::run_native(
        "Etch",
        options,
        Box::new(move |cc| {
            rustos_theme::setup_rustos_style(&cc.egui_ctx);
            Ok(Box::new(PadApp::new(cc, &args)))
        }),
    )
}
