use super::{ControlPanel, PanelAction};
use crate::{buildings::Tool, icons::Icon, shell::Shell};
use eframe::egui::{self, Color32, Rect, Stroke, pos2, vec2};

impl ControlPanel<'_> {
    pub(super) fn show_tools(&mut self, ui: &mut egui::Ui, shell: &Shell) -> Option<PanelAction> {
        let palette = Palette::new(ui.visuals());
        let mut action = None;
        ui.spacing_mut().item_spacing.y = 10.;

        palette.group(ui, Icon::Road, shell.tr("tools.streets", &[]), |ui| {
            ui.add_enabled_ui(self.map.is_some(), |ui| {
                let roundabout = self
                    .map
                    .as_ref()
                    .is_some_and(|map| map.roundabout_drawing());
                let street = self.map.as_ref().is_some_and(|map| map.drawing()) && !roundabout;
                let [draw_street, draw_roundabout] = palette.tiles(
                    ui,
                    shell,
                    [
                        (Icon::Road, "tools.street", street),
                        (Icon::Roundabout, "tools.roundabout", roundabout),
                    ],
                );
                if let Some(map) = &mut self.map {
                    if draw_street {
                        map.set_drawing(!street);
                    }
                    if draw_roundabout {
                        map.set_roundabout_drawing(!roundabout);
                    }
                }
            });
            if palette.button(
                ui,
                Icon::Connection,
                &shell.tr("tools.connect", &[]),
                Layout::Centered,
                self.tool_status.connecting,
            ) {
                action = Some(PanelAction::Connection);
            }
        });

        palette.group(
            ui,
            Icon::RectangleBuilding,
            shell.tr("tools.buildings", &[]),
            |ui| {
                let [rectangle, polygon] = palette.tiles(
                    ui,
                    shell,
                    [
                        (
                            Icon::RectangleBuilding,
                            "tools.rectangle",
                            self.tool_status.building == Some(Tool::Rectangle),
                        ),
                        (
                            Icon::PolygonBuilding,
                            "tools.polygon",
                            self.tool_status.building == Some(Tool::Polygon),
                        ),
                    ],
                );
                if rectangle {
                    action = Some(PanelAction::BuildingTool(Tool::Rectangle));
                }
                if polygon {
                    action = Some(PanelAction::BuildingTool(Tool::Polygon));
                }
                if palette.button(
                    ui,
                    Icon::BuildingImage,
                    &shell.tr("tools.image", &[]),
                    Layout::Centered,
                    self.tool_status.building == Some(Tool::Image),
                ) {
                    action = Some(PanelAction::UploadBuildingImage);
                }
            },
        );

        palette.disclosure(
            ui,
            ("tools.display", false),
            Icon::Eye,
            &shell.tr("tools.display", &[]),
            |ui| {
                egui::Frame::new()
                    .fill(palette.card)
                    .stroke(Stroke::new(1_f32, palette.card_edge))
                    .corner_radius(7)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        self.labels.show_tools(ui, shell);
                        ui.spacing_mut().interact_size.y = 25.;
                        if let Some(connections) = &mut self.connections {
                            connections.show_toggle(ui, shell);
                        }
                    });
            },
        );
        palette.disclosure(
            ui,
            ("tools.simulation", false),
            Icon::Time,
            &shell.tr("tools.simulation", &[]),
            |ui| {
                for (icon, key, command) in [
                    (Icon::Time, "tools.time", PanelAction::ScenarioTime),
                    (Icon::Metrics, "tools.profiles", PanelAction::Profiles),
                ] {
                    if palette.button(ui, icon, &shell.tr(key, &[]), Layout::Row, false) {
                        action = Some(command);
                    }
                }
            },
        );
        ui.add_enabled_ui(self.files_ready, |ui| {
            if palette.button(
                ui,
                Icon::Download,
                &shell.tr("tools.png", &[]),
                Layout::Row,
                false,
            ) {
                action = Some(PanelAction::Screenshot);
            }
        });
        palette.disclosure(
            ui,
            ("tools.advanced", false),
            Icon::Settings,
            &shell.tr("tools.advanced", &[]),
            |ui| {
                ui.spacing_mut().interact_size.y = 28.;
                let mut profiler = self.tool_status.profiler;
                if ui
                    .checkbox(&mut profiler, shell.tr("shell.profiler", &[]))
                    .changed()
                {
                    action = Some(PanelAction::Profiler(profiler));
                }
            },
        );
        action
    }
}

#[derive(Clone, Copy)]
pub(super) enum Layout {
    Tile(f32),
    Centered,
    Row,
    Disclosure(bool),
}

pub(super) struct Palette {
    card: Color32,
    button: Color32,
    edge: Color32,
    card_edge: Color32,
    accent: Color32,
}

impl Palette {
    pub(super) fn new(visuals: &egui::Visuals) -> Self {
        let background = visuals.panel_fill;
        let border = visuals.window_stroke.color;
        Self {
            card: background.lerp_to_gamma(visuals.window_fill, 0.6),
            button: background.lerp_to_gamma(visuals.widgets.inactive.bg_fill, 0.65),
            edge: background.lerp_to_gamma(border, 0.74),
            card_edge: background.lerp_to_gamma(border, 0.5),
            accent: visuals
                .hyperlink_color
                .lerp_to_gamma(visuals.text_color(), 0.6),
        }
    }

    pub(super) fn card(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.card)
            .stroke(Stroke::new(1_f32, self.card_edge))
            .corner_radius(7)
            .inner_margin(8)
    }

    fn group(
        &self,
        ui: &mut egui::Ui,
        icon: Icon,
        title: String,
        contents: impl FnOnce(&mut egui::Ui),
    ) {
        self.card().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                let muted = ui.visuals().weak_text_color();
                ui.add(
                    icon.image(ui.ctx())
                        .fit_to_exact_size(vec2(13., 13.))
                        .tint(muted),
                );
                let mut font = crate::shell::section_font(ui.ctx());
                font.size = 11.;
                let mut caption = egui::text::LayoutJob::default();
                caption.append(
                    &title.to_uppercase(),
                    0.,
                    egui::TextFormat {
                        font_id: font,
                        color: muted,
                        extra_letter_spacing: 0.65,
                        ..Default::default()
                    },
                );
                ui.label(caption);
            });
            ui.add_space(2.);
            contents(ui);
        });
    }

    fn tiles(&self, ui: &mut egui::Ui, shell: &Shell, tiles: [(Icon, &str, bool); 2]) -> [bool; 2] {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let width = (ui.available_width() - 5.) / 2.;
            tiles.map(|(icon, key, selected)| {
                self.button(ui, icon, &shell.tr(key, &[]), Layout::Tile(width), selected)
            })
        })
        .inner
    }

    pub(super) fn disclosure(
        &self,
        ui: &mut egui::Ui,
        (key, default_open): (&str, bool),
        icon: Icon,
        title: &str,
        contents: impl FnOnce(&mut egui::Ui),
    ) {
        let id = ui.make_persistent_id(key);
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            default_open,
        );
        egui::Frame::new()
            .fill(self.card)
            .stroke(Stroke::new(1_f32, self.edge))
            .corner_radius(7)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                if self.button(ui, icon, title, Layout::Disclosure(state.is_open()), false) {
                    state.toggle(ui);
                    state.store(ui.ctx());
                }
                if state.is_open() {
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 7,
                            right: 7,
                            top: 4,
                            bottom: 7,
                        })
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 5.;
                            contents(ui);
                        });
                }
            });
    }

    pub(super) fn button(
        &self,
        ui: &mut egui::Ui,
        icon: Icon,
        text: &str,
        layout: Layout,
        selected: bool,
    ) -> bool {
        let width = match layout {
            Layout::Tile(width) => width,
            _ => ui.available_width(),
        };
        let (height, icon_size, font_size, text_width) = match layout {
            Layout::Tile(_) => (62., 29., 12., width - 8.),
            Layout::Centered => (36., 21., 12., width - 43.),
            Layout::Row => (34., 16., 13., width - 39.),
            Layout::Disclosure(_) => (32., 16., 13., width - 57.),
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), egui::Sense::click());
        response.widget_info(|| match layout {
            Layout::Disclosure(open) => egui::WidgetInfo::selected(
                egui::WidgetType::CollapsingHeader,
                response.enabled(),
                open,
                text,
            ),
            _ => egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                response.enabled(),
                selected,
                text,
            ),
        });

        if ui.is_rect_visible(rect) {
            let visuals = ui.visuals();
            let painter = ui.painter();
            let disclosure = matches!(layout, Layout::Disclosure(_));
            let base = if disclosure { self.card } else { self.button };
            let fill = if response.is_pointer_button_down_on() {
                visuals.widgets.active.bg_fill
            } else if selected {
                base.lerp_to_gamma(self.accent, 0.17)
            } else {
                base
            };
            let edge = if selected || response.hovered() || response.has_focus() {
                self.accent
            } else {
                self.edge
            };
            let edge = crate::contrast::against(edge, &[fill, self.card], crate::contrast::GRAPHIC);
            let text_color =
                crate::contrast::against(visuals.text_color(), &[fill], crate::contrast::TEXT);
            if !disclosure
                || response.hovered()
                || response.has_focus()
                || response.is_pointer_button_down_on()
            {
                painter.rect(
                    rect,
                    6,
                    fill,
                    Stroke::new(
                        if selected || response.has_focus() {
                            2.
                        } else {
                            1_f32
                        },
                        edge,
                    ),
                    egui::StrokeKind::Inside,
                );
            }

            let mut font = egui::TextStyle::Button.resolve(ui.style());
            font.size = font_size;
            let mut label =
                egui::text::LayoutJob::simple(text.into(), font, text_color, text_width);
            if matches!(layout, Layout::Tile(_)) {
                label.halign = egui::Align::Center;
                label.wrap.max_rows = 2;
            }
            let galley = painter.layout_job(label);
            let (icon_center, text_pos) = match layout {
                Layout::Tile(_) => (
                    pos2(rect.center().x, rect.top() + 20.),
                    pos2(
                        rect.center().x - galley.rect.center().x,
                        rect.top() + 37. - (galley.size().y - 16.).max(0.) / 2.,
                    ),
                ),
                Layout::Centered => {
                    let left = rect.center().x - (icon_size + 7. + galley.size().x) / 2.;
                    (
                        pos2(left + icon_size / 2., rect.center().y),
                        pos2(
                            left + icon_size + 7.,
                            rect.center().y - galley.size().y / 2.,
                        ),
                    )
                }
                Layout::Row | Layout::Disclosure(_) => (
                    pos2(rect.left() + 17., rect.center().y),
                    pos2(rect.left() + 32., rect.center().y - galley.size().y / 2.),
                ),
            };
            let icon_tint = if disclosure {
                text_color
            } else {
                crate::contrast::against(self.accent, &[fill], crate::contrast::GRAPHIC)
            };
            icon.image(ui.ctx()).tint(icon_tint).paint_at(
                ui,
                Rect::from_center_size(icon_center, vec2(icon_size, icon_size)),
            );
            painter.galley(text_pos, galley, text_color);
            if let Layout::Disclosure(open) = layout {
                let arrow = if open { Icon::Collapse } else { Icon::Expand };
                arrow
                    .image(ui.ctx())
                    .tint(visuals.weak_text_color())
                    .paint_at(
                        ui,
                        Rect::from_center_size(
                            pos2(rect.right() - 15., rect.center().y),
                            vec2(14., 14.),
                        ),
                    );
            }
        }
        response.clicked()
    }
}
