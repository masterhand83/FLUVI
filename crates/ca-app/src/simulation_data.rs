//! Live, read-only simulation data in the upper-right map corner.
use ca_app::icons::Icon;
use ca_app::shell::{Language, Shell, section_font};
use ca_app::time::display_clock;
use ca_core::virtual_time::VirtualTime;
use eframe::egui;

use crate::render::Progress;

const WIDTH: f32 = 318.;
const EDGE: f32 = 12.;
const GAP: f32 = 7.;

pub struct Readings<'a> {
    pub progress: Progress,
    pub playing: bool,
    pub adapter: &'a str,
}

#[derive(Default)]
pub struct Inspector {
    open: bool,
    technical: bool,
    time: TimeReadings,
}

impl Inspector {
    /// Return whether the pointer is over the button or panel, for map tools
    /// that check pointer coordinates directly.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        map: egui::Rect,
        shell: &Shell,
        time: &VirtualTime,
        readings: Readings<'_>,
    ) -> bool {
        let title = shell.tr("simulation.data.title", &[]);
        let anchor = map.right_top() + egui::vec2(-EDGE, EDGE);
        let button = egui::Area::new(egui::Id::new("simulation-data-trigger"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(anchor)
            .movable(false)
            .show(ctx, |ui| {
                ui.spacing_mut().button_padding = egui::vec2(7., 4.);
                style_button(ui);
                let response = ui.add(
                    egui::Button::new((
                        egui::RichText::new(&title).size(12.),
                        chevron(self.open)
                            .image(ctx)
                            .fit_to_exact_size(egui::vec2(14., 14.)),
                    ))
                    .min_size(egui::vec2(0., 27.))
                    .corner_radius(5)
                    .image_tint_follows_text_color(true),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, self.open, &title)
                });
                response
            })
            .inner;
        if button.clicked() {
            self.open = !self.open;
            ctx.request_repaint();
        }

        let pointer = ctx.input(|input| input.pointer.interact_pos());
        let over_button = pointer.is_some_and(|p| button.rect.contains(p));
        if !self.open {
            return over_button;
        }

        self.time.refresh(time, shell);
        let width = WIDTH.min((map.width() - 2. * EDGE).max(1.));
        let frame = egui::Frame::popup(&ctx.style())
            .inner_margin(12)
            .corner_radius(7)
            .shadow(egui::epaint::Shadow {
                offset: [0, 6],
                blur: 20,
                spread: 0,
                color: egui::Color32::from_black_alpha(76),
            });
        let inner_width = (width - frame.total_margin().sum().x).max(1.);
        let height = (map.bottom() - button.rect.bottom() - GAP - EDGE).max(1.);
        let panel = egui::Popup::from_response(&button)
            .open_bool(&mut self.open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .align(egui::RectAlign::BOTTOM_END)
            .align_alternatives(&[])
            .gap(GAP)
            .width(width)
            .frame(frame)
            .show(|ui| {
                ui.set_width(inner_width);
                // A popup area starts with its previous size. Give the scroll
                // area room to grow when the technical details are opened.
                ui.set_max_height((height - frame.total_margin().sum().y).max(1.));
                egui::ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        contents(ui, shell, &title, &self.time, readings, &mut self.technical);
                    });
            });
        if !self.open {
            if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
                button.request_focus();
            }
            ctx.request_repaint();
        }
        over_button
            || panel.is_some_and(|panel| pointer.is_some_and(|p| panel.response.rect.contains(p)))
    }
}

fn chevron(open: bool) -> Icon {
    if open {
        Icon::ChevronUp
    } else {
        Icon::Collapse
    }
}

fn style_button(ui: &mut egui::Ui) {
    let visuals = ui.visuals_mut();
    visuals.widgets.inactive.weak_bg_fill = visuals.window_fill();
    visuals.widgets.inactive.bg_stroke = visuals.window_stroke();
}

fn contents(
    ui: &mut egui::Ui,
    shell: &Shell,
    title: &str,
    time: &TimeReadings,
    readings: Readings<'_>,
    technical: &mut bool,
) {
    let mut heading = section_font(ui.ctx());
    heading.size = 15.;
    ui.spacing_mut().item_spacing = egui::vec2(7., 10.);
    ui.label(egui::RichText::new(title).font(heading.clone()));
    reading(
        ui,
        &heading,
        Icon::Time,
        shell.tr("simulation.data.time", &[]),
        &time.clock,
        None,
        None,
    );
    let vehicles = grouped(
        readings.progress.population.into(),
        shell.preferences().language,
    );
    reading(
        ui,
        &heading,
        Icon::Vehicle,
        shell.tr("simulation.data.vehicles", &[]),
        &vehicles,
        None,
        None,
    );
    reading(
        ui,
        &heading,
        Icon::Metrics,
        shell.tr("simulation.data.demand", &[]),
        &time.demand,
        Some(&time.relative),
        None,
    );
    let unavailable = shell.tr("simulation.data.noChange", &[]);
    let (forecast, countdown) = time
        .forecast
        .as_ref()
        .map_or((unavailable.as_str(), None), |(value, countdown)| {
            (value.as_str(), Some(countdown.as_str()))
        });
    reading(
        ui,
        &heading,
        Icon::NextChange,
        shell.tr("simulation.data.next", &[]),
        forecast,
        None,
        countdown,
    );
    ui.label(
        egui::RichText::new(shell.tr("simulation.data.explanation", &[]))
            .size(12.)
            .weak(),
    );

    let accent = ui.visuals().hyperlink_color;
    let title = shell.tr("simulation.data.technical", &[]);
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(7., 5.);
            style_button(ui);
            ui.add_sized(
                [ui.available_width(), 28.],
                egui::Button::new((
                    Icon::About.image(ui.ctx()).tint(accent),
                    egui::RichText::new(&title).size(13.),
                    egui::Atom::grow(),
                    chevron(*technical)
                        .image(ui.ctx())
                        .tint(ui.visuals().weak_text_color()),
                ))
                .corner_radius(5)
                .wrap(),
            )
        })
        .inner;
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, *technical, &title)
    });
    if response.clicked() {
        *technical = !*technical;
        ui.ctx().request_repaint();
    }
    if *technical {
        diagnostics(ui, shell, readings);
    }
}

fn reading(
    ui: &mut egui::Ui,
    heading: &egui::FontId,
    icon: Icon,
    label: String,
    value: &str,
    relative: Option<&str>,
    note: Option<&str>,
) {
    ui.horizontal_top(|ui| {
        ui.add(icon.image(ui.ctx()).tint(ui.visuals().hyperlink_color));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4., 1.);
            ui.label(egui::RichText::new(label).size(12.).weak());
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(value).font(heading.clone()));
                if let Some(relative) = relative {
                    ui.label(egui::RichText::new(relative).size(12.).weak());
                }
            });
            if let Some(note) = note {
                ui.label(egui::RichText::new(note).size(12.).weak());
            }
        });
    });
}

fn diagnostics(ui: &mut egui::Ui, shell: &Shell, readings: Readings<'_>) {
    let steps = grouped(readings.progress.generation, shell.preferences().language);
    let fps = if readings.playing {
        shell.tr(
            "simulation.data.fpsValue",
            &[("fps", &format!("{:.1}", readings.progress.fps))],
        )
    } else {
        shell.tr("simulation.data.paused", &[])
    };
    ui.spacing_mut().item_spacing.y = 7.;
    let label_width = (ui.available_width() * 0.41).floor();
    for (key, value) in [
        ("simulation.data.steps", steps.as_str()),
        ("simulation.data.fps", fps.as_str()),
        ("simulation.data.graphics", readings.adapter),
    ] {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(label_width, 0.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_width(label_width);
                    ui.add(
                        egui::Label::new(egui::RichText::new(shell.tr(key, &[])).size(13.).weak())
                            .wrap(),
                    );
                },
            );
            ui.add(egui::Label::new(egui::RichText::new(value).size(13.)).wrap());
        });
    }
}

fn grouped(number: u64, language: Language) -> String {
    let separator = match language {
        Language::English => ',',
        Language::Spanish => '\u{202f}',
    };
    let mut value = number.to_string();
    let end = value.len();
    for offset in (3..end).step_by(3) {
        value.insert(end - offset, separator);
    }
    value
}

#[derive(Default)]
struct TimeReadings {
    previous: Option<(VirtualTime, Language)>,
    clock: String,
    demand: String,
    relative: String,
    forecast: Option<(String, String)>,
}

impl TimeReadings {
    fn refresh(&mut self, time: &VirtualTime, shell: &Shell) {
        let language = shell.preferences().language;
        if self
            .previous
            .as_ref()
            .is_some_and(|(previous, lang)| previous == time && *lang == language)
        {
            return;
        }
        self.clock = display_clock(time.clock, shell.translator());
        self.demand = format!("{:.2}×", time.multiplier());
        let offset = ((time.multiplier() - 1.) * 100.).round();
        self.relative = if offset == 0. {
            shell.tr("simulation.data.baseline", &[])
        } else {
            let key = if offset > 0. {
                "simulation.data.above"
            } else {
                "simulation.data.below"
            };
            shell.tr(key, &[("percent", &format!("{:.0}", offset.abs()))])
        };
        self.forecast = time.next_change().map(|next| {
            let [day, hour, minute, _] = next.clock.parts();
            let clock = format!("{hour:02}:{minute:02}");
            let clock = if day == time.clock.parts()[0] {
                clock
            } else {
                format!("{} {clock}", shell.tr(next.clock.day_key(), &[]))
            };
            let minutes = next.seconds_remaining.div_ceil(60);
            let remaining = if minutes >= 60 {
                shell.tr(
                    "simulation.data.inHours",
                    &[
                        ("hours", &(minutes / 60).to_string()),
                        ("minutes", &(minutes % 60).to_string()),
                    ],
                )
            } else {
                shell.tr(
                    "simulation.data.inMinutes",
                    &[("minutes", &minutes.to_string())],
                )
            };
            (format!("{clock} · {:.2}×", next.multiplier), remaining)
        });
        self.previous = Some((time.clone(), language));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ca_core::virtual_time::Clock;

    #[test]
    fn forecast_keeps_the_next_weekday_and_clears_when_profiles_are_disabled() {
        let shell = Shell::load(None);
        let mut time = VirtualTime::default();
        for day in 0..7 {
            time.set_profile(day, [1.; 24]);
        }
        let mut tuesday = [1.; 24];
        tuesday[0] = 0.4;
        time.set_profile(2, tuesday);
        time.clock = Clock::new(1, 23, 59, 54).unwrap();
        let mut labels = TimeReadings::default();
        labels.refresh(&time, &shell);
        assert_eq!(labels.clock, "Lunes 23:59:54");
        assert_eq!(
            labels.forecast,
            Some((
                "Martes 00:00 · 0.40×".into(),
                "En 1 min de simulación".into()
            ))
        );

        time.clock = Clock::new(2, 0, 0, 0).unwrap();
        labels.refresh(&time, &shell);
        assert_eq!(labels.demand, "0.40×");
        assert_eq!(labels.relative, "· 60% por debajo de la referencia");
        assert_eq!(labels.forecast.as_ref().unwrap().0, "01:00 · 1.00×");

        time.enabled = false;
        labels.refresh(&time, &shell);
        assert_eq!(labels.demand, "1.00×");
        assert_eq!(labels.relative, "· Igual a la referencia");
        assert_eq!(labels.forecast, None);
    }
}
