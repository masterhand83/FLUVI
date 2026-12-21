//! The classic single-lane rule, independent of the user's running map.
use super::Translator;
use crate::shell::section_font;
use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

const PREVIEW_SECONDS: f64 = 0.240;

enum Preview {
    Static,
    Moving { started: f64 },
}

pub(super) struct Explorer {
    cells: [bool; 3],
    preview: Option<Preview>,
}

impl Default for Explorer {
    fn default() -> Self {
        Self {
            cells: [true, true, false],
            preview: None,
        }
    }
}

enum Outcome {
    Wait,
    Leave,
    Enter,
    Clear,
}

impl Outcome {
    fn occupied(&self) -> bool {
        matches!(self, Self::Wait | Self::Enter)
    }

    fn explanation(&self) -> &'static str {
        match self {
            Self::Wait => "rule.wait",
            Self::Leave => "rule.leave",
            Self::Enter => "rule.enter",
            Self::Clear => "rule.clear",
        }
    }

    fn movement(&self) -> Option<(usize, usize)> {
        match self {
            Self::Leave => Some((1, 2)),
            Self::Enter => Some((0, 1)),
            Self::Wait | Self::Clear => None,
        }
    }
}

fn result([left, center, right]: [bool; 3]) -> Outcome {
    match (left, center, right) {
        (_, true, true) => Outcome::Wait,
        (_, true, false) => Outcome::Leave,
        (true, false, _) => Outcome::Enter,
        (false, false, _) => Outcome::Clear,
    }
}

fn title(ui: &Ui, text: String, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, section_font(ui.ctx()).family))
}

fn mint(ui: &Ui) -> Color32 {
    let color = if ui.visuals().dark_mode {
        Color32::from_rgb(132, 239, 220)
    } else {
        Color32::from_rgb(0, 105, 95)
    };
    crate::contrast::ui_text(color, ui.visuals())
}

impl Explorer {
    pub(super) fn clear_preview(&mut self) {
        self.preview = None;
    }

    pub(super) fn show(&mut self, ui: &mut Ui, translator: &Translator, reduce_motion: bool) {
        let tr = |key| translator.tr(key, &[]);
        let accent = ui.visuals().hyperlink_color;
        ui.spacing_mut().item_spacing.y = 6.;
        ui.horizontal_wrapped(|ui| {
            ui.label(title(ui, tr("aboutModal.model"), 24.));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(title(ui, tr("rule.title"), 12.).color(accent));
            });
        });
        let mut intro = egui::text::LayoutJob::default();
        for (index, part) in tr("rule.intro").split("**").enumerate() {
            let mut font = if index % 2 == 1 {
                section_font(ui.ctx())
            } else {
                FontId::proportional(15.)
            };
            font.size = 15.;
            let color = ui.visuals().text_color();
            intro.append(
                part,
                0.,
                egui::TextFormat::simple(
                    font,
                    if index % 2 == 1 {
                        color
                    } else {
                        ui.visuals().weak_text_color()
                    },
                ),
            );
        }
        ui.label(intro);
        ui.add_space(2.);
        egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .stroke(ui.visuals().window_stroke)
            .corner_radius(6)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(title(ui, tr("rule.build"), 17.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(tr("rule.reset")).min_size(vec2(60., 30.)))
                            .clicked()
                        {
                            *self = Self::default();
                        }
                    });
                });
                ui.label(RichText::new(tr("rule.hint")).size(12.));
                let preview = ui.button(tr("rule.preview"));
                if preview.clicked() {
                    self.preview = Some(
                        if !reduce_motion
                            && preview.clicked_by(egui::PointerButton::Primary)
                            && result(self.cells).movement().is_some()
                        {
                            let now = ui.input(|input| input.time);
                            match self.preview {
                                Some(Preview::Moving { started })
                                    if now - started < PREVIEW_SECONDS =>
                                {
                                    Preview::Moving { started }
                                }
                                _ => Preview::Moving { started: now },
                            }
                        } else {
                            Preview::Static
                        },
                    );
                }
                ui.add_space(2.);
                self.diagram(ui, translator, reduce_motion);
                ui.add_space(2.);
                let outcome = result(self.cells);
                let state = tr(if outcome.occupied() {
                    "rule.occupied"
                } else {
                    "rule.empty"
                });
                let feedback = egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 11,
                        ..Default::default()
                    })
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.;
                            ui.label(title(ui, format!("{state}."), 14.).color(mint(ui)));
                            ui.label(RichText::new(tr(outcome.explanation())).size(14.));
                        });
                    });
                let rect = feedback.response.rect;
                ui.painter().vline(
                    rect.left() + 1.,
                    rect.y_range(),
                    Stroke::new(3_f32, mint(ui)),
                );
            });
        ui.add_space(2.);
        ui.label(title(ui, tr("rule.patterns"), 19.).color(accent));
        ui.label(RichText::new(tr("rule.legend")).size(12.));
        self.patterns(ui);
        ui.separator();
        ui.collapsing(title(ui, tr("rule.more"), 15.).color(accent), |ui| {
            ui.label(tr("rule.lanes"));
            ui.label(tr("rule.crossings"));
        });
    }

    fn diagram(&mut self, ui: &mut Ui, translator: &Translator, reduce_motion: bool) {
        let width = ui.available_width();
        let scale = (width / 373.).min(1.1);
        let (area, _) = ui.allocate_exact_size(vec2(width, 24. + 67. * scale), Sense::hover());
        let x = area.center().x - 186.5 * scale;
        let tiles = [0., 86., 172., 301.].map(|offset| {
            Rect::from_min_size(
                pos2(x + offset * scale, area.top() + 21.),
                vec2(72., 50.) * scale,
            )
        });
        for (i, (key, rect)) in ["rule.left", "rule.center", "rule.right", "rule.next"]
            .into_iter()
            .zip(tiles)
            .enumerate()
        {
            let label = translator.tr(key, &[]);
            ui.painter().text(
                pos2(rect.center().x, area.top()),
                Align2::CENTER_TOP,
                &label,
                FontId::proportional((12. * scale).clamp(8., 12.)),
                ui.visuals().text_color(),
            );
            let mut hovered = false;
            let occupied = if let Some(cell) = self.cells.get_mut(i) {
                let response = ui.interact(rect, ui.id().with(("rule-cell", i)), Sense::click());
                if response.clicked() {
                    *cell = !*cell;
                    self.preview = None;
                }
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, *cell, &label)
                });
                hovered = response.hovered() || response.has_focus();
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
                *cell
            } else {
                arrow(
                    ui,
                    pos2(rect.left() - 28. * scale, rect.center().y),
                    19. * scale,
                );
                result(self.cells).occupied()
            };
            tile(ui, rect, i, occupied, hovered);
        }
        if let Some(preview) = &self.preview {
            self.paint_preview(ui, &tiles, scale, preview, reduce_motion);
        }
    }

    fn paint_preview(
        &self,
        ui: &Ui,
        tiles: &[Rect; 4],
        scale: f32,
        preview: &Preview,
        reduce_motion: bool,
    ) {
        let outline = |index: usize| {
            ui.painter().rect_stroke(
                tiles[index].shrink(3. * scale),
                2,
                Stroke::new(2. * scale, mint(ui)),
                StrokeKind::Inside,
            );
        };
        let Some((from, to)) = result(self.cells).movement() else {
            outline(1);
            return;
        };
        outline(from);
        outline(to);
        if let Preview::Moving { started } = preview
            && !reduce_motion
        {
            let elapsed = ui.input(|input| input.time) - started;
            if elapsed < PREVIEW_SECONDS {
                ui.ctx().request_repaint();
            }
            let progress = crate::animation::ease_out((elapsed / PREVIEW_SECONDS) as f32);
            let x = egui::lerp(tiles[from].center().x..=tiles[to].center().x, progress);
            let y = tiles[from].bottom() + 9. * scale;
            car(ui, pos2(x, y), 24. * scale);
        }
    }

    fn patterns(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let columns = if width >= 430. {
            4
        } else if width >= 215. {
            2
        } else {
            1
        };
        let pitch = (width + 6.) / columns as f32;
        let (area, _) =
            ui.allocate_exact_size(vec2(width, 40. * (8 / columns) as f32 - 6.), Sense::hover());
        for index in 0..8 {
            let n = 7 - index;
            let cells = [n & 4 != 0, n & 2 != 0, n & 1 != 0];
            let next = result(cells).occupied();
            let pos = area.min
                + vec2(
                    (index % columns) as f32 * pitch,
                    (index / columns) as f32 * 40.,
                );
            let rect = Rect::from_min_size(pos, vec2(pitch - 6., 34.));
            let response = ui.interact(rect, ui.id().with(("rule-case", n)), Sense::click());
            if response.clicked() {
                self.cells = cells;
                self.clear_preview();
                ui.ctx().request_repaint();
            }
            let selected = cells == self.cells;
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    selected,
                    format!("{n:03b} → {}", u8::from(next)),
                )
            });
            let hovered = response.hovered() || response.has_focus();
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let v = ui.visuals();
            let fill = if hovered {
                v.widgets.hovered.bg_fill
            } else if selected {
                v.selection.bg_fill
            } else {
                v.extreme_bg_color
            };
            let border = if selected || hovered {
                Stroke::new(1_f32, v.hyperlink_color)
            } else {
                v.window_stroke
            };
            ui.painter().rect(rect, 4, fill, border, StrokeKind::Inside);
            let start = rect.center() - vec2(47., 0.);
            for (i, occupied) in cells.into_iter().chain([next]).enumerate() {
                let center = start + vec2([9., 29., 49., 85.][i], 0.);
                tile(
                    ui,
                    Rect::from_center_size(center, vec2(18., 16.)),
                    i,
                    occupied,
                    false,
                );
            }
            arrow(ui, start + vec2(67., 0.), 10.);
        }
    }
}

fn arrow(ui: &Ui, center: egui::Pos2, width: f32) {
    let half = vec2(width / 2., 0.);
    ui.painter().arrow(
        center - half,
        2. * half,
        Stroke::new(1.4_f32, ui.visuals().hyperlink_color),
    );
}

fn tile(ui: &Ui, rect: Rect, index: usize, occupied: bool, hovered: bool) {
    let v = ui.visuals();
    let mut border = match index {
        1 => Stroke::new(2_f32, v.hyperlink_color),
        3 => Stroke::new(1_f32, mint(ui)),
        _ => v.window_stroke,
    };
    let mut fill = if hovered {
        v.widgets.hovered.bg_fill
    } else {
        v.widgets.inactive.bg_fill
    };
    if matches!(index, 1 | 3) {
        fill = fill.lerp_to_gamma(border.color, 0.1);
    }
    border.color = crate::contrast::against(border.color, &[fill], crate::contrast::GRAPHIC);
    let p = ui.painter();
    p.rect(rect, 3, fill, border, StrokeKind::Inside);
    let center = rect.center();
    let w = rect.width() * 0.74;
    if !occupied {
        let d = vec2(w * 0.19, 0.);
        p.line_segment(
            [center - d, center + d],
            Stroke::new(2_f32, v.weak_text_color()),
        );
        return;
    }
    car(ui, center, w);
}

fn car(ui: &Ui, center: egui::Pos2, w: f32) {
    let p = ui.painter();
    let body = Rect::from_center_size(center, vec2(w, w * 0.45));
    p.rect_filled(body, w * 0.13, mint(ui));
    let glass = if ui.visuals().dark_mode {
        Color32::from_rgb(22, 65, 83)
    } else {
        Color32::WHITE
    };
    for side in [-1., 1.] {
        let window = |x, y| center + vec2(x * side - 0.05, y) * w;
        p.add(egui::Shape::convex_polygon(
            vec![
                window(0.16, -0.11),
                window(0.29, -0.16),
                window(0.29, 0.16),
                window(0.16, 0.11),
            ],
            glass,
            Stroke::NONE,
        ));
        p.line_segment(
            [window(-0.15, 0.16 * side), window(0.15, 0.16 * side)],
            Stroke::new(w * 0.035, glass),
        );
        let lights = vec2(w * 0.055, w * 0.1);
        let y = center.y + side * w * 0.11;
        p.rect_filled(
            Rect::from_center_size(pos2(body.left(), y), lights),
            1,
            Color32::LIGHT_RED,
        );
        p.rect_filled(
            Rect::from_center_size(pos2(body.right() - w * 0.05, y), lights),
            1,
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_neighborhoods_encode_rule_184() {
        let mut rule = 0_u8;
        for n in 0..8 {
            let occupied = result([n & 4 != 0, n & 2 != 0, n & 1 != 0]).occupied();
            rule |= u8::from(occupied) << n;
        }
        assert_eq!(rule, 184);
    }
}
