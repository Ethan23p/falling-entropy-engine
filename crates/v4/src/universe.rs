//! Every cell, and which ones are neighbours. It gives each cell its neighbours and nothing else: the
//! rules are in `cell`. Where a cell sits is known here, never there.

use crate::cell::{Cell, Feedback, Neighbour, STEPS};
use crate::{Map, Packet, Physics, Pos};

#[derive(Clone, Debug, PartialEq)]
pub struct Universe {
    pub physics: Physics,
    pub cells: Vec<Cell>,
}

impl Universe {
    /// A universe at phase 0 holding `packets`, positioned on the play field.
    pub fn new(physics: Physics, packets: &[Packet]) -> Universe {
        let space = physics.space;
        let place = |p: &Packet| (space.region(p.position), p.shifted(space.spot(space.region(p.position)) * -1.0));
        Universe::holding(physics, packets.iter().map(place))
    }

    /// A universe at phase 0 holding `packets`, each positioned from the center of the cell it is
    /// in. Its fields and feedback are already published.
    pub fn holding(physics: Physics, packets: impl IntoIterator<Item = (usize, Packet)>) -> Universe {
        let cell = |i| Cell::new(physics.space.open_sides(i), &physics.constants);
        let mut u = Universe { physics, cells: (0..physics.space.len()).map(cell).collect() };
        for (i, p) in packets {
            u.cells[i].cached.push(p);
        }
        u.cells = (0..u.cells.len()).map(|i| u.cells[i].settle_in(&u.neighbours(i))).collect();
        u.cells =
            (0..u.cells.len()).map(|i| u.cells[i].publish_feedback(&u.neighbours(i), &physics.constants)).collect();
        u
    }

    /// What cell `i` can read besides itself: each neighbour, and the way there.
    fn neighbours(&self, i: usize) -> Vec<Neighbour<'_>> {
        let there = |(way, n): (Pos, Option<usize>)| n.map(|n| Neighbour { way, cell: &self.cells[n] });
        self.physics.space.sides(i).filter_map(there).collect()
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

    /// Every packet, positioned on the play field.
    pub fn packets(&self) -> impl Iterator<Item = Packet> + '_ {
        let on = |(i, c): (usize, &'_ Cell)| {
            let spot = self.physics.space.spot(i);
            c.cached.iter().map(|p| p.shifted(spot)).collect::<Vec<_>>()
        };
        self.cells.iter().enumerate().flat_map(on)
    }

    /// The feedback cell `i` reads for its packet `n`, nearest cell first.
    pub fn feedback_for(&self, i: usize, n: usize) -> Vec<Feedback> {
        self.cells[i].feedback_for(&self.neighbours(i), &self.cells[i].cached[n])
    }

    /// Everything on the play field.
    pub fn map(&self) -> Map {
        Map::of(self)
    }
}
