use eframe::egui;

pub(crate) fn card(ui: &mut egui::Ui, title: &str, detail: &str) {
    // A popup can inherit the previous frame's size, even for a different cell.
    // Reserve space for the popup frame and our inner padding on both sides.
    let width = (ui.ctx().content_rect().width() - 48.).clamp(1., 320.);
    ui.set_max_width(width + 16.);
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_max_width(width);
            ui.add(egui::Label::new(egui::RichText::new(title).size(19.).strong()).wrap());
            if !detail.is_empty() {
                let text = egui::RichText::new(detail)
                    .size(17.)
                    .color(ui.visuals().hyperlink_color);
                ui.add(egui::Label::new(text).wrap());
            }
        });
}

pub(crate) fn title(ui: &mut egui::Ui, text: &str) {
    card(ui, text, "");
}

#[test]
fn card_expands_after_short_label_at_window_edge() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 240.));
    let render = |name: &str| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                egui::Tooltip::always_open(
                    ctx.clone(),
                    egui::LayerId::background(),
                    egui::Id::new("cell"),
                    egui::Rect::from_center_size(egui::pos2(314., 120.), egui::vec2(8., 8.)),
                )
                .show(|ui| card(ui, name, "Lane 2 · Cell 14"));
            },
        )
    };
    render("A");
    render("A");
    let name = "Avenida Juan de Dios Bátiz";
    render(name);
    let output = render(name);
    let text = |label: &str| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t),
                _ => None,
            })
            .expect("visible tooltip text")
    };
    let heading = text(name);
    let detail = text("Lane 2 · Cell 14");
    assert_eq!(heading.galley.rows.len(), 1);
    assert_eq!(detail.galley.rows.len(), 1);
    assert!(heading.pos.y < detail.pos.y);
    assert!(screen.contains_rect(heading.visual_bounding_rect()));
}
