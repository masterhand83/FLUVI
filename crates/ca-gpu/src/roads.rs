//! Retained road ribbons. Geometry, zoom buckets, and quality invalidate the mesh.
use bytemuck::{Pod, Zeroable};
use ca_core::{camera::WorldView, geometry::RoadPath};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoadResolution {
    Performance,
    #[default]
    Balanced,
    Quality,
}
impl RoadResolution {
    pub const ALL: [Self; 3] = [Self::Performance, Self::Balanced, Self::Quality];
    pub fn error_pixels(self) -> f32 {
        match self {
            Self::Performance => 1.,
            Self::Balanced => 0.5,
            Self::Quality => 0.25,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Performance => "roads.performance",
            Self::Balanced => "roads.balanced",
            Self::Quality => "roads.quality",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoadAppearance {
    pub surface: [u8; 3],
    pub edges: [u8; 3],
    pub dividers: [u8; 3],
    pub resolution: RoadResolution,
}
impl Default for RoadAppearance {
    fn default() -> Self {
        Self {
            surface: [22, 26, 33],
            edges: [140, 154, 168],
            dividers: [230; 3],
            resolution: RoadResolution::Balanced,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    point: [f32; 2],
    across: f32,
    half_width: f32,
    distance: f32,
    role: u32,
    dashed: u32,
}
const _: () = assert!(size_of::<Vertex>() == 28);
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Colors {
    values: [[f32; 4]; 3],
}
const _: () = assert!(size_of::<Colors>() == 48);

pub(crate) struct RoadDisplay {
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    colors: wgpu::Buffer,
    vertices: wgpu::Buffer,
    ranges: Vec<std::ops::Range<u32>>,
    key: Option<(u64, RoadResolution, i32)>,
    appearance: RoadAppearance,
}
impl RoadDisplay {
    pub fn new(device: &wgpu::Device, view: &wgpu::Buffer, format: wgpu::TextureFormat) -> Self {
        let colors = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("road appearance colors"),
            contents: bytemuck::bytes_of(&Colors {
                values: [
                    [22. / 255., 26. / 255., 33. / 255., 1.],
                    [140. / 255., 154. / 255., 168. / 255., 1.],
                    [230. / 255., 230. / 255., 230. / 255., 1.],
                ],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("road bindings"),
            entries: &[
                crate::entry(
                    0,
                    wgpu::ShaderStages::VERTEX,
                    wgpu::BufferBindingType::Uniform,
                ),
                crate::entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BufferBindingType::Uniform,
                ),
            ],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("road group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: colors.as_entire_binding(),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("continuous road shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("roads.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("road pipeline layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("continuous road pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 28,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32,
                        2 => Float32, 3 => Float32, 4 => Uint32, 5 => Uint32],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        Self {
            pipeline,
            group,
            colors,
            vertices: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("empty road vertices"),
                size: 28,
                usage: wgpu::BufferUsages::VERTEX,
                mapped_at_creation: false,
            }),
            ranges: Vec::new(),
            key: None,
            appearance: Default::default(),
        }
    }

    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: Option<&wgpu::Queue>,
        scene: &crate::TrafficScene,
        appearance: RoadAppearance,
        view: WorldView,
        pixels: [u32; 2],
    ) {
        let colors = Colors {
            values: [appearance.surface, appearance.edges, appearance.dividers].map(|rgb| {
                [
                    rgb[0] as f32 / 255.,
                    rgb[1] as f32 / 255.,
                    rgb[2] as f32 / 255.,
                    1.,
                ]
            }),
        };
        if let Some(queue) = queue
            && (self.key.is_none() || self.appearance != appearance)
        {
            queue.write_buffer(&self.colors, 0, bytemuck::bytes_of(&colors));
        }
        self.appearance = appearance;
        let scale = (pixels[0] as f32 / view.span[0])
            .max(pixels[1] as f32 / view.span[1])
            .max(0.001);
        let bucket = scale.log2().ceil() as i32;
        let key = (scene.road_revision(), appearance.resolution, bucket);
        if self.key == Some(key) {
            return;
        }
        let scale = 2_f32.powi(bucket);
        let error = appearance.resolution.error_pixels() / scale;
        let fringe = 1.5 / scale;
        let snapshot = scene.document().geometry_snapshot();
        let mut vertices = Vec::new();
        let mut ranges = Vec::new();
        for (id, geometry) in snapshot.streets.iter().enumerate() {
            let start = vertices.len() as u32;
            let placement = &scene.document().layout()[id];
            let path = RoadPath::new(placement, &geometry.centers, &snapshot.axes[id]);
            let lanes = geometry.centers.len() as f32;
            let mut samples = vec![0.];
            let segments = if placement.roundabout.is_some() {
                16
            } else if placement.bezier.is_some() || placement.curved {
                geometry.centers[0].len()
            } else {
                1
            };
            for part in 0..segments {
                subdivide(
                    &path,
                    lanes,
                    part as f32 / segments as f32,
                    (part + 1) as f32 / segments as f32,
                    error,
                    0,
                    &mut samples,
                );
            }
            ribbon(
                &mut vertices,
                &path,
                &samples,
                lanes * 0.5,
                lanes * 0.5,
                fringe,
                0,
                false,
                scene.shift(),
            );
            for lane in 0..=lanes as usize {
                let outer = lane == 0 || lane == lanes as usize;
                ribbon(
                    &mut vertices,
                    &path,
                    &samples,
                    lane as f32,
                    0.04,
                    fringe,
                    if outer { 1 } else { 2 },
                    false,
                    scene.shift(),
                );
            }
            ranges.push(start..vertices.len() as u32);
        }
        assert!((vertices.len() * size_of::<Vertex>()) as u64 <= device.limits().max_buffer_size);
        self.vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("retained continuous road vertices"),
            contents: if vertices.is_empty() {
                &[0; 28]
            } else {
                bytemuck::cast_slice(&vertices)
            },
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.ranges = ranges;
        self.key = Some(key);
    }

    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>, excluded: Option<usize>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        for (id, range) in self.ranges.iter().enumerate() {
            if Some(id) != excluded {
                pass.draw(range.clone(), 0..1);
            }
        }
    }
}

fn subdivide(
    path: &RoadPath<'_>,
    lanes: f32,
    a: f32,
    b: f32,
    error: f32,
    depth: u8,
    out: &mut Vec<f32>,
) {
    let mut deviation = 0_f32;
    for lane in [0., lanes] {
        let p = path.boundary(a, lane);
        let q = path.boundary(b, lane);
        for u in [0.25, 0.5, 0.75] {
            let r = path.boundary(a + (b - a) * u, lane);
            deviation = deviation
                .max((r[0] - (p[0] + (q[0] - p[0]) * u)).hypot(r[1] - (p[1] + (q[1] - p[1]) * u)));
        }
    }
    if deviation > error && depth < 12 {
        let mid = (a + b) * 0.5;
        subdivide(path, lanes, a, mid, error, depth + 1, out);
        subdivide(path, lanes, mid, b, error, depth + 1, out);
    } else {
        out.push(b);
    }
}

#[allow(clippy::too_many_arguments)]
fn ribbon(
    out: &mut Vec<Vertex>,
    path: &RoadPath<'_>,
    samples: &[f32],
    lane: f32,
    half: f32,
    fringe: f32,
    role: u32,
    dashed: bool,
    shift: [f32; 2],
) {
    let mut distance = 0.;
    for pair in samples.windows(2) {
        let a = path.boundary(pair[0], lane);
        let b = path.boundary(pair[1], lane);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let vertex = |end: usize, sign: f32| Vertex {
            point: {
                let p = path.boundary(pair[end], lane + sign * (half + fringe));
                [p[0] + shift[0], p[1] + shift[1]]
            },
            across: sign * (half + fringe),
            half_width: half,
            distance: distance + if end == 0 { 0. } else { length },
            role,
            dashed: u32::from(dashed),
        };
        out.extend([
            vertex(0, -1.),
            vertex(1, -1.),
            vertex(0, 1.),
            vertex(0, 1.),
            vertex(1, -1.),
            vertex(1, 1.),
        ]);
        distance += length;
    }
}
