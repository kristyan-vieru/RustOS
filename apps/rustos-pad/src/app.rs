use std::path::Path;

use eframe::egui::{self, RichText};
use rustos_theme::{paint_etch_mark, ACCENT, CANVAS, CARD, TEXT, TEXT_MUTED};

use crate::editor::editor_ui;
use crate::state::{Buffer, FindState, Language};
use crate::ui::{self, FindAction};

const EDITOR_ID: &str = "rustos-pad-editor";

#[derive(Clone, Copy)]
pub enum Command {
    New,
    Open,
    Save,
    SaveAs,
    Close,
    Find,
    Undo,
    Redo,
    ToggleWrap,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    Palette,
}

pub struct CommandEntry {
    pub command: Command,
    pub label: &'static str,
    pub shortcut: &'static str,
}

pub struct PaletteState {
    pub query: String,
    pub index: usize,
    pub focus: bool,
}

struct Tab {
    buffer: Buffer,
    path: Option<String>,
    lang: Language,
}

pub struct PadApp {
    tabs: Vec<Tab>,
    active: usize,
    find: FindState,
    find_open: bool,
    focus_find: bool,
    palette: Option<PaletteState>,
    wrap: bool,
    status: Option<(String, bool)>,
    confirm_close: Option<usize>,
    focus_editor: bool,
}

impl PadApp {
    pub fn new(cc: &eframe::CreationContext, args: &[String]) -> Self {
        rustos_theme::setup_rustos_style(&cc.egui_ctx);
        let mut app = Self {
            tabs: Vec::new(),
            active: 0,
            find: FindState::default(),
            find_open: false,
            focus_find: false,
            palette: None,
            wrap: false,
            status: None,
            confirm_close: None,
            focus_editor: true,
        };
        let path = args.get(1).map(Path::new).filter(|path| path.is_file());
        match path {
            Some(path) => app.open_path(path),
            None => app.new_tab(),
        }
        app
    }

    fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    fn new_tab(&mut self) {
        self.tabs.push(Tab {
            buffer: Buffer::new(String::new()),
            path: None,
            lang: Language::Plain,
        });
        self.active = self.tabs.len() - 1;
        self.focus_editor = true;
        self.find_open = false;
        self.palette = None;
        self.status = None;
    }

    fn open_path(&mut self, path: &Path) {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                self.tabs.push(Tab {
                    buffer: Buffer::new(text),
                    path: Some(path.display().to_string()),
                    lang: Language::of_path(path),
                });
                self.active = self.tabs.len() - 1;
                self.focus_editor = true;
                self.find_open = false;
                self.palette = None;
                self.status = None;
            }
            Err(error) => {
                self.status = Some((format!("Failed to open {}: {error}", path.display()), true));
            }
        }
    }

    fn open_file(&mut self) {
        let Some(path) = rfd::FileDialog::new().pick_file() else {
            return;
        };
        self.open_path(&path);
    }

    fn save_current(&mut self) -> bool {
        let Some(index) = self.tabs.get(self.active).map(|_| self.active) else {
            return false;
        };
        self.save_tab_at(index)
    }

    fn save_tab_at(&mut self, index: usize) -> bool {
        let Some(tab) = self.tabs.get_mut(index) else {
            return false;
        };
        let Some(path) = tab.path.clone() else {
            return self.save_as_at(index);
        };
        match std::fs::write(&path, &tab.buffer.text) {
            Ok(()) => {
                tab.buffer.dirty = false;
                self.status = Some((format!("Saved {path}"), false));
                true
            }
            Err(error) => {
                self.status = Some((format!("Failed to save {path}: {error}"), true));
                false
            }
        }
    }

    fn save_as(&mut self) -> bool {
        let index = self.active;
        self.save_as_at(index)
    }

    fn save_as_at(&mut self, index: usize) -> bool {
        let Some(tab) = self.tabs.get_mut(index) else {
            return false;
        };

        let path = default_save_name(&tab.path);
        let path = rfd::FileDialog::new()
            .add_filter("Text files", &["txt"])
            .add_filter("Rust", &["rs"])
            .add_filter("Markdown", &["md"])
            .add_filter("TOML", &["toml"])
            .add_filter("JSON", &["json"])
            .add_filter("All files", &["*"])
            .set_file_name(&path)
            .save_file();

        let Some(path) = path else {
            return false;
        };

        let path = ensure_txt_extension(path);

        match std::fs::write(&path, &tab.buffer.text) {
            Ok(()) => {
                tab.path = Some(path.display().to_string());
                tab.buffer.dirty = false;
                self.status = Some((format!("Saved {}", path.display()), false));
                true
            }
            Err(error) => {
                self.status = Some((
                    format!("Failed to save {}: {}", path.display(), error),
                    true,
                ));
                false
            }
        }
    }

    fn request_close(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if tab.buffer.dirty && self.confirm_close.is_none() {
            self.confirm_close = Some(index);
        } else {
            self.close_tab_force(index);
        }
    }

    fn close_tab_force(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.new_tab();
            return;
        }
        self.active = self.active.min(self.tabs.len() - 1);
        self.focus_editor = true;
        self.find_open = false;
    }

    fn zoom(&mut self, delta: i32) {
        for tab in &mut self.tabs {
            tab.buffer.font_size = (tab.buffer.font_size + delta as f32).clamp(8.0, 32.0);
        }
        if delta == 0 {
            for tab in &mut self.tabs {
                tab.buffer.font_size = 13.0;
            }
        }
        let size = self
            .tabs
            .first()
            .map(|tab| tab.buffer.font_size)
            .unwrap_or(13.0);
        self.status = Some((format!("Zoom {:.0}pt", size), false));
    }

    fn goto_match(&mut self, delta: isize) {
        if self.find.matches.is_empty() {
            return;
        }
        if delta >= 0 {
            self.find.next();
        } else {
            self.find.prev();
        }
        let Some((_line, range)) = self.find.current_match() else {
            return;
        };
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        // Matches are stored as line-relative byte ranges (see FindState).
        let start = range.start;
        let end = range.end;
        tab.buffer.cursor = start;
        tab.buffer.sel = Some((start, end));
        tab.buffer.pending_scroll = true;
    }

    fn execute(&mut self, command: Command) {
        match command {
            Command::New => self.new_tab(),
            Command::Open => self.open_file(),
            Command::Save => {
                self.save_current();
            }
            Command::SaveAs => {
                self.save_as();
            }
            Command::Close => self.request_close(self.active),
            Command::Find => {
                self.find_open = true;
                self.focus_find = true;
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    self.find.sync(&tab.buffer);
                }
            }
            Command::Undo => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.buffer.undo();
                }
            }
            Command::Redo => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.buffer.redo();
                }
            }
            Command::ToggleWrap => self.wrap = !self.wrap,
            Command::ZoomIn => self.zoom(1),
            Command::ZoomOut => self.zoom(-1),
            Command::ResetZoom => self.zoom(0),
            Command::Palette => {
                self.palette = Some(PaletteState {
                    query: String::new(),
                    index: 0,
                    focus: true,
                });
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.palette.is_some() {
            let Some(state) = self.palette.as_mut() else {
                return;
            };
            let entries = ui::command_entries();
            let filtered = ui::filter_commands(&state.query, &entries);
            if filtered.is_empty() {
                return;
            }
            if state.index >= filtered.len() {
                state.index = filtered.len() - 1;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.palette = None;
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                let command = filtered[state.index].command;
                self.palette = None;
                self.execute(command);
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                state.index = (state.index + 1).min(filtered.len() - 1);
                ctx.request_repaint();
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                state.index = state.index.saturating_sub(1);
                ctx.request_repaint();
                return;
            }
            return;
        }

        let input = ctx.input(|i| i.clone());
        let mods = input.modifiers;
        let ctrl = mods.ctrl || mods.command;
        let shift = mods.shift;

        if ctrl && shift && input.key_pressed(egui::Key::P) {
            self.palette = Some(PaletteState {
                query: String::new(),
                index: 0,
                focus: true,
            });
            return;
        }
        if ctrl && input.key_pressed(egui::Key::F) {
            self.find_open = true;
            self.focus_find = true;
            if let Some(tab) = self.tabs.get_mut(self.active) {
                self.find.sync(&tab.buffer);
            }
            return;
        }
        if ctrl && input.key_pressed(egui::Key::N) {
            self.new_tab();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::O) {
            self.open_file();
            return;
        }
        if ctrl && shift && input.key_pressed(egui::Key::S) {
            self.save_as();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::S) {
            self.save_current();
            return;
        }
        if ctrl && shift && input.key_pressed(egui::Key::W) {
            self.wrap = !self.wrap;
            return;
        }
        if ctrl && input.key_pressed(egui::Key::W) {
            self.request_close(self.active);
            return;
        }
        if ctrl && (input.key_pressed(egui::Key::Equals) || input.key_pressed(egui::Key::Plus)) {
            self.zoom(1);
            return;
        }
        if ctrl && input.key_pressed(egui::Key::Minus) {
            self.zoom(-1);
            return;
        }
        if ctrl && input.key_pressed(egui::Key::Num0) {
            self.zoom(0);
            return;
        }
        if input.key_pressed(egui::Key::Escape) {
            if self.find_open {
                self.find_open = false;
                self.focus_editor = true;
            } else {
                self.focus_editor = true;
            }
        }
    }

    fn draw_menu(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let mark_rect = ui
                .allocate_exact_size(egui::Vec2::new(28.0, 20.0), egui::Sense::hover())
                .0;
            paint_etch_mark(ui.painter(), mark_rect.center(), 18.0);
            ui.add_space(8.0);
            ui.menu_button("File", |ui| {
                if ui.button("New\tCtrl+N").clicked() {
                    self.new_tab();
                }
                if ui.button("Open…\tCtrl+O").clicked() {
                    self.open_file();
                }
                ui.separator();
                if ui.button("Save\tCtrl+S").clicked() {
                    self.save_current();
                }
                if ui.button("Save As…\tCtrl+Shift+S").clicked() {
                    self.save_as();
                }
                ui.separator();
                if ui.button("Close Tab\tCtrl+W").clicked() {
                    self.request_close(self.active);
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Undo\tCtrl+Z").clicked() {
                    if let Some(tab) = self.active_tab_mut() {
                        tab.buffer.undo();
                    }
                }
                if ui.button("Redo\tCtrl+Shift+Z / Ctrl+Y").clicked() {
                    if let Some(tab) = self.active_tab_mut() {
                        tab.buffer.redo();
                    }
                }
                ui.separator();
                if ui.button("Find\tCtrl+F").clicked() {
                    self.find_open = true;
                    self.focus_find = true;
                    if let Some(tab) = self.tabs.get_mut(self.active) {
                        self.find.sync(&tab.buffer);
                    }
                }
            });
            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.wrap, "Word Wrap\tCtrl+Shift+W");
                ui.separator();
                if ui.button("Zoom In\tCtrl+=").clicked() {
                    self.zoom(1);
                }
                if ui.button("Zoom Out\tCtrl+-").clicked() {
                    self.zoom(-1);
                }
                if ui.button("Reset Zoom\tCtrl+0").clicked() {
                    self.zoom(0);
                }
                ui.separator();
                if ui.button("Command Palette\tCtrl+Shift+P").clicked() {
                    self.palette = Some(PaletteState {
                        query: String::new(),
                        index: 0,
                        focus: true,
                    });
                }
            });
        });
    }

    fn draw_tab(&mut self, ui: &mut egui::Ui, index: usize) {
        let (title, dirty, is_active) = {
            let tab = &self.tabs[index];
            let title = tab
                .path
                .as_ref()
                .and_then(|path| Path::new(path).file_name())
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".to_string());
            (title, tab.buffer.dirty, index == self.active)
        };

        let font = egui::FontId::new(12.0, egui::FontFamily::Proportional);
        let max_title_width = 160.0;
        let mut display_title = title.clone();
        let measure = |ui: &egui::Ui, text: &str| {
            ui.fonts(|f| {
                f.layout_no_wrap(text.to_string(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            })
        };
        if measure(ui, &display_title) > max_title_width {
            let mut truncated = String::new();
            for c in title.chars() {
                let candidate = format!("{truncated}{c}");
                if measure(ui, &candidate) > max_title_width - 12.0 {
                    break;
                }
                truncated.push(c);
            }
            if !truncated.is_empty() {
                truncated.push('…');
            }
            display_title = truncated;
        }
        let title_width = measure(ui, &display_title);

        let pad = 8.0;
        let gap = 6.0;
        let dot_w = 6.0;
        let close_w = 14.0;
        let dot_area = if dirty { gap + dot_w + gap } else { 0.0 };
        let width = pad * 2.0 + title_width + dot_area + close_w + 2.0;
        let height = 22.0;
        let (rect, resp) =
            ui.allocate_exact_size(egui::Vec2::new(width, height), egui::Sense::click());

        let fill = if is_active {
            rustos_theme::ACCENT
        } else if resp.hovered() {
            rustos_theme::CARD_HOVER
        } else {
            rustos_theme::CARD
        };
        let stroke = if is_active {
            egui::Stroke::new(1.0_f32, rustos_theme::ACCENT)
        } else {
            egui::Stroke::new(1.0_f32, rustos_theme::BORDER)
        };
        ui.painter()
            .rect(rect, 4.0, fill, stroke, egui::StrokeKind::Middle);

        let text_color = if is_active {
            egui::Color32::WHITE
        } else {
            rustos_theme::TEXT
        };
        ui.painter().text(
            egui::Pos2::new(rect.min.x + pad, rect.center().y),
            egui::Align2::LEFT_CENTER,
            &display_title,
            font.clone(),
            text_color,
        );

        if dirty {
            let dot_cx = rect.max.x - pad - close_w - gap - dot_w / 2.0;
            let dot_color = if is_active {
                egui::Color32::WHITE
            } else {
                rustos_theme::ACCENT
            };
            ui.painter().circle(
                egui::Pos2::new(dot_cx, rect.center().y),
                dot_w / 2.0,
                dot_color,
                egui::Stroke::NONE,
            );
        }

        let close_cx = rect.max.x - pad - close_w / 2.0;
        ui.painter().text(
            egui::Pos2::new(close_cx, rect.center().y),
            egui::Align2::CENTER_CENTER,
            "×",
            egui::FontId::new(11.0, egui::FontFamily::Proportional),
            egui::Color32::WHITE,
        );

        let close_rect = egui::Rect::from_min_size(
            egui::Pos2::new(rect.max.x - pad - close_w - 2.0, rect.min.y),
            egui::Vec2::new(close_w + 2.0, height),
        );
        let close_resp = ui.interact(
            close_rect,
            egui::Id::new("pad-tab-close").with(index),
            egui::Sense::click(),
        );
        if close_resp.clicked() {
            self.request_close(index);
        } else if resp.clicked() {
            self.active = index;
            self.focus_editor = true;
            self.find_open = false;
        }
    }

    fn draw_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for index in 0..self.tabs.len() {
                self.draw_tab(ui, index);
            }
            ui.add_space(4.0);
            if ui.button("+").clicked() {
                self.new_tab();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(if self.wrap { "Wrap" } else { "No wrap" })
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            });
        });
    }

    fn draw_status(&mut self, ui: &mut egui::Ui) {
        // Hairline top divider.
        let rect = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [
                egui::Pos2::new(rect.min.x, rect.min.y),
                egui::Pos2::new(rect.max.x, rect.min.y),
            ],
            egui::Stroke::new(1.0_f32, rustos_theme::BORDER),
        );

        ui.horizontal(|ui| {
            let Some(tab) = self.tabs.get(self.active) else {
                ui.label(RichText::new("No open files").color(TEXT_MUTED));
                return;
            };
            let (line, col) = tab.buffer.cursor_line_col();
            let path = tab.path.clone().unwrap_or_else(|| "Untitled".to_string());
            ui.label(RichText::new(&path).color(TEXT).size(11.0));
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("Ln {}, Col {}", line + 1, col + 1))
                    .color(TEXT_MUTED)
                    .size(11.0)
                    .monospace(),
            );
            if tab.buffer.dirty {
                ui.add_space(8.0);
                ui.label(RichText::new("Modified").color(ACCENT).size(11.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "UTF-8 · {} · {} · {:.0}pt",
                        tab.buffer.line_endings(),
                        tab.lang.label(),
                        tab.buffer.font_size
                    ))
                    .color(TEXT_MUTED)
                    .size(11.0),
                );
            });
            if let Some((message, error)) = &self.status {
                ui.label(
                    RichText::new(message)
                        .color(if *error {
                            rustos_theme::SYNTAX_KEYWORD
                        } else {
                            TEXT_MUTED
                        })
                        .size(11.0),
                );
            }
        });
    }

    fn handle_close_modal(&mut self, ctx: &egui::Context) {
        let Some(index) = self.confirm_close else {
            return;
        };
        let Some(tab) = self.tabs.get(index) else {
            self.confirm_close = None;
            return;
        };
        let path = tab.path.clone().unwrap_or_else(|| "Untitled".to_string());
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(format!("Save changes to \"{path}\"?"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        if self.save_tab_at(index) {
                            self.close_tab_force(index);
                            self.confirm_close = None;
                        }
                    }
                    if ui.button("Discard").clicked() {
                        self.close_tab_force(index);
                        self.confirm_close = None;
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_close = None;
                    }
                });
            });
    }
}

impl eframe::App for PadApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_shortcuts(ctx);

        if self.palette.is_some() {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(CANVAS))
                .show(ctx, |ui| {
                    let Some(state) = self.palette.as_mut() else {
                        return;
                    };
                    if let Some(command) = ui::draw_palette(ui, state, &ui::command_entries()) {
                        self.palette = None;
                        self.execute(command);
                    }
                });
            return;
        }

        self.handle_close_modal(ctx);

        egui::TopBottomPanel::top("rustos-pad-menu")
            .frame(
                egui::Frame::new()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ctx, |ui| {
                self.draw_menu(ui);
            });

        egui::TopBottomPanel::top("rustos-pad-tabs")
            .frame(
                egui::Frame::new()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ctx, |ui| {
                self.draw_tabs(ui);
            });

        egui::TopBottomPanel::bottom("rustos-pad-status")
            .frame(
                egui::Frame::new()
                    .fill(CARD)
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ctx, |ui| {
                self.draw_status(ui);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(CANVAS))
            .show(ctx, |ui| {
                if self.focus_editor && !self.find_open {
                    ctx.memory_mut(|memory| memory.request_focus(egui::Id::new(EDITOR_ID)));
                    self.focus_editor = false;
                }

                if self.find_open {
                    let Some(tab) = self.tabs.get_mut(self.active) else {
                        return;
                    };
                    let action =
                        ui::draw_find_bar(ui, &mut self.find, &tab.buffer, &mut self.focus_find);
                    match action {
                        FindAction::Next => self.goto_match(1),
                        FindAction::Prev => self.goto_match(-1),
                        FindAction::Close => {
                            self.find_open = false;
                            self.focus_editor = true;
                        }
                        FindAction::ToggleCase | FindAction::ToggleRegex => {
                            if let Some(tab) = self.tabs.get_mut(self.active) {
                                self.find.sync(&tab.buffer);
                            }
                        }
                        FindAction::None => {}
                    }
                    if self.find_open {
                        if let Some(tab) = self.tabs.get_mut(self.active) {
                            self.find.sync(&tab.buffer);
                        }
                    }
                    ui.add_space(2.0);
                }

                if let Some(tab) = self.tabs.get_mut(self.active) {
                    let current = if self.find.matches.is_empty() {
                        None
                    } else {
                        Some(self.find.current)
                    };
                    editor_ui(
                        ui,
                        &mut tab.buffer,
                        tab.lang,
                        self.wrap,
                        &self.find.matches,
                        current,
                    );
                }
            });
    }
}

/// Suggest a default save file name: `"Untitled.txt"` for untitled buffers,
/// or the current name with `.txt` appended when it has no extension.
pub fn default_save_name(path: &Option<String>) -> String {
    match path {
        Some(p) => {
            let name = Path::new(p)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if Path::new(&name).extension().is_none() {
                format!("{name}.txt")
            } else {
                name
            }
        }
        None => "Untitled.txt".to_string(),
    }
}

/// If `path` has no dot extension, append `.txt`. Explicit extensions are kept.
pub fn ensure_txt_extension(path: std::path::PathBuf) -> std::path::PathBuf {
    if path.extension().is_none() {
        path.with_extension("txt")
    } else {
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_save_name_untitled_is_txt() {
        assert_eq!(default_save_name(&None), "Untitled.txt");
    }

    #[test]
    fn default_save_name_keeps_existing_extension() {
        assert_eq!(default_save_name(&Some("main.rs".to_string())), "main.rs");
        assert_eq!(
            default_save_name(&Some("Cargo.toml".to_string())),
            "Cargo.toml"
        );
        assert_eq!(
            default_save_name(&Some("readme.md".to_string())),
            "readme.md"
        );
    }

    #[test]
    fn default_save_name_appends_txt_when_no_extension() {
        assert_eq!(default_save_name(&Some("notes".to_string())), "notes.txt");
        assert_eq!(
            default_save_name(&Some("/some/path/Untitled".to_string())),
            "Untitled.txt"
        );
    }

    #[test]
    fn ensure_txt_extension_appends_when_missing() {
        assert_eq!(
            ensure_txt_extension(std::path::PathBuf::from("notes")),
            std::path::PathBuf::from("notes.txt")
        );
    }

    #[test]
    fn ensure_txt_extension_keeps_existing() {
        assert_eq!(
            ensure_txt_extension(std::path::PathBuf::from("main.rs")),
            std::path::PathBuf::from("main.rs")
        );
        assert_eq!(
            ensure_txt_extension(std::path::PathBuf::from("Cargo.toml")),
            std::path::PathBuf::from("Cargo.toml")
        );
    }
}
