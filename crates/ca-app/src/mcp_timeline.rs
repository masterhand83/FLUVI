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
    recent: std::collections::VecDeque<ToolActivity>,
    selected: usize,
    watch: Option<usize>,
    frame: Option<WatchFrame>,
    sky: Option<egui::Color32>,
    confirm: bool,
    busy: bool,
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
            if self.recent.is_empty() || tool.failed {
                self.open = true;
            }
            self.recent.push_front(tool);
            self.recent.truncate(4);
        }
        if visible.is_some_and(|v| self.visible.is_none_or(|old| old.id != v.id)) {
            self.open = true;
        }
        self.visible = visible;
        if let Ok(batch) = self.batches.activity.try_recv() {
            let new = self.batch.as_ref().is_none_or(|old| old.id != batch.id);
            if new {
                self.selected = batch.index;
                self.open = true;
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
        if let Ok(frame) = self.batches.frames.try_recv()
            && self.watch == Some(frame.index)
            && self
                .batch
                .as_ref()
                .is_some_and(|b| b.id == frame.id && b.index == frame.index)
        {
            let [r, g, b] = frame.sky;
            self.sky = Some(egui::Color32::from_rgb(r, g, b));
            self.frame = Some(frame);
        }
    }

    fn clear_watch(&mut self) {
        self.watch = None;
        self.sky = None;
        self.frame = None;
    }

    fn unwatch(&mut self) {
        self.busy = !self.batches.watch(None);
        if !self.busy {
            self.clear_watch();
        }
    }

    pub fn watching(&self) -> bool {
        self.sky.is_some()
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
                if !self.recent.is_empty() {
                    ui.separator();
                }
                for tool in &self.recent {
                    let (color, state) = if tool.failed {
                        (ui.visuals().error_fg_color, RunStatus::Failed)
                    } else {
                        (ui.visuals().weak_text_color(), RunStatus::Completed)
                    };
                    event(
                        ui,
                        color,
                        format!("{} · {}", tool.tool, status(shell, state)),
                    );
                }
                if self.busy {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        shell.tr("shell.cellEditBusy", &[]),
                    );
                }
            });
        self.open = open;
    }

    fn batch_ui(&mut self, ui: &mut egui::Ui, shell: &Shell, state: RunStatus) {
        let batch = self.batch.as_ref().unwrap();
        let i = batch.index;
        let completed = i + usize::from(state == RunStatus::Completed);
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
        mut callback: egui::PaintCallback,
        shell: &Shell,
    ) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, egui::Sense::drag());
        let zoom = response.hover_pos().and_then(|pos| {
            let delta = ui.input(|i| i.smooth_scroll_delta.y);
            (delta != 0.).then(|| ((pos - rect.min).into(), (delta / 200.).exp()))
        });
        let _ = commands.watch.try_send(WatchView {
            frame: self.frame.take(),
            size: rect.size().into(),
            pan: response.drag_delta().into(),
            zoom,
        });
        ui.painter().rect_filled(rect, 0., self.sky.unwrap());
        callback.rect = rect;
        ui.painter().add(callback);
        egui::Area::new("watch-return".into())
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(rect.center_top() + egui::vec2(0., 12.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{} · {}",
                            shell.tr("activity.watching", &[]),
                            label(self.batch.as_ref().unwrap(), self.watch.unwrap(), shell)
                        ));
                        if ui.button(shell.tr("activity.return", &[])).clicked() {
                            self.unwatch();
                        }
                    });
                });
            });
    }
}
