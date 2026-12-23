use super::*;
use egui::{FullOutput, Rect, Shape, TextureId, pos2, vec2};

const DOT: &str =
    r#"{"calles":[{"nombre":"A","tipo":"conexion","tamano":1,"carriles":1,"x":50,"y":50}]}"#;

struct Scene {
    ctx: egui::Context,
    map: MapInteraction,
    overview: Minimap,
    rect: Rect,
}

impl Scene {
    fn new() -> Self {
        let mut map = MapInteraction::new([100., 100.], &[], vec![]);
        map.prepare_view([800., 800.]);
        let mut scene = Self {
            ctx: egui::Context::default(),
            map,
            overview: Minimap::default(),
            rect: Rect::from_min_size(pos2(20., 30.), vec2(200., 120.)),
        };
        scene.frame(0.);
        scene
    }

    fn frame(&mut self, time: f64) -> FullOutput {
        self.input(time, vec![])
    }

    fn input(&mut self, time: f64, events: Vec<egui::Event>) -> FullOutput {
        self.ctx.run(
            egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    self.overview.show(ui, self.rect, &mut self.map);
                });
            },
        )
    }
}

fn quad(frame: &FullOutput) -> &egui::Mesh {
    frame
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Mesh(mesh) if mesh.texture_id != TextureId::default() => Some(mesh.as_ref()),
            _ => None,
        })
        .unwrap()
}

fn assert_reused(frame: &FullOutput, id: TextureId) {
    assert_eq!(quad(frame).texture_id, id);
    assert!(frame.textures_delta.set.iter().all(|(i, _)| *i != id));
}

fn upload(frame: &FullOutput) -> &egui::ColorImage {
    let id = quad(frame).texture_id;
    let (_, delta) = frame
        .textures_delta
        .set
        .iter()
        .find(|(i, _)| *i == id)
        .unwrap();
    let egui::ImageData::Color(image) = &delta.image;
    image
}

#[test]
fn dot_and_viewport_share_the_shifted_center_at_both_scales() {
    let mut scene = Scene::new();
    scene
        .overview
        .sync(&MapDocument::parse(DOT).unwrap(), 1, [5., 2.]);
    assert!(scene.map.set_view([15.5, 12.5], 10.));
    for scale in [1, 2] {
        scene.ctx.set_pixels_per_point(scale as f32);
        let frame = scene.frame(scale as f64);
        let image = upload(&frame);
        assert_eq!(image.size, [200 * scale, 120 * scale]);
        // 1.5 world units fit in 120 points. The dot has a 40-point radius.
        assert_eq!(image[(100 * scale, 60 * scale)], egui::Color32::LIGHT_GRAY);
        assert_eq!(image[(138 * scale, 60 * scale)].a(), 255);
        assert_eq!(image[(142 * scale, 60 * scale)].a(), 0);
        assert_eq!(image[(132 * scale, 92 * scale)].a(), 0);
        assert_eq!(quad(&frame).calc_bounds(), scene.rect);
        let center = pos2(120., 90.);
        assert_eq!(scene.overview.world_at(scene.rect, center), [15.5, 12.5]);
        assert!(frame.shapes.iter().any(|s| matches!(&s.shape,
            Shape::Rect(r) if r.stroke.color == egui::Color32::YELLOW && r.rect.center().distance(center) < 0.01)));
    }
}

#[test]
fn ring_covers_the_closing_segment_and_leaves_the_center_empty() {
    let mut scene = Scene::new();
    let ring = MapDocument::parse(
        r#"{"calles":[{"nombre":"Ring","tipo":"conexion",
        "tamano":16,"carriles":1,"geometryType":"roundabout","innerRadius":10,
        "startAngle":0,"x":200,"y":100}]}"#,
    )
    .unwrap();
    scene.overview.sync(&ring, 1, [0.; 2]);
    for scale in [1, 2] {
        scene.ctx.set_pixels_per_point(scale as f32);
        let frame = scene.frame(scale as f64);
        let image = upload(&frame);
        // The seam runs from (146, 51) to (146, 69). At x=153 its
        // midpoint is inside the stroke but outside both round caps.
        for (x, y) in [(153, 60), (54, 60), (100, 14), (100, 106)] {
            assert_eq!(image[(x * scale, y * scale)].a(), 255);
        }
        assert_eq!(image[(100 * scale, 60 * scale)].a(), 0);
        assert_eq!(image[(40 * scale, 60 * scale)].a(), 0);
    }
}

#[test]
fn resizing_reuses_the_image_at_the_current_world_fit_until_stable() {
    let mut scene = Scene::new();
    scene
        .overview
        .sync(&MapDocument::parse(DOT).unwrap(), 1, [0.; 2]);
    let first = scene.frame(1.);
    let id = quad(&first).texture_id;
    assert_eq!(upload(&first).size, [200, 120]);
    for i in 1..=5 {
        scene.rect.set_width(200. - i as f32 * 20.);
        let frame = scene.frame(1. + f64::from(i) * 0.04);
        assert_reused(&frame, id);
        let bounds = quad(&frame).calc_bounds();
        assert!(bounds.center().distance(scene.rect.center()) < 0.01);
        assert!((bounds.height() - scene.rect.width().min(120.)).abs() < 0.01);
    }
    assert_eq!(upload(&scene.frame(2.)).size, [100, 120]);
}

#[test]
fn shrinking_a_thin_lane_keeps_it_visible_without_uploading_every_frame() {
    let mut scene = Scene::new();
    let doc = MapDocument::parse(
        r#"{"calles":[{"nombre":"A","tipo":"conexion",
        "tamano":400,"carriles":1,"x":0,"y":0}]}"#,
    )
    .unwrap();
    scene.overview.sync(&doc, 1, [0.; 2]);
    let id = quad(&scene.frame(1.)).texture_id;
    scene.rect.set_width(50.);
    let shrinking = scene.frame(1.01);
    let preview = upload(&shrinking);
    assert!(preview[(25, 60)].a() >= 128);
    for width in [48., 46., 44., 42.] {
        scene.rect.set_width(width);
        assert_reused(&scene.frame(1.1 - f64::from(width) * 0.001), id);
    }
    assert_eq!(upload(&scene.frame(2.)).size, [42, 120]);
}

#[test]
fn ticks_pan_zoom_and_drag_keep_the_texture_but_edits_replace_pixels() {
    let mut scene = Scene::new();
    let mut doc = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"A","tipo":"conexion","tamano":400,"carriles":1,"x":0,"y":0},
        {"nombre":"B","tipo":"conexion","tamano":1,"carriles":1,"x":50,"y":200}
    ]}"#,
    )
    .unwrap();
    scene.overview.sync(&doc, 1, [0.; 2]);
    let first = scene.frame(1.);
    let id = quad(&first).texture_id;
    assert_eq!(upload(&first)[(100, 60)].a(), 0);
    doc.tick();
    scene.overview.sync(&doc, 1, [0.; 2]);
    assert!(scene.map.set_view([30., 25.], 40.));
    let start = pos2(45., 105.);
    for time in 2..=5 {
        if time == 3 {
            scene.map.center_on([50., 50.]);
        }
        let events = match time {
            4 => vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
            5 => vec![egui::Event::PointerMoved(pos2(55., 105.))],
            _ => vec![],
        };
        let frame = scene.input(time as f64, events);
        assert_reused(&frame, id);
    }
    assert!((scene.map.camera().unwrap().screen_to_world([400., 400.])[0] - 70.).abs() < 0.1);
    assert!(doc.delete_street(1));
    scene.overview.sync(&doc, 2, [0.; 2]);
    let edit = scene.frame(6.);
    assert_eq!(quad(&edit).texture_id, id);
    let image = upload(&edit);
    for x in [0, 100, 199] {
        assert!(image[(x, 60)].a() >= 120);
        assert_eq!(image[(x, 61)].a(), 0);
    }
}

#[test]
fn replacement_frees_each_old_texture_even_when_revisions_match() {
    let mut scene = Scene::new();
    let doc = MapDocument::parse(DOT).unwrap();
    scene.overview.sync(&doc, 0, [0.; 2]);
    let mut old = quad(&scene.frame(1.)).texture_id;
    for time in 2..=5 {
        scene.overview.invalidate_geometry();
        scene.overview.sync(&doc, 0, [0.; 2]);
        let frame = scene.frame(time as f64);
        assert!(frame.textures_delta.free.contains(&old));
        assert_ne!(quad(&frame).texture_id, old);
        assert_eq!(upload(&frame).size, [200, 120]);
        old = quad(&frame).texture_id;
    }
    scene.overview.invalidate_geometry();
    scene.overview.sync(&MapDocument::empty(), 0, [0.; 2]);
    let empty = scene.frame(6.);
    assert!(empty.textures_delta.free.contains(&old));
    assert!(
        !empty
            .shapes
            .iter()
            .any(|s| matches!(s.shape, Shape::Mesh(_)))
    );
}

#[test]
fn collapsed_minimap_skips_upload_and_large_image_stays_within_four_mib() {
    let mut scene = Scene::new();
    scene
        .overview
        .sync(&MapDocument::parse(DOT).unwrap(), 1, [0.; 2]);
    scene.rect.set_width(0.);
    assert!(scene.frame(1.).textures_delta.set.is_empty());
    scene.rect = Rect::from_min_size(pos2(20., 30.), vec2(4096., 4096.));
    assert_eq!(upload(&scene.frame(2.)).size, [1024, 1024]);
}

#[test]
fn growing_ring_refines_once_then_reuses_the_finer_preview() {
    let mut scene = Scene::new();
    let doc = MapDocument::parse(
        r#"{"calles":[{"nombre":"Ring","tipo":"conexion","tamano":129,
        "carriles":2,"geometryType":"roundabout","innerRadius":100,
        "startAngle":37,"x":200,"y":100}]}"#,
    )
    .unwrap();
    scene.rect.set_height(40.);
    scene.overview.sync(&doc, 1, [0.; 2]);
    let id = quad(&scene.frame(1.)).texture_id;
    let low = scene.overview.geometry_stats().retained_endpoints;
    scene.rect.set_height(150.);
    let preview = scene.frame(1.01);
    assert_eq!(upload(&preview).size, [200, 150]);
    assert!(scene.overview.geometry_stats().retained_endpoints > low);
    scene.rect.set_height(160.);
    assert_reused(&scene.frame(1.02), id);
    assert_eq!(upload(&scene.frame(2.)).size, [200, 160]);
}

#[test]
fn display_scale_change_recomputes_simplified_geometry() {
    let mut scene = Scene::new();
    let doc = MapDocument::parse(
        r#"{"calles":[{"nombre":"Big","tipo":"conexion","tamano":129,
        "carriles":2,"geometryType":"roundabout","innerRadius":100,
        "startAngle":0,"x":200,"y":100}]}"#,
    )
    .unwrap();
    scene.overview.sync(&doc, 1, [0.; 2]);
    let first = scene.frame(1.);
    let id = quad(&first).texture_id;
    let low = scene.overview.geometry_stats().retained_endpoints;
    scene.ctx.set_pixels_per_point(2.);
    let second = scene.frame(2.);
    assert!(second.textures_delta.set.iter().any(|(i, _)| *i == id));
    let high = scene.overview.geometry_stats().retained_endpoints;
    assert!(high > low, "{low} -> {high}");
}

#[test]
#[ignore = "compare native coverage with a box-filtered 2x image"]
fn compare_sampling() {
    let mut scene = Scene::new();
    scene.rect.set_height(130.);
    scene.overview.sync(&benchmark::mixed(), 1, [0.; 2]);
    let first = scene.frame(1.);
    let native = upload(&first);
    scene.ctx.set_pixels_per_point(2.);
    let second = scene.frame(2.);
    let high = upload(&second);
    let mut error = 0.;
    let mut max_error = 0_f32;
    let mut covered = 0;
    for y in 0..130 {
        for x in 0..200 {
            let alpha = f32::from(native[(x, y)].a());
            let filtered = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .into_iter()
                .map(|(dx, dy)| f32::from(high[(2 * x + dx, 2 * y + dy)].a()))
                .sum::<f32>()
                / 4.;
            if alpha.max(filtered) > 0. {
                let diff = (alpha - filtered).abs();
                error += diff;
                max_error = max_error.max(diff);
                covered += 1;
            }
        }
    }
    println!(
        "{covered} covered pixels, absolute alpha difference: mean {}, max {max_error}",
        error / covered as f32
    );
}
