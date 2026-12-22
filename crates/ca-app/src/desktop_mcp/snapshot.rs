use ca_core::{
    map_json::{MapDocument, StreetPlacement},
    traffic::{CalleType, LaneDirection},
};
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapSnapshot {
    pub(super) observation_id: Option<String>,
    background: serde_json::Value,
    reference_image: Option<serde_json::Value>,
    pub(super) viewport: Option<Viewport>,
    /// Scope all indices to this map session and revision. Replacement changes the session.
    pub(super) map_session: String,
    name: String,
    /// Map geometry, configuration and presentation revision. Ticks do not advance it.
    pub(super) revision: u64,
    /// Identity scope for network indices. Changes when a target can be removed or reassigned.
    target_revision: u64,
    /// Applied simulation edits, including configuration outside geometry.
    pub(super) edit_revision: u64,
    /// Completed simulation ticks since the last time reset.
    pub(super) tick: u64,
    pub(super) playing: bool,
    /// Ticks per second while playing.
    pub(super) rate: f64,
    /// Virtual day, hour, minute, second.
    clock: [u8; 4],
    generation_override: Option<f64>,
    profiles: Profiles,
    vehicles: Vec<Vehicle>,
    rain: Rain,
    /// Flood and other disruptions block these physical cells.
    disruptions: Vec<Block>,
    buildings: Vec<super::buildings::Site>,
    parking: Vec<Parking>,
    /// All available samples, oldest first, including points outside the live chart.
    metric_history: Vec<Sample>,
    /// Streets in physical map order, including accepted unsaved edits.
    streets: Vec<Street>,
    /// Zero-based registration order. All mappings in a link join the same street pair.
    connections: Vec<super::network::Link>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Rain {
    active: bool,
    probability: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Block {
    street: usize,
    lane: usize,
    cell: usize,
    #[serde(with = "super::live::Kind")]
    kind: ca_core::disruptions::Disruption,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Profiles {
    enabled: bool,
    /// Sunday through Saturday. Each row starts at midnight and contains 24 hourly multipliers.
    week: Box<[[f64; 24]; 7]>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Viewport {
    /// Top left in unshifted cell units.
    pub origin: [f32; 2],
    pub span: [f32; 2],
    pub pixels: [u32; 2],
    pub vehicle_heat: bool,
    pub surface: [u8; 3],
    pub edges: [u8; 3],
    pub dividers: [u8; 3],
    pub resolution: &'static str,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(super) struct Vehicle {
    /// Zero-based physical indices in this map session and revision.
    street: usize,
    lane: usize,
    cell: usize,
    /// Traffic model vehicle state (1 through 6).
    state: u8,
}

impl Vehicle {
    fn from_cell(street: usize, index: usize, length: usize, state: u8) -> Option<Self> {
        (1..=6).contains(&state).then(|| Self {
            street,
            lane: index / length,
            cell: index % length,
            state,
        })
    }

    pub(super) fn collect(map: &MapDocument) -> Vec<Self> {
        let mut vehicles = Vec::new();
        Self::collect_into(map, &mut vehicles);
        vehicles
    }

    pub(super) fn collect_into(map: &MapDocument, vehicles: &mut Vec<Self>) {
        vehicles.clear();
        for (street, road) in map.model().streets().iter().enumerate() {
            let length = road.config().tamano;
            for (index, &state) in road.cells().iter().enumerate() {
                if let Some(vehicle) = Self::from_cell(street, index, length, state) {
                    vehicles.push(vehicle);
                }
            }
        }
    }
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
pub(super) struct Sample {
    clock: [u8; 4],
    elapsed_seconds: u64,
    population: usize,
    density: f64,
    net_change: f64,
    speed: f64,
    throughput: f64,
    entropy: f64,
}

impl From<&ca_core::metrics::Point> for Sample {
    fn from(p: &ca_core::metrics::Point) -> Self {
        Self {
            clock: p.clock.parts(),
            elapsed_seconds: p.elapsed_seconds,
            population: p.population,
            density: p.density,
            net_change: p.net_change,
            speed: p.speed,
            throughput: p.throughput,
            entropy: p.entropy,
        }
    }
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

#[derive(Debug, Serialize, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) enum StreetKind {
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

#[derive(Debug, Serialize, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) enum Direction {
    /// Travels towards increasing physical cell indices (clockwise on roundabouts).
    Forward,
    /// Travels towards decreasing physical cell indices (counterclockwise on roundabouts).
    Reverse,
}

/// The UI prepares geometry and storage. The simulation copies only live data.
/// The listener expands the packed cells and measurements after capture.
pub(super) struct Buffer {
    pub(super) snapshot: MapSnapshot,
    cells: Vec<(u8, Option<ca_core::disruptions::Disruption>)>,
    history: Vec<ca_core::metrics::Point>,
}

impl Buffer {
    pub fn new<S>(session: &crate::map_session::MapSession<S>, history_capacity: usize) -> Self {
        let map = session.document();
        Self {
            snapshot: MapSnapshot::new(session),
            cells: Vec::with_capacity(map.model().streets().iter().map(|s| s.cells().len()).sum()),
            history: Vec::with_capacity(history_capacity),
        }
    }

    pub fn fill(&mut self, map: &MapDocument, live: Simulation<'_>) -> bool {
        let snapshot = &mut self.snapshot;
        let roads = map.model().streets();
        if roads.len() != snapshot.streets.len()
            || live.history.len() > self.history.capacity()
            || map.buildings().len() != snapshot.buildings.len()
        {
            return false;
        }
        for (road, street) in roads.iter().zip(&snapshot.streets) {
            if road.config().tamano != street.cells_per_lane
                || road.config().carriles != street.lanes.len()
            {
                return false;
            }
            self.cells.extend(
                road.cells()
                    .iter()
                    .copied()
                    .zip(road.disruptions().iter().copied()),
            );
        }
        let (active, probability) = map.model().rain();
        snapshot.rain = Rain {
            active,
            probability,
        };
        self.history.extend_from_slice(live.history);
        snapshot.edit_revision = live.edit_revision;
        snapshot.tick = live.tick;
        snapshot.generation_override = live.generation_override;
        snapshot.clock = map.time().clock.parts();
        for building in 0..map.buildings().len() {
            if let Some(lot) = map.model().parking(building) {
                snapshot.parking.push(Parking {
                    building,
                    capacity: lot.config.capacity,
                    occupied: lot.occupied(),
                });
            }
        }
        true
    }

    pub fn into_snapshot(self) -> MapSnapshot {
        let mut snapshot = self.snapshot;
        let mut remaining = self.cells.as_slice();
        for (street, road) in snapshot.streets.iter().enumerate() {
            let length = road.cells_per_lane;
            let (cells, rest) = remaining.split_at(length * road.lanes.len());
            remaining = rest;
            for (index, &(state, mark)) in cells.iter().enumerate() {
                if let Some(mark) = mark {
                    snapshot.disruptions.push(Block {
                        street,
                        lane: index / length,
                        cell: index % length,
                        kind: mark,
                    });
                }
                if let Some(vehicle) = Vehicle::from_cell(street, index, length, state) {
                    snapshot.vehicles.push(vehicle);
                }
            }
        }
        snapshot.metric_history = self.history.iter().map(Sample::from).collect();
        snapshot
    }
}

impl MapSnapshot {
    fn new<S>(session: &crate::map_session::MapSession<S>) -> Self {
        let map = session.document();
        Self {
            observation_id: None,
            viewport: None,
            background: map.map_background().to_json(),
            reference_image: map.reference_image_json().cloned(),
            map_session: session.id().to_string(),
            target_revision: session.target_revision(),
            edit_revision: 0,
            tick: 0,
            playing: false,
            rate: 1.,
            generation_override: None,
            profiles: Profiles {
                enabled: map.time().enabled,
                week: Box::new(*map.time().profiles()),
            },
            clock: map.time().clock.parts(),
            vehicles: Vec::new(),
            disruptions: Vec::new(),
            rain: Rain {
                active: false,
                probability: 0.1,
            },
            buildings: map
                .buildings()
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    super::buildings::Site::new(b, map.model().parking(i).map(|p| &p.config))
                })
                .collect(),
            parking: Vec::with_capacity(map.buildings().len()),
            metric_history: Vec::new(),
            name: map.name().into(),
            revision: session.snapshot_revision(),
            connections: map.model().connections().iter().map(Into::into).collect(),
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
