use std::path::PathBuf;
use std::time::Duration;

use eframe::egui;
use egui::{FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use rustos_theme::{paint_forge_mark, ACCENT, BORDER, CANVAS, TERMINAL_BG, TEXT, TEXT_MUTED};

use crate::pty::{forge_trace_enabled, forge_trace_ms, PtySession};
use crate::screen::{Row, Screen};
use crate::ui::{draw_cursor, draw_row, draw_tabs, TabAction};

const DEFAULT_FONT: f32 = 13.0;
const MIN_FONT: f32 = 8.0;
const MAX_FONT: f32 = 32.0;
const TERMINAL_PADDING: f32 = 11.0;
const TERMINAL_WIDGET_ID: &str = "forge.terminal.canvas";
/// One-shot repaint fallback scheduled after writing bytes to the PTY.
///
/// The reader thread also asks for a repaint per chunk, but when the UI has
/// been idle it is not guaranteed that a wake-up produces a frame in time for
/// the echoed character. Scheduling a single bounded repaint after every write
/// guarantees the echo is painted instead of waiting for the next keystroke.
/// It fires once and never while the app is idle.
const INPUT_REPAIR_DELAY: Duration = Duration::from_millis(16);

pub struct TermTab {
    pub title: String,
    cwd: PathBuf,
    session: Option<PtySession>,
    screen: Screen,
    exited: bool,
    error: Option<String>,
}

pub struct TermApp {
    ctx: egui::Context,
    tabs: Vec<TermTab>,
    active: usize,
    scroll: usize,
    selection: Option<((usize, usize), (usize, usize))>,
    drag_anchor: Option<(usize, usize)>,
    font_size: f32,
    status: Option<String>,
    focus_canvas: bool,
    /// Bounded one-shot repaint budget for the Windows swapchain.
    ///
    /// Set to 2 whenever `poll()` feeds fresh PTY output to the screen or the
    /// screen otherwise changes. Spent at the end of `update()` (decrement +
    /// `ctx.request_repaint()`) until it reaches 0, forcing any stale
    /// backbuffer/swapchain frame containing the newest echoed glyph to present
    /// immediately instead of waiting for the next keystroke or mouse move.
    /// It always stops at 0, so idle CPU is exactly zero while nothing changes.
    flush_frames: u8,
}

impl TermApp {
    pub fn new(cc: &eframe::CreationContext, args: &[String]) -> Self {
        let requested_cwd = args
            .windows(2)
            .find(|pair| pair[0] == "--working-dir")
            .map(|pair| PathBuf::from(&pair[1]))
            .filter(|path| path.is_dir());
        let cwd = requested_cwd
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(dirs_home);

        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            tabs: Vec::new(),
            active: 0,
            scroll: 0,
            selection: None,
            drag_anchor: None,
            font_size: DEFAULT_FONT,
            status: None,
            focus_canvas: true,
            flush_frames: 0,
        };
        let shell = default_shell();
        if let Err(error) = app.spawn_tab(&shell, cwd, 120, 40) {
            app.status = Some(error);
        }
        app
    }

    fn spawn_tab(
        &mut self,
        shell: &str,
        cwd: PathBuf,
        cols: usize,
        rows: usize,
    ) -> Result<(), String> {
        let tab = self.make_tab(shell, cwd, cols, rows);
        let error = tab.error.clone();
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.scroll = 0;
        self.selection = None;
        self.drag_anchor = None;
        match error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn make_tab(&self, shell: &str, cwd: PathBuf, cols: usize, rows: usize) -> TermTab {
        let mut shell = shell;
        let mut session =
            PtySession::spawn(shell, &cwd, cols as u16, rows as u16, self.ctx.clone());
        if session.is_err() && cfg!(windows) && shell.eq_ignore_ascii_case("powershell.exe") {
            shell = "cmd.exe";
            session = PtySession::spawn(shell, &cwd, cols as u16, rows as u16, self.ctx.clone());
        }
        let screen = Screen::new(cols, rows);
        let title = shell_name(shell);
        match session {
            Ok(session) => TermTab {
                title,
                cwd,
                session: Some(session),
                screen,
                exited: false,
                error: None,
            },
            Err(error) => TermTab {
                title,
                cwd,
                session: None,
                screen,
                exited: true,
                error: Some(format!("failed to spawn {shell}: {error}")),
            },
        }
    }

    fn active_tab_mut(&mut self) -> Option<&mut TermTab> {
        self.tabs.get_mut(self.active)
    }

    fn active_screen(&self) -> Option<&Screen> {
        self.tabs.get(self.active).map(|tab| &tab.screen)
    }

    fn send_bytes(&mut self, bytes: &[u8]) {
        if let Some(tab) = self.active_tab_mut() {
            if let Some(session) = tab.session.as_mut() {
                match session.write(bytes) {
                    Ok(()) => {
                        // Ask for one more frame so the shell's echo of this
                        // exact write is painted, even if the reader thread's
                        // wake-up races the frame that just handled the key.
                        self.ctx.request_repaint_after(INPUT_REPAIR_DELAY);
                    }
                    Err(error) => {
                        self.status = Some(format!("write failed: {error}"));
                    }
                }
            }
        }
    }

    /// Drain every tab, feed its output to the screen and answer any terminal
    /// queries. Non-blocking: `PtySession::poll` only ever calls `try_recv`.
    ///
    /// Called once per frame, after input handling, so the frame that handles a
    /// keystroke also paints that keystroke's echo. Sets `flush_frames = 2`
    /// whenever any tab was fed, forcing the Windows swapchain to present the
    /// new frame immediately instead of waiting for the next event.
    fn pump_tabs(&mut self) -> Vec<String> {
        let mut errors = Vec::new();
        let mut fed_any = false;
        for tab in self.tabs.iter_mut() {
            let Some(session) = tab.session.as_mut() else {
                continue;
            };
            let data = session.poll();
            if !data.is_empty() {
                fed_any = true;
                tab.screen.feed(&data);
                let responses = tab.screen.take_pending_responses();
                if !responses.is_empty() {
                    if let Err(error) = session.write(&responses) {
                        errors.push(format!("PTY write failed: {error}"));
                    }
                }
            }
            if let Some(error) = session.take_error() {
                tab.error = Some(error.clone());
                errors.push(error);
            }
            tab.exited = tab.exited || session.exited;
        }
        if fed_any {
            self.flush_frames = 2;
        }
        errors
    }

    fn new_tab(&mut self, shell: &str) {
        let cwd = self
            .tabs
            .get(self.active)
            .map(|tab| tab.cwd.clone())
            .unwrap_or_else(dirs_home);
        let cols = self.tabs.first().map(|tab| tab.screen.cols).unwrap_or(120);
        let rows = self.tabs.first().map(|tab| tab.screen.rows).unwrap_or(40);
        if let Err(error) = self.spawn_tab(shell, cwd, cols, rows) {
            self.status = Some(error);
        }
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if let Some(tab) = self.tabs.get_mut(index) {
            if let Some(session) = tab.session.as_mut() {
                session.close();
            }
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            let shell = default_shell();
            let tab = self.make_tab(&shell, dirs_home(), 120, 40);
            if let Some(error) = &tab.error {
                self.status = Some(error.clone());
            }
            self.tabs.push(tab);
            self.active = 0;
        } else {
            self.active = self.active.min(self.tabs.len() - 1);
        }
        self.scroll = 0;
        self.selection = None;
        self.drag_anchor = None;
    }

    fn paste(&mut self) {
        let mut clipboard = match arboard::Clipboard::new() {
            Ok(clipboard) => clipboard,
            Err(_) => return,
        };
        let text = match clipboard.get_text() {
            Ok(text) => text,
            Err(_) => return,
        };
        self.send_bytes(text.as_bytes());
    }

    fn ctrl_byte(key: egui::Key) -> Option<u8> {
        macro_rules! ctrl {
            ($key:ident, $byte:literal) => {
                if key == egui::Key::$key {
                    return Some($byte);
                }
            };
        }
        ctrl!(A, 0x01);
        ctrl!(B, 0x02);
        ctrl!(C, 0x03);
        ctrl!(D, 0x04);
        ctrl!(E, 0x05);
        ctrl!(F, 0x06);
        ctrl!(G, 0x07);
        ctrl!(H, 0x08);
        ctrl!(I, 0x09);
        ctrl!(J, 0x0a);
        ctrl!(K, 0x0b);
        ctrl!(L, 0x0c);
        ctrl!(M, 0x0d);
        ctrl!(N, 0x0e);
        ctrl!(O, 0x0f);
        ctrl!(P, 0x10);
        ctrl!(Q, 0x11);
        ctrl!(R, 0x12);
        ctrl!(S, 0x13);
        ctrl!(T, 0x14);
        ctrl!(U, 0x15);
        ctrl!(V, 0x16);
        ctrl!(W, 0x17);
        ctrl!(X, 0x18);
        ctrl!(Y, 0x19);
        ctrl!(Z, 0x1a);
        None
    }

    fn handle_key(
        &mut self,
        ctx: &egui::Context,
        key: egui::Key,
        mods: egui::Modifiers,
        text: &str,
    ) {
        if mods.ctrl && mods.shift {
            match key {
                egui::Key::T => {
                    let shell = default_shell();
                    self.new_tab(&shell);
                    return;
                }
                egui::Key::W => {
                    self.close_tab(self.active);
                    return;
                }
                egui::Key::C => {
                    if let Some(text) = self.selection_text() {
                        ctx.copy_text(text);
                    }
                    return;
                }
                egui::Key::V => {
                    self.paste();
                    return;
                }
                _ => {}
            }
        }

        if mods.command && !mods.ctrl {
            match key {
                egui::Key::T => {
                    let shell = default_shell();
                    self.new_tab(&shell);
                    return;
                }
                egui::Key::W => {
                    self.close_tab(self.active);
                    return;
                }
                egui::Key::C => {
                    if let Some(text) = self.selection_text() {
                        ctx.copy_text(text);
                    }
                    return;
                }
                egui::Key::X => {
                    if let Some(text) = self.selection_text() {
                        ctx.copy_text(text);
                        self.selection = None;
                        self.drag_anchor = None;
                    }
                    return;
                }
                egui::Key::V => {
                    self.paste();
                    return;
                }
                _ => {}
            }
        }

        if mods.ctrl && key == egui::Key::V {
            self.paste();
            return;
        }

        if mods.ctrl {
            let byte = match key {
                egui::Key::Plus | egui::Key::Equals => {
                    self.font_size = (self.font_size + 1.0).min(MAX_FONT);
                    return;
                }
                egui::Key::Minus => {
                    self.font_size = (self.font_size - 1.0).max(MIN_FONT);
                    return;
                }
                egui::Key::Num0 => {
                    self.font_size = DEFAULT_FONT;
                    return;
                }
                egui::Key::L => {
                    if let Some(tab) = self.active_tab_mut() {
                        if let Some(session) = tab.session.as_mut() {
                            let _ = session.write(b"\x0c");
                        }
                        tab.screen.clear();
                        tab.screen.clear_scrollback();
                    }
                    self.flush_frames = 2;
                    return;
                }
                _ => Self::ctrl_byte(key),
            };
            if let Some(byte) = byte {
                self.send_bytes(&[byte]);
            }
            return;
        }

        if mods.alt {
            if let Some(character) = key_char(key, mods.shift) {
                if !text.contains(character) {
                    let code = character as u32;
                    if code <= 0xff {
                        self.send_bytes(&[0x1b, code as u8]);
                    }
                }
            }
            return;
        }

        if let Some(character) = key_char(key, mods.shift) {
            if !text.contains(character) {
                let code = character as u32;
                if code <= 0xff {
                    self.send_bytes(&[code as u8]);
                }
            }
            return;
        }

        if let Some(bytes) = special_key_bytes(key) {
            self.send_bytes(bytes);
            return;
        }

        match key {
            egui::Key::PageUp => {
                if let Some(tab) = self.active_screen() {
                    let lines = tab.rows.saturating_sub(1);
                    self.scroll = self.scroll.saturating_add(lines).max(1);
                }
            }
            egui::Key::PageDown => {
                if let Some(tab) = self.active_screen() {
                    let lines = tab.rows.saturating_sub(1);
                    self.scroll = self.scroll.saturating_sub(lines);
                }
            }
            _ => {}
        }
    }

    fn selection_text(&self) -> Option<String> {
        let ((sr, sc), (er, ec)) = self.selection?;
        let (start_row, start_col) = (sr.min(er), sc.min(ec));
        let (end_row, end_col) = (sr.max(er), sc.max(ec));
        if self.scroll > 0 {
            return None;
        }
        let tab = self.tabs.get(self.active)?;
        let screen = &tab.screen;
        let last_row = end_row.min(screen.rows.saturating_sub(1));
        let mut out = String::new();
        for row in start_row..=last_row {
            let line = &screen.cells[row];
            let from = if row == start_row { start_col } else { 0 };
            let to = if row == end_row {
                end_col.min(line.len())
            } else {
                line.len().min(screen.cols)
            };
            if to > from {
                out.push_str(
                    &line[from..to]
                        .iter()
                        .map(|cell| cell.ch)
                        .collect::<String>(),
                );
            }
            if row != last_row {
                out.push('\n');
            }
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    /// Route one frame of input events to the PTY.
    ///
    /// Printable text is sent as a batch, and each printable key is additionally
    /// sent when its character is not already present in that batch. The old
    /// global "has text" shortcut dropped a key whenever an unrelated `Text`
    /// event shared the frame, which could hide the last typed character.
    fn handle_events(&mut self, ctx: &egui::Context, events: Vec<egui::Event>) {
        let mut text = String::new();
        let mut paste = String::new();
        let mut keys: Vec<(egui::Key, egui::Modifiers)> = Vec::new();
        for event in events {
            match event {
                egui::Event::Text(value) => {
                    if forge_trace_enabled() {
                        eprintln!("[FORGE +{}ms] ev=Text({:?})", forge_trace_ms(), value);
                    }
                    text.push_str(&value);
                }
                egui::Event::Paste(value) => {
                    if forge_trace_enabled() {
                        eprintln!("[FORGE +{}ms] ev=Paste({:?})", forge_trace_ms(), value);
                    }
                    paste.push_str(&value);
                }
                egui::Event::Copy => {
                    if let Some(selection) = self.selection_text() {
                        ctx.copy_text(selection);
                    }
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if forge_trace_enabled() {
                        eprintln!(
                            "[FORGE +{}ms] ev=Key({:?},{:?})",
                            forge_trace_ms(),
                            key,
                            modifiers
                        );
                    }
                    keys.push((key, modifiers));
                }
                _ => {}
            }
        }
        if !paste.is_empty() {
            self.send_bytes(paste.as_bytes());
        }
        if !text.is_empty() {
            self.send_bytes(text.as_bytes());
        }
        for (key, modifiers) in keys {
            self.handle_key(ctx, key, modifiers, &text);
        }
    }

    fn draw_terminal(&mut self, ui: &mut Ui) {
        let font_id = FontId::new(self.font_size, FontFamily::Monospace);
        let sample = "M".repeat(64);
        let job = egui::text::LayoutJob::simple(sample, font_id.clone(), TEXT, f32::MAX);
        let galley = ui.fonts(|fonts| fonts.layout_job(job));
        let cell_w = (galley.size().x / 64.0).max(1.0);
        let line_h = galley.size().y.max(1.0);

        let content = ui.available_rect_before_wrap();
        let inner = content.shrink(TERMINAL_PADDING);
        let cols = ((inner.width() / cell_w).floor() as usize).max(1);
        let rows = ((inner.height() / line_h).floor() as usize).max(1);

        {
            let Some(tab) = self.tabs.get_mut(self.active) else {
                return;
            };
            if cols != tab.screen.cols || rows != tab.screen.rows {
                tab.screen.resize(cols, rows);
                if let Some(session) = tab.session.as_mut() {
                    let _ = session.resize(cols as u16, rows as u16);
                }
                self.flush_frames = 2;
            }
        }

        let response = ui.interact(
            content,
            egui::Id::new(TERMINAL_WIDGET_ID),
            Sense::click_and_drag(),
        );
        if response.clicked() {
            response.request_focus();
        }
        if self.focus_canvas {
            response.request_focus();
            self.focus_canvas = false;
        }
        if response.has_focus() {
            ui.ctx().memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    egui::Id::new(TERMINAL_WIDGET_ID),
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }
        if response.dragged() || response.clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let col = ((pointer.x - inner.min.x) / cell_w)
                    .floor()
                    .clamp(0.0, cols as f32 - 1.0) as usize;
                let row = ((pointer.y - inner.min.y) / line_h)
                    .floor()
                    .clamp(0.0, rows as f32 - 1.0) as usize;
                if response.dragged() {
                    if let Some(anchor) = self.drag_anchor {
                        self.selection = Some((anchor, (row, col)));
                    }
                } else {
                    self.drag_anchor = Some((row, col));
                    self.selection = None;
                }
            }
        }

        let scroll_delta = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll_delta.abs() > 0.5 {
            let notches = (scroll_delta / line_h).round() as isize;
            let max = self.tabs[self.active].screen.scrollback.len();
            let delta = if scroll_delta < 0.0 {
                notches
            } else {
                -notches
            };
            let current = self.scroll as isize;
            self.scroll = (current + delta).clamp(0, max as isize).max(0) as usize;
        }

        let painter = ui.painter();
        painter.rect_filled(content, 0.0, TERMINAL_BG);

        let screen = &self.tabs[self.active].screen;
        let total = screen.scrollback.len() + screen.rows;
        let end = total.saturating_sub(self.scroll);
        let start = end.saturating_sub(rows);
        let view: Vec<&Row> = (start..end)
            .map(|index| {
                if index < screen.scrollback.len() {
                    &screen.scrollback[index]
                } else {
                    &screen.cells[index - screen.scrollback.len()]
                }
            })
            .collect();

        let selection = if self.scroll == 0 {
            self.selection
        } else {
            None
        };
        for (index, row) in view.iter().enumerate() {
            let y = inner.min.y + index as f32 * line_h;
            draw_row(
                ui,
                row,
                Pos2::new(inner.min.x, y),
                self.font_size,
                cell_w,
                line_h,
                selection,
                index,
            );
        }

        let active_error = self.tabs.get(self.active).and_then(|tab| tab.error.clone());
        let active_exited = self.tabs.get(self.active).is_some_and(|tab| tab.exited);

        if screen.scrollback.len() > 0 || self.scroll > 0 {
            let track = Rect::from_min_size(
                Pos2::new(content.max.x - 6.0, content.min.y),
                Vec2::new(4.0, content.height()),
            );
            painter.rect_filled(track, 0.0, BORDER);
            let max_scroll = screen.scrollback.len().max(1) as f32;
            let thumb_h = (content.height() * (rows as f32 / total.max(1) as f32))
                .max(12.0)
                .min(content.height());
            let travel = (content.height() - thumb_h).max(0.0);
            let thumb_y = track.min.y + (self.scroll as f32 / max_scroll) * travel;
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(track.min.x, thumb_y), Vec2::new(4.0, thumb_h)),
                0.0,
                ACCENT,
            );
        }

        if self.scroll == 0 && !active_exited {
            let focused = response.has_focus() || response.hovered();
            draw_cursor(
                ui,
                screen,
                focused,
                Pos2::new(inner.min.x, inner.min.y),
                self.font_size,
                cell_w,
                line_h,
            );
        }

        let painter = ui.painter();

        if let Some(error) = active_error.as_deref() {
            let text = format!("Terminal error: {error}");
            let galley = ui.fonts(|fonts| {
                fonts.layout_no_wrap(
                    text.to_string(),
                    FontId::new(14.0, FontFamily::Proportional),
                    ACCENT,
                )
            });
            painter.galley(
                Pos2::new(
                    content.min.x + (content.width() - galley.size().x) * 0.5,
                    content.min.y + content.height() * 0.5 - galley.size().y * 0.5,
                ),
                galley,
                ACCENT,
            );
        } else if active_exited {
            let exit_code = self
                .tabs
                .get(self.active)
                .and_then(|tab| tab.session.as_ref())
                .and_then(|session| session.exit_code);
            let text = match exit_code {
                Some(code) => {
                    format!("Process exited (code {code}) — close this tab with Ctrl+Shift+W")
                }
                None => "Process exited — close this tab with Ctrl+Shift+W".to_string(),
            };
            let galley = ui.fonts(|fonts| {
                fonts.layout_no_wrap(
                    text.to_string(),
                    FontId::new(14.0, FontFamily::Proportional),
                    TEXT_MUTED,
                )
            });
            painter.galley(
                Pos2::new(
                    content.min.x + (content.width() - galley.size().x) * 0.5,
                    content.min.y + content.height() * 0.5 - galley.size().y * 0.5,
                ),
                galley,
                TEXT_MUTED,
            );
        }
    }
}

fn key_char(key: egui::Key, shift: bool) -> Option<char> {
    let base = match key {
        egui::Key::A => 'a',
        egui::Key::B => 'b',
        egui::Key::C => 'c',
        egui::Key::D => 'd',
        egui::Key::E => 'e',
        egui::Key::F => 'f',
        egui::Key::G => 'g',
        egui::Key::H => 'h',
        egui::Key::I => 'i',
        egui::Key::J => 'j',
        egui::Key::K => 'k',
        egui::Key::L => 'l',
        egui::Key::M => 'm',
        egui::Key::N => 'n',
        egui::Key::O => 'o',
        egui::Key::P => 'p',
        egui::Key::Q => 'q',
        egui::Key::R => 'r',
        egui::Key::S => 's',
        egui::Key::T => 't',
        egui::Key::U => 'u',
        egui::Key::V => 'v',
        egui::Key::W => 'w',
        egui::Key::X => 'x',
        egui::Key::Y => 'y',
        egui::Key::Z => 'z',
        egui::Key::Num0 => '0',
        egui::Key::Num1 => '1',
        egui::Key::Num2 => '2',
        egui::Key::Num3 => '3',
        egui::Key::Num4 => '4',
        egui::Key::Num5 => '5',
        egui::Key::Num6 => '6',
        egui::Key::Num7 => '7',
        egui::Key::Num8 => '8',
        egui::Key::Num9 => '9',
        egui::Key::Space => ' ',
        egui::Key::Minus => {
            if shift {
                '_'
            } else {
                '-'
            }
        }
        egui::Key::Equals => {
            if shift {
                '+'
            } else {
                '='
            }
        }
        egui::Key::Backtick => {
            if shift {
                '~'
            } else {
                '`'
            }
        }
        egui::Key::OpenBracket => {
            if shift {
                '{'
            } else {
                '['
            }
        }
        egui::Key::CloseBracket => {
            if shift {
                '}'
            } else {
                ']'
            }
        }
        egui::Key::Backslash => {
            if shift {
                '|'
            } else {
                '\\'
            }
        }
        egui::Key::Semicolon => {
            if shift {
                ':'
            } else {
                ';'
            }
        }
        egui::Key::Quote => {
            if shift {
                '"'
            } else {
                '\''
            }
        }
        egui::Key::Comma => {
            if shift {
                '<'
            } else {
                ','
            }
        }
        egui::Key::Period => {
            if shift {
                '>'
            } else {
                '.'
            }
        }
        egui::Key::Slash => {
            if shift {
                '?'
            } else {
                '/'
            }
        }
        egui::Key::Exclamationmark => '!',
        egui::Key::Questionmark => '?',
        egui::Key::Colon => ':',
        egui::Key::Pipe => '|',
        _ => return None,
    };
    Some(if shift && base.is_ascii_lowercase() {
        base.to_ascii_uppercase()
    } else {
        base
    })
}

fn special_key_bytes(key: egui::Key) -> Option<&'static [u8]> {
    Some(match key {
        egui::Key::Enter => b"\r",
        egui::Key::Backspace => b"\x7f",
        egui::Key::Tab => b"\t",
        egui::Key::Escape => b"\x1b",
        egui::Key::ArrowUp => b"\x1b[A",
        egui::Key::ArrowDown => b"\x1b[B",
        egui::Key::ArrowRight => b"\x1b[C",
        egui::Key::ArrowLeft => b"\x1b[D",
        egui::Key::Home => b"\x1b[H",
        egui::Key::End => b"\x1b[F",
        egui::Key::Delete => b"\x1b[3~",
        egui::Key::Insert => b"\x1b[2~",
        _ => return None,
    })
}

fn default_shell() -> String {
    #[cfg(windows)]
    {
        "powershell.exe".to_string()
    }
    #[cfg(not(windows))]
    {
        if let Some(shell) = std::env::var_os("SHELL") {
            let shell = PathBuf::from(shell);
            if shell.is_file() {
                return shell.to_string_lossy().into_owned();
            }
        }
        for candidate in ["/bin/bash", "/bin/sh"] {
            if std::path::Path::new(candidate).is_file() {
                return candidate.to_string();
            }
        }
        "/bin/sh".to_string()
    }
}

fn shell_name(shell: &str) -> String {
    let name = shell.replace('\\', "/");
    let name = name
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("shell");
    let name = name.strip_suffix(".exe").unwrap_or(name);
    if name.eq_ignore_ascii_case("powershell") {
        "PowerShell".to_string()
    } else {
        name.to_string()
    }
}

fn dirs_home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| PathBuf::from("/"))
}

impl eframe::App for TermApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Strict frame order: handle input (write+flush to the PTY immediately),
        // then poll for PTY output and feed it to the screen, then paint. The
        // frame therefore never renders a screen that predates the input it just
        // handled, and any freshly echoed glyph is drawn in the same frame.
        self.handle_events(ctx, ctx.input(|input| input.events.clone()));

        let read_errors = self.pump_tabs();

        if let Some(error) = read_errors.first() {
            self.status = Some(error.clone());
        }

        let mut actions: Vec<TabAction> = Vec::new();
        egui::TopBottomPanel::top("rustos-term-tabs")
            .frame(
                egui::Frame::new()
                    .fill(CANVAS)
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                // Forge brand mark in the left corner of the tab bar.
                let mark_center = ui.cursor().min + Vec2::new(10.0, 9.0);
                paint_forge_mark(ui.painter(), mark_center, 18.0);
                ui.add_space(24.0);
                actions = draw_tabs(ui, &self.tabs, self.active, self.font_size);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}pt", self.font_size))
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                });
                if let Some(status) = &self.status {
                    ui.label(RichText::new(status).size(10.0).color(ACCENT));
                }

                // Subtle divider between the tab bar and the terminal canvas.
                let rect = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x, rect.max.y),
                        Pos2::new(rect.max.x, rect.max.y),
                    ],
                    Stroke::new(1.0_f32, BORDER),
                );
            });
        for action in actions {
            match action {
                TabAction::New => {
                    let shell = default_shell();
                    self.new_tab(&shell);
                    self.focus_canvas = true;
                }
                TabAction::Close(index) => {
                    self.close_tab(index);
                    self.focus_canvas = true;
                }
                TabAction::Select(index) => {
                    if index < self.tabs.len() {
                        self.active = index;
                        self.scroll = 0;
                        self.selection = None;
                        self.focus_canvas = true;
                    }
                }
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(TERMINAL_BG))
            .show(ctx, |ui| {
                self.draw_terminal(ui);
            });

        if let Some(tab) = self.tabs.get(self.active) {
            if tab.exited && self.status.is_none() {
                self.status = Some("The process in this tab exited.".to_string());
            }
        }

        // Spend the bounded one-shot repaint budget for the Windows swapchain:
        // present any frame containing freshly fed PTY output immediately
        // instead of waiting for the next keystroke or mouse move. Stops at 0,
        // so idle CPU is exactly zero while nothing changes.
        if self.flush_frames > 0 {
            self.flush_frames -= 1;
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for tab in self.tabs.iter_mut() {
            if let Some(session) = tab.session.as_mut() {
                session.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        default_shell, key_char, special_key_bytes, PtySession, Screen, TermApp, DEFAULT_FONT,
    };
    use eframe::egui;
    use std::path::PathBuf;
    use std::time::Duration;

    #[test]
    fn pty_round_trip_echoes_forge_ok() {
        let ctx = egui::Context::default();
        let shell = default_shell();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut session = PtySession::spawn(&shell, &cwd, 80, 24, ctx.clone())
            .expect("failed to spawn platform PTY shell");
        let mut screen = Screen::new(80, 24);
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        let mut sent = false;
        loop {
            let data = session.poll();
            if !data.is_empty() {
                screen.feed(&data);
                let responses = screen.take_pending_responses();
                if !responses.is_empty() {
                    if let Err(e) = session.write(&responses) {
                        eprintln!("PTY response write failed: {e}");
                    }
                }
            }
            if !sent {
                match session.write(b"echo FORGE_OK\r") {
                    Ok(()) => {}
                    Err(e) => eprintln!("PTY write failed: {e}"),
                }
                sent = true;
            }
            if session.exited {
                panic!("PTY child exited before producing output");
            }
            std::thread::sleep(Duration::from_millis(50));
            let joined: String = screen.cells.iter().flatten().map(|cell| cell.ch).collect();
            if joined.contains("FORGE_OK") {
                break;
            }
            if std::time::Instant::now() > deadline {
                panic!(
                    "FORGE_OK not produced by PTY shell within timeout; screen: {:?}",
                    joined
                );
            }
        }
        session.close();
        assert!(
            screen.cursor.1 > 0 || screen.cursor.0 > 0,
            "cursor stuck at (0, 0): {:?}",
            screen.cursor
        );
    }

    #[test]
    fn ctrl_byte_maps_control_characters() {
        assert_eq!(TermApp::ctrl_byte(egui::Key::A), Some(0x01));
        assert_eq!(TermApp::ctrl_byte(egui::Key::Z), Some(0x1a));
        assert_eq!(TermApp::ctrl_byte(egui::Key::Backslash), None);
        assert_eq!(TermApp::ctrl_byte(egui::Key::Enter), None);
    }

    #[test]
    fn key_char_covers_printable_keys() {
        assert_eq!(key_char(egui::Key::A, false), Some('a'));
        assert_eq!(key_char(egui::Key::A, true), Some('A'));
        assert_eq!(key_char(egui::Key::Space, false), Some(' '));
        assert_eq!(key_char(egui::Key::Slash, false), Some('/'));
        assert_eq!(key_char(egui::Key::Slash, true), Some('?'));
        assert_eq!(key_char(egui::Key::Num0, false), Some('0'));
        assert_eq!(key_char(egui::Key::Backtick, false), Some('`'));
        assert_eq!(key_char(egui::Key::Backtick, true), Some('~'));
        assert_eq!(key_char(egui::Key::Enter, false), None);
    }

    #[test]
    fn special_keys_map_to_terminal_sequences() {
        macro_rules! assert_special {
            ($key:expr, $bytes:literal) => {
                assert_eq!(special_key_bytes($key), Some(&$bytes[..]));
            };
        }
        assert_special!(egui::Key::Enter, b"\r");
        assert_special!(egui::Key::Backspace, b"\x7f");
        assert_special!(egui::Key::Tab, b"\t");
        assert_special!(egui::Key::Escape, b"\x1b");
        assert_special!(egui::Key::ArrowUp, b"\x1b[A");
        assert_special!(egui::Key::ArrowDown, b"\x1b[B");
        assert_special!(egui::Key::ArrowRight, b"\x1b[C");
        assert_special!(egui::Key::ArrowLeft, b"\x1b[D");
        assert_special!(egui::Key::Home, b"\x1b[H");
        assert_special!(egui::Key::End, b"\x1b[F");
        assert_special!(egui::Key::Delete, b"\x1b[3~");
        assert_special!(egui::Key::Insert, b"\x1b[2~");
        assert_eq!(special_key_bytes(egui::Key::A), None);
    }

    /// Live PTY test: types `echo "hello` into the shell byte by byte and
    /// asserts the echoed line, cursor position, and cursor-cell agreement.
    /// Live PTY test: types `echo` one byte at a time with 60 ms gaps, draining
    /// output and answering queries after every key, and asserts that the echoed
    /// line contains all four letters and that the cursor sits strictly after 'o'.
    #[test]
    fn forge_echo_one_key_at_a_time_shows_all_four_letters() {
        let ctx = egui::Context::default();
        let shell = "powershell.exe";
        let cwd = PathBuf::from(r"C:\Projects\rust-win-os\apps");
        let mut session =
            PtySession::spawn(shell, &cwd, 37, 24, ctx.clone()).expect("spawn powershell.exe");
        let mut screen = Screen::new(37, 24);
        let deadline = std::time::Instant::now() + Duration::from_secs(15);

        let drain = |screen: &mut Screen, session: &mut PtySession| -> Vec<Vec<u8>> {
            let mut chunks: Vec<Vec<u8>> = Vec::new();
            let mut idle = 0u32;
            while idle < 30 {
                let data = session.poll();
                if !data.is_empty() {
                    chunks.push(data.clone());
                    screen.feed(&data);
                    let responses = screen.take_pending_responses();
                    if !responses.is_empty() {
                        let _ = session.write(&responses);
                    }
                    idle = 0;
                } else {
                    idle += 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            chunks
        };

        // Wait for the shell prompt before typing.
        while std::time::Instant::now() < deadline {
            let chunks = drain(&mut screen, &mut session);
            if !chunks.is_empty() {
                let joined: String = screen
                    .cells
                    .iter()
                    .flat_map(|row| row.iter().map(|cell| cell.ch))
                    .collect();
                if joined.contains('>') {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let mut key_chunks: Vec<Vec<u8>> = Vec::new();
        for byte in b"echo" {
            session.write(&[*byte]).expect("write key to PTY");
            std::thread::sleep(Duration::from_millis(60));
            let chunks = drain(&mut screen, &mut session);
            key_chunks.extend(chunks.clone());

            let (drow, dcol) = screen.display_cursor();
            let (arow, acol) = screen.cursor;
            let row_text: String = screen.cells[drow].iter().map(|cell| cell.ch).collect();
            let cell = screen.cells[drow][acol.min(screen.cols - 1)];
            eprintln!(
                "KEY {:?} raw={:?} display_cursor=({:?}) actual_cursor=({:?}) row={:?} cell={:?}",
                *byte as char,
                chunks,
                (drow, dcol),
                (arow, acol),
                row_text,
                cell
            );
        }

        let command_row = screen
            .cells
            .iter()
            .position(|row| {
                let text: String = row.iter().map(|cell| cell.ch).collect();
                text.contains("echo")
            })
            .expect("echo command row should exist on screen");
        let text: String = screen.cells[command_row]
            .iter()
            .map(|cell| cell.ch)
            .collect();
        let echo_start = text.find("echo").expect("echo substring");
        let (drow, dcol) = screen.display_cursor();
        let (arow, acol) = screen.cursor;
        eprintln!(
            "AFTER_ECHO row={command_row} text={text:?} display_cursor=({drow},{dcol}) actual_cursor=({arow},{acol}) echo_start={echo_start}",
        );

        assert!(
            text[echo_start..].starts_with("echo"),
            "visible line must contain all four letters 'echo', got: {text:?}"
        );
        assert_eq!(
            drow, command_row,
            "display cursor row must match the command line: display_cursor=({drow},{dcol}), row={command_row}",
        );
        assert_eq!(
            acol, echo_start + 3,
            "the final 'o' must occupy the last column when the width is tight: actual_cursor=({arow},{acol}), echo_start={echo_start}",
        );
        assert_eq!(
            screen.cells[command_row][echo_start + 3].ch,
            'o',
            "cell at the final 'o' must be 'o': row={text:?}"
        );
        assert_eq!(
            screen.cells[command_row][echo_start + 2].ch,
            'h',
            "cell before the final 'o' must be 'h': row={text:?}"
        );
        assert!(
            dcol > echo_start + 3,
            "display cursor.col must sit strictly after 'o' (col {}): display_cursor=({drow},{dcol})",
            echo_start + 3
        );
        assert_eq!(
            dcol, screen.cols,
            "when the last column is full, the display cursor must be one past it: cols={}",
            screen.cols
        );
        eprintln!(
            "TRACE raw_per_key={key_chunks:?} display_cursor=({drow},{dcol}) actual_cursor=({arow},{acol}) final_row={text:?}",
        );

        session.close();
    }

    #[test]
    fn forge_app_input_echo_one_key_at_a_time() {
        let ctx = egui::Context::default();
        let cwd = PathBuf::from(r"C:\Projects\rust-win-os\apps");
        let mut app = TermApp {
            ctx: ctx.clone(),
            tabs: Vec::new(),
            active: 0,
            scroll: 0,
            selection: None,
            drag_anchor: None,
            font_size: DEFAULT_FONT,
            status: None,
            focus_canvas: true,
            flush_frames: 0,
        };
        app.spawn_tab("powershell.exe", cwd, 37, 24)
            .expect("spawn powershell.exe");
        wait_for_prompt(&mut app);

        for byte in b"echo" {
            let ch = *byte as char;
            feed_key(&mut app, &ctx, ch);
            std::thread::sleep(Duration::from_millis(60));
            pump_term(&mut app);
            let screen = &app.tabs.last().unwrap().screen;
            let (drow, dcol) = screen.display_cursor();
            let (arow, acol) = screen.cursor;
            let row_text: String = screen.cells[drow].iter().map(|cell| cell.ch).collect();
            eprintln!(
                "APP_KEY {:?} display_cursor=({:?}) actual_cursor=({:?}) row={:?}",
                ch,
                (drow, dcol),
                (arow, acol),
                row_text
            );
        }

        let screen = &app.tabs.last().unwrap().screen;
        let (drow, dcol) = screen.display_cursor();
        let (arow, acol) = screen.cursor;
        let (command_row, text) = screen
            .cells
            .iter()
            .enumerate()
            .find_map(|(index, row)| {
                let text: String = row.iter().map(|cell| cell.ch).collect();
                text.contains("echo").then_some((index, text))
            })
            .expect("echo command row should exist on screen");
        let start = text.find("echo").expect("echo substring");
        assert!(
            text[start..].starts_with("echo"),
            "command line must contain all four letters 'echo': {text:?}"
        );
        assert_eq!(
            drow, command_row,
            "display cursor row must match the command line: display_cursor=({drow},{dcol}), row={command_row}",
        );
        assert_eq!(
            acol, start + 3,
            "the final 'o' must occupy the last column when the width is tight: actual_cursor=({arow},{acol}), start={start}",
        );
        assert_eq!(
            screen.cells[command_row][start + 3].ch,
            'o',
            "cell at the final 'o' must be 'o': row={text:?}"
        );
        assert_eq!(
            screen.cells[command_row][start + 2].ch,
            'h',
            "cell before the final 'o' must be 'h': row={text:?}"
        );
        assert!(
            dcol > start + 3,
            "display cursor.col must sit strictly after 'o' (col {}): display_cursor=({drow},{dcol})",
            start + 3
        );
        assert_eq!(
            dcol, screen.cols,
            "when the last column is full, the display cursor must be one past it: cols={}",
            screen.cols
        );
    }

    #[test]
    fn forge_app_input_printable_key_survives_unrelated_text_in_same_frame() {
        let ctx = egui::Context::default();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut app = TermApp {
            ctx: ctx.clone(),
            tabs: Vec::new(),
            active: 0,
            scroll: 0,
            selection: None,
            drag_anchor: None,
            font_size: DEFAULT_FONT,
            status: None,
            focus_canvas: true,
            flush_frames: 0,
        };
        app.spawn_tab("powershell.exe", cwd, 40, 24)
            .expect("spawn powershell.exe");
        wait_for_prompt(&mut app);

        // One frame contains unrelated text and the printable key 'o'. The key
        // must still reach the PTY; the old global has-text shortcut dropped it.
        app.handle_events(
            &ctx,
            vec![
                egui::Event::Text("x".to_string()),
                egui::Event::Key {
                    key: egui::Key::O,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        pump_term(&mut app);
        let line = command_line(&app);
        eprintln!("MIXED_FRAME command_line={line:?}");
        assert!(
            line.contains('o'),
            "printable key must be sent even when the frame has unrelated text: {line:?}"
        );
    }

    #[test]
    fn app_poll_drains_every_queued_chunk_in_one_pass() {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        tx.send(b"ab".to_vec()).expect("queue first chunk");
        tx.send(b"c".to_vec()).expect("queue second chunk");
        tx.send(b"d".to_vec()).expect("queue third chunk");
        drop(tx);

        // PtySession::poll delegates to this exact drain loop, so a single pass
        // must consume all three chunks and concatenate them into "abcd".
        let data = crate::pty::drain_chunks(&rx);
        assert_eq!(data, b"abcd", "one pass must drain every queued chunk");

        // Feeding that single batch must render all four characters in one
        // frame, with the cursor strictly after the final 'd'.
        let mut screen = Screen::new(80, 24);
        screen.feed(&data);
        let row: String = screen.cells[0].iter().map(|cell| cell.ch).collect();
        assert_eq!(
            row.trim_end(),
            "abcd",
            "all four characters must be visible after one feed pass"
        );
        assert_eq!(screen.cursor, (0, 4), "cursor must sit after the final 'd'");
    }

    fn feed_key(app: &mut TermApp, ctx: &egui::Context, ch: char) {
        let key = match ch {
            'e' => egui::Key::E,
            'c' => egui::Key::C,
            'h' => egui::Key::H,
            'o' => egui::Key::O,
            other => panic!("no key mapping for {other:?}"),
        };
        app.handle_events(
            ctx,
            vec![
                egui::Event::Text(ch.to_string()),
                egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
    }

    fn pump_term(app: &mut TermApp) {
        let mut idle = 0u32;
        while idle < 100 {
            let Some(tab) = app.tabs.last_mut() else {
                return;
            };
            let Some(session) = tab.session.as_mut() else {
                return;
            };
            let data = session.poll();
            if !data.is_empty() {
                tab.screen.feed(&data);
                let responses = tab.screen.take_pending_responses();
                if !responses.is_empty() {
                    let _ = session.write(&responses);
                }
                idle = 0;
            } else {
                idle += 1;
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    fn wait_for_prompt(app: &mut TermApp) {
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        loop {
            pump_term(app);
            let text: String = app
                .tabs
                .last()
                .unwrap()
                .screen
                .cells
                .iter()
                .flat_map(|row| row.iter().map(|cell| cell.ch))
                .collect();
            if text.contains('>') {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "powershell prompt did not appear in time"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn command_line(app: &TermApp) -> String {
        let Some(tab) = app.tabs.last() else {
            return String::new();
        };
        for row in tab.screen.cells.iter().rev() {
            let text: String = row.iter().map(|cell| cell.ch).collect();
            if let Some(pos) = text.rfind('>') {
                return text[pos + 1..].to_string();
            }
        }
        String::new()
    }

    #[test]
    fn forge_echo_quoted_hello_and_cursor_position() {
        let ctx = egui::Context::default();
        let shell = default_shell();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut session = PtySession::spawn(&shell, &cwd, 120, 24, ctx.clone())
            .expect("failed to spawn platform PTY shell");
        let mut screen = Screen::new(120, 24);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);

        let drain = |screen: &mut Screen, session: &mut PtySession| {
            let mut idle = 0u32;
            while idle < 40 {
                let data = session.poll();
                if !data.is_empty() {
                    screen.feed(&data);
                    let responses = screen.take_pending_responses();
                    if !responses.is_empty() {
                        let _ = session.write(&responses);
                    }
                    idle = 0;
                } else {
                    idle += 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        };

        // Wait for the initial prompt to appear.
        while std::time::Instant::now() < deadline {
            let data = session.poll();
            if !data.is_empty() {
                screen.feed(&data);
                let _ = session.write(&screen.take_pending_responses());
            }
            if screen.cells.iter().flatten().any(|cell| cell.ch != ' ') {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        // Type `echo "hello` one byte at a time, like a real keyboard stream.
        for byte in b"echo \"hello" {
            let _ = session.write(&[*byte]);
            drain(&mut screen, &mut session);
        }

        // Locate the echoed command line on the screen.
        let mut command_row = None;
        for (ri, row) in screen.cells.iter().enumerate() {
            let text: String = row.iter().map(|cell| cell.ch).collect();
            if text.contains("echo \"hello") {
                command_row = Some((ri, text));
                break;
            }
        }
        let Some((row, text)) = command_row else {
            panic!(
                "command line `echo \"hello` was not echoed by the PTY shell; screen:\n{}",
                screen
                    .cells
                    .iter()
                    .flatten()
                    .map(|cell| cell.ch)
                    .collect::<String>()
            );
        };

        // Exactly one double-quote, placed directly before `hello`: never `""`
        // and never `"eello` (the cursor must not clobber the `h`).
        assert_eq!(
            text.matches('"').count(),
            1,
            "line must contain a single quote: {text:?}"
        );
        assert!(
            !text.contains("\"\""),
            "line must not contain a doubled quote: {text:?}"
        );
        let echo_start = text.find("echo \"hello").expect("echo \"hello substring");
        assert_eq!(&text[echo_start..echo_start + 11], "echo \"hello");

        let cursor = screen.cursor;
        assert_eq!(
            cursor.0, row,
            "cursor row must match the command line row: cursor={:?}, row={row}",
            cursor
        );

        // Cursor sits strictly after 'o' on the trailing empty cell.
        assert_eq!(
            cursor.1,
            echo_start + 11,
            "cursor after typing `echo \"hello` must sit after 'o': cursor={:?}, echo starts at col {echo_start}",
            cursor,
        );
        assert_eq!(
            screen.cells[cursor.0][cursor.1 - 1].ch,
            'o',
            "cell left of cursor must be 'o': cursor={:?}, cell={:?}",
            cursor,
            screen.cells[cursor.0][cursor.1 - 1].ch,
        );
        assert_eq!(
            screen.cells[cursor.0][cursor.1].ch, ' ',
            "cell under cursor must be empty: cursor={:?}, cell={:?}",
            cursor, screen.cells[cursor.0][cursor.1].ch,
        );
        eprintln!(
            "DEBUG cursor after typing: {:?}, cell char={:?}",
            cursor, screen.cells[cursor.0][cursor.1].ch,
        );

        // Move Left twice; cursor lands on the second 'l' of `hello`.
        let _ = session.write(b"\x1b[D\x1b[D");
        drain(&mut screen, &mut session);
        let cursor = screen.cursor;
        assert_eq!(
            cursor.1,
            echo_start + 9,
            "cursor after two Left moves: cursor={:?}, expected col {expected}",
            cursor,
            expected = echo_start + 9,
        );
        assert_eq!(
            screen.cells[cursor.0][cursor.1].ch, 'l',
            "cell under cursor must be 'l': cursor={:?}, cell={:?}",
            cursor, screen.cells[cursor.0][cursor.1].ch,
        );
        eprintln!(
            "DEBUG cursor after left x2: {:?}, cell char={:?}",
            cursor, screen.cells[cursor.0][cursor.1].ch,
        );

        session.close();
    }

    /// Live ConPTY ANSI byte trace: types `echo`, then `echo "hello`, then Left
    /// Arrow twice, printing the raw bytes returned by the PTY, the cursor, the
    /// cursor row and the cursor cell after every byte. This exposes missing,
    /// swapped or doubled characters in the ConPTY ANSI path instead of guessing
    /// at repaint behavior.
    #[test]
    fn forge_conpty_byte_trace_echo_and_quoted_hello() {
        let ctx = egui::Context::default();
        let shell = if cfg!(windows) {
            "powershell.exe"
        } else {
            "sh"
        };
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut session =
            PtySession::spawn(shell, &cwd, 120, 24, ctx.clone()).expect("spawn shell for trace");
        let mut screen = Screen::new(120, 24);
        let deadline = std::time::Instant::now() + Duration::from_secs(15);

        let drain = |screen: &mut Screen, session: &mut PtySession| -> Vec<Vec<u8>> {
            let mut chunks: Vec<Vec<u8>> = Vec::new();
            let mut idle = 0u32;
            while idle < 40 {
                let data = session.poll();
                if !data.is_empty() {
                    chunks.push(data.clone());
                    screen.feed(&data);
                    let responses = screen.take_pending_responses();
                    if !responses.is_empty() {
                        let _ = session.write(&responses);
                    }
                    idle = 0;
                } else {
                    idle += 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            chunks
        };

        // Wait for the shell prompt, answering any DA/DSR queries along the way.
        while std::time::Instant::now() < deadline {
            drain(&mut screen, &mut session);
            if screen.cells.iter().flatten().any(|cell| cell.ch != ' ') {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let trace_byte = |screen: &Screen, label: &str, chunks: &[Vec<u8>], byte: Option<u8>| {
            let (row, col) = screen.cursor;
            let row_text: String = screen.cells[row].iter().map(|cell| cell.ch).collect();
            let cell = screen.cells[row][col.min(screen.cols - 1)];
            eprintln!(
                "TRACE {label} byte={byte:?} raw={chunks:?} cursor=({row},{col}) row={row_text:?} cell={cell:?}"
            );
        };

        let find_row = |screen: &Screen, needle: &str| -> (usize, String) {
            for (ri, row) in screen.cells.iter().enumerate() {
                let text: String = row.iter().map(|cell| cell.ch).collect();
                if text.contains(needle) {
                    return (ri, text);
                }
            }
            panic!("row containing {needle:?} not found on screen");
        };

        // Type `echo` one byte at a time with 60 ms gaps.
        for byte in b"echo" {
            session.write(&[*byte]).expect("write key byte to PTY");
            std::thread::sleep(Duration::from_millis(60));
            let chunks = drain(&mut screen, &mut session);
            trace_byte(
                &screen,
                &format!("echo byte {:#?}", *byte as char),
                &chunks,
                Some(*byte),
            );
        }

        let (echo_row, echo_text) = find_row(&screen, "echo");
        let echo_start = echo_text.find("echo").expect("echo substring");
        assert!(
            echo_text[echo_start..].starts_with("echo"),
            "row must contain all four letters of 'echo': {echo_text:?}"
        );
        assert!(
            screen.cursor.1 > echo_start + 3,
            "cursor.col must sit strictly after 'o': cursor={:?}, echo_start={echo_start}",
            screen.cursor,
        );
        assert_eq!(echo_text.as_bytes()[echo_start + 3], b'o');
        eprintln!(
            "AFTER_ECHO row={echo_row} text={echo_text:?} cursor={:?} echo_start={echo_start}",
            screen.cursor,
        );

        // Type `echo "hello` one byte at a time.
        for byte in b"echo \"hello" {
            session.write(&[*byte]).expect("write key byte to PTY");
            std::thread::sleep(Duration::from_millis(60));
            let chunks = drain(&mut screen, &mut session);
            trace_byte(
                &screen,
                &format!("quote-hello byte {:#?}", *byte as char),
                &chunks,
                Some(*byte),
            );
        }

        let (_qh_row, qh_text) = find_row(&screen, "echo \"hello");
        assert_eq!(
            qh_text.matches('"').count(),
            1,
            "line must contain a single double-quote: {qh_text:?}"
        );
        assert!(
            !qh_text.contains("\"\""),
            "line must not double the quote: {qh_text:?}"
        );
        let qh_start = qh_text
            .find("echo \"hello")
            .expect("echo \"hello substring");
        assert_eq!(&qh_text[qh_start..qh_start + 11], "echo \"hello");
        eprintln!(
            "AFTER_QUOTE_HELLO text={qh_text:?} cursor={:?}",
            screen.cursor,
        );

        // Left Arrow twice.
        session.write(b"\x1b[D\x1b[D").expect("write left arrows");
        std::thread::sleep(Duration::from_millis(60));
        let _ = drain(&mut screen, &mut session);
        let (row, col) = screen.cursor;
        trace_byte(&screen, "after left x2", &[], None);
        assert_eq!(
            screen.cells[row][col].ch, 'l',
            "cell under cursor after two Left moves must be 'l': cursor=({row},{col})"
        );

        session.close();
    }
}
