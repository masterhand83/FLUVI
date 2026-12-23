use ca_app::{map::MapInteraction, minimap::Minimap};
use ca_core::map_json::MapDocument;
use eframe::egui;

#[path = "minimap/benchmark.rs"]
mod benchmark;
#[path = "minimap/raster.rs"]
mod raster;

#[test]
fn collapsed_overview_has_a_finite_location_and_cannot_pan() {
    let overview = Minimap::new([10., 20.], [110., 70.]);
    let mut map = MapInteraction::new([100., 50.], &[], vec![]);
    let view = map.prepare_view([800., 400.]);
    for size in [egui::vec2(0., 100.), egui::vec2(200., 0.), egui::Vec2::ZERO] {
        let rect = egui::Rect::from_min_size(egui::pos2(10., 20.), size);
        assert_eq!(overview.world_at(rect, rect.center()), [60., 45.]);
        assert!(overview.viewport(rect, view).is_finite());
        overview.move_camera(&mut map, rect, rect.min, [0.; 2]);
        assert_eq!(map.camera().unwrap().view().origin, view.origin);
    }
}

#[test]
fn tiny_overview_paints_finite_roads_and_viewport() {
    let ctx = egui::Context::default();
    let rect = egui::Rect::from_min_size(egui::pos2(20., 30.), egui::vec2(1., 2.));
    let mut map = MapInteraction::new([100., 50.], &[], vec![]);
    map.prepare_view([800., 400.]);
    let mut overview = Minimap::default();
    let doc = MapDocument::parse(
        r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":2,"carriles":1,"x":0,"y":0}]}"#,
    )
    .unwrap();
    overview.sync(&doc, 1, [10., -5.]);
    let mut paint = || {
        ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| overview.show(ui, rect, &mut map));
        })
    };
    paint();
    let frame = paint();
    let mut roads = 0;
    let mut rectangles = 0;
    for shape in frame.shapes.iter().filter(|s| s.clip_rect == rect) {
        match &shape.shape {
            egui::Shape::Mesh(mesh) => {
                assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                roads += 1;
            }
            egui::Shape::Rect(r) => {
                assert!(r.rect.is_finite());
                rectangles += 1;
            }
            _ => {}
        }
    }
    assert_eq!((roads, rectangles), (1, 3));
}

#[test]
fn overview_centers_wide_tall_empty_and_shifted_maps() {
    let rect = egui::Rect::from_min_size(egui::pos2(10., 20.), egui::vec2(100., 100.));
    let wide = Minimap::new([0., 0.], [100., 50.]);
    assert_eq!(wide.world_at(rect, rect.min), [0., -25.]);
    let tall = Minimap::new([0., 0.], [50., 100.]);
    assert_eq!(tall.world_at(rect, rect.max), [75., 100.]);

    let mut overview = Minimap::default();
    let dot = MapDocument::parse(
        r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":1,"carriles":1,"x":0,"y":0}]}"#,
    )
    .unwrap();
    overview.sync(&dot, 1, [10., -5.]);
    // One cell at (0.5, 0.5), padded by 0.75 on each side.
    assert_eq!(overview.world_at(rect, rect.min), [9.75, -5.25]);
    assert_eq!(overview.world_at(rect, rect.max), [11.25, -3.75]);
    overview.sync(&MapDocument::empty(), 2, [10., -5.]);
    assert_eq!(overview.world_at(rect, rect.center()), [0.5, 0.5]);
}

#[test]
fn mixed_fixture_keeps_reference_bounds_and_lane_count() {
    let doc = benchmark::mixed();
    let shift = [3.5, -2.25];
    let mut minimum = [f32::INFINITY; 2];
    let mut maximum = [f32::NEG_INFINITY; 2];
    let mut reference_lanes = 0;
    for (road, street) in doc.layout().iter().zip(doc.model().streets()) {
        let config = street.config();
        let cells = road.cells(config.carriles, config.tamano);
        for lane in cells.centers {
            reference_lanes += 1;
            for center in lane {
                let point = [center[0] + shift[0], center[1] + shift[1]];
                for (i, value) in point.into_iter().enumerate() {
                    minimum[i] = minimum[i].min(value - 0.75);
                    maximum[i] = maximum[i].max(value + 0.75);
                }
            }
        }
    }
    let mut overview = Minimap::default();
    overview.sync(&doc, 1, shift);
    let rect = egui::Rect::from_min_size(egui::pos2(10., 20.), egui::vec2(200., 130.));
    let center = [
        minimum[0].midpoint(maximum[0]),
        minimum[1].midpoint(maximum[1]),
    ];
    let mapped = overview.world_at(rect, rect.center());
    assert!((mapped[0] - center[0]).abs() < 0.001);
    assert!((mapped[1] - center[1]).abs() < 0.001);
    let mut paths = 0;
    let mut closed = 0;
    let mut dots = 0;
    overview.visit_lanes(2., |path| {
        paths += 1;
        assert!(!path.is_empty());
        if path.len() == 1 {
            dots += 1;
        }
        if path.len() > 2 && path[0] == path[path.len() - 1] {
            closed += 1;
        }
    });
    assert_eq!(paths, reference_lanes);
    assert_eq!(dots, 1);
    assert_eq!(closed, 2);
    assert!(overview.geometry_stats().retained_endpoints < 79);
}

#[test]
fn overview_coordinates_and_drag_target_match_the_main_camera() {
    let overview = Minimap::new([0., 0.], [100., 50.]);
    let rect = egui::Rect::from_min_size(egui::pos2(10., 20.), egui::vec2(200., 100.));
    assert_eq!(overview.world_at(rect, egui::pos2(160., 70.)), [75., 25.]);
    let mut map = MapInteraction::new([100., 50.], &[], vec![]);
    map.prepare_view([800., 400.]);
    overview.move_camera(&mut map, rect, egui::pos2(160., 70.), [0.; 2]);
    let camera = map.camera().unwrap();
    assert_eq!(camera.screen_to_world([400., 200.]), [75., 25.]);
    assert_eq!(
        overview.viewport(rect, camera.view()).center(),
        egui::pos2(160., 70.)
    );
}

#[test]
fn dragging_the_viewport_keeps_the_pointer_grab_offset_and_does_not_edit_the_map() {
    let document = MapDocument::parse(
        r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":100,"x":0,"y":0}]}"#,
    )
    .unwrap();
    let geometry = document.geometry();
    let mut map = MapInteraction::new([100., 50.], &geometry, vec!["A".into()]);
    map.configure(&document, [0.; 2]);
    map.prepare_view([800., 400.]);
    map.set_drawing(true);
    let mut minimap = Minimap::new([0., 0.], [100., 50.]);
    let ctx = egui::Context::default();
    ctx.style_mut(|style| style.animation_time = 0.);
    let rect = egui::Rect::from_min_size(egui::pos2(600., 280.), egui::vec2(200., 100.));
    // At fit, the viewport covers the overview. Grab 10 world units right of center.
    let start = egui::pos2(720., 330.);
    let end = egui::pos2(740., 340.);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    let mut run = |events| {
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(816., 416.),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let captured = minimap.captures(ctx, rect);
                    if ctx.input(|i| i.pointer.interact_pos().is_some()) {
                        assert!(captured);
                    }
                    minimap.show(ui, rect, &mut map);
                    map.set_building_input(captured);
                    let frame = map.show(ui, false);
                    assert!(frame.street_edit.is_none());
                    assert!(frame.clicked.is_none());
                    assert!(frame.picked_cell.is_none());
                    assert!(!frame.bulk_started);
                });
            },
        );
        (output, map.camera().unwrap().screen_to_world([400., 200.]))
    };
    run(vec![]);
    run(vec![egui::Event::PointerMoved(start), button(start, true)]);
    let (drag, center) = run(vec![egui::Event::PointerMoved(end)]);
    let viewport = drag
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Rect(r) if r.stroke.color == egui::Color32::YELLOW => {
                assert_eq!(shape.clip_rect, rect);
                Some(r.rect)
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(viewport.center(), egui::pos2(720., 340.));
    let outside = egui::pos2(550., 340.);
    run(vec![egui::Event::PointerMoved(outside)]);
    run(vec![button(outside, false)]);
    assert!((center[0] - 60.).abs() < 1e-4);
    assert!((center[1] - 30.).abs() < 1e-4);
    assert_eq!(map.selected(), None);
}

#[test]
fn click_recenters_without_zoom_and_cancelled_drags_do_not_resume() {
    let rect = egui::Rect::from_min_size(egui::pos2(50., 50.), egui::vec2(200., 100.));
    let start = egui::pos2(210., 100.);
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    for (case, focused, events, replace) in [
        ("Escape", true, vec![escape], false),
        ("focus loss", false, vec![], false),
        ("map replacement", true, vec![], true),
    ] {
        let ctx = egui::Context::default();
        let mut map = MapInteraction::new([100., 50.], &[], vec![]);
        map.prepare_view([800., 400.]);
        assert!(map.set_view([50., 25.], 40.));
        let mut minimap = Minimap::new([0., 0.], [100., 50.]);
        let mut frame = |overview: &mut Minimap, focused, events| {
            let _ = ctx.run(
                egui::RawInput {
                    focused,
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| overview.show(ui, rect, &mut map));
                },
            );
            map.camera().unwrap().view()
        };
        frame(&mut minimap, true, vec![]);
        let centered = frame(
            &mut minimap,
            true,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(centered.origin, [60., 15.]);
        assert_eq!(centered.span, [40., 20.]);
        if replace {
            minimap.invalidate_geometry();
            minimap.sync(&MapDocument::empty(), 0, [0.; 2]);
        }
        frame(&mut minimap, focused, events);
        let moved = frame(
            &mut minimap,
            true,
            vec![egui::Event::PointerMoved(rect.center())],
        );
        assert_eq!(moved, centered, "{case}");
    }
}
