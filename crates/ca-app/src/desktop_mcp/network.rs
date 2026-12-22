use super::Outcome;
use super::buildings::Shape;
use super::snapshot::{Direction, StreetKind};
use crate::map_session::MapSession;
use ca_core::buildings::BuildingEdit;
use ca_core::connections::{Connection, Mapping, MergeRow, WeightedRow};
use ca_core::{
    streets::{StreetChange, StreetEdit},
    traffic::{CalleType, LaneDirection},
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

/// Zero-based physical streets, lanes and cells, independent of travel direction.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Endpoints {
    source_street: usize,
    source_lane: usize,
    /// -1 follows the last physical cell on resize.
    source_cell: isize,
    destination_street: usize,
    destination_lane: usize,
    destination_cell: usize,
}

impl From<Mapping> for Endpoints {
    fn from(m: Mapping) -> Self {
        Self {
            source_street: m.source_street,
            source_lane: m.source_lane,
            source_cell: m.source_cell,
            destination_street: m.destination_street,
            destination_lane: m.destination_lane,
            destination_cell: m.destination_cell,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Merge {
    mapping: Endpoints,
    enabled: bool,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Trial {
    mapping: Endpoints,
    /// Fraction from 0 to 1.
    probability: f64,
}

impl From<&WeightedRow> for Trial {
    fn from(row: &WeightedRow) -> Self {
        Self {
            mapping: row.mapping.into(),
            probability: row.weight,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum Link {
    Linear {
        mapping: Endpoints,
    },
    Incorporation {
        rows: Vec<Merge>,
    },
    /// Independent trials in row order.
    Probabilistic {
        rows: Vec<Trial>,
    },
    /// Legacy split: two or more destinations with a common source and total probability 1.
    WeightedSplit {
        rows: Vec<Trial>,
    },
}

impl From<Endpoints> for Mapping {
    fn from(m: Endpoints) -> Self {
        Self {
            source_street: m.source_street,
            source_lane: m.source_lane,
            source_cell: m.source_cell,
            destination_street: m.destination_street,
            destination_lane: m.destination_lane,
            destination_cell: m.destination_cell,
        }
    }
}

impl From<Trial> for WeightedRow {
    fn from(row: Trial) -> Self {
        Self {
            mapping: row.mapping.into(),
            weight: row.probability,
        }
    }
}

impl From<Link> for Connection {
    fn from(link: Link) -> Self {
        match link {
            Link::Linear { mapping } => Self::Lineal(mapping.into()),
            Link::Incorporation { rows } => Self::Incorporacion(
                rows.into_iter()
                    .map(|r| MergeRow {
                        mapping: r.mapping.into(),
                        enabled: r.enabled,
                    })
                    .collect(),
            ),
            Link::Probabilistic { rows } => {
                Self::ProbabilityTrials(rows.into_iter().map(Into::into).collect())
            }
            Link::WeightedSplit { rows } => {
                Self::Probabilistica(rows.into_iter().map(Into::into).collect())
            }
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Input {
    /// Use mapSession from map_snapshot.
    map_session: String,
    /// Optional condition on the full network configuration.
    revision: Option<u64>,
    /// Supply targetRevision from the snapshot for indexed changes without a revision condition.
    target_revision: Option<u64>,
    change: Change,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum Change {
    ConfigureParking {
        index: usize,
        config: Box<super::buildings::Config>,
    },
    DisableParking {
        index: usize,
    },
    AddBuilding {
        label: String,
        shape: Shape,
        #[serde(default)]
        angle: f64,
        color: Option<String>,
    },
    ReplaceBuilding {
        index: usize,
        label: String,
        shape: Shape,
        #[serde(default)]
        angle: f64,
        color: Option<String>,
    },
    DeleteBuilding {
        index: usize,
    },
    Profiles {
        enabled: bool,
        /// Seven days from Sunday, each with 24 hourly multipliers from 0 to 3 starting at midnight.
        week: Box<[[f64; 24]; 7]>,
    },
    /// Override stored probabilities before hourly scaling. Fraction from 0 to 1.
    GenerationOverride {
        probability: f64,
    },
    ClearGenerationOverride {},
    /// Set lane count and physical directions on every listed street. Supply 1 to 10 directions.
    BulkLanes {
        streets: Vec<usize>,
        directions: Vec<Direction>,
    },
    Direction {
        street: usize,
        lane: usize,
        direction: Direction,
    },
    LaneGeneration {
        street: usize,
        lane: usize,
        enabled: bool,
    },
    StreetKind {
        street: usize,
        kind: StreetKind,
    },
    /// Stored generator probability, fraction from 0 to 1.
    Generation {
        street: usize,
        probability: f64,
    },
    /// Lane change probability, fraction from 0 to 1.
    #[serde(rename = "laneChange")]
    LaneChangeProbability {
        street: usize,
        probability: f64,
    },
    AddConnection {
        link: Link,
    },
    ReplaceConnection {
        index: usize,
        link: Link,
    },
    DeleteConnection {
        index: usize,
    },
}

pub enum NetworkEdit {
    Building(BuildingEdit),
    Profiles(Box<ca_core::virtual_time::VirtualTime>),
    Override(Option<f64>),
    Street(StreetEdit),
    Add(Connection),
    Replace(usize, Connection),
    Delete(usize),
}

impl From<Direction> for LaneDirection {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::Forward => Self::Forward,
            Direction::Reverse => Self::Reverse,
        }
    }
}

impl From<StreetKind> for CalleType {
    fn from(kind: StreetKind) -> Self {
        match kind {
            StreetKind::Generator => Self::Generador,
            StreetKind::Connection => Self::Conexion,
            StreetKind::Sink => Self::Devorador,
        }
    }
}

impl Input {
    pub(super) fn is_parking(&self) -> bool {
        matches!(
            self.change,
            Change::ConfigureParking { .. } | Change::DisableParking { .. }
        )
    }

    pub(super) fn parking<S>(
        self,
        session: &MapSession<S>,
    ) -> Result<crate::parking_form::ParkingRequest, Outcome> {
        self.check_scope(session)?;
        let (index, config) = match self.change {
            Change::ConfigureParking { index, config } => (index, Some((*config).into())),
            Change::DisableParking { index } => (index, None),
            _ => return Err(Outcome::Invalid("Expected parking change.".into())),
        };
        let map = session.document();
        if index >= map.buildings().len() {
            return Err(Outcome::Invalid("Unknown building index.".into()));
        }
        if let Some(config) = &config {
            map.model()
                .validate_parking(index, config)
                .map_err(|e| Outcome::Invalid(e.0.into()))?;
        }
        Ok((index, config))
    }

    fn check_scope<S>(&self, session: &MapSession<S>) -> Result<(), Outcome> {
        if !session.matches_snapshot(&self.map_session, self.revision)
            || self
                .target_revision
                .is_some_and(|r| r != session.target_revision())
        {
            return Err(Outcome::Changed);
        }
        if self.revision.is_none()
            && self.target_revision.is_none()
            && !matches!(
                self.change,
                Change::Profiles { .. }
                    | Change::GenerationOverride { .. }
                    | Change::ClearGenerationOverride {}
            )
        {
            return Err(Outcome::Invalid(
                "Supply targetRevision or revision from map_snapshot for indexed edits.".into(),
            ));
        }
        let map = session.document();
        if map.editing_street().is_some() {
            return Err(Outcome::Busy);
        }
        Ok(())
    }

    pub(super) fn apply<S>(
        self,
        session: &mut MapSession<S>,
        enqueue: impl FnOnce(&NetworkEdit) -> bool,
    ) -> Outcome {
        if let Err(outcome) = self.check_scope(session) {
            return outcome;
        }
        let map = session.document();
        let update = |street, change| NetworkEdit::Street(StreetEdit::Update(street, change));
        let edit = match self.change {
            Change::ConfigureParking { .. } | Change::DisableParking { .. } => {
                return Outcome::Busy;
            }
            Change::AddBuilding {
                label,
                shape,
                angle,
                color,
            } => match shape.build(None, label, angle, color) {
                Ok(b) => NetworkEdit::Building(BuildingEdit::Create(b)),
                Err(e) => return Outcome::Invalid(e.0.into()),
            },
            Change::ReplaceBuilding {
                index,
                label,
                shape,
                angle,
                color,
            } => match shape.build(map.buildings().get(index), label, angle, color) {
                Ok(b) => NetworkEdit::Building(BuildingEdit::Update(index, b)),
                Err(e) => return Outcome::Invalid(e.0.into()),
            },
            Change::DeleteBuilding { index } => NetworkEdit::Building(BuildingEdit::Delete(index)),
            Change::Profiles { enabled, week } => {
                let mut time = Box::new(map.time().clone());
                time.enabled = enabled;
                for (day, hours) in week.iter().enumerate() {
                    if !time.set_profile(day, *hours) {
                        return Outcome::Invalid("Hourly multipliers must be in 0..=3.".into());
                    }
                }
                NetworkEdit::Profiles(time)
            }
            Change::GenerationOverride { probability } => {
                if !(0.0..=1.0).contains(&probability) {
                    return Outcome::Invalid("Probability must be in 0..=1.".into());
                }
                NetworkEdit::Override(Some(probability))
            }
            Change::ClearGenerationOverride {} => NetworkEdit::Override(None),
            Change::BulkLanes {
                streets,
                directions,
            } => NetworkEdit::Street(StreetEdit::Bulk {
                streets,
                lanes: directions.len(),
                directions: directions.into_iter().map(Into::into).collect(),
            }),
            Change::StreetKind { street, kind } => update(street, StreetChange::Type(kind.into())),
            Change::Generation {
                street,
                probability,
            } => update(street, StreetChange::Generation(probability)),
            Change::LaneChangeProbability {
                street,
                probability,
            } => update(street, StreetChange::LaneChange(probability)),
            Change::LaneGeneration {
                street,
                lane,
                enabled,
            } => update(street, StreetChange::LaneGeneration { lane, enabled }),
            Change::Direction {
                street,
                lane,
                direction,
            } => update(
                street,
                StreetChange::Direction {
                    lane,
                    direction: direction.into(),
                },
            ),
            Change::AddConnection { link } => NetworkEdit::Add(link.into()),
            Change::ReplaceConnection { index, link } => NetworkEdit::Replace(index, link.into()),
            Change::DeleteConnection { index } => NetworkEdit::Delete(index),
        };
        if let Err(error) = edit.validate(map) {
            return Outcome::Invalid(error);
        }
        if !enqueue(&edit) {
            return Outcome::Busy;
        }
        edit.commit(session);
        Outcome::Edited
    }
}

impl NetworkEdit {
    fn validate(&self, map: &ca_core::map_json::MapDocument) -> Result<(), String> {
        match self {
            Self::Building(edit) => map.validate_building_edit(edit).map_err(|e| e.0.into()),
            Self::Street(edit) => map.validate_street_edit(edit).map_err(|e| e.to_string()),
            Self::Add(link) => map.validate_link(None, link).map_err(|e| e.to_string()),
            Self::Replace(i, link) => map.validate_link(Some(*i), link).map_err(|e| e.to_string()),
            Self::Delete(i) if *i >= map.model().connections().len() => {
                Err("Unknown connection index.".into())
            }
            Self::Delete(_) | Self::Profiles(_) | Self::Override(_) => Ok(()),
        }
    }

    fn commit<S>(self, session: &mut MapSession<S>) {
        match self {
            Self::Building(edit) => {
                session.edit_buildings(edit).expect("validated building");
            }
            NetworkEdit::Profiles(time) => session.set_time(*time),
            NetworkEdit::Override(value) => session.set_generation_override(value),
            NetworkEdit::Street(edit) => {
                session.edit_streets(edit).expect("validated street edit");
            }
            NetworkEdit::Add(link) => session.add_connection(link).expect("validated connection"),
            NetworkEdit::Replace(i, link) => session
                .replace_connection(i, link)
                .expect("validated replacement"),
            NetworkEdit::Delete(i) => assert!(session.delete_connection(i)),
        }
    }
}

impl From<&Connection> for Link {
    fn from(link: &Connection) -> Self {
        match link {
            Connection::Lineal(m) => Self::Linear {
                mapping: (*m).into(),
            },
            Connection::Incorporacion(rows) => Self::Incorporation {
                rows: rows
                    .iter()
                    .map(|r| Merge {
                        mapping: r.mapping.into(),
                        enabled: r.enabled,
                    })
                    .collect(),
            },
            Connection::ProbabilityTrial(row) => Self::Probabilistic {
                rows: vec![row.into()],
            },
            Connection::ProbabilityTrials(rows) => Self::Probabilistic {
                rows: rows.iter().map(Into::into).collect(),
            },
            Connection::Probabilistica(rows) => Self::WeightedSplit {
                rows: rows.iter().map(Into::into).collect(),
            },
        }
    }
}
