use crate::{icons::Icon, shell::Shell};
use ca_core::disruptions::Disruption;
use eframe::egui::{self, Color32, FontId, Rect, Stroke, StrokeKind, pos2, vec2};

pub(super) fn surface(visuals: &egui::Visuals) -> Color32 {
    visuals.window_fill.lerp_to_gamma(visuals.panel_fill, 0.2)
}

pub(super) fn border(visuals: &egui::Visuals) -> Color32 {
    crate::contrast::against(
        visuals.window_stroke.color,
        &[surface(visuals), visuals.panel_fill],
        crate::contrast::GRAPHIC,
    )
}

pub(super) fn accent(visuals: &egui::Visuals) -> Color32 {
    visuals
        .hyperlink_color
        .lerp_to_gamma(visuals.text_color(), 0.42)
}

pub(super) fn style(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = 10.;
    ui.spacing_mut().button_padding = vec2(8., 5.);
    let visuals = ui.visuals_mut();
    let fill = surface(visuals);
    let edge = border(visuals);
    let focus = accent(visuals);
    for (widget, stroke, width) in [
        (&mut visuals.widgets.inactive, edge, 1.),
        (&mut visuals.widgets.hovered, focus, 1_f32),
        (&mut visuals.widgets.active, focus, 2.),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(width, stroke);
        widget.expansion = 0.;
        widget.corner_radius = 7.into();
    }
}

pub(super) fn heading(ui: &mut egui::Ui, title: String) {
    let mut label = egui::text::LayoutJob::default();
    label.append(
        &title.to_uppercase(),
        0.,
        egui::TextFormat {
            font_id: title_font(ui.ctx(), 10.8),
            color: ui.visuals().weak_text_color(),
            extra_letter_spacing: 0.75,
            ..Default::default()
        },
    );
    ui.add(egui::Label::new(label).wrap());
}

pub(super) fn title_font(ctx: &egui::Context, size: f32) -> FontId {
    let mut font = crate::shell::section_font(ctx);
    font.size = size;
    font
}

pub(super) fn hint(ui: &mut egui::Ui, text: String) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(12.2).weak()).wrap());
}

pub(super) fn action(ui: &mut egui::Ui, button: egui::Button<'_>, height: f32) -> egui::Response {
    ui.add_sized(
        [ui.available_width(), height],
        button.corner_radius(7).wrap(),
    )
}

pub(super) fn brush_status(ui: &mut egui::Ui, shell: &Shell, mode: Option<Disruption>) -> bool {
    let (title, help) = if let Some(mode) = mode {
        let brush = shell.tr(super::texture_key(mode), &[]);
        (
            shell.tr("scenarios.brushOn", &[("brush", &brush)]),
            "scenarios.brushHelp",
        )
    } else {
        (shell.tr("scenarios.noBrush", &[]), "scenarios.noBrushHelp")
    };
    let highlight = accent(ui.visuals());
    let background = surface(ui.visuals());
    let card = egui::Frame::new()
        .fill(background)
        .inner_margin(egui::Margin::symmetric(8, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(60.);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                let stop = mode.is_some()
                    && ui
                        .add_sized(
                            [44., 31.],
                            egui::Button::new(
                                egui::RichText::new(shell.tr("scenarios.stop", &[])).size(12.),
                            ),
                        )
                        .clicked();
                ui.vertical(|ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(title).font(title_font(ui.ctx(), 12.6)),
                        )
                        .wrap(),
                    );
                    hint(ui, shell.tr(help, &[]));
                });
                stop
            })
            .inner
        });
    let rect = card.response.rect;
    ui.painter().line_segment(
        [
            rect.left_top() + vec2(1., 0.),
            rect.left_bottom() + vec2(1., 0.),
        ],
        Stroke::new(2_f32, border(ui.visuals()).lerp_to_gamma(highlight, 0.45)),
    );
    card.inner
}

pub(super) fn whole_map_header(ui: &mut egui::Ui, shell: &Shell, open: &mut bool) {
    let title = shell.tr("scenarios.wholeMap", &[]);
    let mut label = egui::text::LayoutJob::default();
    label.append(
        &title,
        0.,
        egui::TextFormat::simple(FontId::proportional(15.), ui.visuals().text_color()),
    );
    label.append(
        &format!("\n{}", shell.tr("scenarios.wholeMapHelp", &[])),
        0.,
        egui::TextFormat::simple(FontId::proportional(12.2), ui.visuals().weak_text_color()),
    );
    let arrow = if *open { Icon::Collapse } else { Icon::Expand };
    let response = action(
        ui,
        egui::Button::new((label, egui::Atom::grow(), arrow.image(ui.ctx()))),
        54.,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::CollapsingHeader,
            ui.is_enabled(),
            *open,
            &title,
        )
    });
    if response.clicked() {
        *open = !*open;
    }
}

pub(super) fn accident_field(ui: &mut egui::Ui, text: &mut String, title: String) -> bool {
    ui.spacing_mut().item_spacing.y = 4.;
    let label = ui.label(egui::RichText::new(title).size(12.6).weak());
    ui.add_sized(
        [ui.available_width(), 28.],
        egui::TextEdit::singleline(text),
    )
    .labelled_by(label.id)
    .changed()
}

pub(super) fn percent_control(
    ui: &mut egui::Ui,
    title: String,
    percent: &mut f64,
    min: f64,
    integer: bool,
) -> bool {
    let range = min..=100.;
    let (label, typed) = ui
        .horizontal(|ui| {
            let label_width = (ui.available_width() - 58.).max(1.);
            let label = ui
                .allocate_ui_with_layout(
                    vec2(label_width, 18.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(title).size(12.6).weak()).wrap(),
                        )
                    },
                )
                .inner;
            let typed = ui
                .with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                    ui.spacing_mut().interact_size.y = 18.;
                    ui.spacing_mut().button_padding = vec2(2., 0.);
                    let highlight = accent(ui.visuals());
                    let inactive = &mut ui.visuals_mut().widgets.inactive;
                    inactive.weak_bg_fill = Color32::TRANSPARENT;
                    inactive.bg_stroke = Stroke::NONE;
                    inactive.fg_stroke.color = highlight;
                    ui.add(
                        egui::DragValue::new(percent)
                            .range(range.clone())
                            .suffix("%")
                            .max_decimals(if integer { 0 } else { 3 }),
                    )
                    .labelled_by(label.id)
                    .changed()
                })
                .inner;
            (label.id, typed)
        })
        .inner;
    let moved = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            ui.spacing_mut().slider_rail_height = 7.;
            let highlight = accent(ui.visuals());
            let visuals = ui.visuals_mut();
            visuals.selection.bg_fill = highlight;
            visuals.widgets.inactive.fg_stroke = Stroke::new(2_f32, highlight);
            visuals.widgets.inactive.corner_radius = 3.into();
            let slider = egui::Slider::new(percent, range)
                .show_value(false)
                .trailing_fill(true)
                .handle_shape(egui::style::HandleShape::Circle);
            let slider = if integer { slider.integer() } else { slider };
            ui.add(slider).labelled_by(label).changed()
        })
        .inner;
    moved || typed
}

pub(super) fn brushes(
    ui: &mut egui::Ui,
    shell: &Shell,
    mode: Option<Disruption>,
) -> Option<Disruption> {
    use Disruption::{Cone, Flood, LaneBlock, Pothole, Tree, Worker};
    let brushes = [LaneBlock, Flood, Pothole, Worker, Tree, Cone];
    let gap = 6.;
    let columns = if ui.available_width() < 222. { 2 } else { 3 };
    let width = (ui.available_width() + gap) / columns as f32 - gap;
    let mut clicked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for row in brushes.chunks(columns) {
            ui.horizontal(|ui| {
                let tiles: Vec<_> = row
                    .iter()
                    .map(|&brush| {
                        let name = shell.tr(super::texture_key(brush), &[]);
                        let label = ui.painter().layout(
                            name,
                            FontId::proportional(12.2),
                            ui.visuals().text_color(),
                            width - 8.,
                        );
                        (brush, label)
                    })
                    .collect();
                let height = tiles.iter().fold(74., |height: f32, (_, label)| {
                    height.max(57. + label.size().y)
                });
                for (brush, label) in tiles {
                    let selected = mode == Some(brush);
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(width, height), egui::Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::Button,
                            ui.is_enabled(),
                            selected,
                            label.text(),
                        )
                    });
                    let visuals = ui.visuals();
                    let active = accent(visuals);
                    let fill = if selected {
                        surface(visuals).lerp_to_gamma(active, 0.2)
                    } else {
                        surface(visuals)
                    };
                    let edge = if selected || response.has_focus() || response.hovered() {
                        active
                    } else {
                        border(visuals)
                    };
                    let edge = crate::contrast::against(
                        edge,
                        &[fill, surface(visuals)],
                        crate::contrast::GRAPHIC,
                    );
                    let painter = ui.painter();
                    painter.rect(
                        rect.shrink(0.5),
                        7.,
                        fill,
                        Stroke::new(
                            if selected || response.has_focus() {
                                2.
                            } else {
                                1_f32
                            },
                            edge,
                        ),
                        StrokeKind::Inside,
                    );
                    let preview =
                        Rect::from_min_size(rect.min + vec2(4., 5.), vec2(width - 8., 42.));
                    swatch(ui, preview, brush);
                    painter.galley_with_override_text_color(
                        pos2(
                            rect.center().x - label.size().x * 0.5,
                            preview.bottom() + 5.,
                        ),
                        label,
                        crate::contrast::against(
                            visuals.text_color(),
                            &[fill],
                            crate::contrast::TEXT,
                        ),
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        clicked = Some(brush);
                    }
                }
            });
        }
    });
    clicked
}

fn swatch(ui: &egui::Ui, rect: Rect, brush: Disruption) {
    let p = ui.painter();
    p.rect_filled(rect, 4., Color32::from_rgb(35, 40, 36));
    let road = rect.shrink2(vec2(1., 5.));
    p.rect(
        road,
        0.,
        Color32::from_rgb(37, 41, 43),
        Stroke::new(1_f32, Color32::from_rgb(122, 124, 111)),
        StrokeKind::Inside,
    );
    let ctx = ui.ctx();
    let id = egui::Id::new(("disruption art", brush as u8));
    let cached = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id));
    let texture = cached.unwrap_or_else(|| {
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [ca_gpu::DISRUPTION_ART_SIZE; 2],
            ca_gpu::disruption_art(brush),
        );
        let texture = ctx.load_texture(
            format!("disruption-{brush:?}"),
            image,
            egui::TextureOptions::NEAREST,
        );
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    let size = egui::Vec2::splat(road.height() - 2.);
    egui::Image::new((texture.id(), size))
        .paint_at(ui, Rect::from_center_size(road.center(), size));
}

pub(super) fn rule(
    ui: &mut egui::Ui,
    icon: Icon,
    title: String,
    enabled: &mut bool,
    options: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .inner_margin(10.)
        .corner_radius(7)
        .fill(surface(ui.visuals()))
        .stroke(Stroke::new(1_f32, border(ui.visuals())))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 30.;
                ui.spacing_mut().icon_width = 17.;
                let highlight = accent(ui.visuals());
                let text = ui.visuals().text_color();
                let check_fill = if *enabled {
                    highlight
                } else {
                    ui.visuals().widgets.inactive.bg_fill
                };
                let visuals = ui.visuals_mut();
                for widget in [
                    &mut visuals.widgets.inactive,
                    &mut visuals.widgets.hovered,
                    &mut visuals.widgets.active,
                ] {
                    widget.corner_radius = 2.into();
                    widget.bg_fill = check_fill;
                    if *enabled {
                        widget.fg_stroke.color =
                            crate::contrast::against(text, &[check_fill], crate::contrast::GRAPHIC);
                    }
                }
                let label = egui::RichText::new(title)
                    .font(title_font(ui.ctx(), 15.))
                    .color(text);
                let image = icon
                    .image(ui.ctx())
                    .fit_to_exact_size(vec2(18., 18.))
                    .tint(highlight);
                ui.add(egui::Checkbox::new(enabled, (image, label)));
            });
            if *enabled {
                ui.spacing_mut().item_spacing.y = 6.;
                options(ui);
            }
        });
}
