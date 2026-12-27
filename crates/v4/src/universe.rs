//! Every cell, and how one updates.

use crate::cell::{Cell, Constraint, Feedback, Impulse, Obstruction, STEPS, Step};
use crate::{Field, Kind, Packet, Physics, Pos};

/// How many places along a trajectory a cell checks for an obstruction.
const LOOKS: usize = 12;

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

    /// The hard constraints on `packet`: what stops it where it does stop.
    pub fn stopped_by(&self, packet: &Packet) -> Vec<Constraint> {
        let feedback: Vec<&Feedback> = self.feedback_for(packet).into_iter().map(|(_, f)| f).collect();
        packet.stopped_by(&feedback)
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

    /// Feedback for every packet that has the cell in its locale.
    fn publish_feedback(&mut self, i: usize) {
        let space = self.physics.space;
        let around = std::iter::once(i).chain(space.neighbours(i));
        let packets = around.flat_map(|n| &self.cells[n].cached).filter(|p| space.locale(p.position).contains(&i));
        self.cells[i].feedback = packets.map(|p| self.feedback(i, p)).collect();
    }

    fn feedback(&self, i: usize, packet: &Packet) -> Feedback {
        let fields = &self.cells[i].fields;
        // A side ends where the cell's region does: past that it is another cell's to answer.
        let mine = |c: &Constraint| self.physics.space.holds(i, c.point);
        let mut constraints: Vec<Constraint> = fields.iter().filter_map(|f| boundary(f, packet)).filter(mine).collect();
        constraints.extend(self.too_dense(i, packet));
        let gravity = fields.iter().filter(|f| f.kind == Kind::Gravity && f.slope != 0.0);
        let impulses = gravity.map(|f| Impulse { kind: f.kind, velocity: f.rises * -f.slope }).collect();
        Feedback { packet: *packet, constraints, impulses }
    }

    /// Where the packet's trajectory would climb the local density past its limit, by the fields of
    /// its locale that cell `i` can read: one constraint for each of them that rises there. Going
    /// down the gradient is always open.
    fn too_dense(&self, i: usize, packet: &Packet) -> Vec<Constraint> {
        let path = packet.intention - packet.position;
        let mut known = self.physics.space.locale(packet.position);
        known.retain(|&n| n == i || self.physics.space.neighbours(i).any(|m| m == n));
        let density = |t: f32| {
            let at = packet.position + path * t;
            known.iter().map(|&n| self.cells[n].density().at(at).max(0.0)).sum::<f32>() / 3.0
        };
        let limit = self.physics.limit(packet.mass);
        let mut before = (0.0, density(0.0));
        for k in 1..=LOOKS {
            let here = (k as f32 / LOOKS as f32, density(k as f32 / LOOKS as f32));
            if here.1 > limit && here.1 > before.1 + 1e-6 {
                let (mut clear, mut blocked) = (before.0, here.0);
                for _ in 0..if before.1 <= limit { 12 } else { 0 } {
                    let mid = (clear + blocked) * 0.5;
                    if density(mid) > limit { blocked = mid } else { clear = mid }
                }
                let point = packet.position + path * clear;
                let rises = |&n: &usize| {
                    let field = self.cells[n].density();
                    let toward = (field.origin - point).unit();
                    let rising = field.at(point + path * (blocked - clear)) > 0.0 && toward.dot(path) > 0.0;
                    rising.then_some(Constraint { obstruction: Obstruction::Density(n), point, toward, along: clear })
                };
                return known.iter().filter_map(rises).collect();
            }
            before = here;
        }
        Vec::new()
    }

    fn update_fields(&mut self, i: usize) {
        // Gravity, position and boundary hold still in this physics; density follows the packets.
        let cell = &mut self.cells[i];
        let density = Field::local_density(cell.position, &cell.cached);
        for f in cell.fields.iter_mut().filter(|f| f.kind == Kind::Density) {
            *f = density;
        }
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

/// Where the packet's trajectory meets a boundary field's edge, at the value 1.
fn boundary(field: &Field, packet: &Packet) -> Option<Constraint> {
    let (from, to) = (field.at(packet.position), field.at(packet.intention));
    if field.kind != Kind::Boundary || to <= 1.0 || to <= from {
        return None;
    }
    let along = ((1.0 - from) / (to - from)).clamp(0.0, 1.0);
    let point = packet.position + (packet.intention - packet.position) * along;
    Some(Constraint { obstruction: Obstruction::Boundary, point, toward: field.rises, along })
}
