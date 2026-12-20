use egui::{Color32, IconData, Painter, Pos2, Rect, Stroke, Vec2};

/// RustOS metalwork icon palette.
const BADGE: Color32 = Color32::from_rgb(0x18, 0x1f, 0x2c);
const BORDER: Color32 = Color32::from_rgb(0x30, 0x3a, 0x4c);
const STEEL: Color32 = Color32::from_rgb(0xe6, 0xed, 0xf3);
const RUST: Color32 = Color32::from_rgb(0xf9, 0x62, 0x00);

// Crate icon palette: one badge, lifted border, bright steel top, clear slate
// sides, and a bold orange latch running from the top centre down the front
// crease. Kept in sync with assets/icons/crate.svg and paint_crate_mark().
const CRATE_BADGE: Color32 = Color32::from_rgb(0x18, 0x1f, 0x2c);
const CRATE_BORDER: Color32 = Color32::from_rgb(0x3e, 0x4b, 0x61);
const CRATE_STEEL: Color32 = Color32::from_rgb(0xee, 0xf2, 0xf6);
const CRATE_SLATE: Color32 = Color32::from_rgb(0x55, 0x63, 0x7a);
const CRATE_DEEP: Color32 = Color32::from_rgb(0x2e, 0x38, 0x48);
const CRATE_SEAM: Color32 = Color32::from_rgb(0x0f, 0x14, 0x1b);
const CRATE_RUST: Color32 = Color32::from_rgb(0xf9, 0x62, 0x00);
const CRATE_BADGE_HALF: f32 = 26.0;
const CRATE_BADGE_RADIUS: f32 = 11.0;

const ICON_SIZE: usize = 64;

fn sd_rounded_rect(p: Vec2, b: Vec2, r: f32) -> f32 {
    let q = p.abs() - b + Vec2::splat(r);
    q.x.max(q.y).min(0.0) + Vec2::new(q.x.max(0.0), q.y.max(0.0)).length() - r
}

fn sd_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * h).length()
}

fn sd_box(p: Vec2, b: Vec2) -> f32 {
    let q = p.abs() - b;
    Vec2::new(q.x.max(0.0), q.y.max(0.0)).length() + q.x.max(q.y).min(0.0)
}

/// Signed distance to a filled triangle.
/// (negative inside, positive outside), anti-aliased over one pixel.
fn fill_alpha(d: f32) -> f32 {
    smoothstep(0.5, -0.5, d)
}

/// Coverage of a stroke of half-width `half` centred on signed distance `d`.
fn stroke_alpha(d: f32, half: f32) -> f32 {
    let ad = d.abs();
    let inner = (half - 0.5).max(0.0);
    let outer = half + 0.5;
    if ad <= inner {
        1.0
    } else if ad >= outer {
        0.0
    } else {
        1.0 - smoothstep(inner, outer, ad)
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Composite a layer `(color, coverage)` over the accumulator using porter-dust
/// "over" over a transparent black background.
fn layer(color: Color32, coverage: f32, acc: &mut (f32, f32, f32, f32)) {
    let a = coverage.clamp(0.0, 1.0);
    let ia = 1.0 - a;
    acc.0 = color.r() as f32 * a + acc.0 * ia;
    acc.1 = color.g() as f32 * a + acc.1 * ia;
    acc.2 = color.b() as f32 * a + acc.2 * ia;
    acc.3 = 255.0 * a + acc.3 * ia;
}

fn rasterize<F>(shade: F) -> IconData
where
    F: Fn(f32, f32) -> Color32,
{
    let mut rgba = Vec::with_capacity(ICON_SIZE * ICON_SIZE * 4);
    for y in 0..ICON_SIZE {
        let py = y as f32 + 0.5;
        for x in 0..ICON_SIZE {
            let px = x as f32 + 0.5;
            let c = shade(px, py);
            rgba.push(c.r());
            rgba.push(c.g());
            rgba.push(c.b());
            rgba.push(c.a());
        }
    }
    IconData {
        rgba,
        width: ICON_SIZE as u32,
        height: ICON_SIZE as u32,
    }
}

/// Badge base: rounded-square fill plus hairline border.
fn badge_shade(px: f32, py: f32) -> Color32 {
    let center = ICON_SIZE as f32 * 0.5;
    let p = Vec2::new(px - center, py - center);
    let half = 29.0;
    let radius = 10.0;
    let d = sd_rounded_rect(p, Vec2::splat(half), radius);

    let mut acc = (0.0, 0.0, 0.0, 0.0);
    layer(BADGE, fill_alpha(d), &mut acc);
    layer(BORDER, stroke_alpha(d, 1.0), &mut acc);

    Color32::from_rgba_unmultiplied(acc.0 as u8, acc.1 as u8, acc.2 as u8, acc.3 as u8)
}

/// Single badge for the Crate icon: 52px (81.25% of the 64px canvas) with a
/// lifted #3e4b61 border so it reads against dark Windows title bars.
fn crate_badge_shade(px: f32, py: f32) -> Color32 {
    let center = ICON_SIZE as f32 * 0.5;
    let p = Vec2::new(px - center, py - center);
    let d = sd_rounded_rect(p, Vec2::splat(CRATE_BADGE_HALF), CRATE_BADGE_RADIUS);

    let mut acc = (0.0, 0.0, 0.0, 0.0);
    layer(CRATE_BADGE, fill_alpha(d), &mut acc);
    layer(CRATE_BORDER, stroke_alpha(d, 1.0), &mut acc);

    Color32::from_rgba_unmultiplied(acc.0 as u8, acc.1 as u8, acc.2 as u8, acc.3 as u8)
}

/// Etch: bold engraved plate / page with two horizontal grooves and an orange chisel nib.
fn etch_mark_shade(px: f32, py: f32) -> Color32 {
    let center = ICON_SIZE as f32 * 0.5;
    let c = Vec2::splat(center);
    let p = Vec2::new(px, py);

    let mut acc = (0.0, 0.0, 0.0, 0.0);

    // Badge base.
    layer(
        BADGE,
        fill_alpha(sd_rounded_rect(p - c, Vec2::splat(22.0), 8.0)),
        &mut acc,
    );
    layer(
        BORDER,
        stroke_alpha(sd_rounded_rect(p - c, Vec2::splat(22.0), 8.0), 1.2),
        &mut acc,
    );

    // Engraved plate / page slab: rounded rect, slightly inset.
    let plate_min = Vec2::new(c.x - 14.0, c.y - 6.0);
    let plate_max = Vec2::new(c.x + 14.0, c.y + 10.0);
    let plate_c = (plate_min + plate_max) * 0.5;
    let plate_h = (plate_max - plate_min) * 0.5;
    layer(
        STEEL,
        fill_alpha(sd_rounded_rect(p - plate_c, plate_h, 3.0)),
        &mut acc,
    );
    layer(
        BORDER,
        stroke_alpha(sd_rounded_rect(p - plate_c, plate_h, 3.0), 1.5),
        &mut acc,
    );

    // Two thick horizontal etched grooves inside the plate.
    let groove_y1 = c.y - 1.0;
    let groove_y2 = c.y + 5.0;
    let groove_x0 = c.x - 10.0;
    let groove_x1 = c.x + 10.0;
    layer(
        Color32::from_rgb(0x8a, 0x94, 0xa6),
        stroke_alpha(
            sd_segment(
                p,
                Vec2::new(groove_x0, groove_y1),
                Vec2::new(groove_x1, groove_y1),
            ),
            3.0,
        ),
        &mut acc,
    );
    layer(
        Color32::from_rgb(0x8a, 0x94, 0xa6),
        stroke_alpha(
            sd_segment(
                p,
                Vec2::new(groove_x0, groove_y2),
                Vec2::new(groove_x1, groove_y2),
            ),
            3.0,
        ),
        &mut acc,
    );

    // Bold angled chisel/stylus nib in rust orange, entering from upper-left.
    let chisel_start = Vec2::new(c.x - 10.0, c.y - 8.0);
    let chisel_tip = Vec2::new(c.x + 2.0, c.y + 8.0);
    layer(
        RUST,
        stroke_alpha(sd_segment(p, chisel_start, chisel_tip), 4.0),
        &mut acc,
    );

    // Orange engraved stroke emerging from the nib across the lower groove.
    layer(
        RUST,
        stroke_alpha(
            sd_segment(p, chisel_tip, Vec2::new(c.x + 10.0, c.y + 12.0)),
            3.0,
        ),
        &mut acc,
    );

    Color32::from_rgba_unmultiplied(acc.0 as u8, acc.1 as u8, acc.2 as u8, acc.3 as u8)
}

/// Signed distance to a filled triangle.
fn sd_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> f32 {
    let ab = b - a;
    let bc = c - b;
    let ca = a - c;
    let pa = p - a;
    let pb = p - b;
    let pc = p - c;
    let cross = |u: Vec2, v: Vec2| u.x * v.y - u.y * v.x;
    // Handle both winding orders: clockwise expects non-positive edge crosses,
    // counter-clockwise expects non-negative ones.
    let area = cross(ab, c - a);
    let inside = if area > 0.0 {
        cross(ab, pa) >= 0.0 && cross(bc, pb) >= 0.0 && cross(ca, pc) >= 0.0
    } else {
        cross(ab, pa) <= 0.0 && cross(bc, pb) <= 0.0 && cross(ca, pc) <= 0.0
    };
    if inside {
        -(cross(ab, pa)
            .abs()
            .min(cross(bc, pb).abs())
            .min(cross(ca, pc).abs()))
    } else {
        sd_segment(p, a, b)
            .min(sd_segment(p, b, c))
            .min(sd_segment(p, c, a))
    }
}

/// Crate: isometric 3D shipping crate / cube with bold orange lid-seal tape.
fn crate_mark_shade(px: f32, py: f32) -> Color32 {
    let center = ICON_SIZE as f32 * 0.5;
    let c = Vec2::splat(center);
    let p = Vec2::new(px, py);

    let mut acc = (0.0, 0.0, 0.0, 0.0);

    // Isometric cube vertices (corner view, y-down).
    let top = Vec2::new(c.x, c.y - 11.0);
    let left = Vec2::new(c.x - 14.0, c.y);
    let right = Vec2::new(c.x + 14.0, c.y);
    let inner = Vec2::new(c.x, c.y + 6.0);
    let bottom = Vec2::new(c.x, c.y + 20.0);
    let bl = left + Vec2::new(0.0, 14.0);
    let br = right + Vec2::new(0.0, 14.0);

    // Top face: rhombus = 2 triangles, bright light steel #eef2f6.
    layer(CRATE_STEEL, fill_alpha(sd_triangle(p, top, right, inner)), &mut acc);
    layer(CRATE_STEEL, fill_alpha(sd_triangle(p, top, inner, left)), &mut acc);

    // Left face: parallelogram = 2 triangles, mid slate #55637a.
    layer(CRATE_SLATE, fill_alpha(sd_triangle(p, left, bl, bottom)), &mut acc);
    layer(CRATE_SLATE, fill_alpha(sd_triangle(p, left, bottom, inner)), &mut acc);

    // Right face: parallelogram = 2 triangles, darker slate #2e3848.
    layer(CRATE_DEEP, fill_alpha(sd_triangle(p, right, br, bottom)), &mut acc);
    layer(CRATE_DEEP, fill_alpha(sd_triangle(p, right, bottom, inner)), &mut acc);

    // Seam lines: crisp dark strokes between faces.
    layer(CRATE_SEAM, stroke_alpha(sd_segment(p, top, inner), 0.5), &mut acc);
    layer(
        CRATE_SEAM,
        stroke_alpha(sd_segment(p, left, inner), 0.5),
        &mut acc,
    );
    layer(
        CRATE_SEAM,
        stroke_alpha(sd_segment(p, right, inner), 0.5),
        &mut acc,
    );
    layer(
        CRATE_SEAM,
        stroke_alpha(sd_segment(p, inner, bottom), 0.5),
        &mut acc,
    );

    // Orange latch ribbon: across the top face and continuously down the front
    // crease from the top centre to the bottom vertex.
    let tape_top_left = left + (top - left) * 0.5;
    let tape_top_right = right + (top - right) * 0.5;
    layer(
        CRATE_RUST,
        stroke_alpha(sd_segment(p, tape_top_left, tape_top_right), 1.5),
        &mut acc,
    );
    layer(
        CRATE_RUST,
        stroke_alpha(sd_segment(p, top, bottom), 2.0),
        &mut acc,
    );

    Color32::from_rgba_unmultiplied(acc.0 as u8, acc.1 as u8, acc.2 as u8, acc.3 as u8)
}

/// Pulse: telemetry frame with a bold centred rust heartbeat peak.
fn pulse_mark_shade(px: f32, py: f32) -> Color32 {
    let center = ICON_SIZE as f32 * 0.5;
    let c = Vec2::splat(center);
    let p = Vec2::new(px, py);

    let mut acc = (0.0, 0.0, 0.0, 0.0);

    // Frame.
    let d_frame = sd_rounded_rect(p - c, Vec2::splat(22.0), 6.0);
    layer(BORDER, stroke_alpha(d_frame, 1.2), &mut acc);

    // Heartbeat polyline (ECG): flat, small up, deep down, big up, down, flat.
    let mid = c.y;
    let points = [
        Vec2::new(c.x - 18.0, mid),
        Vec2::new(c.x - 9.0, mid),
        Vec2::new(c.x - 4.0, mid - 5.0),
        Vec2::new(c.x - 1.0, mid + 11.0),
        Vec2::new(c.x + 2.0, mid - 7.0),
        Vec2::new(c.x + 6.0, mid),
        Vec2::new(c.x + 18.0, mid),
    ];
    for window in points.windows(2) {
        let d = sd_segment(p, window[0], window[1]);
        layer(RUST, stroke_alpha(d, 2.0), &mut acc);
    }

    Color32::from_rgba_unmultiplied(acc.0 as u8, acc.1 as u8, acc.2 as u8, acc.3 as u8)
}

/// Forge: crisp steel `>` chevron paired with a solid rust block cursor bar.
fn forge_mark_shade(px: f32, py: f32) -> Color32 {
    let center = ICON_SIZE as f32 * 0.5;
    let c = Vec2::splat(center);
    let p = Vec2::new(px, py);

    let mut acc = (0.0, 0.0, 0.0, 0.0);

    // Chevron `>` : two segments meeting at the tip.
    let tip = Vec2::new(c.x - 2.0, c.y);
    let left_top = Vec2::new(c.x - 12.0, c.y - 8.0);
    let left_bot = Vec2::new(c.x - 12.0, c.y + 8.0);
    let d1 = sd_segment(p, left_top, tip);
    let d2 = sd_segment(p, tip, left_bot);
    layer(STEEL, stroke_alpha(d1.min(d2), 2.2), &mut acc);

    // Block cursor `_` : solid rust bar to the right of the chevron.
    let block_min = Vec2::new(c.x + 5.0, c.y + 1.5);
    let block_max = Vec2::new(c.x + 15.0, c.y + 6.5);
    layer(
        RUST,
        fill_alpha(sd_box(
            p - (block_min + block_max) * 0.5,
            (block_max - block_min) * 0.5,
        )),
        &mut acc,
    );

    Color32::from_rgba_unmultiplied(acc.0 as u8, acc.1 as u8, acc.2 as u8, acc.3 as u8)
}

pub fn etch_icon_data() -> IconData {
    composite(etch_mark_shade)
}

pub fn crate_icon_data() -> IconData {
    composite_with_base(crate_badge_shade, crate_mark_shade)
}

pub fn pulse_icon_data() -> IconData {
    composite(pulse_mark_shade)
}

pub fn forge_icon_data() -> IconData {
    composite(forge_mark_shade)
}

fn composite_with_base(
    base: fn(f32, f32) -> Color32,
    mark: fn(f32, f32) -> Color32,
) -> IconData {
    rasterize(|px, py| {
        let base_c = base(px, py);
        let m = mark(px, py);
        let ma = m.a() as f32 / 255.0;
        if ma <= 0.0 {
            return base_c;
        }
        let ba = base_c.a() as f32 / 255.0;
        let out_r = m.r() as f32 * ma + base_c.r() as f32 * ba * (1.0 - ma);
        let out_g = m.g() as f32 * ma + base_c.g() as f32 * ba * (1.0 - ma);
        let out_b = m.b() as f32 * ma + base_c.b() as f32 * ba * (1.0 - ma);
        let out_a = (ma + ba * (1.0 - ma)) * 255.0;
        Color32::from_rgba_unmultiplied(out_r as u8, out_g as u8, out_b as u8, out_a as u8)
    })
}

fn composite(mark: fn(f32, f32) -> Color32) -> IconData {
    composite_with_base(badge_shade, mark)
}

// ----------------------------------------------------------------------------
// Crisp in-app painter helpers (header / sidebar brand slots).

fn mark_scale(size: f32) -> f32 {
    size / 24.0
}

fn pos_of(v: Vec2) -> Pos2 {
    Pos2::new(v.x, v.y)
}

/// Paint the Etch brand mark: engraved plate with grooves and orange chisel nib.
pub fn paint_etch_mark(painter: &Painter, center: Pos2, size: f32) {
    let s = mark_scale(size);
    let c = center.to_vec2();

    let plate_min = c + Vec2::new(-14.0 * s, -6.0 * s);
    let plate_max = c + Vec2::new(14.0 * s, 10.0 * s);
    let plate_c = (plate_min + plate_max) * 0.5;
    let plate_h = (plate_max - plate_min) * 0.5;

    let plate_rect = Rect::from_center_size(pos_of(plate_c), plate_h * 2.0);
    painter.rect(
        plate_rect,
        3.0 * s,
        STEEL,
        Stroke::new(1.5 * s, BORDER),
        egui::StrokeKind::Middle,
    );

    // Two thick horizontal etched grooves.
    let groove_w = 3.0 * s;
    let g1y = c.y - 1.0 * s;
    let g2y = c.y + 5.0 * s;
    let gx0 = c.x - 10.0 * s;
    let gx1 = c.x + 10.0 * s;
    let groove = Color32::from_rgb(0x8a, 0x94, 0xa6);
    painter.line_segment(
        [pos_of(Vec2::new(gx0, g1y)), pos_of(Vec2::new(gx1, g1y))],
        Stroke::new(groove_w, groove),
    );
    painter.line_segment(
        [pos_of(Vec2::new(gx0, g2y)), pos_of(Vec2::new(gx1, g2y))],
        Stroke::new(groove_w, groove),
    );

    // Bold angled chisel/stylus nib in rust orange.
    let chisel_start = pos_of(c + Vec2::new(-10.0 * s, -8.0 * s));
    let chisel_tip = pos_of(c + Vec2::new(2.0 * s, 8.0 * s));
    painter.line_segment([chisel_start, chisel_tip], Stroke::new(4.0 * s, RUST));

    // Orange engraved stroke across the lower groove.
    let stroke_end = pos_of(c + Vec2::new(10.0 * s, 12.0 * s));
    painter.line_segment([chisel_tip, stroke_end], Stroke::new(3.0 * s, RUST));
}

/// Paint the Crate brand mark: isometric 3D shipping crate with orange lid-seal tape.
pub fn paint_crate_mark(painter: &Painter, center: Pos2, size: f32) {
    let s = mark_scale(size);
    let c = center.to_vec2();

    // Cube vertices (isometric corner view).
    let top = pos_of(c + Vec2::new(0.0, -11.0 * s));
    let left = pos_of(c + Vec2::new(-14.0 * s, 0.0));
    let right = pos_of(c + Vec2::new(14.0 * s, 0.0));
    let inner = pos_of(c + Vec2::new(0.0, 6.0 * s));
    let bottom = pos_of(c + Vec2::new(0.0, 20.0 * s));
    let bl = pos_of(c + Vec2::new(-14.0 * s, 14.0 * s));
    let br = pos_of(c + Vec2::new(14.0 * s, 14.0 * s));

    let steel = CRATE_STEEL;
    let slate = CRATE_SLATE;
    let deep = CRATE_DEEP;
    let seam = CRATE_SEAM;

    // Top face: 2 triangles.
    painter.add(egui::Shape::convex_polygon(
        vec![top, right, inner],
        steel,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![top, inner, left],
        steel,
        egui::Stroke::NONE,
    ));

    // Left face: 2 triangles.
    painter.add(egui::Shape::convex_polygon(
        vec![left, bl, bottom],
        slate,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![left, bottom, inner],
        slate,
        egui::Stroke::NONE,
    ));

    // Right face: 2 triangles.
    painter.add(egui::Shape::convex_polygon(
        vec![right, br, bottom],
        deep,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![right, bottom, inner],
        deep,
        egui::Stroke::NONE,
    ));

    // Seam lines.
    let seam_w = 1.0 * s;
    painter.line_segment([top, inner], egui::Stroke::new(seam_w, seam));
    painter.line_segment([left, inner], egui::Stroke::new(seam_w, seam));
    painter.line_segment([right, inner], egui::Stroke::new(seam_w, seam));
    painter.line_segment([inner, bottom], egui::Stroke::new(seam_w, seam));

    // Orange latch ribbon: across the top face and down the front crease from
    // the top centre to the bottom vertex.
    let tape_w = 1.5 * s;
    let tape_top_left = Pos2::new(
        (left.to_vec2() + (top.to_vec2() - left.to_vec2()) * 0.5).x,
        (left.to_vec2() + (top.to_vec2() - left.to_vec2()) * 0.5).y,
    );
    let tape_top_right = Pos2::new(
        (right.to_vec2() + (top.to_vec2() - right.to_vec2()) * 0.5).x,
        (right.to_vec2() + (top.to_vec2() - right.to_vec2()) * 0.5).y,
    );
    painter.line_segment(
        [tape_top_left, tape_top_right],
        egui::Stroke::new(tape_w, CRATE_RUST),
    );
    painter.line_segment([top, bottom], egui::Stroke::new(2.0 * s, CRATE_RUST));
}

/// Paint the Pulse brand mark: telemetry frame with rust heartbeat peak.
pub fn paint_pulse_mark(painter: &Painter, center: Pos2, size: f32) {
    let s = mark_scale(size);
    let c = center.to_vec2();
    let mid = c.y;

    // Frame.
    let frame = Rect::from_center_size(center, Vec2::splat(22.0 * s));
    painter.rect(
        frame,
        6.0 * s,
        Color32::TRANSPARENT,
        Stroke::new(1.2 * s, BORDER),
        egui::StrokeKind::Middle,
    );

    // Heartbeat polyline.
    let points = [
        Pos2::new(c.x - 18.0 * s, mid),
        Pos2::new(c.x - 9.0 * s, mid),
        Pos2::new(c.x - 4.0 * s, mid - 5.0 * s),
        Pos2::new(c.x - 1.0 * s, mid + 11.0 * s),
        Pos2::new(c.x + 2.0 * s, mid - 7.0 * s),
        Pos2::new(c.x + 6.0 * s, mid),
        Pos2::new(c.x + 18.0 * s, mid),
    ];
    for window in points.windows(2) {
        painter.line_segment([window[0], window[1]], Stroke::new(2.0 * s, RUST));
    }
}

/// Paint the Forge brand mark: steel `>` chevron + rust block cursor.
pub fn paint_forge_mark(painter: &Painter, center: Pos2, size: f32) {
    let s = mark_scale(size);
    let c = center.to_vec2();
    let tip = Pos2::new(c.x - 2.0 * s, c.y);
    let left_top = Pos2::new(c.x - 12.0 * s, c.y - 8.0 * s);
    let left_bot = Pos2::new(c.x - 12.0 * s, c.y + 8.0 * s);
    painter.line_segment([left_top, tip], Stroke::new(2.2 * s, STEEL));
    painter.line_segment([tip, left_bot], Stroke::new(2.2 * s, STEEL));

    let block = Rect::from_center_size(
        Pos2::new(c.x + 10.0 * s, c.y + 4.0 * s),
        Vec2::new(10.0 * s, 5.0 * s),
    );
    painter.rect_filled(block, 1.0 * s, RUST);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_data_is_64x64_rgba() {
        for data in [
            etch_icon_data(),
            crate_icon_data(),
            pulse_icon_data(),
            forge_icon_data(),
        ] {
            assert_eq!(data.width, 64);
            assert_eq!(data.height, 64);
            assert_eq!(data.rgba.len(), 64 * 64 * 4);
        }
    }

    #[test]
    fn badges_have_opaque_centre() {
        let mid = 32;
        let idx = (mid * 64 + mid) * 4;
        for data in [
            etch_icon_data(),
            crate_icon_data(),
            pulse_icon_data(),
            forge_icon_data(),
        ] {
            assert!(data.rgba[idx + 3] > 200, "centre should be opaque");
        }
    }

    #[test]
    fn crate_icon_has_new_design_regions() {
        let data = crate_icon_data();
        let px = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 64 + x) * 4;
            [data.rgba[i], data.rgba[i + 1], data.rgba[i + 2], data.rgba[i + 3]]
        };
        let close = |actual: [u8; 4], expected: [u8; 3]| -> bool {
            actual[3] == 255
                && (0..3).all(|c| (actual[c] as i16 - expected[c] as i16).abs() <= 24)
        };

        // Bright light-steel top face.
        assert!(
            close(px(26, 30), [0xee, 0xf2, 0xf6]),
            "top face should be #eef2f6, got {:?}",
            px(26, 30)
        );
        // Clear mid-slate left face.
        assert!(
            close(px(22, 40), [0x55, 0x63, 0x7a]),
            "left face should be #55637a, got {:?}",
            px(22, 40)
        );
        // Dark badge fill in a corner (outside the cube).
        assert!(
            close(px(12, 12), [0x18, 0x1f, 0x2c]),
            "badge corner should be #181f2c, got {:?}",
            px(12, 12)
        );
        // Bold orange latch: horizontal latch across the top face.
        assert!(
            close(px(32, 27), [0xf9, 0x62, 0x00]),
            "top latch should be #f96200, got {:?}",
            px(32, 27)
        );
        // ...and the vertical ribbon down the front crease.
        assert!(
            close(px(32, 45), [0xf9, 0x62, 0x00]),
            "front crease ribbon should be #f96200, got {:?}",
            px(32, 45)
        );
    }

    #[test]
    fn badge_corners_are_more_transparent_than_centre() {
        let corner_idx = (2 * 64 + 2) * 4;
        let mid_idx = (32 * 64 + 32) * 4;
        for data in [
            etch_icon_data(),
            crate_icon_data(),
            pulse_icon_data(),
            forge_icon_data(),
        ] {
            assert!(data.rgba[corner_idx + 3] < data.rgba[mid_idx + 3]);
        }
    }
}
