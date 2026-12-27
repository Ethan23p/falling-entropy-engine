//! Cells, the environment: what one holds and publishes, and its update.

use crate::packet::Locale;
use crate::{Constants, Field, Kind, Packet, Pos};
use std::cmp::Ordering;

/// The steps of a cell's update, in order. Each publishes its own part of the cell, so a cell reads
/// the same thing whether or not a neighbour is a step ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Update the cached packets from their feedback, and publish them.
    Packets,
    /// Cache the packets in the region, whichever neighbour published them.
    Cache,
    /// Publish new feedback for each packet in the cell's field.
    Feedback,
    /// Update the cell's fields.
    Fields,
}

pub const STEPS: [Step; 4] = [Step::Packets, Step::Cache, Step::Feedback, Step::Fields];

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Constant.
    pub position: Pos,
    pub phase: u32,
    /// The next step of its update.
    pub step: usize,
    pub fields: Vec<Field>,
    /// The packets in its region.
    pub cached: Vec<Packet>,
    /// Published feedback, one entry per packet in the cell's field.
    pub feedback: Vec<Feedback>,
    /// The packets it just updated, wherever they are now. The cells whose regions they are in
    /// cache them.
    pub moved: Vec<Packet>,
}

/// How many places along a trajectory a cell checks for an obstruction.
const LOOKS: usize = 12;

/// Everything here is worked out from the cell itself, what its neighbours have published, and the
/// constants. That is all it is ever given.
impl Cell {
    /// An empty cell, with a boundary on each side where a neighbour is missing.
    pub fn new(position: Pos, open_sides: impl Iterator<Item = Pos>, constants: &Constants) -> Cell {
        let mut fields =
            vec![Field::local_density(position, []), Field::gravity(position, constants), Field::position(position)];
        fields.extend(open_sides.map(|out| Field::boundary(position, out)));
        let (cached, feedback, moved) = Default::default();
        Cell { position, phase: 0, step: 0, fields, cached, feedback, moved }
    }

    pub fn density(&self) -> &Field {
        self.fields.iter().find(|f| f.kind == Kind::Density).expect("every cell has a density field")
    }

    /// Check local phases: is every neighbour at least as far along?
    pub fn may_update(&self, neighbours: &[&Cell]) -> bool {
        neighbours.iter().all(|n| (n.phase, n.step) >= (self.phase, self.step))
    }

    /// The cell after its next step, or nothing if it sleeps because a neighbour is behind it.
    pub fn update(&self, neighbours: &[&Cell], constants: &Constants) -> Option<Cell> {
        if !self.may_update(neighbours) {
            return None;
        }
        let mut next = match STEPS[self.step] {
            Step::Packets => self.update_packets(neighbours, constants),
            Step::Cache => self.cache_packets(neighbours),
            Step::Feedback => self.publish_feedback(neighbours, constants),
            Step::Fields => self.update_fields(),
        };
        next.step += 1;
        if next.step == STEPS.len() {
            next.step = 0;
            next.phase += 1;
        }
        Some(next)
    }

    /// The first state of a cell that packets were just placed in.
    pub fn settle_in(&self, neighbours: &[&Cell]) -> Cell {
        let cached = self.cached.iter().map(|p| self.around(p, neighbours)).collect();
        Cell { cached, ..self.clone() }.update_fields()
    }

    /// Resolves each packet in the region from its feedback, and publishes its new state, wherever
    /// that puts it.
    fn update_packets(&self, neighbours: &[&Cell], constants: &Constants) -> Cell {
        let resolve = |p: &Packet| {
            let from = |at: Pos| self.and(neighbours).find(|c| c.position == at);
            let answer = |c: &'_ Cell| c.feedback.iter().find(|f| f.packet == *p).cloned();
            let feedback: Vec<Feedback> = p.locale.cells().filter_map(from).filter_map(answer).collect();
            p.resolve(&feedback.iter().collect::<Vec<_>>(), constants)
        };
        Cell { moved: self.cached.iter().map(resolve).collect(), ..self.clone() }
    }

    /// Caches the packets positioned in this cell's region, out of what it and its neighbours
    /// published. Every cell reads the same published positions, so the one a packet left stops
    /// caching it in the same phase that the one it entered starts.
    fn cache_packets(&self, neighbours: &[&Cell]) -> Cell {
        let published = self.and(neighbours).flat_map(|c| &c.moved);
        let mine = published.filter(|p| self.caches(neighbours, p.position));
        Cell { cached: mine.map(|p| self.around(p, neighbours)).collect(), ..self.clone() }
    }

    /// Whether `p` is in this cell's region and no neighbour's: on a side they share, one of them
    /// has it.
    fn caches(&self, neighbours: &[&Cell], p: Pos) -> bool {
        neighbours.iter().all(|n| nearer(p, &self.position, &n.position).is_lt())
    }

    /// The packet with its locale: this cell and the two neighbours around the packet with it.
    fn around(&self, p: &Packet, neighbours: &[&Cell]) -> Packet {
        let mut near: Vec<Pos> = neighbours.iter().map(|c| c.position).collect();
        near.sort_by(|a, b| nearer(p.position, a, b));
        let second = near.first().copied();
        // The third is adjacent to the second; in a column, where none is, it is the one beyond.
        let adjacent = |at: &&Pos| second.is_some_and(|s| at.distance(s) < 1.1);
        let rest = near.get(1..).unwrap_or_default();
        let third = rest.iter().find(adjacent).or(rest.first()).copied();
        Packet { locale: Locale([Some(self.position), second, third]), ..*p }
    }

    /// Feedback for every packet that names this cell in its locale.
    pub fn publish_feedback(&self, neighbours: &[&Cell], constants: &Constants) -> Cell {
        let around = self.and(neighbours).flat_map(|c| &c.cached);
        let asking = around.filter(|p| p.locale.cells().any(|at| at == self.position));
        Cell { feedback: asking.map(|p| self.feedback(neighbours, p, constants)).collect(), ..self.clone() }
    }

    fn feedback(&self, neighbours: &[&Cell], packet: &Packet, constants: &Constants) -> Feedback {
        // A side ends where the cell's region does: past that it is another cell's to answer.
        let mine = |c: &Constraint| self.holds(neighbours, c.point);
        let mut constraints: Vec<Constraint> =
            self.fields.iter().filter_map(|f| boundary(f, packet)).filter(mine).collect();
        constraints.extend(self.too_dense(neighbours, packet, constants));
        let gravity = self.fields.iter().filter(|f| f.kind == Kind::Gravity && f.slope != 0.0);
        let impulses = gravity.map(|f| Impulse { kind: f.kind, velocity: f.rises * -f.slope }).collect();
        Feedback { packet: *packet, constraints, impulses }
    }

    /// Where the packet's trajectory would climb the local density past its limit, by the fields of
    /// its locale that this cell can read: one constraint for each of them that rises there. Going
    /// down the gradient is always open.
    fn too_dense(&self, neighbours: &[&Cell], packet: &Packet, constants: &Constants) -> Vec<Constraint> {
        let path = packet.intention - packet.position;
        let read = |at: Pos| self.and(neighbours).find(|c| c.position == at);
        let known: Vec<(Pos, &Field)> =
            packet.locale.cells().filter_map(read).map(|c| (c.position, c.density())).collect();
        let density = |t: f32| {
            let at = packet.position + path * t;
            known.iter().map(|(_, field)| field.at(at).max(0.0)).sum::<f32>() / 3.0
        };
        let limit = constants.limit(packet.mass);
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
                let rises = |&(cell, field): &(Pos, &Field)| {
                    let toward = (field.origin - point).unit();
                    let rising = field.at(point + path * (blocked - clear)) > 0.0 && toward.dot(path) > 0.0;
                    rising.then_some(Constraint {
                        obstruction: Obstruction::Density(cell),
                        point,
                        toward,
                        along: clear,
                    })
                };
                return known.iter().filter_map(rises).collect();
            }
            before = here;
        }
        Vec::new()
    }

    fn update_fields(&self) -> Cell {
        // Gravity, position and boundary hold still in this physics; density follows the packets.
        let density = Field::local_density(self.position, &self.cached);
        let fields = self.fields.iter().map(|f| if f.kind == Kind::Density { density } else { *f }).collect();
        Cell { fields, ..self.clone() }
    }

    /// Whether `p` is in the region, sides included: no farther than halfway to any neighbour, nor
    /// past a boundary.
    fn holds(&self, neighbours: &[&Cell], p: Pos) -> bool {
        let slack = 1e-3;
        let from = p - self.position;
        let short = |n: &&Cell| from.dot(n.position - self.position) <= 0.5 + slack;
        let mut edges = self.fields.iter().filter(|f| f.kind == Kind::Boundary);
        neighbours.iter().all(short) && edges.all(|f| f.at(p) <= 1.0 + slack)
    }

    /// This cell and its neighbours: everything it can read.
    fn and<'a>(&'a self, neighbours: &'a [&'a Cell]) -> impl Iterator<Item = &'a Cell> {
        std::iter::once(self).chain(neighbours.iter().copied())
    }
}

/// Which of two cells is nearer `p`. On a tie the one higher up, then farther left, so that
/// everyone who compares them agrees.
fn nearer(p: Pos, a: &Pos, b: &Pos) -> Ordering {
    let by = |c: &Pos| (c.distance(p), c.y, c.x);
    let (a, b) = (by(a), by(b));
    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2))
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

/// What a cell tells one packet: every obstruction it finds on the packet's trajectory, and every
/// impulse. Packets have no identity: the entry carries the published state it answers, and the
/// packet in that state takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Feedback {
    pub packet: Packet,
    pub constraints: Vec<Constraint>,
    pub impulses: Vec<Impulse>,
}

/// A hard constraint: the point where a field starts to constrain, and the direction from there
/// toward the field's origin, which is the way in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraint {
    pub obstruction: Obstruction,
    pub point: Pos,
    pub toward: Pos,
    /// How far along the trajectory the point is, 0 to 1.
    pub along: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Obstruction {
    /// The play field's boundary.
    Boundary,
    /// The density field of the cell here.
    Density(Pos),
}

/// A change of velocity a field asks for. Every cell signals the same gravity: the packet counts
/// one kind of impulse once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impulse {
    pub kind: Kind,
    pub velocity: Pos,
}
