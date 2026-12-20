#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod pty;
mod screen;
mod ui;

use app::TermApp;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Forge")
            .with_inner_size([1000.0, 700.0])
            .with_min_inner_size([500.0, 350.0])
            .with_icon(rustos_theme::forge_icon_data()),
        ..Default::default()
    };
    eframe::run_native(
        "Forge",
        options,
        Box::new(move |cc| {
            rustos_theme::setup_rustos_style(&cc.egui_ctx);
            Ok(Box::new(TermApp::new(cc, &args)))
        }),
    )
}
