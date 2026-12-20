use egui::{
    Align2, Color32, Context, Frame, Id, Margin, Painter, Pos2, RichText, Stroke, Ui, Vec2,
};

use crate::tokens::*;

// Header strip at the top of an app window: app mark + title + optional
// right-aligned subtitle, sitting under the native OS titlebar.
// When `mark` is `Some`, the painter-drawn brand mark is rendered in the brand
// slot instead of the default accent dot.
pub fn header_strip(
    ui: &mut Ui,
    title: &str,
    subtitle: Option<&str>,
    mark: Option<fn(&Painter, Pos2, f32)>,
) {
    Frame::new()
        .fill(SIDEBAR)
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(mark_fn) = mark {
                    let mark_rect = ui
                        .allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover())
                        .0;
                    mark_fn(ui.painter(), mark_rect.center(), 18.0);
                    ui.add_space(8.0);
                } else {
                    let center = ui.cursor().min + Vec2::new(8.0, 9.0);
                    ui.painter().circle_filled(center, 7.0, ACCENT);
                    ui.add_space(20.0);
                }
                ui.label(RichText::new(title).strong().size(15.0).color(TEXT));
                if let Some(sub) = subtitle {
                    ui.add_space(16.0);
                    ui.label(RichText::new(sub).size(11.0).color(TEXT_MUTED));
                }
            });
        });
}

// Fluent pill badge for file-type chips and status pills.
pub fn pill(ui: &mut Ui, text: &str, accent: Color32) -> egui::Response {
    let text = RichText::new(text).size(10.0).strong().color(TEXT);
    ui.add(
        egui::Button::new(text)
            .fill(accent_badge_bg(accent))
            .stroke(Stroke::new(1.0_f32, accent))
            .corner_radius(egui::CornerRadius::same(6))
            .min_size(Vec2::new(24.0, 18.0)),
    )
}

fn accent_badge_bg(accent: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 30)
}

// Keyboard shortcut chip (e.g. "Ctrl+S") shown beside menu items and in tooltips.
pub fn shortcut_chip(ui: &mut Ui, text: &str) {
    let text = RichText::new(text).size(10.0).color(TEXT_MUTED);
    ui.add(
        egui::Button::new(text)
            .fill(CARD_HOVER)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(egui::CornerRadius::same(4))
            .min_size(Vec2::new(20.0, 16.0)),
    );
}

// Painter-drawn sort chevron (triangle ▲ / ▼) so sortable headers never depend
// on a Unicode arrow glyph that may render as a missing-glyph box.
pub fn sort_chevron(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    ascending: bool,
    color: Color32,
) {
    let half = size * 0.5;
    let points = if ascending {
        vec![
            Pos2::new(center.x, center.y - half),
            Pos2::new(center.x - half, center.y + half),
            Pos2::new(center.x + half, center.y + half),
        ]
    } else {
        vec![
            Pos2::new(center.x, center.y + half),
            Pos2::new(center.x - half, center.y - half),
            Pos2::new(center.x + half, center.y - half),
        ]
    };
    painter.add(egui::Shape::convex_polygon(
        points,
        color,
        Stroke::new(0.0_f32, Color32::TRANSPARENT),
    ));
}

// ----------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub shown_at: std::time::Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

pub struct Toasts {
    pub items: Vec<Toast>,
}

impl Default for Toasts {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl Toasts {
    pub fn success(&mut self, message: impl Into<String>) {
        self.items.push(Toast {
            message: message.into(),
            kind: ToastKind::Success,
            shown_at: std::time::Instant::now(),
        });
    }

    pub fn error(&mut self, message: impl Into<String>) {
        self.items.push(Toast {
            message: message.into(),
            kind: ToastKind::Error,
            shown_at: std::time::Instant::now(),
        });
    }

    pub fn info(&mut self, message: impl Into<String>) {
        self.items.push(Toast {
            message: message.into(),
            kind: ToastKind::Info,
            shown_at: std::time::Instant::now(),
        });
    }

    const TTL: std::time::Duration = std::time::Duration::from_secs(4);

    pub fn draw(&mut self, ctx: &Context) {
        self.items.retain(|t| t.shown_at.elapsed() < Self::TTL);
        for (i, t) in self.items.iter().enumerate() {
            ctx.request_repaint_after(Self::TTL.saturating_sub(t.shown_at.elapsed()));
            let color = match t.kind {
                ToastKind::Success => SYNTAX_STRING,
                ToastKind::Error => SYNTAX_KEYWORD,
                ToastKind::Info => ACCENT,
            };
            egui::Area::new(Id::new("rustos-toast").with(i))
                .anchor(
                    Align2::RIGHT_BOTTOM,
                    Vec2::new(-16.0, -16.0 - 62.0 * i as f32),
                )
                .show(ctx, |ui| {
                    Frame::default()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, color))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_max_width(380.0);
                            ui.label(RichText::new(&t.message).color(TEXT));
                        });
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_colors_are_opaque_rgb() {
        let bg = accent_badge_bg(ACCENT);
        assert_eq!(bg.a(), 30);
    }

    #[test]
    fn static_labels_are_not_selectable() {
        let ctx = egui::Context::default();
        crate::setup_rustos_style(&ctx);
        assert!(!ctx.style().interaction.selectable_labels);
    }
}
