//! Retained road ribbons. Geometry, zoom buckets, and quality invalidate the mesh.
use bytemuck::{Pod, Zeroable};
use ca_core::{camera::WorldView, geometry::RoadPath};
use wgpu::util::DeviceExt;

/// Display-only candidate. Coordinates remain in unshifted cell units.
pub struct RoadPreview {
    pub street: usize,
    pub placement: ca_core::map_json::StreetPlacement,
    pub geometry: ca_core::geometry::CellGeometry,
    pub translation: [f32; 2],
}

#[derive(Clone, Copy)]
pub(crate) struct RoadFrame {
    pub appearance: RoadAppearance,
    pub view: WorldView,
    pub pixels: [u32; 2],
}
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
            surface: [48, 48, 74],
            edges: [119, 116, 152],
            dividers: [239, 234, 255],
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
}
const _: () = assert!(size_of::<Vertex>() == 24);
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Colors {
    values: [[f32; 4]; 4],
}
impl From<RoadAppearance> for Colors {
    fn from(appearance: RoadAppearance) -> Self {
        // The divider picker overrides both kinds of paint.
        let solid = if appearance.dividers == RoadAppearance::default().dividers {
            [255, 207, 156]
        } else {
            appearance.dividers
        };
        Self {
            values: [
                appearance.surface,
                appearance.edges,
                appearance.dividers,
                solid,
            ]
            .map(|rgb| {
                [
                    rgb[0] as f32 / 255.,
                    rgb[1] as f32 / 255.,
                    rgb[2] as f32 / 255.,
                    1.,
                ]
            }),
        }
    }
}
const _: () = assert!(size_of::<Colors>() == 64);

pub(crate) struct RoadDisplay {
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    colors: wgpu::Buffer,
    vertices: wgpu::Buffer,
    ranges: Vec<std::ops::Range<u32>>,
    key: Option<(u64, RoadResolution, i32)>,
    rejected: Option<((u64, RoadResolution, i32), &'static str)>,
    preview: Option<std::sync::Arc<RoadPreview>>,
    appearance: RoadAppearance,
}
impl RoadDisplay {
    pub fn new(device: &wgpu::Device, view: &wgpu::Buffer, format: wgpu::TextureFormat) -> Self {
        let colors = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("road appearance colors"),
            contents: bytemuck::bytes_of(&Colors::from(RoadAppearance::default())),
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
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32,
                        2 => Float32, 3 => Float32, 4 => Uint32],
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
                size: size_of::<Vertex>() as u64,
                usage: wgpu::BufferUsages::VERTEX,
                mapped_at_creation: false,
            }),
            ranges: Vec::new(),
            key: None,
            rejected: None,
            preview: None,
            appearance: Default::default(),
        }
    }

    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: Option<&wgpu::Queue>,
        scene: &crate::TrafficScene,
        frame: RoadFrame,
        preview: Option<&std::sync::Arc<RoadPreview>>,
    ) -> Result<(), &'static str> {
        let RoadFrame {
            appearance,
            view,
            pixels,
        } = frame;
        let same_preview = match (&self.preview, preview) {
            (None, None) => true,
            (Some(old), Some(new)) => std::sync::Arc::ptr_eq(old, new),
            _ => false,
        };
        if !same_preview {
            self.key = None;
            self.rejected = None;
            self.preview = preview.cloned();
        }
        if pixels.contains(&0) || !view.span.into_iter().all(|v| v.is_finite() && v > 0.) {
            return Err("Invalid road viewport");
        }
        let colors = Colors::from(appearance);
        if let Some(queue) = queue
            && self.appearance != appearance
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
            return Ok(());
        }
        if let Some((rejected, reason)) = self.rejected
            && rejected == key
        {
            return Err(reason);
        }
        let result = (|| {
            let scale = 2_f32.powi(bucket);
            let error = appearance.resolution.error_pixels() / scale;
            let fringe = 1.5 / scale;
            let snapshot = preview
                .is_none()
                .then(|| scene.document().geometry_snapshot());
            let mut vertices = Vec::new();
            let mut ranges = Vec::new();
            let limit = (device.limits().max_buffer_size / size_of::<Vertex>() as u64)
                .min(u32::MAX as u64) as usize;
            for id in 0..scene.document().layout().len() {
                if preview.is_some_and(|p| p.street != id) {
                    continue;
                }
                let start = vertices.len() as u32;
                let (placement, centers, axes) = if let Some(preview) = preview {
                    (
                        &preview.placement,
                        &preview.geometry.centers,
                        &preview.geometry.axes,
                    )
                } else {
                    let snapshot = snapshot.as_ref().expect("committed geometry");
                    (
                        &scene.document().layout()[id],
                        &snapshot.streets[id].centers,
                        &snapshot.axes[id],
                    )
                };
                let path =
                    RoadPath::new(placement, centers, axes).ok_or("Invalid road path geometry")?;
                let lanes = centers.len() as f32;
                let mut samples = vec![0.];
                let segments = if placement.roundabout.is_some() {
                    16
                } else if placement.bezier.is_some() || placement.curved {
                    centers[0].len()
                } else {
                    1
                };
                let street = &scene.document().model().streets()[id];
                let length = centers[0].len();
                let markers = if placement.roundabout.is_some() {
                    [length / 4, 3 * length / 4]
                } else if length < 4 {
                    [length / 2; 2]
                } else {
                    [0, length - 1]
                };
                let markers = if markers[0] == markers[1] {
                    &markers[..1]
                } else {
                    &markers[..]
                };
                let arrow_vertices = 6 * markers.len() * centers.len();
                let sampler = Sampler {
                    path: &path,
                    lanes,
                    error,
                    limit: limit.saturating_sub(vertices.len() + arrow_vertices)
                        / (6 * (lanes as usize + 2)),
                };
                for part in 0..segments {
                    sampler.subdivide(
                        part as f32 / segments as f32,
                        (part + 1) as f32 / segments as f32,
                        0,
                        &mut samples,
                    )?;
                }
                let surface = Ribbon {
                    lane: lanes * 0.5,
                    half: lanes * 0.5,
                    fringe,
                    role: 0,
                    shift: std::array::from_fn(|i| {
                        scene.shift()[i] + preview.map_or(0., |p| p.translation[i])
                    }),
                };
                surface.append(&mut vertices, &path, &samples);
                // Keep paint in street order, below vehicles and overlapping streets.
                for lane in 0..centers.len() {
                    let reverse =
                        street.lane_direction(lane) == ca_core::traffic::LaneDirection::Reverse;
                    for &index in markers {
                        append_arrow(
                            &mut vertices,
                            centers[lane][index],
                            axes[lane][index],
                            surface.shift,
                            reverse,
                        );
                    }
                }
                for lane in 0..=lanes as usize {
                    let outer = lane == 0 || lane == lanes as usize;
                    let dashed = street.lane_divider_dashed(lane).unwrap_or(false);
                    Ribbon {
                        lane: lane as f32,
                        half: 0.04,
                        fringe,
                        role: if outer {
                            1
                        } else if dashed {
                            2
                        } else {
                            3
                        },
                        shift: surface.shift,
                    }
                    .append(&mut vertices, &path, &samples);
                }
                ranges.push(start..vertices.len() as u32);
            }
            self.vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("retained continuous road vertices"),
                contents: if vertices.is_empty() {
                    &[0; size_of::<Vertex>()]
                } else {
                    bytemuck::cast_slice(&vertices)
                },
                usage: wgpu::BufferUsages::VERTEX,
            });
            self.ranges = ranges;
            self.key = Some(key);
            self.rejected = None;
            Ok(())
        })();
        if let Err(reason) = result {
            self.rejected = Some((key, reason));
        }
        result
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

// Local coordinates fit the Fine chevron inside the physical lane cell.
fn append_arrow(
    out: &mut Vec<Vertex>,
    center: [f32; 2],
    axis: [f32; 2],
    shift: [f32; 2],
    reverse: bool,
) {
    let vertex = |x: f32, y: f32| {
        let along = if reverse { -x } else { x };
        Vertex {
            point: [
                center[0] + shift[0] + along * axis[0] - y * axis[1],
                center[1] + shift[1] + along * axis[1] + y * axis[0],
            ],
            across: y,
            half_width: 0.,
            distance: x,
            role: 4,
        }
    };
    let a = vertex(-0.36, -0.32);
    let b = vertex(0.36, -0.32);
    let c = vertex(-0.36, 0.32);
    let d = vertex(0.36, 0.32);
    out.extend([a, b, c, c, b, d]);
}

struct Sampler<'a, 'b> {
    path: &'a RoadPath<'b>,
    lanes: f32,
    error: f32,
    limit: usize,
}

impl Sampler<'_, '_> {
    fn subdivide(&self, a: f32, b: f32, depth: u8, out: &mut Vec<f32>) -> Result<(), &'static str> {
        if out.len() > self.limit {
            return Err("Road mesh exceeds the GPU buffer limit");
        }
        let mut deviation = 0_f32;
        for lane in [0., self.lanes] {
            let p = self.path.boundary(a, lane);
            let q = self.path.boundary(b, lane);
            for u in [0.25, 0.5, 0.75] {
                let r = self.path.boundary(a + (b - a) * u, lane);
                deviation = deviation.max(
                    (r[0] - (p[0] + (q[0] - p[0]) * u)).hypot(r[1] - (p[1] + (q[1] - p[1]) * u)),
                );
            }
        }
        if deviation > self.error {
            if depth >= 12 {
                return Err("Road curve exceeds the sampling limit");
            }
            let mid = (a + b) * 0.5;
            self.subdivide(a, mid, depth + 1, out)?;
            self.subdivide(mid, b, depth + 1, out)?;
        } else {
            out.push(b);
        }
        Ok(())
    }
}

struct Ribbon {
    lane: f32,
    half: f32,
    fringe: f32,
    role: u32,
    shift: [f32; 2],
}

impl Ribbon {
    fn append(&self, out: &mut Vec<Vertex>, path: &RoadPath<'_>, samples: &[f32]) {
        let Self {
            lane,
            half,
            fringe,
            role,
            shift,
        } = *self;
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
}
