use super::{Command, Outcome, Request, protocol::Step};
use crate::map_session::MapSession;
use ca_core::disruptions::{Disruption, ScenarioAction};
use ca_core::{
    cell_index::CellRef,
    traffic::{TrafficModel, VehicleAction},
};
use ca_core::{metrics::Metrics, virtual_time::Clock};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Input {
    map_session: String,
    /// Use the latest snapshot revision to reject intervening edits.
    revision: Option<u64>,
    /// Required for physical cells if revision is omitted. Street, lane and
    /// cell indices start at 0. Reverse lanes use the same physical order.
    target_revision: Option<u64>,
    change: Change,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum Change {
    Disrupt {
        street: usize,
        lane: usize,
        cell: usize,
        #[serde(with = "Kind")]
        kind: Disruption,
    },
    RemoveDisruption {
        street: usize,
        lane: usize,
        cell: usize,
    },
    ClearDisruptions {},
    /// Each tick can block one eligible cell with water.
    Rain {
        active: bool,
        /// Probability per tick, 0 through 1.
        probability: f64,
    },
    /// Block eligible cells with water (1–100 percent of total cells).
    InstantFlood {
        percent: u8,
    },
    /// Replace disruptions with water outside lane zero.
    MassFlood {},
    RandomPotholes {},
    Pause {},
    Resume {},
    /// Set ticks per second (1–60).
    Speed {
        rate: f64,
    },
    /// Sunday = 0. Set [weekday,hour,minute,second]. Clears traffic and metrics.
    Time {
        clock: [u8; 4],
    },
    /// Insert one vehicle into an empty physical cell.
    Insert {
        street: usize,
        lane: usize,
        cell: usize,
    },
    ClearVehicles {},
    RandomFill {
        /// Probability per empty cell, 0 through 1.
        probability: f64,
    },
    #[serde(skip)]
    Step(u32),
}

#[derive(serde::Serialize, Deserialize, JsonSchema)]
#[serde(remote = "Disruption", rename_all = "camelCase")]
pub(super) enum Kind {
    LaneBlock,
    Flood,
    Pothole,
    Worker,
    Tree,
    Cone,
}

impl From<Step> for Input {
    fn from(step: Step) -> Self {
        Self {
            map_session: step.map_session,
            revision: step.revision,
            target_revision: None,
            change: Change::Step(step.ticks),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    Rain(bool, f64),
    Scenario(ScenarioAction),
    Insert(CellRef),
    Vehicles(VehicleAction),
    Playing(bool),
    Speed(f64),
    Time(Clock),
    Step(u32),
}

impl Action {
    pub fn check_count(action: ScenarioAction, count: usize) -> Result<(), &'static str> {
        if count == 0
            && matches!(
                action,
                ScenarioAction::Paint(..) | ScenarioAction::Click(..)
            )
        {
            return Err("The selected cell cannot be changed.");
        }
        Ok(())
    }

    /// Check occupancy on the live owner immediately before a toggle.
    pub fn validate(self, model: &TrafficModel) -> Result<(), &'static str> {
        if let Action::Scenario(ScenarioAction::Click(cell, _)) = self
            && model.disruption(cell).is_none()
        {
            return Err("Select a cell with a disruption.");
        }
        if let Action::Insert(cell) = self
            && model.cell_state(cell) != Some(0)
        {
            return Err("Select an empty physical cell.");
        }
        Ok(())
    }
}

pub struct Live {
    pub action: Action,
    reply: oneshot::Sender<Outcome>,
}

impl Live {
    pub fn finish(self, result: Result<(), &'static str>) {
        let _ = self.reply.send(match result {
            Ok(()) => Outcome::Applied,
            Err(message) => Outcome::Invalid(message.into()),
        });
    }
}

impl Request {
    pub fn is_live(&self) -> bool {
        matches!(self.command, Command::Live(_))
    }

    pub fn live<S>(self, session: &MapSession<S>, playing: bool, busy: bool) -> Option<Live> {
        let Command::Live(input) = self.command else {
            return None;
        };
        if self.reply.is_closed() {
            return None;
        }
        let outcome = if !self.client.execution_granted() {
            Outcome::Denied
        } else if !session.matches_snapshot(&input.map_session, input.revision)
            || input
                .target_revision
                .is_some_and(|r| r != session.target_revision())
        {
            Outcome::Changed
        } else if busy {
            Outcome::Busy
        } else {
            let scoped = input.revision.is_some() || input.target_revision.is_some();
            let action = match input.change {
                Change::Disrupt {
                    street,
                    lane,
                    cell,
                    kind,
                } if scoped => Some(Action::Scenario(ScenarioAction::Paint(
                    CellRef {
                        street,
                        lane,
                        index: cell,
                    },
                    kind,
                ))),
                Change::RemoveDisruption { street, lane, cell } if scoped => {
                    Some(Action::Scenario(ScenarioAction::Click(
                        CellRef {
                            street,
                            lane,
                            index: cell,
                        },
                        Disruption::LaneBlock,
                    )))
                }
                Change::ClearDisruptions {} => Some(Action::Scenario(ScenarioAction::Clear)),
                Change::RandomPotholes {} => Some(Action::Scenario(ScenarioAction::RandomPotholes)),
                Change::MassFlood {} => Some(Action::Scenario(ScenarioAction::MassFlood)),
                Change::InstantFlood { percent } if (1..=100).contains(&percent) => {
                    Some(Action::Scenario(ScenarioAction::InstantFlood(percent)))
                }
                Change::Rain {
                    active,
                    probability,
                } if (0.0..=1.).contains(&probability) => Some(Action::Rain(active, probability)),
                Change::Insert { street, lane, cell } if scoped => Some(Action::Insert(CellRef {
                    street,
                    lane,
                    index: cell,
                })),
                Change::ClearVehicles {} => Some(Action::Vehicles(VehicleAction::Clear)),
                Change::RandomFill { probability } if (0.0..=1.).contains(&probability) => {
                    Some(Action::Vehicles(VehicleAction::Fill(probability)))
                }
                Change::Pause {} => Some(Action::Playing(false)),
                Change::Resume {} => Some(Action::Playing(true)),
                Change::Speed { rate } if (1.0..=60.).contains(&rate) => Some(Action::Speed(rate)),
                Change::Time {
                    clock: [d, h, m, s],
                } => Clock::new(d, h, m, s).map(Action::Time),
                Change::Step(n) if !playing => Some(Action::Step(n)),
                _ => None,
            };
            if let Some(action) = action {
                return Some(Live {
                    action,
                    reply: self.reply,
                });
            }
            Outcome::Invalid("Check simulation settings and pause before stepping.".into())
        };
        let _ = self.reply.send(outcome);
        None
    }
}

pub(super) struct Playback {
    pub playing: bool,
    pub rate: f64,
    pub edits: u64,
    next: Instant,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            playing: false,
            rate: 10.,
            edits: 0,
            next: Instant::now(),
        }
    }
}

impl Playback {
    fn interval(&self) -> Duration {
        Duration::from_secs_f64(1. / self.rate)
    }

    pub fn advance(&mut self, session: &mut MapSession<()>, metrics: &mut Metrics) -> Duration {
        if !self.playing {
            return Duration::MAX;
        }
        let now = Instant::now();
        if self.next <= now {
            session.step(metrics, 1);
            self.next = now + self.interval();
        }
        self.next.saturating_duration_since(Instant::now())
    }

    pub fn apply(&mut self, live: Live, session: &mut MapSession<()>, metrics: &mut Metrics) {
        if let Err(error) = live.action.validate(session.document().model()) {
            return live.finish(Err(error));
        }
        match live.action {
            Action::Rain(active, p) => session
                .live_traffic()
                .set_rain(active, p)
                .expect("validated rain"),
            Action::Scenario(action) => {
                let count = session
                    .live_traffic()
                    .disrupt(action)
                    .expect("validated scenario");
                if let Err(error) = Action::check_count(action, count) {
                    return live.finish(Err(error));
                }
            }
            Action::Insert(cell) => {
                session.live_traffic().toggle_vehicle(cell);
            }
            Action::Vehicles(VehicleAction::Clear) => session.live_traffic().clear_vehicles(),
            Action::Vehicles(VehicleAction::Fill(p)) => session
                .live_traffic()
                .random_fill(p)
                .expect("validated probability"),
            Action::Playing(value) => self.playing = value,
            Action::Speed(rate) => self.rate = rate,
            Action::Time(clock) => {
                session.reset_scenario_time(clock, &mut ());
                *metrics = Metrics::new(session.document().model().streets());
            }
            Action::Step(n) => {
                session.step(metrics, n);
                return live.finish(Ok(()));
            }
        }
        if matches!(
            live.action,
            Action::Speed(_) | Action::Playing(_) | Action::Time(_)
        ) {
            self.next = Instant::now() + self.interval();
        }
        session.presentation_changed();
        self.edits += 1;
        live.finish(Ok(()));
    }
}
