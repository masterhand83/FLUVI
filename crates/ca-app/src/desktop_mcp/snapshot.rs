use ca_core::{
    map_json::{MapDocument, StreetPlacement},
    traffic::{CalleType, LaneDirection},
};
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

#[derive(Debug, Serialize, JsonSchema)]
pub struct MapSnapshot {
    name: String,
    /// Desktop geometry revision. Street indices are scoped to this revision
    /// and this FLUVI process. Simulation ticks do not advance it.
    revision: u64,
    /// Streets in physical map order, including accepted unsaved edits.
    streets: Vec<Street>,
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
    pub(super) fn new(map: &MapDocument, revision: u64) -> Self {
        Self {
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
