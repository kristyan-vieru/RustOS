use egui::{Context, TextStyle, Visuals};

use crate::tokens::*;

// Installs the Fluent Dark visual style and typographic scale. No bundled
// font files are required: egui's built-in proportional + monospace fonts
// are used, keeping the crate dependency-free beyond egui itself.
pub fn setup_rustos_style(ctx: &Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = CANVAS;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = SIDEBAR;
    visuals.faint_bg_color = BORDER;
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.window_corner_radius = egui::CornerRadius::same(6);
    visuals.menu_corner_radius = egui::CornerRadius::same(6);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, BORDER);

    let radius = egui::CornerRadius::same(6);
    for state in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        state.corner_radius = radius;
    }
    // Body / labels render in high-contrast light text on dark surfaces.
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.weak_bg_fill = CARD;
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER);
    // Disabled / inactive widgets stay clearly legible (no alpha crushing).
    visuals.widgets.inactive.bg_fill = INACTIVE_BG;
    visuals.widgets.inactive.weak_bg_fill = INACTIVE_BG;
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, INACTIVE_FG);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, INACTIVE_BORDER);
    visuals.widgets.hovered.bg_fill = CARD_HOVER;
    visuals.widgets.hovered.weak_bg_fill = CARD_HOVER;
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, BORDER);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open = visuals.widgets.active;

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    // Static UI chrome (labels, headings, axis text, status text) must not be
    // selectable/copyable. Real text inputs and interactive widgets still work.
    style.interaction.selectable_labels = false;
    style.spacing.item_spacing = egui::Vec2::new(8.0, 6.0);
    style.spacing.button_padding = egui::Vec2::new(10.0, 5.0);
    style.spacing.menu_margin = egui::Margin::same(4);
    style
        .text_styles
        .get_mut(&TextStyle::Body)
        .map(|f| f.size = 13.0);
    style
        .text_styles
        .get_mut(&TextStyle::Small)
        .map(|f| f.size = 11.0);
    style
        .text_styles
        .get_mut(&TextStyle::Monospace)
        .map(|f| f.size = 13.0);
    style
        .text_styles
        .get_mut(&TextStyle::Heading)
        .map(|f| f.size = 20.0);
    ctx.set_style(style);
}
