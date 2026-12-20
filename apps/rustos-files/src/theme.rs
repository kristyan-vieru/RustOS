use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Frame, Margin, RichText, Stroke, Visuals,
};

pub const BG: Color32 = Color32::from_rgb(17, 19, 24);
pub const CARD: Color32 = Color32::from_rgb(25, 28, 36);
pub const HOVER: Color32 = Color32::from_rgb(35, 40, 52);
pub const BORDER: Color32 = Color32::from_rgb(42, 48, 62);
pub const SELECTION: Color32 = Color32::from_rgb(59, 130, 246);
pub const DIR_ACCENT: Color32 = Color32::from_rgb(96, 165, 250);
pub const FILE_ACCENT: Color32 = Color32::from_rgb(156, 163, 175);
pub const WARN: Color32 = Color32::from_rgb(245, 158, 11);
pub const ALERT: Color32 = Color32::from_rgb(239, 68, 68);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(243, 244, 246);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(156, 163, 175);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(107, 114, 128);

const EXTREME_BG: Color32 = Color32::from_rgb(13, 15, 19);

pub fn numeric(text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .font(FontId::new(13.0, FontFamily::Monospace))
        .color(TEXT_PRIMARY)
}

pub fn card_frame() -> Frame {
    Frame::default()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
}

pub fn apply_theme(ctx: &Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = EXTREME_BG;
    visuals.faint_bg_color = BORDER;
    visuals.selection.bg_fill = SELECTION;
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.hyperlink_color = SELECTION;
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);

    let corner_radius = CornerRadius::same(6);
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.weak_bg_fill = CARD;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.corner_radius = corner_radius;

    visuals.widgets.inactive.bg_fill = CARD;
    visuals.widgets.inactive.weak_bg_fill = HOVER;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.corner_radius = corner_radius;

    visuals.widgets.hovered.bg_fill = HOVER;
    visuals.widgets.hovered.weak_bg_fill = HOVER;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.hovered.corner_radius = corner_radius;

    visuals.widgets.active.bg_fill = SELECTION;
    visuals.widgets.active.weak_bg_fill = SELECTION;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = corner_radius;

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::Vec2::new(8.0, 6.0);
    style.spacing.button_padding = egui::Vec2::new(10.0, 4.0);
    ctx.set_style(style);
}
