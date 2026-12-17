//! Non-transport tools live in their control-panel sections.
mod constructor;
mod tools;

use crate::{
    connections::ConnectionOverlays, map::MapInteraction, shell::Shell,
    transport::TransportControls,
};
use ca_core::map_json::MapDocument;
use eframe::egui;

pub enum PanelAction {
    Background(ca_core::map_background::MapBackground),
    ReferenceImage,
    Screenshot,
    Metrics(crate::metrics::Action),
    Scenario(crate::scenarios::ScenarioCommand),
    BuildingTool(crate::buildings::Tool),
    UploadBuildingImage,
    ScenarioTime,
    Profiles,
    Connection,
    SavedConnection(crate::connections::SavedConnectionAction),
    Open,
    Save,
    New,
    Profiler(bool),
}

pub struct ControlPanel<'a> {
    pub labels: &'a mut crate::labels::Labels,
    pub vehicle_heat: bool,
    pub metrics: &'a mut crate::metrics::MetricsPanel,
    pub document: &'a MapDocument,
    pub map: Option<&'a mut MapInteraction>,
    pub connections: Option<&'a mut ConnectionOverlays>,
    pub saved_connections: &'a mut crate::connections::SavedConnections,
    pub transport: &'a mut TransportControls,
    pub scenarios: &'a mut crate::scenarios::ScenarioControls,
    pub tool_status: ToolStatus,
    pub enabled: bool,
    pub files_ready: bool,
}

#[derive(Default)]
pub struct ToolStatus {
    pub building: Option<crate::buildings::Tool>,
    pub connecting: bool,
    pub profiler: bool,
}

impl ControlPanel<'_> {
    pub fn show(self, ctx: &egui::Context, shell: &mut Shell) -> Option<PanelAction> {
        let clock = self.document.time().clock;
        self.show_at(ctx, shell, clock)
    }

    pub fn show_at(
        mut self,
        ctx: &egui::Context,
        shell: &mut Shell,
        clock: ca_core::virtual_time::Clock,
    ) -> Option<PanelAction> {
        let mut action = None;
        let mut appearance = shell.road_appearance;
        shell.sidebar_with(ctx, |section, ui, shell| {
            ui.add_enabled_ui(
                self.enabled
                    && (section == "scenarios" || self.document.editing_street().is_none()),
                |ui| match section {
                    "customization" => {
                        for (key, color) in [
                            ("roads.edges", &mut appearance.edges),
                            ("roads.surface", &mut appearance.surface),
                            ("roads.dividers", &mut appearance.dividers),
                        ] {
                            ui.horizontal(|ui| {
                                let label = ui.label(shell.tr(key, &[]));
                                ui.color_edit_button_srgb(color).labelled_by(label.id);
                            });
                        }
                        ui.small(shell.tr("roads.colorsHelp", &[]));
                        ui.separator();
                        let background = self.document.map_background();
                        let mut next = background;
                        use ca_core::map_background::MapBackground;
                        ui.label(shell.tr("mapBackground.label", &[]));
                        for preset in MapBackground::PRESETS {
                            ui.radio_value(
                                &mut next,
                                preset,
                                shell.tr(&format!("mapBackground.{}", preset.code()), &[]),
                            );
                        }
                        let mut color = background.base();
                        ui.horizontal(|ui| {
                            if ui
                                .radio(
                                    matches!(background, MapBackground::Custom(_)),
                                    shell.tr("mapBackground.custom", &[]),
                                )
                                .clicked()
                            {
                                next = MapBackground::Custom(color);
                            }
                            if ui.color_edit_button_srgb(&mut color).changed() {
                                next = MapBackground::Custom(color);
                            }
                        });
                        ui.label(shell.tr("mapBackground.preview", &[]));
                        let [r, g, b] = next.rgb(clock);
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 28.),
                            egui::Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(rect, 4., egui::Color32::from_rgb(r, g, b));
                        if next != background {
                            action = Some(PanelAction::Background(next));
                        }
                    }
                    "metrics" => {
                        let mut heat = self.vehicle_heat;
                        if ui
                            .checkbox(&mut heat, shell.tr("heatmap.vehicleMode", &[]))
                            .changed()
                        {
                            action = Some(PanelAction::Metrics(
                                crate::metrics::Action::VehicleHeat(heat),
                            ));
                        }
                        if heat {
                            ui.label(shell.tr("heatmap.legend", &[]));
                        }
                        if let Some(value) = self.metrics.show(ui, shell) {
                            action = Some(PanelAction::Metrics(value));
                        }
                    }
                    "scenarios" => {
                        if let Some(command) = self.scenarios.show(ui, shell) {
                            action = Some(PanelAction::Scenario(command));
                        }
                    }
                    "tools" => {
                        action = self.show_tools(ui, shell);
                    }
                    "constructor" => {
                        action = self.show_constructor(ui, shell);
                    }
                    "streetSettings" => {
                        if let Some(map) = &mut self.map {
                            map.show_selector(ui, shell);
                        }
                        self.transport.show_generation(ui, shell);
                    }
                    _ => {}
                },
            );
        });
        shell.road_appearance = appearance;
        action
    }
}
