use super::{Action, Metric, MetricsPanel, Point, chart};
use crate::{icons::Icon, metric_exports::Kind, shell::Shell};
use eframe::egui;

impl MetricsPanel {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        shell: &Shell,
        heat: bool,
        playing: bool,
    ) -> Option<Action> {
        ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
        let mut action = None;
        let accent = ui.visuals().hyperlink_color;
        let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let fill = ui.visuals().faint_bg_color;
        let widget = &mut ui.visuals_mut().widgets.inactive;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = egui::Stroke::new(1_f32, border);
        ui.horizontal(|ui| {
            let status = shell.tr(
                if playing {
                    "metrics.live"
                } else {
                    "metrics.paused"
                },
                &[],
            );
            let (dot, _) = ui.allocate_exact_size(egui::vec2(7., 7.), egui::Sense::hover());
            let color = if playing {
                Metric::Speed.colour(ui.visuals().dark_mode)
            } else {
                ui.visuals().weak_text_color()
            };
            ui.painter().circle_filled(dot.center(), 3.5, color);
            ui.label(egui::RichText::new(status).size(12.).color(color));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let key = if playing {
                    "metrics.pause"
                } else {
                    "metrics.resume"
                };
                if ui
                    .add_sized(
                        [64., 32.],
                        egui::Button::new(shell.tr(key, &[])).corner_radius(6),
                    )
                    .clicked()
                {
                    action = Some(Action::TogglePlayback);
                }
            });
        });

        ui.horizontal(|ui| {
            let count = self.included.iter().filter(|&&included| included).count();
            let roads = if count == self.included.len() && count > 1 {
                shell.tr("metrics.allRoads", &[("count", &count.to_string())])
            } else {
                shell.tr(
                    "metrics.roadCount",
                    &[
                        ("count", &count.to_string()),
                        ("total", &self.included.len().to_string()),
                    ],
                )
            };
            let width = ui.available_width() - 38.;
            if ui
                .add_sized([width, 32.], tool_button(ui, Icon::Road, &roads))
                .on_hover_ui(|ui| crate::tooltip::title(ui, &shell.tr("metrics.selectRoads", &[])))
                .clicked()
            {
                action = Some(Action::Checklist);
            }
            let label = shell.tr("metrics.definitions", &[]);
            let response = ui.add_sized(
                [32., 32.],
                egui::Button::image(Icon::About.image(ui.ctx()).tint(accent))
                    .corner_radius(6)
                    .selected(self.show_definitions),
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    ui.is_enabled(),
                    self.show_definitions,
                    &label,
                )
            });
            if response
                .on_hover_ui(|ui| crate::tooltip::title(ui, &label))
                .clicked()
            {
                self.show_definitions = !self.show_definitions;
            }
        });
        let latest = self.history.last().copied();
        if self.show_definitions {
            egui::Window::new(shell.tr("metrics.definitions", &[]))
                .id(egui::Id::new("metric-definitions"))
                .default_width(360.)
                .resizable(false)
                .open(&mut self.show_definitions)
                .show(ui.ctx(), |ui| {
                    if let Some(point) = latest {
                        let status = point.status();
                        ui.strong(shell.tr(status.key(), &[]));
                        ui.label(shell.tr(status.observation_key(), &[]));
                        ui.separator();
                    }
                    for metric in Metric::ALL {
                        ui.strong(shell.tr(metric.key(), &[]));
                        ui.label(shell.tr(metric.labels().2, &[]));
                    }
                });
        }
        let points = self.live();
        ui.label(
            egui::RichText::new(shell.tr("metrics.focusHint", &[]))
                .size(10.)
                .strong()
                .weak(),
        );
        let mut focused = self.focused;
        for (row, metrics) in Metric::ALL.chunks(3).enumerate() {
            ui.horizontal(|ui| {
                let gap = ui.spacing().item_spacing.x;
                let width = (ui.available_width() + gap) / metrics.len() as f32 - gap;
                let size = egui::vec2(width, if row == 0 { 56. } else { 44. });
                for &metric in metrics {
                    if metric_card(ui, shell, metric, size, latest, focused == metric) {
                        focused = metric;
                        ui.ctx().request_repaint();
                    }
                }
            });
        }

        let height = ui.ctx().content_rect().height();
        let large_plot = (height * 0.14).clamp(68., 126.);
        let small_plot = (height * 0.0875).clamp(45., 80.);
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1_f32, border))
            .corner_radius(6)
            .inner_margin(6)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                metric_chart(ui, shell, points, focused, large_plot, true);
            });
        let mut small = Metric::ALL.into_iter().filter(|&metric| metric != focused);
        for _ in 0..2 {
            ui.columns(2, |columns| {
                for (column, metric) in columns.iter_mut().zip(small.by_ref()) {
                    metric_chart(column, shell, points, metric, small_plot, false);
                }
            });
        }
        history_caption(ui, shell, points);
        self.focused = focused;
        self.show_tools(ui, shell, heat).or(action)
    }

    fn show_tools(&mut self, ui: &mut egui::Ui, shell: &Shell, mut heat: bool) -> Option<Action> {
        let mut action = None;
        let accent = ui.visuals().hyperlink_color;
        let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let fill = ui.visuals().faint_bg_color;
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(Icon::Constructor.image(ui.ctx()).tint(accent));
            ui.strong(shell.tr("metrics.tools", &[]));
        });
        let heat_label = shell.tr("metrics.heatColors", &[]);
        let heat_toggle = egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1_f32, border))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(26.);
                    ui.add(Icon::Heat.image(ui.ctx()).tint(accent));
                    let label = ui.add(egui::Label::new(heat_label).sense(egui::Sense::click()));
                    let toggle = ui
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.checkbox(&mut heat, "").labelled_by(label.id)
                        })
                        .inner;
                    if label.clicked() {
                        heat = !heat;
                    }
                    label.clicked() || toggle.changed()
                })
                .inner
            })
            .inner;
        if heat_toggle {
            action = Some(Action::VehicleHeat(heat));
        }
        if heat {
            ui.label(egui::RichText::new(shell.tr("heatmap.legend", &[])).small());
        }
        if full_button(ui, Icon::Constructor, &shell.tr("metrics.openHeatmap", &[])).clicked() {
            action = Some(Action::Heatmap);
        }
        let key = if self.picking {
            "metrics.finishPicking"
        } else {
            "metrics.chooseOnMap"
        };
        if ui
            .add_sized(
                [ui.available_width(), 36.],
                tool_button(ui, Icon::MapPin, &shell.tr(key, &[])).selected(self.picking),
            )
            .clicked()
        {
            action = Some(Action::Map);
        }
        if self.picking {
            ui.label(shell.tr("metrics.pickHint", &[]));
        }
        let arrow = if self.show_exports {
            Icon::Collapse
        } else {
            Icon::Expand
        };
        let response = ui.add_sized(
            [ui.available_width(), 36.],
            egui::Button::new((
                Icon::Download.image(ui.ctx()).tint(accent),
                shell.tr("metrics.exportTools", &[]),
                egui::Atom::grow(),
                arrow.image(ui.ctx()).tint(accent),
            ))
            .corner_radius(6),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::CollapsingHeader,
                ui.is_enabled(),
                self.show_exports,
                shell.tr("metrics.exportTools", &[]),
            )
        });
        if response.clicked() {
            self.show_exports = !self.show_exports;
        }
        if self.show_exports {
            let can_export = !self.exporting && !self.history.is_empty();
            ui.add_enabled_ui(can_export, |ui| {
                for kind in [Kind::Csv, Kind::Json, Kind::Images, Kind::Complete] {
                    if full_button(ui, Icon::Download, &shell.tr(kind.key(), &[])).clicked() {
                        action = Some(Action::Export(kind));
                    }
                }
            });
        }
        if let Some(progress) = self.export_progress {
            progress.show(ui, shell);
        } else if self.exporting {
            ui.label(shell.tr("metrics.export.busy", &[]));
        }
        if full_button(ui, Icon::OpenFile, &shell.tr("metrics.analyzeFile", &[])).clicked() {
            action = Some(Action::Analyzer);
        }
        action
    }
}

impl Metric {
    fn labels(self) -> (&'static str, &'static str, &'static str, Icon) {
        match self {
            Self::Density => (
                "metrics.card.density",
                "metrics.chart.density",
                "metrics.help.density",
                Icon::Occupancy,
            ),
            Self::NetChange => (
                "metrics.card.netChange",
                "metrics.chart.netChange",
                "metrics.help.netChange",
                Icon::NetChange,
            ),
            Self::Speed => (
                "metrics.card.speed",
                "metrics.chart.speed",
                "metrics.help.speed",
                Icon::Moving,
            ),
            Self::Throughput => (
                "metrics.card.throughput",
                "metrics.chart.throughput",
                "metrics.help.throughput",
                Icon::Flow,
            ),
            Self::Entropy => (
                "metrics.card.entropy",
                "metrics.chart.entropy",
                "metrics.help.entropy",
                Icon::Entropy,
            ),
        }
    }
}

fn metric_card(
    ui: &mut egui::Ui,
    shell: &Shell,
    metric: Metric,
    size: egui::Vec2,
    latest: Option<Point>,
    selected: bool,
) -> bool {
    let (name, title, help, icon) = metric.labels();
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.visuals();
    let hue = metric.colour(visuals.dark_mode);
    let base = visuals.faint_bg_color;
    let hovered = response.hovered() || response.has_focus();
    let fill = if selected {
        base.lerp_to_gamma(visuals.hyperlink_color, 0.22)
    } else if hovered {
        base.lerp_to_gamma(visuals.hyperlink_color, 0.10)
    } else {
        base
    };
    let color = crate::contrast::against(hue, &[fill], crate::contrast::TEXT);
    let edge = if selected || hovered {
        hue
    } else {
        visuals.widgets.noninteractive.bg_stroke.color
    };
    let edge =
        crate::contrast::against(edge, &[fill, visuals.window_fill], crate::contrast::GRAPHIC);
    let value = latest.map_or_else(|| "—".into(), |point| metric.formatted(point));
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Button,
            ui.is_enabled(),
            selected,
            format!("{}: {value}", shell.tr(title, &[])),
        )
    });
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        5.,
        fill,
        egui::Stroke::new(
            if selected || response.has_focus() {
                2.
            } else {
                1_f32
            },
            edge,
        ),
        egui::StrokeKind::Inside,
    );
    let name_color =
        crate::contrast::against(visuals.weak_text_color(), &[fill], crate::contrast::TEXT);
    let name = painter.layout(
        shell.tr(name, &[]),
        egui::FontId::proportional(10.5),
        name_color,
        size.x - 25.,
    );
    let mut font = crate::shell::section_font(ui.ctx());
    font.size = 15.;
    let mut value = painter.layout_no_wrap(value, font.clone(), color);
    if value.size().x > size.x - 14. {
        font.size *= (size.x - 14.) / value.size().x;
        value = painter.layout_no_wrap(value.text().to_owned(), font, color);
    }
    let x = rect.left() + 7.;
    let y = rect.center().y - (name.size().y + value.size().y + 2.) * 0.5;
    icon.image(ui.ctx()).tint(color).paint_at(
        ui,
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(12., 12.)),
    );
    let value_y = y + name.size().y + 2.;
    painter.galley(egui::pos2(x + 16., y), name, name_color);
    painter.galley(egui::pos2(x, value_y), value, color);
    response
        .on_hover_ui(|ui| {
            crate::tooltip::card(ui, &shell.tr(metric.key(), &[]), &shell.tr(help, &[]))
        })
        .clicked()
}

fn metric_chart(
    ui: &mut egui::Ui,
    shell: &Shell,
    points: &[Point],
    metric: Metric,
    height: f32,
    focused: bool,
) {
    let title = shell.tr(metric.labels().1, &[]);
    let text = egui::RichText::new(&title);
    let text = if focused {
        text.size(13.).strong().color(crate::contrast::ui_text(
            metric.colour(ui.visuals().dark_mode),
            ui.visuals(),
        ))
    } else {
        text.size(11.).weak()
    };
    ui.add(egui::Label::new(text).truncate())
        .on_hover_ui(|ui| crate::tooltip::card(ui, &title, &shell.tr(metric.axis_key(), &[])));
    chart::show(ui, points, metric, shell, height);
}

fn history_caption(ui: &mut egui::Ui, shell: &Shell, points: &[Point]) {
    let [Some(first), Some(last)] = [points.first(), points.last()] else {
        ui.label(
            egui::RichText::new(shell.tr("metrics.noData", &[]))
                .size(11.)
                .weak(),
        );
        return;
    };
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 15.), egui::Sense::hover());
    let painter = ui.painter();
    let color = ui.visuals().weak_text_color();
    let font = egui::FontId::proportional(10.);
    let time = shell.tr("metrics.axis.time", &[]);
    let caption = if rect.width() >= 265. {
        shell.tr("metrics.window", &[("count", &points.len().to_string())])
    } else {
        time.clone()
    };
    for (anchor, align, label) in [
        (
            rect.left_center(),
            egui::Align2::LEFT_CENTER,
            first.clock.numeric(),
        ),
        (rect.center(), egui::Align2::CENTER_CENTER, caption),
        (
            rect.right_center(),
            egui::Align2::RIGHT_CENTER,
            last.clock.numeric(),
        ),
    ] {
        painter.text(anchor, align, label, font.clone(), color);
    }
    let status = last.status();
    response.on_hover_ui(|ui| {
        let detail = format!(
            "{}\n{}",
            shell.tr(status.key(), &[]),
            shell.tr(status.observation_key(), &[])
        );
        crate::tooltip::card(ui, &time, &detail);
    });
}

fn tool_button<'a>(ui: &egui::Ui, icon: Icon, label: &'a str) -> egui::Button<'a> {
    egui::Button::new((
        icon.image(ui.ctx()).tint(ui.visuals().hyperlink_color),
        label,
        egui::Atom::grow(),
    ))
    .corner_radius(6)
    .wrap()
}

fn full_button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    ui.add_sized([ui.available_width(), 36.], tool_button(ui, icon, label))
}
