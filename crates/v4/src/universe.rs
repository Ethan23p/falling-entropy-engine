//! Every cell, and which ones are neighbours. It gives each cell its neighbours and nothing else: the
//! rules are in `cell`. Where a cell sits is known here, never there.

use crate::cell::{Cell, Feedback, Neighbour, STEPS};
use crate::{Field, Map, Packet, Physics, Pos};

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
        u.answer_again();
        u
    }

    /// Drops one more packet in, positioned on the play field, between two phases. It is there as if
    /// its cell had had it all along.
    pub fn pour(&mut self, packet: &Packet) {
        let i = self.physics.space.region(packet.position);
        let packet = packet.shifted(self.physics.space.spot(i) * -1.0);
        let phase = self.cells[i].phase;
        self.cells[i].take(&Packet { phase, ..packet });
        self.answer_again();
    }

    /// Lays a straight surface across the play field through `point`, with `out` the way into it. It is
    /// a boundary field like those of the edge, and each cell gets its own, from where it sits.
    pub fn lay(&mut self, point: Pos, out: Pos) {
        for i in 0..self.cells.len() {
            let origin = point - self.physics.space.spot(i);
            self.cells[i].fields.push(Field { value: 1.0, origin, ..Field::boundary(out.unit()) });
        }
        self.answer_again();
    }

    /// Takes away the surface laid last.
    pub fn lift(&mut self) {
        for cell in &mut self.cells {
            cell.fields.pop();
        }
        self.answer_again();
    }

    /// Every cell answers its packets again, by the fields it has now.
    fn answer_again(&mut self) {
        let constants = &self.physics.constants;
        self.cells =
            (0..self.cells.len()).map(|i| self.cells[i].publish_feedback(&self.neighbours(i), constants)).collect();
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

    /// The cone of packet `n` of cell `i`, side to side in `rays` ways: where each leads, and whether the
    /// cells leave it open.
    pub fn cone(&self, i: usize, n: usize, rays: usize) -> Vec<(Pos, bool)> {
        let (p, constants) = (&self.cells[i].cached[n], &self.physics.constants);
        let (feedback, widest) = (self.feedback_for(i, n), p.cone(constants));
        let ray = |k: usize| {
            let side = 2.0 * k as f32 / (rays - 1).max(1) as f32 - 1.0;
            let (leg, open) = p.looks(widest * side, &feedback, constants);
            (leg.intention + self.physics.space.spot(i), open)
        };
        (0..rays).map(ray).collect()
    }

    /// Everything on the play field.
    pub fn map(&self) -> Map {
        Map::of(self)
    }
}
