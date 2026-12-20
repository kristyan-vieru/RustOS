#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod state;
mod telemetry;
mod ui;

use app::PulseWinApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Pulse")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([860.0, 560.0])
            .with_icon(rustos_theme::pulse_icon_data()),
        ..Default::default()
    };
    eframe::run_native(
        "Pulse",
        options,
        Box::new(|cc| {
            rustos_theme::setup_rustos_style(&cc.egui_ctx);
            Ok(Box::new(PulseWinApp::new(cc)))
        }),
    )
}
