use super::help::{HelpDialog, HelpPage};
use super::{Language, Notice, Shell};
use crate::icons::{self, Icon};
use eframe::egui;
use std::time::{Duration, Instant};

const NOTICE_LIFETIME: Duration = Duration::from_secs(8);
const NOTICE_FADE_IN: Duration = Duration::from_millis(160);
const NOTICE_FADE_OUT: Duration = Duration::from_millis(120);

fn notice_opacity(age: Duration, reduce_motion: bool, ctx: &egui::Context) -> f32 {
    let remaining = NOTICE_LIFETIME.saturating_sub(age);
    if reduce_motion {
        ctx.request_repaint_after(remaining);
        return 1.0;
    }
    if age < NOTICE_FADE_IN {
        ctx.request_repaint();
        return crate::animation::ease_out(age.as_secs_f32() / NOTICE_FADE_IN.as_secs_f32());
    }
    if remaining <= NOTICE_FADE_OUT {
        ctx.request_repaint();
        let elapsed = NOTICE_FADE_OUT - remaining;
        return 1.0
            - crate::animation::ease_out(elapsed.as_secs_f32() / NOTICE_FADE_OUT.as_secs_f32());
    }
    ctx.request_repaint_after(remaining - NOTICE_FADE_OUT);
    1.0
}

impl Shell {
    pub fn sidebar_toggle(&mut self, ui: &mut egui::Ui) {
        let visible = self.preferences().sidebar_visible;
        let label = self.tr(
            if visible {
                "sidebar.sidebarToggle.hide"
            } else {
                "sidebar.sidebarToggle.show"
            },
            &[],
        );
        let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::B);
        let response = ui.add_sized(
            [32., 26.],
            egui::Button::image(Icon::Sidebar.image(ui.ctx()))
                .image_tint_follows_text_color(true)
                .selected(visible),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), visible, &label)
        });
        let response = crate::animation::instant(ui.ctx(), || {
            response.on_hover_ui(|ui| {
                crate::tooltip::card(ui, &label, &ui.ctx().format_shortcut(&shortcut));
            })
        });
        let shortcut_pressed = ui.input_mut(|input| {
            let mut pressed = false;
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key: egui::Key::B,
                    pressed: true,
                    repeat,
                    modifiers: egui::Modifiers::ALT,
                    ..
                } = event
                {
                    pressed |= !repeat;
                    false
                } else {
                    true
                }
            });
            pressed
        });
        if response.clicked() || shortcut_pressed {
            let mut prefs = self.preferences().clone();
            prefs.sidebar_visible = !visible;
            let _ = self.set_preferences(prefs);
            if shortcut_pressed && visible {
                response.request_focus();
            }
        }
    }

    pub fn sidebar(&mut self, ctx: &egui::Context) {
        self.sidebar_with(ctx, |_, _, _| {});
    }

    pub fn sidebar_with(
        &mut self,
        ctx: &egui::Context,
        mut section_ui: impl FnMut(&str, &mut egui::Ui, &Shell),
    ) {
        self.poll_theme_job();
        self.update_fonts(ctx);
        self.apply_theme(ctx);
        let mut prefs = self.preferences().clone();
        if prefs.sidebar_visible {
            let mut frame = egui::Frame::side_top_panel(&ctx.style());
            frame.inner_margin.top += super::APP_EDGE_PADDING;
            frame.inner_margin.bottom += super::APP_EDGE_PADDING;
            egui::SidePanel::left("shell-sidebar")
                .default_width(288.0)
                .width_range(230.0..=400.0)
                .frame(frame)
                .show(ctx, |ui| {
                    egui::TopBottomPanel::bottom("shell-sidebar-settings")
                        .default_height(72.)
                        .frame(egui::Frame::NONE)
                        .show_separator_line(false)
                        .show_inside(ui, |ui| {
                            ui.separator();
                            icons::checkbox(
                                ui,
                                Icon::CellDetection,
                                &mut prefs.cell_detection,
                                self.tr("settings.cellDetection.label", &[]),
                            );
                            if ui.button(self.tr("graphics.advanced", &[])).clicked() {
                                self.advanced_settings = true;
                            }
                        });
                    ui.heading(self.tr("sidebar.title", &[]));
                    ui.add_space(8.);
                    // Saved preferences use the original section indices.
                    let sections = [
                        (1, "tools"),
                        (2, "constructor"),
                        (3, "streetSettings"),
                        (4, "scenarios"),
                        (5, "metrics"),
                        (6, "customization"),
                        (0, "about"),
                    ];
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.;
                            for (index, section) in sections {
                                let title = self.tr(&format!("sidebar.heading.{section}"), &[]);
                                let header = icons::section_button(
                                    ui,
                                    Icon::section(section).expect("sidebar section icon"),
                                    prefs.panels_open[index],
                                    title,
                                );
                                if header.clicked() {
                                    prefs.panels_open[index] = !prefs.panels_open[index];
                                    if section == "metrics" && prefs.panels_open[index] {
                                        header.scroll_to_me_animation(
                                            Some(egui::Align::TOP),
                                            egui::style::ScrollAnimation::none(),
                                        );
                                    }
                                }
                                if prefs.panels_open[index] {
                                    let margin = match section {
                                        "tools" => egui::Margin::symmetric(4, 4),
                                        "metrics" => egui::Margin::symmetric(7, 8),
                                        _ => egui::Margin::symmetric(12, 6),
                                    };
                                    let mut body =
                                        egui::Frame::new().inner_margin(margin).begin(ui);
                                    {
                                        let ui = &mut body.content_ui;
                                        ui.spacing_mut().item_spacing.y = 8.;
                                        if index == 0 {
                                            self.about_ui(ui);
                                        }
                                        section_ui(section, ui, self);
                                    }
                                    if body.content_ui.min_rect().height() > 0. {
                                        body.end(ui);
                                    }
                                }
                            }
                        });
                });
        }
        if prefs != *self.preferences() {
            // The API reports a failed save with a localized error toast.
            let _ = self.set_preferences(prefs);
        }
        self.apply_theme(ctx);
    }

    fn about_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(self.tr("about.projectDescription", &[])).weak());
        for (page, icon, label) in [
            (
                HelpPage::Information,
                Icon::Information,
                "about.aboutButton",
            ),
            (HelpPage::Guide, Icon::Guide, "about.guideButton"),
        ] {
            let button = egui::Button::image_and_text(icon.image(ui.ctx()), self.tr(label, &[]))
                .image_tint_follows_text_color(true)
                .wrap();
            if ui.add_sized([ui.available_width(), 28.0], button).clicked() {
                self.help = Some(HelpDialog::new(page));
            }
        }
    }

    /// Apply saved styling before the first widget of a frame.
    pub fn apply_theme(&self, ctx: &egui::Context) {
        self.fonts.apply(ctx);
        let theme = self
            .themes
            .iter()
            .find(|theme| theme.id == self.preferences().theme)
            .unwrap_or(&self.themes[0]);
        let visuals = theme.visuals(self.preferences().dark_mode);
        crate::themes::glow::configure(
            ctx,
            &visuals,
            theme.id == crate::themes::glow::THEME && self.preferences().synthwave_glow,
        );
        ctx.set_visuals(visuals);
        let animation_time = if self.preferences().reduce_motion {
            0.0
        } else {
            0.1
        };
        if ctx.style().animation_time != animation_time {
            ctx.style_mut(|style| style.animation_time = animation_time);
        }
    }

    pub fn overlays(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let age = |notice: &Notice| now.saturating_duration_since(notice.created);
        let reduce_motion = self.preferences().reduce_motion;
        self.notices.retain(|notice| age(notice) < NOTICE_LIFETIME);
        if !self.notices.is_empty() {
            egui::Area::new("shell-toasts".into())
                .anchor(egui::Align2::RIGHT_TOP, [-12.0, 12.0])
                .order(egui::Order::Foreground)
                .fade_in(false)
                .show(ctx, |ui| {
                    ui.set_max_width(350.0);
                    let mut dismiss = None;
                    for (index, notice) in self.notices().enumerate() {
                        ui.scope(|ui| {
                            ui.multiply_opacity(notice_opacity(age(notice), reduce_motion, ctx));
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.strong(self.tr(notice.severity.title_key(), &[]));
                                    if ui.small_button("×").clicked() {
                                        dismiss = Some(index);
                                    }
                                });
                                // egui labels treat content as plain text, not HTML or Markdown.
                                ui.label(&notice.message);
                            });
                        });
                    }
                    if let Some(index) = dismiss {
                        self.notices.remove(index);
                        ctx.request_repaint();
                    }
                });
        }
        if let Some(confirmation) = self.confirmation() {
            let mut answer = None;
            let modal = egui::Modal::new("shell-confirmation".into()).show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.heading(&confirmation.title);
                ui.label(&confirmation.message);
                ui.horizontal(|ui| {
                    if ui.button(self.tr("common.cancel", &[])).clicked() {
                        answer = Some(false);
                    }
                    if ui.button(self.tr("common.confirm", &[])).clicked() {
                        answer = Some(true);
                    }
                });
            });
            if modal.should_close() {
                answer = Some(false);
            }
            if let Some(answer) = answer {
                self.resolve_confirmation(answer);
            }
        } else if self.advanced_settings {
            let mut prefs = self.preferences().clone();
            let mut close = false;
            let modal = egui::Modal::new("advanced-settings".into()).show(ctx, |ui| {
                ui.set_width(420.);
                let screen_height = ctx.content_rect().height();
                if self.preferences().reduce_motion {
                    // The modal starts layout with its previous size. Let the scroll area
                    // use the full height limit so a section can open in one frame.
                    ui.set_max_height(screen_height);
                }
                ui.heading(self.tr("graphics.advanced", &[]));
                egui::ScrollArea::vertical()
                    .max_height((screen_height - 140.).max(100.))
                    .show(ui, |ui| {
                        egui::CollapsingHeader::new(self.tr("settings.app", &[]))
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::ComboBox::from_label(self.tr("settings.language.label", &[]))
                                    .selected_text(match prefs.language {
                                        Language::Spanish => "Español",
                                        Language::English => "English",
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut prefs.language,
                                            Language::Spanish,
                                            "Español",
                                        );
                                        ui.selectable_value(
                                            &mut prefs.language,
                                            Language::English,
                                            "English",
                                        );
                                    });
                                self.theme_ui(ui, &mut prefs);
                                if prefs.theme == crate::themes::glow::THEME {
                                    ui.checkbox(
                                        &mut prefs.synthwave_glow,
                                        self.tr("theme.glow", &[]),
                                    );
                                }
                                ui.add_enabled_ui(prefs.theme == "default", |ui| {
                                    icons::checkbox(
                                        ui,
                                        Icon::DarkMode,
                                        &mut prefs.dark_mode,
                                        self.tr("settings.darkMode.dark", &[]),
                                    );
                                });
                                ui.checkbox(
                                    &mut prefs.reduce_motion,
                                    self.tr("settings.reduceMotion", &[]),
                                );
                                ui.separator();
                                self.font_ui(ui, &mut prefs);
                            });
                        egui::CollapsingHeader::new(self.tr("graphics.section", &[]))
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::ComboBox::from_label(self.tr("roads.resolution", &[]))
                                    .selected_text(
                                        self.tr(self.road_appearance.resolution.key(), &[]),
                                    )
                                    .show_ui(ui, |ui| {
                                        for quality in ca_gpu::RoadResolution::ALL {
                                            let text = self.tr(quality.key(), &[]);
                                            ui.selectable_value(
                                                &mut self.road_appearance.resolution,
                                                quality,
                                                text,
                                            );
                                        }
                                    });
                                ui.small(self.tr("roads.resolutionHelp", &[]));
                                ui.separator();
                                ui.strong(self.tr("graphics.exportQuality", &[]));
                                for quality in crate::graphics::ExportQuality::ALL {
                                    ui.radio_value(
                                        &mut prefs.export_quality,
                                        quality,
                                        self.tr(quality.key(), &[]),
                                    );
                                }
                                ui.small(self.tr("graphics.description", &[]));
                            });
                    });
                close = ui.button(self.tr("common.close", &[])).clicked();
            });
            if prefs != *self.preferences() {
                let motion_changed = prefs.reduce_motion != self.preferences().reduce_motion;
                if self.set_preferences(prefs).is_ok() && motion_changed {
                    ctx.request_repaint();
                }
            }
            if close || modal.should_close() {
                self.advanced_settings = false;
            }
        } else if let Some(mut help) = self.help.take()
            && !help.show(ctx, self.translator(), reduce_motion)
        {
            self.help = Some(help);
        }
    }

    pub fn loading(&mut self, ctx: &egui::Context, progress: f32, status_key: &str) {
        self.apply_theme(ctx);
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.35);
                ui.heading(self.tr("loading.title", &[]));
                ui.label(self.tr(status_key, &[]));
                let progress = progress.clamp(0., 1.);
                ui.add(egui::ProgressBar::new(progress));
                ui.label(format!("{:.0}%", progress * 100.));
            });
        });
        self.overlays(ctx);
    }
}
