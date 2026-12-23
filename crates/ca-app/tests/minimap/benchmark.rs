use super::*;
use egui::{Rect, Shape, TextureId, epaint::Primitive, pos2, vec2};
use std::time::{Duration, Instant};

const SCREEN: egui::Vec2 = vec2(800., 600.);
const OVERVIEW: egui::Vec2 = vec2(200., 130.);

#[test]
fn million_cells_need_only_two_endpoints_per_lane() {
    let mut overview = Minimap::default();
    overview.sync(&straight(4000), 1, [0.; 2]);
    let stats = overview.geometry_stats();
    assert_eq!(stats.retained_endpoints, 8_000);
    assert_eq!(stats.temporary_endpoints, 0);
    let mut lanes = 0;
    overview.visit_lanes(0.08, |path| {
        assert_eq!(path.len(), 2);
        assert_eq!(path[1][0] - path[0][0], 249.);
        lanes += 1;
    });
    assert_eq!(lanes, 4000);
}

fn straight(lanes: usize) -> MapDocument {
    let streets: Vec<_> = (0..lanes)
        .map(|i| {
            serde_json::json!({
                "nombre": format!("road{i}"), "tipo":"conexion", "tamano":250,
                "carriles":1, "x": i % 10 * 251 * 5, "y": i / 10 * 4 * 5
            })
        })
        .collect();
    MapDocument::parse(&serde_json::json!({"calles": streets}).to_string()).unwrap()
}

pub(super) fn mixed() -> MapDocument {
    MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Curve","tipo":"conexion","tamano":23,"carriles":2,
         "esCurva":true,"bezierGeometry":true,"vertices":[],"angulo":0,
         "x":10,"y":20,"endX":110,"endY":20,"bezierControls":[{"x":60,"y":70}]},
        {"nombre":"Ring","tipo":"conexion","tamano":16,"carriles":2,
         "geometryType":"roundabout","innerRadius":10,"startAngle":0,"x":200,"y":100},
        {"nombre":"Dot","tipo":"conexion","tamano":1,"carriles":1,"x":50,"y":100}
    ]}"#,
    )
    .unwrap()
}

#[derive(Debug, Default, PartialEq)]
struct Work {
    points: usize,
    vertices: usize,
    indices: usize,
    updates: usize,
}

const FIRST_QUAD: Work = Work {
    points: 0,
    vertices: 4,
    indices: 6,
    updates: 1,
};

struct Sample {
    sync: Duration,
    ui: Duration,
    tessellation: Duration,
    work: Work,
    sync_endpoints: usize,
    retained_endpoints: usize,
    temporary_endpoints: usize,
}

struct Harness {
    ctx: egui::Context,
    map: MapInteraction,
}

impl Harness {
    fn new() -> Self {
        let mut map = MapInteraction::new([2510., 1600.], &[], vec![]);
        map.prepare_view([SCREEN.x, SCREEN.y]);
        assert!(map.set_view([10., 10.], 100.));
        let mut harness = Self {
            ctx: egui::Context::default(),
            map,
        };
        // Let egui size and reveal its foreground Area before measuring a fresh minimap.
        let mut empty = Minimap::default();
        for _ in 0..4 {
            harness.paint(&mut empty);
        }
        harness
    }

    fn paint(&mut self, overview: &mut Minimap) -> Sample {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            ..Default::default()
        };
        let rect = Rect::from_min_size(pos2(500., 400.), OVERVIEW);
        let start = Instant::now();
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                overview.show(ui, rect, &mut self.map);
            });
        });
        let ui = start.elapsed();
        self.measure_roads(output, ui)
    }

    fn measure_roads(&self, mut output: egui::FullOutput, ui: Duration) -> Sample {
        // This scene contains only the minimap. Panel, background, border and
        // camera use rectangles. The road layer uses paths/dots or an image.
        let mut work = Work::default();
        output.shapes.retain(|s| match &s.shape {
            Shape::Path(path) => {
                work.points += path.points.len();
                true
            }
            Shape::Circle(_) => {
                work.points += 1;
                true
            }
            Shape::Mesh(mesh) => mesh.texture_id != TextureId::default(),
            _ => false,
        });
        work.updates = output
            .textures_delta
            .set
            .iter()
            .filter(|(id, _)| {
                output
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Mesh(mesh) if mesh.texture_id == *id))
            })
            .count();
        let start = Instant::now();
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let tessellation = start.elapsed();
        for job in jobs {
            if let Primitive::Mesh(mesh) = job.primitive {
                work.vertices += mesh.vertices.len();
                work.indices += mesh.indices.len();
            }
        }
        Sample {
            sync: Duration::ZERO,
            ui,
            tessellation,
            work,
            sync_endpoints: 0,
            retained_endpoints: 0,
            temporary_endpoints: 0,
        }
    }

    fn frame(&mut self, overview: &mut Minimap, doc: &MapDocument, revision: u64) -> Sample {
        let start = Instant::now();
        overview.sync(doc, revision, [0.; 2]);
        let sync = start.elapsed();
        let sync_endpoints = overview.geometry_stats().retained_endpoints;
        let mut sample = self.paint(overview);
        let stats = overview.geometry_stats();
        sample.sync = sync;
        sample.sync_endpoints = sync_endpoints;
        sample.retained_endpoints = stats.retained_endpoints;
        sample.temporary_endpoints = stats.temporary_endpoints;
        sample
    }
}

#[test]
fn small_control_excludes_overlays_and_counts_road_output() {
    let mut ui = Harness::new();
    let mut overview = Minimap::default();
    let _unrelated = ui.ctx.load_texture(
        "unrelated",
        egui::ColorImage::filled([1, 1], egui::Color32::WHITE),
        Default::default(),
    );
    let empty = ui.paint(&mut overview);
    assert_eq!(empty.work, Work::default());

    overview.sync(&straight(4), 1, [0.; 2]);
    let first = ui.paint(&mut overview);
    assert_eq!(first.work, FIRST_QUAD);
    assert_eq!(
        ui.paint(&mut overview).work,
        Work {
            updates: 0,
            ..FIRST_QUAD
        }
    );
}

#[test]
fn mixed_control_uses_one_road_quad() {
    let doc = mixed();
    assert!(doc.layout()[0].bezier.is_some());
    assert!(doc.layout()[1].roundabout.is_some());
    let mut overview = Minimap::default();
    overview.sync(&doc, 1, [0.; 2]);
    assert_eq!(Harness::new().paint(&mut overview).work, FIRST_QUAD);
}

fn distribution(mut values: Vec<Duration>) -> String {
    values.sort_unstable();
    let n = values.len();
    let median = (values[(n - 1) / 2] + values[n / 2]) / 2;
    let p95 = values[(95 * n).div_ceil(100) - 1];
    format!(
        "{:.3}/{:.3}",
        median.as_secs_f64() * 1e6,
        p95.as_secs_f64() * 1e6
    )
}

fn report(phase: &str, samples: &[Sample]) {
    let work = &samples[0].work;
    assert!(
        samples.iter().all(|s| s.work == *work),
        "{phase}: unstable counts"
    );
    let stats = (
        samples[0].sync_endpoints,
        samples[0].retained_endpoints,
        samples[0].temporary_endpoints,
    );
    assert!(
        samples.iter().all(|s| {
            (
                s.sync_endpoints,
                s.retained_endpoints,
                s.temporary_endpoints,
            ) == stats
        }),
        "{phase}: unstable geometry sizes"
    );
    let bytes = work.vertices * size_of::<egui::epaint::Vertex>() + work.indices * size_of::<u32>();
    println!(
        "{phase} n={} sync={} ui={} tess={} {work:?} mesh_bytes={bytes} sync_endpoints={} retained_endpoints={} temp_endpoints={}",
        samples.len(),
        distribution(samples.iter().map(|s| s.sync).collect()),
        distribution(samples.iter().map(|s| s.ui).collect()),
        distribution(samples.iter().map(|s| s.tessellation).collect()),
        stats.0,
        stats.1,
        stats.2
    );
}

fn run(name: &str, doc: MapDocument) {
    let (mut lanes, mut cells) = (0, 0);
    for street in doc.model().streets() {
        let config = street.config();
        lanes += config.carriles;
        cells += config.carriles * config.tamano;
    }
    let mut edited = doc.clone();
    assert!(edited.delete_street(doc.layout().len() - 1));
    let mut ui = Harness::new();
    println!(
        "{name}: lanes={lanes} cells={cells} {}x{} scale={}",
        OVERVIEW.x,
        OVERVIEW.y,
        ui.ctx.pixels_per_point()
    );
    let mut first = Vec::new();
    let mut unchanged = Vec::new();
    let mut pan = Vec::new();
    let mut edit = Vec::new();
    for _ in 0..20 {
        let mut overview = Minimap::default();
        ui.map.center_on([10., 10.]);
        first.push(ui.frame(&mut overview, &doc, 1));
        unchanged.push(ui.frame(&mut overview, &doc, 1));
        let before = ui.map.camera().unwrap().view();
        ui.map.center_on([30., 20.]);
        assert_ne!(before, ui.map.camera().unwrap().view());
        pan.push(ui.frame(&mut overview, &doc, 1));
        edit.push(ui.frame(&mut overview, &edited, 2));
    }
    report("cold/first", &first);
    report("unchanged", &unchanged);
    report("pan", &pan);
    report("delete", &edit);
}

#[test]
#[ignore = "opt-in CPU benchmark; see docs/ca-lab/minimap-performance.md"]
fn minimap_profile() {
    println!("CPU microseconds median/p95; mesh bytes inferred, GPU time unmeasured");
    for lanes in [4, 40, 400, 4000] {
        run("straight", straight(lanes));
    }
    run("mixed", mixed());
}
