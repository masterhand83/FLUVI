use ca_core::{
    map_json::{MapDocument, StreetPlacement},
    traffic::{CalleType, LaneDirection},
};
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapSnapshot {
    /// Scope all indices to this map session and revision. Replacement changes the session.
    map_session: String,
    name: String,
    /// Map geometry revision. Simulation ticks do not advance it.
    revision: u64,
    /// Applied simulation edits, including configuration outside geometry.
    edit_revision: u64,
    /// Completed simulation ticks since the last time reset.
    tick: u64,
    /// Virtual day, hour, minute, second.
    clock: [u8; 4],
    generation_override: Option<f64>,
    vehicles: Vec<Vehicle>,
    parking: Vec<Parking>,
    /// All available samples, oldest first, including points outside the live chart.
    metric_history: Vec<Sample>,
    /// Streets in physical map order, including accepted unsaved edits.
    streets: Vec<Street>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Vehicle {
    /// Zero-based physical indices in this map session and revision.
    street: usize,
    lane: usize,
    cell: usize,
    /// Traffic model vehicle state (1 through 6).
    state: u8,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Parking {
    /// Zero-based building index.
    building: usize,
    capacity: usize,
    occupied: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Sample {
    clock: [u8; 4],
    elapsed_seconds: u64,
    population: usize,
    density: f64,
    net_change: f64,
    speed: f64,
    throughput: f64,
    entropy: f64,
}

/// Extra capture data owned by the live simulation, absent on a fresh map.
#[derive(Default)]
pub struct Simulation<'a> {
    pub edit_revision: u64,
    pub tick: u64,
    pub generation_override: Option<f64>,
    pub history: &'a [ca_core::metrics::Point],
}

type Point = [f64; 2];

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Street {
    /// Zero-based street index in physical map order.
    index: usize,
    name: String,
    kind: StreetKind,
    /// Positions are [x, y] in cell widths (five v1 map units per cell width).
    /// X increases to the right. Y increases down. No camera transform is applied.
    geometry: Geometry,
    /// Physical cells per lane. Cell indices start at zero and do not change
    /// with the direction of travel.
    cells_per_lane: usize,
    /// Generation probability as a fraction from 0 to 1.
    generation_probability: f64,
    /// Lane change probability as a fraction from 0 to 1.
    lane_change_probability: f64,
    /// Zero-based physical lane order, independent of the direction of travel.
    lanes: Vec<Lane>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum StreetKind {
    Generator,
    Connection,
    Sink,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Geometry {
    Straight {
        /// Start corner of the first physical lane, [x, y] in cell widths.
        origin: Point,
        /// Degrees counterclockwise from +X.
        angle_degrees: f64,
    },
    LegacyCurve {
        /// Start of the curve, [x, y] in cell widths.
        origin: Point,
        /// Base angle in degrees counterclockwise from +X.
        angle_degrees: f64,
        vertices: Vec<Vertex>,
    },
    Roundabout {
        /// Center [x, y] in cell widths.
        center: Point,
        /// Inner radius in cell widths.
        inner_radius: f64,
        /// Start of the first sector in degrees clockwise from +X.
        start_angle_degrees: f64,
    },
    Bezier {
        /// First point of the centerline, [x, y] in cell widths.
        start: Point,
        /// Sections in curve order. Section indices start at zero and are
        /// independent of physical cell indices.
        sections: Vec<Section>,
    },
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Vertex {
    /// Zero-based physical cell index.
    cell_index: usize,
    /// Angle offset in degrees counterclockwise.
    offset_degrees: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Section {
    /// Control points [x, y] in cell widths, in curve order.
    controls: Vec<Point>,
    /// End point [x, y] in cell widths.
    end: Point,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Lane {
    direction: Direction,
    generation_enabled: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum Direction {
    /// Travels towards increasing physical cell indices (clockwise on roundabouts).
    Forward,
    /// Travels towards decreasing physical cell indices (counterclockwise on roundabouts).
    Reverse,
}

impl MapSnapshot {
    pub(super) fn new(
        map: &MapDocument,
        session: uuid::Uuid,
        revision: u64,
        live: Simulation<'_>,
    ) -> Self {
        let mut vehicles = Vec::new();
        for (street, road) in map.model().streets().iter().enumerate() {
            let length = road.config().tamano;
            for (index, &state) in road.cells().iter().enumerate() {
                if (1..=6).contains(&state) {
                    vehicles.push(Vehicle {
                        street,
                        lane: index / length,
                        cell: index % length,
                        state,
                    });
                }
            }
        }
        Self {
            map_session: session.to_string(),
            edit_revision: live.edit_revision,
            tick: live.tick,
            generation_override: live.generation_override,
            clock: map.time().clock.parts(),
            vehicles,
            parking: (0..map.buildings().len())
                .filter_map(|building| {
                    let lot = map.model().parking(building)?;
                    Some(Parking {
                        building,
                        capacity: lot.config.capacity,
                        occupied: lot.occupied(),
                    })
                })
                .collect(),
            metric_history: live
                .history
                .iter()
                .map(|p| Sample {
                    clock: p.clock.parts(),
                    elapsed_seconds: p.elapsed_seconds,
                    population: p.population,
                    density: p.density,
                    net_change: p.net_change,
                    speed: p.speed,
                    throughput: p.throughput,
                    entropy: p.entropy,
                })
                .collect(),
            name: map.name().into(),
            revision,
            streets: map
                .layout()
                .iter()
                .zip(map.model().streets())
                .enumerate()
                .map(|(index, (placement, street))| {
                    let config = street.config();
                    Street {
                        index,
                        name: placement.name.clone(),
                        kind: match config.tipo {
                            CalleType::Generador => StreetKind::Generator,
                            CalleType::Conexion => StreetKind::Connection,
                            CalleType::Devorador => StreetKind::Sink,
                        },
                        geometry: Geometry::from(placement),
                        cells_per_lane: config.tamano,
                        generation_probability: config.generation_probability,
                        lane_change_probability: config.lane_change_probability,
                        lanes: (0..config.carriles)
                            .map(|lane| Lane {
                                direction: match street.lane_direction(lane) {
                                    LaneDirection::Forward => Direction::Forward,
                                    LaneDirection::Reverse => Direction::Reverse,
                                },
                                generation_enabled: config.generation_enabled(lane),
                            })
                            .collect(),
                    }
                })
                .collect(),
        }
    }
}

impl From<&StreetPlacement> for Geometry {
    fn from(placement: &StreetPlacement) -> Self {
        if let Some(roundabout) = placement.roundabout {
            Self::Roundabout {
                center: roundabout.center,
                inner_radius: roundabout.inner_radius,
                start_angle_degrees: roundabout.start_angle,
            }
        } else if let Some(curve) = &placement.bezier {
            Self::Bezier {
                start: curve.start(),
                sections: curve
                    .sections()
                    .iter()
                    .map(|section| Section {
                        controls: section.controls.clone(),
                        end: section.end,
                    })
                    .collect(),
            }
        } else if let Some(vertices) = placement.legacy_vertices() {
            Self::LegacyCurve {
                origin: placement.origin,
                angle_degrees: placement.angle_degrees,
                vertices: vertices
                    .iter()
                    .map(|vertex| Vertex {
                        cell_index: vertex.index,
                        offset_degrees: vertex.offset,
                    })
                    .collect(),
            }
        } else {
            Self::Straight {
                origin: placement.origin,
                angle_degrees: placement.angle_degrees,
            }
        }
    }
}
