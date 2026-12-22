use ca_core::{
    map_json::{MapDocument, StreetPlacement},
    traffic::{CalleType, LaneDirection},
};
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

#[derive(Serialize, JsonSchema)]
pub struct MapSnapshot<'a> {
    name: &'a str,
    /// Always false: the working map has no saved destination, even after import.
    saved: bool,
    /// Starts at zero. Increases for each successful replacement.
    revision: u64,
    /// Streets in physical map order. Indices apply to this revision only.
    streets: Vec<Street<'a>>,
}

type Point = [f64; 2];

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Street<'a> {
    /// Zero-based street index in physical map order.
    index: usize,
    name: &'a str,
    kind: StreetKind,
    /// Coordinates are [x, y] in cell widths (five v1 map units per cell width).
    /// X increases to the right and Y increases down. No camera transform is applied.
    geometry: Geometry<'a>,
    /// Number of physical cells in each lane. Cell indices are zero-based
    /// and do not change with the travel direction.
    cells_per_lane: usize,
    /// Generation probability as a fraction from 0 to 1.
    generation_probability: f64,
    /// Lane change probability as a fraction from 0 to 1.
    lane_change_probability: f64,
    /// Zero-based physical lane order, independent of travel direction.
    lanes: Vec<Lane>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum StreetKind {
    Generator,
    Connection,
    Sink,
}

#[derive(Serialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Geometry<'a> {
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
        /// Curve sections from the start to the end of the centerline.
        /// Section indices are zero-based and are independent of physical cell indices.
        sections: Vec<Section<'a>>,
    },
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Vertex {
    /// Zero-based physical cell index.
    cell_index: usize,
    /// Angle offset in degrees counterclockwise.
    offset_degrees: f64,
}

#[derive(Serialize, JsonSchema)]
struct Section<'a> {
    /// Control points [x, y] in cell widths, in curve order.
    controls: &'a [Point],
    /// End point [x, y] in cell widths.
    end: Point,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Lane {
    direction: Direction,
    generation_enabled: bool,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum Direction {
    /// Travels towards increasing physical cell indices (clockwise on roundabouts).
    Forward,
    /// Travels towards decreasing physical cell indices (counterclockwise on roundabouts).
    Reverse,
}

impl<'a> MapSnapshot<'a> {
    pub(super) fn from_map(map: &'a MapDocument, revision: u64) -> Self {
        Self {
            name: map.name(),
            saved: false,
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
                        name: &placement.name,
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
                                generation_enabled: street.lane_generation_enabled(lane),
                            })
                            .collect(),
                    }
                })
                .collect(),
        }
    }
}

impl<'a> From<&'a StreetPlacement> for Geometry<'a> {
    fn from(placement: &'a StreetPlacement) -> Self {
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
                        controls: &section.controls,
                        end: section.end,
                    })
                    .collect(),
            }
        } else if placement.has_legacy_curve() {
            Self::LegacyCurve {
                origin: placement.origin,
                angle_degrees: placement.angle_degrees,
                vertices: placement
                    .vertices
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
