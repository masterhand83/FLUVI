use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ca_app::{
    desktop_mcp::{Client, Listener, PORT, Status},
    shell::Shell,
};
use eframe::egui;
#[path = "mcp_timeline.rs"]
mod timeline;

#[derive(Default)]
pub(super) struct Panel {
    pub(super) timeline: timeline::Timeline,
    open: bool,
    listener: Option<Listener>,
    clients: Vec<Arc<Client>>,
    refreshed: Option<Instant>,
}

impl Panel {
    pub fn route<S>(
        &self,
        command: ca_app::desktop_mcp::ExperimentRequest,
        session: &ca_app::map_session::MapSession<S>,
        rain_active: bool,
    ) -> Option<ca_app::desktop_mcp::ExperimentRequest> {
        self.timeline.batches.route(command, session, rain_active)
    }
    pub fn start(&mut self) {
        self.listener = Some(Listener::start(PORT));
    }

    pub fn stop(&mut self) {
        self.listener = None;
        self.clients.clear();
        self.refreshed = None;
    }

    pub fn open(&mut self) {
        self.open = true;
        self.refreshed = None;
    }

    pub fn next_request(&self) -> Option<ca_app::desktop_mcp::Request> {
        self.listener.as_ref()?.next_request()
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        shell: &Shell,
        commands: &crate::render::Commands,
        visible: Option<ca_app::desktop_mcp::VisibleActivity>,
    ) {
        let Some(listener) = &self.listener else {
            return;
        };
        if self
            .refreshed
            .is_none_or(|last| last.elapsed() >= Duration::from_millis(250))
            && let Some(clients) = listener.clients()
        {
            self.clients = clients;
            self.refreshed = Some(Instant::now());
        }
        self.timeline.update(listener, visible);
        self.timeline
            .show(ctx, shell, commands, !self.clients.is_empty());
        if !self.open {
            return;
        }
        let status = listener.status();
        let url = listener.url();
        let mut retry = false;
        egui::Window::new(shell.tr("mcp.title", &[]))
            .id(egui::Id::new("mcp-connections"))
            .default_width(420.)
            .open(&mut self.open)
            .show(ctx, |ui| {
                let key = match status {
                    Status::Listening => "mcp.listening",
                    Status::PortInUse => "mcp.portInUse",
                    Status::Unavailable => "mcp.unavailable",
                };
                ui.label(shell.tr(key, &[]));
                ui.horizontal(|ui| {
                    ui.monospace(&url);
                    if ui
                        .add_enabled(
                            status == Status::Listening,
                            egui::Button::new(shell.tr("mcp.copyUrl", &[])),
                        )
                        .clicked()
                    {
                        ctx.copy_text(url);
                    }
                });
                if status != Status::Listening {
                    retry = ui.button(shell.tr("mcp.retry", &[])).clicked();
                    return;
                }
                ui.separator();
                if ui.button(shell.tr("activity.title", &[])).clicked() {
                    self.timeline.open = true;
                }
                ui.label(shell.tr("mcp.accessHelp", &[]));
                if self.clients.is_empty() {
                    ui.weak(shell.tr("mcp.noClients", &[]));
                }
                egui::ScrollArea::vertical()
                    .max_height(280.)
                    .show(ui, |ui| {
                        for client in &self.clients {
                            ui.push_id(client.id(), |ui| {
                                ui.label(shell.tr(
                                    "mcp.client",
                                    &[("id", &client.id().to_string()), ("name", client.name())],
                                ));
                                let mut granted = client.map_read_granted();
                                if ui
                                    .checkbox(&mut granted, shell.tr("mcp.mapRead", &[]))
                                    .changed()
                                {
                                    client.set_map_read(granted);
                                }
                                let mut edit = client.network_edit_granted();
                                if ui
                                    .checkbox(&mut edit, shell.tr("mcp.networkEdit", &[]))
                                    .changed()
                                {
                                    client.set_network_edit(edit);
                                }
                                let mut execute = client.execution_granted();
                                if ui
                                    .checkbox(&mut execute, shell.tr("mcp.execution", &[]))
                                    .changed()
                                {
                                    client.set_execution(execute);
                                }
                                let mut writes = client.scenario_write_granted();
                                if ui
                                    .checkbox(&mut writes, shell.tr("mcp.scenarioWrite", &[]))
                                    .changed()
                                {
                                    client.set_scenario_write(writes);
                                }
                                let mut replace = client.replace_granted();
                                if ui
                                    .checkbox(&mut replace, shell.tr("mcp.replace", &[]))
                                    .changed()
                                {
                                    client.set_replace(replace);
                                }
                            });
                        }
                    });
            });
        if retry {
            self.stop();
            self.start();
        }
    }
}
