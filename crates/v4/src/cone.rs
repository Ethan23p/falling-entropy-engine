//! Cones and masks. A packet has a cone of places it could get to in a phase, spread by what turning
//! costs. The cells of its locale each give it a mask: what they cut out of that. It resolves by chance
//! within what is left.

use crate::cell::{Constraint, Obstruction, boundary, first_too_dense, inside};
use crate::{Constants, Feedback, Field, Packet, Pos};

/// How many times a packet draws a way to go, each time from twice as wide a part of its cone: ahead
/// is cheapest, so it looks there first, and farther to the sides only as its hand is forced.
const DRAWS: u32 = 8;

/// What a cell tells one packet about where it can go: all of it the cell's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    /// The way to the cell whose it is.
    pub by: Pos,
    /// The ways to its neighbours, from there.
    pub sides: Vec<Pos>,
    /// Its boundary fields.
    pub edges: Vec<Field>,
    /// Its density field, with the packet's own mass left out.
    pub density: Field,
    /// Where each of the other packets in its region is, and where it means to be.
    pub others: Vec<(Pos, Pos)>,
}

impl Mask {
    pub(crate) fn shifted(&self, by: Pos) -> Mask {
        Mask {
            by: self.by + by,
            sides: self.sides.clone(),
            edges: self.edges.iter().map(|f| f.shifted(by)).collect(),
            density: self.density.shifted(by),
            others: self.others.iter().map(|(is, will)| (*is + by, *will + by)).collect(),
        }
    }

    /// Whether the packet would meet the play field's boundary in this cell on its way.
    fn ends(&self, leg: &Packet) -> bool {
        let mine = |c: &Constraint| inside(c.point, self.by, &self.sides, self.edges.iter());
        self.edges.iter().filter_map(|f| boundary(f, leg)).any(|c| mine(&c))
    }
}

/// Whether nothing is in the way of `leg`: what is, the hard constraints say, and they cut it out.
fn open(leg: &Packet, masks: &[&Mask], constants: &Constants) -> bool {
    let fields: Vec<(Pos, Field)> = masks.iter().map(|m| (m.by, m.density)).collect();
    let others = || masks.iter().flat_map(|m| m.others.iter().map(|(is, will)| (m.by, *is, *will)));
    !masks.iter().any(|m| m.ends(leg))
        && too_near(others(), leg, constants.room).is_empty()
        && first_too_dense(&fields, leg, constants.dense).is_empty()
}

/// Where `leg` would come too near where one of `others` is, or where it means to be; each comes with
/// the way to the cell whose it is. The way out is always open: a packet that is already that near one
/// is only refused the way nearer, and may go where that one means to.
pub(crate) fn too_near(others: impl Iterator<Item = (Pos, Pos, Pos)>, leg: &Packet, room: f32) -> Vec<Constraint> {
    let path = leg.intention - leg.position;
    let far = path.dot(path);
    if room <= 0.0 || far <= 0.0 {
        return Vec::new();
    }
    let meets = |cell: Pos, spot: Pos| {
        // Where the path comes within `room` of the spot, if it is on the way there.
        let to = spot - leg.position;
        let (ahead, over) = (to.dot(path), to.dot(to) - room * room);
        let under = ahead * ahead - far * over;
        if ahead <= 0.0 || under <= 0.0 {
            return None;
        }
        let along = ((ahead - under.sqrt()) / far).max(0.0);
        let point = leg.position + path * along;
        let toward = (spot - point).unit();
        (along < 1.0).then_some(Constraint { obstruction: Obstruction::Density(cell), point, toward, along })
    };
    let each = |(cell, is, will): (Pos, Pos, Pos)| {
        let left = (leg.position.distance(is) >= room && will != is).then(|| meets(cell, will)).flatten();
        [meets(cell, is), left].into_iter().flatten().collect::<Vec<_>>()
    };
    others.flat_map(each).collect()
}

fn masks(feedback: &[Feedback]) -> Vec<&Mask> {
    feedback.iter().filter_map(|f| f.mask.as_ref()).collect()
}

impl Packet {
    /// How far to each side its cone reaches, in radians: where turning would cost all of the share of
    /// its momentum that it would spend on that. It is as long as the packet's movement, so a packet
    /// with next to no momentum has next to no cone.
    pub fn cone(&self, constants: &Constants) -> f32 {
        let share = constants.cone / (4.0 * constants.friction).max(1e-9);
        2.0 * share.sqrt().min(1.0).asin()
    }

    /// The packet having turned by `angle`, meaning to go that way, and what the turning cost.
    pub fn turned(&self, angle: f32, constants: &Constants) -> (Packet, f32) {
        let (sin, cos) = angle.sin_cos();
        let m = self.momentum;
        let mut next = *self;
        let cost = next.turn(Pos::new(m.x * cos - m.y * sin, m.x * sin + m.y * cos) - m, 0.0, constants);
        next.intention = next.position + next.movement();
        (next, cost)
    }

    /// The packet having turned by `angle`, and whether that way is open.
    pub fn looks(&self, angle: f32, feedback: &[Feedback], constants: &Constants) -> (Packet, bool) {
        let leg = self.turned(angle, constants).0;
        (leg, open(&leg, &masks(feedback), constants))
    }

    /// Picks a way within what its cells leave of its cone, by chance, and what turning to it cost.
    /// Nothing if all it drew were cut out.
    pub(crate) fn pick(&self, feedback: &[Feedback], constants: &Constants) -> Option<(Packet, f32)> {
        let masks = masks(feedback);
        let draw = |n: u32| {
            let widest = self.cone(constants) * 0.5f32.powi((DRAWS - 1 - n) as i32);
            self.turned(widest * (2.0 * self.chance(n) - 1.0), constants)
        };
        (0..DRAWS).map(draw).find(|(leg, _)| open(leg, &masks, constants))
    }

    /// A number from 0 to 1 that nothing else about the packet tells: a hash of its state and `salt`.
    fn chance(&self, salt: u32) -> f32 {
        let (p, m) = (self.position, self.momentum);
        let state = [p.x.to_bits(), p.y.to_bits(), m.x.to_bits(), m.y.to_bits(), self.phase, self.twin, salt];
        let mix = |h: u32, v: u32| {
            let h = (h ^ v).wrapping_mul(0x9e37_79b1);
            let h = (h ^ h >> 15).wrapping_mul(0x85eb_ca77);
            h ^ h >> 13
        };
        (state.into_iter().fold(0x2545_f491, mix) >> 8) as f32 / (1 << 24) as f32
    }
}
