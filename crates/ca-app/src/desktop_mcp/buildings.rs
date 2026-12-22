use ca_core::buildings::{Building, BuildingError, artwork};
use ca_core::{
    cell_index::CellRef,
    parking::{ParkingConfig, ParkingPair},
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

/// Saved world pixels, five per street cell. Polygon vertices include rotation.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum Shape {
    Rectangle {
        center: [f64; 2],
        size: [f64; 2],
    },
    Polygon {
        vertices: Vec<[f64; 2]>,
    },
    Image {
        center: [f64; 2],
        size: [f64; 2],
        /// Bundled artwork key (e.g. escom) or PNG, JPEG or WebP base64 data URL.
        #[serde(deserialize_with = "validate_image")]
        image: String,
    },
}

// Decode on the protocol worker, before dispatch to the UI.
fn validate_image<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let image = String::deserialize(d)?;
    if image.starts_with("data:") {
        crate::building_images::DecodedImage::from_data(&image)
            .map_err(|e| serde::de::Error::custom(e.0))?;
    } else if artwork::path(&image).is_none() {
        return Err(serde::de::Error::custom("Unknown building image key."));
    }
    Ok(image)
}

impl Shape {
    pub(super) fn build(
        self,
        previous: Option<&Building>,
        label: String,
        angle: f64,
        color: Option<String>,
    ) -> Result<Building, BuildingError> {
        let mut b = match self {
            Self::Rectangle { center, size } => Building::rectangle(center, size),
            Self::Polygon { vertices } => Building::polygon(vertices)?,
            Self::Image {
                center,
                size,
                image,
            } => {
                let mut saved = Building::rectangle(center, size).to_json();
                if image.starts_with("data:") {
                    saved["appearanceMode"] = "uploaded-image".into();
                    saved["imageData"] = image.into();
                    if previous.is_some_and(Building::legacy_image_rotation) {
                        saved["imageRotationConvention"] = "legacy".into();
                    }
                } else {
                    saved["imagen"] = image.into();
                }
                Building::from_json(&saved)?
            }
        };
        b.label = label;
        b.angle = angle;
        if let Some(color) = color {
            if !color.starts_with('#')
                || color.len() != 7
                || !color[1..].bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(BuildingError("invalid-color"));
            }
            b.color = color;
        } else if let Some(old) = previous {
            b.color.clone_from(&old.color);
        }
        b.with_saved_metadata(previous)
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub(super) struct Site {
    label: String,
    angle: f64,
    color: String,
    shape: Shape,
    parking: Option<Box<Config>>,
}

impl Site {
    pub(super) fn new(b: &Building, parking: Option<&ParkingConfig>) -> Self {
        let center = b.center;
        let size = b.size;
        let shape = if let Some(vertices) = &b.vertices {
            Shape::Polygon {
                vertices: vertices.clone(),
            }
        } else if let Some(image) = b.image_key().or_else(|| b.image_data()) {
            Shape::Image {
                center,
                size,
                image: image.into(),
            }
        } else {
            Shape::Rectangle { center, size }
        };
        Self {
            label: b.label.clone(),
            angle: b.angle,
            color: b.color.clone(),
            shape,
            parking: parking.map(|p| Box::new(p.into())),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    street: usize,
    lane: usize,
    cell: usize,
}

impl From<CellRef> for Endpoint {
    fn from(c: CellRef) -> Self {
        Self {
            street: c.street,
            lane: c.lane,
            cell: c.index,
        }
    }
}
impl From<Endpoint> for CellRef {
    fn from(c: Endpoint) -> Self {
        Self {
            street: c.street,
            lane: c.lane,
            index: c.cell,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Pair {
    entrance: Endpoint,
    exit: Endpoint,
}

/// Positive capacity, 1–10 distinct pairs of physical cells and 24 hourly
/// fractions (0 to 1) per direction, starting at midnight.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Config {
    capacity: usize,
    pairs: Vec<Pair>,
    entry_probabilities: [f64; 24],
    exit_probabilities: [f64; 24],
}

impl From<&ParkingConfig> for Config {
    fn from(p: &ParkingConfig) -> Self {
        Self {
            capacity: p.capacity,
            pairs: p
                .pairs
                .iter()
                .map(|row| Pair {
                    entrance: row.entrance.into(),
                    exit: row.exit.into(),
                })
                .collect(),
            entry_probabilities: p.entry_probabilities,
            exit_probabilities: p.exit_probabilities,
        }
    }
}
impl From<Config> for ParkingConfig {
    fn from(p: Config) -> Self {
        Self {
            capacity: p.capacity,
            pairs: p
                .pairs
                .into_iter()
                .map(|row| ParkingPair {
                    entrance: row.entrance.into(),
                    exit: row.exit.into(),
                })
                .collect(),
            entry_probabilities: p.entry_probabilities,
            exit_probabilities: p.exit_probabilities,
        }
    }
}
