//! Playback and vehicle controls at the top of the map pane.
use crate::{
    icons::{self, Icon},
    shell::{APP_EDGE_PADDING, Language, Shell},
    transport::TransportControls,
};
use ca_core::traffic::VehicleAction;
use eframe::egui::{self, Frame, Margin, Stroke, Ui};

pub struct Toolbar<'a> {
    pub shell: &'a mut Shell,
    pub transport: &'a mut TransportControls,
    pub rate: &'a mut f64,
    pub enabled: bool,
    pub playing: bool,
    pub can_step: bool,
}

#[derive(Default)]
pub struct Actions {
    pub toggle_playback: bool,
    pub step: bool,
    pub vehicles: Option<VehicleAction>,
}

impl Toolbar<'_> {
    /// Call after the sidebar so the shelf uses the map pane's width.
    pub fn show(mut self, ctx: &egui::Context) -> Actions {
        let inline_vehicles_width = match self.shell.preferences().language {
            Language::English => 970.,
            Language::Spanish => 1040.,
        };
        let frame = Frame::new()
            .fill(ctx.style().visuals.panel_fill)
            .inner_margin(Margin {
                left: 12,
                right: 12,
                top: 3 + APP_EDGE_PADDING,
                bottom: 3,
            });
        egui::TopBottomPanel::top("controls")
            .default_height(36.)
            .frame(frame)
            .show(ctx, |ui| {
                let width = ui.available_width();
                let inline_speed = width >= 410.;
                ui.spacing_mut().interact_size.y = 24.;
                ui.spacing_mut().item_spacing.x = 8.;
                ui.spacing_mut().slider_width = 78.;
                ui.horizontal(|ui| {
                    let sidebar_was_visible = self.shell.preferences().sidebar_visible;
                    self.shell.sidebar_toggle(ui);
                    if self.shell.preferences().sidebar_visible != sidebar_was_visible {
                        ctx.request_repaint();
                    }
                    ui.label(
                        egui::RichText::new(self.shell.tr("transport.map", &[]))
                            .size(11.)
                            .strong()
                            .color(ui.visuals().weak_text_color()),
                    );
                    let (toggle_playback, step) = card(ui)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let playback = self.playback(ui);
                                if inline_speed {
                                    self.speed(ui);
                                }
                                playback
                            })
                            .inner
                        })
                        .inner;

                    let vehicles = if width >= inline_vehicles_width {
                        card(ui).show(ui, |ui| self.vehicles(ui)).inner
                    } else {
                        let key = if inline_speed {
                            "transport.vehicles"
                        } else {
                            "transport.more"
                        };
                        self.menu(ui, &self.shell.tr(key, &[]), !inline_speed)
                    };
                    Actions {
                        toggle_playback,
                        step,
                        vehicles,
                    }
                })
                .inner
            })
            .inner
    }

    fn playback(&self, ui: &mut Ui) -> (bool, bool) {
        let (icon, label) = if self.playing {
            (Icon::Pause, "simulation.pause")
        } else {
            (Icon::Play, "simulation.resume")
        };
        ui.scope(|ui| {
            let visuals = ui.visuals_mut();
            let accent = visuals.selection.bg_fill;
            for widget in [
                &mut visuals.widgets.inactive,
                &mut visuals.widgets.hovered,
                &mut visuals.widgets.active,
            ] {
                widget.weak_bg_fill = widget.weak_bg_fill.lerp_to_gamma(accent, 0.28);
                widget.bg_stroke = Stroke::new(1_f32, accent.gamma_multiply(0.68));
            }
            let toggle = icons::icon_button(ui, icon, &self.shell.tr(label, &[]), self.enabled);
            let step = icons::icon_button(
                ui,
                Icon::Step,
                &self.shell.tr("simulation.step", &[]),
                self.enabled && self.can_step,
            );
            (toggle.clicked(), step.clicked())
        })
        .inner
    }

    fn speed(&mut self, ui: &mut Ui) {
        let slider =
            egui::Slider::new(self.rate, 1.0..=60.0).text(self.shell.tr("simulation.speed", &[]));
        ui.add_enabled(self.enabled, slider);
    }

    fn vehicles(&mut self, ui: &mut Ui) -> Option<VehicleAction> {
        ui.add_enabled_ui(self.enabled, |ui| {
            self.transport.show_actions(ui, self.shell)
        })
        .inner
    }

    fn menu(&mut self, ui: &mut Ui, label: &str, include_speed: bool) -> Option<VehicleAction> {
        let button = if ui.available_width() < 140. {
            icons::icon_button(ui, Icon::More, label, self.enabled)
        } else {
            let chevron = Icon::Collapse.image(ui.ctx());
            ui.add_enabled(
                self.enabled,
                egui::Button::new((label, chevron)).image_tint_follows_text_color(true),
            )
        };
        if !button.enabled() {
            egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&button));
            return None;
        }
        crate::animation::instant(ui.ctx(), || {
            egui::Popup::menu(&button)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_min_width(240.);
                    ui.set_max_width(340.);
                    ui.spacing_mut().slider_width = 78.;
                    if include_speed {
                        self.speed(ui);
                        ui.separator();
                    }
                    self.vehicles(ui)
                })
                .and_then(|response| response.inner)
        })
    }
}

fn card(ui: &Ui) -> Frame {
    Frame::new()
        .fill(ui.visuals().window_fill())
        .stroke(ui.visuals().window_stroke())
        .corner_radius(8)
        .inner_margin(Margin::symmetric(6, 2))
}
