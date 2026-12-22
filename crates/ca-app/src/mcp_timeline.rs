use crate::render::{Commands, WatchView};
use ca_app::{
    desktop_mcp::{
        BatchActivity, DesktopBatches, Listener, RunStatus, ToolActivity, VisibleActivity,
        WatchFrame,
    },
    shell::Shell,
};
use eframe::egui;

#[derive(Default)]
pub struct Timeline {
    pub batches: DesktopBatches,
    pub open: bool,
    batch: Option<BatchActivity>,
    visible: Option<VisibleActivity>,
    pending: Vec<ToolActivity>,
    recent: std::collections::VecDeque<(String, RunStatus)>,
    hidden: bool,
    selected: usize,
    watch: Option<usize>,
    frame: Option<WatchFrame>,
    map: Option<Box<WatchMap>>,
    confirm: bool,
    busy: bool,
}

struct WatchMap {
    scene: std::sync::Arc<ca_gpu::TrafficScene>,
    map: ca_app::map::MapInteraction,
    minimap: ca_app::minimap::Minimap,
    buildings: ca_app::buildings::BuildingEditor,
    weather: ca_app::scenarios::ScenarioControls,
    background: ca_app::background::Background,
    zones: egui::PaintCallback,
    shapes: Vec<egui::PaintCallback>,
    sky: egui::Color32,
}

impl WatchMap {
    fn new(frame: &WatchFrame) -> Self {
        use crate::render::BackgroundCallback;
        let scene = &frame.scene;
        let document = scene.document();
        let mut map = ca_app::map::MapInteraction::new(
            scene.extent().map(|n| n as f32),
            &scene.geometry(),
            scene.street_names(),
        );
        map.configure(document, scene.shift());
        let mut minimap = ca_app::minimap::Minimap::default();
        minimap.sync(document, 0, scene.shift());
        let mut weather = ca_app::scenarios::ScenarioControls::default();
        (weather.rain_active, weather.rain_probability) = document.model().rain();
        let callback = |kind| egui_wgpu::Callback::new_paint_callback(egui::Rect::NOTHING, kind);
        Self {
            scene: scene.clone(),
            map,
            minimap,
            weather,
            buildings: Default::default(),
            background: ca_app::background::Background::new(document.zones(), scene.shift()),
            zones: callback(BackgroundCallback::Zones),
            shapes: (0..document.buildings().len())
                .map(|i| callback(BackgroundCallback::Building(i)))
                .collect(),
            sky: egui::Color32::BLACK,
        }
    }

    fn paint(
        &mut self,
        ui: &mut egui::Ui,
        callback: egui::PaintCallback,
        shell: &Shell,
    ) -> ca_core::camera::WorldView {
        let rect = ui.available_rect_before_wrap();
        self.map.prepare_view(rect.size().into());
        let size = egui::vec2(
            200_f32.min(rect.width() * 0.35),
            130_f32.min(rect.height() * 0.3),
        );
        self.minimap.show(
            ui,
            egui::Rect::from_min_size(rect.right_bottom() - size - egui::vec2(8., 8.), size),
            &mut self.map,
        );
        let view = self.map.show(ui, false).view;
        let draw = |mut callback: egui::PaintCallback| {
            callback.rect = rect;
            ui.painter().add(callback);
        };
        ui.painter().rect_filled(rect, 0., self.sky);
        draw(self.zones.clone());
        self.background.paint(ui.painter(), view, rect);
        self.buildings.paint(
            ui,
            self.scene.document(),
            rect,
            view,
            self.scene.shift(),
            |i| draw(self.shapes[i].clone()),
        );
        draw(callback);
        if !shell.preferences().reduce_motion
            && let Some(camera) = self.map.camera()
        {
            self.weather.paint_rain(ui.painter(), rect, camera);
        }
        view
    }
}

fn status(shell: &Shell, state: RunStatus) -> String {
    shell.tr(
        match state {
            RunStatus::Running => "activity.running",
            RunStatus::Cancelled => "activity.cancelled",
            RunStatus::Completed => "activity.complete",
            RunStatus::Failed => "activity.failed",
        },
        &[],
    )
}

fn label(batch: &BatchActivity, i: usize, shell: &Shell) -> String {
    let run = &batch.runs[i];
    format!(
        "{}. {} · {} {}",
        i + 1,
        run.name,
        shell.tr("activity.seed", &[]),
        run.seed
    )
}

fn event(ui: &mut egui::Ui, color: egui::Color32, text: String) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(12., 18.), egui::Sense::hover());
        let p = rect.center();
        let d = egui::vec2(0., 9. + ui.spacing().item_spacing.y / 2.);
        ui.painter().line_segment(
            [p - d, p + d],
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        ui.painter().circle_filled(p, 4., color);
        ui.label(text);
    });
}

fn progress(ui: &mut egui::Ui, shell: &Shell, ticks: u64, total: u64) {
    ui.add(egui::ProgressBar::new(ticks as f32 / total as f32).desired_height(6.));
    ui.weak(format!(
        "{ticks} / {total} {}",
        shell.tr("activity.ticks", &[])
    ));
}

impl Timeline {
    pub fn update(&mut self, listener: &Listener, visible: Option<VisibleActivity>) {
        for tool in listener.recent() {
            self.open |= !self.hidden;
            self.pending.push(tool);
        }
        self.pending.retain(|tool| {
            let state = match tool.outcome.try_recv() {
                Ok(s) => s,
                Err(crossbeam_channel::TryRecvError::Empty) => return true,
                Err(_) => RunStatus::Failed,
            };
            if state == RunStatus::Failed
                || !matches!(
                    tool.tool.as_str(),
                    "experiment_batch_start"
                        | "experiment_start"
                        | "experiment_continue"
                        | "experiment_cancel"
                )
            {
                self.recent.push_front((tool.tool.clone(), state));
            }
            false
        });
        if visible.is_some_and(|v| self.visible.is_none_or(|old| old.id != v.id)) {
            if let Some(old) = self.visible
                && old.status != RunStatus::Running
            {
                self.recent
                    .push_front(("experiment_start".into(), old.status));
            }
            self.open |= !self.hidden;
        }
        self.visible = visible;
        if let Ok(batch) = self.batches.activity.try_recv() {
            let new = self.batch.as_ref().is_none_or(|old| old.id != batch.id);
            if new {
                self.selected = batch.index;
                if let Some(old) = &self.batch
                    && old.status != RunStatus::Running
                {
                    self.recent.push_front((
                        format!(
                            "experiment_batch_start · {}/{}",
                            old.completed,
                            old.runs.len()
                        ),
                        old.status,
                    ));
                }
                self.open |= !self.hidden;
            }
            if new || batch.status != RunStatus::Running {
                self.confirm = false;
            }
            if new
                || batch.status != RunStatus::Running
                || self.watch.is_some_and(|i| i < batch.index)
            {
                self.clear_watch();
            }
            self.selected = self.selected.max(batch.index);
            self.batch = Some(batch);
        }
        self.recent.truncate(4);
        if let Ok(frame) = self.batches.frames.try_recv()
            && self.watch == Some(frame.index)
            && self
                .batch
                .as_ref()
                .is_some_and(|b| b.id == frame.id && b.index == frame.index)
        {
            let [r, g, b] = frame.sky;
            let map = self
                .map
                .get_or_insert_with(|| Box::new(WatchMap::new(&frame)));
            map.sky = egui::Color32::from_rgb(r, g, b);
            self.frame = Some(frame);
        }
    }

    fn clear_watch(&mut self) {
        self.watch = None;
        self.map = None;
        self.frame = None;
    }

    fn unwatch(&mut self) {
        self.busy = !self.batches.watch(None);
        if !self.busy {
            self.clear_watch();
        }
    }

    pub fn watching(&self) -> bool {
        self.map.is_some()
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        shell: &Shell,
        commands: &Commands,
        connected: bool,
    ) {
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new(shell.tr("activity.title", &[]))
            .id(egui::Id::new("mcp-activity"))
            .default_pos([14., 120.])
            .default_width(324.)
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.weak(shell.tr(
                    if connected {
                        "activity.connected"
                    } else {
                        "activity.disconnected"
                    },
                    &[],
                ));
                if let Some(batch) = &self.batch {
                    self.batch_ui(ui, shell, batch.status);
                }
                if let Some(v) = self.visible {
                    ui.separator();
                    ui.strong(format!(
                        "{} · {}",
                        shell.tr("activity.visible", &[]),
                        status(shell, v.status)
                    ));
                    progress(ui, shell, v.ticks, v.target);
                    if v.status == RunStatus::Running
                        && ui.button(shell.tr("activity.cancelRun", &[])).clicked()
                    {
                        self.busy = !commands.cancel_visible(v.id);
                    }
                }
                if !self.recent.is_empty() || !self.pending.is_empty() {
                    ui.separator();
                }
                for tool in self.pending.iter().take(3) {
                    event(
                        ui,
                        ui.visuals().hyperlink_color,
                        format!("{} · {}", tool.tool, status(shell, RunStatus::Running)),
                    );
                }
                for (tool, state) in &self.recent {
                    let color = if *state == RunStatus::Failed {
                        ui.visuals().error_fg_color
                    } else {
                        ui.visuals().weak_text_color()
                    };
                    event(ui, color, format!("{} · {}", tool, status(shell, *state)));
                }
                if self.busy {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        shell.tr("shell.cellEditBusy", &[]),
                    );
                }
            });
        self.open = open;
        self.hidden = !open;
    }

    fn batch_ui(&mut self, ui: &mut egui::Ui, shell: &Shell, state: RunStatus) {
        let batch = self.batch.as_ref().unwrap();
        let i = batch.index;
        let completed = batch.completed;
        ui.separator();
        ui.strong(format!(
            "{} · {completed} / {} {}",
            shell.tr("activity.batch", &[]),
            batch.runs.len(),
            shell.tr("activity.complete", &[])
        ));
        let color = if state == RunStatus::Failed {
            ui.visuals().error_fg_color
        } else {
            ui.visuals().hyperlink_color
        };
        event(
            ui,
            color,
            format!("{} · {}", status(shell, state), label(batch, i, shell)),
        );
        progress(ui, shell, batch.ticks, batch.target);
        if state == RunStatus::Failed {
            ui.colored_label(
                color,
                shell.tr(
                    if batch.setup_failed {
                        "activity.setup"
                    } else {
                        "activity.memory"
                    },
                    &[],
                ),
            );
        }
        for j in (0..i).rev().take(3) {
            event(
                ui,
                ui.visuals().weak_text_color(),
                format!(
                    "{} · {}",
                    status(shell, RunStatus::Completed),
                    label(batch, j, shell)
                ),
            );
        }
        event(
            ui,
            ui.visuals().weak_text_color(),
            shell.tr("activity.started", &[]),
        );
        if state != RunStatus::Running {
            return;
        }
        ui.separator();
        if let Some(w) = self.watch {
            ui.label(format!(
                "{} · {}",
                shell.tr(
                    if self.watching() {
                        "activity.watching"
                    } else {
                        "activity.waiting"
                    },
                    &[]
                ),
                label(batch, w, shell)
            ));
            if ui.button(shell.tr("activity.stopWatch", &[])).clicked() {
                self.unwatch();
            }
        } else {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("watch-run")
                    .width(190.)
                    .truncate()
                    .selected_text(label(batch, self.selected, shell))
                    .show_ui(ui, |ui| {
                        egui::ScrollArea::vertical().show_rows(
                            ui,
                            ui.text_style_height(&egui::TextStyle::Button),
                            batch.runs.len() - i,
                            |ui, range| {
                                for k in range {
                                    ui.selectable_value(
                                        &mut self.selected,
                                        k + i,
                                        label(batch, k + i, shell),
                                    );
                                }
                            },
                        );
                    });
                if ui
                    .button(shell.tr(
                        if i == self.selected {
                            "activity.watch"
                        } else {
                            "activity.later"
                        },
                        &[],
                    ))
                    .clicked()
                {
                    self.busy = !self.batches.watch(Some((batch.id.clone(), self.selected)));
                    if !self.busy {
                        self.watch = Some(self.selected);
                    }
                }
            });
            ui.weak(shell.tr("activity.background", &[]));
        }
        ui.horizontal(|ui| {
            if self.confirm && ui.button(shell.tr("activity.keep", &[])).clicked() {
                self.confirm = false;
            }
            if ui
                .button(
                    egui::RichText::new(shell.tr(
                        if self.confirm {
                            "activity.confirm"
                        } else {
                            "activity.cancel"
                        },
                        &[],
                    ))
                    .color(ui.visuals().error_fg_color),
                )
                .clicked()
            {
                if self.confirm {
                    self.busy = !self.batches.cancel(&self.batch.as_ref().unwrap().id);
                }
                self.confirm = !self.confirm;
            }
        });
    }

    pub fn paint(
        &mut self,
        ui: &mut egui::Ui,
        commands: &Commands,
        callback: egui::PaintCallback,
        shell: &Shell,
    ) {
        let rect = ui.available_rect_before_wrap();
        let camera = self.map.as_mut().unwrap().paint(ui, callback, shell);
        let _ = commands.watch.try_send(WatchView {
            frame: self.frame.take(),
            camera,
            pixels: [rect.width(), rect.height()]
                .map(|n| (n * ui.ctx().pixels_per_point()).round().max(1.) as u32),
        });
        egui::Area::new("watch-return".into())
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(rect.center_top() + egui::vec2(0., 12.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{} · {} · {} {}",
                            shell.tr("activity.watching", &[]),
                            label(self.batch.as_ref().unwrap(), self.watch.unwrap(), shell),
                            self.batch.as_ref().unwrap().ticks,
                            shell.tr("activity.ticks", &[])
                        ));
                        if ui.button(shell.tr("activity.title", &[])).clicked() {
                            self.open = true;
                        }
                        if ui.button(shell.tr("activity.return", &[])).clicked() {
                            self.unwatch();
                        }
                    });
                });
            });
    }
}
