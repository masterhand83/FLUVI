use ca_core::{camera::WorldView, map_json::MapDocument};
use ca_gpu::{Capture, CapturePlan, TrafficScene};

#[test]
fn independent_road_colors_appear_in_surface_outer_edge_and_internal_boundary() {
    use ca_gpu::RoadAppearance;
    let document = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Straight","tipo":"conexion","tamano":10,"carriles":2,"x":0,"y":0}]}"#,
    )
    .unwrap();
    let scene = TrafficScene::from_document(&document);
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let plan = CapturePlan::viewport(
        WorldView {
            origin: scene.shift().map(|v| v - 1.),
            span: [12., 4.],
        },
        [1200, 400],
    )
    .unwrap();
    let appearance = RoadAppearance {
        surface: [180, 20, 30],
        edges: [20, 190, 40],
        dividers: [30, 40, 200],
        ..Default::default()
    };
    let capture = |appearance| {
        Capture::start_with_appearance(
            &device,
            &queue,
            &scene,
            plan,
            Default::default(),
            &[],
            appearance,
        )
        .unwrap()
        .read_on_worker(&device)
        .unwrap()
    };
    let first = capture(appearance);
    let pixel = |image: &ca_gpu::CapturedImage, x: usize, y: usize| {
        image.rgba[(y * 1200 + x) * 4..][..3].to_vec()
    };
    assert_eq!(pixel(&first, 550, 150), [180, 20, 30]);
    assert_eq!(pixel(&first, 550, 100), [20, 190, 40]);
    assert_eq!(pixel(&first, 550, 200), [30, 40, 200]);
    for (changed, expected) in [
        (
            RoadAppearance {
                surface: [90, 50, 60],
                ..appearance
            },
            [[90, 50, 60], [20, 190, 40], [30, 40, 200]],
        ),
        (
            RoadAppearance {
                edges: [90, 50, 60],
                ..appearance
            },
            [[180, 20, 30], [90, 50, 60], [30, 40, 200]],
        ),
        (
            RoadAppearance {
                dividers: [90, 50, 60],
                ..appearance
            },
            [[180, 20, 30], [20, 190, 40], [90, 50, 60]],
        ),
    ] {
        let image = capture(changed);
        for (y, color) in [150, 100, 200].into_iter().zip(expected) {
            assert_eq!(pixel(&image, 550, y), color);
        }
    }
}

#[test]
fn circular_surface_has_no_cell_tile_gaps() {
    let document = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Ring","tipo":"conexion","tamano":16,"carriles":2,"x":0,"y":0,
         "geometryType":"roundabout","innerRadius":10,"startAngle":0}]}"#,
    )
    .unwrap();
    let scene = TrafficScene::from_document(&document);
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let plan = CapturePlan::viewport(
        WorldView {
            origin: scene.shift().map(|v| v - 5.),
            span: [10.; 2],
        },
        [600; 2],
    )
    .unwrap();
    let image = Capture::start(&device, &queue, &scene, plan, Default::default(), &[])
        .unwrap()
        .read_on_worker(&device)
        .unwrap();
    if let Ok(path) = std::env::var("FLUVI_ROAD_IMAGE") {
        let mut ppm = b"P6\n600 600\n255\n".to_vec();
        for pixel in image.rgba.chunks_exact(4) {
            ppm.extend_from_slice(&pixel[..3]);
        }
        std::fs::write(path, ppm).unwrap();
    }
    // Independent circle oracle: interior samples avoid both boundaries and divider.
    let mut holes = 0;
    for y in 0..600 {
        for x in 0..600 {
            let radius =
                ((x as f32 + 0.5 - 300.).powi(2) + (y as f32 + 0.5 - 300.).powi(2)).sqrt() / 60.;
            if (2.15..2.85).contains(&radius) || (3.15..3.85).contains(&radius) {
                let p = &image.rgba[(y * 600 + x) * 4..][..3];
                holes += usize::from(p[0] > 80 && p[1] > 100 && p[2] > 140);
            }
        }
    }
    assert_eq!(holes, 0, "background holes inside circular road");
}
