use std::ops::Range;
use std::path::Path;

use egui::text::{LayoutJob, LayoutSection};
use egui::{FontFamily, FontId, TextFormat, Vec2};
use rustos_theme::{
    SYNTAX_COMMENT, SYNTAX_FUNCTION, SYNTAX_KEYWORD, SYNTAX_LIFETIME, SYNTAX_MACRO, SYNTAX_NUMBER,
    SYNTAX_STRING, SYNTAX_TYPE, TEXT,
};

pub const TAB_SPACES: usize = 4;
pub const LINE_HEIGHT_FACTOR: f32 = 1.25;

// ---------------------------------------------------------------------------
// Language detection and syntax tokens
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    Toml,
    Json,
    Shell,
    C,
    Cpp,
    Markdown,
    Plain,
}

impl Language {
    pub fn of_extension(ext: Option<&str>) -> Self {
        match ext {
            Some("rs") => Language::Rust,
            Some("toml") => Language::Toml,
            Some("json") => Language::Json,
            Some("sh") | Some("bash") | Some("zsh") => Language::Shell,
            Some("c") => Language::C,
            Some("h") => Language::C,
            Some("cc") | Some("cpp") | Some("cxx") | Some("hpp") | Some("hxx") => Language::Cpp,
            Some("md") | Some("markdown") => Language::Markdown,
            _ => Language::Plain,
        }
    }

    pub fn of_path(path: &Path) -> Self {
        Self::of_extension(path.extension().and_then(|e| e.to_str()))
    }

    pub fn label(self) -> &'static str {
        match self {
            Language::Rust => "Rust",
            Language::Toml => "TOML",
            Language::Json => "JSON",
            Language::Shell => "Shell",
            Language::C => "C",
            Language::Cpp => "C++",
            Language::Markdown => "Markdown",
            Language::Plain => "Text",
        }
    }
}

// Span: byte range within a line + styling.
pub struct Span {
    pub range: Range<usize>,
    pub color: egui::Color32,
    pub italic: bool,
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_ident_cont(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn scan_ident(line: &str, i: usize) -> (usize, usize) {
    let chars: Vec<char> = line.chars().collect();
    let mut end = i;
    while end < chars.len() && is_ident_cont(chars[end]) {
        end += 1;
    }
    (i, end)
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "mod", "move", "mut", "pub", "ref", "return", "self",
    "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn",
];
const RUST_TYPES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32",
    "f64", "bool", "char", "str", "String", "Vec", "Option", "Result", "Box",
];
const SHELL_KEYWORDS: &[&str] = &[
    "if", "then", "else", "fi", "do", "done", "case", "esac", "while", "until", "for", "function",
    "select", "in",
];
const C_KEYWORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "char",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
    "_Bool",
    "_Complex",
    "_Imaginary",
];
const CPP_KEYWORDS: &[&str] = &[
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "asm",
    "atomic_cancel",
    "atomic_commit",
    "atomic_noexcept",
    "auto",
    "bitand",
    "bitor",
    "bool",
    "break",
    "case",
    "catch",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "class",
    "compl",
    "concept",
    "const",
    "const_cast",
    "constexpr",
    "constinit",
    "continue",
    "co_await",
    "co_return",
    "co_yield",
    "decltype",
    "default",
    "delete",
    "do",
    "double",
    "dynamic_cast",
    "else",
    "enum",
    "explicit",
    "export",
    "extern",
    "false",
    "float",
    "for",
    "friend",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "nullptr",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "register",
    "reinterpret_cast",
    "requires",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "static_assert",
    "static_cast",
    "struct",
    "switch",
    "template",
    "this",
    "thread_local",
    "throw",
    "true",
    "try",
    "typedef",
    "typeid",
    "typename",
    "union",
    "unsigned",
    "using",
    "virtual",
    "void",
    "volatile",
    "wchar_t",
    "while",
    "xor",
    "xor_eq",
];

fn highlight_rust(line: &str, spans: &mut Vec<Span>) {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        // line comment
        if c == '/' && i + 1 < n && chars[i + 1] == '/' {
            spans.push(Span {
                range: i..n,
                color: SYNTAX_COMMENT,
                italic: false,
            });
            return;
        }
        // block comment
        if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            let mut j = i + 2;
            while j + 1 < n && !(chars[j] == '*' && chars[j + 1] == '/') {
                j += 1;
            }
            let end = if j + 1 < n { j + 2 } else { n };
            spans.push(Span {
                range: i..end,
                color: SYNTAX_COMMENT,
                italic: false,
            });
            i = end;
            continue;
        }
        // raw string r#"..."# / r"..."
        if c == 'r' && i + 1 < n && chars[i + 1] == '"' {
            let mut j = i + 2;
            while j < n && chars[j] != '"' {
                j += 1;
            }
            if j < n {
                j += 1;
                while j < n && chars[j] != '"' {
                    j += 1;
                }
                if j < n {
                    j += 1;
                }
            }
            spans.push(Span {
                range: i..j.min(n),
                color: SYNTAX_STRING,
                italic: false,
            });
            i = j.min(n);
            continue;
        }
        // byte string / char literal
        if c == 'b' && i + 1 < n && chars[i + 1] == '"' {
            let mut j = i + 2;
            while j < n && chars[j] != '"' {
                if chars[j] == '\\' {
                    j += 1;
                }
                j += 1;
            }
            j = (j + 1).min(n);
            spans.push(Span {
                range: i..j,
                color: SYNTAX_STRING,
                italic: false,
            });
            i = j;
            continue;
        }
        if c == '"' {
            let mut j = i + 1;
            while j < n {
                if chars[j] == '\\' {
                    j += 2;
                    continue;
                }
                if chars[j] == '"' {
                    j += 1;
                    break;
                }
                j += 1;
            }
            spans.push(Span {
                range: i..j,
                color: SYNTAX_STRING,
                italic: false,
            });
            i = j;
            continue;
        }
        if c == '\'' {
            let mut j = i + 1;
            while j < n && chars[j] != '\'' {
                if chars[j] == '\\' {
                    j += 1;
                }
                j += 1;
            }
            j = (j + 1).min(n);
            spans.push(Span {
                range: i..j,
                color: SYNTAX_STRING,
                italic: false,
            });
            i = j;
            continue;
        }
        // lifetime 'ident
        if c == '\'' && i + 1 < n && is_ident_start(chars[i + 1]) {
            let (_, end) = scan_ident(line, i + 1);
            spans.push(Span {
                range: i..end,
                color: SYNTAX_LIFETIME,
                italic: true,
            });
            i = end;
            continue;
        }
        // macro call identifier!
        if is_ident_start(c) {
            let (start, end) = scan_ident(line, i);
            let ident = &line[start..end];
            let is_kw = RUST_KEYWORDS.contains(&ident);
            let is_ty = RUST_TYPES.contains(&ident);
            if end < n && chars[end] == '!' {
                spans.push(Span {
                    range: start..end + 1,
                    color: SYNTAX_MACRO,
                    italic: false,
                });
                i = end + 1;
                continue;
            }
            if is_kw {
                spans.push(Span {
                    range: start..end,
                    color: SYNTAX_KEYWORD,
                    italic: false,
                });
            } else if is_ty {
                spans.push(Span {
                    range: start..end,
                    color: SYNTAX_TYPE,
                    italic: false,
                });
            }
            i = end;
            continue;
        }
        // numbers
        if c.is_ascii_digit() || (c == '.' && i + 1 < n && chars[i + 1].is_ascii_digit()) {
            let mut j = i;
            while j < n && (chars[j].is_ascii_alphanumeric() || chars[j] == '.' || chars[j] == '_')
            {
                j += 1;
            }
            spans.push(Span {
                range: i..j,
                color: SYNTAX_NUMBER,
                italic: false,
            });
            i = j;
            continue;
        }
        i += 1;
    }
}

fn highlight_generic(
    line: &str,
    comment_starts: &[&str],
    keywords: &[&str],
    types: &[&str],
    spans: &mut Vec<Span>,
) {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        for cs in comment_starts {
            if line[i..].starts_with(cs) {
                spans.push(Span {
                    range: i..n,
                    color: SYNTAX_COMMENT,
                    italic: false,
                });
                return;
            }
        }
        if c == '"' {
            let mut j = i + 1;
            while j < n {
                if chars[j] == '\\' {
                    j += 2;
                    continue;
                }
                if chars[j] == '"' {
                    j += 1;
                    break;
                }
                j += 1;
            }
            spans.push(Span {
                range: i..j,
                color: SYNTAX_STRING,
                italic: false,
            });
            i = j;
            continue;
        }
        if is_ident_start(c) {
            let (start, end) = scan_ident(line, i);
            let ident = &line[start..end];
            if keywords.contains(&ident) {
                spans.push(Span {
                    range: start..end,
                    color: SYNTAX_KEYWORD,
                    italic: false,
                });
            } else if types.contains(&ident) {
                spans.push(Span {
                    range: start..end,
                    color: SYNTAX_TYPE,
                    italic: false,
                });
            } else if ident == "true" || ident == "false" || ident == "null" {
                spans.push(Span {
                    range: start..end,
                    color: SYNTAX_KEYWORD,
                    italic: false,
                });
            }
            i = end;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < n && chars[i + 1].is_ascii_digit()) {
            let mut j = i;
            while j < n
                && (chars[j].is_ascii_alphanumeric()
                    || chars[j] == '.'
                    || chars[j] == '_'
                    || chars[j] == '-')
            {
                j += 1;
            }
            spans.push(Span {
                range: i..j,
                color: SYNTAX_NUMBER,
                italic: false,
            });
            i = j;
            continue;
        }
        i += 1;
    }
}

fn highlight_shell(line: &str, spans: &mut Vec<Span>) {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if c == '#' {
            spans.push(Span {
                range: i..n,
                color: SYNTAX_COMMENT,
                italic: false,
            });
            return;
        }
        if c == '"' || c == '\'' {
            let q = c;
            let mut j = i + 1;
            while j < n {
                if chars[j] == '\\' {
                    j += 2;
                    continue;
                }
                if chars[j] == q {
                    j += 1;
                    break;
                }
                j += 1;
            }
            spans.push(Span {
                range: i..j,
                color: SYNTAX_STRING,
                italic: false,
            });
            i = j;
            continue;
        }
        if c == '$' {
            let mut j = i + 1;
            if j < n && chars[j] == '{' {
                j += 1;
                while j < n && chars[j] != '}' {
                    j += 1;
                }
                j = (j + 1).min(n);
            } else {
                while j < n && is_ident_cont(chars[j]) {
                    j += 1;
                }
            }
            spans.push(Span {
                range: i..j,
                color: SYNTAX_FUNCTION,
                italic: false,
            });
            i = j;
            continue;
        }
        if is_ident_start(c) {
            let (start, end) = scan_ident(line, i);
            let ident = &line[start..end];
            if SHELL_KEYWORDS.contains(&ident) {
                spans.push(Span {
                    range: start..end,
                    color: SYNTAX_KEYWORD,
                    italic: false,
                });
            }
            i = end;
            continue;
        }
        i += 1;
    }
}

fn highlight_markdown(line: &str, spans: &mut Vec<Span>) {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    let chars: Vec<char> = trimmed.chars().collect();
    let n = chars.len();
    if n > 0 && matches!(chars[0], '#' | '*' | '-' | '+' | '>' | '=') {
        let mut j = 0;
        if chars[0] == '#' {
            while j < n && chars[j] == '#' {
                j += 1;
            }
            spans.push(Span {
                range: indent..indent + j,
                color: SYNTAX_KEYWORD,
                italic: false,
            });
        } else if chars[0] == '>' {
            spans.push(Span {
                range: indent..indent + 1,
                color: SYNTAX_COMMENT,
                italic: false,
            });
        } else if matches!(chars[0], '*' | '-' | '+') {
            spans.push(Span {
                range: indent..indent + 1,
                color: SYNTAX_FUNCTION,
                italic: false,
            });
        } else if chars[0] == '=' && n > 1 && chars[1] == '=' {
            spans.push(Span {
                range: indent..indent + 2,
                color: SYNTAX_KEYWORD,
                italic: false,
            });
        }
    }
    // inline code, bold, italic, links
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if c == '`' {
            let mut j = i + 1;
            while j < n && chars[j] != '`' {
                j += 1;
            }
            j = (j + 1).min(n);
            spans.push(Span {
                range: indent + i..indent + j,
                color: SYNTAX_STRING,
                italic: false,
            });
            i = j;
            continue;
        }
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            let mut j = i + 2;
            while j + 1 < n && !(chars[j] == '*' && chars[j + 1] == '*') {
                j += 1;
            }
            let end = if j + 1 < n { j + 2 } else { n };
            spans.push(Span {
                range: indent + i..indent + end,
                color: TEXT,
                italic: false,
            });
            i = end;
            continue;
        }
        if c == '*' {
            let mut j = i + 1;
            while j < n && chars[j] != '*' {
                j += 1;
            }
            let end = (j + 1).min(n);
            spans.push(Span {
                range: indent + i..indent + end,
                color: TEXT,
                italic: true,
            });
            i = end;
            continue;
        }
        i += 1;
    }
}

pub fn highlight_spans(line: &str, lang: Language) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    match lang {
        Language::Rust => highlight_rust(line, &mut spans),
        Language::Shell => highlight_shell(line, &mut spans),
        Language::Markdown => highlight_markdown(line, &mut spans),
        Language::Toml => highlight_generic(line, &["#"], &["true", "false"], &[], &mut spans),
        Language::Json => {
            highlight_generic(line, &["//"], &["true", "false", "null"], &[], &mut spans)
        }
        Language::C => highlight_generic(line, &["//", "/*"], C_KEYWORDS, &[], &mut spans),
        Language::Cpp => highlight_generic(line, &["//", "/*"], CPP_KEYWORDS, &[], &mut spans),
        Language::Plain => {}
    }
    spans
}

pub fn highlight(line: &str, lang: Language, size: f32) -> LayoutJob {
    // Start with a full-text base section so no glyph can ever be left as
    // `Color32::PLACEHOLDER` (invisible). Syntax spans are appended after it
    // and override the base color for their byte ranges.
    let mut job = egui::text::LayoutJob::simple(
        line.to_string(),
        FontId::new(size, FontFamily::Monospace),
        TEXT,
        f32::MAX,
    );
    for span in highlight_spans(line, lang) {
        job.sections.push(LayoutSection {
            leading_space: 0.0,
            byte_range: span.range.clone(),
            format: TextFormat {
                font_id: FontId::new(size, FontFamily::Monospace),
                color: span.color,
                italics: span.italic,
                ..Default::default()
            },
        });
    }
    job
}

// ---------------------------------------------------------------------------
// Buffer
// ---------------------------------------------------------------------------

pub struct Buffer {
    pub text: String,
    pub cursor: usize,
    pub sel: Option<(usize, usize)>,
    pub scroll: Vec2,
    pub font_size: f32,
    pub dirty: bool,
    pub caret_on: bool,
    pub last_blink: std::time::Instant,
    pub pending_scroll: bool,
    pub version: usize,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

struct Snapshot {
    text: String,
    cursor: usize,
    sel: Option<(usize, usize)>,
}

impl Buffer {
    pub fn new(text: String) -> Self {
        Self {
            text,
            cursor: 0,
            sel: None,
            scroll: Vec2::ZERO,
            font_size: 13.0,
            dirty: false,
            caret_on: true,
            last_blink: std::time::Instant::now(),
            pending_scroll: false,
            version: 0,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    fn push_history(&mut self) {
        self.undo.push(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            sel: self.sel,
        });
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.version += 1;
    }

    pub fn undo(&mut self) {
        let Some(snapshot) = self.undo.pop() else {
            return;
        };
        self.redo.push(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            sel: self.sel,
        });
        self.text = snapshot.text;
        self.cursor = snapshot.cursor;
        self.sel = snapshot.sel;
        self.dirty = true;
        self.version += 1;
        self.clamp_cursor();
    }

    pub fn redo(&mut self) {
        let Some(snapshot) = self.redo.pop() else {
            return;
        };
        self.undo.push(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            sel: self.sel,
        });
        self.text = snapshot.text;
        self.cursor = snapshot.cursor;
        self.sel = snapshot.sel;
        self.dirty = true;
        self.version += 1;
        self.clamp_cursor();
    }

    pub fn line_endings(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "CRLF"
        } else {
            "LF"
        }
    }

    pub fn line_start(&self, cur: usize) -> usize {
        self.text[..cur].rfind('\n').map(|p| p + 1).unwrap_or(0)
    }

    pub fn line_end(&self, cur: usize) -> usize {
        self.text[cur..]
            .find('\n')
            .map(|p| cur + p)
            .unwrap_or(self.text.len())
    }

    pub fn line_of(&self, cur: usize) -> usize {
        self.text[..cur].matches('\n').count()
    }

    pub fn col_of(&self, cur: usize) -> usize {
        self.text[self.line_start(cur)..cur].chars().count()
    }

    pub fn char_index(&self, line: usize, col: usize) -> usize {
        let mut start = 0usize;
        let mut cur_line = 0usize;
        while cur_line < line {
            match self.text[start..].find('\n') {
                Some(p) => {
                    start += p + 1;
                    cur_line += 1;
                }
                None => break,
            }
        }
        let line_start = start;
        let line_end = self.text[start..]
            .find('\n')
            .map(|p| start + p)
            .unwrap_or(self.text.len());
        let mut chars = 0;
        let mut i = line_start;
        while i < line_end && chars < col {
            let Some(ch) = self.text[i..].chars().next() else {
                break;
            };
            i += ch.len_utf8();
            chars += 1;
        }
        i.min(line_end)
    }

    pub fn line_count(&self) -> usize {
        self.text.matches('\n').count() + 1
    }

    pub fn line_text(&self, line: usize) -> &str {
        let mut start = 0usize;
        let mut cur = 0usize;
        while cur < line {
            match self.text[start..].find('\n') {
                Some(p) => {
                    start += p + 1;
                    cur += 1;
                }
                None => return "",
            }
        }
        let end = self.text[start..]
            .find('\n')
            .map(|p| start + p)
            .unwrap_or(self.text.len());
        &self.text[start..end]
    }

    pub fn clamp_cursor(&mut self) {
        let len = self.text.len();
        self.cursor = self.cursor.clamp(0, len);
        if !self.text.is_char_boundary(self.cursor) {
            // walk forward to the next boundary
            while self.cursor < len && !self.text.is_char_boundary(self.cursor) {
                self.cursor += 1;
            }
        }
        if let Some((a, b)) = self.sel.as_mut() {
            *a = (*a).clamp(0, len);
            *b = (*b).clamp(0, len);
            if a > b {
                std::mem::swap(a, b);
            }
        }
    }

    pub fn selection_range(&self) -> Option<(usize, usize)> {
        self.sel.filter(|(a, b)| a != b)
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection_range()?;
        Some(self.text[a..b].to_string())
    }

    pub fn cursor_line_col(&self) -> (usize, usize) {
        (self.line_of(self.cursor), self.col_of(self.cursor))
    }

    pub fn move_left(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let mut i = self.cursor - 1;
        while i > 0 && !self.text.is_char_boundary(i) {
            i -= 1;
        }
        self.cursor = i;
    }

    pub fn move_right(&mut self) {
        if self.cursor >= self.text.len() {
            return;
        }
        let mut i = self.cursor + 1;
        while i < self.text.len() && !self.text.is_char_boundary(i) {
            i += 1;
        }
        self.cursor = i;
    }

    pub fn move_up(&mut self) {
        let (line, col) = self.cursor_line_col();
        if line == 0 {
            return;
        }
        let prev = self.char_index(
            line - 1,
            col.min(self.text[self.line_index_start(line - 1)..].chars().count()),
        );
        self.cursor = prev;
    }

    pub fn move_down(&mut self) {
        let (line, col) = self.cursor_line_col();
        let next_line = line + 1;
        if next_line >= self.line_count() {
            return;
        }
        let start = self.line_index_start(next_line);
        let len = self.text[start..].chars().count();
        self.cursor = self.char_index(next_line, col.min(len));
    }

    pub fn line_index_start(&self, line: usize) -> usize {
        let mut start = 0usize;
        let mut cur = 0usize;
        while cur < line {
            match self.text[start..].find('\n') {
                Some(p) => {
                    start += p + 1;
                    cur += 1;
                }
                None => return start,
            }
        }
        start
    }

    pub fn insert_char(&mut self, c: char) {
        self.push_history();
        if let Some((a, b)) = self.selection_range() {
            self.text.replace_range(a..b, "");
            self.cursor = a;
            self.sel = None;
        }
        self.text.insert(self.cursor, c);
        self.cursor += c.len_utf8();
        self.dirty = true;
    }

    pub fn insert_str(&mut self, s: &str) {
        self.push_history();
        if let Some((a, b)) = self.selection_range() {
            self.text.replace_range(a..b, "");
            self.cursor = a;
            self.sel = None;
        }
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
        self.dirty = true;
    }

    pub fn insert_newline(&mut self) {
        self.push_history();
        if let Some((a, b)) = self.selection_range() {
            self.text.replace_range(a..b, "");
            self.cursor = a;
            self.sel = None;
        }
        // auto-indent: copy leading whitespace of current line
        let start = self.line_start(self.cursor);
        let mut indent = String::new();
        for c in self.text[start..self.cursor].chars() {
            if c == ' ' || c == '\t' {
                indent.push(c);
            } else {
                break;
            }
        }
        self.text.insert(self.cursor, '\n');
        self.cursor += 1;
        for c in indent.chars() {
            self.text.insert(self.cursor, c);
            self.cursor += 1;
        }
        self.dirty = true;
    }

    pub fn backspace(&mut self) {
        if let Some((a, b)) = self.selection_range() {
            self.push_history();
            self.text.replace_range(a..b, "");
            self.cursor = a;
            self.sel = None;
            self.dirty = true;
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let mut i = self.cursor - 1;
        while i > 0 && !self.text.is_char_boundary(i) {
            i -= 1;
        }
        self.push_history();
        self.text.remove(i);
        self.cursor = i;
        self.dirty = true;
    }

    pub fn delete_forward(&mut self) {
        if let Some((a, b)) = self.selection_range() {
            self.push_history();
            self.text.replace_range(a..b, "");
            self.cursor = a;
            self.sel = None;
            self.dirty = true;
            return;
        }
        if self.cursor >= self.text.len() {
            return;
        }
        let mut i = self.cursor + 1;
        while i < self.text.len() && !self.text.is_char_boundary(i) {
            i += 1;
        }
        self.push_history();
        self.text.remove(self.cursor);
        self.dirty = true;
    }

    pub fn set_selection(&mut self, a: usize, b: usize) {
        let a = a.clamp(0, self.text.len());
        let b = b.clamp(0, self.text.len());
        self.sel = if a == b {
            None
        } else {
            Some((a.min(b), a.max(b)))
        };
    }

    pub fn clear_selection(&mut self) {
        self.sel = None;
    }

    pub fn select_all(&mut self) {
        if !self.text.is_empty() {
            self.sel = Some((0, self.text.len()));
            self.cursor = self.text.len();
        }
    }

    pub fn cut_selection(&mut self) -> Option<String> {
        let (a, b) = self.selection_range()?;
        let text = self.text[a..b].to_string();
        self.push_history();
        self.text.replace_range(a..b, "");
        self.cursor = a;
        self.sel = None;
        self.dirty = true;
        Some(text)
    }

    /// Word start at or before cursor.
    pub fn word_start(&self, cur: usize) -> usize {
        let mut i = cur;
        for ch in self.text[..cur].chars().rev() {
            if is_ident_cont(ch) {
                i -= ch.len_utf8();
            } else {
                break;
            }
        }
        i
    }

    pub fn word_end(&self, cur: usize) -> usize {
        let mut i = cur;
        let len = self.text.len();
        while i < len {
            let Some(ch) = self.text[i..].chars().next() else {
                break;
            };
            if is_ident_cont(ch) {
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        i
    }

    pub fn unindent_lines(&mut self, a: usize, b: usize) {
        let mut i = a;
        while i <= b && i < self.text.len() {
            let removed = (0..4)
                .filter(|_| i < self.text.len() && self.text.as_bytes()[i] == b' ')
                .count();
            if removed > 0 {
                for _ in 0..removed {
                    self.text.remove(i);
                }
            }
            while i < self.text.len() && self.text.as_bytes()[i] != b'\n' {
                i += 1;
            }
            if i < self.text.len() {
                i += 1;
            }
        }
        self.dirty = true;
    }

    pub fn line_height(&self) -> f32 {
        self.font_size * LINE_HEIGHT_FACTOR
    }
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new(String::new())
    }
}

// ---------------------------------------------------------------------------
// Find / replace
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct FindState {
    pub query: String,
    pub case_sensitive: bool,
    pub regex: bool,
    pub matches: Vec<(usize, Range<usize>)>, // (line index, char range within line)
    pub current: usize,
    pub scanned: Option<(String, bool, bool, usize)>,
}

impl FindState {
    pub fn sync(&mut self, buf: &Buffer) {
        let key = (
            self.query.clone(),
            self.case_sensitive,
            self.regex,
            buf.version,
        );
        if self.scanned != Some(key.clone()) {
            self.find_in_buffer(buf);
            self.scanned = Some(key);
        }
    }

    pub fn find_in_buffer(&mut self, buf: &Buffer) {
        self.matches.clear();
        if self.query.is_empty() {
            return;
        }
        let query = if self.case_sensitive {
            self.query.clone()
        } else {
            self.query.to_lowercase()
        };
        let re = self.regex.then(|| regex::Regex::new(&query).ok()).flatten();
        for (li, line) in buf.text.split('\n').enumerate() {
            let search = if self.case_sensitive {
                line.to_string()
            } else {
                line.to_lowercase()
            };
            let mut start = 0usize;
            while start <= search.len() {
                let hit = if let Some(re) = &re {
                    re.find(&search[start..])
                        .map(|m| (start + m.start(), start + m.end()))
                } else {
                    search[start..]
                        .find(&query)
                        .map(|o| (start + o, start + o + query.len()))
                };
                let Some((a, b)) = hit else { break };
                self.matches.push((li, a..b));
                start = b.max(a + 1);
            }
        }
        if !self.matches.is_empty() {
            self.current = self.current.min(self.matches.len() - 1);
        }
    }

    pub fn current_match(&self) -> Option<(usize, Range<usize>)> {
        self.matches.get(self.current).cloned()
    }

    pub fn next(&mut self) {
        if self.matches.is_empty() {
            return;
        }
        self.current = (self.current + 1) % self.matches.len();
    }

    pub fn prev(&mut self) {
        if self.matches.is_empty() {
            return;
        }
        self.current = (self.current + self.matches.len() - 1) % self.matches.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_always_has_a_visible_base_section() {
        for (line, lang) in [
            ("hello world", Language::Plain),
            ("fn main() { let x = 1; // hi }", Language::Rust),
            ("key = \"value\" # comment", Language::Toml),
        ] {
            let job = highlight(line, lang, 13.0);
            assert!(!job.sections.is_empty(), "{lang:?} has no sections");
            assert_eq!(job.sections[0].byte_range, 0..line.len());
            assert_eq!(job.sections[0].format.color, TEXT);

            // Fonts only exist inside a frame; run one empty frame to lay out.
            let ctx = egui::Context::default();
            let mut checked = false;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                let galley = ctx.fonts(|f| f.layout_job(job.clone()));
                assert!(!galley.is_empty(), "{lang:?} galley is empty");
                assert!(!galley.rows.is_empty(), "{lang:?} has no rows");
                assert!(!galley.rows[0].glyphs.is_empty(), "{lang:?} has no glyphs");
                for glyph in &galley.rows[0].glyphs {
                    assert!(
                        (glyph.section_index as usize) < job.sections.len(),
                        "{lang:?} glyph references an invalid section"
                    );
                }
                checked = true;
            });
            assert!(checked, "{lang:?} did not render a frame");
        }
    }
}
