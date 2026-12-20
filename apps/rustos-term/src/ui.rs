use std::sync::{Mutex, OnceLock};

use egui::{
    Align2, Color32, FontFamily, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::pty::{forge_trace_enabled, forge_trace_ms};
use crate::screen::{Row, Screen};

use rustos_theme::{ACCENT, BORDER, TERMINAL_BG, TEXT, TEXT_MUTED};

/// Block-cursor orange used by Forge (matches the crate/forge accent).
const CURSOR_ACCENT: Color32 = Color32::from_rgb(0xF9, 0x62, 0x00);

fn fade_color(fg: egui::Color32, bg: egui::Color32, amount: f32) -> egui::Color32 {
    let inverse = 1.0 - amount;
    egui::Color32::from_rgb(
        (fg.r() as f32 * inverse + bg.r() as f32 * amount).round() as u8,
        (fg.g() as f32 * inverse + bg.g() as f32 * amount).round() as u8,
        (fg.b() as f32 * inverse + bg.b() as f32 * amount).round() as u8,
    )
}

pub fn effective_colors(cell: crate::screen::Cell) -> (egui::Color32, egui::Color32) {
    if cell.reverse {
        (cell.bg_color(), cell.fg_color())
    } else {
        (cell.fg_color(), cell.bg_color())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    New,
    Close(usize),
    Select(usize),
}

pub fn draw_tabs(
    ui: &mut Ui,
    tabs: &[crate::app::TermTab],
    active: usize,
    _font_size: f32,
) -> Vec<TabAction> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        for (index, tab) in tabs.iter().enumerate() {
            let is_active = index == active;

            let font_id = FontId::new(12.0, FontFamily::Proportional);
            let text_color = if is_active { TEXT } else { TEXT_MUTED };
            let galley = ui.fonts(|fonts| {
                fonts.layout_job(egui::text::LayoutJob::simple(
                    tab.title.clone(),
                    font_id.clone(),
                    text_color,
                    f32::MAX,
                ))
            });
            let label_w = galley.size().x;

            const PAD_X: f32 = 10.0;
            const CLOSE_W: f32 = 18.0;
            const CLOSE_GAP: f32 = 6.0;
            const HEIGHT: f32 = 22.0;

            let width = PAD_X * 2.0 + label_w + CLOSE_GAP + CLOSE_W;
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::click());

            let fill = if is_active { ACCENT } else { Color32::TRANSPARENT };
            let stroke = if is_active {
                Stroke::new(1.0_f32, ACCENT)
            } else {
                Stroke::new(1.0_f32, BORDER)
            };
            ui.painter()
                .rect(rect, 4.0, fill, stroke, StrokeKind::Middle);

            ui.painter().text(
                Pos2::new(rect.min.x + PAD_X, rect.center().y),
                Align2::LEFT_CENTER,
                &tab.title,
                font_id,
                text_color,
            );

            let close_rect = Rect::from_min_size(
                Pos2::new(rect.max.x - PAD_X - CLOSE_W, rect.min.y),
                Vec2::new(CLOSE_W, HEIGHT),
            );
            let close_resp = ui.interact(
                close_rect,
                Id::new("term-tab-close").with(index),
                Sense::click(),
            );
            let close_color = if close_resp.hovered() { ACCENT } else { TEXT };
            ui.painter().text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                "×",
                FontId::new(11.0, FontFamily::Proportional),
                close_color,
            );

            if close_resp.clicked() {
                actions.push(TabAction::Close(index));
            } else if resp.clicked() {
                actions.push(TabAction::Select(index));
            }
        }
        ui.add_space(4.0);
        if ui.button("+").clicked() {
            actions.push(TabAction::New);
        }
    });
    actions
}

pub fn draw_row(
    ui: &Ui,
    row: &Row,
    origin: Pos2,
    font_size: f32,
    cell_w: f32,
    line_h: f32,
    selection: Option<((usize, usize), (usize, usize))>,
    row_index: usize,
) {
    let painter = ui.painter();
    if let Some((start, end)) = selection {
        let (mut sr, mut sc) = start;
        let (mut er, mut ec) = end;
        if (sr, sc) > (er, ec) {
            std::mem::swap(&mut sr, &mut er);
            std::mem::swap(&mut sc, &mut ec);
        }
        if row_index >= sr && row_index <= er {
            let x0 = if row_index == sr {
                origin.x + sc as f32 * cell_w
            } else {
                origin.x
            };
            let x1 = if row_index == er {
                origin.x + ec as f32 * cell_w
            } else {
                origin.x + row.len() as f32 * cell_w
            };
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(x0, origin.y),
                    Vec2::new((x1 - x0).max(1.0), line_h),
                ),
                0.0,
                rustos_theme::accent_with_alpha(0.35),
            );
        }
    }

    let font_id = FontId::new(font_size, FontFamily::Monospace);
    let mut start = 0usize;
    let mut index = 0usize;
    while index < row.len() {
        let cell = row[index];
        let key = (
            cell.reverse,
            cell.bold,
            cell.faint,
            cell.italic,
            cell.underline,
            cell.strike,
        );
        let mut end = index + 1;
        while end < row.len() {
            let next = row[end];
            if (
                next.reverse,
                next.bold,
                next.faint,
                next.italic,
                next.underline,
                next.strike,
            ) != key
            {
                break;
            }
            end += 1;
        }
        let text: String = row[start..end].iter().map(|cell| cell.ch).collect();
        let (fg, bg) = effective_colors(cell);
        let fg = if cell.faint {
            fade_color(fg, bg, 0.5)
        } else {
            fg
        };
        let mut rich = egui::RichText::new(text.clone())
            .font(font_id.clone())
            .color(fg);
        if cell.italic {
            rich = rich.italics();
        }
        if cell.underline {
            rich = rich.underline();
        }
        if cell.strike {
            rich = rich.strikethrough();
        }
        if cell.bold {
            rich = rich.strong();
        }
        let mut job = egui::text::LayoutJob::default();
        rich.append_to(
            &mut job,
            ui.style(),
            egui::FontSelection::Default,
            egui::Align::BOTTOM,
        );
        let galley = ui.fonts(|fonts| fonts.layout_job(job));
        let x = origin.x + index as f32 * cell_w;
        // Only paint a cell background rect when the background differs from the
        // default terminal bg (or the cell is in reverse video). Default cells
        // show the canvas background instead of being filled.
        if bg != TERMINAL_BG || cell.reverse {
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(x, origin.y),
                    Vec2::new((end - index) as f32 * cell_w, line_h),
                ),
                0.0,
                bg,
            );
        }
        painter.galley(Pos2::new(x, origin.y), galley, fg);
        index = end;
        start = end;
    }
}

/// Draw the terminal cursor using the same origin/cell math as [`draw_row`].
///
/// The block always sits exactly on `(cursor.row, cursor.col)` — never
/// `col +/- 1` and never offset by `pending_wrap` — and it is drawn first.
/// Any non-space glyph at that cell is then redrawn on top in crisp dark
/// ink (`#0f141b`, i.e. `TERMINAL_BG`) so a character under the cursor is
/// never covered or hidden.
pub fn draw_cursor(
    ui: &mut Ui,
    screen: &Screen,
    focused: bool,
    origin: Pos2,
    font_size: f32,
    cell_w: f32,
    line_h: f32,
) {
    let (row, col) = screen.cursor;
    let x = origin.x + col as f32 * cell_w;
    let y = origin.y + row as f32 * line_h;
    let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_w, line_h));
    let painter = ui.painter();

    if forge_trace_enabled() {
        let cell = screen
            .cells
            .get(row)
            .and_then(|line| line.get(col))
            .copied()
            .unwrap_or_default();
        let cell_prev = screen
            .cells
            .get(row)
            .and_then(|line| line.get(col.saturating_sub(1)))
            .copied()
            .unwrap_or_default();
        static PREV: OnceLock<Mutex<Option<(usize, usize)>>> = OnceLock::new();
        let prev = PREV.get_or_init(|| Mutex::new(None));
        let mut prev = prev.lock().unwrap_or_else(|e| e.into_inner());
        let key = (row, col);
        if prev.as_ref() != Some(&key) {
            *prev = Some(key);
            eprintln!(
                "[FORGE +{}ms] draw_cursor screen.cursor=({},{}) col={} origin.x={:.1} cell_w={:.1} rect={:?} cell.ch={:?} cell.ch_minus_1={:?}",
                forge_trace_ms(),
                row,
                col,
                col,
                origin.x,
                cell_w,
                rect,
                cell.ch,
                cell_prev.ch,
            );
        }
    }

    if focused {
        painter.rect_filled(rect, 0.0, CURSOR_ACCENT);
        let cell = &screen.cells[row][col];
        if cell.ch != ' ' {
            let font_id = FontId::new(font_size, FontFamily::Monospace);
            let job =
                egui::text::LayoutJob::simple(cell.ch.to_string(), font_id, TERMINAL_BG, f32::MAX);
            let galley = ui.fonts(|fonts| fonts.layout_job(job));
            painter.galley(Pos2::new(x, y), galley, TERMINAL_BG);
        }
    } else {
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, ACCENT), StrokeKind::Middle);
    }
}

#[cfg(test)]
mod tests {
    use super::effective_colors;
    use crate::screen::{Cell, Color};
    use egui::text::{FontDefinitions, Fonts, LayoutJob};
    use egui::{FontFamily, FontId};
    use rustos_theme::TEXT;

    fn cell(fg: Color, bg: Color, reverse: bool) -> Cell {
        Cell {
            ch: 'X',
            fg,
            bg,
            bold: false,
            faint: false,
            italic: false,
            underline: false,
            reverse,
            strike: false,
        }
    }

    #[test]
    fn effective_colors_swap_for_reverse_video() {
        let normal = cell(Color::Named(1), Color::Named(4), false);
        let (fg, bg) = effective_colors(normal);
        assert_eq!(fg, normal.fg_color());
        assert_eq!(bg, normal.bg_color());

        let reversed = cell(Color::Named(1), Color::Named(4), true);
        let (fg, bg) = effective_colors(reversed);
        assert_eq!(fg, reversed.bg_color());
        assert_eq!(bg, reversed.fg_color());
        assert_ne!(fg, bg);
    }

    #[test]
    fn effective_colors_default_text_on_terminal_background() {
        let (fg, bg) = effective_colors(Cell::default());
        assert_eq!(fg, TEXT);
        assert_eq!(bg, rustos_theme::TERMINAL_BG);
    }

    #[test]
    fn cell_w_matches_rendered_line_width_without_drift() {
        for pixels_per_point in [1.0_f32, 1.25] {
            let fonts = Fonts::new(pixels_per_point, 2048, FontDefinitions::default());
            let font_size = 13.0;
            let font_id = FontId::new(font_size, FontFamily::Monospace);

            let sample = "M".repeat(64);
            let job = LayoutJob::simple(sample, font_id.clone(), TEXT, f32::MAX);
            let cell_w = fonts.layout_job(job).size().x / 64.0;

            let line = "PS C:\\Projects\\rust-win-os\\apps> echo \"hello\"".to_string();
            let n = line.chars().count();
            assert_eq!(n, 45, "the regression line must be 45 characters");
            let line_job = LayoutJob::simple(line, font_id.clone(), TEXT, f32::MAX);
            let measured = fonts.layout_job(line_job).size().x;
            let predicted = n as f32 * cell_w;
            let drift = (measured - predicted).abs();
            assert!(
                drift <= 0.5,
                "cell_w drift over a 45-char line must be <= 0.5 px, got {drift:.4} px (predicted {predicted:.2} vs measured {measured:.2})"
            );
        }
    }
}
