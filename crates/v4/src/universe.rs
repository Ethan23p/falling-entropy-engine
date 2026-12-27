//! Every cell, and how one updates.

use crate::cell::{Cell, Feedback, STEPS, Step};
use crate::{Field, Kind, Packet, Physics, Pos};

#[derive(Clone, Debug, PartialEq)]
pub struct Universe {
    pub physics: Physics,
    pub cells: Vec<Cell>,
}

impl Universe {
    /// A universe at phase 0 holding `packets`, its fields and feedback already published.
    pub fn new(physics: Physics, packets: &[Packet]) -> Universe {
        let space = physics.space;
        let cell = |i| {
            let position = space.spot(i);
            let mut fields =
                vec![Field::local_density(position, []), Field::gravity(position, &physics), Field::position(position)];
            fields.extend(Field::boundaries(i, &physics));
            let (cached, feedback, moved) = Default::default();
            Cell { position, phase: 0, step: 0, fields, cached, feedback, moved }
        };
        let mut u = Universe { physics, cells: (0..space.len()).map(cell).collect() };
        for p in packets {
            u.cells[space.region(p.position)].cached.push(*p);
        }
        for i in 0..u.cells.len() {
            u.update_fields(i);
        }
        for i in 0..u.cells.len() {
            u.publish_feedback(i);
        }
        u
    }

    /// Check local phases: may cell `i` take its next step, or is a neighbour behind it?
    pub fn may_update(&self, i: usize) -> bool {
        let at = |i: usize| (self.cells[i].phase, self.cells[i].step);
        self.physics.space.neighbours(i).all(|n| at(n) >= at(i))
    }

    /// Cell `i` takes the next step of its update, or sleeps while a neighbour is behind it.
    /// Returns whether it took one.
    pub fn update(&mut self, i: usize) -> bool {
        if !self.may_update(i) {
            return false;
        }
        match STEPS[self.cells[i].step] {
            Step::Packets => self.update_packets(i),
            Step::Cache => self.cache_packets(i),
            Step::Feedback => self.publish_feedback(i),
            Step::Fields => self.update_fields(i),
        }
        let cell = &mut self.cells[i];
        cell.step += 1;
        if cell.step == STEPS.len() {
            cell.step = 0;
            cell.phase += 1;
        }
        true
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

    /// The feedback published for `packet` by the cells in its locale, nearest first.
    pub fn feedback_for(&self, packet: &Packet) -> Vec<(usize, &Feedback)> {
        let mine = |f: &&Feedback| f.packet == *packet;
        let locale = self.physics.space.locale(packet.position);
        locale.into_iter().filter_map(|i| self.cells[i].feedback.iter().find(mine).map(|f| (i, f))).collect()
    }

    /// Works out a packet's next state from its published feedback.
    pub fn resolve(&self, packet: &Packet) -> Packet {
        let feedback: Vec<&Feedback> = self.feedback_for(packet).into_iter().map(|(_, f)| f).collect();
        packet.resolve(&feedback, &self.physics)
    }

    fn update_packets(&mut self, i: usize) {
        self.cells[i].moved = self.cells[i].cached.iter().map(|p| self.resolve(p)).collect();
    }

    /// Caches every packet that ended in the region, out of what the cell and its neighbours
    /// published. Each packet ends in one region, so one cell caches it.
    fn cache_packets(&mut self, i: usize) {
        let space = self.physics.space;
        let around = std::iter::once(i).chain(space.neighbours(i));
        let moved = around.flat_map(|n| &self.cells[n].moved);
        self.cells[i].cached = moved.filter(|p| space.region(p.position) == i).copied().collect();
    }

    /// The cell's fields for every packet that has it in its locale.
    fn publish_feedback(&mut self, i: usize) {
        let space = self.physics.space;
        let mut feedback = Vec::new();
        for n in std::iter::once(i).chain(space.neighbours(i)) {
            for (k, p) in self.cells[n].cached.iter().enumerate() {
                if space.locale(p.position).contains(&i) {
                    let own = (n == i).then_some(k);
                    feedback.push(Feedback { packet: *p, fields: self.fields_for(i, own) });
                }
            }
        }
        self.cells[i].feedback = feedback;
    }

    /// Cell `i`'s fields, its density leaving out the mass of the `own`th packet it caches.
    fn fields_for(&self, i: usize, own: Option<usize>) -> Vec<Field> {
        let cell = &self.cells[i];
        let others = cell.cached.iter().enumerate().filter(|(k, _)| Some(*k) != own).map(|(_, p)| p);
        let density = Field::local_density(cell.position, others);
        cell.fields.iter().map(|f| if f.kind == Kind::Density { density } else { *f }).collect()
    }

    fn update_fields(&mut self, i: usize) {
        // Gravity, position and boundary hold still in this physics; density follows the packets.
        self.cells[i].fields = self.fields_for(i, None);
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
