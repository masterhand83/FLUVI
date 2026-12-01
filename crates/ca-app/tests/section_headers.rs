use ca_app::icons::{self, Icon};
use eframe::egui;

#[test]
fn default_dark_headers_use_muted_blue_without_changing_links() {
    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::dark());
    let output = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            icons::section_button(ui, Icon::Tools, false, "Tools".into());
            assert_eq!(
                ui.visuals().hyperlink_color,
                egui::Visuals::dark().hyperlink_color
            );
        });
    });
    assert!(output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Rect(r)
            if r.fill == egui::Color32::from_rgb(53, 80, 110))
    }));
}

#[test]
fn section_headers_fill_the_row_and_remain_clickable_at_the_far_edge() {
    for width in [230., 400.] {
        let ctx = egui::Context::default();
        let mut open = false;
        let mut rect = egui::Rect::NOTHING;
        let accent = egui::Color32::from_rgb(0, 119, 255);
        let mut frame = |events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 500.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.visuals_mut().hyperlink_color = accent;
                        let available = ui.available_width();
                        let response = icons::section_button(ui, Icon::Tools, open, "Tools".into());
                        rect = response.rect;
                        assert!((rect.width() - available).abs() < 1.);
                        assert!(rect.height() >= 44.);
                        if response.clicked() {
                            open = !open;
                        }
                    });
                },
            )
        };
        frame(vec![]);
        let output = frame(vec![]);
        let header = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(r) if r.fill == accent => Some(r.rect),
                _ => None,
            })
            .expect("solid accent header");
        assert!(output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(t)
                if t.galley.text() == "Tools"
                    && t.galley.job.sections.iter()
                        .all(|section| section.format.color == egui::Color32::WHITE))
        }));
        let pos = egui::pos2(header.right() - 4., header.center().y);
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]);
        }
        assert!(open, "the empty right side must toggle the section");
    }
}
