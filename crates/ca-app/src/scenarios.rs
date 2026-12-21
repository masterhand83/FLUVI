//! Session-only scenario controls. Cell changes use the ordered render queue.
mod shelf;

use crate::{icons::Icon, shell::Shell};
use ca_core::accidents::AccidentSettings;
use ca_core::disruptions::{Disruption, ScenarioAction};
use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScenarioCommand {
    Library,
    Mode(Option<Disruption>),
    Rain(bool, f64),
    Accidents(AccidentSettings),
    Action(ScenarioAction),
}

pub struct ScenarioControls {
    pub active_name: Option<String>,
    pub mode: Option<Disruption>,
    pub rain_active: bool,
    pub rain_probability: f64,
    pub flood_percent: u8,
    pub accidents: AccidentSettings,
    accident_probability: String,
    accident_duration: String,
    confirm_clear: bool,
    whole_map_open: bool,
}

impl Default for ScenarioControls {
    fn default() -> Self {
        Self {
            active_name: None,
            mode: None,
            rain_active: false,
            rain_probability: 0.1,
            flood_percent: 10,
            accidents: AccidentSettings::default(),
            accident_probability: "0.1".into(),
            accident_duration: "60".into(),
            confirm_clear: false,
            whole_map_open: false,
        }
    }
}

impl ScenarioControls {
    pub fn loaded(&mut self, scenario: &ca_core::scenario_json::Scenario) {
        self.active_name = Some(scenario.name().to_owned());
        self.rain_active = false;
        self.rain_probability = scenario.probability();
        self.set_accidents(scenario.accidents());
        self.mode = None;
    }

    pub fn raining(&self) -> bool {
        self.rain_active || self.mode == Some(Disruption::Flood)
    }

    pub fn set_accidents(&mut self, settings: AccidentSettings) {
        self.accidents = settings;
        self.accident_probability = (settings.probability() * 100.0).to_string();
        self.accident_duration = settings.duration_seconds().to_string();
    }

    pub fn show(&mut self, ui: &mut egui::Ui, shell: &Shell) -> Option<ScenarioCommand> {
        ui.scope(|ui| {
            shelf::style(ui);
            self.show_shelf(ui, shell)
        })
        .inner
    }

    fn show_shelf(&mut self, ui: &mut egui::Ui, shell: &Shell) -> Option<ScenarioCommand> {
        let mut command = None;
        let accent = shelf::accent(ui.visuals());
        let library = egui::Button::new((
            Icon::Library.image(ui.ctx()).tint(accent),
            egui::RichText::new(shell.tr("scenarios.library", &[]))
                .font(shelf::title_font(ui.ctx(), 15.)),
            egui::Atom::grow(),
            Icon::Expand.image(ui.ctx()),
        ));
        if shelf::action(ui, library, 36.).clicked() {
            command = Some(ScenarioCommand::Library);
        }
        if let Some(name) = &self.active_name {
            shelf::hint(ui, shell.tr("scenarios.active", &[("name", name)]));
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.;
            shelf::heading(ui, shell.tr("scenarios.place", &[]));
            if let Some(mode) = shelf::brushes(ui, shell, self.mode) {
                self.mode = (self.mode != Some(mode)).then_some(mode);
                command = Some(ScenarioCommand::Mode(self.mode));
            }
            if shelf::brush_status(ui, shell, self.mode) {
                self.mode = None;
                command = Some(ScenarioCommand::Mode(None));
            }
        });

        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.;
            ui.separator();
            shelf::heading(ui, shell.tr("scenarios.during", &[]));
            if let Some(rain) = self.rain_controls(ui, shell) {
                command = Some(rain);
            }
            if let Some(accidents) = self.accident_controls(ui, shell) {
                command = Some(accidents);
            }
        });

        shelf::whole_map_header(ui, shell, &mut self.whole_map_open);
        if self.whole_map_open
            && let Some(action) = self.whole_map_actions(ui, shell)
        {
            command = Some(ScenarioCommand::Action(action));
        }
        let clear = egui::Button::image_and_text(
            Icon::Trash.image(ui.ctx()),
            egui::RichText::new(shell.tr("scenarios.clear", &[])).color(
                ui.visuals()
                    .error_fg_color
                    .lerp_to_gamma(ui.visuals().text_color(), 0.72),
            ),
        )
        .fill(ui.visuals().panel_fill)
        .image_tint_follows_text_color(true);
        if shelf::action(ui, clear, 36.).clicked() {
            self.confirm_clear = true;
        }
        if self.confirm_clear {
            egui::Window::new(shell.tr("scenarios.clear", &[]))
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label(shell.tr("scenarios.clearConfirm", &[]));
                    if ui.button(shell.tr("common.confirm", &[])).clicked() {
                        command = Some(ScenarioCommand::Action(ScenarioAction::Clear));
                        self.confirm_clear = false;
                    }
                    if ui.button(shell.tr("common.cancel", &[])).clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        self.confirm_clear = false;
                    }
                });
        }
        command
    }

    fn rain_controls(&mut self, ui: &mut egui::Ui, shell: &Shell) -> Option<ScenarioCommand> {
        let previous = (self.rain_active, self.rain_probability);
        shelf::rule(
            ui,
            Icon::Rain,
            shell.tr("scenarios.rain", &[]),
            &mut self.rain_active,
            |ui| {
                let mut percent = self.rain_probability * 100.;
                if shelf::percent_control(
                    ui,
                    shell.tr("scenarios.probability", &[]),
                    &mut percent,
                    0.,
                    false,
                ) {
                    self.rain_probability = percent / 100.;
                }
                shelf::hint(ui, shell.tr("scenarios.rainHelp", &[]));
            },
        );
        (previous != (self.rain_active, self.rain_probability)).then_some(ScenarioCommand::Rain(
            self.rain_active,
            self.rain_probability,
        ))
    }

    fn accident_controls(&mut self, ui: &mut egui::Ui, shell: &Shell) -> Option<ScenarioCommand> {
        let previous = self.accidents;
        let mut enabled = previous.enabled();
        let mut values = (previous.probability(), previous.duration_seconds());
        shelf::rule(
            ui,
            Icon::Time,
            shell.tr("scenarios.accidentalMode", &[]),
            &mut enabled,
            |ui| {
                let edited = ui.columns(2, |columns| {
                    let chance = shelf::accident_field(
                        &mut columns[0],
                        &mut self.accident_probability,
                        shell.tr("scenarios.accidentProbability", &[]),
                    );
                    let duration = shelf::accident_field(
                        &mut columns[1],
                        &mut self.accident_duration,
                        shell.tr("scenarios.accidentDuration", &[]),
                    );
                    chance || duration
                });
                shelf::hint(ui, shell.tr("scenarios.accidentHelp", &[]));
                let candidate = self
                    .accident_probability
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .zip(self.accident_duration.trim().parse::<u32>().ok())
                    .and_then(|(percent, duration)| {
                        AccidentSettings::new(true, percent / 100., duration).ok()
                    });
                match candidate {
                    Some(settings) if edited => {
                        values = (settings.probability(), settings.duration_seconds())
                    }
                    None => {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            shell.tr("scenarios.accidentInvalid", &[]),
                        );
                    }
                    _ => {}
                }
            },
        );
        self.accidents =
            AccidentSettings::new(enabled, values.0, values.1).expect("validated settings");
        (self.accidents != previous).then_some(ScenarioCommand::Accidents(self.accidents))
    }

    fn whole_map_actions(&mut self, ui: &mut egui::Ui, shell: &Shell) -> Option<ScenarioAction> {
        ui.scope(|ui| {
            let mut next = None;
            ui.spacing_mut().item_spacing.y = 6.;
            let mut percent = f64::from(self.flood_percent);
            if shelf::percent_control(
                ui,
                shell.tr("scenarios.instantPercent", &[]),
                &mut percent,
                1.,
                true,
            ) {
                self.flood_percent = percent.round() as u8;
            }
            let accent = shelf::accent(ui.visuals());
            let visuals = ui.visuals();
            let (light, ink) = if visuals.dark_mode {
                (visuals.text_color(), visuals.panel_fill)
            } else {
                (visuals.panel_fill, visuals.text_color())
            };
            let primary = accent.lerp_to_gamma(light, 0.58);
            let ink = crate::contrast::against(ink, &[primary], crate::contrast::TEXT);
            let flood = egui::Button::image_and_text(
                Icon::Flood.image(ui.ctx()).tint(ink),
                egui::RichText::new(shell.tr("scenarios.instant", &[]))
                    .color(ink)
                    .strong(),
            )
            .fill(primary);
            if shelf::action(ui, flood, 36.).clicked() {
                next = Some(ScenarioAction::InstantFlood(self.flood_percent));
            }
            shelf::hint(ui, shell.tr("scenarios.instantHelp", &[]));
            ui.add_space(4.);
            for (key, icon, action) in [
                (
                    "scenarios.massFlood",
                    Icon::Flood,
                    ScenarioAction::MassFlood,
                ),
                (
                    "scenarios.potholes",
                    Icon::Pothole,
                    ScenarioAction::RandomPotholes,
                ),
            ] {
                let button = egui::Button::new((
                    icon.image(ui.ctx()).tint(accent),
                    shell.tr(key, &[]),
                    egui::Atom::grow(),
                ));
                if shelf::action(ui, button, 36.).clicked() {
                    next = Some(action);
                }
            }
            shelf::hint(ui, shell.tr("scenarios.replaceHelp", &[]));
            next
        })
        .inner
    }

    /// Screen-space particles do not modify scenario cells or advance the clock.
    pub fn paint_rain(&self, painter: &egui::Painter, rect: egui::Rect) {
        if !self.raining() {
            return;
        }
        let painter = painter.with_clip_rect(rect);
        let time = painter.ctx().input(|i| i.time) as f32;
        for i in 0..160 {
            let x = (i as f32 * 73.7 - time * 85.).rem_euclid(rect.width().max(1.));
            let y = (i as f32 * 137.3 + time * 420.).rem_euclid(rect.height().max(1.));
            let start = rect.min + egui::vec2(x, y);
            painter.line_segment(
                [start, start + egui::vec2(-3., 12.)],
                egui::Stroke::new(
                    1_f32,
                    egui::Color32::from_rgba_unmultiplied(130, 190, 255, 110),
                ),
            );
        }
    }
}

fn texture_key(mode: Disruption) -> &'static str {
    match mode {
        Disruption::LaneBlock => "scenarios.laneBlock",
        Disruption::Flood => "scenarios.flood",
        Disruption::Pothole => "scenarios.pothole",
        Disruption::Worker => "scenarios.worker",
        Disruption::Tree => "scenarios.tree",
        Disruption::Cone => "scenarios.cone",
    }
}
