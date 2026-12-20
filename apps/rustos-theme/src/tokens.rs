use egui::Color32;

// RustOS Fluent Dark design tokens. Canvas is #11151C, chrome #161B24,
// elevated surfaces #1E2430, hairlines #2A3241, Rust-orange accent #F74C00,
// hover #FF6B2B, primary text #E6EDF3, muted #8B949E.

pub const CANVAS: Color32 = Color32::from_rgb(0x11, 0x15, 0x1C);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x16, 0x1B, 0x24);
pub const CARD: Color32 = Color32::from_rgb(0x1E, 0x24, 0x30);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x26, 0x2E, 0x3C);
pub const BORDER: Color32 = Color32::from_rgb(0x2A, 0x32, 0x41);
pub const ACCENT: Color32 = Color32::from_rgb(0xF7, 0x4C, 0x00);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x2B);
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xED, 0xF3);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8B, 0x94, 0x9E);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x6E, 0x76, 0x81);

// Disabled / inactive widget surface and text. Kept clearly legible on dark
// backgrounds (alpha never crushed below ~0.45 equivalent).
pub const INACTIVE_BG: Color32 = Color32::from_rgb(0x1F, 0x26, 0x33);
pub const INACTIVE_FG: Color32 = Color32::from_rgb(0xD0, 0xD7, 0xDE);
pub const INACTIVE_BORDER: Color32 = Color32::from_rgb(0x2F, 0x38, 0x47);

// Terminal canvas background used by rustos-term.
pub const TERMINAL_BG: Color32 = Color32::from_rgb(0x0F, 0x14, 0x1B);

// Syntax token colors (dark theme, compatible with the canvas palette).
pub const SYNTAX_KEYWORD: Color32 = Color32::from_rgb(0xF7, 0x4C, 0x00);
pub const SYNTAX_STRING: Color32 = Color32::from_rgb(0xA5, 0xD6, 0xFF);
pub const SYNTAX_COMMENT: Color32 = TEXT_MUTED;
pub const SYNTAX_NUMBER: Color32 = Color32::from_rgb(0x79, 0xC0, 0xFF);
pub const SYNTAX_TYPE: Color32 = Color32::from_rgb(0xFF, 0xA6, 0x57);
pub const SYNTAX_FUNCTION: Color32 = Color32::from_rgb(0xD2, 0xA8, 0xFF);
pub const SYNTAX_MACRO: Color32 = Color32::from_rgb(0xFF, 0x7B, 0x72);
pub const SYNTAX_LIFETIME: Color32 = Color32::from_rgb(0xC9, 0xD1, 0xD9);

pub fn accent_with_alpha(a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(0xF7, 0x4C, 0x00, (a * 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_spec() {
        assert_eq!(CANVAS, Color32::from_rgb(0x11, 0x15, 0x1C));
        assert_eq!(SIDEBAR, Color32::from_rgb(0x16, 0x1B, 0x24));
        assert_eq!(CARD, Color32::from_rgb(0x1E, 0x24, 0x30));
        assert_eq!(BORDER, Color32::from_rgb(0x2A, 0x32, 0x41));
        assert_eq!(ACCENT, Color32::from_rgb(0xF7, 0x4C, 0x00));
        assert_eq!(ACCENT_HOVER, Color32::from_rgb(0xFF, 0x6B, 0x2B));
        assert_eq!(TEXT, Color32::from_rgb(0xE6, 0xED, 0xF3));
        assert_eq!(TEXT_MUTED, Color32::from_rgb(0x8B, 0x94, 0x9E));
        assert_eq!(INACTIVE_BG, Color32::from_rgb(0x1F, 0x26, 0x33));
        assert_eq!(INACTIVE_FG, Color32::from_rgb(0xD0, 0xD7, 0xDE));
        assert_eq!(INACTIVE_BORDER, Color32::from_rgb(0x2F, 0x38, 0x47));
        assert_eq!(TERMINAL_BG, Color32::from_rgb(0x0F, 0x14, 0x1B));
    }
}
