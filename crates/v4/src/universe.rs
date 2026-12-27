//! Every cell, and which ones are neighbours. It hands each cell its neighbours and nothing else: the
//! rules are in `cell`.

use crate::cell::{Cell, Constraint, Feedback, STEPS};
use crate::{Packet, Physics, Pos};

#[derive(Clone, Debug, PartialEq)]
pub struct Universe {
    pub physics: Physics,
    pub cells: Vec<Cell>,
}

impl Universe {
    /// A universe at phase 0 holding `packets`, its fields and feedback already published.
    pub fn new(physics: Physics, packets: &[Packet]) -> Universe {
        let space = physics.space;
        let cell = |i| Cell::new(space.spot(i), space.open_sides(i), &physics.constants);
        let mut u = Universe { physics, cells: (0..space.len()).map(cell).collect() };
        for p in packets {
            u.cells[space.region(p.position)].cached.push(*p);
        }
        u.cells = (0..u.cells.len()).map(|i| u.cells[i].settle_in(&u.neighbours(i))).collect();
        u.cells =
            (0..u.cells.len()).map(|i| u.cells[i].publish_feedback(&u.neighbours(i), &physics.constants)).collect();
        u
    }

    /// What cell `i` can read besides itself.
    fn neighbours(&self, i: usize) -> Vec<&Cell> {
        self.physics.space.neighbours(i).map(|n| &self.cells[n]).collect()
    }

    /// Check local phases: may cell `i` take its next step, or is a neighbour behind it?
    pub fn may_update(&self, i: usize) -> bool {
        self.cells[i].may_update(&self.neighbours(i))
    }

    /// Cell `i` takes the next step of its update, or sleeps while a neighbour is behind it.
    /// Returns whether it took one.
    pub fn update(&mut self, i: usize) -> bool {
        let next = self.cells[i].update(&self.neighbours(i), &self.physics.constants);
        let took = next.is_some();
        if let Some(next) = next {
            self.cells[i] = next;
        }
        took
    }

    /// Every cell takes one step.
    pub fn step(&mut self) {
        for i in 0..self.cells.len() {
            self.update(i);
        }
    }

    /// Every cell takes a whole phase.
    pub fn advance(&mut self) {
        for _ in STEPS {
            self.step();
        }
    }

    // For looking at the universe from outside. No cell uses these.

    /// The feedback published for `packet` by the cells in its locale, nearest first.
    pub fn feedback_for(&self, packet: &Packet) -> Vec<&Feedback> {
        let from = |at: Pos| self.cells.iter().find(|c| c.position == at);
        let mine = |c: &'_ Cell| c.feedback.iter().position(|f| f.packet == *packet);
        packet.locale.cells().filter_map(from).filter_map(|c| mine(c).map(|n| &c.feedback[n])).collect()
    }

    /// The hard constraints on `packet`: what stops it where it does stop.
    pub fn stopped_by(&self, packet: &Packet) -> Vec<Constraint> {
        packet.stopped_by(&self.feedback_for(packet))
    }

    /// The local density at `p`: the average of the density fields of the three cells nearest it,
    /// each counting for nothing where it has fallen to 0.
    pub fn local_density(&self, p: Pos) -> f32 {
        self.physics.space.locale(p).into_iter().map(|i| self.cells[i].density().at(p).max(0.0)).sum::<f32>() / 3.0
    }

    pub fn packets(&self) -> impl Iterator<Item = &Packet> {
        self.cells.iter().flat_map(|c| &c.cached)
    }
}
