use super::Translator;
use crate::shell::section_font;
use eframe::egui::{Align, FontFamily, FontId, Layout, RichText, Separator, Ui, vec2};

const ORIGINAL_DEVELOPERS: [(&str, &str); 3] = [
    ("Connor Urbano Mendoza", "soyconnor@outlook.com"),
    ("Luis Gael Molina Figueroa", "luisgaelmf@gmail.com"),
    ("Denisse Márquez Morales", "denissemarquez2704@gmail.com"),
];
const PROJECT_DIRECTORS: [&str; 2] = ["Juárez Martínez Genaro", "Maldonado Castillo Idalia"];
const INSTITUTION: [&str; 3] = [
    "Instituto Politécnico Nacional (IPN)",
    "Escuela Superior de Cómputo (ESCOM)",
    "Artificial Life Robotics (ALIROB)",
];

pub(super) fn show(ui: &mut Ui, title: &str, translator: &Translator) {
    let tr = |key| translator.tr(key, &[]);
    let face = section_font(ui.ctx()).family;
    let credit_name = |text| heading(text, 15.0, &face).line_height(Some(22.0));
    let link = |text| RichText::new(text).size(14.0).underline();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(8.0);
        ui.label(heading(title, 34.0, &face));
        ui.add_space(16.0);

        edition(ui, "FLUVI 1", &face);
        group(ui, tr("aboutModal.originalTeam"), &face, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (name, email) in ORIGINAL_DEVELOPERS {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(credit_name(name));
                    ui.hyperlink_to(link(email), format!("mailto:{email}"));
                });
            }
        });
        group(ui, tr("aboutModal.projectDirectors"), &face, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for name in PROJECT_DIRECTORS {
                ui.label(credit_name(name));
            }
        });
        group(ui, tr("aboutModal.institution"), &face, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for name in INSTITUTION {
                ui.label(credit_name(name));
            }
        });

        ui.add_space(24.0);
        edition(ui, "FLUVI 2", &face);
        group(
            ui,
            tr("aboutModal.developmentAndMaintenance"),
            &face,
            |ui| {
                ui.label(credit_name("Robin Miguel Santiago Apreza"));
                ui.label(RichText::new(tr("aboutModal.maintainer")).size(14.0).weak());
                ui.hyperlink_to(
                    link("GitHub · @masterhand83"),
                    "https://github.com/masterhand83",
                );
            },
        );
        ui.add_space(16.0);
    });
}

fn heading(text: impl Into<String>, size: f32, face: &FontFamily) -> RichText {
    RichText::new(text).font(FontId::new(size, face.clone()))
}

fn edition(ui: &mut Ui, title: &str, face: &FontFamily) {
    ui.add(Separator::default().spacing(1.0));
    ui.add_space(8.0);
    ui.label(heading(title, 22.0, face));
    ui.add_space(10.0);
}

fn group(ui: &mut Ui, title: String, face: &FontFamily, entries: impl FnOnce(&mut Ui)) {
    ui.add(Separator::default().spacing(1.0));
    ui.add_space(8.0);
    let width = ui.available_width();
    let label = heading(title, 15.0, face).line_height(Some(22.0)).weak();
    if width >= 420.0 {
        let role_width = width * 0.26;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui_with_layout(vec2(role_width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(role_width);
                ui.label(label);
            });
            ui.vertical(entries);
        });
    } else {
        ui.label(label);
        ui.add_space(4.0);
        entries(ui);
    }
    ui.add_space(8.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Language;
    use eframe::egui;

    #[test]
    fn credits_show_equal_name_styles_in_separate_version_sections() {
        for (language, original, current) in [
            (
                Language::English,
                "Original development team",
                "Developer and current maintainer",
            ),
            (
                Language::Spanish,
                "Equipo de desarrollo original",
                "Desarrollador y mantenedor actual",
            ),
        ] {
            let translator = Translator::new(language);
            for width in [570.0, 270.0] {
                let ctx = egui::Context::default();
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(width, 900.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            show(ui, &translator.tr("aboutModal.credits", &[]), &translator);
                        });
                    },
                );
                let text = |expected| {
                    output
                        .shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) if text.galley.text() == expected => Some(text),
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("Missing {expected}"))
                };
                let original_name = text("Connor Urbano Mendoza");
                let current_name = text("Robin Miguel Santiago Apreza");
                assert!(text("FLUVI 1").pos.y < original_name.pos.y);
                assert!(original_name.pos.y < text("FLUVI 2").pos.y);
                assert!(text("FLUVI 2").pos.y < current_name.pos.y);
                assert!(current_name.pos.y < text(current).pos.y);
                assert_eq!(
                    original_name.galley.job.sections[0].format,
                    current_name.galley.job.sections[0].format
                );
                if width > 420.0 {
                    assert!(text(original).pos.x < original_name.pos.x);
                } else {
                    assert_eq!(text(original).pos.x, original_name.pos.x);
                    assert!(text(original).pos.y < original_name.pos.y);
                }
                for preserved in [
                    "Luis Gael Molina Figueroa",
                    "Denisse Márquez Morales",
                    "Juárez Martínez Genaro",
                    "Maldonado Castillo Idalia",
                    "Instituto Politécnico Nacional (IPN)",
                    "Escuela Superior de Cómputo (ESCOM)",
                    "Artificial Life Robotics (ALIROB)",
                    "GitHub · @masterhand83",
                ] {
                    text(preserved);
                }
            }
        }
    }
}
