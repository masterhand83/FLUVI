//! Street evolution owns snapshot preparation, movement, and update completion.
//! All movement reads current cells and writes retained next-state buffers.

use super::{Calle, CalleType, LaneDirection, rules};

impl Calle {
    /// Advance the street from its snapshot, using open ends or periodic wrapping.
    /// Applies pending parking effects and clears per-update flags.
    /// No allocations or changes to traffic randomness.
    pub fn update(&mut self) {
        self.prepare_update();
        if self.config.periodic {
            self.update_periodic();
        } else {
            self.update_open();
        }
        self.finish_update();
    }

    fn prepare_update(&mut self) {
        self.next.copy_from_slice(&self.cells);
        self.next_appearances.copy_from_slice(&self.appearances);
        for i in 0..self.cells.len() {
            if self.consumed[i] {
                self.next[i] = 0;
            } else if self.spawned[i] != 0 {
                self.next[i] = self.spawned[i];
                self.next_appearances[i] = self.new_appearance();
            }
        }
    }

    fn update_periodic(&mut self) {
        let size = self.config.tamano;
        for lane in 0..self.config.carriles {
            let start = lane * size;
            for index in 0..size {
                let source = start + index;
                let next = match self.lane_direction(lane) {
                    LaneDirection::Forward => (index + 1) % size,
                    LaneDirection::Reverse => (index + size - 1) % size,
                };
                let destination = start + next;
                if (1..=6).contains(&self.cells[source])
                    && !self.consumed[source]
                    && self.spawned[source] == 0
                    && self.spawned[destination] == 0
                    && !self.outgoing[source]
                    && !self.waiting[source]
                    && !self.waiting[destination]
                    && self.cells[destination] == 0
                {
                    self.next[source] = 0;
                    self.next[destination] = self.cells[source];
                    self.next_appearances[destination] = self.appearances[source];
                }
            }
        }
    }

    fn update_open(&mut self) {
        let size = self.config.tamano;
        for lane in 0..self.config.carriles {
            if size > 1 {
                let reverse = self.lane_direction(lane) == LaneDirection::Reverse;
                let start = lane * size;
                for i in 0..size {
                    if self.waiting[start + i]
                        || self.consumed[start + i]
                        || self.spawned[start + i] != 0
                    {
                        continue;
                    }
                    let left = i.checked_sub(1).map(|p| self.cells[start + p]).unwrap_or(0);
                    let right = if i + 1 < size {
                        self.cells[start + i + 1]
                    } else {
                        0
                    };
                    let center = self.cells[start + i];
                    let (mut upstream, downstream) = if reverse {
                        (right, left)
                    } else {
                        (left, right)
                    };
                    let previous = if reverse {
                        i.checked_add(1).filter(|&p| p < size)
                    } else {
                        i.checked_sub(1)
                    };
                    if previous.is_some_and(|p| self.waiting[start + p] || self.consumed[start + p])
                    {
                        upstream = 0;
                    }
                    self.next[start + i] = rules::transition(upstream, center, downstream);
                    if center == 0
                        && (1..=6).contains(&self.next[start + i])
                        && let Some(previous) = previous
                    {
                        self.next_appearances[start + i] = self.appearances[start + previous];
                    }
                }
            }
            if self.config.tipo == CalleType::Devorador {
                let exit = lane * size + self.exit_cell(lane);
                if (1..=6).contains(&self.next[exit]) {
                    self.next[exit] = 0;
                }
            }
        }
    }

    fn finish_update(&mut self) {
        self.waiting.fill(false);
        self.consumed.fill(false);
        self.spawned.fill(0);
        std::mem::swap(&mut self.cells, &mut self.next);
        std::mem::swap(&mut self.appearances, &mut self.next_appearances);
    }
}
