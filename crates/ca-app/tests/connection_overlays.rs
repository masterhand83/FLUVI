use ca_app::{connections::ConnectionOverlays, shell::Shell};
use ca_core::camera::WorldView;
use ca_gpu::TrafficScene;
use eframe::egui::{self, Event, Modifiers, PointerButton};

#[test]
fn kite_keeps_its_tip_on_target_and_centers_on_a_reverse_lane_overlap() {
    use ca_core::{
        connections::{Connection, Mapping},
        map_json::MapDocument,
    };
    let mut doc = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"A","tipo":"conexion","tamano":4,"x":25,"y":25,"laneDirections":[-1]},
        {"nombre":"B","tipo":"conexion","tamano":4,"x":25,"y":25}
    ]}"#,
    )
    .unwrap();
    doc.add_connection(Connection::Lineal(Mapping {
        source_street: 0,
        source_lane: 0,
        source_cell: 0,
        destination_street: 1,
        destination_lane: 0,
        destination_cell: 0,
    }))
    .unwrap();
    let mut arrows = TrafficScene::from_document(&doc).connection_arrows();
    assert_eq!(arrows[0].endpoints[0], arrows[0].endpoints[1]);
    let ctx = egui::Context::default();
    let view = WorldView {
        origin: [0.; 2],
        span: [30.; 2],
    };
    // View size, gap in cells, expected tip, wing back, half-height and tail in points.
    for (size, gap, tip_x, back_x, half_height, tail_x) in [
        (600., 0., 55., 65., 6., None),
        (600., 0.1, 62., 52., 6., Some(47.)),
        (600., 20., 460., 450., 6., Some(60.)),
        (60., 20., 46., 40.5, 3.3, Some(6.)),
    ] {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(size));
        arrows[0].endpoints = [[3., 3.], [3. + gap, 3.]];
        let overlay = ConnectionOverlays::new(arrows.clone());
        let output = ctx.run(Default::default(), |ctx| {
            overlay.paint(&ctx.debug_painter(), view, rect);
        });
        let mut wings = Vec::new();
        let mut shafts = Vec::new();
        for s in output.shapes {
            match s.shape {
                egui::Shape::LineSegment { points, .. } => shafts.push(points),
                egui::Shape::QuadraticBezier(wing)
                    if wing.fill == egui::Color32::from_rgb(34, 197, 94) =>
                {
                    wings.push(wing.points)
                }
                _ => {}
            }
        }
        assert_eq!(wings.len(), 2);
        let y = size / 10.;
        for [tip, _, back] in wings {
            assert!(tip.distance(egui::pos2(tip_x, y)) < 0.001);
            assert!((back.x - back_x).abs() < 0.001);
            assert!(((back.y - y).abs() - half_height).abs() < 0.001);
        }
        if let Some(x) = tail_x {
            assert_eq!(shafts.len(), 2);
            assert!((shafts[0][0].x - x).abs() < 0.001);
        } else {
            assert!(shafts.is_empty());
        }
    }
}

#[test]
fn toolbar_hides_and_shows_every_arrow_at_physical_cell_centers() {
    let scene = TrafficScene::demo();
    let mut overlays = ConnectionOverlays::new(scene.connection_arrows());
    let ctx = egui::Context::default();
    let shell = Shell::load(None);
    let view = WorldView {
        origin: [0.0, 0.0],
        span: [36.0, 14.0],
    };
    let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(720.0, 280.0));
    let arrows: Vec<_> = overlays.screen_arrows(view, rect).collect();
    assert_eq!(arrows.len(), 4);
    for (actual, expected) in [
        (arrows[0].0, egui::pos2(680.0, 70.0)),
        (arrows[0].1, egui::pos2(60.0, 150.0)),
        (arrows[1].0, egui::pos2(60.0, 90.0)),
        (arrows[1].1, egui::pos2(680.0, 170.0)),
    ] {
        assert!(
            actual.distance(expected) < 0.001,
            "{actual:?} != {expected:?}"
        );
    }

    let mut button = egui::Rect::NOTHING;
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                button = overlays.show_toggle(ui, &shell).rect;
            });
        });
    }
    for expected in [0, 4] {
        for pressed in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    events: vec![
                        Event::PointerMoved(button.center()),
                        Event::PointerButton {
                            pos: button.center(),
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        overlays.show_toggle(ui, &shell);
                    });
                },
            );
        }
        assert_eq!(overlays.screen_arrows(view, rect).count(), expected);
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                overlays.show_toggle(ui, &shell);
                overlays.paint(ui.painter(), view, rect);
            });
        });
        let lines = output
            .shapes
            .iter()
            .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
            .count();
        assert_eq!(lines, expected * 2);
        assert_eq!(
            output
                .shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::QuadraticBezier(_)))
                .count(),
            expected * 4
        );
    }
}

#[test]
fn connection_validation_reasons_have_translations_in_both_languages() {
    use ca_app::shell::{Language, Translator};
    use ca_core::connections::ConnectionError;
    for language in [Language::English, Language::Spanish] {
        let translator = Translator::new(language);
        for reason in [
            ConnectionError::InvalidMapping,
            ConnectionError::Direction,
            ConnectionError::Duplicate,
            ConnectionError::NoActiveRows,
            ConnectionError::Weights,
            ConnectionError::SplitSource,
            ConnectionError::Probability,
        ] {
            let key = reason.translation_key();
            let message = translator.tr(key, &[]);
            assert_ne!(message, key);
            assert!(!message.is_empty());
        }
    }
}

#[test]
fn saved_connection_arrows_keep_their_type_colors_after_map_load() {
    use ca_core::{
        connections::{Connection, Mapping, MergeRow, WeightedRow},
        map_json::MapDocument,
    };
    let mut doc = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"A","tipo":"conexion","tamano":4,"x":25,"y":25},
        {"nombre":"B","tipo":"conexion","tamano":4,"x":75,"y":75}
    ]}"#,
    )
    .unwrap();
    let row = |source_cell, destination_cell| Mapping {
        source_street: 0,
        source_lane: 0,
        source_cell,
        destination_street: 1,
        destination_lane: 0,
        destination_cell,
    };
    doc.add_connection(Connection::Lineal(row(3, 0))).unwrap();
    doc.add_connection(Connection::Incorporacion(vec![MergeRow {
        mapping: row(2, 0),
        enabled: true,
    }]))
    .unwrap();
    doc.add_connection(Connection::Probabilistica(vec![
        WeightedRow {
            mapping: row(1, 1),
            weight: 0.6,
        },
        WeightedRow {
            mapping: row(1, 2),
            weight: 0.4,
        },
    ]))
    .unwrap();
    doc.add_connection(Connection::ProbabilityTrials(vec![WeightedRow {
        mapping: row(0, 3),
        weight: 0.35,
    }]))
    .unwrap();
    let loaded = MapDocument::parse(&doc.to_json()).unwrap();
    let scene = TrafficScene::from_document(&loaded);
    let overlays = ConnectionOverlays::new(scene.connection_arrows());
    let ctx = egui::Context::default();
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            overlays.paint(
                ui.painter(),
                WorldView {
                    origin: [0.0; 2],
                    span: [25.0; 2],
                },
                ui.max_rect(),
            );
        });
    });
    let lines: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| match s.shape {
            egui::Shape::LineSegment { points, stroke } => Some((points, stroke)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 10);
    for (arrow, rgb) in lines.as_chunks::<2>().0.iter().zip([
        [34, 197, 94],
        [249, 115, 22],
        [168, 85, 247],
        [168, 85, 247],
        [168, 85, 247],
    ]) {
        let color = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let [(outline_points, outline), (points, stroke)] = arrow;
        assert_eq!(outline_points, points);
        assert_eq!(outline.color, egui::Color32::BLACK);
        assert!(outline.width > stroke.width);
        assert_eq!(stroke.color, color);
    }
}
