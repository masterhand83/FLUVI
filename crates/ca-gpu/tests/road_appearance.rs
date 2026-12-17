use ca_core::{camera::WorldView, map_json::MapDocument};
use ca_gpu::{Capture, CapturePlan, TrafficScene};

#[test]
fn bezier_boundaries_remain_renderable_at_high_zoom() {
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../ca-core/tests/fixtures/bezier-v1.json")).unwrap();
    let document =
        MapDocument::parse(&serde_json::json!({"calles":[fixtures[0]["street"]]}).to_string())
            .unwrap();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    for split in [false, true] {
        let mut document = document.clone();
        if split {
            document
                .edit_streets(ca_core::streets::StreetEdit::Update(
                    0,
                    ca_core::streets::StreetChange::Bezier(ca_core::bezier::BezierChange::Split(
                        0, 0.5,
                    )),
                ))
                .unwrap();
        }
        let scene = TrafficScene::from_document(&document);
        for scale in [256., 1024.] {
            let span = 600. / scale;
            let plan = CapturePlan::viewport(
                WorldView {
                    origin: [
                        scene.shift()[0] + 12. - span * 0.5,
                        scene.shift()[1] + 9. - span * 0.5,
                    ],
                    span: [span; 2],
                },
                [600; 2],
            )
            .unwrap();
            for resolution in ca_gpu::RoadResolution::ALL {
                let image = Capture::start_with_appearance(
                    &device,
                    &queue,
                    &scene,
                    plan,
                    Default::default(),
                    &[],
                    ca_gpu::RoadAppearance {
                        resolution,
                        ..Default::default()
                    },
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
                        .any(|p| p[..3] == [48, 48, 74])
                );
            }
        }
    }
}

#[test]
fn legacy_and_bezier_curves_have_colored_surfaces_edges_and_gapped_dividers() {
    use ca_core::{
        streets::{StreetChange, StreetEdit},
        traffic::LaneDirection,
    };
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../ca-core/tests/fixtures/bezier-v1.json")).unwrap();
    let legacy = serde_json::json!({"nombre":"Legacy","tipo":"conexion","tamano":20,
        "carriles":2,"esCurva":true,"vertices":[
            {"indiceCelda":0,"anguloOffset":0},{"indiceCelda":19,"anguloOffset":60}]});
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    for street in [legacy, fixtures[0]["street"].clone()] {
        let document =
            MapDocument::parse(&serde_json::json!({"calles":[street]}).to_string()).unwrap();
        let mut scene = TrafficScene::from_document(&document);
        for lane in 0..2 {
            assert!(scene.edit_streets(StreetEdit::Update(
                0,
                StreetChange::Direction {
                    lane,
                    direction: LaneDirection::Forward,
                }
            )));
        }
        let plan = CapturePlan::whole_map(&scene).unwrap();
        let appearance = ca_gpu::RoadAppearance {
            surface: [180, 20, 30],
            edges: [20, 190, 40],
            dividers: [30, 40, 200],
            ..Default::default()
        };
        let mut solid_painted = 0;
        for probability in [0., 0.000001, 1.] {
            assert!(
                scene.edit_streets(StreetEdit::Update(0, StreetChange::LaneChange(probability)))
            );
            let image = Capture::start_with_appearance(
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
            .unwrap();
            let count = |rgb: [u8; 3]| {
                image
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[..3] == rgb)
                    .count()
            };
            assert!(count([180, 20, 30]) > 1000, "surface region");
            assert!(count([20, 190, 40]) > 100, "outer edge region");
            let painted = count([30, 40, 200]);
            assert!(painted > 100, "divider contains painted sections");
            if probability == 0. {
                solid_painted = painted;
            } else {
                assert!(painted < solid_painted * 85 / 100, "visible gaps");
                assert!(painted > solid_painted * 30 / 100, "dashes remain visible");
            }
        }
    }
}

#[test]
fn repeated_quality_changes_release_replaced_buffers_and_leave_the_model_unchanged() {
    let scene = TrafficScene::demo();
    let before = scene.document().to_json();
    let cells = scene.cells().to_vec();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut display = ca_gpu::TrafficDisplay::new(&device, &scene, wgpu::TextureFormat::Rgba8Unorm);
    let view = WorldView {
        origin: [0.; 2],
        span: scene.extent().map(|n| n as f32),
    };
    let buffers = instance
        .generate_report()
        .unwrap()
        .hub
        .buffers
        .num_allocated;
    for iteration in 0..60 {
        display
            .update_roads(
                &device,
                &queue,
                &scene,
                ca_gpu::RoadAppearance {
                    surface: [iteration, 30, 40],
                    resolution: ca_gpu::RoadResolution::ALL[iteration as usize % 3],
                    ..Default::default()
                },
                view,
                [1100, 850],
            )
            .unwrap();
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert_eq!(
            instance
                .generate_report()
                .unwrap()
                .hub
                .buffers
                .num_allocated,
            buffers
        );
    }
    assert!(
        display
            .update_roads(&device, &queue, &scene, Default::default(), view, [0, 850])
            .is_err()
    );
    assert_eq!(scene.document().to_json(), before);
    assert_eq!(scene.cells(), cells);
}

#[test]
fn curved_divider_dashes_keep_visible_gaps_and_solid_opposing_lines() {
    use ca_core::{
        streets::{StreetChange, StreetEdit},
        traffic::LaneDirection,
    };
    let document = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Ring","tipo":"conexion","tamano":16,"carriles":2,"x":0,"y":0,
         "geometryType":"roundabout","innerRadius":10,"startAngle":0}]}"#,
    )
    .unwrap();
    let mut scene = TrafficScene::from_document(&document);
    for lane in 0..2 {
        assert!(scene.edit_streets(StreetEdit::Update(
            0,
            StreetChange::Direction {
                lane,
                direction: LaneDirection::Forward
            }
        )));
    }
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    for probability in [0., 0.000001, 1.] {
        assert!(scene.edit_streets(StreetEdit::Update(0, StreetChange::LaneChange(probability))));
        for zoom in [0.25, 1., 4., 16., 32.] {
            for resolution in ca_gpu::RoadResolution::ALL {
                // Fixed camera centered on the right-hand lane boundary, including at high zoom.
                let span = scene.extent().into_iter().max().unwrap() as f32 / zoom;
                let plan = CapturePlan::viewport(
                    WorldView {
                        origin: [
                            scene.shift()[0] + 3. - span * 0.5,
                            scene.shift()[1] - span * 0.5,
                        ],
                        span: [span; 2],
                    },
                    [600; 2],
                )
                .unwrap();
                let appearance = ca_gpu::RoadAppearance {
                    resolution,
                    ..Default::default()
                };
                let image = Capture::start_with_appearance(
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
                .unwrap();
                let mut painted = 0;
                let mut gaps = 0;
                for degree in 1..360 {
                    let theta = (degree as f32).to_radians();
                    let world = [3. * theta.cos(), 3. * theta.sin()];
                    let x = ((world[0] - 3. + span * 0.5) / span * 600.).floor() as i32;
                    let y = ((world[1] + span * 0.5) / span * 600.).floor() as i32;
                    if !(1..599).contains(&x) || !(1..599).contains(&y) {
                        continue;
                    }
                    // A one-pixel neighborhood permits backend antialiasing differences.
                    let light = (-1..=1).any(|dy| {
                        (-1..=1).any(|dx| {
                            image.rgba[(((y + dy) as usize * 600) + (x + dx) as usize) * 4] > 80
                        })
                    });
                    painted += usize::from(light);
                    gaps += usize::from(!light);
                }
                assert!(painted > 0, "{zoom} {resolution:?}");
                if probability == 0. {
                    assert_eq!(gaps, 0, "{zoom} {resolution:?}");
                }
                // At 0.25× each 0.58-cell gap is about nine pixels wide.
                if probability > 0. && zoom <= 4. {
                    assert!(gaps > 5, "{zoom} {resolution:?}");
                }
            }
        }
    }
}

#[test]
fn divider_pixels_follow_probability_and_lane_direction_edits_without_a_tick() {
    use ca_core::{
        streets::{StreetChange, StreetEdit},
        traffic::LaneDirection,
    };
    let document = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Mixed","tipo":"conexion","tamano":10,"carriles":3,"x":0,"y":0}]}"#,
    )
    .unwrap();
    let mut scene = TrafficScene::from_document(&document);
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let plan = CapturePlan::viewport(
        WorldView {
            origin: scene.shift().map(|v| v - 1.),
            span: [12., 5.],
        },
        [1200, 500],
    )
    .unwrap();
    let mut edit = |change| assert!(scene.edit_streets(StreetEdit::Update(0, change)));
    // Boundaries 1 and 2 start as same/opposing respectively.
    edit(StreetChange::Direction {
        lane: 0,
        direction: LaneDirection::Forward,
    });
    edit(StreetChange::Direction {
        lane: 1,
        direction: LaneDirection::Forward,
    });
    edit(StreetChange::Direction {
        lane: 2,
        direction: LaneDirection::Reverse,
    });
    let initial_clock = scene.time().clock;
    for probability in [0., 0.000001, 1., 0.] {
        assert!(scene.edit_streets(StreetEdit::Update(0, StreetChange::LaneChange(probability))));
        let image = Capture::start(&device, &queue, &scene, plan, Default::default(), &[])
            .unwrap()
            .read_on_worker(&device)
            .unwrap();
        let white = |x: usize, y: usize| image.rgba[(y * 1200 + x) * 4] > 200;
        assert!(white(130, 200), "painted section");
        assert_eq!(white(185, 200), probability == 0., "same-direction gap");
        for x in 120..1080 {
            assert!(white(x, 300), "opposing divider at x={x}");
        }
        assert_eq!(scene.time().clock, initial_clock);
        assert!(scene.cells().iter().all(|&v| v == 0));
    }
    assert!(scene.edit_streets(StreetEdit::Update(0, StreetChange::LaneChange(1.))));
    assert!(scene.edit_streets(StreetEdit::Update(
        0,
        StreetChange::Direction {
            lane: 1,
            direction: LaneDirection::Reverse,
        }
    )));
    let image = Capture::start(&device, &queue, &scene, plan, Default::default(), &[])
        .unwrap()
        .read_on_worker(&device)
        .unwrap();
    assert!(
        image.rgba[(200 * 1200 + 185) * 4] > 200,
        "new opposing boundary is solid"
    );
    assert!(
        image.rgba[(300 * 1200 + 185) * 4] < 100,
        "new same-direction boundary is dashed"
    );
}

#[test]
fn independent_road_colors_appear_in_surface_outer_edge_and_internal_boundary() {
    use ca_gpu::RoadAppearance;
    let document = MapDocument::parse(
        r#"{"calles":[
        {"nombre":"Straight","tipo":"conexion","tamano":10,"carriles":2,"x":0,"y":0,"probabilidadSaltoDeCarril":0}]}"#,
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
        for pixel in image.rgba.as_chunks::<4>().0 {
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
                // White direction arrows are paint. Only the sky should be absent.
                holes += usize::from(p == &image.rgba[..3]);
            }
        }
    }
    assert_eq!(holes, 0, "background holes inside circular road");
}
