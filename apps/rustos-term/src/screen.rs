use std::collections::VecDeque;

use egui::Color32;
use vte::{Params, Perform};

use crate::pty::{forge_trace_enabled, forge_trace_ms};
use rustos_theme::{TERMINAL_BG, TEXT};

const MAX_SCROLLBACK: usize = 10_000;

const ANSI: [[u8; 3]; 16] = [
    [0x0D, 0x11, 0x17],
    [0xFF, 0x6B, 0x6B],
    [0x7E, 0xE7, 0x87],
    [0xE3, 0xB3, 0x41],
    [0x79, 0xC0, 0xFF],
    [0xD2, 0xA8, 0xFF],
    [0x56, 0xD4, 0xDD],
    [0xC9, 0xD1, 0xD9],
    [0x8B, 0x94, 0x9E],
    [0xFF, 0x7B, 0x72],
    [0x7E, 0xE7, 0x87],
    [0xFF, 0xD1, 0x66],
    [0x79, 0xC0, 0xFF],
    [0xD2, 0xA8, 0xFF],
    [0x56, 0xD4, 0xDD],
    [0xF0, 0xF6, 0xFC],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Default,
    Named(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub faint: bool,
    pub italic: bool,
    pub underline: bool,
    pub reverse: bool,
    pub strike: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank()
    }
}

impl Cell {
    fn blank() -> Self {
        Self {
            ch: ' ',
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            faint: false,
            italic: false,
            underline: false,
            reverse: false,
            strike: false,
        }
    }

    pub fn fg_color(&self) -> Color32 {
        match self.fg {
            Color::Default => TEXT,
            _ => resolve_color(self.fg),
        }
    }

    pub fn bg_color(&self) -> Color32 {
        match self.bg {
            Color::Default => TERMINAL_BG,
            _ => resolve_color(self.bg),
        }
    }
}

fn resolve_color(color: Color) -> Color32 {
    match color {
        Color::Default => TEXT,
        Color::Named(index) => {
            let index = index.min(15) as usize;
            Color32::from_rgb(ANSI[index][0], ANSI[index][1], ANSI[index][2])
        }
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

pub type Row = Vec<Cell>;

fn blank_row(cols: usize) -> Row {
    vec![Cell::blank(); cols]
}

pub struct Screen {
    pub cells: Vec<Row>,
    pub scrollback: VecDeque<Row>,
    pub cursor: (usize, usize),
    pub save_cursor: (usize, usize),
    pub cols: usize,
    pub rows: usize,
    pub scroll_top: usize,
    pub scroll_bottom: usize,
    pub pending_wrap: bool,
    pub pending_responses: Vec<u8>,
    fg: Color,
    bg: Color,
    bold: bool,
    faint: bool,
    italic: bool,
    underline: bool,
    reverse: bool,
    strike: bool,
    parser: vte::Parser,
}

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            cells: vec![blank_row(cols); rows],
            scrollback: VecDeque::new(),
            cursor: (0, 0),
            save_cursor: (0, 0),
            cols,
            rows,
            scroll_top: 0,
            scroll_bottom: rows - 1,
            pending_wrap: false,
            pending_responses: Vec::new(),
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            faint: false,
            italic: false,
            underline: false,
            reverse: false,
            strike: false,
            parser: vte::Parser::new(),
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }
        let old = std::mem::take(&mut self.cells);
        let mut next = vec![blank_row(cols); rows];
        for (y, row) in old.iter().take(rows).enumerate() {
            for (x, cell) in row.iter().take(cols).enumerate() {
                next[y][x] = *cell;
            }
        }
        self.cells = next;
        self.cols = cols;
        self.rows = rows;
        self.cursor.0 = self.cursor.0.min(rows - 1);
        self.cursor.1 = self.cursor.1.min(cols - 1);
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.pending_wrap = false;
    }

    pub fn clear(&mut self) {
        for row in &mut self.cells {
            for cell in row {
                *cell = Cell::blank();
            }
        }
        self.cursor = (0, 0);
        self.pending_wrap = false;
    }

    pub fn clear_scrollback(&mut self) {
        self.scrollback.clear();
    }

    /// Drain terminal query responses accumulated during `feed` and return them
    /// for immediate write-back to the PTY master.
    pub fn take_pending_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending_responses)
    }

    /// Cursor position for display and assertions.
    ///
    /// When the final column is filled and a wrap is pending, the live cursor is
    /// still on that last cell (so the next write wraps correctly). Report one
    /// past the last column here instead, so the just-typed glyph is never
    /// hidden underneath a block cursor and callers can assert it sits after
    /// the character.
    pub fn display_cursor(&self) -> (usize, usize) {
        if self.pending_wrap && self.cursor.1 + 1 >= self.cols {
            (self.cursor.0, self.cols)
        } else {
            self.cursor
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        if forge_trace_enabled() {
            let prev_cursor = self.cursor;
            let prev_row = self.cursor_row_text();
            self.parse_bytes(bytes);
            if self.cursor != prev_cursor || self.cursor_row_text() != prev_row {
                self.trace_draw();
            }
        } else {
            self.parse_bytes(bytes);
        }
    }

    /// Cursor row text, for trace diagnostics.
    fn cursor_row_text(&self) -> String {
        self.cells
            .get(self.cursor.0)
            .map(|row| row.iter().map(|cell| cell.ch).collect())
            .unwrap_or_default()
    }

    /// Log the current cursor/cell/row state whenever a feed changed it.
    fn trace_draw(&self) {
        let (row, col) = self.cursor;
        let cell = self
            .cells
            .get(row)
            .and_then(|line| line.get(col))
            .copied()
            .unwrap_or_default();
        let row_text = self.cursor_row_text();
        eprintln!(
            "[FORGE +{}ms] draw cursor=({},{}) cell={:?} row={:?}",
            forge_trace_ms(),
            row,
            col,
            cell,
            row_text
        );
    }

    /// Feed raw bytes straight into the vte parser with no buffering (no
    /// trailing byte is held back for the next call).
    fn parse_bytes(&mut self, bytes: &[u8]) {
        let mut parser = std::mem::replace(&mut self.parser, vte::Parser::new());
        for byte in bytes {
            parser.advance(self, *byte);
        }
        self.parser = parser;
    }

    fn line_feed(&mut self) {
        if self.cursor.0 >= self.scroll_bottom {
            self.scroll_up(1);
        } else {
            self.cursor.0 += 1;
        }
    }

    fn scroll_up(&mut self, count: usize) {
        let count = count.min(self.scroll_bottom - self.scroll_top + 1);
        for _ in 0..count {
            if self.scroll_top == 0 {
                let row = self.cells.remove(0);
                self.scrollback.push_back(row);
                while self.scrollback.len() > MAX_SCROLLBACK {
                    self.scrollback.pop_front();
                }
                self.cells.push(blank_row(self.cols));
            } else {
                for y in self.scroll_top..self.cells.len().saturating_sub(1) {
                    self.cells[y] = self.cells[y + 1].clone();
                }
                if let Some(last) = self.cells.last_mut() {
                    *last = blank_row(self.cols);
                }
            }
        }
    }

    fn scroll_down(&mut self, count: usize) {
        let count = count.min(self.scroll_bottom - self.scroll_top + 1);
        for _ in 0..count {
            if self.scroll_bottom == self.cells.len() - 1 {
                self.cells.remove(self.cells.len() - 1);
                self.cells.insert(0, blank_row(self.cols));
            } else {
                for y in (self.scroll_top + 1..=self.cells.len().saturating_sub(1)).rev() {
                    self.cells[y] = self.cells[y - 1].clone();
                }
                if let Some(first) = self.cells.get_mut(self.scroll_top) {
                    *first = blank_row(self.cols);
                }
            }
        }
    }

    fn erase_display(&mut self, mode: u16) {
        match mode {
            0 => {
                for x in self.cursor.1..self.cols {
                    self.cells[self.cursor.0][x] = Cell::blank();
                }
                let mut y = self.cursor.0 + 1;
                while y <= self.scroll_bottom {
                    for cell in &mut self.cells[y] {
                        *cell = Cell::blank();
                    }
                    y += 1;
                }
            }
            1 => {
                let mut y = self.scroll_top;
                while y < self.cursor.0 {
                    for cell in &mut self.cells[y] {
                        *cell = Cell::blank();
                    }
                    y += 1;
                }
                for x in 0..=self.cursor.1 {
                    self.cells[self.cursor.0][x] = Cell::blank();
                }
            }
            2 | 3 => {
                for row in &mut self.cells {
                    for cell in row {
                        *cell = Cell::blank();
                    }
                }
                if mode == 3 {
                    self.scrollback.clear();
                }
                self.cursor = (0, 0);
                self.pending_wrap = false;
            }
            _ => {}
        }
    }

    fn erase_line(&mut self, mode: u16) {
        let row = &mut self.cells[self.cursor.0];
        match mode {
            0 => {
                for cell in &mut row[self.cursor.1..] {
                    *cell = Cell::blank();
                }
            }
            1 => {
                for cell in &mut row[..=self.cursor.1] {
                    *cell = Cell::blank();
                }
            }
            _ => {
                for cell in row {
                    *cell = Cell::blank();
                }
            }
        }
    }

    fn insert_chars(&mut self, count: usize) {
        let row = &mut self.cells[self.cursor.0];
        for _ in 0..count {
            if self.cursor.1 >= self.cols {
                break;
            }
            row.insert(self.cursor.1, Cell::blank());
            row.pop();
        }
    }

    fn delete_chars(&mut self, count: usize) {
        let row = &mut self.cells[self.cursor.0];
        for _ in 0..count {
            if self.cursor.1 >= self.cols {
                break;
            }
            if self.cursor.1 < row.len() {
                row.remove(self.cursor.1);
            }
            row.push(Cell::blank());
        }
    }

    fn erase_chars(&mut self, count: usize) {
        let row = &mut self.cells[self.cursor.0];
        let end = (self.cursor.1 + count).min(self.cols).min(row.len());
        for x in self.cursor.1..end {
            row[x] = Cell::blank();
        }
    }

    fn insert_lines(&mut self, count: usize) {
        let count = count.min(self.scroll_bottom - self.scroll_top + 1);
        for _ in 0..count {
            self.cells.insert(self.scroll_top + 1, blank_row(self.cols));
            self.cells.pop();
        }
    }

    fn delete_lines(&mut self, count: usize) {
        let count = count.min(self.scroll_bottom - self.scroll_top + 1);
        for _ in 0..count {
            if self.scroll_top < self.cells.len() {
                self.cells.remove(self.scroll_top);
                self.cells.push(blank_row(self.cols));
            }
        }
    }

    fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        let top = top.min(self.rows.saturating_sub(1));
        let bottom = bottom.min(self.rows.saturating_sub(1)).max(top);
        self.scroll_top = top;
        self.scroll_bottom = bottom;
    }

    fn arg(params: &Params, index: usize, default: u16) -> u16 {
        params
            .iter()
            .filter_map(|sub| sub.first().copied())
            .nth(index)
            .filter(|value| *value != 0)
            .unwrap_or(default)
    }

    fn args(params: &Params) -> Vec<u16> {
        params
            .iter()
            .map(|sub| sub.first().copied().unwrap_or(0))
            .collect()
    }

    fn sgr(&mut self, params: &Params) {
        let args = Self::args(params);
        let mut i = 0usize;
        while i < args.len() {
            match args[i] {
                0 => {
                    self.fg = Color::Default;
                    self.bg = Color::Default;
                    self.bold = false;
                    self.faint = false;
                    self.italic = false;
                    self.underline = false;
                    self.reverse = false;
                    self.strike = false;
                }
                1 => self.bold = true,
                2 => self.faint = true,
                3 => self.italic = true,
                4 => self.underline = true,
                5 => {}
                7 => self.reverse = true,
                9 => self.strike = true,
                22 => {
                    self.bold = false;
                    self.faint = false;
                }
                23 => self.italic = false,
                24 => self.underline = false,
                27 => self.reverse = false,
                29 => self.strike = false,
                30..=37 => self.fg = Color::Named((args[i] - 30) as u8),
                39 => self.fg = Color::Default,
                40..=47 => self.bg = Color::Named((args[i] - 40) as u8),
                49 => self.bg = Color::Default,
                90..=97 => self.fg = Color::Named((args[i] - 90 + 8) as u8),
                100..=107 => self.bg = Color::Named((args[i] - 100 + 8) as u8),
                38 | 48 => {
                    let is_bg = args[i] == 48;
                    if i + 1 < args.len() {
                        match args[i + 1] {
                            5 => {
                                let color = args.get(i + 2).copied().unwrap_or(0);
                                if is_bg {
                                    self.bg = Color::Named(color.min(255) as u8);
                                } else {
                                    self.fg = Color::Named(color.min(255) as u8);
                                }
                                i += 2;
                            }
                            2 => {
                                let r = args.get(i + 2).copied().unwrap_or(0);
                                let g = args.get(i + 3).copied().unwrap_or(0);
                                let b = args.get(i + 4).copied().unwrap_or(0);
                                if is_bg {
                                    self.bg = Color::Rgb(r as u8, g as u8, b as u8);
                                } else {
                                    self.fg = Color::Rgb(r as u8, g as u8, b as u8);
                                }
                                i += 4;
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn csi(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        match action {
            'A' => {
                let n = Self::arg(params, 0, 1) as usize;
                self.cursor.0 = self.cursor.0.saturating_sub(n);
            }
            'B' => {
                let n = Self::arg(params, 0, 1) as usize;
                self.cursor.0 = (self.cursor.0 + n).min(self.scroll_bottom);
            }
            'C' => {
                let n = Self::arg(params, 0, 1) as usize;
                self.cursor.1 = (self.cursor.1 + n).min(self.cols - 1);
            }
            'D' => {
                let n = Self::arg(params, 0, 1) as usize;
                self.cursor.1 = self.cursor.1.saturating_sub(n);
            }
            'E' => {
                let n = Self::arg(params, 0, 1) as usize;
                self.cursor.0 = (self.cursor.0 + n).min(self.scroll_bottom);
                self.cursor.1 = 0;
            }
            'F' => {
                let n = Self::arg(params, 0, 1) as usize;
                self.cursor.0 = self.cursor.0.saturating_sub(n).max(self.scroll_top);
                self.cursor.1 = 0;
            }
            'G' => {
                let n = (Self::arg(params, 0, 1) as usize).max(1) - 1;
                self.cursor.1 = n.min(self.cols - 1);
            }
            'H' | 'f' => {
                let row = (Self::arg(params, 0, 1) as usize).max(1) - 1;
                let col = (Self::arg(params, 1, 1) as usize).max(1) - 1;
                self.cursor.0 = row.min(self.scroll_bottom);
                self.cursor.1 = col.min(self.cols - 1);
            }
            'd' => {
                let row = (Self::arg(params, 0, 1) as usize).max(1) - 1;
                self.cursor.0 = row.min(self.scroll_bottom);
            }
            'J' => self.erase_display(Self::arg(params, 0, 0)),
            'K' => self.erase_line(Self::arg(params, 0, 0)),
            'L' => self.insert_lines(Self::arg(params, 0, 1) as usize),
            'M' => self.delete_lines(Self::arg(params, 0, 1) as usize),
            'P' => self.delete_chars(Self::arg(params, 0, 1) as usize),
            '@' => self.insert_chars(Self::arg(params, 0, 1) as usize),
            'X' => self.erase_chars(Self::arg(params, 0, 1) as usize),
            'S' => self.scroll_up(Self::arg(params, 0, 1) as usize),
            'T' => self.scroll_down(Self::arg(params, 0, 1) as usize),
            'm' => self.sgr(params),
            's' => self.save_cursor = self.cursor,
            'u' => self.cursor = self.save_cursor,
            'r' => {
                let top = (Self::arg(params, 0, 1) as usize).max(1) - 1;
                let bottom = (Self::arg(params, 1, self.rows as u16) as usize).max(1) - 1;
                self.set_scroll_region(top, bottom);
            }
            'h' | 'l' => {}
            'n' => {
                let param = Self::arg(params, 0, 0);
                if intermediates == [b'?'] && param == 6 {
                    let resp = format!("\x1b[?{};{}R", self.cursor.0 + 1, self.cursor.1 + 1);
                    if forge_trace_enabled() {
                        eprintln!("[FORGE +{}ms] resp={:?}", forge_trace_ms(), resp.as_bytes());
                    }
                    self.pending_responses.extend_from_slice(resp.as_bytes());
                } else if param == 6 {
                    let resp = format!("\x1b[{};{}R", self.cursor.0 + 1, self.cursor.1 + 1);
                    if forge_trace_enabled() {
                        eprintln!("[FORGE +{}ms] resp={:?}", forge_trace_ms(), resp.as_bytes());
                    }
                    self.pending_responses.extend_from_slice(resp.as_bytes());
                } else if param == 5 {
                    let resp = b"\x1b[0n";
                    if forge_trace_enabled() {
                        eprintln!("[FORGE +{}ms] resp={:?}", forge_trace_ms(), resp);
                    }
                    self.pending_responses.extend_from_slice(resp);
                }
            }
            'c' => {
                let resp: &[u8] = if intermediates == [b'>'] {
                    b"\x1b[>0;10;1c"
                } else {
                    b"\x1b[?1;2c"
                };
                if forge_trace_enabled() {
                    eprintln!("[FORGE +{}ms] resp={:?}", forge_trace_ms(), resp);
                }
                self.pending_responses.extend_from_slice(resp);
            }
            't' | 'q' => {}
            _ => {}
        }
    }

    fn put_char(&mut self, c: char) {
        if self.pending_wrap {
            self.cursor.1 = 0;
            self.line_feed();
            self.pending_wrap = false;
        }
        if self.cursor.1 >= self.cols {
            self.cursor.1 = 0;
            self.line_feed();
        }
        if self.cursor.0 < self.rows {
            self.cells[self.cursor.0][self.cursor.1] = Cell {
                ch: c,
                fg: self.fg,
                bg: self.bg,
                bold: self.bold,
                faint: self.faint,
                italic: self.italic,
                underline: self.underline,
                reverse: self.reverse,
                strike: self.strike,
            };
        }
        self.cursor.1 += 1;
        if self.cursor.1 >= self.cols {
            self.cursor.1 = self.cols - 1;
            self.pending_wrap = true;
        }
    }

    fn control(&mut self, byte: u8) {
        match byte {
            0x0d => self.cursor.1 = 0,
            0x0a | 0x0b | 0x0c => self.line_feed(),
            0x08 => self.cursor.1 = self.cursor.1.saturating_sub(1),
            0x09 => {
                self.cursor.1 = ((self.cursor.1 / 8) + 1) * 8;
                if self.cursor.1 >= self.cols {
                    self.cursor.1 = self.cols - 1;
                    self.pending_wrap = true;
                }
            }
            _ => {}
        }
    }
}

impl Perform for Screen {
    fn print(&mut self, c: char) {
        self.put_char(c);
    }

    fn execute(&mut self, byte: u8) {
        self.control(byte);
    }

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: char) {}

    fn put(&mut self, _byte: u8) {}

    fn unhook(&mut self) {}

    fn osc_dispatch(&mut self, _params: &[&[u8]], _bell_terminated: bool) {}

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        self.csi(params, intermediates, ignore, action);
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, _byte: u8) {}
}

impl Default for Screen {
    fn default() -> Self {
        Self::new(80, 24)
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, Color, Screen};
    use rustos_theme::{TERMINAL_BG, TEXT};

    #[test]
    fn cell_defaults_are_text_on_terminal_background() {
        let cell = Cell::default();
        assert_eq!(cell.ch, ' ');
        assert_eq!(cell.fg, Color::Default);
        assert_eq!(cell.bg, Color::Default);
        assert!(!cell.bold);
        assert!(!cell.faint);
        assert!(!cell.italic);
        assert!(!cell.underline);
        assert!(!cell.reverse);
        assert!(!cell.strike);
        assert_eq!(cell.fg_color(), TEXT);
        assert_eq!(cell.bg_color(), TERMINAL_BG);
    }

    #[test]
    fn reverse_sgr_swaps_effective_colors() {
        let mut screen = Screen::new(80, 24);
        screen.feed(b"\x1b[31;44;7mX\x1b[0m");
        let cell = screen.cells[0][0];
        assert_eq!(cell.ch, 'X');
        assert!(cell.reverse);
        assert_eq!(cell.fg, Color::Named(1));
        assert_eq!(cell.bg, Color::Named(4));
        assert_eq!(cell.fg_color(), super::resolve_color(Color::Named(1)));
        assert_eq!(cell.bg_color(), super::resolve_color(Color::Named(4)));
        assert_ne!(cell.fg_color(), cell.bg_color());
    }

    #[test]
    fn cursor_advances_past_last_character() {
        let mut screen = Screen::new(80, 24);
        for c in "hello".chars() {
            screen.put_char(c);
        }
        assert_eq!(
            screen.cursor,
            (0, 5),
            "cursor.col should be after 'o', not on it"
        );
        assert_eq!(screen.cells[0][4].ch, 'o');
        assert_eq!(screen.cells[0][5].ch, ' ');
    }

    #[test]
    fn cursor_advances_past_narrow_characters() {
        let mut screen = Screen::new(80, 24);
        for c in "hi".chars() {
            screen.put_char(c);
        }
        assert_eq!(
            screen.cursor,
            (0, 2),
            "cursor.col should be after 'i', not on it"
        );
        assert_eq!(screen.cells[0][1].ch, 'i');
        assert_eq!(screen.cells[0][2].ch, ' ');
    }

    #[test]
    fn cursor_sits_strictly_after_each_typed_character() {
        let mut screen = Screen::new(120, 24);
        let prompt: &[u8] = b"PS C:\\Projects\\rust-win-os\\apps> ";

        screen.feed(prompt);
        assert_eq!(
            screen.cursor,
            (0, prompt.len()),
            "cursor after prompt should be at col {} (empty cell after prompt), not on last char",
            prompt.len()
        );
        assert_eq!(screen.cells[0][screen.cursor.1].ch, ' ');

        let mut typed = String::new();
        for c in b"abcd" {
            typed.push(*c as char);
            screen.feed(&[*c]);
            let expected_col = prompt.len() + typed.len();
            assert_eq!(
                screen.cursor,
                (0, expected_col),
                "cursor after typing '{}' must sit at col {} (empty cell AFTER the char, not ON it): cursor={:?}",
                *c as char,
                expected_col,
                screen.cursor
            );
            assert_eq!(
                screen.cells[0][screen.cursor.1].ch, ' ',
                "cell under cursor must be empty space: cursor={:?}",
                screen.cursor
            );
            assert_eq!(
                screen.cells[0][screen.cursor.1 - 1].ch,
                *c as char,
                "cell left of cursor must be the just-typed character: cursor={:?}",
                screen.cursor
            );
        }
    }

    #[test]
    fn cursor_sits_after_typed_character_with_psreadline_redraw() {
        let mut screen = Screen::new(120, 24);
        let prompt: &[u8] = b"PS C:\\Projects\\rust-win-os\\apps> ";

        screen.feed(prompt);
        assert_eq!(screen.cursor, (0, prompt.len()));

        for (i, c) in b"abcd".iter().enumerate() {
            screen.feed(b"\x1b[?25l");
            screen.feed(b"\x1b[93m");
            screen.feed(&[*c]);
            screen.feed(b"\x1b[?25h");

            let expected_col = prompt.len() + i + 1;
            assert_eq!(
                screen.cursor,
                (0, expected_col),
                "cursor after PSReadLine redraw of '{}' must sit at col {} (empty cell AFTER the char): cursor={:?}",
                *c as char,
                expected_col,
                screen.cursor
            );
            assert_eq!(
                screen.cells[0][screen.cursor.1].ch, ' ',
                "cell under cursor must be empty space: cursor={:?}",
                screen.cursor
            );
            assert_eq!(
                screen.cells[0][screen.cursor.1 - 1].ch,
                *c as char,
                "cell left of cursor must be the just-typed character: cursor={:?}",
                screen.cursor
            );
        }
    }

    #[test]
    fn cursor_col_equals_prompt_len_plus_typed_len() {
        let mut screen = Screen::new(120, 24);
        let prompt: &[u8] = b"PS > ";
        let typed: &[u8] = b"abcd";

        screen.feed(prompt);
        assert_eq!(screen.cursor, (0, prompt.len()));

        for (i, c) in typed.iter().enumerate() {
            screen.feed(&[*c]);
            let expected_col = prompt.len() + i + 1;
            assert_eq!(
                screen.cursor.1, expected_col,
                "draw_cursor column must be prompt_len + typed_len = {}, got {} after typing '{}'",
                expected_col, screen.cursor.1, *c as char
            );
        }
    }
}
