//! Indexed offline help for the native app.
use super::{Language, Translator};
use crate::icons::{self, Icon};
use eframe::egui;
use serde_json::Value;
use std::sync::OnceLock;

const MAINTAINER: &str = "Robin Miguel Santiago Apreza";
const GITHUB: &str = "https://github.com/masterhand83";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum HelpPage {
    Information,
    Guide,
}

pub(super) struct HelpDialog {
    pub(super) page: HelpPage,
    topic: usize,
}

struct Topic {
    title: String,
    blocks: Vec<Block>,
}

struct Block {
    kind: Kind,
    text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Heading,
    Paragraph,
    Item,
    Step(usize),
    Code,
    Row,
}

struct Catalog {
    information: Vec<Topic>,
    guide: Vec<Topic>,
}

fn string(value: &Value) -> &str {
    value.as_str().expect("built-in help text")
}

fn paragraph(text: String) -> Block {
    Block {
        kind: Kind::Paragraph,
        text,
    }
}

fn legacy_block(block: &Value) -> Block {
    Block {
        kind: match string(&block["kind"]) {
            "heading" => Kind::Heading,
            "paragraph" => Kind::Paragraph,
            "item" => Kind::Item,
            "code" => Kind::Code,
            "row" => Kind::Row,
            kind => panic!("unknown help block: {kind}"),
        },
        text: string(&block["text"]).into(),
    }
}

fn information(source: &str, translator: &Translator, headings: [&str; 5]) -> Vec<Topic> {
    let source: Value = serde_json::from_str(source).expect("built-in legacy help JSON");
    let blocks = source["information"]["blocks"]
        .as_array()
        .expect("legacy information blocks");
    // The generated snapshot keeps its original layout and wording. Route its
    // reference material into v2 topics without showing obsolete browser advice.
    let [intro, model, files, warnings, credits] = headings.map(|title| {
        blocks
            .iter()
            .position(|block| block["kind"] == "heading" && block["text"] == title)
            .expect("legacy information heading")
    });
    let tr = |key| translator.tr(key, &[]);
    let mut overview = vec![paragraph(tr("aboutModal.overviewLead"))];
    overview.extend(blocks[intro + 1..model].iter().map(legacy_block));
    let mut model_blocks: Vec<Block> = Vec::new();
    for block in blocks[model + 1..files].iter().map(legacy_block) {
        if block.kind == Kind::Row
            && let Some(previous) = model_blocks
                .last_mut()
                .filter(|previous| previous.kind == Kind::Row)
        {
            previous.text.push('\n');
            previous.text.push_str(&block.text);
        } else {
            model_blocks.push(block);
        }
    }
    let mut map_files = vec![paragraph(tr("aboutModal.filesLead"))];
    map_files.extend(
        blocks[files + 1..warnings]
            .iter()
            .filter(|block| block["kind"] == "code")
            .map(legacy_block),
    );
    let mut original_credits = vec![Block {
        kind: Kind::Heading,
        text: tr("aboutModal.originalTeam"),
    }];
    original_credits.extend(blocks[credits + 2..].iter().map(legacy_block));
    vec![
        Topic {
            title: tr("aboutModal.overview"),
            blocks: overview,
        },
        Topic {
            title: tr("aboutModal.model"),
            blocks: model_blocks,
        },
        Topic {
            title: tr("aboutModal.files"),
            blocks: map_files,
        },
        Topic {
            title: tr("aboutModal.credits"),
            blocks: original_credits,
        },
    ]
}

fn guide(source: &str) -> Vec<Topic> {
    let topics: Vec<Value> = serde_json::from_str(source).expect("built-in guide JSON");
    topics
        .iter()
        .map(|topic| {
            let mut blocks = vec![paragraph(string(&topic["intro"]).into())];
            blocks.extend(
                topic["steps"]
                    .as_array()
                    .expect("guide steps")
                    .iter()
                    .enumerate()
                    .map(|(index, text)| Block {
                        kind: Kind::Step(index + 1),
                        text: string(text).into(),
                    }),
            );
            Topic {
                title: string(&topic["title"]).into(),
                blocks,
            }
        })
        .collect()
}

fn catalog(language: Language) -> &'static Catalog {
    static ES: OnceLock<Catalog> = OnceLock::new();
    static EN: OnceLock<Catalog> = OnceLock::new();
    let (cache, original, native, headings) = match language {
        Language::English => (
            &EN,
            include_str!("help/en.json"),
            include_str!("help/guide-en.json"),
            [
                "1 Introduction",
                "2 Algorithms",
                "3 File Format",
                "4 Warnings",
                "5 Credits",
            ],
        ),
        Language::Spanish => (
            &ES,
            include_str!("help/es.json"),
            include_str!("help/guide-es.json"),
            [
                "1 Introducción",
                "2 Algoritmos",
                "3 Formato de Archivos",
                "4 Advertencias",
                "5 Créditos",
            ],
        ),
    };
    cache.get_or_init(|| Catalog {
        information: information(original, &Translator::new(language), headings),
        guide: guide(native),
    })
}

impl HelpDialog {
    pub(super) fn new(page: HelpPage) -> Self {
        Self { page, topic: 0 }
    }

    /// Returns true when the user dismisses the modal.
    pub(super) fn show(&mut self, ctx: &egui::Context, translator: &Translator) -> bool {
        let catalog = catalog(translator.language());
        let (icon, title, topics) = match self.page {
            HelpPage::Information => (Icon::About, "aboutModal.title", &catalog.information),
            HelpPage::Guide => (Icon::Guide, "aboutModal.guideTitle", &catalog.guide),
        };
        let tr = |key| translator.tr(key, &[]);
        let modal = egui::Modal::new("shell-help".into()).show(ctx, |ui| {
            let screen = ctx.content_rect();
            let width = (screen.width() - 48.0).clamp(120.0, 720.0);
            let height = (screen.height() - 175.0).clamp(55.0, 320.0);
            ui.set_width(width);
            ui.small(format!("FLUVI 2 · {}", tr("aboutModal.simulator")));
            icons::heading(ui, icon, tr(title));
            ui.separator();

            if width >= 460.0 {
                ui.horizontal_top(|ui| {
                    egui::Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .corner_radius(4)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(162.0);
                                ui.set_min_height(height - 16.0);
                                ui.small(tr("aboutModal.topics"));
                                for (index, topic) in topics.iter().enumerate() {
                                    let button =
                                        egui::Button::selectable(self.topic == index, &topic.title)
                                            .frame_when_inactive(true)
                                            .wrap();
                                    if ui.add_sized([ui.available_width(), 28.0], button).clicked()
                                    {
                                        self.topic = index;
                                    }
                                }
                            });
                        });
                    ui.vertical(|ui| self.article(ui, topics, height));
                });
            } else {
                egui::ComboBox::from_id_salt("help-topics")
                    .width(ui.available_width())
                    .selected_text(&topics[self.topic].title)
                    .show_ui(ui, |ui| {
                        for (index, topic) in topics.iter().enumerate() {
                            ui.selectable_value(&mut self.topic, index, &topic.title);
                        }
                    });
                self.article(ui, topics, height - 28.0);
            }

            ui.separator();
            if self.page == HelpPage::Information {
                ui.strong(MAINTAINER);
                ui.small(tr("aboutModal.maintainer"));
                ui.hyperlink_to("GitHub · @masterhand83", GITHUB);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.button(tr("common.close")).clicked()
            })
            .inner
        });
        modal.inner || modal.should_close()
    }

    fn article(&self, ui: &mut egui::Ui, topics: &[Topic], height: f32) {
        let topic = &topics[self.topic];
        egui::ScrollArea::vertical()
            .id_salt(("help-article", self.page, self.topic))
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                ui.heading(&topic.title);
                ui.add_space(5.0);
                for (index, block) in topic.blocks.iter().enumerate() {
                    match block.kind {
                        Kind::Heading => {
                            ui.add_space(5.0);
                            ui.strong(&block.text);
                        }
                        Kind::Item => {
                            ui.horizontal_top(|ui| {
                                ui.label("•");
                                ui.add(egui::Label::new(&block.text).wrap());
                            });
                        }
                        Kind::Step(number) => {
                            ui.horizontal_top(|ui| {
                                ui.strong(format!("{number}."));
                                ui.add(egui::Label::new(&block.text).wrap());
                            });
                            ui.add_space(4.0);
                        }
                        Kind::Code | Kind::Row => {
                            egui::ScrollArea::horizontal()
                                .id_salt(("help-example", index))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&block.text).monospace(),
                                        )
                                        .extend(),
                                    );
                                });
                        }
                        Kind::Paragraph => {
                            ui.add(egui::Label::new(&block.text).wrap());
                        }
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn information_retains_the_rule_table_map_example_and_original_credits() {
        for language in [Language::English, Language::Spanish] {
            let topics = &catalog(language).information;
            let model = &topics[1].blocks;
            let table = model.iter().find(|block| block.kind == Kind::Row).unwrap();
            assert_eq!(table.text.lines().count(), 9);
            let example = topics[2]
                .blocks
                .iter()
                .find(|block| block.kind == Kind::Code)
                .unwrap();
            let example: Value = serde_json::from_str(&example.text).unwrap();
            assert_eq!(example["calles"][0]["carriles"], 3);
            assert_eq!(example["edificios"][0]["label"], "ESCOM");
            for credit in [
                "Connor Urbano Mendoza",
                "Luis Gael Molina Figueroa",
                "Denisse Márquez Morales",
                "Juárez Martínez Genaro",
                "Maldonado Castillo Idalia",
                "Artificial Life Robotics",
            ] {
                assert!(
                    topics[3]
                        .blocks
                        .iter()
                        .any(|block| block.text.contains(credit)),
                    "{credit}"
                );
            }
        }
    }
}
