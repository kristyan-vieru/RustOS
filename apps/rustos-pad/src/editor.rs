use std::ops::Range;

use egui::{Pos2, Rect, Response, Sense, Ui, Vec2};
use rustos_theme::{ACCENT, BORDER, TERMINAL_BG, TEXT, TEXT_MUTED};

use crate::state::{highlight, Buffer, Language};

const CURSOR_BLINK_MS: u64 = 500;
const GUTTER_PAD: f32 = 8.0;
const EDITOR_PAD: f32 = 8.0;

pub fn editor_ui(
    ui: &mut Ui,
    buf: &mut Buffer,
    lang: Language,
    wrap: bool,
    matches: &[(usize, Range<usize>)],
    current_match: Option<usize>,
) -> Response {
    let id = egui::Id::new("rustos-pad-editor");
    let outer = ui.available_rect_before_wrap();
    let digits = buf.line_count().to_string().len().max(1);
    let gutter_width = (digits as f32 + 3.0) * buf.font_size * 0.72 + GUTTER_PAD;
    let gutter_rect = Rect::from_min_size(outer.min, Vec2::new(gutter_width, outer.height()));
    let content_rect = Rect::from_min_max(
        Pos2::new(
            outer.min.x + gutter_width + EDITOR_PAD,
            outer.min.y + EDITOR_PAD,
        ),
        Pos2::new(outer.max.x - EDITOR_PAD, outer.max.y - EDITOR_PAD),
    );

    let response = ui.interact(content_rect, id, Sense::click_and_drag());
    let focused = ui.ctx().memory(|m| m.focused() == Some(id));

    if response.clicked() {
        ui.ctx().memory_mut(|m| m.request_focus(id));
        if let Some(pos) = response.interact_pointer_pos() {
            let line = line_from_y(ui.ctx(), buf, lang, wrap, content_rect, pos.y);
            buf.cursor = hit_test_char(ui.ctx(), buf, lang, wrap, content_rect, line, pos);
            buf.clear_selection();
        }
    }
    if response.double_clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let line = line_from_y(ui.ctx(), buf, lang, wrap, content_rect, pos.y);
            let idx = hit_test_char(ui.ctx(), buf, lang, wrap, content_rect, line, pos);
            buf.set_selection(buf.word_start(idx), buf.word_end(idx));
        }
    }
    if response.drag_started() && focused {
        buf.set_selection(buf.cursor, buf.cursor);
    }
    if response.dragged() && focused {
        if buf.sel.is_some() {
            if let Some(pos) = response.interact_pointer_pos() {
                let line = line_from_y(ui.ctx(), buf, lang, wrap, content_rect, pos.y);
                let idx = hit_test_char(ui.ctx(), buf, lang, wrap, content_rect, line, pos);
                if let Some((a, _b)) = buf.sel {
                    buf.set_selection(a.min(idx), a.max(idx));
                }
            }
        }
    }

    if focused {
        // Lock Tab/arrow keys to this widget so the editor indents instead of
        // yielding focus to the menu bar while the editor has focus.
        ui.ctx().memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                },
            )
        });
        let now = std::time::Instant::now();
        let blink_interval = std::time::Duration::from_millis(CURSOR_BLINK_MS);
        if now.duration_since(buf.last_blink) >= blink_interval {
            buf.caret_on = !buf.caret_on;
            buf.last_blink = now;
        }
        let next_blink = buf
            .last_blink
            .checked_add(blink_interval)
            .unwrap_or(now);
        ui.ctx().request_repaint_after(next_blink.saturating_duration_since(now));
        let mut changed = response.clicked()
            || response.double_clicked()
            || response.drag_started()
            || response.dragged();
        for event in ui.ctx().input(|i| i.events.to_vec()) {
            match event {
                egui::Event::Text(text) => {
                    changed = true;
                    for c in text.chars() {
                        if !c.is_control() {
                            buf.insert_char(c);
                        }
                    }
                }
                egui::Event::Paste(text) => {
                    changed = true;
                    buf.insert_str(&text);
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    changed = true;
                    handle_key(ui, buf, key, modifiers);
                }
                _ => {}
            }
        }
        if changed || buf.pending_scroll {
            ensure_cursor_visible(ui, buf, lang, wrap, &content_rect);
            buf.pending_scroll = false;
        }
        if response.hovered() {
            let wheel = ui.ctx().input(|i| i.smooth_scroll_delta);
            if wheel.y != 0.0 {
                buf.scroll.y = (buf.scroll.y + wheel.y * buf.line_height()).max(0.0);
            }
        }
    }

    buf.clamp_cursor();
    paint(
        ui,
        buf,
        lang,
        wrap,
        matches,
        current_match,
        focused,
        &content_rect,
        &gutter_rect,
        &outer,
    );
    ui.allocate_rect(content_rect, Sense::hover());
    response
}

fn line_from_y(
    ctx: &egui::Context,
    buf: &Buffer,
    lang: Language,
    wrap: bool,
    content: Rect,
    y: f32,
) -> usize {
    let mut y = y - content.min.y + buf.scroll.y;
    for (li, line_text) in buf.text.split('\n').enumerate() {
        let mut job = crate::state::highlight(line_text, lang, buf.font_size);
        job.wrap = if wrap {
            egui::text::TextWrapping::wrap_at_width(content.width())
        } else {
            egui::text::TextWrapping::no_max_width()
        };
        let galley = ctx.fonts(|f| f.layout_job(job));
        let h = galley.rect.height();
        if y < h {
            return li;
        }
        y -= h;
    }
    buf.line_count().saturating_sub(1)
}

fn hit_test_char(
    ctx: &egui::Context,
    buf: &Buffer,
    lang: Language,
    wrap: bool,
    content: Rect,
    line: usize,
    pos: Pos2,
) -> usize {
    let line_start = line_start_of(buf, line);
    let line_text = buf.line_text(line);
    let mut job = crate::state::highlight(line_text, lang, buf.font_size);
    job.wrap = if wrap {
        egui::text::TextWrapping::wrap_at_width(content.width())
    } else {
        egui::text::TextWrapping::no_max_width()
    };
    let galley = ctx.fonts(|f| f.layout_job(job));
    let mut row_y = 0.0;
    for row in &galley.rows {
        let row_rect = Rect::from_min_size(
            Pos2::new(
                content.min.x,
                content.min.y + row_y + row.rect.min.y - buf.scroll.y,
            ),
            row.rect.size(),
        );
        if pos.y >= row_rect.min.y && pos.y < row_rect.max.y {
            // binary search the char whose measured prefix ends nearest pos.x
            let char_count = line_text.chars().count();
            let mut lo = 0usize;
            let mut hi = char_count;
            while lo < hi {
                let mid = (lo + hi) / 2;
                let end = line_text
                    .char_indices()
                    .nth(mid)
                    .map(|(i, _)| i)
                    .unwrap_or(line_text.len());
                let prefix = &line_text[..=end];
                let mut pjob = crate::state::highlight(prefix, lang, buf.font_size);
                pjob.wrap = egui::text::TextWrapping::no_max_width();
                let w = ctx.fonts(|f| f.layout_job(pjob)).rect.width();
                if content.min.x + w > pos.x {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
            return line_start + lo.min(char_count);
        }
        row_y += row.rect.height();
    }
    line_end_of(buf, line)
}

fn line_start_of(buf: &Buffer, line: usize) -> usize {
    let mut start = 0usize;
    let mut cur = 0usize;
    while cur < line {
        match buf.text[start..].find('\n') {
            Some(p) => {
                start += p + 1;
                cur += 1;
            }
            None => return start,
        }
    }
    start
}

fn line_end_of(buf: &Buffer, line: usize) -> usize {
    let start = line_start_of(buf, line);
    buf.text[start..]
        .find('\n')
        .map(|p| start + p)
        .unwrap_or(buf.text.len())
}

fn handle_key(ui: &Ui, buf: &mut Buffer, key: egui::Key, modifiers: egui::Modifiers) {
    let ctrl = modifiers.command;
    let shift = modifiers.shift;
    match key {
        egui::Key::Escape => buf.clear_selection(),
        egui::Key::ArrowLeft => {
            if ctrl {
                buf.cursor = buf.word_start(buf.cursor);
            } else {
                buf.move_left();
            }
            if !shift {
                buf.clear_selection();
            }
        }
        egui::Key::ArrowRight => {
            if ctrl {
                buf.cursor = buf.word_end(buf.cursor);
            } else {
                buf.move_right();
            }
            if !shift {
                buf.clear_selection();
            }
        }
        egui::Key::ArrowUp => {
            buf.move_up();
            if !shift {
                buf.clear_selection();
            }
        }
        egui::Key::ArrowDown => {
            buf.move_down();
            if !shift {
                buf.clear_selection();
            }
        }
        egui::Key::Home => {
            buf.cursor = buf.line_start(buf.cursor);
            if !shift {
                buf.clear_selection();
            }
        }
        egui::Key::End => {
            buf.cursor = buf.line_end(buf.cursor);
            if !shift {
                buf.clear_selection();
            }
        }
        egui::Key::Enter => {
            buf.insert_newline();
            buf.clear_selection();
        }
        egui::Key::Backspace => {
            buf.backspace();
        }
        egui::Key::Delete => {
            buf.delete_forward();
        }
        egui::Key::Tab => {
            if modifiers.shift {
                if let Some((a, b)) = buf.selection_range() {
                    buf.unindent_lines(a, b);
                } else {
                    buf.unindent_lines(buf.cursor, buf.cursor);
                }
            } else {
                for _ in 0..crate::state::TAB_SPACES {
                    buf.insert_char(' ');
                }
            }
        }
        egui::Key::C => {
            if ctrl {
                if let Some(t) = buf.selected_text() {
                    ui.ctx().copy_text(t);
                }
            }
        }
        egui::Key::X => {
            if ctrl {
                if let Some(t) = buf.cut_selection() {
                    ui.ctx().copy_text(t);
                }
            }
        }
        egui::Key::V => {
            if ctrl {
                if let Ok(mut clipboard) = arboard::Clipboard::new() {
                    if let Ok(text) = clipboard.get_text() {
                        buf.insert_str(&text);
                    }
                }
            }
        }
        egui::Key::A => {
            if ctrl {
                buf.select_all();
            }
        }
        egui::Key::Z => {
            if ctrl {
                if shift {
                    buf.redo();
                } else {
                    buf.undo();
                }
            }
        }
        egui::Key::Y => {
            if ctrl && !shift {
                buf.redo();
            }
        }
        _ => {}
    }
    if shift {
        match key {
            egui::Key::ArrowLeft
            | egui::Key::ArrowRight
            | egui::Key::ArrowUp
            | egui::Key::ArrowDown
            | egui::Key::Home
            | egui::Key::End => {
                if buf.sel.is_none() {
                    buf.set_selection(buf.cursor, buf.cursor);
                }
            }
            _ => {}
        }
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(30));
}

fn ensure_cursor_visible(ui: &Ui, buf: &mut Buffer, lang: Language, wrap: bool, content: &Rect) {
    let (line, _) = buf.cursor_line_col();
    let mut y = 0.0f32;
    for li in 0..line {
        let mut job = crate::state::highlight(buf.line_text(li), lang, buf.font_size);
        job.wrap = if wrap {
            egui::text::TextWrapping::wrap_at_width(content.width())
        } else {
            egui::text::TextWrapping::no_max_width()
        };
        y += ui.ctx().fonts(|f| f.layout_job(job)).rect.height();
    }
    let line_h = buf.line_height();
    if y < buf.scroll.y {
        buf.scroll.y = y;
    } else if y + line_h > buf.scroll.y + content.height() {
        buf.scroll.y = (y + line_h - content.height()).max(0.0);
    }
}

fn char_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

fn byte_to_char_index(text: &str, byte: usize) -> usize {
    text.char_indices()
        .take_while(|(offset, _)| *offset < byte)
        .count()
}

fn text_width(ui: &Ui, text: &str, font_size: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple(
        text.to_string(),
        egui::FontId::new(font_size, egui::FontFamily::Monospace),
        TEXT,
        f32::MAX,
    );
    job.wrap = egui::text::TextWrapping::no_max_width();
    ui.ctx().fonts(|f| f.layout_job(job)).rect.width()
}

fn paint(
    ui: &mut Ui,
    buf: &Buffer,
    lang: Language,
    wrap: bool,
    matches: &[(usize, Range<usize>)],
    current_match: Option<usize>,
    focused: bool,
    content: &Rect,
    gutter: &Rect,
    outer: &Rect,
) {
    let painter = ui.painter();
    // 1. Backgrounds first: canvas and gutter, then the gutter divider.
    painter.rect_filled(*outer, 0.0, TERMINAL_BG);
    painter.rect_filled(*gutter, 0.0, TERMINAL_BG);
    painter.line_segment(
        [
            Pos2::new(gutter.max.x, gutter.min.y),
            Pos2::new(gutter.max.x, gutter.max.y),
        ],
        egui::Stroke::new(1.0_f32, BORDER),
    );

    let (cl, _cc) = buf.cursor_line_col();
    let sel = buf.selection_range();
    let wrap_job = if wrap {
        egui::text::TextWrapping::wrap_at_width(content.width())
    } else {
        egui::text::TextWrapping::no_max_width()
    };

    // Lay out exactly the visible lines once, keeping their scroll-relative
    // buffer positions. Row 0 / col 0 map to content.min, never off-screen.
    let mut visible: Vec<(usize, f32, std::sync::Arc<egui::Galley>, f32)> = Vec::new();
    let mut p_buf = 0.0f32;
    let view_top = buf.scroll.y;
    let view_bottom = buf.scroll.y + content.height();
    for (li, line_text) in buf.text.split('\n').enumerate() {
        if p_buf >= view_bottom {
            break;
        }
        let mut job = highlight(line_text, lang, buf.font_size);
        job.wrap = wrap_job.clone();
        let galley = ui.ctx().fonts(|f| f.layout_job(job));
        let height = galley.rect.height();
        if p_buf + height > view_top {
            visible.push((li, p_buf, galley, height));
        }
        p_buf += height;
    }

    // 2. Selection / active line / match backgrounds, before any glyphs.
    for (li, p, galley, _height) in &visible {
        let top = content.min.y + p - buf.scroll.y;
        if *li == cl {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(content.min.x, top),
                    Pos2::new(content.max.x, top + galley.rect.height()),
                ),
                0.0,
                rustos_theme::ACCENT_HOVER.linear_multiply(0.08),
            );
        }

        let line_text = buf.line_text(*li);
        let ls = line_start_of(buf, *li);
        let le = line_end_of(buf, *li);

        if let Some((a, b)) = sel {
            let overlap_start = a.max(ls);
            let overlap_end = b.min(le);
            if overlap_start < overlap_end {
                let sel_start_char = byte_to_char_index(line_text, overlap_start - ls);
                let sel_end_char = byte_to_char_index(line_text, overlap_end - ls);
                let mut char_idx = 0usize;
                for row in &galley.rows {
                    let row_start = char_idx;
                    let row_end = char_idx + row.glyphs.len();
                    if row_end > sel_start_char && row_start < sel_end_char {
                        let c0 = sel_start_char.max(row_start);
                        let c1 = sel_end_char.min(row_end);
                        let row_start_byte = char_byte(line_text, row_start);
                        let x0 = text_width(
                            ui,
                            &line_text[row_start_byte..char_byte(line_text, c0)],
                            buf.font_size,
                        );
                        let x1 = text_width(
                            ui,
                            &line_text[row_start_byte..char_byte(line_text, c1)],
                            buf.font_size,
                        );
                        painter.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(content.min.x + x0, top + row.rect.min.y),
                                Pos2::new(
                                    content.min.x + x1,
                                    top + row.rect.min.y + row.rect.height(),
                                ),
                            ),
                            0.0,
                            ACCENT.linear_multiply(0.35),
                        );
                    }
                    char_idx = row_end;
                }
            }
        }

        for (mi, (mline, mrange)) in matches.iter().enumerate() {
            if *mline != *li {
                continue;
            }
            if mrange.end <= ls || mrange.start >= le {
                continue;
            }
            // Matches are line-relative byte ranges (see FindState::find_in_buffer).
            let start_char = byte_to_char_index(line_text, mrange.start);
            let end_char = byte_to_char_index(line_text, mrange.end);
            let mut char_idx = 0usize;
            for row in &galley.rows {
                let row_start = char_idx;
                let row_end = char_idx + row.glyphs.len();
                if row_end > start_char && row_start < end_char {
                    let c0 = start_char.max(row_start);
                    let c1 = end_char.min(row_end);
                    let row_start_byte = char_byte(line_text, row_start);
                    let x0 = text_width(
                        ui,
                        &line_text[row_start_byte..char_byte(line_text, c0)],
                        buf.font_size,
                    );
                    let x1 = text_width(
                        ui,
                        &line_text[row_start_byte..char_byte(line_text, c1)],
                        buf.font_size,
                    );
                    painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(content.min.x + x0, top + row.rect.min.y),
                            Pos2::new(content.min.x + x1, top + row.rect.min.y + row.rect.height()),
                        ),
                        0.0,
                        if Some(mi) == current_match {
                            rustos_theme::SYNTAX_KEYWORD.linear_multiply(0.5)
                        } else {
                            ACCENT.linear_multiply(0.2)
                        },
                    );
                }
                char_idx = row_end;
            }
        }
    }

    // 3. Glyphs on top of their backgrounds.
    for (_li, p, galley, _height) in &visible {
        painter.galley(
            Pos2::new(content.min.x, content.min.y + p - buf.scroll.y),
            galley.clone(),
            TEXT,
        );
    }

    // 4. Gutter line numbers (with a brighter active-line band), after text so
    // they are never covered, but still left of the content.
    for (li, p, _galley, height) in &visible {
        let top = content.min.y + p - buf.scroll.y;
        if *li == cl {
            painter.rect_filled(
                Rect::from_min_max(gutter.min, Pos2::new(gutter.max.x, top + height)),
                0.0,
                rustos_theme::ACCENT_HOVER.linear_multiply(0.15),
            );
        }
        let num_text = (*li + 1).to_string();
        let num_job = egui::text::LayoutJob::simple(
            num_text,
            egui::FontId::new(buf.font_size, egui::FontFamily::Monospace),
            TEXT_MUTED,
            gutter.width(),
        );
        let num_galley = ui.ctx().fonts(|f| f.layout_job(num_job));
        painter.galley(
            Pos2::new(gutter.max.x - GUTTER_PAD - num_galley.rect.width(), top),
            num_galley,
            TEXT_MUTED,
        );
    }

    // 5. Caret last, with the accent color and consistent 10-12px inner padding
    // relative to the content edge. It is drawn only when the editor is focused
    // and the blink phase is on.
    if focused && buf.caret_on {
        let line_start = line_start_of(buf, cl);
        let prefix = &buf.text[line_start..buf.cursor];
        let mut prefix_job = highlight(prefix, lang, buf.font_size);
        prefix_job.wrap = wrap_job.clone();
        let prefix_galley = ui.ctx().fonts(|f| f.layout_job(prefix_job));
        let (lx, ly) = match prefix_galley.rows.last() {
            Some(row) => {
                let x = row
                    .glyphs
                    .last()
                    .map_or(row.rect.min.x, |g| g.pos.x + g.advance_width);
                (x, row.rect.min.y)
            }
            None => (0.0, 0.0),
        };
        let line_p = visible
            .iter()
            .find(|(li, _, _, _)| *li == cl)
            .map(|(_, p, _, _)| *p)
            .unwrap_or(0.0);
        let caret_x = (content.min.x + lx).max(content.min.x);
        let caret_y = content.min.y + line_p - buf.scroll.y + ly;
        let rect = Rect::from_min_max(
            Pos2::new(caret_x, caret_y),
            Pos2::new(caret_x + 1.5, caret_y + buf.line_height()),
        );
        painter.rect_filled(rect, 0.0, ACCENT);
    }
}
