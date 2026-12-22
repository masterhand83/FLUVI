use super::{
    ControlPanel, PanelAction,
    tools::{Layout, Palette},
};
use crate::{icons::Icon, shell::Shell};
use eframe::egui;

impl ControlPanel<'_> {
    pub(super) fn show_constructor(
        &mut self,
        ui: &mut egui::Ui,
        shell: &Shell,
    ) -> Option<PanelAction> {
        let palette = Palette::new(ui.visuals());
        let mut action = None;
        palette.card().show(ui, |ui| {
            ui.weak(shell.tr("mapFiles.current", &[]));
            let name = self.document.name();
            ui.label(
                egui::RichText::new(if name.is_empty() {
                    shell.tr("mapFiles.untitled", &[])
                } else {
                    name.to_owned()
                })
                .strong(),
            );
            ui.add_enabled_ui(self.files_ready, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.spacing_mut().button_padding.x = 4.;
                    let width = (ui.available_width() - 8.) / 3.;
                    for (icon, label, title, value) in [
                        (
                            Icon::OpenFile,
                            "mapFiles.openShort",
                            "mapFiles.open",
                            PanelAction::Open,
                        ),
                        (
                            Icon::Download,
                            "mapFiles.saveShort",
                            "mapFiles.save",
                            PanelAction::Save,
                        ),
                        (
                            Icon::NewFile,
                            "mapFiles.newShort",
                            "mapFiles.new",
                            PanelAction::New,
                        ),
                    ] {
                        let image = icon.image(ui.ctx()).fit_to_exact_size(egui::vec2(14., 14.));
                        let text = egui::RichText::new(shell.tr(label, &[])).size(12.);
                        let button = egui::Button::image_and_text(image, text);
                        if ui
                            .add_sized([width, 30.], button)
                            .on_hover_ui(|ui| crate::tooltip::title(ui, &shell.tr(title, &[])))
                            .clicked()
                        {
                            action = Some(value);
                        }
                    }
                });
                if ui.button(shell.tr("mapFiles.close", &[])).clicked() {
                    action = Some(PanelAction::Close);
                }
            });
        });

        if palette.button(
            ui,
            Icon::BuildingImage,
            &shell.tr("reference.title", &[]),
            Layout::Row,
            false,
        ) {
            action = Some(PanelAction::ReferenceImage);
        }

        let title = format!(
            "{} ({})",
            shell.tr("savedConnections.title", &[]),
            self.document.model().connections().len()
        );
        palette.disclosure(
            ui,
            ("saved-connections", true),
            Icon::Connection,
            &title,
            |ui| {
                if let Some(value) = self.saved_connections.show(
                    ui,
                    self.document,
                    shell,
                    self.connections.as_deref_mut(),
                ) {
                    action = Some(PanelAction::SavedConnection(value));
                }
            },
        );
        action
    }
}
