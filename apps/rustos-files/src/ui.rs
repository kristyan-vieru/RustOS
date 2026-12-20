use eframe::egui;
use rustos_theme::{BORDER, CARD, TEXT, TEXT_MUTED};

use crate::app::FilesApp;

pub fn card_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
}

pub fn draw_new_folder_modal(ctx: &egui::Context, app: &mut FilesApp) {
    egui::Window::new("New Folder")
        .collapsible(false)
        .resizable(false)
        .default_width(320.0)
        .show(ctx, |ui| {
            ui.label("Folder name:");
            ui.add(
                egui::TextEdit::singleline(&mut app.new_folder_name)
                    .id_source("new-folder-name")
                    .desired_width(260.0),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Create").clicked() || key_enter(ctx) {
                    let name = app.new_folder_name.trim();
                    if !name.is_empty() {
                        let dst = app.cwd.join(name);
                        if std::fs::create_dir_all(&dst).is_ok() {
                            app.toasts.success(format!("Created {name}"));
                        } else {
                            app.toasts.error(format!("Failed to create {name}"));
                        }
                    }
                    app.show_new_folder = false;
                }
                if ui.button("Cancel").clicked() || key_escape(ctx) {
                    app.show_new_folder = false;
                }
            });
        });
}

pub fn draw_rename_modal(ctx: &egui::Context, app: &mut FilesApp) {
    let target = match app.selected.clone() {
        Some(p) => p,
        None => {
            app.show_rename = false;
            return;
        }
    };
    egui::Window::new("Rename")
        .collapsible(false)
        .resizable(false)
        .default_width(340.0)
        .show(ctx, |ui| {
            ui.label("New name:");
            ui.add(
                egui::TextEdit::singleline(&mut app.rename_name)
                    .id_source("rename-name")
                    .desired_width(280.0),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Rename").clicked() || key_enter(ctx) {
                    let new_name = app.rename_name.trim();
                    if !new_name.is_empty() {
                        let dst = target.with_file_name(new_name);
                        if std::fs::rename(&target, &dst).is_ok() {
                            app.toasts.success(format!("Renamed to {new_name}"));
                            app.selected = Some(dst);
                        } else {
                            app.toasts
                                .error(format!("Failed to rename {}", target.display()));
                        }
                    }
                    app.show_rename = false;
                }
                if ui.button("Cancel").clicked() || key_escape(ctx) {
                    app.show_rename = false;
                }
            });
        });
}

pub fn draw_delete_modal(ctx: &egui::Context, app: &mut FilesApp) {
    let target = match app.delete_target.clone() {
        Some(p) => p,
        None => {
            app.show_delete = false;
            return;
        }
    };
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    egui::Window::new("Delete")
        .collapsible(false)
        .resizable(false)
        .default_width(340.0)
        .show(ctx, |ui| {
            ui.label(egui::RichText::new(format!("Delete \"{}\"?", name)).color(TEXT));
            ui.label(
                egui::RichText::new("This action cannot be undone.")
                    .color(TEXT_MUTED)
                    .size(11.0),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Delete").clicked() || key_enter(ctx) {
                    let result = if target.is_dir() {
                        std::fs::remove_dir_all(&target)
                    } else {
                        std::fs::remove_file(&target)
                    };
                    if result.is_ok() {
                        app.toasts.success(format!("Deleted {name}"));
                        app.selected = None;
                        app.delete_target = None;
                    } else {
                        app.toasts.error(format!("Failed to delete {name}"));
                    }
                    app.show_delete = false;
                }
                if ui.button("Cancel").clicked() || key_escape(ctx) {
                    app.show_delete = false;
                    app.delete_target = None;
                }
            });
        });
}

fn key_enter(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Enter))
}
fn key_escape(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Escape))
}
