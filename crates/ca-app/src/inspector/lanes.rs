use super::{Field, Shell, StreetChange};
use ca_core::traffic::{
    Calle, CalleType,
    LaneDirection::{Forward, Reverse},
};
use eframe::egui::{self, Color32, RichText, Ui, vec2};

fn generates(street: &Calle, lane: usize) -> bool {
    street.config().lane_generation_enabled.get(lane) != Some(&Some(false))
}

pub(super) fn hint(shell: &Shell, street: &Calle, field: Field) -> (String, bool) {
    let c = street.config();
    if field == Field::LaneChange {
        if c.tamano < 3 {
            return (shell.tr("streetInspector.tooShort", &[]), true);
        }
        let adjacent =
            (1..c.carriles).any(|i| street.lane_direction(i - 1) == street.lane_direction(i));
        let key = if adjacent {
            "streetInspector.adjacent"
        } else {
            "streetInspector.noAdjacent"
        };
        return (shell.tr(key, &[]), !adjacent);
    }
    if c.tipo != CalleType::Generador {
        return (shell.tr("streetInspector.noGenerator", &[]), true);
    }
    let count = (0..c.carriles).filter(|&i| generates(street, i)).count();
    if count == 0 {
        return (shell.tr("streetInspector.noLanes", &[]), true);
    }
    if c.carriles == 1 {
        return (shell.tr("streetInspector.single", &[]), false);
    }
    (
        shell.tr(
            "streetInspector.enabled",
            &[
                ("count", &count.to_string()),
                ("total", &c.carriles.to_string()),
            ],
        ),
        false,
    )
}

pub(super) fn diagram(
    ui: &mut Ui,
    shell: &Shell,
    street: &Calle,
    ring: bool,
    changes: &mut Vec<StreetChange>,
) {
    let count = street.config().carriles;
    let mut all = false;
    let mut split = false;
    let mut flip = false;
    if !ring {
        ui.columns(3, |cols| {
            for (ui, (key, pressed)) in cols.iter_mut().zip([
                ("streetInspector.all", &mut all),
                ("streetInspector.split", &mut split),
                ("streetInspector.flip", &mut flip),
            ]) {
                if count == 1 && key == "streetInspector.split" {
                    ui.disable();
                }
                *pressed = ui
                    .add_sized(
                        [ui.available_width(), 26.0],
                        egui::Button::new(RichText::new(shell.tr(key, &[])).size(12.0)),
                    )
                    .on_disabled_hover_text(shell.tr("streetInspector.twoRequired", &[]))
                    .clicked();
            }
        });
    }
    let mut widths = [48.0, ui.available_width() - 48.0, 0.0];
    if !ring {
        widths[1] -= 74.0;
        widths[2] = 74.0;
    }
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 16.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (width, key) in widths.into_iter().zip([
                "streetInspector.laneHeader",
                "streetInspector.direction",
                "streetInspector.generate",
            ]) {
                if width > 0.0 {
                    ui.add_sized(
                        [width, 16.0],
                        egui::Label::new(RichText::new(shell.tr(key, &[])).size(11.0)),
                    );
                }
            }
        });
    });
    egui::Frame::new()
        .fill(Color32::from_rgb(76, 86, 106))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(0, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for lane in 0..count {
                let old = street.lane_direction(lane);
                let opposite = if old == Forward { Reverse } else { Forward };
                let row = ui
                    .horizontal(|ui| {
                        ui.add_sized(
                            [widths[0], 29.0],
                            egui::Label::new(
                                RichText::new((lane + 1).to_string())
                                    .color(Color32::WHITE)
                                    .strong(),
                            ),
                        );
                        let key = match (ring, old) {
                            (false, Forward) => "streetInspector.forward",
                            (false, Reverse) => "streetInspector.reverse",
                            (true, Forward) => "roundaboutDrawing.clockwise",
                            (true, Reverse) => "roundaboutDrawing.counterclockwise",
                        };
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(widths[1], 29.0), egui::Sense::click());
                        let label = shell.tr(key, &[]);
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label)
                        });
                        if response.hovered() || response.has_focus() {
                            ui.painter().rect_filled(
                                rect.shrink(2.0),
                                4,
                                Color32::from_white_alpha(30),
                            );
                        }
                        draw_arrow(ui, rect.center(), ring, old == Forward);
                        let clicked = response.on_hover_text(label).clicked();
                        let direction = if clicked || flip {
                            opposite
                        } else if split && lane < count / 2 {
                            Reverse
                        } else if all || split {
                            Forward
                        } else {
                            old
                        };
                        if direction != old {
                            changes.push(StreetChange::Direction { lane, direction });
                        }
                        if !ring {
                            let generator = street.config().tipo == CalleType::Generador;
                            if !generator {
                                ui.disable();
                            }
                            let enabled = generates(street, lane);
                            let (rect, response) =
                                ui.allocate_exact_size(vec2(widths[2], 29.0), egui::Sense::click());
                            let label = shell.tr("streetInspector.generateVehicles", &[]);
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::Checkbox,
                                    generator,
                                    enabled,
                                    &label,
                                )
                            });
                            let center = rect.center();
                            let fill = if enabled {
                                Color32::from_rgb(129, 185, 174)
                            } else {
                                Color32::from_rgb(130, 142, 161)
                            };
                            ui.painter().rect_filled(
                                egui::Rect::from_center_size(center, vec2(34.0, 19.0)),
                                10,
                                fill,
                            );
                            ui.painter().circle_filled(
                                center + vec2(if enabled { 7.5 } else { -7.5 }, 0.0),
                                if response.hovered() || response.has_focus() {
                                    8.5
                                } else {
                                    7.5
                                },
                                Color32::WHITE,
                            );
                            if response
                                .on_hover_text(label)
                                .on_disabled_hover_text(
                                    shell.tr("streetInspector.noGenerator", &[]),
                                )
                                .clicked()
                            {
                                changes.push(StreetChange::LaneGeneration {
                                    lane,
                                    enabled: !enabled,
                                });
                            }
                        }
                    })
                    .response
                    .rect;
                if lane + 1 < count {
                    ui.painter().extend(egui::Shape::dashed_line(
                        &[
                            row.left_bottom() + vec2(4.0, 0.0),
                            row.right_bottom() - vec2(4.0, 0.0),
                        ],
                        egui::Stroke::new(1.0_f32, Color32::from_gray(185)),
                        4.0,
                        3.0,
                    ));
                }
            }
        });
}

fn draw_arrow(ui: &Ui, center: egui::Pos2, ring: bool, forward: bool) {
    let sign = if forward { 1.0 } else { -1.0 };
    let stroke = egui::Stroke::new(1.8_f32, Color32::WHITE);
    let point = |x, y| center + vec2(x * sign, y);
    if ring {
        let points = (0..=24)
            .map(|i| {
                let angle = i as f32 * std::f32::consts::FRAC_PI_2 / 8.0;
                point(8.0 * angle.cos(), 8.0 * angle.sin())
            })
            .collect();
        ui.painter().add(egui::Shape::line(points, stroke));
    } else {
        ui.painter()
            .line_segment([point(-14.0, 0.0), point(13.0, 0.0)], stroke);
    }
    let tip = if ring {
        point(0.0, -8.0)
    } else {
        point(14.0, 0.0)
    };
    for y in [-4.0, 4.0] {
        ui.painter()
            .line_segment([tip, tip + vec2(-4.0 * sign, y)], stroke);
    }
}
