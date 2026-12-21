use super::Translator;
use crate::shell::section_font;
use eframe::egui::{
    self, Align2, Color32, FontId, RichText, TextFormat, Ui, pos2, text::LayoutJob,
};
use std::time::Duration;

pub(super) fn show_intro(ui: &mut Ui, title: &str, translator: &Translator) {
    let tr = |key| translator.tr(key, &[]);
    let heading = section_font(ui.ctx());
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(490.0));
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(
            RichText::new(tr("aboutModal.filesFormat"))
                .font(FontId::new(11.0, heading.family.clone()))
                .color(ui.visuals().hyperlink_color),
        );
        ui.label(RichText::new(title).font(FontId::new(30.0, heading.family.clone())));
        ui.add_space(3.0);
        let mut lead = LayoutJob::default();
        for (index, part) in tr("aboutModal.filesLead").split("**").enumerate() {
            let mut font = if index % 2 == 0 {
                FontId::proportional(15.0)
            } else {
                heading.clone()
            };
            font.size = 15.0;
            lead.append(
                part,
                0.0,
                TextFormat {
                    line_height: Some(22.0),
                    ..TextFormat::simple(font, ui.visuals().text_color())
                },
            );
        }
        ui.add(egui::Label::new(lead).wrap());
        ui.add(
            egui::Label::new(
                RichText::new(tr("aboutModal.filesCompatibility"))
                    .size(13.0)
                    .weak(),
            )
            .wrap(),
        );
    });
    ui.add_space(10.0);
}

pub(super) fn show_example(ui: &mut Ui, source: &str, translator: &Translator) {
    let tr = |key| translator.tr(key, &[]);
    let visuals = ui.visuals();
    egui::Frame::new()
        .fill(visuals.code_bg_color)
        .stroke(visuals.window_stroke)
        .corner_radius(6)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut font = section_font(ui.ctx());
                    font.size = 18.0;
                    ui.label(RichText::new(tr("aboutModal.filesExample")).font(font));
                    ui.label(
                        RichText::new(tr("aboutModal.filesExampleCaption"))
                            .size(13.0)
                            .weak(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let id = ui.id().with("copy-status");
                    let now = ui.input(|input| input.time);
                    let copied =
                        ui.data(|data| data.get_temp::<f64>(id).is_some_and(|end| end > now));
                    let text = tr(if copied {
                        "aboutModal.filesCopied"
                    } else {
                        "aboutModal.filesCopy"
                    });
                    if ui
                        .add(egui::Button::new(text).min_size(egui::vec2(80.0, 26.0)))
                        .clicked()
                    {
                        ui.ctx().copy_text(source.to_owned());
                        ui.data_mut(|data| data.insert_temp(id, now + 2.0));
                        ui.ctx().request_repaint();
                        ui.ctx().request_repaint_after(Duration::from_secs(2));
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::horizontal()
                .id_salt("json-source")
                .show(ui, |ui| show_source(ui, source));
        });
}

fn show_source(ui: &mut Ui, source: &str) {
    let visuals = ui.visuals();
    let muted = visuals.weak_text_color();
    let stroke = visuals.window_stroke;
    let stripe = visuals
        .code_bg_color
        .lerp_to_gamma(visuals.window_fill, 0.55);
    let job = highlight(
        source,
        muted,
        visuals.dark_mode,
        &[visuals.code_bg_color, stripe],
    );
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let gutter = 32.0;
    let gap = 10.0;
    let width = ui.available_width().max(gutter + gap + galley.size().x);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let (margin, _) =
            ui.allocate_exact_size(egui::vec2(gutter, galley.size().y), egui::Sense::hover());
        let painter = ui.painter();
        for (index, row) in galley.rows.iter().enumerate() {
            let row_rect = row.rect().translate(margin.left_top().to_vec2());
            if index % 2 == 1 {
                let band = egui::Rect::from_min_max(
                    pos2(margin.left(), row_rect.top()),
                    pos2(margin.left() + width, row_rect.bottom()),
                );
                painter.rect_filled(band, 0.0, stripe);
            }
            painter.text(
                pos2(margin.right() - 7.0, row_rect.center().y),
                Align2::RIGHT_CENTER,
                (index + 1).to_string(),
                FontId::monospace(12.0),
                muted,
            );
        }
        painter.vline(margin.right(), margin.y_range(), stroke);
        ui.add(egui::Label::new(galley).selectable(true));
    });
}

fn highlight(source: &str, muted: Color32, dark: bool, backgrounds: &[Color32]) -> LayoutJob {
    let [key, string, number, literal] = if dark {
        [0xF5BCF0, 0xA8E4D4, 0xF9D590, 0xC9B4FF]
    } else {
        [0x831C70, 0x126454, 0x824C12, 0x6242A1]
    }
    .map(|rgb| {
        crate::contrast::against(
            Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
            backgrounds,
            crate::contrast::TEXT,
        )
    });
    let mut job = LayoutJob::default();
    let mut chars = source.char_indices().peekable();
    while let Some((start, first)) = chars.next() {
        let color = match first {
            '"' => {
                while let Some((_, ch)) = chars.next() {
                    match ch {
                        '\\' => {
                            chars.next();
                        }
                        '"' => break,
                        _ => {}
                    }
                }
                let end = chars.peek().map_or(source.len(), |&(i, _)| i);
                if source[end..].trim_start().starts_with(':') {
                    key
                } else {
                    string
                }
            }
            '0'..='9' | '-' => {
                while chars
                    .next_if(|&(_, ch)| ch.is_ascii_digit() || ".eE+-".contains(ch))
                    .is_some()
                {}
                number
            }
            't' | 'f' | 'n' => {
                while chars.next_if(|&(_, ch)| ch.is_ascii_lowercase()).is_some() {}
                literal
            }
            _ => {
                while chars
                    .next_if(|&(_, ch)| ch.is_whitespace() || "{}[]:,".contains(ch))
                    .is_some()
                {}
                muted
            }
        };
        let end = chars.peek().map_or(source.len(), |&(i, _)| i);
        job.append(
            &source[start..end],
            0.0,
            TextFormat {
                line_height: Some(21.0),
                ..TextFormat::simple(FontId::monospace(13.0), color)
            },
        );
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_highlight_keeps_source_and_colors_each_token_kind() {
        let source = "{\n  \"clé\": \"a\\\"b\", \"size\": -1.5e+2, \"active\": false\n}";
        let punctuation = Color32::GRAY;
        let job = highlight(source, punctuation, true, &[Color32::BLACK]);
        assert_eq!(job.text, source);

        for (text, rgb) in [
            ("\"clé\"", [245, 188, 240]),
            ("\"a\\\"b\"", [168, 228, 212]),
            ("-1.5e+2", [249, 213, 144]),
            ("false", [201, 180, 255]),
        ] {
            let section = job
                .sections
                .iter()
                .find(|section| &source[section.byte_range.clone()] == text)
                .unwrap();
            assert_eq!(
                section.format.color,
                Color32::from_rgb(rgb[0], rgb[1], rgb[2])
            );
        }
        assert_eq!(job.sections[0].format.color, punctuation);
    }
}
