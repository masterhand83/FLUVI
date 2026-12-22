//! Temporary road obstructions with an independent, seeded random stream.
use super::{TrafficError, TrafficModel};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccidentSettings {
    enabled: bool,
    probability: f64,
    duration_seconds: u32,
}

impl Default for AccidentSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            probability: 0.001,
            duration_seconds: 60,
        }
    }
}

impl AccidentSettings {
    /// Probability is a fraction; each completed tick represents two seconds.
    pub fn new(
        enabled: bool,
        probability: f64,
        duration_seconds: u32,
    ) -> Result<Self, TrafficError> {
        if !probability.is_finite() || !(0.0..=1.0).contains(&probability) {
            return Err(TrafficError::Probability);
        }
        if duration_seconds == 0 || !duration_seconds.is_multiple_of(2) {
            return Err(TrafficError::AccidentDuration);
        }
        Ok(Self {
            enabled,
            probability,
            duration_seconds,
        })
    }

    pub fn enabled(self) -> bool {
        self.enabled
    }
    pub fn probability(self) -> f64 {
        self.probability
    }
    pub fn duration_seconds(self) -> u32 {
        self.duration_seconds
    }
}

impl TrafficModel {
    /// Temporary blocks are excluded from saved scenarios. Report the
    /// remaining lifetime in ticks when observing a live simulation.
    pub fn active_accidents(&self) -> impl Iterator<Item = (crate::cell_index::CellRef, u32)> + '_ {
        self.streets.iter().enumerate().flat_map(|(street, road)| {
            let length = road.config.tamano;
            road.accident_ticks
                .iter()
                .enumerate()
                .filter_map(move |(i, &ticks)| {
                    (ticks > 0).then_some((
                        crate::cell_index::CellRef {
                            street,
                            lane: i / length,
                            index: i % length,
                        },
                        ticks,
                    ))
                })
        })
    }

    pub(crate) fn is_accident(&self, cell: crate::cell_index::CellRef) -> bool {
        let street = &self.streets[cell.street];
        street.accident_ticks[cell.lane * street.config.tamano + cell.index] > 0
    }

    pub(crate) fn clear_accidents(&mut self) {
        for street in &mut self.streets {
            for i in 0..street.cells.len() {
                if street.accident_ticks[i] > 0 {
                    street.cells[i] = 0;
                    street.marks[i] = None;
                    street.accident_ticks[i] = 0;
                }
            }
        }
    }

    pub fn accidents(&self) -> AccidentSettings {
        self.accidents
    }

    pub fn set_accidents(&mut self, settings: AccidentSettings) {
        self.accidents = settings;
    }

    pub(crate) fn apply_accidents(&mut self) {
        for street in &mut self.streets {
            for i in 0..street.cells.len() {
                if street.accident_ticks[i] > 0 {
                    street.accident_ticks[i] -= 1;
                    if street.accident_ticks[i] == 0 {
                        street.cells[i] = 0;
                        street.marks[i] = None;
                    }
                } else if self.accidents.enabled
                    && self.accidents.probability > 0.0
                    && (1..=6).contains(&street.cells[i])
                    && crate::random::unit(&mut self.accident_random) < self.accidents.probability
                {
                    street.cells[i] = 7;
                    street.marks[i] = Some(super::disruptions::Disruption::LaneBlock);
                    street.accident_ticks[i] = self.accidents.duration_seconds / 2;
                }
            }
        }
    }
}
