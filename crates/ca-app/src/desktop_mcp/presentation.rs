use super::{Command, Outcome, Request};
use crate::map_session::MapSession;
use ca_core::{map_background::MapBackground, map_json::MapDocument};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Input {
    map_session: String,
    revision: Option<u64>,
    change: Change,
}

#[derive(Deserialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Change {
    Background {
        /// sky, blue, guinda, grey, white or #RRGGBB.
        color: String,
    },
    /// Embedded image. Top left and size in saved pixels. Rotation in degrees.
    Reference {
        data_url: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        rotation: Option<f64>,
        opacity: Option<f64>,
        visible: Option<bool>,
        locked: Option<bool>,
    },
    RemoveReference {},
    /// Center and visible width in cell units. Normal camera limits apply.
    Camera {
        center: [f32; 2],
        width: f32,
    },
    Roads {
        surface: [u8; 3],
        edges: [u8; 3],
        dividers: [u8; 3],
        resolution: Resolution,
    },
    Vehicles {
        heat: bool,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum Resolution {
    Performance,
    Balanced,
    Quality,
}

pub enum Presentation {
    Background(MapBackground),
    Reference(Option<Value>),
    Camera { center: [f32; 2], width: f32 },
    Roads(ca_gpu::RoadAppearance),
    Vehicles(bool),
}

pub(super) struct Edit {
    map_session: String,
    revision: Option<u64>,
    change: Presentation,
}

impl Input {
    pub fn needs_renderer(&self) -> bool {
        matches!(
            self.change,
            Change::Camera { .. } | Change::Roads { .. } | Change::Vehicles { .. }
        )
    }
    // Decode on the protocol worker, before sending the edit to either owner.
    pub fn validate(self) -> Result<Edit, String> {
        let change = match self.change {
            Change::Background { color } => {
                let background = if let Some(preset) = MapBackground::PRESETS
                    .into_iter()
                    .find(|b| b.code() == color)
                {
                    preset
                } else {
                    let custom =
                        MapBackground::from_json(&json!({"preset":"custom","color":color}));
                    if !color.starts_with('#') || !matches!(custom, MapBackground::Custom(_)) {
                        return Err("Use a preset or #RRGGBB.".into());
                    }
                    custom
                };
                Presentation::Background(background)
            }
            Change::Reference {
                data_url,
                x,
                y,
                width,
                height,
                rotation,
                opacity,
                visible,
                locked,
            } => {
                let opacity = opacity.unwrap_or(1.);
                if !(0.0..=1.).contains(&opacity) {
                    return Err("Opacity must be between 0 and 1.".into());
                }
                crate::reference_images::codec::from_data(&data_url)
                    .map_err(|_| "Invalid reference image data URL.")?;
                let image = json!({"dataUrl":data_url,"x":x,"y":y,"width":width,"height":height,
                    "rotation":rotation.unwrap_or_default(),"opacity":opacity,
                    "visible":visible.unwrap_or(true),"locked":locked.unwrap_or(false)});
                MapDocument::validate_reference_image(Some(&image))
                    .map_err(|_| "Invalid reference placement.")?;
                Presentation::Reference(Some(image))
            }
            Change::RemoveReference {} => Presentation::Reference(None),
            Change::Camera { center, width } => {
                if !center.into_iter().all(f32::is_finite) || !width.is_finite() || width <= 0. {
                    return Err("Use a finite center and positive width.".into());
                }
                Presentation::Camera { center, width }
            }
            Change::Roads {
                surface,
                edges,
                dividers,
                resolution,
            } => Presentation::Roads(ca_gpu::RoadAppearance {
                surface,
                edges,
                dividers,
                resolution: match resolution {
                    Resolution::Performance => ca_gpu::RoadResolution::Performance,
                    Resolution::Balanced => ca_gpu::RoadResolution::Balanced,
                    Resolution::Quality => ca_gpu::RoadResolution::Quality,
                },
            }),
            Change::Vehicles { heat } => Presentation::Vehicles(heat),
        };
        Ok(Edit {
            map_session: self.map_session,
            revision: self.revision,
            change,
        })
    }
}

impl Request {
    pub fn presentation<S>(
        self,
        session: &mut MapSession<S>,
        apply: impl FnOnce(&Presentation) -> bool,
    ) -> Option<Self> {
        let Command::Presentation(edit) = self.command else {
            return Some(self);
        };
        if self.reply.is_closed() {
            return None;
        }
        let outcome = if !self.client.network_edit_granted() {
            Outcome::Denied
        } else if !session.matches_snapshot(&edit.map_session, edit.revision) {
            Outcome::Changed
        } else if !apply(&edit.change) {
            Outcome::Busy
        } else {
            match edit.change {
                Presentation::Background(background) => session.set_map_background(background),
                Presentation::Reference(image) => session
                    .set_reference_image(image)
                    .expect("validated reference"),
                _ => session.presentation_changed(),
            }
            Outcome::Edited
        };
        let _ = self.reply.send(outcome);
        None
    }
}
