use egui::{Align2, RichText, Ui, Vec2};

use rustos_theme::{ACCENT, CARD, TEXT_MUTED};

use crate::app::{Command, CommandEntry, PaletteState};
use crate::state::{Buffer, FindState};

pub enum FindAction {
    None,
    Next,
    Prev,
    Close,
    ToggleCase,
    ToggleRegex,
}

pub fn draw_find_bar(
    ui: &mut Ui,
    find: &mut FindState,
    buf: &Buffer,
    focus: &mut bool,
) -> FindAction {
    find.sync(buf);
    let mut action = FindAction::None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Find").color(TEXT_MUTED).size(12.0));
        let response = ui.add(
            egui::TextEdit::singleline(&mut find.query)
                .hint_text("Find files or text…")
                .desired_width(240.0),
        );
        if *focus {
            response.request_focus();
            *focus = false;
        }
        let total = find.matches.len();
        let position = if total == 0 {
            "no matches".to_string()
        } else {
            format!("{}/{}", find.current + 1, total)
        };
        ui.label(
            RichText::new(position)
                .size(11.0)
                .color(TEXT_MUTED)
                .monospace(),
        );
        if ui.button("↑").clicked() {
            action = FindAction::Prev;
        }
        if ui.button("↓").clicked() {
            action = FindAction::Next;
        }
        if ui.checkbox(&mut find.case_sensitive, "Aa").clicked() {
            action = FindAction::ToggleCase;
        }
        if ui.checkbox(&mut find.regex, ".*").clicked() {
            action = FindAction::ToggleRegex;
        }
        if ui.button(RichText::new("×").color(TEXT_MUTED)).clicked() {
            action = FindAction::Close;
        }
        let _ = ACCENT;
        let _ = CARD;
    });
    action
}

pub fn draw_palette(
    ui: &mut Ui,
    state: &mut PaletteState,
    commands: &[CommandEntry],
) -> Option<Command> {
    let mut clicked = None;
    egui::Window::new("Command Palette")
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, -80.0))
        .default_width(560.0)
        .show(ui.ctx(), |ui| {
            ui.set_width(520.0);
            let response = ui.add(
                egui::TextEdit::singleline(&mut state.query)
                    .id("palette-query".into())
                    .hint_text("Type a command…")
                    .desired_width(500.0),
            );
            if state.focus {
                response.request_focus();
                state.focus = false;
            }
            ui.add_space(4.0);
            let filtered: Vec<&CommandEntry> = filter_commands(&state.query, commands);
            if filtered.is_empty() {
                ui.label(RichText::new("No commands match.").color(TEXT_MUTED));
                return;
            }
            if state.index >= filtered.len() {
                state.index = filtered.len() - 1;
            }
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .show(ui, |ui| {
                    for (index, entry) in filtered.iter().enumerate() {
                        let selected = index == state.index;
                        ui.horizontal(|ui| {
                            let response = ui.selectable_label(selected, entry.label);
                            if response.clicked() {
                                clicked = Some(entry.command);
                            }
                            if selected {
                                response.scroll_to_me(None);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(entry.shortcut).size(11.0).color(TEXT_MUTED),
                                    );
                                },
                            );
                        });
                    }
                });
        });
    clicked
}

fn fuzzy(query: &str, label: &str) -> Option<i32> {
    let query: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).collect();
    if query.is_empty() {
        return Some(0);
    }
    let label: Vec<char> = label.chars().collect();
    let mut label_index = 0usize;
    let mut last_match: Option<usize> = None;
    let mut score = 0i32;
    for &needle in &query {
        let mut found = None;
        while label_index < label.len() {
            if label[label_index].eq_ignore_ascii_case(&needle) {
                found = Some(label_index);
                break;
            }
            label_index += 1;
        }
        let index = found?;
        score += match last_match {
            Some(previous) if index == previous + 1 => 8,
            Some(_) => 1,
            None if index == 0 => 10,
            None => 3,
        };
        last_match = Some(index);
        label_index += 1;
    }
    Some(score)
}

pub fn filter_commands<'a>(query: &str, commands: &'a [CommandEntry]) -> Vec<&'a CommandEntry> {
    commands
        .iter()
        .filter(|entry| fuzzy(query, entry.label).is_some())
        .collect()
}

pub fn command_entries() -> Vec<CommandEntry> {
    vec![
        CommandEntry {
            command: Command::New,
            label: "New Tab",
            shortcut: "Ctrl+N",
        },
        CommandEntry {
            command: Command::Open,
            label: "Open File…",
            shortcut: "Ctrl+O",
        },
        CommandEntry {
            command: Command::Save,
            label: "Save",
            shortcut: "Ctrl+S",
        },
        CommandEntry {
            command: Command::SaveAs,
            label: "Save As…",
            shortcut: "Ctrl+Shift+S",
        },
        CommandEntry {
            command: Command::Close,
            label: "Close Tab",
            shortcut: "Ctrl+W",
        },
        CommandEntry {
            command: Command::Find,
            label: "Find",
            shortcut: "Ctrl+F",
        },
        CommandEntry {
            command: Command::Undo,
            label: "Undo",
            shortcut: "Ctrl+Z",
        },
        CommandEntry {
            command: Command::Redo,
            label: "Redo",
            shortcut: "Ctrl+Shift+Z / Ctrl+Y",
        },
        CommandEntry {
            command: Command::ToggleWrap,
            label: "Toggle Word Wrap",
            shortcut: "Ctrl+Shift+W",
        },
        CommandEntry {
            command: Command::ZoomIn,
            label: "Zoom In",
            shortcut: "Ctrl+=",
        },
        CommandEntry {
            command: Command::ZoomOut,
            label: "Zoom Out",
            shortcut: "Ctrl+-",
        },
        CommandEntry {
            command: Command::ResetZoom,
            label: "Reset Zoom",
            shortcut: "Ctrl+0",
        },
        CommandEntry {
            command: Command::Palette,
            label: "Command Palette",
            shortcut: "Ctrl+Shift+P",
        },
    ]
}
