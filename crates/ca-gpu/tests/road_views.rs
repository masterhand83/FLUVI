//! Deterministic before/after review views. Set FLUVI_ROAD_VIEWS to an output folder.
use ca_core::map_json::MapDocument;
use ca_gpu::{Capture, CapturePlan, TrafficScene};

#[test]
fn fine_mixed_bend_has_in_lane_chevrons_and_contrasting_paint() {
    // Same view as the retained road-styles prototype at 1280 x 800, vertex -33°.
    let document = MapDocument::parse(
        r##"{
        "personalizacion":{"fondoMapa":{"preset":"custom","color":"#a6c7dc"}},
        "calles":[{"nombre":"Bend","tipo":"conexion","tamano":28,"carriles":4,
        "laneDirections":[1,1,-1,-1],"probabilidadSaltoDeCarril":0.1,"esCurva":true,
        "vertices":[{"indiceCelda":0,"anguloOffset":0},{"indiceCelda":10,"anguloOffset":-33},
        {"indiceCelda":20,"anguloOffset":0},{"indiceCelda":27,"anguloOffset":0}]}]}"##,
    )
    .unwrap();
    let scene = TrafficScene::from_document(&document);
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let span = [12.6338 * 1161. / 416., 12.6338];
    let view = ca_core::camera::WorldView {
        origin: [
            scene.shift()[0] + 13.4536 - span[0] / 2.,
            scene.shift()[1] - 3.5,
        ],
        span,
    };
    let plan = CapturePlan::viewport(view, [1161, 416]).unwrap();
    let image = Capture::start(&device, &queue, &scene, plan, Default::default(), &[])
        .unwrap()
        .read_on_worker(&device)
        .unwrap();
    if let Ok(folder) = std::env::var("FLUVI_ROAD_VIEWS") {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(std::path::Path::new(&folder).join("fine.rgba"), &image.rgba).unwrap();
    }
    let pixels = image.rgba.as_chunks::<4>().0;
    let white = |x: usize, y: usize| pixels[y * 1161 + x][..3].iter().all(|&v| v > 245);
    // Left endpoint at x=137. The two upper arrows face right; the lower two face left.
    for (y, forward) in [(66, true), (99, true), (132, false), (165, false)] {
        assert_eq!(white(159, y), forward, "right tip, row {y}");
        assert_eq!(white(148, y), !forward, "left tip, row {y}");
    }
    for rgb in [[255, 207, 156], [239, 234, 255], [48, 48, 74]] {
        assert!(
            pixels.iter().filter(|p| p[..3] == rgb).count() > 300,
            "{rgb:?}"
        );
    }
}

#[test]
fn deterministic_views_cover_all_road_shapes() {
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../ca-core/tests/fixtures/bezier-v1.json")).unwrap();
    let streets = [
        (
            "straight",
            serde_json::json!({"nombre":"Straight","tipo":"conexion","tamano":20,"carriles":2}),
        ),
        (
            "legacy",
            serde_json::json!({"nombre":"Legacy","tipo":"conexion","tamano":20,"carriles":2,
            "esCurva":true,"vertices":[{"indiceCelda":0,"anguloOffset":0},{"indiceCelda":19,"anguloOffset":60}]}),
        ),
        ("bezier", fixtures[0]["street"].clone()),
        (
            "roundabout",
            serde_json::json!({"nombre":"Ring","tipo":"conexion","tamano":16,"carriles":2,
            "x":0,"y":0,"geometryType":"roundabout","innerRadius":10,"startAngle":0}),
        ),
    ];
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    for (name, street) in streets {
        let document =
            MapDocument::parse(&serde_json::json!({"calles":[street]}).to_string()).unwrap();
        let scene = TrafficScene::from_document(&document);
        let image = Capture::start(
            &device,
            &queue,
            &scene,
            CapturePlan::whole_map(&scene).unwrap(),
            Default::default(),
            &[],
        )
        .unwrap()
        .read_on_worker(&device)
        .unwrap();
        assert!(
            image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[..3] == [48, 48, 74])
                .count()
                > 300,
            "{name} has a visible surface"
        );
        if let Ok(folder) = std::env::var("FLUVI_ROAD_VIEWS") {
            std::fs::create_dir_all(&folder).unwrap();
            let mut ppm =
                format!("P6\n{} {}\n255\n", image.pixels[0], image.pixels[1]).into_bytes();
            for pixel in image.rgba.as_chunks::<4>().0 {
                ppm.extend_from_slice(&pixel[..3]);
            }
            std::fs::write(
                std::path::Path::new(&folder).join(format!("{name}.ppm")),
                ppm,
            )
            .unwrap();
        }
    }
}
