use rustos_theme::{ACCENT, BORDER, CANVAS, CARD, CARD_HOVER, TEXT, TEXT_MUTED};
use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, Pos2, Rect, Sense, Vec2};
use egui_extras::{Column, TableBuilder};
use rustos_theme::{header_strip, paint_crate_mark, shortcut_chip, Toasts};

use crate::state::*;
use crate::ui;

pub struct FilesApp {
    pub(crate) cwd: PathBuf,
    pub(crate) home: PathBuf,
    pub(crate) history: Vec<PathBuf>,
    pub(crate) forward: Vec<PathBuf>,
    pub(crate) entries: Vec<FileEntry>,
    pub(crate) sort_by: SortBy,
    pub(crate) sort_rev: bool,
    pub(crate) show_hidden: bool,
    pub(crate) view_grid: bool,
    pub(crate) filter: String,
    pub(crate) path_editing: bool,
    pub(crate) path_edit: String,
    pub(crate) selected: Option<PathBuf>,
    pub(crate) clipboard: Option<ClipboardOp>,
    pub(crate) new_folder_name: String,
    pub(crate) show_new_folder: bool,
    pub(crate) rename_name: String,
    pub(crate) show_rename: bool,
    pub(crate) delete_target: Option<PathBuf>,
    pub(crate) show_delete: bool,
    pub(crate) toasts: Toasts,
}

impl FilesApp {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        rustos_theme::setup_rustos_style(&cc.egui_ctx);
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/home"));
        let mut app = Self {
            cwd: home.clone(),
            home,
            history: Vec::new(),
            forward: Vec::new(),
            entries: Vec::new(),
            sort_by: SortBy::Name,
            sort_rev: false,
            show_hidden: false,
            view_grid: false,
            filter: String::new(),
            path_editing: false,
            path_edit: String::new(),
            selected: None,
            clipboard: None,
            new_folder_name: String::new(),
            show_new_folder: false,
            rename_name: String::new(),
            show_rename: false,
            delete_target: None,
            show_delete: false,
            toasts: Toasts::default(),
        };
        app.load_entries();
        app
    }
}

impl eframe::App for FilesApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let inp = ctx.input(|i| i.clone());
        let m = inp.modifiers;

        self.toasts.draw(ctx);

        if m.ctrl && m.shift && inp.key_pressed(egui::Key::N) {
            self.show_new_folder = true;
            self.new_folder_name = String::new();
            ctx.memory_mut(|mem| mem.request_focus(egui::Id::new("new-folder-name")));
        }
        if m.ctrl && m.shift && inp.key_pressed(egui::Key::T) {
            self.open_in_terminal();
        }
        if inp.key_pressed(egui::Key::F2) && self.selected.is_some() {
            self.show_rename = true;
            self.rename_name = self
                .selected
                .as_ref()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .unwrap_or_default();
            ctx.memory_mut(|mem| mem.request_focus(egui::Id::new("rename-name")));
        }
        if m.ctrl && inp.key_pressed(egui::Key::C) && self.selected.is_some() {
            if let Some(path) = self.selected.clone() {
                self.clipboard = Some(ClipboardOp::Copy(vec![path]));
                self.toasts.info("Copied to clipboard");
            }
        }
        if m.ctrl && inp.key_pressed(egui::Key::X) && self.selected.is_some() {
            if let Some(path) = self.selected.clone() {
                self.clipboard = Some(ClipboardOp::Cut(vec![path]));
                self.toasts.info("Cut to clipboard");
            }
        }
        if m.ctrl && inp.key_pressed(egui::Key::V) {
            self.do_paste();
        }
        if inp.key_pressed(egui::Key::Delete) && self.selected.is_some() {
            self.delete_target = self.selected.clone();
            self.show_delete = true;
        }
        if m.ctrl && inp.key_pressed(egui::Key::H) {
            self.show_hidden = !self.show_hidden;
            self.load_entries();
        }
        if m.ctrl && inp.key_pressed(egui::Key::L) {
            self.path_edit = self.cwd.display().to_string();
            self.path_editing = true;
            ctx.memory_mut(|mem| mem.request_focus(egui::Id::new("path-edit")));
        }
        if inp.key_pressed(egui::Key::F5) {
            self.load_entries();
        }
        if m.ctrl && inp.key_pressed(egui::Key::Num2) {
            self.view_grid = !self.view_grid;
        }
        if m.ctrl && inp.key_pressed(egui::Key::Num1) {
            self.view_grid = false;
        }
        if inp.key_pressed(egui::Key::Escape) {
            self.path_editing = false;
            self.show_new_folder = false;
            self.show_rename = false;
            self.show_delete = false;
            self.delete_target = None;
        }
        if inp.key_pressed(egui::Key::Enter)
            && !self.path_editing
            && !self.show_new_folder
            && !self.show_rename
            && !self.show_delete
        {
            self.open_selected();
        }
        if inp.key_pressed(egui::Key::Backspace) {
            self.up();
        }

        self.draw_top_bar(ctx);
        egui::TopBottomPanel::bottom("rustos-files-status")
            .frame(
                egui::Frame::new()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ctx, |ui| {
                self.draw_status_bar(ui);
            });
        egui::SidePanel::left("rustos-files-sidebar")
            .default_width(220.0)
            .min_width(160.0)
            .show(ctx, |ui| {
                self.draw_sidebar(ui);
            });
        egui::CentralPanel::default()
            .frame(ui::card_frame())
            .show(ctx, |ui| {
                self.draw_file_view(ui);
            });

        if self.show_new_folder {
            ui::draw_new_folder_modal(ctx, self);
        }
        if self.show_rename {
            ui::draw_rename_modal(ctx, self);
        }
        if self.show_delete {
            ui::draw_delete_modal(ctx, self);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {}
}

impl FilesApp {
    fn draw_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("rustos-files-navbar")
            .frame(
                egui::Frame::new()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    header_strip(ui, "Crate", None, Some(paint_crate_mark));
                    ui.add_space(8.0);
                    if ui
                        .add_enabled(!self.history.is_empty(), egui::Button::new("Back"))
                        .clicked()
                    {
                        self.go_back();
                    }
                    if ui
                        .add_enabled(!self.forward.is_empty(), egui::Button::new("Forward"))
                        .clicked()
                    {
                        self.go_forward();
                    }
                    if ui
                        .add_enabled(self.cwd.parent().is_some(), egui::Button::new("Up"))
                        .clicked()
                    {
                        self.up();
                    }
                    ui.separator();

                    if self.path_editing {
                        let response = egui::TextEdit::singleline(&mut self.path_edit)
                            .id_source("path-edit")
                            .hint_text("Enter path")
                            .desired_width(240.0)
                            .show(ui);
                        if response.response.lost_focus() || key_enter(ctx) {
                            let p = PathBuf::from(self.path_edit.trim());
                            if p.is_dir() {
                                self.cd(&p);
                            }
                            self.path_editing = false;
                        }
                        if key_escape(ctx) {
                            self.path_edit = self.cwd.display().to_string();
                            self.path_editing = false;
                        }
                        if ui.button("Done").clicked() {
                            let p = PathBuf::from(self.path_edit.trim());
                            if p.is_dir() {
                                self.cd(&p);
                            }
                            self.path_editing = false;
                        }
                    } else {
                        ui.horizontal(|ui| {
                            let mut seg_idx = 0usize;
                            for (label, path) in self.breadcrumb_paths() {
                                if seg_idx > 0 {
                                    ui.label(egui::RichText::new("›").color(TEXT_MUTED).size(12.0));
                                }
                                let btn = egui::Button::new(egui::RichText::new(label).color(TEXT))
                                    .fill(egui::Color32::TRANSPARENT)
                                    .stroke(egui::Stroke::new(0.0_f32, egui::Color32::TRANSPARENT));
                                if ui.add(btn).clicked() {
                                    self.cd(&path);
                                }
                                seg_idx += 1;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.selected.as_ref().map(|p| p.is_dir()).unwrap_or(false) {
                                        ui.add_space(8.0);
                                        shortcut_chip(ui, "Ctrl+Shift+T");
                                        ui.label(
                                            egui::RichText::new("Open in Terminal")
                                                .color(TEXT_MUTED)
                                                .size(11.0),
                                        );
                                    }
                                    ui.label(
                                        egui::RichText::new("Ctrl+H toggle hidden files")
                                            .color(TEXT_MUTED)
                                            .size(11.0),
                                    );
                                },
                            );
                        });
                    }

                    ui.separator();
                    ui.label(egui::RichText::new("Search").color(TEXT_MUTED).size(12.0));
                    ui.add_space(4.0);
                    egui::TextEdit::singleline(&mut self.filter)
                        .id_source("search-box")
                        .hint_text("Search files...")
                        .desired_width(200.0)
                        .show(ui);
                    if self.clipboard.is_some() {
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("Paste: Ctrl+V")
                                .color(TEXT_MUTED)
                                .size(12.0),
                        );
                    }
                });
            });
    }

    fn draw_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new("Quick Access")
                .color(TEXT_MUTED)
                .size(11.0),
        );
        ui.add_space(4.0);
        for (label, path) in self.bookmark_items() {
            let active = self.cwd == path || self.selected.as_ref() == Some(&path);
            let btn = egui::Button::new(egui::RichText::new(label).color(if active {
                ACCENT
            } else {
                TEXT
            }))
            .fill(if active { CARD_HOVER } else { CARD })
            .stroke(egui::Stroke::new(1.0_f32, BORDER))
            .min_size(egui::Vec2::new(180.0, 26.0));
            if ui.add(btn).clicked() {
                self.cd(&path);
            }
        }
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Devices").color(TEXT_MUTED).size(11.0));
        for (label, path) in self.drive_items() {
            let active = self.cwd == path;
            let btn = egui::Button::new(egui::RichText::new(label).color(if active {
                ACCENT
            } else {
                TEXT
            }))
            .fill(if active { CARD_HOVER } else { CARD })
            .stroke(egui::Stroke::new(1.0_f32, BORDER))
            .min_size(egui::Vec2::new(180.0, 26.0));
            let resp = ui.add(btn).on_hover_text(path.display().to_string());
            if resp.clicked() {
                self.cd(&path);
            }
        }
        ui.add_space(24.0);
        ui.separator();
        ui.add_space(8.0);
        if ui
            .button(egui::RichText::new("Open in Terminal").strong().color(TEXT))
            .clicked()
        {
            self.open_in_terminal();
        }
        ui.label(
            egui::RichText::new("Ctrl+Shift+T")
                .color(TEXT_MUTED)
                .size(10.0),
        );
    }

    fn draw_grid_view(&mut self, ui: &mut egui::Ui) {
        let entries: Vec<FileEntry> = self.visible_entries().to_vec();
        let columns = 4usize;
        let per_column = (entries.len() + columns - 1) / columns;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.columns(columns, |cols| {
                    for (index, column) in cols.iter_mut().enumerate() {
                        let start = index * per_column;
                        let end = (start + per_column).min(entries.len());
                        let tile_w = (column.available_width() - 8.0).max(60.0);
                        for entry in &entries[start..end] {
                            let is_selected = self.selected.as_ref() == Some(&entry.path);
                            let name_text = if entry.is_dir {
                                format!("{}/", entry.name)
                            } else {
                                entry.name.clone()
                            };
                            let secondary = if entry.is_dir {
                                if entry.item_count > 0 {
                                    format!("{} items", entry.item_count)
                                } else {
                                    "empty".to_string()
                                }
                            } else {
                                format!(
                                    "{} · {}",
                                    crate::state::human_size(entry.size),
                                    crate::state::human_date(entry.modified_secs)
                                )
                            };
                            let tooltip = format!(
                                "{}\nSize: {}\nModified: {}",
                                entry.name,
                                if entry.is_dir {
                                    format!("folder ({} items)", entry.item_count)
                                } else {
                                    crate::state::human_size(entry.size)
                                },
                                crate::state::human_time(entry.modified_secs)
                            );
                            let (tile_rect, tile_resp) = column
                                .allocate_exact_size(Vec2::new(tile_w, 72.0), egui::Sense::click());
                            let hovered = tile_resp.hovered();
                            let tile_resp = tile_resp.on_hover_text(tooltip);
                            let painter = column.painter();
                            let fill = if is_selected {
                                ACCENT
                            } else if hovered {
                                CARD_HOVER
                            } else {
                                CARD
                            };
                            painter.rect(
                                tile_rect,
                                6.0,
                                fill,
                                egui::Stroke::new(1.0_f32, BORDER),
                                egui::StrokeKind::Middle,
                            );
                            let icon_rect = Rect::from_min_size(
                                tile_rect.min + Vec2::new(8.0, 8.0),
                                Vec2::new(18.0, 18.0),
                            );
                            if entry.is_dir {
                                draw_folder_icon(
                                    &painter,
                                    icon_rect,
                                    if is_selected {
                                        egui::Color32::WHITE
                                    } else {
                                        ACCENT
                                    },
                                );
                            } else {
                                draw_file_icon(
                                    &painter,
                                    icon_rect,
                                    if is_selected {
                                        egui::Color32::WHITE
                                    } else {
                                        TEXT_MUTED
                                    },
                                );
                            }
                            let name_rect = Rect::from_min_size(
                                tile_rect.min + Vec2::new(8.0, 30.0),
                                Vec2::new((tile_w - 16.0).max(1.0), 16.0),
                            );
                            column.put(
                                name_rect,
                                egui::Label::new(egui::RichText::new(name_text).size(11.0).color(
                                    if is_selected {
                                        egui::Color32::WHITE
                                    } else {
                                        TEXT
                                    },
                                ))
                                .wrap(),
                            );
                            let secondary_rect = Rect::from_min_size(
                                tile_rect.min + Vec2::new(8.0, 46.0),
                                Vec2::new((tile_w - 16.0).max(1.0), 14.0),
                            );
                            column.put(
                                secondary_rect,
                                egui::Label::new(egui::RichText::new(secondary).size(10.0).color(
                                    if is_selected {
                                        egui::Color32::WHITE
                                    } else {
                                        TEXT_MUTED
                                    },
                                ))
                                .wrap(),
                            );
                            if tile_resp.clicked() {
                                self.selected = Some(entry.path.clone());
                            }
                            if tile_resp.double_clicked() {
                                if entry.is_dir {
                                    self.cd(&entry.path);
                                } else {
                                    self.open_selected();
                                }
                            }
                        }
                    }
                });
            });
    }

    fn draw_status_bar(&mut self, ui: &mut egui::Ui) {
        let selected = self.selected.clone();
        let selected_info = selected.as_ref().and_then(|path| {
            self.entries
                .iter()
                .find(|entry| &entry.path == path)
                .map(|entry| {
                    let size_text = if entry.is_dir {
                        if entry.item_count > 0 {
                            format!("{} items", entry.item_count)
                        } else {
                            "—".to_string()
                        }
                    } else {
                        crate::state::human_size(entry.size)
                    };
                    format!(
                        "{}  ·  {}  ·  {}",
                        entry.name,
                        size_text,
                        crate::state::human_time(entry.modified_secs)
                    )
                })
        });
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(self.cwd.display().to_string())
                    .color(TEXT_MUTED)
                    .size(11.0),
            );
            ui.separator();
            ui.label(
                egui::RichText::new(format!("{} items", self.entries.len()))
                    .color(TEXT_MUTED)
                    .size(11.0),
            );
            if let Some(info) = selected_info {
                ui.label(egui::RichText::new(info).color(TEXT_MUTED).size(11.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(if self.view_grid { "Grid" } else { "List" })
                        .color(TEXT_MUTED)
                        .size(11.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "  {}  {}",
                        self.sort_by.label(),
                        if self.sort_rev { "desc" } else { "asc" }
                    ))
                    .color(TEXT_MUTED)
                    .size(11.0),
                );
                ui.label(
                    egui::RichText::new(if self.show_hidden {
                        "  hidden: on"
                    } else {
                        "  hidden: off"
                    })
                    .color(TEXT_MUTED)
                    .size(11.0),
                );
            });
        });
    }

    fn draw_file_view(&mut self, ui: &mut egui::Ui) {
        let mut sort_changed = false;
        let mut next_sort = self.sort_by;
        let mut next_rev = self.sort_rev;

        ui.horizontal(|ui| {
            ui.set_min_height(26.0);
            {
                let mut push_sort = |sort_by: SortBy, label: &str, active: bool| {
                    let font = egui::FontId::new(13.0, egui::FontFamily::Proportional);
                    let text_width = ui.fonts(|f| {
                        f.layout_no_wrap(label.to_string(), font.clone(), TEXT)
                            .size()
                            .x
                    });
                    // Reserve the chevron column plus a 6px gap after the label
                    // so the white triangle never sits on the text.
                    let width = (text_width + 42.0).max(52.0);
                    let resp = ui.add_sized(
                        [width, 24.0],
                        egui::Button::new(egui::RichText::new(label).strong().color(TEXT))
                            .fill(CARD)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER)),
                    );
                    if resp.clicked() {
                        next_sort = sort_by;
                        next_rev = if active { !self.sort_rev } else { false };
                        sort_changed = true;
                    }
                    if active {
                        let center = egui::Pos2::new(resp.rect.max.x - 10.0, resp.rect.center().y);
                        rustos_theme::sort_chevron(
                            ui.painter(),
                            center,
                            10.0,
                            !self.sort_rev,
                            TEXT,
                        );
                    }
                };
                push_sort(SortBy::Name, "Name", self.sort_by == SortBy::Name);
                push_sort(SortBy::Size, "Size", self.sort_by == SortBy::Size);
                push_sort(
                    SortBy::Modified,
                    "Modified",
                    self.sort_by == SortBy::Modified,
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let list_active = !self.view_grid;
                let grid_active = self.view_grid;
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                egui::Frame::new()
                    .fill(CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER))
                    .corner_radius(egui::CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        let list_btn = egui::Button::new(
                            egui::RichText::new("List")
                                .size(10.0)
                                .color(if list_active { TEXT } else { TEXT_MUTED }),
                        )
                        .fill(if list_active { ACCENT } else { CARD })
                        .stroke(egui::Stroke::new(1.0_f32, BORDER));
                        if ui.add(list_btn).clicked() {
                            self.view_grid = false;
                        }
                        let grid_btn = egui::Button::new(
                            egui::RichText::new("Grid")
                                .size(10.0)
                                .color(if grid_active { TEXT } else { TEXT_MUTED }),
                        )
                        .fill(if grid_active { ACCENT } else { CARD })
                        .stroke(egui::Stroke::new(1.0_f32, BORDER));
                        if ui.add(grid_btn).clicked() {
                            self.view_grid = true;
                        }
                    });
                ui.add_space(8.0);
            });
        });

        if sort_changed {
            self.sort_by = next_sort;
            self.sort_rev = next_rev;
            sort_file_entries(&mut self.entries, self.sort_by, self.sort_rev);
        }

        if self.view_grid {
            self.draw_grid_view(ui);
            return;
        }

        let visible = self.visible_entries();
        let selected = self.selected.clone();
        let visible_ref = &visible;
        let selected_ref = &selected;
        let avail_height = ui.available_height();
        TableBuilder::new(ui)
            .id_salt("rustos-files-list")
            .striped(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .sense(Sense::click())
            .max_scroll_height(avail_height)
            .column(Column::remainder().at_least(120.0).clip(true))
            .column(Column::exact(90.0).resizable(false))
            .column(Column::exact(150.0).resizable(false))
            .header(20.0, |mut header| {
                header.col(|ui| {
                    ui.label(
                        egui::RichText::new("Name")
                            .strong()
                            .color(TEXT_MUTED)
                            .size(10.0),
                    );
                });
                header.col(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("Size")
                                .strong()
                                .color(TEXT_MUTED)
                                .size(10.0),
                        );
                    });
                });
                header.col(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("Modified")
                                .strong()
                                .color(TEXT_MUTED)
                                .size(10.0),
                        );
                    });
                });
            })
            .body(|body| {
                body.rows(20.0, visible_ref.len(), |mut row| {
                    let idx = row.index();
                    let Some(entry) = visible_ref.get(idx) else {
                        return;
                    };
                    let is_selected = selected_ref.as_ref() == Some(&entry.path);
                    row.set_selected(is_selected);

                    row.col(|ui| {
                        let cell_rect = ui.available_rect_before_wrap();
                        let hovered = ui.rect_contains_pointer(cell_rect) && !is_selected;
                        if hovered {
                            ui.painter().rect_filled(cell_rect, 0.0, CARD_HOVER);
                        }
                        let icon_h = 13.0;
                        let icon_w = 13.0;
                        let icon_y = cell_rect.center().y - icon_h * 0.5;
                        let icon_x = cell_rect.min.x + 6.0;
                        let icon_rect = Rect::from_min_size(
                            Pos2::new(icon_x, icon_y),
                            Vec2::new(icon_w, icon_h),
                        );
                        if entry.is_dir {
                            draw_folder_icon(ui.painter(), icon_rect, ACCENT);
                        } else {
                            draw_file_icon(ui.painter(), icon_rect, TEXT_MUTED);
                        }
                        ui.add_space(icon_w + 8.0);
                        ui.label(egui::RichText::new(&entry.name).color(if is_selected {
                            egui::Color32::WHITE
                        } else {
                            TEXT
                        }));
                    });
                    row.col(|ui| {
                        let cell_rect = ui.available_rect_before_wrap();
                        let hovered = ui.rect_contains_pointer(cell_rect) && !is_selected;
                        if hovered {
                            ui.painter().rect_filled(cell_rect, 0.0, CARD_HOVER);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let size_text = if entry.is_dir {
                                if entry.item_count > 0 {
                                    format!("{} items", entry.item_count)
                                } else {
                                    "—".to_string()
                                }
                            } else {
                                crate::state::human_size(entry.size)
                            };
                            ui.label(
                                egui::RichText::new(size_text)
                                    .color(if is_selected {
                                        egui::Color32::WHITE
                                    } else {
                                        TEXT_MUTED
                                    })
                                    .size(10.0)
                                    .monospace(),
                            );
                        });
                    });
                    row.col(|ui| {
                        let cell_rect = ui.available_rect_before_wrap();
                        let hovered = ui.rect_contains_pointer(cell_rect) && !is_selected;
                        if hovered {
                            ui.painter().rect_filled(cell_rect, 0.0, CARD_HOVER);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // Right gutter keeps the last timestamp digits clear of
                            // the vertical scrollbar.
                            ui.add_space(16.0);
                            ui.label(
                                egui::RichText::new(crate::state::human_time(entry.modified_secs))
                                    .color(if is_selected {
                                        egui::Color32::WHITE
                                    } else {
                                        TEXT_MUTED
                                    })
                                    .size(10.0)
                                    .monospace(),
                            );
                        });
                    });

                    let row_response = row.response();
                    if row_response.clicked() {
                        self.selected = Some(entry.path.clone());
                    }
                    if row_response.double_clicked() {
                        self.selected = Some(entry.path.clone());
                        self.open_selected();
                    }
                    row_response.context_menu(|ui| {
                        if entry.is_dir {
                            if ui.button("Open in Terminal").clicked() {
                                let _ = std::process::Command::new("rustos-term")
                                    .args(["--working-dir", entry.path.to_string_lossy().as_ref()])
                                    .spawn();
                                ui.close_menu();
                            }
                        } else if is_text_file(&entry.path) {
                            if ui.button("Open in Etch").clicked() {
                                let _ = std::process::Command::new("rustos-pad")
                                    .arg(&entry.path)
                                    .spawn();
                                ui.close_menu();
                            }
                            if ui.button("Open with default handler").clicked() {
                                let _ = std::process::Command::new("xdg-open")
                                    .arg(&entry.path)
                                    .spawn();
                                ui.close_menu();
                            }
                        }
                    });
                });
            });
    }
}

fn key_enter(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Enter))
}
fn key_escape(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

fn draw_folder_icon(painter: &egui::Painter, rect: Rect, color: egui::Color32) {
    let r = 2.0_f32;
    let tab_h = 4.0_f32;
    let tab_w = (rect.width() * 0.62).max(1.0);
    let tab = Rect::from_min_size(Pos2::new(rect.min.x, rect.min.y), Vec2::new(tab_w, tab_h));
    let body = Rect::from_min_size(
        Pos2::new(rect.min.x, rect.min.y + 1.0),
        Vec2::new(rect.width(), (rect.height() - 1.0).max(1.0)),
    );
    painter.rect_filled(body, r, color);
    painter.rect_filled(tab, r, color);
    let front = Rect::from_min_size(
        Pos2::new(rect.min.x + 1.0, rect.min.y + tab_h + 1.0),
        Vec2::new(
            (rect.width() - 2.0).max(1.0),
            (rect.height() - tab_h - 2.0).max(1.0),
        ),
    );
    painter.rect_filled(front, r, color.linear_multiply(1.35));
}

fn draw_file_icon(painter: &egui::Painter, rect: Rect, color: egui::Color32) {
    let fold = 4.0_f32;
    let page = vec![
        Pos2::new(rect.min.x, rect.min.y),
        Pos2::new(rect.max.x - fold, rect.min.y),
        Pos2::new(rect.max.x, rect.min.y + fold),
        Pos2::new(rect.max.x, rect.max.y),
        Pos2::new(rect.min.x, rect.max.y),
    ];
    painter.add(egui::Shape::convex_polygon(
        page,
        color,
        egui::Stroke::new(0.0_f32, egui::Color32::TRANSPARENT),
    ));
    let fold_poly = vec![
        Pos2::new(rect.max.x - fold, rect.min.y),
        Pos2::new(rect.max.x, rect.min.y + fold),
        Pos2::new(rect.max.x - fold, rect.min.y + fold),
    ];
    painter.add(egui::Shape::convex_polygon(
        fold_poly,
        color.linear_multiply(0.75),
        egui::Stroke::new(0.0_f32, egui::Color32::TRANSPARENT),
    ));
}
