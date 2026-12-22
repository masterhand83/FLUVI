//! Legacy vertex integration. f64 preserves v1's cumulative coordinate order.
use crate::map_json::StreetPlacement;

#[derive(Clone, Debug)]
pub struct Vertex {
    pub index: usize,
    pub offset: f64,
}

pub struct CellGeometry {
    pub centers: Vec<Vec<[f32; 2]>>,
    pub axes: Vec<Vec<[f32; 2]>>,
}

/// Display paths share physical lane boundaries without changing simulation cells.
/// `lane` runs from zero (first outer edge) to the physical lane count.
pub struct RoadPath<'a> {
    placement: &'a StreetPlacement,
    centers: &'a [Vec<[f32; 2]>],
    axes: &'a [Vec<[f32; 2]>],
}

impl<'a> RoadPath<'a> {
    pub fn new(
        placement: &'a StreetPlacement,
        centers: &'a [Vec<[f32; 2]>],
        axes: &'a [Vec<[f32; 2]>],
    ) -> Option<Self> {
        let length = centers.first()?.len();
        if length == 0
            || centers.len() != axes.len()
            || centers.iter().any(|lane| lane.len() != length)
            || axes.iter().any(|lane| lane.len() != length)
        {
            return None;
        }
        Some(Self {
            placement,
            centers,
            axes,
        })
    }

    pub fn boundary(&self, fraction: f32, lane: f32) -> [f32; 2] {
        let t = fraction.clamp(0., 1.);
        if let Some(ring) = self.placement.roundabout {
            let angle = ring.start_angle.to_radians() + std::f64::consts::TAU * f64::from(t);
            let radius = ring.inner_radius + f64::from(lane);
            return [
                (ring.center[0] + radius * angle.cos()) as f32,
                (ring.center[1] + radius * angle.sin()) as f32,
            ];
        }
        let lanes = self.centers.len();
        if let Some(curve) = &self.placement.bezier {
            let (center, axis) = curve.display_centerline(f64::from(t));
            let lateral = lane - lanes as f32 * 0.5;
            return [center[0] - axis[1] * lateral, center[1] + axis[0] * lateral];
        }
        let centers = &self.centers[0];
        let axes = &self.axes[0];
        let distance = t * centers.len() as f32 - 0.5;
        let (center, axis) = if distance <= 0. {
            (
                std::array::from_fn(|i| centers[0][i] + axes[0][i] * distance),
                axes[0],
            )
        } else if distance >= (centers.len() - 1) as f32 {
            let last = centers.len() - 1;
            (
                std::array::from_fn(|i| {
                    centers[last][i] + axes[last][i] * (distance - last as f32)
                }),
                axes[last],
            )
        } else {
            let index = distance.floor() as usize;
            let u = distance - index as f32;
            // Cubic Hermite interpolation retains centers and tangent directions.
            let point: [f32; 2] = std::array::from_fn(|i| {
                (2. * u * u * u - 3. * u * u + 1.) * centers[index][i]
                    + (u * u * u - 2. * u * u + u) * axes[index][i]
                    + (-2. * u * u * u + 3. * u * u) * centers[index + 1][i]
                    + (u * u * u - u * u) * axes[index + 1][i]
            });
            let tangent: [f32; 2] = std::array::from_fn(|i| {
                (6. * u * u - 6. * u) * centers[index][i]
                    + (3. * u * u - 4. * u + 1.) * axes[index][i]
                    + (-6. * u * u + 6. * u) * centers[index + 1][i]
                    + (3. * u * u - 2. * u) * axes[index + 1][i]
            });
            let norm = tangent[0].hypot(tangent[1]).max(f32::EPSILON);
            (point, tangent.map(|v| v / norm))
        };
        let lateral = lane - 0.5;
        [center[0] - axis[1] * lateral, center[1] + axis[0] * lateral]
    }
}

pub fn initialize_vertices(length: usize) -> Vec<Vertex> {
    let mut indices: Vec<_> = (0..=length / 10)
        .map(|i| (i * 10).min(length - 1))
        .collect();
    if indices.last() != Some(&(length - 1)) {
        indices.push(length - 1);
    }
    indices
        .into_iter()
        .map(|index| Vertex { index, offset: 0.0 })
        .collect()
}

impl StreetPlacement {
    pub fn has_legacy_curve(&self) -> bool {
        self.legacy_vertices().is_some()
    }

    pub fn set_vertex_offset(&mut self, vertex: usize, offset: f64) -> bool {
        if self.bezier.is_some()
            || self.roundabout.is_some()
            || !offset.is_finite()
            || vertex >= self.vertices.len()
        {
            return false;
        }
        let mut offset = offset.clamp(-90.0, 90.0);
        for neighbor in [vertex.checked_sub(1), vertex.checked_add(1)] {
            if let Some(v) = neighbor.and_then(|i| self.vertices.get(i)) {
                offset = offset.clamp(v.offset - 90.0, v.offset + 90.0);
            }
        }
        self.vertices[vertex].offset = offset;
        self.curved = true;
        true
    }

    pub fn legacy_vertices(&self) -> Option<&[Vertex]> {
        (self.curved && self.vertices.len() >= 2).then_some(&self.vertices)
    }

    pub fn angle_at(&self, index: usize) -> f64 {
        let base = self.angle_degrees;
        if self.curved {
            for pair in self.vertices.windows(2) {
                if index >= pair[0].index && index <= pair[1].index {
                    let span = pair[1].index - pair[0].index;
                    let t = if span == 0 {
                        0.0
                    } else {
                        (index - pair[0].index) as f64 / span as f64
                    };
                    return base + pair[0].offset + t * (pair[1].offset - pair[0].offset);
                }
            }
        }
        base
    }

    /// Lane-major centers and tangent axes in cell-sized world units.
    pub fn cells(&self, lanes: usize, length: usize) -> CellGeometry {
        let mut geometry = CellGeometry {
            centers: vec![vec![[0.0; 2]; length]; lanes],
            axes: vec![vec![[0.0; 2]; length]; lanes],
        };
        self.write_cells(&mut geometry.centers, &mut geometry.axes);
        geometry
    }

    /// Update fixed-size street storage without allocating during a drag.
    pub fn write_cells(&self, centers: &mut [Vec<[f32; 2]>], axes: &mut [Vec<[f32; 2]>]) {
        let lanes = centers.len();
        let length = centers[0].len();
        if let Some(curve) = &self.bezier {
            for lane in 0..lanes {
                for index in 0..length {
                    (centers[lane][index], axes[lane][index]) = curve.cell(lane, lanes, index);
                }
            }
            return;
        }
        if let Some(ring) = self.roundabout {
            for lane in 0..lanes {
                let radius = ring.inner_radius + lane as f64 + 0.5;
                for index in 0..length {
                    let angle = ring.start_angle.to_radians()
                        + std::f64::consts::TAU * (index as f64 + 0.5) / length as f64;
                    centers[lane][index] = [
                        (ring.center[0] + radius * angle.cos()) as f32,
                        (ring.center[1] + radius * angle.sin()) as f32,
                    ];
                    axes[lane][index] = [-angle.sin() as f32, angle.cos() as f32];
                }
            }
            return;
        }
        let mut prefix = self.origin;
        let curved = self.legacy_vertices().is_some();
        for index in 0..length {
            let rad = -self.angle_at(index).to_radians();
            let axis = [rad.cos(), rad.sin()];
            let normal = [-axis[1], axis[0]];
            if curved && index > 0 {
                for i in 0..2 {
                    prefix[i] += axis[i];
                }
            }
            for lane in 0..lanes {
                let lateral = if curved {
                    lane as f64 - (lanes - 1) as f64 / 2.0
                } else {
                    lane as f64 + 0.5
                };
                let forward = if curved { 0.5 } else { index as f64 + 0.5 };
                centers[lane][index] = std::array::from_fn(|i| {
                    (prefix[i] + axis[i] * forward + normal[i] * lateral) as f32
                });
                axes[lane][index] = axis.map(|v| v as f32);
            }
        }
    }
}
