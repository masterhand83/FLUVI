//! Editor overlays must remain visible over both map colors and imported images.
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, vec2};

pub(crate) fn strokes(width: f32, color: Color32) -> [Stroke; 2] {
    [
        Stroke::new(width + 3., Color32::BLACK),
        Stroke::new(width, color),
    ]
}

pub(crate) fn segment(painter: &Painter, points: [Pos2; 2], width: f32, color: Color32) {
    for stroke in strokes(width, color) {
        painter.line_segment(points, stroke);
    }
}

pub(crate) fn marker(painter: &Painter, position: Pos2, radius: f32, color: Color32) {
    painter.circle(position, radius, color, Stroke::new(2_f32, Color32::BLACK));
}

pub fn label(
    painter: &Painter,
    position: Pos2,
    align: Align2,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
) {
    let color = crate::contrast::against(color, &[Color32::BLACK], crate::contrast::TEXT);
    let galley = painter.layout_no_wrap(text.into(), font, color);
    let rect = align.anchor_size(position, galley.size());
    painter.rect_filled(
        Rect::from_min_max(rect.min - vec2(4., 2.), rect.max + vec2(4., 2.)),
        3.,
        Color32::BLACK,
    );
    painter.galley(rect.min, galley, color);
}
